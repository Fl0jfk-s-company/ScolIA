//! Socle 4, ADM-21 : assistant de séparation d'un foyer (`04_ADMINISTRATIF.md` §8.5, C22, D-014).
//!
//! * Le foyer d'origine reste, avec son identifiant : il demeure le débiteur de ses factures. Les partants vont dans un ou
//!   plusieurs foyers neufs ; leurs liens (donc leurs factures à venir) les suivent.
//! * Une seule transaction. L'aperçu exécute exactement les mêmes écritures, puis les abandonne.
//! * Chaque père, mère ou titulaire de l'autorité parentale a un e-mail à lui.
//! * Une personne à adresse protégée : aucune adresse n'est écrite pour son nouveau foyer.
//! * Date d'effet : aujourd'hui ou passée (les liens et les payeurs changent immédiatement, rien ne les programme).
//! * Ni adresse, ni nom, ni e-mail dans le journal ou les événements.

use super::super::payeurs::{ecrire_payeurs_tx, tracer_payeurs_tx};
use super::*;
use crate::payeurs_tx::{apres_payeurs_tx, avant_payeurs_tx};
use ent_types::dossier_separation::*;

/// Foyers neufs au plus par séparation.
const NOUVEAUX_MAX: usize = 3;

#[derive(sqlx::FromRow)]
struct PersonneFoyer {
    id: Uuid,
    nom: String,
    eleve_id: Option<Uuid>,
    courriel: Option<String>,
    sans_compte: bool,
    protegee: bool,
    membre_id: Option<Uuid>,
    membre_du: Option<NaiveDate>,
    parent: bool,
    partage: bool,
}

/// Membres du foyer, et personnes qu'un lien y rattache sans qu'elles soient membres d'un autre.
async fn personnes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<Vec<PersonneFoyer>, EntDbError> {
    sqlx::query_as(
        "SELECT p.id, btrim(COALESCE(p.prenom || ' ', '') || p.nom) AS nom, p.eleve_id,
                NULLIF(lower(btrim(p.email)), '') AS courriel,
                p.user_id IS NULL AS sans_compte,
                EXISTS (SELECT 1 FROM ent_adresse_protegee a
                         WHERE a.etablissement_id = p.etablissement_id AND a.personne_id = p.id) AS protegee,
                m.id AS membre_id, m.du AS membre_du,
                EXISTS (SELECT 1 FROM ent_eleve_lien_actif l
                         WHERE l.etablissement_id = p.etablissement_id AND l.personne_id = p.id
                           AND (l.autorite_parentale OR l.lien IN ('mere', 'pere'))) AS parent,
                EXISTS (SELECT 1 FROM ent_personne q
                         WHERE q.etablissement_id = $1 AND q.id <> p.id AND q.fusionnee_dans IS NULL
                           AND lower(btrim(q.email)) = lower(btrim(p.email))) AS partage
           FROM ent_personne p
           LEFT JOIN ent_foyer_membre m ON m.etablissement_id = p.etablissement_id AND m.personne_id = p.id
                                       AND m.foyer_id = $2 AND m.au IS NULL
          WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL
            AND (m.id IS NOT NULL OR (
                    EXISTS (SELECT 1 FROM ent_eleve_lien l
                             WHERE l.etablissement_id = $1 AND l.personne_id = p.id AND l.foyer_id = $2
                               AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1)))
                    AND NOT EXISTS (SELECT 1 FROM ent_foyer_membre o
                                     WHERE o.etablissement_id = $1 AND o.personne_id = p.id AND o.au IS NULL)))
          ORDER BY nom, p.id",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Enfants concernés : rattachés au foyer par un lien ou une résidence, ou eux-mêmes membres.
async fn enfants_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    personnes: &[PersonneFoyer],
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    let eux_memes: Vec<Uuid> = personnes.iter().filter_map(|p| p.eleve_id).collect();
    sqlx::query_as(
        "SELECT e.id, btrim(COALESCE(e.prenom || ' ', '') || e.nom) AS nom FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL AND (
                EXISTS (SELECT 1 FROM ent_eleve_lien l
                         WHERE l.etablissement_id = $1 AND l.eleve_id = e.id AND l.foyer_id = $2
                           AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1)))
             OR EXISTS (SELECT 1 FROM ent_eleve_residence r
                         WHERE r.etablissement_id = $1 AND r.eleve_id = e.id AND r.foyer_id = $2
                           AND (r.au IS NULL OR r.au >= ent_aujourdhui_etab($1)))
             OR e.id = ANY ($3))
          ORDER BY nom, e.id",
    )
    .bind(etab)
    .bind(foyer)
    .bind(&eux_memes)
    .fetch_all(conn)
    .await
    .map_err(db)
}

type LigneLien = (Uuid, Uuid, String, bool, Option<i16>, bool, bool);

/// Liens en cours d'un élève : (lien, personne, nom, payeur, part, paie seul, rattaché à un foyer).
async fn liens_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<LigneLien>, EntDbError> {
    sqlx::query_as(
        "SELECT l.id, p.id, btrim(COALESCE(p.prenom || ' ', '') || p.nom), l.est_payeur, l.part_paiement,
                l.est_payeur AND EXISTS (SELECT 1 FROM ent_eleve_lien_finance f
                                          WHERE f.etablissement_id = l.etablissement_id AND f.lien_id = l.id
                                            AND f.foyer_payeur_id IS NOT NULL),
                l.foyer_id IS NOT NULL
           FROM ent_eleve_lien l
           JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND p.fusionnee_dans IS NULL
            AND (l.date_fin IS NULL OR l.date_fin >= ent_aujourdhui_etab($1))
          ORDER BY 3, l.id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Personnes qui paient sur le compte du foyer.
async fn payeurs_du_compte_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT personne_id FROM ent_eleve_lien_finances
          WHERE etablissement_id = $1 AND foyer_id = $2 AND payeur",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Objets des interdictions en cours, pour cet élève, visant l'une de ces personnes.
async fn interdictions_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    personnes: &[Uuid],
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT o FROM unnest($3::uuid[]) AS x(personne)
           LEFT JOIN ent_eleve_lien l ON l.etablissement_id = $1 AND l.eleve_id = $2 AND l.personne_id = x.personne
          CROSS JOIN LATERAL ent_lien_interdictions($1, $2, l.id, x.personne, COALESCE(l.created_at, '-infinity')) i
          CROSS JOIN LATERAL unnest(i.objet) AS o",
    )
    .bind(etab)
    .bind(eleve)
    .bind(personnes)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Rythme du second foyer d'une alternance.
fn complement(r: &Rythme) -> Result<Rythme, EntDbError> {
    match r {
        Rythme::Semaines { cycle: 2, rang, ref_date, bascule } => Ok(Rythme::Semaines {
            cycle: 2,
            rang: 1u8.saturating_sub(*rang),
            ref_date: *ref_date,
            bascule: *bascule,
        }),
        Rythme::Semaines { .. } => Err(invalide(
            "l'assistant gère l'alternance d'une semaine sur deux ; pour un autre cycle, choisir « inchangée » puis définir les résidences",
        )),
        Rythme::Jours { cycle_jours, jours, ref_date } => Ok(Rythme::Jours {
            cycle_jours: *cycle_jours,
            jours: (0..*cycle_jours).filter(|j| !jours.contains(j)).collect(),
            ref_date: *ref_date,
        }),
        Rythme::Libre => Ok(Rythme::Libre),
    }
}

impl PgEnt {
    /// Droits sur le foyer, chacune de ses personnes et chacun de ses enfants. Rend les identifiants contrôlés.
    async fn separation_controler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, foyer, false).await?;
        let personnes = personnes_tx(&mut tx, etab, foyer).await?;
        let enfants = enfants_tx(&mut tx, etab, foyer, &personnes).await?;
        commit(tx).await?;
        for (eleve, _) in &enfants {
            let _ = self.dossier_exiger_eleve(etab, actor, role, *eleve).await?;
            self.exiger_pas_de_conflit(etab, actor, role, *eleve)
                .await?;
        }
        let ids: Vec<Uuid> = personnes.iter().map(|p| p.id).collect();
        for p in &ids {
            self.exiger_pas_de_conflit_personne(etab, actor, role, *p)
                .await?;
        }
        if !self
            .personnes_en_conflit(etab, actor, role, &ids)
            .await?
            .is_empty()
        {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "les adresses de ce foyer ne vous sont pas ouvertes : voir la direction",
            ));
        }
        Ok(ids)
    }

    /// Ce que l'assistant affiche avant toute saisie : ni adresse ni e-mail.
    pub async fn separation_preparer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<SeparationPreparationDto, EntDbError> {
        self.separation_controler(etab, actor, role, foyer).await?;
        let peut_definir_payeurs = self
            .a_action_etablissement(etab, actor, role, Action::PayeursDefinir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let libelle: Option<String> = sqlx::query_scalar(
            "SELECT libelle FROM ent_foyer WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let personnes = personnes_tx(&mut tx, etab, foyer).await?;
        let mut enfants = Vec::new();
        for (eleve_id, nom) in enfants_tx(&mut tx, etab, foyer, &personnes).await? {
            let liens = liens_tx(&mut tx, etab, eleve_id)
                .await?
                .into_iter()
                .map(|l| SeparationLienDto {
                    lien_id: l.0,
                    personne_id: l.1,
                    nom: l.2,
                    payeur: l.3,
                    part: l.4,
                    paie_seul: l.5,
                    peut_payer: l.6,
                })
                .collect();
            enfants.push(SeparationEnfantDto {
                eleve_id,
                nom,
                liens,
            });
        }
        commit(tx).await?;
        Ok(SeparationPreparationDto {
            foyer_id: foyer,
            libelle,
            membres: personnes
                .into_iter()
                .map(|p| SeparationMembreDto {
                    personne_id: p.id,
                    nom: p.nom,
                    parent: p.parent,
                    eleve: p.eleve_id.is_some(),
                    a_un_courriel: p.courriel.is_some(),
                    courriel_partage: p.courriel.is_some() && p.partage,
                    adresse_protegee: p.protegee,
                })
                .collect(),
            enfants,
            peut_definir_payeurs,
        })
    }

    /// Sépare un foyer (ADM-21). Avec `apercu`, tout est contrôlé et calculé puis abandonné.
    pub async fn foyer_separer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        b: &SeparationBody,
    ) -> Result<SeparationResultatDto, EntDbError> {
        let controles = self.separation_controler(etab, actor, role, foyer).await?;
        if !b.payeurs.is_empty() {
            self.dossier_exiger_action(etab, actor, role, Action::PayeursDefinir)
                .await?;
        }
        let n = b.nouveaux.len();
        if n == 0 || n > NOUVEAUX_MAX {
            return Err(invalide("une séparation crée de un à trois foyers"));
        }

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, foyer, true).await?;
        let personnes = personnes_tx(&mut tx, etab, foyer).await?;
        let enfants = enfants_tx(&mut tx, etab, foyer, &personnes).await?;
        if personnes.len() != controles.len()
            || !personnes.iter().all(|p| controles.contains(&p.id))
        {
            return Err(conflit_msg("ce foyer vient de changer : recharger la page"));
        }
        let aujourdhui = super::super::ports::aujourdhui_tx(&mut tx, etab).await?;
        let effet = b.date_effet.unwrap_or(aujourdhui);
        if effet > aujourdhui {
            return Err(invalide(
                "la date d'effet ne peut pas être à venir : enregistrer la séparation le jour venu",
            ));
        }

        // ── Qui va où ───────────────────────────────────────────────────────────────────────────────────────────
        let mut partants: Vec<Uuid> = Vec::new();
        let mut adresses = Vec::with_capacity(n);
        let mut libelles = Vec::with_capacity(n);
        for g in &b.nouveaux {
            if g.personnes.is_empty() {
                return Err(invalide(
                    "chaque nouveau foyer reçoit au moins une personne",
                ));
            }
            for p in &g.personnes {
                if !controles.contains(p) {
                    return Err(invalide("une personne choisie n'est pas de ce foyer"));
                }
                if partants.contains(p) {
                    return Err(invalide("une personne ne rejoint qu'un seul foyer"));
                }
                partants.push(*p);
            }
            let protegee = personnes
                .iter()
                .any(|p| p.protegee && g.personnes.contains(&p.id));
            let adresse = g.adresse.as_ref().map(adresse_nettoyer).transpose()?;
            if protegee && adresse.is_some() {
                return Err(EntDbError::Refus(
                    RefusMetier::Interdit,
                    "adresse protégée : aucune adresse n'est enregistrée pour ce foyer, voir la direction",
                ));
            }
            if !protegee && adresse.is_none() {
                return Err(invalide("indiquer l'adresse de chaque nouveau foyer"));
            }
            adresses.push(adresse);
            libelles.push(nettoyer(&g.libelle, 120, "libellé")?);
        }
        let restants: Vec<Uuid> = personnes
            .iter()
            .map(|p| p.id)
            .filter(|p| !partants.contains(p))
            .collect();
        if restants.is_empty() {
            return Err(invalide(
                "au moins une personne reste dans le foyer d'origine",
            ));
        }
        let adresse_restants = b
            .adresse_restants
            .as_ref()
            .map(adresse_nettoyer)
            .transpose()?;

        // ── Résidences et payeurs : contrôle de la saisie ───────────────────────────────────────────────────────
        let mut vus = std::collections::HashSet::new();
        for r in &b.residences {
            if !enfants.iter().any(|e| e.0 == r.eleve_id) || !vus.insert(r.eleve_id) {
                return Err(invalide(
                    "résidence : élève inconnu dans ce foyer ou cité deux fois",
                ));
            }
            match r.mode.as_str() {
                "inchangee" => continue,
                "principale" => {}
                "alternee" => {
                    if r.rythme.is_none()
                        || r.autre_foyer
                            .is_none_or(|a| a == r.foyer || usize::from(a) > n)
                    {
                        return Err(invalide(
                            "alternance : indiquer deux foyers différents et le rythme",
                        ));
                    }
                }
                _ => {
                    return Err(invalide(
                        "résidence : « principale », « alternee » ou « inchangee »",
                    ))
                }
            }
            if usize::from(r.foyer) > n {
                return Err(invalide("résidence : foyer inconnu"));
            }
            if !FONDEMENTS_RESIDENCE.contains(&r.fondement.as_str()) {
                return Err(invalide("résidence : indiquer le fondement"));
            }
        }
        if vus.len() != enfants.len() {
            return Err(invalide("indiquer la résidence de chaque enfant"));
        }
        let mut vus = std::collections::HashSet::new();
        for p in &b.payeurs {
            if !enfants.iter().any(|e| e.0 == p.eleve_id) || !vus.insert(p.eleve_id) {
                return Err(invalide(
                    "payeurs : élève inconnu dans ce foyer ou cité deux fois",
                ));
            }
            if p.payeurs.is_empty() {
                return Err(invalide("au moins un payeur est requis"));
            }
        }
        let mut verrous: Vec<Uuid> = enfants.iter().map(|e| e.0).collect();
        verrous.sort();
        for eleve in &verrous {
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_eleve_residence:' || $1::TEXT, 0))")
                .bind(eleve)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }

        // ── E-mails : chaque parent a le sien (D-014) ───────────────────────────────────────────────────────────
        let mut cites = std::collections::HashSet::new();
        for c in &b.courriels {
            let connu = personnes.iter().any(|p| p.id == c.personne_id && p.parent);
            if !connu || !cites.insert(c.personne_id) {
                return Err(invalide("e-mail : un seul par parent de ce foyer"));
            }
            let courriel = super::super::normaliser_email(&c.courriel)?;
            attribuer_acteur_tx(&mut tx, actor, "personnel", "changement_declare").await?;
            sqlx::query(
                "UPDATE ent_personne SET email = $3, updated_at = now()
                  WHERE etablissement_id = $1 AND id = $2 AND lower(btrim(COALESCE(email, ''))) <> $3",
            )
            .bind(etab)
            .bind(c.personne_id)
            .bind(&courriel)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if personnes_tx(&mut tx, etab, foyer)
            .await?
            .iter()
            .any(|p| p.parent && (p.courriel.is_none() || p.partage))
        {
            return Err(invalide(
                "chaque parent doit avoir une adresse e-mail à lui : ni absente, ni partagée avec une autre fiche",
            ));
        }

        // ── Avant de déplacer quiconque : ce que chacun payait ──────────────────────────────────────────────────
        let mut avants = Vec::with_capacity(enfants.len());
        for (eleve, _) in &enfants {
            avants.push((*eleve, avant_payeurs_tx(&mut tx, etab, *eleve).await?));
        }
        let payaient = payeurs_du_compte_tx(&mut tx, etab, foyer).await?;
        let mandat: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'actif')",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;

        // ── Nouveaux foyers et membres ──────────────────────────────────────────────────────────────────────────
        // foyers[0] : le foyer d'origine ; foyers[i] : `nouveaux[i - 1]`.
        let mut foyers = vec![foyer];
        for (g, libelle) in b.nouveaux.iter().zip(&libelles) {
            let neuf = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle, nature) VALUES ($1,$2,$3,'famille')")
                .bind(neuf)
                .bind(etab)
                .bind(libelle)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            foyers.push(neuf);
            tracer_tx(
                &mut tx,
                etab,
                actor,
                "foyer_cree",
                "Foyer créé",
                types::FOYER_CREE,
                AggregateKind::Foyer,
                neuf,
                None,
                json!({ "foyer_id": neuf, "nature": "famille", "membres": g.personnes.len(), "avec_adresse": g.adresse.is_some() }),
            )
            .await?;
            for pid in &g.personnes {
                let Some(p) = personnes.iter().find(|p| p.id == *pid) else {
                    continue;
                };
                if let (Some(mid), Some(du)) = (p.membre_id, p.membre_du) {
                    if du > effet {
                        return Err(invalide(
                            "la date d'effet précède l'entrée d'une personne dans le foyer",
                        ));
                    }
                    // Entrée le jour même : elle n'a jamais pris effet (même règle qu'un retrait du jour).
                    let sql = if du == effet {
                        "DELETE FROM ent_foyer_membre WHERE etablissement_id = $1 AND id = $2 AND du = $3"
                    } else {
                        "UPDATE ent_foyer_membre SET au = $3 WHERE etablissement_id = $1 AND id = $2"
                    };
                    let borne = if du == effet {
                        du
                    } else {
                        effet.pred_opt().unwrap_or(effet)
                    };
                    sqlx::query(sql)
                        .bind(etab)
                        .bind(mid)
                        .bind(borne)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                }
                sqlx::query("INSERT INTO ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(neuf)
                    .bind(pid)
                    .bind(effet)
                    .bind(actor)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| db_excl(e, "une personne est déjà membre d'un autre foyer à cette date"))?;
                sqlx::query(
                    "UPDATE ent_eleve_lien SET foyer_id = $4, updated_at = now()
                      WHERE etablissement_id = $1 AND personne_id = $2 AND foyer_id = $3",
                )
                .bind(etab)
                .bind(pid)
                .bind(foyer)
                .bind(neuf)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "UPDATE ent_lien_attente SET foyer_id = $4
                      WHERE etablissement_id = $1 AND personne_id = $2 AND foyer_id = $3 AND statut = 'en_attente'",
                )
                .bind(etab)
                .bind(pid)
                .bind(foyer)
                .bind(neuf)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                for (f, geste) in [(foyer, "retrait"), (neuf, "ajout")] {
                    tracer_tx(
                        &mut tx,
                        etab,
                        actor,
                        "foyer_membres_modifies",
                        "Membres d'un foyer modifiés",
                        types::FOYER_MEMBRES_MODIFIES,
                        AggregateKind::Foyer,
                        f,
                        None,
                        json!({ "foyer_id": f, "personne_id": pid, "geste": geste }),
                    )
                    .await?;
                }
            }
        }

        let mut avertissements: Vec<String> = Vec::new();

        // ── Résidences ──────────────────────────────────────────────────────────────────────────────────────────
        for r in b.residences.iter().filter(|r| r.mode != "inchangee") {
            let eleve = r.eleve_id;
            let nom = enfants
                .iter()
                .find(|e| e.0 == eleve)
                .map(|e| e.1.as_str())
                .unwrap_or_default();
            let mut homes = vec![usize::from(r.foyer)];
            if r.mode == "alternee" {
                homes.extend(r.autre_foyer.map(usize::from));
            }
            for h in &homes {
                let la: &[Uuid] = match h.checked_sub(1) {
                    None => &restants,
                    Some(i) => &b.nouveaux[i].personnes,
                };
                let objets = interdictions_tx(&mut tx, etab, eleve, la).await?;
                if objets.iter().any(|o| o == "remise" || o == "contact_eleve") {
                    return Err(EntDbError::Refus(
                        RefusMetier::Interdit,
                        "une interdiction en cours vise une personne du foyer choisi pour la résidence : voir la direction",
                    ));
                }
                if !objets.is_empty() {
                    avertissements.push(format!(
                        "{nom} : une interdiction est en cours pour une personne du foyer de résidence."
                    ));
                }
            }
            for ancienne in residences_tx(&mut tx, etab, eleve).await? {
                let (id, du, au) = (ancienne.0, ancienne.10, ancienne.11);
                if au.is_some_and(|a| a < effet) {
                    continue;
                }
                if du >= effet {
                    return Err(conflit_msg(
                        "une résidence d'un enfant commence à la date d'effet ou après : la fermer d'abord, ou choisir « inchangée »",
                    ));
                }
                sqlx::query("UPDATE ent_eleve_residence SET au = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(effet.pred_opt().unwrap_or(effet))
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                tracer_tx(
                    &mut tx,
                    etab,
                    actor,
                    "eleve_residence_changee",
                    "Résidence d'un élève fermée",
                    types::ELEVE_RESIDENCE_CHANGEE,
                    AggregateKind::Eleve,
                    eleve,
                    Some(eleve),
                    json!({ "eleve_id": eleve, "residence_id": id, "geste": "fermee" }),
                )
                .await?;
            }
            let (mode, rythme) = if r.mode == "alternee" {
                (
                    ModeResidence::Alternee,
                    r.rythme.as_ref().map(rythme_depuis_body).transpose()?,
                )
            } else {
                (ModeResidence::Principale, None)
            };
            let premiere = Residence {
                foyer_id: foyers[homes[0]],
                mode,
                rythme,
                du: effet,
                au: None,
            };
            verifier_residence(&premiere).map_err(invalide)?;
            let mut lignes = vec![premiere];
            if let Some(h) = homes.get(1) {
                let second = lignes[0].rythme.as_ref().map(complement).transpose()?;
                lignes.push(Residence {
                    foyer_id: foyers[*h],
                    mode,
                    rythme: second,
                    du: effet,
                    au: None,
                });
            }
            for ligne in &lignes {
                verifier_residence(ligne).map_err(invalide)?;
                residence_inserer_tx(&mut tx, etab, actor, eleve, ligne, &r.fondement, None)
                    .await?;
            }
        }

        // ── Adresses ────────────────────────────────────────────────────────────────────────────────────────────
        let mut changees = vec![adresse_restants.is_some()];
        for ((g, adresse), neuf) in b.nouveaux.iter().zip(&adresses).zip(foyers.iter().skip(1)) {
            changees.push(adresse.is_some());
            match adresse {
                Some(a) => {
                    adresse_ecrivable_tx(&mut tx, etab, *neuf).await?;
                    adresse_poser_tx(&mut tx, etab, actor, *neuf, "lieu_de_vie", a, effet).await?;
                    reporter_sur_les_fiches_tx(
                        &mut tx,
                        etab,
                        actor,
                        *neuf,
                        None,
                        Some(&g.personnes),
                    )
                    .await?;
                }
                None => {
                    // Sans adresse connue, la fiche ne garde pas celle du foyer quitté : le courrier irait chez l'autre.
                    attribuer_acteur_tx(&mut tx, actor, "personnel", "changement_declare").await?;
                    sqlx::query(
                        "UPDATE ent_personne SET adresse = NULL, updated_at = now()
                          WHERE etablissement_id = $1 AND id = ANY ($2) AND adresse IS NOT NULL",
                    )
                    .bind(etab)
                    .bind(&g.personnes)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    avertissements.push(
                        "Adresse protégée : aucune adresse n'est enregistrée pour ce nouveau foyer et ses fiches n'en ont plus ; \
                         les courriers passent par la direction."
                            .to_string(),
                    );
                }
            }
        }
        if let Some(a) = &adresse_restants {
            adresse_ecrivable_tx(&mut tx, etab, foyer).await?;
            let ancienne = adresse_courante_tx(&mut tx, etab, foyer).await?;
            let (nature, commune_changee) =
                adresse_poser_tx(&mut tx, etab, actor, foyer, "lieu_de_vie", a, effet).await?;
            reporter_sur_les_fiches_tx(&mut tx, etab, actor, foyer, ancienne.as_deref(), None)
                .await?;
            let effets = effet_tx(&mut tx, etab, foyer, commune_changee).await?;
            tracer_tx(
                &mut tx,
                etab,
                actor,
                "foyer_adresse_changee",
                "Adresse d'un foyer changée",
                types::FOYER_ADRESSE_CHANGEE,
                AggregateKind::Foyer,
                foyer,
                None,
                json!({ "foyer_id": foyer, "usage": "lieu_de_vie", "nature": nature, "commune_changee": commune_changee,
                        "membres": effets.membres, "eleves_residents": effets.eleves_residents }),
            )
            .await?;
        }

        // ── Payeurs : tout écrire avant de vérifier les comptes (la fratrie se juge d'un bloc) ──────────────────
        let mut redefinis: Vec<(Uuid, Vec<PayeurSaisi>)> = Vec::new();
        for saisie in &b.payeurs {
            let liens = liens_tx(&mut tx, etab, saisie.eleve_id).await?;
            let mut vus = std::collections::HashSet::new();
            let mut liste = Vec::with_capacity(saisie.payeurs.len());
            for p in &saisie.payeurs {
                if !vus.insert(p.lien_id) {
                    return Err(invalide("payeur cité deux fois"));
                }
                let Some(l) = liens.iter().find(|l| l.0 == p.lien_id) else {
                    return Err(EntDbError::Domain(DomainError::NotFound));
                };
                if !l.6 {
                    return Err(invalide("un payeur doit être rattaché à un foyer"));
                }
                if !(1..=100).contains(&p.part) {
                    return Err(invalide("part de paiement entre 1 et 100 %"));
                }
                liste.push(PayeurSaisi {
                    lien_id: p.lien_id,
                    part: p.part,
                    seul: p.seul,
                });
            }
            let noms: Vec<(Uuid, Uuid, String)> =
                liens.into_iter().map(|l| (l.0, l.1, l.2)).collect();
            ecrire_payeurs_tx(&mut tx, etab, actor, saisie.eleve_id, &liste, None, &noms).await?;
            redefinis.push((saisie.eleve_id, liste));
        }
        for (eleve, avant) in &avants {
            let redit = redefinis.iter().any(|r| r.0 == *eleve);
            apres_payeurs_tx(&mut tx, etab, *eleve, avant, false, redit).await?;
        }
        for (eleve, liste) in &redefinis {
            tracer_payeurs_tx(&mut tx, etab, actor, *eleve, liste, None).await?;
        }

        // ── Ce qui reste à faire ────────────────────────────────────────────────────────────────────────────────
        let paient = payeurs_du_compte_tx(&mut tx, etab, foyer).await?;
        if !paient.is_empty() {
            for p in personnes
                .iter()
                .filter(|p| payaient.contains(&p.id) && !paient.contains(&p.id))
            {
                avertissements.push(format!(
                    "{} ne verra plus les factures déjà émises au compte du foyer d'origine (elles y restent, inchangées).",
                    p.nom
                ));
            }
        }
        if mandat {
            avertissements.push(
                "Un mandat de prélèvement est actif sur le compte du foyer d'origine : vérifiez à qui il appartient.".to_string(),
            );
        }
        avertissements.push("Le quotient familial des foyers est à revoir.".to_string());
        let a_inviter: Vec<Uuid> = personnes
            .iter()
            .filter(|p| p.parent && p.sans_compte)
            .map(|p| p.id)
            .collect();

        let mut issus = Vec::with_capacity(foyers.len());
        for (i, id) in foyers.iter().enumerate() {
            let ids: &[Uuid] = match i.checked_sub(1) {
                None => &restants,
                Some(j) => &b.nouveaux[j].personnes,
            };
            let libelle: Option<String> = sqlx::query_scalar(
                "SELECT libelle FROM ent_foyer WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            issus.push(FoyerIssuDto {
                foyer_id: *id,
                origine: i == 0,
                libelle,
                personnes: personnes
                    .iter()
                    .filter(|p| ids.contains(&p.id))
                    .map(|p| p.nom.clone())
                    .collect(),
                adresse_changee: changees.get(i).copied().unwrap_or(false),
            });
        }
        let mut resume = Vec::with_capacity(enfants.len());
        for (eleve, nom) in &enfants {
            let Some(r) = b.residences.iter().find(|r| r.eleve_id == *eleve) else {
                continue;
            };
            let payeurs = liens_tx(&mut tx, etab, *eleve)
                .await?
                .into_iter()
                .filter(|l| l.3)
                .map(|l| PayeurResumeDto {
                    nom: l.2,
                    part: l.4.unwrap_or(0),
                    paie_seul: l.5,
                })
                .collect();
            resume.push(EnfantSepareDto {
                eleve_id: *eleve,
                nom: nom.clone(),
                mode: r.mode.clone(),
                foyer: r.foyer,
                autre_foyer: (r.mode == "alternee").then_some(r.autre_foyer).flatten(),
                payeurs,
            });
        }

        // ── Trace ───────────────────────────────────────────────────────────────────────────────────────────────
        let eleves: Vec<Uuid> = enfants.iter().map(|e| e.0).collect();
        let charge = json!({ "foyer_id": foyer, "foyers_issus": &foyers[1..], "eleves": eleves, "date_effet": effet });
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "foyer_separe",
            "Foyer séparé",
            types::FOYER_SEPARE,
            AggregateKind::Foyer,
            foyer,
            None,
            charge.clone(),
        )
        .await?;
        for eleve in &eleves {
            journal_tx(
                &mut tx,
                etab,
                Some(*eleve),
                "foyer_separe",
                "Foyer séparé",
                charge.clone(),
                false,
                actor,
            )
            .await?;
        }

        // Aperçu : la transaction est abandonnée, rien n'est écrit.
        if b.apercu {
            drop(tx);
        } else {
            commit(tx).await?;
        }
        Ok(SeparationResultatDto {
            apercu: b.apercu,
            date_effet: effet,
            foyers: issus,
            enfants: resume,
            avertissements,
            a_inviter,
        })
    }
}
