//! **Purges du périscolaire, des transports, du covoiturage et de la cantine** (socle 43, PS12 ; PSC-239 ; §21.3). Migration 7986.
//!
//! Même règle que l'internat : la durée est celle de la règle de conservation `vie.pratique` validée par
//! l'établissement (socle 27) ; sans règle validée, rien n'est détruit. La purge est un geste humain
//! (`conservation.lots.valider`), les élèves gelés sont écartés, chaque purge laisse une trace sans nom.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::internat_pilotage::PurgeInternatDto;
use uuid::Uuid;

use crate::internat_conservation::{date_limite, libre};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const CATEGORIES_PURGE_PERISCOLAIRE: [&str; 5] = [
    "presences",
    "transports",
    "covoiturage",
    "cantine_passages",
    "cantine_consignes",
];

/// Les lectures de consignes sont un journal : durée glissante ; le reste suit l'année scolaire.
fn regle_de_date(categorie: &str) -> &str {
    if categorie == "cantine_consignes" {
        "journal_lectures"
    } else {
        categorie
    }
}

/// Suppressions d'une catégorie, enfants d'abord (`$1` établissement, `$2` date limite). La table est écrite en clair
/// dans chaque ordre (garde des écritures financières) ; l'aperçu compte avec la même condition.
fn etapes(categorie: &str) -> Vec<String> {
    let seances =
        "SELECT s.id FROM ent_per_seance s WHERE s.etablissement_id = $1 AND s.jour <= $2";
    let dans_les_seances = |table: &str| {
        format!(
            "seance_id IN ({seances}) AND {}",
            libre(&format!("{table}.eleve_id"))
        )
    };
    match categorie {
        "presences" => vec![
            format!("DELETE FROM ent_per_depart WHERE etablissement_id = $1 AND {}", dans_les_seances("ent_per_depart")),
            format!("DELETE FROM ent_per_ponctuel WHERE etablissement_id = $1 AND {}", dans_les_seances("ent_per_ponctuel")),
            format!("DELETE FROM ent_per_annonce WHERE etablissement_id = $1 AND {}", dans_les_seances("ent_per_annonce")),
            format!("DELETE FROM ent_per_presence WHERE etablissement_id = $1 AND {}", dans_les_seances("ent_per_presence")),
        ],
        "transports" => vec![
            format!(
                "DELETE FROM ent_transport_non_monte WHERE etablissement_id = $1 AND jour <= $2 AND {}",
                libre("ent_transport_non_monte.eleve_id")
            ),
            format!(
                "DELETE FROM ent_transport_abonnement WHERE etablissement_id = $1 AND au IS NOT NULL AND au <= $2 AND {} \
                 AND NOT EXISTS (SELECT 1 FROM ent_transport_non_monte n WHERE n.etablissement_id = $1 \
                                    AND n.abonnement_id = ent_transport_abonnement.id AND n.jour > $2)",
                libre("ent_transport_abonnement.eleve_id")
            ),
        ],
        "covoiturage" => {
            // Annonces retirées ou anciennes, et les mises en relation qui en dépendent.
            let annonces = "SELECT a.id FROM ent_covoit_annonce a WHERE a.etablissement_id = $1 \
                             AND (COALESCE(a.retiree_le, a.consenti_le) AT TIME ZONE 'Europe/Paris')::date <= $2";
            vec![
                format!("DELETE FROM ent_covoit_contact WHERE etablissement_id = $1 AND annonce_id IN ({annonces})"),
                format!("DELETE FROM ent_covoit_annonce WHERE etablissement_id = $1 AND id IN ({annonces})"),
            ]
        }
        // RES-227 : les quantités mensuelles restent avec les pièces (`ent_repas_mois`), seul le détail part.
        "cantine_passages" => vec![format!(
            "DELETE FROM ent_repas_passage WHERE etablissement_id = $1 AND jour <= $2 AND {}",
            libre("ent_repas_passage.eleve_id")
        )],
        "cantine_consignes" => vec![format!(
            "DELETE FROM ent_repas_consigne_lecture WHERE etablissement_id = $1 AND (lu_le AT TIME ZONE 'Europe/Paris')::date <= $2 AND {}",
            libre("ent_repas_consigne_lecture.eleve_id")
        )],
        _ => Vec::new(),
    }
}

impl PgEnt {
    /// Ce que la purge ferait, catégorie par catégorie, sans rien détruire.
    pub async fn periscolaire_purges_apercu_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<PurgeInternatDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConservationLotsValider)
            .await?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let mois = self.internat_duree_validee(etab, "vie.pratique").await?;
        let mut sortie = Vec::new();
        for categorie in CATEGORIES_PURGE_PERISCOLAIRE {
            let limite = mois.and_then(|m| date_limite(regle_de_date(categorie), jour, m));
            let mut lignes = 0i64;
            if let Some(limite) = limite {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                for ordre in etapes(categorie) {
                    let (_, reste) = ordre.split_once(" FROM ").unwrap_or_default();
                    let n: i64 = sqlx::query_scalar(&format!("SELECT count(*) FROM {reste}"))
                        .bind(etab)
                        .bind(limite)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db)?;
                    lignes += n;
                }
                tx.commit().await.map_err(db)?;
            }
            sortie.push(PurgeInternatDto {
                categorie: categorie.to_string(),
                duree_mois: mois.and_then(|m| i32::try_from(m).ok()),
                jusqu_au: limite,
                lignes,
            });
        }
        Ok(sortie)
    }

    /// Exécute la purge d'une catégorie échue (une personne la demande), dans une seule transaction avec sa trace.
    pub async fn periscolaire_purger_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        categorie: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PurgeInternatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConservationLotsValider)
            .await?;
        let Some(categorie) = CATEGORIES_PURGE_PERISCOLAIRE
            .iter()
            .copied()
            .find(|c| *c == categorie)
        else {
            return Err(refus("catégorie de purge inconnue"));
        };
        let Some(mois) = self.internat_duree_validee(etab, "vie.pratique").await? else {
            return Err(refus(
                "aucune règle de conservation validée : rien n'est détruit",
            ));
        };
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let Some(limite) = date_limite(regle_de_date(categorie), jour, mois) else {
            return Err(refus("durée de conservation inexploitable"));
        };
        // Les demandes de droit ouvertes protègent les données de leur élève.
        self.conservation_synchroniser_gels_demandes(etab, jour)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        crate::conservation_effacement::verrouiller_destruction(&mut tx, etab).await?;
        sqlx::query("SELECT set_config('ent.per_purge', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut lignes = 0u64;
        for ordre in etapes(categorie) {
            lignes += sqlx::query(&ordre)
                .bind(etab)
                .bind(limite)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
        }
        sqlx::query("SELECT set_config('ent.per_purge', 'off', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let lignes = i64::try_from(lignes).unwrap_or(i64::MAX);
        let duree = i32::try_from(mois).unwrap_or(i32::MAX);
        sqlx::query(
            "INSERT INTO ent_per_purge (id, etablissement_id, categorie, jusqu_au, duree_mois, nb_lignes, fait_par) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(categorie)
        .bind(limite)
        .bind(duree)
        .bind(lignes)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(PurgeInternatDto {
            categorie: categorie.to_string(),
            duree_mois: Some(duree),
            jusqu_au: Some(limite),
            lignes,
        })
    }
}
