//! Socle 36, lot SO9 : **liaisons** avec les autres socles (`docs/socles/36_SUIVI_SOCIAL.md` §7.3, R-SOC11, R-SOC13). Ports exposés,
//! sans aucun contenu :
//!
//! * `so9_occupation` (agenda, socle 19) : les seuls créneaux « occupé » d'un professionnel ; ni élève, ni motif, ni nature.
//! * `so9_suivi_existe` (vie scolaire, professeur principal) : « un suivi est en cours » avec la **fonction** seule, jamais la nature
//!   ni le contenu, jamais pour une information préoccupante, et seulement si l'élève a accepté la pastille (suivi) ou si la cellule
//!   de veille le suit.
//! * `so9_statistiques` (pilotage, socle 47) : agrégats de l'année ; tout effectif de moins de cinq est masqué ; aucun chiffre
//!   d'information préoccupante.
//!
//! Hors du lot : l'application de la remise sur facture (socle 24, port `aide_decidee`), le billet de sortie neutre de l'appel (12),
//! ces ports se branchent côté socles consommateurs.
//!
//! `so9_alerter_changements` (SOC-331, R-SOC40) : un déménagement ou un nouveau responsable après l'ouverture d'un dossier de
//! protection récent prévient la cellule, sans rien bloquer au socle 4 et sans dire ce qui a changé.

use crate::internat_nuit::{db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use uuid::Uuid;

/// Seuil de masquage des petits effectifs.
pub const SEUIL_MASQUAGE: i64 = 5;

/// Un créneau occupé, sans aucun détail.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Occupe {
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

/// Réponse du port « un suivi existe ? ».
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "reponse", content = "fonction", rename_all = "snake_case")]
pub enum SuiviExiste {
    /// Un suivi est en cours ; seule la fonction du professionnel est donnée.
    Oui(String),
    Inconnu,
}

/// Agrégats de l'année ; `None` = effectif inférieur au seuil, masqué.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StatistiquesSuivi {
    pub annee: i32,
    pub entretiens: Option<i64>,
    pub demandes_eleves: Option<i64>,
    pub situations_veille: Option<i64>,
    pub aides_demandees: Option<i64>,
}

fn masquer(n: i64) -> Option<i64> {
    (n >= SEUIL_MASQUAGE).then_some(n)
}

impl PgEnt {
    /// Port agenda : les créneaux occupés d'un professionnel (rendez-vous proposés ou confirmés) sur une période. Le demandeur
    /// n'obtient que des plages ; l'appelant (socle 19) décide de qui peut les lire.
    pub async fn so9_occupation(
        &self,
        etab: Uuid,
        professionnel: Uuid,
        du: DateTime<Utc>,
        au: DateTime<Utc>,
    ) -> Result<Vec<Occupe>, EntDbError> {
        if au <= du || au - du > chrono::Duration::days(93) {
            return Err(refus("période invalide (93 jours au plus)"));
        }
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etab)
            .await
            .map_err(db)?;
        let l: Vec<(DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT debut, fin FROM ent_sui_rdv WHERE etablissement_id = $1 AND professionnel_user_id = $2 \
               AND etat IN ('propose','confirme') AND debut < $4 AND fin > $3 ORDER BY debut, id",
        )
        .bind(etab)
        .bind(professionnel)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(debut, fin)| Occupe { debut, fin })
            .collect())
    }

    /// Port « un suivi existe ? » (SOC-221, R-SOC13) : droit de pastille, niveau 1 actif. Un suivi du psychologue ou social n'apparaît
    /// que si l'élève a accepté la pastille ; une situation de la cellule de veille apparaît comme telle. Jamais d'information
    /// préoccupante, jamais de nature.
    pub async fn so9_suivi_existe(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<SuiviExiste, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviPastilleLire)
            .await?;
        let fonction: Option<String> = sqlx::query_scalar(
            "SELECT CASE WHEN EXISTS (SELECT 1 FROM ent_sui_suivi s WHERE s.etablissement_id = $1 AND s.eleve_id = $2 \
                              AND s.clos_le IS NULL AND s.eleve_accepte_pastille) THEN 'accompagnement' \
                         WHEN EXISTS (SELECT 1 FROM ent_sui_veille_situation v WHERE v.etablissement_id = $1 AND v.eleve_id = $2 \
                              AND NOT EXISTS (SELECT 1 FROM ent_sui_veille_cloture c WHERE c.etablissement_id = v.etablissement_id AND c.situation_id = v.id)) \
                         THEN 'cellule_de_veille' END",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(fonction.map_or(SuiviExiste::Inconnu, SuiviExiste::Oui))
    }

    /// Port pilotage (socle 47) : agrégats d'une année civile, petits effectifs masqués, aucune information préoccupante.
    pub async fn so9_statistiques(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: i32,
    ) -> Result<StatistiquesSuivi, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviStatistiquesLire)
            .await?;
        let (a, b, c, d): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_sui_entretien WHERE etablissement_id = $1 AND extract(year FROM le)::int = $2), \
                    (SELECT count(*) FROM ent_sui_demande WHERE etablissement_id = $1 AND extract(year FROM le)::int = $2), \
                    (SELECT count(*) FROM ent_sui_veille_situation WHERE etablissement_id = $1 AND extract(year FROM ouverte_le)::int = $2), \
                    (SELECT count(*) FROM ent_fs_demande WHERE etablissement_id = $1 AND extract(year FROM deposee_le)::int = $2)",
        )
        .bind(etab)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(StatistiquesSuivi {
            annee,
            entretiens: masquer(a),
            demandes_eleves: masquer(b),
            situations_veille: masquer(c),
            aides_demandees: masquer(d),
        })
    }
}

/// Au-delà de cet âge, un dossier de protection n'alerte plus.
const IP_RECENTE_MOIS: i32 = 12;

impl PgEnt {
    /// Passage du worker (SOC-331) : un avis par changement et par dossier, jamais deux fois.
    pub async fn so9_alerter_changements(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let changements: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT i.id, i.eleve_id, a.id FROM ent_ip_dossier i
               JOIN ent_eleve_lien l ON l.etablissement_id = i.etablissement_id AND l.eleve_id = i.eleve_id
               JOIN ent_foyer_adresse a ON a.etablissement_id = i.etablissement_id AND a.foyer_id = l.foyer_id
                AND a.nature = 'demenagement' AND a.created_at > i.ouvert_le
              WHERE i.etablissement_id = $1 AND i.ouvert_le > now() - make_interval(months => $2)
             UNION
             SELECT i.id, i.eleve_id, l.id FROM ent_ip_dossier i
               JOIN ent_eleve_lien l ON l.etablissement_id = i.etablissement_id AND l.eleve_id = i.eleve_id
                AND l.created_at > i.ouvert_le
              WHERE i.etablissement_id = $1 AND i.ouvert_le > now() - make_interval(months => $2)",
        )
        .bind(etab)
        .bind(IP_RECENTE_MOIS)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut envoyes = 0;
        for (dossier, eleve, changement) in changements {
            let comptes = self
                .pre_lecteurs(&mut tx, etab, eleve, Uuid::nil(), "protection", None)
                .await?;
            let avis = Avis {
                etablissement_id: etab,
                kind: "suivi.alerte_dossier",
                titre: "Un dossier demande votre attention",
                corps: "Ouvrez ScolIA et vérifiez vos dossiers en cours.",
                eleve_id: None,
                objet_id: dossier,
                cle: format!("suivi:alerte:{dossier}:{changement}"),
            };
            envoyes += notifier_comptes(&mut tx, &avis, &comptes).await? as u64;
        }
        tx.commit().await.map_err(db)?;
        Ok(envoyes)
    }

    /// Tous les établissements qui ont un dossier récent.
    pub async fn so9_alertes_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("suivi_alertes_dossier"),
            "SELECT DISTINCT etablissement_id FROM ent_ip_dossier WHERE ouvert_le > now() - interval '12 months'",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            // Une erreur chez l'un n'arrête pas les autres.
            match self.so9_alerter_changements(etab).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(etablissement = %etab, erreur = %e, "alertes de dossier en échec")
                }
            }
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn petits_effectifs_masques() {
        assert_eq!(masquer(0), None);
        assert_eq!(masquer(4), None);
        assert_eq!(masquer(5), Some(5));
    }
}
