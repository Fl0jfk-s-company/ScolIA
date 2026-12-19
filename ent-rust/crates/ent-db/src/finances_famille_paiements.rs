//! Espace famille, reçus et attestation de paiement (socle 25, P10 / P-W6) : lecture seule, calculée à la demande
//! sur les encaissements d'un foyer dont la personne connectée est **payeuse** (lien actif, ou élève majeur payeur).
//! Aucun stockage (les quittances stockées relèvent de P1d). Les dates sont celles de Paris (règle 33). Un
//! non-payeur reçoit `Forbidden`, jamais une liste vide qui trahirait l'existence du foyer.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::finances::{PaiementFamilleDto, PaiementsFamilleDto};
use uuid::Uuid;

use crate::finances::{date_paris, db, invalide};
use crate::service::{EntDbError, PgEnt};

/// Période maximale d'une attestation : une année scolaire et demie, pour borner la réponse.
const PERIODE_MAX_JOURS: i64 = 550;

impl PgEnt {
    /// Encaissements du foyer `foyer` entre `du` et `au` inclus (dates de Paris), pour son payeur.
    pub async fn paiements_famille(
        &self,
        etab: Uuid,
        user: Uuid,
        foyer: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<PaiementsFamilleDto, EntDbError> {
        if au < du || (au - du).num_days() > PERIODE_MAX_JOURS {
            return Err(invalide(
                "période invalide (la fin précède le début, ou plus de 18 mois)",
            ));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (est_payeur,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_actif l
                             WHERE l.etablissement_id = $1 AND l.user_id = $2 AND l.foyer_id = $3 AND l.est_payeur)",
        )
        .bind(etab)
        .bind(user)
        .bind(foyer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let majeur = crate::facturation_comptes::foyers_eleve_majeur_payeur(&mut tx, etab, user)
            .await?
            .contains(&foyer);
        if !est_payeur && !majeur {
            return Err(EntDbError::Forbidden);
        }
        let libelle: Option<(Option<String>,)> =
            sqlx::query_as("SELECT libelle FROM ent_foyer WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(foyer)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let lignes: Vec<(Uuid, DateTime<Utc>, String, String, String, i64)> = sqlx::query_as(
            "SELECT e.id, e.encaisse_at, f.numero, f.libelle, e.moyen, e.montant_centimes
               FROM ent_fac_encaissement e
               JOIN ent_fac_facture f ON f.id = e.facture_id AND f.etablissement_id = e.etablissement_id
              WHERE e.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut <> 'brouillon'
                AND (e.encaisse_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $3 AND $4
              ORDER BY e.encaisse_at, e.id",
        )
        .bind(etab)
        .bind(foyer)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let paiements: Vec<PaiementFamilleDto> = lignes
            .into_iter()
            .map(
                |(id, at, numero, libelle, moyen, montant)| PaiementFamilleDto {
                    id,
                    date: date_paris(at),
                    facture_numero: numero,
                    libelle,
                    moyen,
                    montant_centimes: montant,
                },
            )
            .collect();
        Ok(PaiementsFamilleDto {
            foyer_id: foyer,
            foyer: libelle
                .and_then(|l| l.0)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Foyer {}", &foyer.simple().to_string()[..8])),
            du,
            au,
            total_centimes: paiements.iter().map(|p| p.montant_centimes).sum(),
            paiements,
        })
    }
}
