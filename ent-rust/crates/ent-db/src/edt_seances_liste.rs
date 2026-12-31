//! Socle 10, lot T3 (écran) : les séances **réelles** d'un jour, pour choisir celle qu'on modifie.
//!
//! La vue de la semaine recalcule le plan ; l'écran de modification a besoin de la séance elle-même (identifiant,
//! heures changées, séances ajoutées, modifications en cours qu'on peut lever). Lecture réservée à ceux qui
//! peuvent modifier l'emploi du temps (au moins le lieu), et au professeur pour ses séances et les classes qu'il
//! a (dépôt d'une demande, lot T13) ; aucun motif interne n'en sort.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::edt_admin::est_personnel;
use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;

/// Modification vivante d'une séance, qu'on peut lever.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModificationVivante {
    pub id: Uuid,
    pub type_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceDuJour {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub classe_id: Option<Uuid>,
    pub cours_id: Option<Uuid>,
    pub matiere_libelle: String,
    pub prof_user_id: Uuid,
    pub prof_nom: Option<String>,
    pub remplacant_nom: Option<String>,
    pub salle: Option<String>,
    pub etat: String,
    /// La séance est terminée : seule la correction du passé (droit à part) la change.
    pub passee: bool,
    pub modifications: Vec<ModificationVivante>,
}

#[derive(FromRow)]
struct Ligne {
    id: Uuid,
    jour: NaiveDate,
    heure_debut: NaiveTime,
    heure_fin: NaiveTime,
    classe: String,
    classe_id: Option<Uuid>,
    cours_id: Option<Uuid>,
    matiere_libelle: String,
    prof_user_id: Uuid,
    remplacant_user_id: Option<Uuid>,
    salle: Option<String>,
    etat: String,
    passee: bool,
}

impl PgEnt {
    /// Séances d'un jour, filtrées par classe et/ou professeur (au moins l'un des deux).
    pub async fn edt_seances_du_jour(
        &self,
        a: &Acteur<'_>,
        jour: NaiveDate,
        classe_id: Option<Uuid>,
        prof_user_id: Option<Uuid>,
    ) -> Result<Vec<SeanceDuJour>, EntDbError> {
        if !est_personnel(a.role) {
            return Err(EntDbError::Forbidden);
        }
        let gestion = self.ref_peut(a, Action::EdtModifier).await?
            || self.ref_peut(a, Action::EdtModifierLieu).await?;
        // Lot T12/T13 : le professeur qui prépare une demande lit ses propres séances, ou celles d'une classe qu'il a
        // (pour proposer un échange) ; rien d'autre.
        if !gestion && !self.ref_peut(a, Action::EdtDemandeFaire).await? {
            return Err(EntDbError::Forbidden);
        }
        if classe_id.is_none() && prof_user_id.is_none() {
            return Err(invalide());
        }
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if !gestion && prof_user_id != Some(a.user_id) {
            let Some(classe) = classe_id.filter(|_| prof_user_id.is_none()) else {
                return Err(EntDbError::Forbidden);
            };
            let ma_classe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_edt_seance
                                 WHERE etablissement_id = $1 AND classe_id = $2 AND prof_user_id = $3)",
            )
            .bind(etab)
            .bind(classe)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ma_classe {
                return Err(EntDbError::Forbidden);
            }
        }
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT id, jour, heure_debut, heure_fin, classe, classe_id, cours_id, matiere_libelle, prof_user_id,
                    remplacant_user_id, salle, etat,
                    (fin_utc IS NOT NULL AND fin_utc <= now()) AS passee
               FROM ent_edt_seance
              WHERE etablissement_id = $1 AND jour = $2 AND statut <> 'retiree'
                AND ($3::uuid IS NULL OR classe_id = $3)
                AND ($4::uuid IS NULL OR prof_user_id = $4 OR remplacant_user_id = $4)
              ORDER BY heure_debut, classe, id",
        )
        .bind(etab)
        .bind(jour)
        .bind(classe_id)
        .bind(prof_user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
        let modifs: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT seance_id, id, type FROM ent_edt_modification
              WHERE etablissement_id = $1 AND seance_id = ANY($2) AND levee_le IS NULL AND type <> 'correction'
              ORDER BY cree_le",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut personnes: Vec<Uuid> = lignes.iter().map(|l| l.prof_user_id).collect();
        personnes.extend(lignes.iter().filter_map(|l| l.remplacant_user_id));
        personnes.sort();
        personnes.dedup();
        let noms = self.noms_publics(etab, &personnes).await?;
        Ok(lignes
            .into_iter()
            .map(|l| SeanceDuJour {
                modifications: modifs
                    .iter()
                    .filter(|m| m.0 == l.id)
                    .map(|m| ModificationVivante {
                        id: m.1,
                        type_code: m.2.clone(),
                    })
                    .collect(),
                prof_nom: noms.get(&l.prof_user_id).cloned(),
                remplacant_nom: l.remplacant_user_id.and_then(|r| noms.get(&r).cloned()),
                id: l.id,
                jour: l.jour,
                heure_debut: l.heure_debut,
                heure_fin: l.heure_fin,
                classe: l.classe,
                classe_id: l.classe_id,
                cours_id: l.cours_id,
                matiere_libelle: l.matiere_libelle,
                prof_user_id: l.prof_user_id,
                salle: l.salle,
                etat: l.etat,
                passee: l.passee,
            })
            .collect())
    }
}
