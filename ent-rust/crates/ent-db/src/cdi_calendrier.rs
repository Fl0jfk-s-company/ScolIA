//! Socle 45 (CDI), R-CDI8 et CDI-168 : les échéances tombent sur un jour où le CDI est ouvert.
//!
//! Un jour est fermé quand l'établissement est en vacances, férié ou fermé (socle 5), quand le CDI n'a aucun créneau ce
//! jour de semaine (sans créneau réglé : le week-end), ou quand une fermeture du CDI couvre toute la journée.

use chrono::{Datelike, NaiveDate};
use domain_eleve::prochaine_ouverture;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Jours lus au-delà de la date demandée (les grandes vacances durent deux mois).
const HORIZON_JOURS: i64 = 150;

/// Calendrier chargé une fois pour une fenêtre de dates.
pub(crate) struct CalendrierCdi {
    periodes: Vec<(NaiveDate, NaiveDate)>,
    jours: Vec<NaiveDate>,
    ouverts: Vec<i16>,
}

impl CalendrierCdi {
    pub(crate) async fn charger(
        c: &mut PgConnection,
        etab: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Self, EntDbError> {
        let fin = au + chrono::Duration::days(HORIZON_JOURS);
        let periodes = sqlx::query("SELECT debut, fin FROM ent_periode_vacances WHERE etablissement_id = $1 AND fin >= $2 AND debut <= $3")
            .bind(etab)
            .bind(du)
            .bind(fin)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?
            .iter()
            .map(|r| (r.get(0), r.get(1)))
            .collect();
        let jours = sqlx::query_scalar(
            "SELECT jour FROM ent_jour_calendrier
              WHERE etablissement_id = $1 AND site_id IS NULL AND kind IN ('ferme','ferie','vacances') AND jour BETWEEN $2 AND $3
             UNION
             SELECT jour FROM ent_cdi_fermeture
              WHERE etablissement_id = $1 AND annulee_le IS NULL AND debut IS NULL AND jour BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(fin)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let ouverts = sqlx::query_scalar("SELECT DISTINCT jour_semaine FROM ent_cdi_creneau WHERE etablissement_id = $1 AND retire_le IS NULL")
            .bind(etab)
            .fetch_all(c)
            .await
            .map_err(db)?;
        Ok(Self {
            periodes,
            jours,
            ouverts,
        })
    }

    fn ferme(&self, jour: NaiveDate) -> bool {
        let semaine = jour.weekday().number_from_monday() as i16;
        let hors_creneaux = if self.ouverts.is_empty() {
            semaine > 5
        } else {
            !self.ouverts.contains(&semaine)
        };
        hors_creneaux
            || self.jours.contains(&jour)
            || self.periodes.iter().any(|(d, f)| *d <= jour && jour <= *f)
    }

    pub(crate) fn prochaine(&self, jour: NaiveDate) -> NaiveDate {
        prochaine_ouverture(jour, |d| self.ferme(d))
    }
}

/// Échéance reportée à la prochaine ouverture, dans la transaction du prêt.
pub(crate) async fn echeance_ouverte(
    c: &mut PgConnection,
    etab: Uuid,
    voulue: NaiveDate,
) -> Result<NaiveDate, EntDbError> {
    Ok(CalendrierCdi::charger(c, etab, voulue, voulue)
        .await?
        .prochaine(voulue))
}

impl PgEnt {
    /// Première ouverture du CDI à partir de `jour` (échéances).
    pub async fn cdi_prochaine_ouverture(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<NaiveDate, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = echeance_ouverte(&mut tx, etab, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// CDI-168 : une fermeture ou des vacances saisies après le prêt reportent les échéances à venir. Une échéance déjà
    /// dépassée n'est pas effacée. Idempotent ; rend le nombre de prêts reportés.
    pub async fn cdi_echeances_reporter(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let echeances: Vec<NaiveDate> = sqlx::query_scalar(
            "SELECT DISTINCT echeance FROM ent_pret WHERE etablissement_id = $1 AND etat = 'ouvert' AND echeance >= $2 ORDER BY echeance",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (Some(premiere), Some(derniere)) = (echeances.first(), echeances.last()) else {
            return Ok(0);
        };
        let calendrier = CalendrierCdi::charger(&mut tx, etab, *premiere, *derniere).await?;
        let mut n = 0;
        for voulue in &echeances {
            let nouvelle = calendrier.prochaine(*voulue);
            if nouvelle == *voulue {
                continue;
            }
            n += sqlx::query(
                "UPDATE ent_pret SET echeance = $3, version = version + 1, modifie_le = now()
                  WHERE etablissement_id = $1 AND etat = 'ouvert' AND echeance = $2",
            )
            .bind(etab)
            .bind(voulue)
            .bind(nouvelle)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
