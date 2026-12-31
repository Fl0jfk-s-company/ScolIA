//! Socle 21, lot V4b « séances de rattrapage, sujets adaptés, partage avec l'AESH, conflits d'accompagnement »
//! (complément de V4 : EVA-259 à 261, EVA-266 à 268, CE-81, CE-84, CE-85 ; `21_EVALUATIONS.md` §23.3).
//!
//! * **Séances collectives** (EVA-259) : la vie scolaire (`absences.justifier`) ou la direction (`notes.corriger`)
//!   organise une séance (date, horaires, lieu, surveillant) et y **inscrit** des convocations de V4 en cours, toutes
//!   matières : la convocation prend la date, l'heure et le lieu de la séance par la même écriture que le déplacement de
//!   V4 (version, historique, événement). L'échéance n'est jamais repoussée ici (la prolongation reste à la direction,
//!   tracée, V3e) et une période arrêtée exige toujours l'autorisation de rattrapage (V3d F-4).
//! * **Constat du surveillant** (EVA-261, CE-81) : « composé » ou « absent », une fois, le jour de la séance ou dans les
//!   sept jours ; il n'écrit **aucune note ni aucun statut** de résultat : le professeur voit « composé, à corriger » ou
//!   « absent aussi au rattrapage » et garde ses gestes de V4 (noter, constater l'absence, reconvoquer).
//! * **Sujets** (EVA-260, EVA-266) : le professeur qui saisit dépose un sujet commun, un sujet **adapté** pour des élèves
//!   désignés, ou un sujet de rattrapage ; l'objet est hors base, servi par lien signé court après contrôle des droits :
//!   le professeur du cours ; le **surveillant** d'une séance où l'évaluation a un inscrit, **le jour même** et pour un
//!   sujet de rattrapage seulement ; l'**AESH** à qui le sujet est partagé (EVA-267), tant que dure l'accompagnement.
//!   Jamais une famille, jamais un élève : un sujet adapté n'est visible d'aucun autre élève.
//! * **Préparation et rappel** (EVA-266, CE-85) : comptes par aménagement du public, élèves qui attendent un sujet
//!   adapté ; la veille, « 1 élève a un sujet adapté prévu, aucun sujet adapté joint ». Données d'accompagnement : module
//!   santé exigé, lecture journalisée, libellés du catalogue fermé seulement (jamais le plan ni un diagnostic).
//! * **Conflits d'accompagnement** (EVA-268, CE-84) : deux évaluations qui se chevauchent (horaires de la séance de l'EDT)
//!   pour deux élèves accompagnés par le même AESH ; servis à l'AESH (les siens, évaluations annoncées), au professeur
//!   (ses cours) et à la direction.
//! * **Ordre des contrôles** (règle 5) : personnel, puis droit, puis élève visible, puis existence et état. Événements
//!   **neutres** (identifiants seulement : jamais d'élève, de genre de sujet ni de constat).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{Duration, NaiveDate, NaiveTime};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use ent_object::presign::{Disposition, LinkSpec, PresignError};
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use ent_types::evaluations_v4b::{
    PartagePossibleDto,
    AmenagementCompteDto, AnnulerSeanceBody, ConflitAccompagnementDto, ConstaterBody,
    CreerSeanceRattrapageBody, EvaluationAccompagneeDto, InscriptionDto, InscriptionProfesseurDto,
    InscrireBody, LienSujetDto, PartageDto, PartagerSujetBody, PreparationDto,
    RappelSujetAdapteDto, SeanceDetailDto, SeanceRattrapageDto, SujetAdapteAttenduDto, SujetDto,
    SujetPartageAeshDto, AMENAGEMENTS_SUJET_ADAPTE, CONSTATS_RATTRAPAGE, GENRES_SUJET,
    MAX_JOURS_CONFLITS,
};
use serde_json::json;
use sqlx::postgres::PgRow;
use sqlx::Row;
use uuid::Uuid;

use crate::cahier::FichierDepot;
use crate::evaluations::{conflit, db, introuvable, refus};
use crate::evaluations_v1::periode_eleve_tx;
use crate::evaluations_v3::AccesCours;
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Types d'événements de V4b. Charges : identifiants seulement.
pub mod types_v4b {
    pub const SEANCE_ORGANISEE: &str = "evaluations.seance_rattrapage_creee";
    pub const SEANCE_ANNULEE: &str = "evaluations.seance_rattrapage_annulee";
    pub const RATTRAPAGE_INSCRIT: &str = "evaluations.rattrapage_inscrit";
    pub const RATTRAPAGE_EFFECTUE: &str = "evaluations.rattrapage_effectue";
    pub const SUJET_DEPOSE: &str = "evaluations.sujet_depose";
    pub const SUJET_PARTAGE: &str = "evaluations.sujet_partage";
}

/// Plafond de convocations inscrites en un geste.
const MAX_INSCRIPTIONS: usize = 300;
/// Plafond de sujets actifs d'une évaluation.
const MAX_SUJETS_ACTIFS: i64 = 10;
/// Le constat du surveillant se pose le jour de la séance ou dans les jours qui suivent (oubli rattrapé), jamais avant.
const DELAI_CONSTAT_JOURS: i64 = 7;
/// Plafond de conflits rendus par une lecture (coût borné).
const MAX_CONFLITS: i64 = 500;

/// Contexte d'une évaluation, lu une fois.
struct EvalV4b {
    cours_id: Uuid,
    date_eval: NaiveDate,
    titre: String,
    ouverte: bool,
    annoncee: bool,
}

async fn charger_eval(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    evaluation_id: Uuid,
) -> Result<EvalV4b, EntDbError> {
    let r = sqlx::query(
        "SELECT e.cours_id, e.date_eval, e.titre, e.etat, (e.annoncee OR e.publiee_le IS NOT NULL) AS annoncee
           FROM eva_evaluation e
          WHERE e.etablissement_id = $1 AND e.id = $2",
    )
    .bind(etab)
    .bind(evaluation_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let etat: String = r.try_get("etat").map_err(db)?;
    Ok(EvalV4b {
        cours_id: r.try_get("cours_id").map_err(db)?,
        date_eval: r.try_get("date_eval").map_err(db)?,
        titre: r.try_get("titre").map_err(db)?,
        ouverte: etat == "ouverte",
        annoncee: r.try_get("annoncee").map_err(db)?,
    })
}

/// Élèves du public de l'évaluation à sa date (restriction comprise), triés.
async fn public_evaluation(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    evaluation_id: Uuid,
    ev: &EvalV4b,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT pu.eleve_id FROM ent_public_cours_jour($1, $2, $3) pu
          WHERE NOT EXISTS (SELECT 1 FROM eva_evaluation_restriction rr
                             WHERE rr.etablissement_id = $1 AND rr.evaluation_id = $4)
             OR EXISTS (SELECT 1 FROM eva_evaluation_restriction rr
                         WHERE rr.etablissement_id = $1 AND rr.evaluation_id = $4 AND rr.eleve_id = pu.eleve_id)
          ORDER BY pu.eleve_id",
    )
    .bind(etab)
    .bind(ev.date_eval)
    .bind(ev.cours_id)
    .bind(evaluation_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)
}

fn lieu_valide(l: Option<&str>) -> Result<Option<String>, EntDbError> {
    match l.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(x) if x.chars().count() <= 80 => Ok(Some(x.to_string())),
        Some(_) => Err(refus("lieu trop long (80 caractères au plus)")),
    }
}

fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let m = m.trim();
    let n = m.chars().count();
    if !(3..=500).contains(&n) {
        return Err(refus("motif : 3 à 500 caractères"));
    }
    Ok(m.to_string())
}

const COLONNES_SEANCE: &str = "id, jour, debut, fin, lieu, surveillant_user_id, etat, version";

fn dto_seance(r: &PgRow) -> Result<SeanceRattrapageDto, EntDbError> {
    Ok(SeanceRattrapageDto {
        id: r.try_get("id").map_err(db)?,
        jour: r.try_get("jour").map_err(db)?,
        debut: r.try_get("debut").map_err(db)?,
        fin: r.try_get("fin").map_err(db)?,
        lieu: r.try_get("lieu").map_err(db)?,
        surveillant_user_id: r.try_get("surveillant_user_id").map_err(db)?,
        etat: r.try_get("etat").map_err(db)?,
        version: r.try_get("version").map_err(db)?,
    })
}

/// Événement neutre : identifiants seulement (jamais d'élève, de constat, de genre de sujet ni de nom de fichier).
async fn evt(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    type_name: &str,
    aggregate_id: Uuid,
    payload: serde_json::Value,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    tx.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Devoir,
        aggregate_id,
        eleve_id: None,
        payload,
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

/// Le professeur peut-il lire ce qui touche l'évaluation (sujets, préparation, inscriptions) ?
fn lit_le_cours(a: &AccesCours) -> bool {
    a.prof_du_cours || a.saisie || a.corriger
}

impl PgEnt {
    // ───────────────────────── Droits ─────────────────────────

    /// Organisateur des séances de rattrapage : vie scolaire (`absences.justifier`) ou direction (`notes.corriger`).
    async fn eva_v4b_organisateur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        Self::exiger_staff(role)?;
        Ok(self
            .a_action_etablissement(etab, acteur, role, Action::AbsencesJustifier)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::NotesCorriger)
                .await?)
    }

    /// Personnel, puis droit sur le cours de l'évaluation (rien n'est révélé avant le droit).
    async fn eva_v4b_droit_evaluation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        evaluation_id: Uuid,
        jour: NaiveDate,
    ) -> Result<AccesCours, EntDbError> {
        Self::exiger_staff(role)?;
        let cours: Option<Uuid> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_scalar(
                "SELECT cours_id FROM eva_evaluation WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(evaluation_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        };
        let Some(cours) = cours else {
            return Err(introuvable());
        };
        self.eva_v4b_acces_cours(etab, acteur, role, cours, jour)
            .await
    }

    /// Droits sur un cours ; « aucun droit » n'est pas une erreur ici (un surveillant, un AESH passent par d'autres voies).
    async fn eva_v4b_acces_cours(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cours: Uuid,
        jour: NaiveDate,
    ) -> Result<AccesCours, EntDbError> {
        match self.eva_v3_acces(etab, acteur, role, cours, jour).await {
            Err(EntDbError::Forbidden) => Ok(AccesCours {
                saisie: false,
                lecture: false,
                corriger: false,
                suppleant: false,
                prof_du_cours: false,
            }),
            r => r,
        }
    }

    async fn eva_v4b_caches(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        let profil = self.profil_champs(etab, acteur, role).await?;
        self.proteges_caches(etab, role, &profil, ids).await
    }

    // ───────────────────────── Séances de rattrapage (EVA-259) ─────────────────────────

    /// Organise une séance collective de rattrapage (toutes matières).
    pub async fn eva_v4b_creer_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        body: &CreerSeanceRattrapageBody,
    ) -> Result<SeanceRattrapageDto, EntDbError> {
        if !self.eva_v4b_organisateur(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        if body.jour < jour {
            return Err(refus("la date de la séance est déjà passée"));
        }
        if body.fin <= body.debut {
            return Err(refus("la séance finit avant de commencer"));
        }
        let lieu = lieu_valide(body.lieu.as_deref())?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(s) = body.surveillant_user_id {
            // Le surveillant est un membre du PERSONNEL de cet établissement, à accès ouvert (jamais un parent, un élève,
            // un inconnu, ni un accès suspendu ou fermé).
            let r: Option<String> = sqlx::query_scalar(
                "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'",
            )
            .bind(etab)
            .bind(s)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if !r
                .as_deref()
                .and_then(Role::parse)
                .is_some_and(|x| x.is_staff())
            {
                return Err(refus(
                    "le surveillant doit être un membre du personnel de l'établissement",
                ));
            }
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(&format!(
            "INSERT INTO eva_rattrapage_seance (id, etablissement_id, jour, debut, fin, lieu, surveillant_user_id,
                                                organisee_par, modifie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)
             RETURNING {COLONNES_SEANCE}"
        ))
        .bind(id)
        .bind(etab)
        .bind(body.jour)
        .bind(body.debut)
        .bind(body.fin)
        .bind(&lieu)
        .bind(body.surveillant_user_id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            types_v4b::SEANCE_ORGANISEE,
            id,
            json!({ "seance_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        dto_seance(&r)
    }

    /// Annule une séance (motif) : ses inscriptions non constatées sont retirées ; les constats restent (des faits). Les
    /// convocations restent en cours, à la date qu'elles avaient prise : à réinscrire ou à déplacer.
    pub async fn eva_v4b_annuler_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        body: &AnnulerSeanceBody,
    ) -> Result<SeanceRattrapageDto, EntDbError> {
        if !self.eva_v4b_organisateur(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif_valide(&body.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur: Option<(String, i32)> = sqlx::query_as(
            "SELECT etat, version FROM eva_rattrapage_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((etat, version)) = cur else {
            return Err(introuvable());
        };
        if etat != "prevue" {
            return Err(conflit("séance déjà annulée"));
        }
        if version != body.version_attendue {
            return Err(conflit("la séance a changé depuis votre lecture"));
        }
        sqlx::query(
            "UPDATE eva_rattrapage_inscription SET retiree_le = now(), retiree_par = $3
              WHERE etablissement_id = $1 AND seance_id = $2 AND retiree_le IS NULL AND constat IS NULL",
        )
        .bind(etab)
        .bind(seance_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query(&format!(
            "UPDATE eva_rattrapage_seance SET etat = 'annulee', motif_annulation = $3, modifie_par = $4
              WHERE etablissement_id = $1 AND id = $2
              RETURNING {COLONNES_SEANCE}"
        ))
        .bind(etab)
        .bind(seance_id)
        .bind(&motif)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            types_v4b::SEANCE_ANNULEE,
            seance_id,
            json!({ "seance_id": seance_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        dto_seance(&r)
    }

    /// Inscrit des convocations en cours (nature « rattrapage ») à la séance. Tout ou rien.
    pub async fn eva_v4b_inscrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        seance_id: Uuid,
        body: &InscrireBody,
    ) -> Result<SeanceDetailDto, EntDbError> {
        if !self.eva_v4b_organisateur(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let ids: Vec<Uuid> = body
            .rattrapages
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() {
            return Err(refus("aucune convocation à inscrire"));
        }
        if ids.len() > MAX_INSCRIPTIONS {
            return Err(refus("trop de convocations dans une même inscription"));
        }
        // Élèves des convocations, pour la garde de visibilité (avant tout verrou ; relus sous verrou ensuite).
        let eleves: Vec<Uuid> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_scalar(
                "SELECT DISTINCT eleve_id FROM eva_rattrapage WHERE etablissement_id = $1 AND id = ANY($2)",
            )
            .bind(etab)
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let caches = self.eva_v4b_caches(etab, acteur, role, &eleves).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seance = sqlx::query(&format!(
            "SELECT {COLONNES_SEANCE} FROM eva_rattrapage_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(seance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let s = dto_seance(&seance)?;
        if s.etat != "prevue" {
            return Err(conflit("séance annulée : rien ne s'y inscrit"));
        }
        if s.jour < jour {
            return Err(refus("la séance est déjà passée"));
        }
        for rid in &ids {
            // Ordre stable (BTreeSet) : deux inscriptions croisées ne s'interbloquent pas.
            let ligne: Option<(Uuid, Uuid, String, String, NaiveDate)> = sqlx::query_as(
                "SELECT evaluation_id, eleve_id, nature, etat, echeance FROM eva_rattrapage
                  WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(rid)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some((evaluation_id, eleve_id, nature, etat, echeance)) = ligne else {
                return Err(refus("convocation introuvable"));
            };
            if caches.contains(&eleve_id) {
                return Err(refus("convocation introuvable"));
            }
            if nature != "rattrapage" {
                return Err(refus(
                    "une convocation à l'évaluation de remplacement ne s'inscrit pas à une séance collective",
                ));
            }
            if etat != "convoque" {
                return Err(conflit(
                    "seule une convocation en cours s'inscrit à une séance",
                ));
            }
            // L'échéance n'est jamais repoussée par l'inscription (la prolongation reste à la direction, tracée, V3e).
            if s.jour > echeance {
                return Err(refus(
                    "la séance est après l'échéance de la convocation : la direction doit d'abord la prolonger",
                ));
            }
            // V3d (F-4) : période de l'élève arrêtée sans rattrapage autorisé : refus, qui que soit l'auteur.
            let ouverte = periode_eleve_tx(&mut tx, etab, evaluation_id, eleve_id)
                .await?
                .is_some_and(|p| p.etat == "ouverte");
            if !ouverte {
                let autorise: bool =
                    sqlx::query_scalar("SELECT eva_rattrapage_en_vigueur($1, $2, $3)")
                        .bind(etab)
                        .bind(evaluation_id)
                        .bind(eleve_id)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db)?;
                if !autorise {
                    return Err(refus(
                        "période arrêtée pour cet élève : la direction doit d'abord autoriser le rattrapage",
                    ));
                }
            }
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM eva_rattrapage_inscription
                                 WHERE etablissement_id = $1 AND rattrapage_id = $2 AND retiree_le IS NULL)",
            )
            .bind(etab)
            .bind(rid)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja {
                return Err(conflit(
                    "cette convocation est déjà inscrite à une séance : retirer d'abord l'inscription",
                ));
            }
            // Même écriture que le déplacement de V4 : version, historique (déclencheur), événement neutre.
            sqlx::query(
                "UPDATE eva_rattrapage SET prevu_le = $3, heure = $4, lieu = $5, modifie_par = $6
                  WHERE etablissement_id = $1 AND id = $2 AND etat = 'convoque'",
            )
            .bind(etab)
            .bind(rid)
            .bind(s.jour)
            .bind(s.debut)
            .bind(&s.lieu)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO eva_rattrapage_inscription (id, etablissement_id, seance_id, rattrapage_id, inscrite_par)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(seance_id)
            .bind(rid)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            evt(
                &mut tx,
                etab,
                crate::evaluations_v4::types_v4::RATTRAPAGE_DEPLACE,
                evaluation_id,
                json!({ "evaluation_id": evaluation_id, "rattrapage_id": rid }),
                acteur,
            )
            .await?;
            evt(
                &mut tx,
                etab,
                types_v4b::RATTRAPAGE_INSCRIT,
                evaluation_id,
                json!({ "evaluation_id": evaluation_id, "rattrapage_id": rid, "seance_id": seance_id }),
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.eva_v4b_seance_for_actor(etab, acteur, role, jour, seance_id)
            .await
    }

    /// Retire une inscription non constatée (la convocation reste en cours, à la date de la séance).
    pub async fn eva_v4b_retirer_inscription_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        inscription_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !self.eva_v4b_organisateur(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur: Option<(Option<String>, bool)> = sqlx::query_as(
            "SELECT constat, retiree_le IS NOT NULL FROM eva_rattrapage_inscription
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(inscription_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((constat, retiree)) = cur else {
            return Err(introuvable());
        };
        if retiree {
            return Err(conflit("inscription déjà retirée"));
        }
        if constat.is_some() {
            return Err(conflit(
                "le surveillant a constaté : l'inscription ne se retire plus",
            ));
        }
        sqlx::query(
            "UPDATE eva_rattrapage_inscription SET retiree_le = now(), retiree_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inscription_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Séances d'une plage de dates : toutes pour l'organisateur, celles qu'il surveille pour un surveillant.
    pub async fn eva_v4b_seances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceRattrapageDto>, EntDbError> {
        let organisateur = self.eva_v4b_organisateur(etab, acteur, role).await?;
        if au < du || (au - du).num_days() > 366 {
            return Err(refus("plage de dates invalide (un an au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(&format!(
            "SELECT {COLONNES_SEANCE} FROM eva_rattrapage_seance
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND ($4 OR surveillant_user_id = $5)
              ORDER BY jour, debut, id"
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(organisateur)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        lignes.iter().map(dto_seance).collect()
    }

    /// Détail d'une séance : l'organisateur, ou le surveillant de cette séance. Les élèves cachés à l'acteur n'y
    /// figurent pas ; les aménagements ne sont servis que si le module santé est actif (lecture journalisée).
    pub async fn eva_v4b_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        _jour: NaiveDate,
        seance_id: Uuid,
    ) -> Result<SeanceDetailDto, EntDbError> {
        let organisateur = self.eva_v4b_organisateur(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seance = sqlx::query(&format!(
            "SELECT {COLONNES_SEANCE} FROM eva_rattrapage_seance WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(seance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Règle 5 : pour qui n'organise pas, une séance qu'il ne surveille pas n'existe pas (403, comme l'inconnue).
        let seance = match seance {
            Some(r) => dto_seance(&r)?,
            None if organisateur => return Err(introuvable()),
            None => return Err(EntDbError::Forbidden),
        };
        if !organisateur && seance.surveillant_user_id != Some(acteur) {
            return Err(EntDbError::Forbidden);
        }
        let lignes = sqlx::query(
            "SELECT i.id, i.rattrapage_id, r.evaluation_id, r.eleve_id, e.titre, m.libelle AS matiere, i.constat,
                    EXISTS (SELECT 1 FROM eva_sujet sj
                             WHERE sj.etablissement_id = i.etablissement_id AND sj.evaluation_id = r.evaluation_id
                               AND sj.genre = 'rattrapage' AND sj.retire_le IS NULL) AS sujet_depose
               FROM eva_rattrapage_inscription i
               JOIN eva_rattrapage r ON r.etablissement_id = i.etablissement_id AND r.id = i.rattrapage_id
               JOIN eva_evaluation e ON e.etablissement_id = r.etablissement_id AND e.id = r.evaluation_id
               JOIN ent_cours c ON c.etablissement_id = e.etablissement_id AND c.id = e.cours_id
               LEFT JOIN ent_matiere m ON m.etablissement_id = e.etablissement_id AND m.id = coalesce(e.matiere_id, c.matiere_id)
              WHERE i.etablissement_id = $1 AND i.seance_id = $2 AND i.retiree_le IS NULL
              ORDER BY r.eleve_id, e.titre, i.id",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let tous: Vec<Uuid> = lignes
            .iter()
            .map(|l| l.try_get::<Uuid, _>("eleve_id"))
            .collect::<Result<BTreeSet<_>, _>>()
            .map_err(db)?
            .into_iter()
            .collect();
        let caches = self.eva_v4b_caches(etab, acteur, role, &tous).await?;
        let sante = self.module_sante_actif(etab).await?;
        let mut amenagements: HashMap<Uuid, Vec<String>> = HashMap::new();
        if sante {
            let visibles: Vec<Uuid> = tous
                .iter()
                .copied()
                .filter(|e| !caches.contains(e))
                .collect();
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let codes: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT a.eleve_id, a.code FROM ent_amenagement a
                  WHERE a.etablissement_id = $1 AND a.eleve_id = ANY($2) AND a.actif AND a.retire_at IS NULL
                    AND a.portee IN ('examen', 'les_deux')
                    AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                  ORDER BY a.eleve_id, a.code",
            )
            .bind(etab)
            .bind(&visibles)
            .bind(seance.jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            for (eleve, code) in codes {
                // Un code hors du catalogue fermé n'est jamais montré.
                if let Some(c) = crate::accompagnement::amenagement_du_catalogue(&code) {
                    amenagements
                        .entry(eleve)
                        .or_default()
                        .push(c.libelle.to_string());
                }
            }
            for eleve in amenagements.keys() {
                self.tracer_acces_sensible(
                    etab,
                    acteur,
                    role,
                    Some(*eleve),
                    "evaluations",
                    "consultation_amenagements",
                    "Consultation des aménagements d'une séance de rattrapage",
                )
                .await?;
            }
        }
        let mut inscriptions = Vec::new();
        for l in &lignes {
            let eleve_id: Uuid = l.try_get("eleve_id").map_err(db)?;
            if caches.contains(&eleve_id) {
                continue;
            }
            inscriptions.push(InscriptionDto {
                id: l.try_get("id").map_err(db)?,
                rattrapage_id: l.try_get("rattrapage_id").map_err(db)?,
                evaluation_id: l.try_get("evaluation_id").map_err(db)?,
                eleve_id,
                titre_evaluation: l.try_get("titre").map_err(db)?,
                matiere: l.try_get("matiere").map_err(db)?,
                constat: l.try_get("constat").map_err(db)?,
                sujet_depose: l.try_get("sujet_depose").map_err(db)?,
                amenagements: amenagements.get(&eleve_id).cloned().unwrap_or_default(),
            });
        }
        Ok(SeanceDetailDto {
            seance,
            inscriptions,
            amenagements_masques: !sante,
        })
    }

    /// EVA-261 : le surveillant (ou l'organisateur) constate « composé » ou « absent », une fois, le jour de la séance ou
    /// dans les sept jours. Aucune note, aucun statut de résultat n'est écrit.
    pub async fn eva_v4b_constater_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        inscription_id: Uuid,
        body: &ConstaterBody,
    ) -> Result<(), EntDbError> {
        let organisateur = self.eva_v4b_organisateur(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let ligne: Option<(
            Uuid,
            Uuid,
            Uuid,
            Option<String>,
            bool,
            NaiveDate,
            String,
            Option<Uuid>,
            String,
            NaiveDate,
        )> = sqlx::query_as(
            "SELECT i.rattrapage_id, r.evaluation_id, r.eleve_id, i.constat, i.retiree_le IS NOT NULL, s.jour, s.etat,
                    s.surveillant_user_id, r.etat, r.prevu_le
               FROM eva_rattrapage_inscription i
               JOIN eva_rattrapage_seance s ON s.etablissement_id = i.etablissement_id AND s.id = i.seance_id
               JOIN eva_rattrapage r ON r.etablissement_id = i.etablissement_id AND r.id = i.rattrapage_id
              WHERE i.etablissement_id = $1 AND i.id = $2
              FOR UPDATE OF i",
        )
        .bind(etab)
        .bind(inscription_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((
            rattrapage_id,
            evaluation_id,
            eleve_id,
            constat,
            retiree,
            s_jour,
            s_etat,
            surveillant,
            r_etat,
            r_prevu_le,
        )) = ligne
        else {
            return Err(if organisateur {
                introuvable()
            } else {
                EntDbError::Forbidden
            });
        };
        if !organisateur && surveillant != Some(acteur) {
            return Err(EntDbError::Forbidden);
        }
        tx.commit().await.map_err(db)?;
        self.exiger_eleve_visible(etab, acteur, role, eleve_id)
            .await?;
        let c = body.constat.trim();
        if !CONSTATS_RATTRAPAGE.contains(&c) {
            return Err(refus("constat inconnu (« compose » ou « absent »)"));
        }
        if retiree || s_etat != "prevue" {
            return Err(conflit("inscription retirée ou séance annulée"));
        }
        // La convocation a pu être déplacée, notée ou annulée par V4 après l'inscription : le constat serait faux.
        if r_etat != "convoque" || r_prevu_le != s_jour {
            return Err(conflit(
                "la convocation a été déplacée, notée ou annulée depuis l'inscription : retirer l'inscription",
            ));
        }
        if constat.is_some() {
            return Err(conflit("le constat est déjà posé"));
        }
        if jour < s_jour {
            return Err(refus("la séance n'a pas encore eu lieu"));
        }
        if jour > s_jour + Duration::days(DELAI_CONSTAT_JOURS) {
            return Err(refus(
                "constat trop tardif (sept jours au plus après la séance)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE eva_rattrapage_inscription SET constat = $3, constate_par = $4, constate_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND constat IS NULL AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(inscription_id)
        .bind(c)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("l'inscription a changé depuis votre lecture"));
        }
        evt(
            &mut tx,
            etab,
            types_v4b::RATTRAPAGE_EFFECTUE,
            evaluation_id,
            json!({ "evaluation_id": evaluation_id, "rattrapage_id": rattrapage_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// CE-81, côté professeur : les convocations de son évaluation inscrites à une séance, et leur constat.
    pub async fn eva_v4b_inscriptions_evaluation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
    ) -> Result<Vec<InscriptionProfesseurDto>, EntDbError> {
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        if !lit_le_cours(&acces) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT r.id AS rattrapage_id, r.eleve_id, r.etat, s.id AS seance_id, s.jour, s.debut, s.lieu, i.constat
               FROM eva_rattrapage_inscription i
               JOIN eva_rattrapage_seance s ON s.etablissement_id = i.etablissement_id AND s.id = i.seance_id
               JOIN eva_rattrapage r ON r.etablissement_id = i.etablissement_id AND r.id = i.rattrapage_id
              WHERE i.etablissement_id = $1 AND r.evaluation_id = $2 AND i.retiree_le IS NULL
              ORDER BY s.jour, s.debut, r.eleve_id, i.id",
        )
        .bind(etab)
        .bind(evaluation_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let eleves: Vec<Uuid> = lignes
            .iter()
            .map(|l| l.try_get::<Uuid, _>("eleve_id"))
            .collect::<Result<_, _>>()
            .map_err(db)?;
        let caches = self.eva_v4b_caches(etab, acteur, role, &eleves).await?;
        let mut out = Vec::new();
        for l in &lignes {
            let eleve_id: Uuid = l.try_get("eleve_id").map_err(db)?;
            if caches.contains(&eleve_id) {
                continue;
            }
            let etat: String = l.try_get("etat").map_err(db)?;
            let constat: Option<String> = l.try_get("constat").map_err(db)?;
            let en_cours = etat == "convoque";
            out.push(InscriptionProfesseurDto {
                rattrapage_id: l.try_get("rattrapage_id").map_err(db)?,
                eleve_id,
                seance_id: l.try_get("seance_id").map_err(db)?,
                jour: l.try_get("jour").map_err(db)?,
                debut: l.try_get("debut").map_err(db)?,
                lieu: l.try_get("lieu").map_err(db)?,
                a_corriger: en_cours && constat.as_deref() == Some("compose"),
                reconvocation_proposee: constat.as_deref() == Some("absent")
                    && (en_cours || etat == "absent_justifie"),
                constat,
            });
        }
        Ok(out)
    }

    // ───────────────────────── Sujets (EVA-260, EVA-266) ─────────────────────────

    /// Dépose un sujet (commun, adapté pour des élèves désignés, de rattrapage) : le professeur qui saisit.
    #[allow(clippy::too_many_arguments)]
    pub async fn eva_v4b_deposer_sujet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
        genre: &str,
        eleves: &[Uuid],
        fichier: &FichierDepot,
    ) -> Result<SujetDto, EntDbError> {
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        if !acces.saisie {
            return Err(EntDbError::Forbidden);
        }
        let genre = GENRES_SUJET
            .iter()
            .copied()
            .find(|g| *g == genre.trim())
            .ok_or(refus("genre de sujet inconnu (commun, adapte, rattrapage)"))?;
        let eleves: Vec<Uuid> = eleves
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        match (genre, eleves.is_empty()) {
            ("adapte", true) => return Err(refus("un sujet adapté désigne au moins un élève")),
            ("adapte", false) => {}
            (_, false) => return Err(refus("seul un sujet adapté désigne des élèves")),
            _ => {}
        }
        if eleves.len() > MAX_INSCRIPTIONS {
            return Err(refus("trop d'élèves désignés"));
        }
        let caches = self.eva_v4b_caches(etab, acteur, role, &eleves).await?;
        // D2 : signature binaire, liste blanche, nom assaini ; le type retenu est celui des octets.
        let valide = self
            .politique_fichiers()
            .valider(
                UsageFichier::PieceCahier,
                &fichier.nom,
                Some(&fichier.mime_type),
                &fichier.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ev = charger_eval(&mut tx, etab, evaluation_id).await?;
        if !ev.ouverte {
            return Err(conflit("évaluation annulée : aucun sujet ne s'y dépose"));
        }
        if !eleves.is_empty() {
            let public: HashSet<Uuid> = public_evaluation(&mut tx, etab, evaluation_id, &ev)
                .await?
                .into_iter()
                .collect();
            if eleves
                .iter()
                .any(|e| caches.contains(e) || !public.contains(e))
            {
                return Err(refus(
                    "élève introuvable ou non concerné par cette évaluation",
                ));
            }
        }
        // Verrou de l'évaluation : deux dépôts simultanés ne dépassent pas le plafond.
        sqlx::query(
            "SELECT 1 FROM eva_evaluation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(evaluation_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM eva_sujet WHERE etablissement_id = $1 AND evaluation_id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(evaluation_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= MAX_SUJETS_ACTIFS {
            return Err(conflit(
                "nombre maximal de sujets atteint pour cette évaluation",
            ));
        }
        let id = Uuid::new_v4();
        let key = ObjectStore::key_for(etab, "evaluations", id, valide.extension);
        let taille =
            i64::try_from(fichier.contenu.len()).map_err(|_| refus("fichier trop gros"))?;
        sqlx::query(
            "INSERT INTO eva_sujet (id, etablissement_id, evaluation_id, genre, nom, mime_type, taille_octets, storage_key,
                                    depose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(evaluation_id)
        .bind(genre)
        .bind(&valide.nom)
        .bind(valide.mime)
        .bind(taille)
        .bind(&key)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for e in &eleves {
            sqlx::query(
                "INSERT INTO eva_sujet_eleve (etablissement_id, sujet_id, eleve_id) VALUES ($1, $2, $3)",
            )
            .bind(etab)
            .bind(id)
            .bind(e)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let info = self.objet_put(&key, &fichier.contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
        evt(
            &mut tx,
            etab,
            types_v4b::SUJET_DEPOSE,
            evaluation_id,
            json!({ "evaluation_id": evaluation_id, "sujet_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SujetDto {
            id,
            evaluation_id,
            genre: genre.to_string(),
            nom: valide.nom.clone(),
            mime_type: valide.mime.to_string(),
            taille_octets: taille,
            eleves,
            depose_par: acteur,
        })
    }

    /// Retire un sujet (retrait logique : il n'est plus servi ni compté ; ses partages ne donnent plus accès).
    pub async fn eva_v4b_retirer_sujet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        sujet_id: Uuid,
    ) -> Result<(), EntDbError> {
        let (evaluation_id, _, retire) = self
            .eva_v4b_sujet_ou_refus(etab, acteur, role, sujet_id)
            .await?;
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        if !acces.saisie {
            return Err(EntDbError::Forbidden);
        }
        if retire {
            return Err(conflit("sujet déjà retiré"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE eva_sujet SET retire_le = now(), retire_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(sujet_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("sujet déjà retiré"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Sujet connu : (évaluation, genre, retiré). Règle 5 : un sujet inconnu est « introuvable » pour la direction,
    /// « interdit » pour les autres (son existence ne se devine pas).
    async fn eva_v4b_sujet_ou_refus(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sujet_id: Uuid,
    ) -> Result<(Uuid, String, bool), EntDbError> {
        Self::exiger_staff(role)?;
        let ligne: Option<(Uuid, String, bool)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as(
                "SELECT evaluation_id, genre, retire_le IS NOT NULL FROM eva_sujet WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(sujet_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        };
        match ligne {
            Some(l) => Ok(l),
            None if self
                .a_action_etablissement(etab, acteur, role, Action::NotesCorriger)
                .await? =>
            {
                Err(introuvable())
            }
            None => Err(EntDbError::Forbidden),
        }
    }

    /// Sujets actifs de l'évaluation (le professeur du cours, la direction).
    pub async fn eva_v4b_sujets_evaluation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
    ) -> Result<Vec<SujetDto>, EntDbError> {
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        if !lit_le_cours(&acces) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT s.id, s.genre, s.nom, s.mime_type, s.taille_octets, s.depose_par,
                    coalesce(array_agg(se.eleve_id ORDER BY se.eleve_id) FILTER (WHERE se.eleve_id IS NOT NULL), '{}') AS eleves
               FROM eva_sujet s
               LEFT JOIN eva_sujet_eleve se ON se.etablissement_id = s.etablissement_id AND se.sujet_id = s.id
              WHERE s.etablissement_id = $1 AND s.evaluation_id = $2 AND s.retire_le IS NULL
              GROUP BY s.id
              ORDER BY s.depose_le, s.id",
        )
        .bind(etab)
        .bind(evaluation_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let tous: Vec<Uuid> = lignes
            .iter()
            .map(|l| l.try_get::<Vec<Uuid>, _>("eleves"))
            .collect::<Result<Vec<_>, _>>()
            .map_err(db)?
            .into_iter()
            .flatten()
            .collect();
        let caches = self.eva_v4b_caches(etab, acteur, role, &tous).await?;
        // Les destinataires d'un sujet adapté sont une donnée d'accompagnement (registre) : module santé exigé (F-8 de V4).
        let sante = self.module_sante_actif(etab).await?;
        lignes
            .iter()
            .map(|l| {
                let eleves: Vec<Uuid> = l.try_get("eleves").map_err(db)?;
                Ok(SujetDto {
                    id: l.try_get("id").map_err(db)?,
                    evaluation_id,
                    genre: l.try_get("genre").map_err(db)?,
                    nom: l.try_get("nom").map_err(db)?,
                    mime_type: l.try_get("mime_type").map_err(db)?,
                    taille_octets: l.try_get("taille_octets").map_err(db)?,
                    eleves: if sante {
                        eleves.into_iter().filter(|e| !caches.contains(e)).collect()
                    } else {
                        Vec::new()
                    },
                    depose_par: l.try_get("depose_par").map_err(db)?,
                })
            })
            .collect()
    }

    /// Lien signé court vers un sujet, après contrôle des droits : le professeur du cours (et la direction) ; le
    /// surveillant d'une séance du **jour** où l'évaluation a un inscrit (sujet de rattrapage seulement) ; l'AESH à qui
    /// le sujet est partagé, tant que dure l'accompagnement, pour une évaluation annoncée.
    pub async fn eva_v4b_lien_sujet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        sujet_id: Uuid,
    ) -> Result<LienSujetDto, EntDbError> {
        if !self.presigner().is_enabled() {
            return Err(EntDbError::LiensIndisponibles);
        }
        let (evaluation_id, genre, retire) = self
            .eva_v4b_sujet_ou_refus(etab, acteur, role, sujet_id)
            .await?;
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ev = charger_eval(&mut tx, etab, evaluation_id).await?;
        let mut eleve_trace: Option<Uuid> = None;
        // Professeur du cours, ou surveillant d'une séance du jour où l'évaluation est inscrite (sujet de rattrapage).
        let autorise = if lit_le_cours(&acces)
            || (genre == "rattrapage"
                && sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM eva_rattrapage_inscription i
                                  JOIN eva_rattrapage_seance s ON s.etablissement_id = i.etablissement_id AND s.id = i.seance_id
                                  JOIN eva_rattrapage r ON r.etablissement_id = i.etablissement_id AND r.id = i.rattrapage_id
                                 WHERE i.etablissement_id = $1 AND r.evaluation_id = $2 AND i.retiree_le IS NULL
                                   AND s.etat = 'prevue' AND s.jour = $3 AND s.surveillant_user_id = $4)",
            )
            .bind(etab)
            .bind(evaluation_id)
            .bind(jour)
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?)
        {
            true
        } else {
            // AESH : partage actif, accompagnement en cours CE JOUR (fin d'accompagnement = fin d'accès), évaluation annoncée.
            let eleve: Option<Uuid> = sqlx::query_scalar(
                "SELECT p.eleve_id FROM eva_sujet_partage p
                  WHERE p.etablissement_id = $1 AND p.sujet_id = $2 AND p.aesh_user_id = $3 AND p.retire_le IS NULL
                    AND EXISTS (SELECT 1 FROM ent_aesh_affectation af
                                 WHERE af.etablissement_id = p.etablissement_id AND af.eleve_id = p.eleve_id
                                   AND af.aesh_user_id = p.aesh_user_id
                                   AND af.date_debut <= $4 AND (af.date_fin IS NULL OR af.date_fin >= $4))
                  ORDER BY p.partage_le, p.id
                  LIMIT 1",
            )
            .bind(etab)
            .bind(sujet_id)
            .bind(acteur)
            .bind(jour)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            eleve_trace = eleve;
            // Module santé relu à chaque lien : fermé après le partage, l'AESH n'ouvre plus le sujet.
            eleve.is_some() && ev.annoncee && self.module_sante_actif(etab).await?
        };
        if !autorise {
            return Err(EntDbError::Forbidden);
        }
        if let Some(e) = eleve_trace {
            tx.commit().await.map_err(db)?;
            self.exiger_eleve_visible(etab, acteur, role, e).await?;
            tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        }
        if retire || !ev.ouverte {
            return Err(introuvable());
        }
        let (nom, mime, key): (String, String, String) = sqlx::query_as(
            "SELECT nom, mime_type, storage_key FROM eva_sujet WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(sujet_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let link = self
            .presigner()
            .issue(
                &LinkSpec {
                    key: key.clone(),
                    user_id: acteur,
                    etablissement_id: etab,
                    disposition: Disposition::Attachment,
                    filename: nom,
                    mime,
                },
                ent_object::presign::now_unix(),
            )
            .map_err(|e| match e {
                PresignError::Disabled => EntDbError::LiensIndisponibles,
                _ => EntDbError::FichierAbsent,
            })?;
        if !self.objet_existe(&key).await? {
            return Err(EntDbError::FichierAbsent);
        }
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            eleve_trace,
            "evaluations",
            "telechargement_sujet",
            "Téléchargement d'un sujet d'évaluation",
        )
        .await?;
        Ok(LienSujetDto {
            url: link.url,
            expires_at: link.expires_at,
        })
    }

    // ───────────────────────── Partage avec l'AESH (EVA-267) ─────────────────────────

    /// Partage un sujet avec l'AESH d'un élève, avant l'évaluation (annoncée). Pour un sujet adapté, l'élève en est
    /// destinataire. Donnée d'accompagnement : module santé exigé.
    /// Qui accompagne les élèves concernés par ce sujet, aujourd'hui et le jour de l'évaluation (EVA-267).
    pub async fn eva_v4b_partages_possibles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        sujet_id: Uuid,
    ) -> Result<Vec<PartagePossibleDto>, EntDbError> {
        let (evaluation_id, genre, _) = self
            .eva_v4b_sujet_ou_refus(etab, acteur, role, sujet_id)
            .await?;
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        if !acces.saisie {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_module_sante(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ev = charger_eval(&mut tx, etab, evaluation_id).await?;
        let mut public: Vec<Uuid> = public_evaluation(&mut tx, etab, evaluation_id, &ev)
            .await?
            .into_iter()
            .collect();
        if genre == "adapte" {
            let destinataires: Vec<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM eva_sujet_eleve WHERE etablissement_id = $1 AND sujet_id = $2",
            )
            .bind(etab)
            .bind(sujet_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            public.retain(|e| destinataires.contains(e));
        }
        let lignes: Vec<(Uuid, String, Uuid, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT DISTINCT e.id, btrim(e.prenom || ' ' || e.nom), af.aesh_user_id,
                    coalesce(nullif(btrim(u.display_name), ''), u.email),
                    (SELECT p.id FROM eva_sujet_partage p
                      WHERE p.etablissement_id = $1 AND p.sujet_id = $2 AND p.eleve_id = e.id
                        AND p.aesh_user_id = af.aesh_user_id AND p.retire_le IS NULL LIMIT 1)
               FROM ent_aesh_affectation af
               JOIN ent_eleve e ON e.id = af.eleve_id AND e.etablissement_id = af.etablissement_id
               JOIN ent_user u ON u.id = af.aesh_user_id
              WHERE af.etablissement_id = $1 AND af.eleve_id = ANY($3)
                AND af.date_debut <= $4 AND (af.date_fin IS NULL OR af.date_fin >= $4)
                AND af.date_debut <= $5 AND (af.date_fin IS NULL OR af.date_fin >= $5)
              ORDER BY 2, 4",
        )
        .bind(etab)
        .bind(sujet_id)
        .bind(&public)
        .bind(jour)
        .bind(ev.date_eval)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut possibles = Vec::new();
        for (eleve_id, eleve, aesh_user_id, aesh, partage_id) in lignes {
            if self
                .exiger_eleve_visible(etab, acteur, role, eleve_id)
                .await
                .is_ok()
            {
                possibles.push(PartagePossibleDto {
                    eleve_id,
                    eleve,
                    aesh_user_id,
                    aesh,
                    partage_id,
                });
            }
        }
        Ok(possibles)
    }

    pub async fn eva_v4b_partager_sujet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        sujet_id: Uuid,
        body: &PartagerSujetBody,
    ) -> Result<PartageDto, EntDbError> {
        let (evaluation_id, genre, retire) = self
            .eva_v4b_sujet_ou_refus(etab, acteur, role, sujet_id)
            .await?;
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        if !acces.saisie {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, body.eleve_id)
            .await?;
        self.exiger_module_sante(etab).await?;
        if retire {
            return Err(conflit("sujet retiré"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ev = charger_eval(&mut tx, etab, evaluation_id).await?;
        if !ev.ouverte {
            return Err(conflit("évaluation annulée"));
        }
        if !ev.annoncee {
            return Err(refus(
                "annoncer d'abord l'évaluation : l'AESH ne connaît que les évaluations annoncées",
            ));
        }
        if ev.date_eval < jour {
            return Err(refus("l'évaluation est passée : rien à partager"));
        }
        let public = public_evaluation(&mut tx, etab, evaluation_id, &ev).await?;
        if !public.contains(&body.eleve_id) {
            return Err(refus(
                "élève introuvable ou non concerné par cette évaluation",
            ));
        }
        if genre == "adapte" {
            let destinataire: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM eva_sujet_eleve WHERE etablissement_id = $1 AND sujet_id = $2 AND eleve_id = $3)",
            )
            .bind(etab)
            .bind(sujet_id)
            .bind(body.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !destinataire {
                return Err(refus("ce sujet adapté n'est pas destiné à cet élève"));
            }
        }
        // L'AESH accompagne l'élève aujourd'hui ET le jour de l'évaluation.
        let accompagne: bool = sqlx::query_scalar(
            "SELECT bool_and(EXISTS (SELECT 1 FROM ent_aesh_affectation af
                                      WHERE af.etablissement_id = $1 AND af.eleve_id = $2 AND af.aesh_user_id = $3
                                        AND af.date_debut <= d AND (af.date_fin IS NULL OR af.date_fin >= d)))
               FROM unnest(ARRAY[$4::date, $5::date]) AS d",
        )
        .bind(etab)
        .bind(body.eleve_id)
        .bind(body.aesh_user_id)
        .bind(jour)
        .bind(ev.date_eval)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !accompagne {
            return Err(refus(
                "cette personne n'accompagne pas l'élève à cette date",
            ));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM eva_sujet_partage
                             WHERE etablissement_id = $1 AND sujet_id = $2 AND eleve_id = $3 AND aesh_user_id = $4
                               AND retire_le IS NULL)",
        )
        .bind(etab)
        .bind(sujet_id)
        .bind(body.eleve_id)
        .bind(body.aesh_user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit(
                "ce sujet est déjà partagé avec cet AESH pour cet élève",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO eva_sujet_partage (id, etablissement_id, sujet_id, eleve_id, aesh_user_id, partage_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(sujet_id)
        .bind(body.eleve_id)
        .bind(body.aesh_user_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            types_v4b::SUJET_PARTAGE,
            evaluation_id,
            json!({ "evaluation_id": evaluation_id, "sujet_id": sujet_id, "partage_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PartageDto {
            id,
            sujet_id,
            eleve_id: body.eleve_id,
            aesh_user_id: body.aesh_user_id,
        })
    }

    /// Retire un partage : son auteur, ou qui saisit sur le cours.
    pub async fn eva_v4b_retirer_partage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        partage_id: Uuid,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        let ligne: Option<(Uuid, Uuid, bool)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as(
                "SELECT s.evaluation_id, p.partage_par, p.retire_le IS NOT NULL
                   FROM eva_sujet_partage p
                   JOIN eva_sujet s ON s.etablissement_id = p.etablissement_id AND s.id = p.sujet_id
                  WHERE p.etablissement_id = $1 AND p.id = $2",
            )
            .bind(etab)
            .bind(partage_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        };
        let Some((evaluation_id, partage_par, retire)) = ligne else {
            return Err(EntDbError::Forbidden);
        };
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        // L'auteur du partage, qui saisit sur le cours, ou la direction (`notes.corriger`) retirent un partage.
        if !(partage_par == acteur || acces.saisie || acces.corriger) {
            return Err(EntDbError::Forbidden);
        }
        if retire {
            return Err(conflit("partage déjà retiré"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE eva_sujet_partage SET retire_le = now(), retire_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(partage_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ce que voit l'AESH : les sujets qui lui sont partagés, pour ses élèves en cours d'accompagnement, évaluations
    /// annoncées et non annulées, sujets non retirés.
    pub async fn eva_v4b_sujets_aesh_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<SujetPartageAeshDto>, EntDbError> {
        Self::exiger_staff(role)?;
        // F-8 de V4 : un partage AESH est une donnée d'accompagnement ; module santé fermé, il n'existe plus.
        if !self.module_sante_actif(etab).await? {
            return Ok(Vec::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT p.id AS partage_id, s.id AS sujet_id, e.id AS evaluation_id, p.eleve_id, e.date_eval, e.titre, s.nom
               FROM eva_sujet_partage p
               JOIN eva_sujet s ON s.etablissement_id = p.etablissement_id AND s.id = p.sujet_id
               JOIN eva_evaluation e ON e.etablissement_id = s.etablissement_id AND e.id = s.evaluation_id
              WHERE p.etablissement_id = $1 AND p.aesh_user_id = $2 AND p.retire_le IS NULL AND s.retire_le IS NULL
                AND e.etat = 'ouverte' AND (e.annoncee OR e.publiee_le IS NOT NULL)
                AND EXISTS (SELECT 1 FROM ent_aesh_affectation af
                             WHERE af.etablissement_id = p.etablissement_id AND af.eleve_id = p.eleve_id
                               AND af.aesh_user_id = p.aesh_user_id
                               AND af.date_debut <= $3 AND (af.date_fin IS NULL OR af.date_fin >= $3))
              ORDER BY e.date_eval, e.titre, p.id",
        )
        .bind(etab)
        .bind(acteur)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let eleves: Vec<Uuid> = lignes
            .iter()
            .map(|l| l.try_get::<Uuid, _>("eleve_id"))
            .collect::<Result<_, _>>()
            .map_err(db)?;
        let caches = self.eva_v4b_caches(etab, acteur, role, &eleves).await?;
        let mut out = Vec::new();
        for l in &lignes {
            let eleve_id: Uuid = l.try_get("eleve_id").map_err(db)?;
            if caches.contains(&eleve_id) {
                continue;
            }
            out.push(SujetPartageAeshDto {
                partage_id: l.try_get("partage_id").map_err(db)?,
                sujet_id: l.try_get("sujet_id").map_err(db)?,
                evaluation_id: l.try_get("evaluation_id").map_err(db)?,
                eleve_id,
                date_eval: l.try_get("date_eval").map_err(db)?,
                titre_evaluation: l.try_get("titre").map_err(db)?,
                nom: l.try_get("nom").map_err(db)?,
            });
        }
        Ok(out)
    }

    // ───────────────────────── Préparation et rappel (EVA-266, CE-85) ─────────────────────────

    /// Aménagements (portée examen) des élèves visibles du public, à la date de l'évaluation : (élève, code du catalogue).
    async fn eva_v4b_amenagements_public(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        evaluation_id: Uuid,
    ) -> Result<(EvalV4b, Vec<Uuid>, Vec<(Uuid, String)>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ev = charger_eval(&mut tx, etab, evaluation_id).await?;
        let public = public_evaluation(&mut tx, etab, evaluation_id, &ev).await?;
        tx.commit().await.map_err(db)?;
        let caches = self.eva_v4b_caches(etab, acteur, role, &public).await?;
        let visibles: Vec<Uuid> = public.into_iter().filter(|e| !caches.contains(e)).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let codes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT a.eleve_id, a.code FROM ent_amenagement a
              WHERE a.etablissement_id = $1 AND a.eleve_id = ANY($2) AND a.actif AND a.retire_at IS NULL
                AND a.portee IN ('examen', 'les_deux')
                AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
              ORDER BY a.eleve_id, a.code",
        )
        .bind(etab)
        .bind(&visibles)
        .bind(ev.date_eval)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Un code hors du catalogue fermé n'existe pas ici.
        let codes = codes
            .into_iter()
            .filter(|(_, c)| crate::accompagnement::amenagement_du_catalogue(c).is_some())
            .collect();
        Ok((ev, visibles, codes))
    }

    /// Élèves (parmi `attendus`) qui ont un sujet adapté actif joint à l'évaluation.
    async fn eva_v4b_sujets_adaptes_joints(
        &self,
        etab: Uuid,
        evaluation_id: Uuid,
        attendus: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT se.eleve_id FROM eva_sujet_eleve se
               JOIN eva_sujet s ON s.etablissement_id = se.etablissement_id AND s.id = se.sujet_id
              WHERE se.etablissement_id = $1 AND s.evaluation_id = $2 AND s.genre = 'adapte' AND s.retire_le IS NULL
                AND se.eleve_id = ANY($3)",
        )
        .bind(etab)
        .bind(evaluation_id)
        .bind(attendus)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().collect())
    }

    /// EVA-266 : résumé des aménagements du public, à préparer (professeur du cours, direction). Module santé exigé,
    /// lecture journalisée élève par élève.
    pub async fn eva_v4b_preparation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
    ) -> Result<PreparationDto, EntDbError> {
        let acces = self
            .eva_v4b_droit_evaluation(etab, acteur, role, evaluation_id, jour)
            .await?;
        if !lit_le_cours(&acces) {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_module_sante(etab).await?;
        let (ev, visibles, codes) = self
            .eva_v4b_amenagements_public(etab, acteur, role, evaluation_id)
            .await?;
        let mut comptes: BTreeMap<String, BTreeSet<Uuid>> = BTreeMap::new();
        let mut adaptes: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
        for (eleve, code) in &codes {
            comptes.entry(code.clone()).or_default().insert(*eleve);
            if AMENAGEMENTS_SUJET_ADAPTE.contains(&code.as_str()) {
                let lib = crate::accompagnement::amenagement_du_catalogue(code)
                    .map(|c| c.libelle.to_string())
                    .unwrap_or_default();
                adaptes.entry(*eleve).or_default().push(lib);
            }
        }
        let attendus: Vec<Uuid> = adaptes.keys().copied().collect();
        let joints = self
            .eva_v4b_sujets_adaptes_joints(etab, evaluation_id, &attendus)
            .await?;
        let accompagnes: i64 = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let n = sqlx::query_scalar(
                "SELECT count(DISTINCT eleve_id) FROM ent_aesh_affectation
                  WHERE etablissement_id = $1 AND eleve_id = ANY($2)
                    AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)",
            )
            .bind(etab)
            .bind(&visibles)
            .bind(ev.date_eval)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            n
        };
        let eleves_lus: BTreeSet<Uuid> = codes.iter().map(|(e, _)| *e).collect();
        for e in &eleves_lus {
            self.tracer_acces_sensible(
                etab,
                acteur,
                role,
                Some(*e),
                "evaluations",
                "consultation_amenagements",
                "Préparation d'une évaluation : aménagements du public",
            )
            .await?;
        }
        Ok(PreparationDto {
            evaluation_id,
            date_eval: ev.date_eval,
            comptes: comptes
                .into_iter()
                .map(|(code, eleves)| AmenagementCompteDto {
                    libelle: crate::accompagnement::amenagement_du_catalogue(&code)
                        .map(|c| c.libelle.to_string())
                        .unwrap_or_default(),
                    code,
                    eleves: eleves.len() as i64,
                })
                .collect(),
            sujets_adaptes: adaptes
                .into_iter()
                .map(|(eleve_id, amenagements)| SujetAdapteAttenduDto {
                    sujet_joint: joints.contains(&eleve_id),
                    eleve_id,
                    amenagements,
                })
                .collect(),
            eleves_accompagnes: accompagnes,
        })
    }

    /// CE-85 : la veille (évaluations de **demain** des cours où l'acteur saisit), les élèves qui attendent un sujet
    /// adapté sans qu'aucun ne soit joint. Comptes seulement, jamais de nom. Module santé inactif : rien.
    pub async fn eva_v4b_rappels_sujets_adaptes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<RappelSujetAdapteDto>, EntDbError> {
        Self::exiger_staff(role)?;
        if !self.module_sante_actif(etab).await? {
            return Ok(Vec::new());
        }
        let demain = jour + Duration::days(1);
        let evals: Vec<(Uuid, Uuid)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let v = sqlx::query_as(
                "SELECT id, cours_id FROM eva_evaluation
                  WHERE etablissement_id = $1 AND date_eval = $2 AND etat = 'ouverte'
                  ORDER BY cours_id, id",
            )
            .bind(etab)
            .bind(demain)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            v
        };
        let mut acces_cours: HashMap<Uuid, bool> = HashMap::new();
        let mut out = Vec::new();
        for (evaluation_id, cours) in evals {
            let saisie = match acces_cours.get(&cours) {
                Some(s) => *s,
                None => {
                    let s = self
                        .eva_v4b_acces_cours(etab, acteur, role, cours, jour)
                        .await?
                        .saisie;
                    acces_cours.insert(cours, s);
                    s
                }
            };
            if !saisie {
                continue;
            }
            let (ev, _, codes) = self
                .eva_v4b_amenagements_public(etab, acteur, role, evaluation_id)
                .await?;
            let attendus: Vec<Uuid> = codes
                .iter()
                .filter(|(_, c)| AMENAGEMENTS_SUJET_ADAPTE.contains(&c.as_str()))
                .map(|(e, _)| *e)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            if attendus.is_empty() {
                continue;
            }
            let joints = self
                .eva_v4b_sujets_adaptes_joints(etab, evaluation_id, &attendus)
                .await?;
            let manquants = attendus.iter().filter(|e| !joints.contains(e)).count() as i64;
            if manquants == 0 {
                continue;
            }
            let message = if manquants == 1 {
                "1 élève a un sujet adapté prévu (sujet agrandi, police ou mise en page adaptée) : aucun sujet adapté \
                 n'est joint."
                    .to_string()
            } else {
                format!(
                    "{manquants} élèves ont un sujet adapté prévu (sujet agrandi, police ou mise en page adaptée) : \
                     aucun sujet adapté n'est joint pour eux."
                )
            };
            out.push(RappelSujetAdapteDto {
                evaluation_id,
                titre_evaluation: ev.titre,
                date_eval: ev.date_eval,
                eleves_sans_sujet: manquants,
                message,
            });
        }
        Ok(out)
    }

    // ───────────────────────── Conflits d'accompagnement (EVA-268, CE-84) ─────────────────────────

    /// Deux évaluations qui se chevauchent (horaires de la séance de l'EDT du cours ce jour-là, ou de la séance liée)
    /// pour deux élèves accompagnés par le même AESH. L'AESH voit les siens (évaluations annoncées seulement), le
    /// professeur ceux qui touchent ses cours, la direction (`notes.corriger`) tous. Module santé exigé.
    pub async fn eva_v4b_conflits_accompagnement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ConflitAccompagnementDto>, EntDbError> {
        Self::exiger_staff(role)?;
        if au < du || (au - du).num_days() > MAX_JOURS_CONFLITS {
            return Err(refus("plage de dates invalide (31 jours au plus)"));
        }
        self.exiger_module_sante(etab).await?;
        let direction = self
            .a_action_etablissement(etab, acteur, role, Action::NotesCorriger)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "WITH ev AS (
                 SELECT e.id, e.cours_id, e.date_eval, h.heure_debut, h.heure_fin
                   FROM eva_evaluation e
                   CROSS JOIN LATERAL (
                       SELECT s.heure_debut, s.heure_fin FROM ent_edt_seance s
                        WHERE s.etablissement_id = e.etablissement_id
                          AND ((e.seance_id IS NOT NULL AND s.id = e.seance_id)
                               OR (e.seance_id IS NULL AND s.cours_id = e.cours_id AND s.jour = e.date_eval))
                          AND s.etat NOT IN ('annulee', 'deplacee', 'neutralisee', 'non_assuree', 'retiree')
                        ORDER BY s.heure_debut, s.id
                        LIMIT 1) h
                  WHERE e.etablissement_id = $1 AND e.etat = 'ouverte' AND e.date_eval BETWEEN $2 AND $3
             ), acc AS (
                 SELECT ev.id, ev.cours_id, ev.date_eval, ev.heure_debut, ev.heure_fin, af.aesh_user_id, pu.eleve_id
                   FROM ev
                   CROSS JOIN LATERAL ent_public_cours_jour($1, ev.date_eval, ev.cours_id) pu
                   JOIN ent_aesh_affectation af
                     ON af.etablissement_id = $1 AND af.eleve_id = pu.eleve_id AND af.aesh_user_id IS NOT NULL
                    AND af.date_debut <= ev.date_eval AND (af.date_fin IS NULL OR af.date_fin >= ev.date_eval)
                  WHERE (NOT EXISTS (SELECT 1 FROM eva_evaluation_restriction rr
                                      WHERE rr.etablissement_id = $1 AND rr.evaluation_id = ev.id)
                         OR EXISTS (SELECT 1 FROM eva_evaluation_restriction rr
                                     WHERE rr.etablissement_id = $1 AND rr.evaluation_id = ev.id
                                       AND rr.eleve_id = pu.eleve_id))
             )
             SELECT DISTINCT ON (a.aesh_user_id, a.id, b.id)
                    a.date_eval, a.aesh_user_id,
                    a.id AS a_id, a.cours_id AS a_cours, a.eleve_id AS a_eleve, a.heure_debut AS a_debut, a.heure_fin AS a_fin,
                    b.id AS b_id, b.cours_id AS b_cours, b.eleve_id AS b_eleve, b.heure_debut AS b_debut, b.heure_fin AS b_fin
               FROM acc a
               JOIN acc b ON b.aesh_user_id = a.aesh_user_id AND b.date_eval = a.date_eval
                         AND b.eleve_id <> a.eleve_id AND b.id <> a.id AND b.cours_id <> a.cours_id
                         AND a.heure_debut < b.heure_fin AND b.heure_debut < a.heure_fin
                         AND a.id < b.id
              ORDER BY a.aesh_user_id, a.id, b.id, a.eleve_id, b.eleve_id
              LIMIT $4",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        // Lecture de tous les conflits de la plage, puis filtre par acteur ci-dessous (direction : tous ; AESH : les
        // siens, évaluations annoncées ; professeur : ceux qui touchent ses cours).
        .bind(MAX_CONFLITS)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Annoncées : seules celles-là existent pour un AESH (F-8 de V3d).
        let annoncees: HashSet<Uuid> = if direction {
            HashSet::new()
        } else {
            let ids: Vec<Uuid> = lignes
                .iter()
                .flat_map(|l| [l.try_get::<Uuid, _>("a_id"), l.try_get::<Uuid, _>("b_id")])
                .collect::<Result<_, _>>()
                .map_err(db)?;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let v: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM eva_evaluation
                  WHERE etablissement_id = $1 AND id = ANY($2) AND (annoncee OR publiee_le IS NOT NULL)",
            )
            .bind(etab)
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            v.into_iter().collect()
        };
        let eleves: Vec<Uuid> = lignes
            .iter()
            .flat_map(|l| {
                [
                    l.try_get::<Uuid, _>("a_eleve"),
                    l.try_get::<Uuid, _>("b_eleve"),
                ]
            })
            .collect::<Result<BTreeSet<_>, _>>()
            .map_err(db)?
            .into_iter()
            .collect();
        let caches = self.eva_v4b_caches(etab, acteur, role, &eleves).await?;
        let mut cours_lus: HashMap<Uuid, bool> = HashMap::new();
        let mut out = Vec::new();
        for l in &lignes {
            let mut a = EvaluationAccompagneeDto {
                evaluation_id: l.try_get("a_id").map_err(db)?,
                cours_id: l.try_get("a_cours").map_err(db)?,
                eleve_id: l.try_get("a_eleve").map_err(db)?,
                debut: l.try_get::<NaiveTime, _>("a_debut").map_err(db)?,
                fin: l.try_get::<NaiveTime, _>("a_fin").map_err(db)?,
            };
            let mut b = EvaluationAccompagneeDto {
                evaluation_id: l.try_get("b_id").map_err(db)?,
                cours_id: l.try_get("b_cours").map_err(db)?,
                eleve_id: l.try_get("b_eleve").map_err(db)?,
                debut: l.try_get::<NaiveTime, _>("b_debut").map_err(db)?,
                fin: l.try_get::<NaiveTime, _>("b_fin").map_err(db)?,
            };
            if caches.contains(&a.eleve_id) || caches.contains(&b.eleve_id) {
                continue;
            }
            let aesh_user_id: Uuid = l.try_get("aesh_user_id").map_err(db)?;
            let garde = if direction {
                true
            } else if aesh_user_id == acteur {
                annoncees.contains(&a.evaluation_id) && annoncees.contains(&b.evaluation_id)
            } else {
                let mut lus = [false, false];
                for (i, c) in [a.cours_id, b.cours_id].into_iter().enumerate() {
                    let lu = match cours_lus.get(&c) {
                        Some(x) => *x,
                        None => {
                            let x = lit_le_cours(
                                &self
                                    .eva_v4b_acces_cours(etab, acteur, role, c, jour)
                                    .await?,
                            );
                            cours_lus.insert(c, x);
                            x
                        }
                    };
                    lus[i] = lu;
                }
                // D-022, F-8 de V3d : l'autre cours, son élève (accompagné) et son évaluation (peut-être non annoncée)
                // n'existent pas pour ce professeur ; seuls la date et les horaires restent.
                for (lu, cote) in [(lus[0], &mut a), (lus[1], &mut b)] {
                    if !lu {
                        cote.evaluation_id = Uuid::nil();
                        cote.cours_id = Uuid::nil();
                        cote.eleve_id = Uuid::nil();
                    }
                }
                lus[0] || lus[1]
            };
            if !garde {
                continue;
            }
            let date: NaiveDate = l.try_get("date_eval").map_err(db)?;
            out.push(ConflitAccompagnementDto {
                message: format!(
                    "Le {} : deux évaluations au même moment pour deux élèves accompagnés par le même AESH. \
                     Proposer de décaler l'une d'elles pour un élève (rattrapage) ?",
                    date.format("%d/%m/%Y")
                ),
                date,
                aesh_user_id,
                a,
                b,
            });
        }
        Ok(out)
    }
}
