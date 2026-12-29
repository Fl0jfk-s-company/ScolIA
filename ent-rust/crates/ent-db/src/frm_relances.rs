//! Socle 18 — avis de publication et relances des formulaires (IN45, IN46).
//!
//! Une seule tâche, sans état propre : l'avis part à l'ouverture, les relances à J-7, J-3 et J-1 de l'échéance
//! selon le réglage du formulaire, seulement à ceux qui n'ont pas répondu. L'idempotence vient de l'identifiant
//! de source (formulaire et palier) : un passage répété n'ajoute rien. Une relance dont la date précède
//! l'ouverture est sautée, et les paliers manqués ne sont pas rattrapés en rafale.

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use crate::{EntDbError, PgEnt};
use chrono::NaiveDate;
use uuid::Uuid;

const KIND: &str = "formulaires.a_remplir";
/// Un formulaire ouvert depuis plus longtemps n'est plus annoncé (seules les relances restent).
const JOURS_AVIS_PUBLICATION: i64 = 3;

/// Palier de relance du jour : le plus proche de l'échéance, s'il est postérieur à l'ouverture.
fn palier(
    reglage: &str,
    ouvert_le: NaiveDate,
    jour: NaiveDate,
    echeance: NaiveDate,
) -> Option<i64> {
    let paliers: &[i64] = match reglage {
        "j7_j3_j1" => &[1, 3, 7],
        "j3_j1" => &[1, 3],
        _ => &[],
    };
    let reste = (echeance - jour).num_days();
    if reste < 0 {
        return None;
    }
    let p = paliers.iter().copied().find(|p| reste <= *p)?;
    ((echeance - ouvert_le).num_days() > p).then_some(p)
}

#[derive(sqlx::FromRow)]
struct AAnnoncer {
    id: Uuid,
    titre: String,
    unite: String,
    confidentialite: String,
    relances: String,
    sante: bool,
    ouvert_le: NaiveDate,
    echeance_le: Option<NaiveDate>,
}

impl PgEnt {
    /// Tâche de fond : un établissement en erreur n'arrête pas les suivants.
    pub async fn frm_avis_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("formulaires_avis"),
        )
        .await
        .map_err(db)?
        {
            // Le palier change à minuit : l'avis attend la journée (8 h à 20 h, heure de l'établissement).
            let jour: Result<bool, sqlx::Error> = async {
                sqlx::query_scalar(
                    "SELECT ent_cdt_heure_locale($1, now()) >= TIME '08:00' AND ent_cdt_heure_locale($1, now()) < TIME '20:00'",
                )
                .bind(etab)
                .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await?)
                .await
            }
            .await;
            match jour {
                Ok(true) => {}
                Ok(false) => continue,
                Err(e) => {
                    tracing::warn!(%etab, "avis des formulaires, heure illisible : {e}");
                    continue;
                }
            }
            match self.frm_avis(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, "avis des formulaires : {e}"),
            }
        }
        Ok(total)
    }

    /// Avis et relances dus aujourd'hui dans un établissement ; renvoie le nombre de personnes visées.
    pub(crate) async fn frm_avis(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (jour,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let formulaires: Vec<AAnnoncer> = sqlx::query_as(
            "SELECT id, titre, unite, confidentialite, relances, sante,
                    ent_aujourdhui_etab($1, greatest(publie_le, coalesce(ouverture, publie_le))) AS ouvert_le,
                    ent_aujourdhui_etab($1, echeance) AS echeance_le
               FROM ent_frm_formulaire
              WHERE etablissement_id = $1 AND statut = 'publie' AND publie_le IS NOT NULL
                AND (ouverture IS NULL OR ouverture <= now()) AND (echeance IS NULL OR echeance > now())",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut total = 0;
        for f in formulaires {
            let relance = f
                .echeance_le
                .and_then(|e| palier(&f.relances, f.ouvert_le, jour, e));
            let etape = match relance {
                Some(p) => format!("j{p}"),
                None if (jour - f.ouvert_le).num_days() <= JOURS_AVIS_PUBLICATION => {
                    "publication".into()
                }
                None => continue,
            };
            // Mêmes répondants que « à répondre » (frm_a_repondre), moins ceux qui l'ont fait.
            let destinataires: Vec<(Uuid,)> = sqlx::query_as(
                "WITH cibles AS (
                    SELECT c.eleve_id, ent_eleve_decide_seul($1, c.eleve_id) AS seul
                      FROM ent_frm_cible c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
                     WHERE c.etablissement_id = $1 AND c.formulaire_id = $2 AND c.retire_le IS NULL
                       AND (e.date_sortie IS NULL OR e.date_sortie > $5)
                 ), repondants AS (
                    SELECT l.user_id, c.eleve_id FROM cibles c
                      JOIN ent_eleve_lien_famille l ON l.etablissement_id = $1 AND l.eleve_id = c.eleve_id AND l.autorite_parentale
                     WHERE $3 <> 'eleve_lui_meme' AND NOT c.seul AND l.user_id IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve n
                                        WHERE n.etablissement_id = $1 AND n.personne_id = l.personne_id
                                          AND n.ne_pas_solliciter)
                    UNION
                    SELECT k.user_id, c.eleve_id FROM cibles c
                      JOIN ent_eleve_compte k ON k.etablissement_id = $1 AND k.eleve_id = c.eleve_id
                     WHERE $3 = 'eleve_lui_meme' OR c.seul
                 )
                 SELECT DISTINCT r.user_id FROM repondants r
                  WHERE CASE
                    WHEN $4 THEN NOT EXISTS (SELECT 1 FROM ent_frm_participation p
                          WHERE p.etablissement_id = $1 AND p.formulaire_id = $2 AND p.user_id = r.user_id)
                    ELSE NOT EXISTS (SELECT 1 FROM ent_frm_soumission s
                          WHERE s.etablissement_id = $1 AND s.formulaire_id = $2 AND s.statut = 'envoyee'
                            AND ($3 IN ('personne', 'foyer') OR s.eleve_id = r.eleve_id)
                            AND ($3 = 'eleve_un_titulaire' OR s.repondant_user_id = r.user_id))
                  END",
            )
            .bind(etab)
            .bind(f.id)
            .bind(&f.unite)
            .bind(f.confidentialite == "anonyme")
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if destinataires.is_empty() {
                continue;
            }
            // Un titre sensible ne s'affiche pas sur un écran verrouillé.
            let sujet = if f.sante || f.confidentialite == "confidentiel" {
                "Un formulaire".to_string()
            } else {
                format!("« {} »", f.titre)
            };
            let avant = f
                .echeance_le
                .map(|e| format!(" avant le {}", e.format("%d/%m")))
                .unwrap_or_default();
            let (titre, corps) = if relance.is_some() {
                (
                    "Formulaire : réponse attendue",
                    format!("{sujet} attend toujours votre réponse{avant}."),
                )
            } else {
                (
                    "Nouveau formulaire",
                    format!("{sujet} est à remplir{avant}."),
                )
            };
            let comptes: Vec<Uuid> = destinataires.into_iter().map(|(u,)| u).collect();
            let avis = Avis {
                etablissement_id: etab,
                kind: KIND,
                titre,
                corps: &corps,
                eleve_id: None,
                objet_id: f.id,
                cle: format!("frm:{}:{etape}", f.id),
            };
            notifier_comptes(&mut tx, &avis, &comptes).await?;
            total += comptes.len();
        }
        tx.commit().await.map_err(db)?;
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palier_du_jour_sans_rafale() {
        let j = |d| NaiveDate::from_ymd_opt(2027, 3, d).unwrap();
        assert_eq!(palier("j7_j3_j1", j(1), j(10), j(20)), None);
        assert_eq!(palier("j7_j3_j1", j(1), j(14), j(20)), Some(7));
        assert_eq!(palier("j7_j3_j1", j(1), j(18), j(20)), Some(3));
        assert_eq!(palier("j3_j1", j(1), j(14), j(20)), None);
        assert_eq!(palier("j3_j1", j(1), j(20), j(20)), Some(1));
        assert_eq!(palier("aucune", j(1), j(19), j(20)), None);
        // Ouvert deux jours avant l'échéance : l'avis de publication suffit, pas de relance J-3 le même jour.
        assert_eq!(palier("j7_j3_j1", j(18), j(18), j(20)), None);
        assert_eq!(palier("j7_j3_j1", j(18), j(19), j(20)), Some(1));
    }
}
