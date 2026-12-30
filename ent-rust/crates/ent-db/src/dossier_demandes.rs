//! Socle 4, lot A7 (§8.10, ADM-61 et ADM-62) : demandes de changement des familles.
//!
//! * La famille **dépose** ; rien n'est appliqué sans la décision d'un membre du personnel.
//! * Un responsable ne relit que **ses** demandes ; ni les demandes ni leurs traces ne sont visibles de l'autre parent
//!   (journal `visible_famille = false`, aucune valeur dans le journal ni les événements).
//! * À l'acceptation, dans la même transaction : contact d'urgence et personne autorisée sont créés, l'adresse du
//!   **demandeur seul** est mise à jour, l'assurance est enregistrée. « Responsable » et « situation » ne s'appliquent
//!   pas seuls : le personnel fait le changement dans le dossier.

use super::*;
use chrono::Utc;
use ent_types::dossier_suivi::{ChampsDemandeDto, DemandeFamilleBody, DemandeFamilleDto};

/// Demandes en attente qu'un même compte peut avoir.
const EN_ATTENTE_MAX: i64 = 15;

const GARANTIES: [&str; 2] = ["responsabilite_civile", "individuelle_accident"];

fn texte_borne(v: &Option<String>, max: usize) -> Option<String> {
    opt(v).filter(|t| t.chars().count() <= max)
}

/// Garde les seuls champs utiles à la cible, normalisés.
fn normaliser_demande(cible: &str, c: &ChampsDemandeDto) -> Result<ChampsDemandeDto, EntDbError> {
    let mut out = ChampsDemandeDto::default();
    match cible {
        "adresse" => {
            out.adresse = Some(normaliser_adresse(c.adresse.as_deref().unwrap_or(""))?);
        }
        "contact_urgence" | "remise" => {
            let s = PersonneSaisie {
                nom: c.nom.clone().unwrap_or_default(),
                prenom: c.prenom.clone(),
                telephone: c.telephone.clone(),
                ..Default::default()
            }
            .normaliser()?;
            if s.telephone.is_none() {
                return Err(invalide("un numéro de téléphone est obligatoire"));
            }
            out.nom = Some(s.nom);
            out.prenom = s.prenom;
            out.telephone = s.telephone;
            out.relation = Some(texte_borne(&c.relation, 60).ok_or_else(|| {
                invalide("lien avec l'enfant obligatoire (60 caractères au plus)")
            })?);
        }
        "responsable" | "situation" => {
            out.texte = Some(
                texte_borne(&c.texte, 1000)
                    .filter(|t| t.chars().count() >= 5)
                    .ok_or_else(|| invalide("expliquez le changement (5 à 1000 caractères)"))?,
            );
        }
        "assurance" => {
            out.assureur = Some(
                texte_borne(&c.assureur, 120)
                    .ok_or_else(|| invalide("nom de l'assureur obligatoire"))?,
            );
            out.numero_contrat = texte_borne(&c.numero_contrat, 60);
            let (du, au) = match (c.du, c.au) {
                (Some(du), Some(au)) if au >= du => (du, au),
                _ => {
                    return Err(invalide(
                        "dates de validité de l'assurance manquantes ou inversées",
                    ))
                }
            };
            out.du = Some(du);
            out.au = Some(au);
            out.garanties = GARANTIES
                .iter()
                .filter(|g| c.garanties.iter().any(|x| x == *g))
                .map(|g| g.to_string())
                .collect();
            if out.garanties.is_empty() {
                return Err(invalide("indiquer au moins une garantie"));
            }
        }
        _ => return Err(invalide("nature de demande inconnue")),
    }
    Ok(out)
}

#[derive(sqlx::FromRow)]
struct LigneDemande {
    id: Uuid,
    eleve_id: Uuid,
    eleve_nom: String,
    personne_id: Uuid,
    depose_par_user_id: Uuid,
    demandeur: String,
    cible: String,
    champs: Value,
    statut: String,
    decision_motif: Option<String>,
    cree_le: DateTime<Utc>,
}

const SELECTION: &str = "SELECT d.id, d.eleve_id, btrim(e.prenom || ' ' || e.nom) AS eleve_nom, d.personne_id,
        d.depose_par_user_id, btrim(COALESCE(p.prenom, '') || ' ' || p.nom) AS demandeur, d.cible, d.champs, d.statut,
        d.decision_motif, d.cree_le
   FROM ent_dossier_proposition d
   JOIN ent_eleve e ON e.id = d.eleve_id AND e.etablissement_id = d.etablissement_id
   JOIN ent_personne p ON p.id = d.personne_id AND p.etablissement_id = d.etablissement_id";

fn dto(l: LigneDemande) -> DemandeFamilleDto {
    DemandeFamilleDto {
        id: l.id,
        eleve_id: l.eleve_id,
        eleve_nom: l.eleve_nom,
        cible: l.cible,
        champs: serde_json::from_value(l.champs).unwrap_or_default(),
        statut: l.statut,
        decision_motif: l.decision_motif,
        cree_le: l.cree_le,
        demandeur: None,
        alertes: Vec::new(),
    }
}

impl PgEnt {
    /// ADM-61 : un responsable lié à l'élève dépose une demande.
    pub async fn deposer_demande_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        body: &DemandeFamilleBody,
    ) -> Result<Uuid, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let champs = normaliser_demande(&body.cible, &body.champs)?;
        let valeur = serde_json::to_value(&champs).map_err(|_| invalide("demande illisible"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Vue « famille » : ni lien suspendu ou hors dates, ni responsable visé par une interdiction.
        let lien: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT personne_id, peut_autoriser_sorties FROM ent_eleve_lien_famille
              WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND personne_id IS NOT NULL LIMIT 1",
        )
        .bind(etab)
        .bind(body.eleve_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((personne_id, sorties)) = lien else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        if body.cible == "remise" && !sorties {
            return Err(EntDbError::Forbidden);
        }
        if body.cible == "adresse" {
            // Adresse protégée : rien n'est gardé en clair.
            coordonnees::exiger_adresse_ecrivable_tx(&mut tx, etab, personne_id).await?;
        }
        let (en_attente, identique): (i64, bool) = sqlx::query_as(
            "SELECT count(*),
                    COALESCE(bool_or(eleve_id = $3 AND cible = $4 AND champs = $5), false)
               FROM ent_dossier_proposition
              WHERE etablissement_id = $1 AND depose_par_user_id = $2 AND statut = 'en_attente'",
        )
        .bind(etab)
        .bind(actor)
        .bind(body.eleve_id)
        .bind(&body.cible)
        .bind(&valeur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if identique {
            return Err(EntDbError::ConflitDossier(
                "cette demande est déjà en attente",
            ));
        }
        if en_attente >= EN_ATTENTE_MAX {
            return Err(EntDbError::ConflitDossier(
                "trop de demandes en attente : attendez la réponse de l'établissement",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dossier_proposition
                    (id, etablissement_id, eleve_id, depose_par_user_id, personne_id, cible, champs)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(body.eleve_id)
        .bind(actor)
        .bind(personne_id)
        .bind(&body.cible)
        .bind(&valeur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            Some(body.eleve_id),
            "demande_famille_deposee",
            "Demande de la famille déposée",
            json!({ "proposition_id": id, "cible": body.cible }),
            false,
            actor,
        )
        .await?;
        commit(tx).await?;
        Ok(id)
    }

    /// Les demandes déposées par ce compte, et elles seules.
    pub async fn mes_demandes_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeFamilleDto>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let sql = format!(
            "{SELECTION} WHERE d.etablissement_id = $1 AND d.depose_par_user_id = $2 ORDER BY d.cree_le DESC LIMIT 100"
        );
        let lignes = sqlx::query_as::<_, LigneDemande>(&sql)
            .bind(etab)
            .bind(actor)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
        Ok(lignes.into_iter().map(dto).collect())
    }

    pub async fn retirer_demande_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_dossier_proposition SET statut = 'retiree', decide_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND depose_par_user_id = $3 AND statut = 'en_attente'",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        commit(tx).await
    }

    /// File du secrétariat : les demandes en attente, avec les points à vérifier.
    pub async fn file_demandes_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeFamilleDto>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::DossierAdminPropositionsTraiter)
            .await?;
        let sql = format!(
            "{SELECTION} WHERE d.etablissement_id = $1 AND d.statut = 'en_attente' ORDER BY d.cree_le LIMIT 200"
        );
        let lignes = sqlx::query_as::<_, LigneDemande>(&sql)
            .bind(etab)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
        // R-A1 : deux responsables qui demandent des choses différentes sur le même sujet.
        let sujets: Vec<(Uuid, String, Uuid, Value)> = lignes
            .iter()
            .map(|l| {
                (
                    l.eleve_id,
                    l.cible.clone(),
                    l.depose_par_user_id,
                    l.champs.clone(),
                )
            })
            .collect();
        let mut out = Vec::with_capacity(lignes.len());
        for l in lignes {
            // Élève protégé ou agent en conflit d'intérêts : la demande n'apparaît pas.
            if self
                .exiger_eleve_visible(etab, actor, role, l.eleve_id)
                .await
                .is_err()
                || self
                    .exiger_pas_de_conflit(etab, actor, role, l.eleve_id)
                    .await
                    .is_err()
            {
                continue;
            }
            let (interdiction, desaccord, protegee): (bool, bool, bool) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve_interdiction i
                                 WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.levee_le IS NULL
                                   AND (i.au IS NULL OR i.au >= ent_aujourdhui_etab($1))),
                        EXISTS (SELECT 1 FROM ent_acc_desaccord a
                                 WHERE a.etablissement_id = $1 AND a.sujet_eleve_id = $2 AND a.leve_le IS NULL),
                        EXISTS (SELECT 1 FROM ent_adresse_protegee x
                                 WHERE x.etablissement_id = $1 AND x.personne_id = $3)",
            )
            .bind(etab)
            .bind(l.eleve_id)
            .bind(l.personne_id)
            .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
            let contradiction = matches!(
                l.cible.as_str(),
                "remise" | "contact_urgence" | "responsable" | "situation"
            ) && sujets.iter().any(|(e, c, u, v)| {
                *e == l.eleve_id && *c == l.cible && *u != l.depose_par_user_id && *v != l.champs
            });
            let demandeur = l.demandeur.clone();
            let mut d = dto(l);
            d.demandeur = Some(demandeur);
            if interdiction {
                d.alertes.push(
                    "Une interdiction est en cours pour cet élève : vérifiez avant d'accepter."
                        .into(),
                );
            }
            if desaccord {
                d.alertes
                    .push("Un désaccord entre les parents est déclaré pour cet élève.".into());
            }
            if contradiction {
                d.alertes.push(
                    "Un autre responsable a une demande différente en attente sur le même sujet."
                        .into(),
                );
            }
            if protegee && d.champs.adresse.is_some() {
                d.champs.adresse = None;
                d.alertes
                    .push("Adresse protégée : elle n'est pas affichée, voyez la direction.".into());
            }
            out.push(d);
        }
        Ok(out)
    }

    /// ADM-62 : accepter (et appliquer) ou refuser une demande en attente.
    pub async fn decider_demande_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        accepter: bool,
        motif: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::DossierAdminPropositionsTraiter)
            .await?;
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("motif trop long (300 caractères au plus)"));
        }
        if !accepter && motif.is_none() {
            return Err(invalide("un refus doit être expliqué à la famille"));
        }
        let lue: Option<(Uuid, Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT eleve_id, personne_id, cible, depose_par_user_id FROM ent_dossier_proposition WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let Some((eleve_id, personne_id, cible, demandeur)) = lue else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        self.dossier_exiger_eleve(etab, actor, role, eleve_id)
            .await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve_id)
            .await?;
        if accepter && !matches!(cible.as_str(), "responsable" | "situation") {
            self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
                .await?;
        }
        if accepter && cible == "adresse" {
            self.exiger_pas_de_conflit_personne(etab, actor, role, personne_id)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // La première décision l'emporte (ligne verrouillée par la mise à jour).
        let champs: Option<(Value,)> = sqlx::query_as(
            "UPDATE ent_dossier_proposition
                SET statut = $3, decision_motif = $4, decide_par = $5, decide_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'en_attente'
              RETURNING champs",
        )
        .bind(etab)
        .bind(id)
        .bind(if accepter { "acceptee" } else { "refusee" })
        .bind(motif)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((champs,)) = champs else {
            return Err(EntDbError::ConflitDossier(
                "cette demande a déjà été traitée ou retirée",
            ));
        };
        if accepter {
            // Le droit du demandeur se relit à la décision : suspension, interdiction ou fin de
            // lien survenues depuis le dépôt. La demande reste refusable.
            let sorties: Option<bool> = sqlx::query_scalar(
                "SELECT bool_or(peut_autoriser_sorties) FROM ent_eleve_lien_famille
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND personne_id = $4",
            )
            .bind(etab)
            .bind(eleve_id)
            .bind(demandeur)
            .bind(personne_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if sorties.is_none() || (cible == "remise" && sorties == Some(false)) {
                return Err(EntDbError::ConflitDossier(
                    "le demandeur n'a plus ce droit sur l'élève : la demande ne peut qu'être refusée",
                ));
            }
            let champs: ChampsDemandeDto =
                serde_json::from_value(champs).map_err(|_| invalide("demande illisible"))?;
            let champs = normaliser_demande(&cible, &champs)?;
            match cible.as_str() {
                "contact_urgence" | "remise" => {
                    let s = PersonneSaisie {
                        nom: champs.nom.unwrap_or_default(),
                        prenom: champs.prenom,
                        telephone: champs.telephone,
                        ..Default::default()
                    }
                    .normaliser()?;
                    let contact_personne =
                        self.inserer_personne_tx(&mut tx, etab, &s, actor).await?;
                    let contact = Uuid::new_v4();
                    sqlx::query(
                        "INSERT INTO ent_eleve_contact_urgence (id, etablissement_id, eleve_id, personne_id,
                                relation, ordre, peut_recuperer, statut, declare_par_personne_id)
                         SELECT $1, $2, $3, $4, $5,
                                LEAST(COALESCE(max(ordre), 0) + 1, 20), $6, 'valide', $7
                           FROM ent_eleve_contact_urgence WHERE etablissement_id = $2 AND eleve_id = $3",
                    )
                    .bind(contact)
                    .bind(etab)
                    .bind(eleve_id)
                    .bind(contact_personne)
                    .bind(champs.relation.unwrap_or_default())
                    .bind(cible == "remise")
                    .bind(personne_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    self.trace_contacts_tx(
                        &mut tx,
                        etab,
                        eleve_id,
                        "contact_ajoute",
                        contact,
                        actor,
                    )
                    .await?;
                }
                "adresse" => {
                    coordonnees::exiger_adresse_ecrivable_tx(&mut tx, etab, personne_id).await?;
                    attribuer_acteur_tx(&mut tx, actor, "personnel", "changement_declare").await?;
                    let n = sqlx::query(
                        "UPDATE ent_personne SET adresse = $3, updated_at = now()
                          WHERE etablissement_id = $1 AND id = $2 AND fusionnee_dans IS NULL",
                    )
                    .bind(etab)
                    .bind(personne_id)
                    .bind(champs.adresse)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?
                    .rows_affected();
                    if n == 0 {
                        return Err(EntDbError::ConflitDossier(
                            "fiche fusionnée : faites le changement dans le dossier",
                        ));
                    }
                    publier_tx(
                        &mut tx,
                        etab,
                        types::PERSONNE_COORDONNEES_MODIFIEES,
                        AggregateKind::Personne,
                        personne_id,
                        None,
                        json!({ "personne_id": personne_id, "champs": ["adresse"] }),
                        actor,
                    )
                    .await?;
                }
                "assurance" => {
                    sqlx::query(
                        "INSERT INTO ent_eleve_assurance (id, etablissement_id, eleve_id, assureur,
                                numero_contrat, garanties, du, au, verifiee_par)
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
                    )
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(eleve_id)
                    .bind(champs.assureur)
                    .bind(champs.numero_contrat)
                    .bind(champs.garanties)
                    .bind(champs.du)
                    .bind(champs.au)
                    .bind(actor)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
                _ => {}
            }
        }
        journal_tx(
            &mut tx,
            etab,
            Some(eleve_id),
            "demande_famille_decidee",
            if accepter {
                "Demande de la famille acceptée"
            } else {
                "Demande de la famille refusée"
            },
            json!({ "proposition_id": id, "cible": cible }),
            false,
            actor,
        )
        .await?;
        commit(tx).await
    }
}
