//! Socle 13, lot D0 « correctifs urgents » (`docs/socles/13_DISCIPLINE.md` §27.1 et §32.8 ; DV-01 à DV-12, DV-14) :
//! ce qui en reste après le retrait de l'ancienne génération (lot D14, migration 2279).
//!
//! - **jours ouvrables** (lundi–samedi hors fériés) pour le délai de défense (R421-10-1, RG-13, RG-14) et mention du
//!   **droit de se taire** dans l'information préalable (R511-12-1, RG-08), repris par la procédure du lot D3 ;
//! - **profil de direction** exigé, en plus de l'action, pour prononcer, annuler ou conduire (contre-revue M8) ;
//! - **registre minimal des effacements** (migration 719) et **tâche quotidienne** idempotente, étalée (DIS-320), qui
//!   enchaîne les passes des lots D3, D4 et D7.
//!
//! Choix par défaut (D-069), notés dans `docs/socles/13_DISCIPLINE_D0_LIVRAISON.md` : les fériés sont ceux de la
//! métropole ; la décision du chef d'établissement est possible au plus tôt le jour qui suit le **deuxième jour
//! ouvrable** après l'information.

use crate::service::{EntDbError, PgEnt};
use crate::structure_feries::{feries, Territoire};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use crate::vie_scolaire::db;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use ent_auth::{Action, Role};
use serde::Serialize;
use uuid::Uuid;

// ---------------------------------------------------------------------------------------------------------------
// Règles pures
// ---------------------------------------------------------------------------------------------------------------

/// Effacements au plus par établissement et par passage (DIS-320 : effacement étalé, en paquets).
pub const EFFACEMENTS_PAR_PASSAGE: i64 = 200;

/// Délai de défense minimal devant le chef d'établissement, en jours ouvrables (R421-10-1).
pub const DELAI_DEFENSE_JOURS_OUVRABLES: u32 = 2;

/// Mention obligatoire du droit de se taire (R511-12-1, RG-08), reprise dans l'information préalable.
pub const MENTION_DROIT_DE_SE_TAIRE: &str = "Vous disposez du droit de garder le silence pendant toute la procédure : \
     vous pouvez répondre aux questions, présenter des observations, ou vous taire. Votre silence ne peut pas vous \
     être reproché.";

/// Contre-revue M8 : prononcer ou annuler une sanction exige le **profil** direction, en plus de l'action
/// `sanctions.prononcer` ; un rôle libre ou une délégation qui porterait l'action ne suffit pas (R511-14).
pub fn exiger_profil_direction(role: &str) -> Result<(), EntDbError> {
    if Role::parse(role) == Some(Role::Direction) {
        Ok(())
    } else {
        Err(EntDbError::Forbidden)
    }
}

/// Jour ouvrable : du lundi au samedi, hors jours fériés (RG-14 : le délai court pendant les vacances).
pub fn est_ouvrable(jour: NaiveDate) -> bool {
    jour.weekday() != Weekday::Sun
        && !feries(jour.year(), Territoire::Metropole, false)
            .iter()
            .any(|f| f.date == jour)
}

/// Le `n`-ième jour ouvrable strictement après `depart`.
pub fn plus_jours_ouvrables(depart: NaiveDate, n: u32) -> NaiveDate {
    let mut d = depart;
    let mut restants = n;
    while restants > 0 {
        d += Duration::days(1);
        if est_ouvrable(d) {
            restants -= 1;
        }
    }
    d
}

/// Première date de décision du chef d'établissement après une information le `informe_le` : le jour qui suit la fin
/// du délai de défense de deux jours ouvrables (lecture prudente, D-069).
pub fn decision_possible_le(informe_le: NaiveDate) -> NaiveDate {
    plus_jours_ouvrables(informe_le, DELAI_DEFENSE_JOURS_OUVRABLES) + Duration::days(1)
}

/// Information préalable de l'élève (R421-10-1) : faits, délai de défense, assistance, consultation du dossier et
/// droit de se taire. Texte rendu pour l'édition ; jamais envoyé par SMS.
pub fn texte_information_prealable(faits: &str, informe_le: NaiveDate) -> String {
    let fin = plus_jours_ouvrables(informe_le, DELAI_DEFENSE_JOURS_OUVRABLES);
    format!(
        "Information préalable à une procédure disciplinaire (le {informe}).\n\n\
         Faits reprochés : {faits}\n\n\
         Vous pouvez présenter votre défense oralement, par écrit ou en vous faisant assister par une personne de \
         votre choix, jusqu'au {fin} inclus. Vous (et votre représentant légal si vous êtes mineur) pouvez consulter \
         le dossier.\n\n{silence}",
        informe = informe_le.format("%d/%m/%Y"),
        fin = fin.format("%d/%m/%Y"),
        silence = MENTION_DROIT_DE_SE_TAIRE,
    )
}

// ---------------------------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EffacementInscrit {
    pub sanction_id: Uuid,
    pub echeance: NaiveDate,
    pub motif: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

// ---------------------------------------------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    /// Registre des effacements (preuve sans contenu) : direction (`discipline.gerer`).
    pub async fn registre_effacements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EffacementInscrit>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineGerer)
            .await?;
        sqlx::query_as::<_, EffacementInscrit>(
            "SELECT sanction_id, echeance, motif, created_at
               FROM ent_dis_effacement WHERE etablissement_id = $1
              ORDER BY created_at DESC, sanction_id LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)
    }

    /// Tâche quotidienne (planificateur de `ent-api`, toutes les heures) : pour chaque établissement, effacement
    /// des sanctions échues au jour métier de l'établissement, puis rejeu du registre. Idempotente ; une erreur
    /// d'un établissement n'arrête pas les autres. Rend le nombre de sanctions effacées.
    pub async fn discipline_effacement_tache(&self) -> Result<usize, EntDbError> {
        let etabs = etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("discipline_effacement"),
        )
        .await
        .map_err(EntDbError::from)?;
        let mut n = 0;
        for etab in etabs {
            let jour = match self.aujourdhui_etablissement(etab).await {
                Ok(j) => j,
                Err(e) => {
                    tracing::warn!(error = %e, "effacement des sanctions : jour de l'établissement inconnu");
                    continue;
                }
            };
            // Socle 13, lot D3 : les sanctions de la procédure (ent_dis_sanction), échues au jour de l'établissement.
            match self.discipline_effacer_echues_d3(etab, jour, None).await {
                Ok(r) => n += r.effacees.len() + r.rejouees.len(),
                Err(e) => {
                    tracing::warn!(error = %e, "effacement des sanctions (lot D3) non exécuté")
                }
            }
            // Socle 13, lot D4 : jours d'exclusion passés marqués exécutés, sursis échus constatés.
            match self.discipline_execution_quotidienne(etab, jour).await {
                Ok(r) => n += r.sursis_echus.len(),
                Err(e) => {
                    tracing::warn!(error = %e, "suivi quotidien de l'exécution des sanctions non exécuté")
                }
            }
            // Socle 13, lot D7 : silence de deux mois, demandes et termes de scolarité exécutés (sauf gel), sort
            // final de l'archive, purges à durée des observations et des punitions.
            match self.discipline_d7_quotidienne(etab, jour).await {
                Ok(r) => n += r.demandes_executees + r.fins_scolarite_executees,
                Err(e) => {
                    tracing::warn!(error = %e, "passe quotidienne de l'effacement (lot D7) non exécutée")
                }
            }
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    #[test]
    fn jours_ouvrables_du_lundi_au_samedi_hors_feries() {
        // Lundi 16 novembre 2026 → mercredi 18 ; décision au plus tôt le jeudi 19.
        assert_eq!(plus_jours_ouvrables(d(2026, 11, 16), 2), d(2026, 11, 18));
        assert_eq!(decision_possible_le(d(2026, 11, 16)), d(2026, 11, 19));
        // Vendredi 20 → samedi 21 (ouvrable), lundi 23 (le dimanche ne compte pas).
        assert_eq!(plus_jours_ouvrables(d(2026, 11, 20), 2), d(2026, 11, 23));
        // Mardi 10 novembre 2026 : le 11 (armistice) est férié → 12 et 13.
        assert_eq!(plus_jours_ouvrables(d(2026, 11, 10), 2), d(2026, 11, 13));
        assert!(!est_ouvrable(d(2026, 11, 11)));
        assert!(est_ouvrable(d(2026, 11, 21)));
        assert!(!est_ouvrable(d(2026, 11, 22)));
    }

    #[test]
    fn information_prealable_mentionne_le_droit_de_se_taire() {
        let t = texte_information_prealable("Insultes envers un surveillant", d(2026, 11, 16));
        assert!(t.contains(MENTION_DROIT_DE_SE_TAIRE));
        assert!(t.contains("garder le silence"));
        assert!(t.contains("18/11/2026"));
        assert!(t.contains("Insultes envers un surveillant"));
    }
}
