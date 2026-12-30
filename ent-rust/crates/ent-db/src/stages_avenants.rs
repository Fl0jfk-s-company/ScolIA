//! Socle 39 (stages) : **avenants** à la convention (`39_STAGES.md` §19.9 ; STG-220 à STG-224 ; NST-19).
//!
//! * Une convention signée est immuable (R-SG19). Une demande en attente **suspend** les signatures.
//! * **Avant le départ** : accepter applique les nouvelles dates ou le nouveau tuteur et renvoie le dossier
//!   à corriger ; la nouvelle version se signe entièrement (NST-19).
//! * **Après le départ** : la convention reste valable ; l'avenant est un document à signer sur papier, et
//!   rien ne change avant que l'établissement atteste l'avoir reçu signé. Seuls la date de fin et le tuteur changent.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_pdf::{rendre_document, Bloc, Contenu, Gabarit, Habillage, Meta, Signature};
use ent_types::stages_avenants::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::{charger, incrementer, journaliser};

type R<T> = Result<T, EntDbError>;

fn refus(message: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, message)
}

/// Une demande d'avenant non traitée suspend les signatures du dossier.
pub(crate) async fn avenant_en_attente(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
) -> R<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_stage_avenant WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'demande')",
    )
    .bind(etab)
    .bind(stage)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Le dossier est rouvert, annulé ou rompu : un avenant non appliqué n'a plus d'objet.
pub(crate) async fn clore_avenants_tx(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<()> {
    sqlx::query(
        "UPDATE ent_stage_avenant SET etat = 'annule', modifie_le = now()
          WHERE etablissement_id = $1 AND stage_id = $2 AND etat IN ('demande', 'a_signer')",
    )
    .bind(etab)
    .bind(stage)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

const AVENANT: &str = "SELECT v.id, v.stage_id, trim(concat_ws(' ', e.prenom, e.nom)) AS eleve,
        o.raison_sociale AS organisme, v.origine, v.nouveau_du, v.nouveau_au,
        nullif(trim(concat_ws(' ', c.prenom, c.nom)), '') AS tuteur, v.motif, v.etat, v.reponse,
        v.cree_le::date AS cree_le, v.signe_le, s.eleve_id, s.referent_personne_id
   FROM ent_stage_avenant v
   JOIN ent_stage s ON s.etablissement_id = v.etablissement_id AND s.id = v.stage_id
   JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
   LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
   LEFT JOIN ent_entreprise_contact c ON c.etablissement_id = v.etablissement_id AND c.id = v.nouveau_tuteur_contact_id";

fn dto(l: &sqlx::postgres::PgRow) -> AvenantStageDto {
    AvenantStageDto {
        id: l.get("id"),
        stage_id: l.get("stage_id"),
        eleve: l.get("eleve"),
        organisme: l.get("organisme"),
        origine: l.get("origine"),
        nouveau_du: l.get("nouveau_du"),
        nouveau_au: l.get("nouveau_au"),
        nouveau_tuteur: l.get("tuteur"),
        motif: l.get("motif"),
        etat: l.get("etat"),
        reponse: l.get("reponse"),
        cree_le: l.get("cree_le"),
        signe_le: l.get("signe_le"),
    }
}

/// Enregistre la demande (origine déjà contrôlée par l'appelant).
pub(crate) async fn creer_avenant_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    origine: &str,
    acteur: Uuid,
    b: &DemanderAvenantBody,
) -> R<Uuid> {
    let motif = b.motif.trim();
    if motif.is_empty() || motif.chars().count() > 500 {
        return Err(EntDbError::SaisieInvalide(
            "dites ce qui change et pourquoi (500 caractères au plus)",
        ));
    }
    let l = sqlx::query(
        "SELECT etat, du, au, entreprise_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let etat: String = l.get("etat");
    if !["a_signer", "signe", "en_cours"].contains(&etat.as_str()) {
        return Err(refus("un avenant ne se demande que sur une convention émise ou signée, avant la fin du stage"));
    }
    let (du, au): (Option<NaiveDate>, Option<NaiveDate>) = (l.get("du"), l.get("au"));
    let (ndu, nau) = (b.nouveau_du.or(du), b.nouveau_au.or(au));
    if ndu.zip(nau).is_some_and(|(d, f)| f < d) {
        return Err(EntDbError::SaisieInvalide(
            "les dates demandées sont inversées",
        ));
    }
    let jour = jour_etab(conn, etab).await?;
    if du.is_some_and(|d| d <= jour) && b.nouveau_du.is_some_and(|n| Some(n) != du) {
        return Err(refus(
            "le stage a commencé : la date de début ne change plus",
        ));
    }
    if let Some(t) = b.nouveau_tuteur_contact_id {
        let entreprise: Option<Uuid> = l.get("entreprise_id");
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_entreprise_contact WHERE etablissement_id = $1 AND id = $2
                              AND entreprise_id = $3 AND actif)",
        )
        .bind(etab)
        .bind(t)
        .bind(entreprise)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !ok {
            return Err(EntDbError::SaisieInvalide(
                "ce tuteur n'est pas un contact de l'organisme",
            ));
        }
    }
    let id = Uuid::new_v4();
    let r = sqlx::query(
        "INSERT INTO ent_stage_avenant (id, etablissement_id, stage_id, origine, nouveau_du, nouveau_au,
                nouveau_tuteur_contact_id, motif)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (etablissement_id, stage_id) WHERE etat IN ('demande', 'a_signer') DO NOTHING",
    )
    .bind(id)
    .bind(etab)
    .bind(stage)
    .bind(origine)
    .bind(b.nouveau_du)
    .bind(b.nouveau_au)
    .bind(b.nouveau_tuteur_contact_id)
    .bind(motif)
    .execute(&mut *conn)
    .await
    .map_err(crate::stage_repo::ecriture)?;
    if r.rows_affected() != 1 {
        return Err(refus("un avenant est déjà en cours pour ce stage"));
    }
    journaliser(
        conn,
        etab,
        stage,
        "avenant_demande",
        None,
        None,
        Some(motif),
        None,
    )
    .await?;
    evenement(
        conn,
        etab,
        "stages.avenant_demande",
        stage,
        acteur,
        serde_json::json!({ "stage_id": stage }),
    )
    .await?;
    Ok(id)
}

impl PgEnt {
    /// L'équipe (préparation ou référent du dossier), ou la famille et l'élève du dossier.
    async fn qui_avenant(&self, a: &Acteur<'_>, stage: Uuid) -> R<(&'static str, bool)> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let (eleve, referent): (Uuid, Option<Uuid>) = sqlx::query_as(
            "SELECT eleve_id, referent_personne_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        fin(tx).await?;
        if let Some(q) = self.auteur_recherche(a, eleve).await? {
            return Ok((if q == "eleve" { "eleve" } else { "famille" }, false));
        }
        let equipe = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?
            || (moi.is_some() && moi == referent);
        if !equipe {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
            .await?;
        fin(tx).await?;
        Ok(("etablissement", true))
    }

    /// STG-220, STG-221.
    pub async fn demander_avenant_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: DemanderAvenantBody,
    ) -> R<Uuid> {
        let (origine, equipe) = self.qui_avenant(a, stage).await?;
        // Le carnet des contacts n'est pas ouvert aux familles : le tuteur se désigne dans le motif.
        let b = DemanderAvenantBody {
            nouveau_tuteur_contact_id: b.nouveau_tuteur_contact_id.filter(|_| equipe),
            ..b
        };
        let mut tx = tenant(self.pool(), a.etablissement_id).await?;
        let id =
            creer_avenant_tx(&mut tx, a.etablissement_id, stage, origine, a.user_id, &b).await?;
        fin(tx).await?;
        Ok(id)
    }

    /// Les avenants d'un dossier, ou tous ceux à traiter (`stages.preparer`).
    pub async fn avenants_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Option<Uuid>,
    ) -> R<Vec<AvenantStageDto>> {
        let etab = a.etablissement_id;
        match stage {
            Some(s) => {
                self.qui_avenant(a, s).await?;
            }
            None => {
                self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
                    .await?
            }
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let lignes = sqlx::query(&format!(
            "{AVENANT} WHERE v.etablissement_id = $1
               AND (($2::uuid IS NULL AND v.etat IN ('demande', 'a_signer')) OR v.stage_id = $2)
             ORDER BY v.cree_le DESC, v.id LIMIT 200"
        ))
        .bind(etab)
        .bind(stage)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for l in &lignes {
            if stage.is_none()
                && self
                    .exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, l.get("eleve_id"))
                    .await
                    .is_err()
            {
                continue;
            }
            sortie.push(dto(l));
        }
        fin(tx).await?;
        Ok(sortie)
    }

    /// STG-222 : refuser (motif) ou accepter. Un avenant accepté que les parties ne signent pas s'abandonne de même.
    pub async fn decider_avenant_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: DeciderAvenantBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let reponse = b
            .reponse
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        if reponse.is_some_and(|r| r.chars().count() > 300) || (!b.accepter && reponse.is_none()) {
            return Err(EntDbError::SaisieInvalide(
                "indiquez le motif du refus (300 caractères au plus)",
            ));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT v.stage_id, v.etat, v.nouveau_du, s.eleve_id, s.etat AS etat_stage, s.du FROM ent_stage_avenant v
               JOIN ent_stage s ON s.etablissement_id = v.etablissement_id AND s.id = v.stage_id
              WHERE v.etablissement_id = $1 AND v.id = $2 AND v.etat IN ('demande', 'a_signer') FOR UPDATE OF v, s",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("cette demande est déjà traitée"))?;
        let (stage, eleve): (Uuid, Uuid) = (l.get("stage_id"), l.get("eleve_id"));
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
            .await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let du: Option<NaiveDate> = l.get("du");
        let parti = du.is_some_and(|d| d <= jour);
        let attend_signature = l.get::<String, _>("etat") == "a_signer";
        if b.accepter {
            if attend_signature {
                return Err(refus(
                    "cette demande est déjà acceptée : elle attend les signatures",
                ));
            }
            if !["a_signer", "signe", "en_cours"]
                .contains(&l.get::<String, _>("etat_stage").as_str())
            {
                return Err(refus(
                    "la convention de ce stage n'est plus en vigueur : refusez la demande",
                ));
            }
            // Demandé avant le départ, traité après : décaler la seule fin allongerait le stage.
            if parti
                && l.get::<Option<NaiveDate>, _>("nouveau_du")
                    .is_some_and(|n| Some(n) != du)
            {
                return Err(refus(
                    "le stage a commencé : la date de début ne change plus, refusez cette demande et faites-en une autre",
                ));
            }
        }
        let nouvel = match (b.accepter, parti) {
            (false, _) if attend_signature => "annule",
            (false, _) => "refuse",
            (true, true) => "a_signer",
            (true, false) => "applique",
        };
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        if nouvel == "applique" {
            let avant: String = l.get("etat_stage");
            sqlx::query(
                "UPDATE ent_stage s SET du = coalesce(v.nouveau_du, s.du), au = coalesce(v.nouveau_au, s.au),
                        tuteur_contact_id = coalesce(v.nouveau_tuteur_contact_id, s.tuteur_contact_id), etat = 'a_corriger'
                   FROM ent_stage_avenant v
                  WHERE v.etablissement_id = $1 AND v.id = $2 AND s.etablissement_id = $1 AND s.id = v.stage_id",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(crate::stage_repo::ecriture)?;
            crate::stages_convention::annuler_convention_tx(
                &mut tx,
                a,
                stage,
                eleve,
                "avenant accepté avant le départ",
            )
            .await?;
            incrementer(&mut tx, etab, stage).await?;
            journaliser(
                &mut tx,
                etab,
                stage,
                "avenant_applique",
                Some(&avant),
                Some("a_corriger"),
                reponse,
                personne,
            )
            .await?;
        }
        sqlx::query(
            "UPDATE ent_stage_avenant SET etat = $3, reponse = $4, decide_par_user_id = $5, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(nouvel)
        .bind(reponse)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            "stages.avenant_decide",
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// STG-224 : l'avenant papier revient signé après le départ ; il s'applique (appel, emploi du temps suivent).
    pub async fn signer_avenant_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: SignerAvenantBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT v.stage_id, s.eleve_id FROM ent_stage_avenant v
               JOIN ent_stage s ON s.etablissement_id = v.etablissement_id AND s.id = v.stage_id
              WHERE v.etablissement_id = $1 AND v.id = $2 AND v.etat = 'a_signer'
                AND s.etat IN ('signe', 'en_cours', 'termine') FOR UPDATE OF v, s",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("cet avenant n'attend pas de signature"))?;
        let (stage, eleve): (Uuid, Uuid) = (l.get("stage_id"), l.get("eleve_id"));
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
            .await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if b.signe_le > jour {
            return Err(EntDbError::SaisieInvalide(
                "la date de signature ne peut pas être future",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage s SET au = coalesce(v.nouveau_au, s.au),
                    tuteur_contact_id = coalesce(v.nouveau_tuteur_contact_id, s.tuteur_contact_id)
               FROM ent_stage_avenant v
              WHERE v.etablissement_id = $1 AND v.id = $2 AND s.etablissement_id = $1 AND s.id = v.stage_id",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(crate::stage_repo::ecriture)?;
        // R-SG13 et horaires : un avenant qui rend le dossier illégal est refusé.
        if charger(&mut tx, etab, stage)
            .await?
            .controles
            .iter()
            .any(|c| c.niveau == "bloquant")
        {
            return Err(refus("avec ces dates, le dossier ne respecte plus une règle : ouvrez-le pour voir laquelle"));
        }
        // Un stage déjà terminé que l'avenant prolonge reprend.
        sqlx::query("UPDATE ent_stage SET etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2 AND etat = 'termine' AND au >= $3")
            .bind(etab)
            .bind(stage)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        incrementer(&mut tx, etab, stage).await?;
        sqlx::query("UPDATE ent_stage_avenant SET etat = 'applique', signe_le = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(b.signe_le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "avenant_signe",
            None,
            None,
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.modifie",
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        // L'appel du jour peut déjà être pré-rempli : il suit tout de suite.
        crate::assiduite_attendus::synchroniser(&mut tx, etab, jour, &[eleve]).await?;
        fin(tx).await
    }

    /// STG-223 : le document à faire signer.
    pub async fn pdf_avenant_stage_for_actor(&self, a: &Acteur<'_>, id: Uuid) -> R<Vec<u8>> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(&format!(
            "{AVENANT} WHERE v.etablissement_id = $1 AND v.id = $2 AND v.etat = 'a_signer'"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, l.get("eleve_id"))
            .await?;
        fin(tx).await?;
        let ecole = self.nom_etablissement_document(etab).await?;
        let v = dto(&l);
        let jour = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
        let mut champs = vec![
            ("Élève".to_string(), v.eleve.clone()),
            (
                "Organisme d'accueil".to_string(),
                v.organisme.clone().unwrap_or_default(),
            ),
        ];
        if let Some(d) = v.nouveau_au {
            champs.push(("Nouvelle date de fin".to_string(), jour(d)));
        }
        if let Some(t) = v.nouveau_tuteur.clone() {
            champs.push(("Nouveau tuteur en entreprise".to_string(), t));
        }
        champs.push(("Objet".to_string(), v.motif.clone()));
        let h = Habillage::simple(&ecole);
        Ok(rendre_document(
            Meta {
                titre: "Avenant à la convention de stage".into(),
                auteur: ecole.clone(),
                creation: None,
            },
            &h,
            &Contenu {
                gabarit: Gabarit::Contrat,
                titre: "Avenant à la convention de stage".into(),
                blocs: vec![
                    Bloc::Champs(champs),
                    Bloc::Paragraphe(
                        "Les autres clauses de la convention restent inchangées. Le présent avenant prend effet quand \
                         toutes les parties l'ont signé."
                            .into(),
                    ),
                ],
                signatures: ["Le chef d'établissement", "L'organisme d'accueil", "Le responsable légal ou l'élève majeur"]
                    .iter()
                    .map(|q| Signature { qualite: (*q).to_string(), nom: None })
                    .collect(),
                ..Contenu::default()
            },
        ))
    }
}
