//! Régime de l'année suivante (EQ028). Un dossier validé qui demande un autre régime **programme**
//! le changement au premier jour de l'année visée : la période datée est écrite dans l'historique
//! (`ent_eleve_periode`), que la facturation, l'internat et la cantine lisent déjà. La fiche de
//! l'élève (`ent_eleve.regime`) n'est changée qu'à l'ouverture de l'année.
//!
//! La période garde l'identifiant du dossier : un désistement la retire et rouvre la précédente.
//! Un changement saisi à la main après la validation l'emporte : la programmation postérieure à sa
//! date d'effet est retirée ([`abandonner_apres_tx`]).

use chrono::{Datelike, NaiveDate, Utc};
use ent_events::types;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::finances::{publier_finance, REGIMES};
use crate::finances_calcul::regime_normalise;
use crate::outbox::Causalite;
use crate::ref_commun::db;
use crate::service::EntDbError;

/// Premier jour de l'année scolaire `AAAA-AAAA` : celui de l'année du référentiel, sinon le
/// 1er septembre.
async fn debut_annee(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
) -> Result<Option<NaiveDate>, EntDbError> {
    let d: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT date_debut FROM ent_annee_scolaire
          WHERE etablissement_id = $1 AND libelle = $2 ORDER BY date_debut LIMIT 1",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(d.or_else(|| {
        let an: i32 = annee.split('-').next()?.trim().parse().ok()?;
        NaiveDate::from_ymd_opt(an, 9, 1)
    }))
}

async fn annoncer(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    ancien: &str,
    nouveau: &str,
    date_effet: NaiveDate,
    actor: Option<Uuid>,
) -> Result<(), EntDbError> {
    publier_finance(
        conn,
        etab,
        types::ELEVE_REGIME_CHANGED,
        ent_events::AggregateKind::Eleve,
        eleve,
        Some(eleve),
        json!({ "eleve_id": eleve, "ancien": ancien, "nouveau": nouveau, "date_effet": date_effet }),
        actor,
        Causalite::default(),
    )
    .await?;
    Ok(())
}

/// Programme le régime demandé pour l'année `annee`. Sans demande ou sans changement : rien.
/// Rejouable : une validation rejouée ne crée rien de plus. Renvoie la date d'effet retenue.
pub(crate) async fn programmer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: &str,
    demande: Option<&str>,
    dossier: Uuid,
    actor: Option<Uuid>,
) -> Result<Option<NaiveDate>, EntDbError> {
    let Some(demande) = demande.map(str::trim).filter(|d| !d.is_empty()) else {
        return Ok(None);
    };
    let nouveau = regime_normalise(Some(demande));
    if !REGIMES.contains(&nouveau.as_str()) {
        return Ok(None);
    }
    let Some(debut) = debut_annee(conn, etab, annee).await? else {
        return Ok(None);
    };
    let fiche: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT regime FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((fiche,)) = fiche else {
        return Ok(None);
    };
    let ouverte: Option<(Uuid, String, NaiveDate)> = sqlx::query_as(
        "SELECT id, valeur, date_debut FROM ent_eleve_periode
          WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'regime' AND date_fin IS NULL
          FOR UPDATE",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let actuel = regime_normalise(
        ouverte.as_ref().map(|o| o.1.as_str()).or(fiche.as_deref()),
    );
    if actuel == nouveau {
        return Ok(None);
    }
    // Validation après la rentrée de l'année visée : le changement vaut dès aujourd'hui.
    let aujourdhui = crate::finances::date_paris(Utc::now());
    let effet = debut.max(aujourdhui);
    match ouverte {
        // Une période déjà ouverte à la date d'effet ou après : elle prend la nouvelle valeur.
        Some((id, _, d)) if d >= effet => {
            sqlx::query(
                "UPDATE ent_eleve_periode SET valeur = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(&nouveau)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        ouverte => {
            let veille = effet.pred_opt().unwrap_or(effet);
            match ouverte {
                Some((id, _, _)) => {
                    sqlx::query(
                        "UPDATE ent_eleve_periode SET date_fin = $3
                          WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(etab)
                    .bind(id)
                    .bind(veille)
                    .execute(&mut *conn)
                    .await
                    .map_err(db)?;
                }
                // Élève sans historique : l'ancien régime est d'abord daté, sinon les mois de
                // l'année en cours deviendraient « inconnus » pour la facturation.
                None => {
                    let origine = NaiveDate::from_ymd_opt(effet.year() - 1, 9, 1)
                        .unwrap_or(veille)
                        .min(veille);
                    inserer(conn, etab, eleve, &actuel, origine, Some(veille), None).await?;
                }
            }
            inserer(conn, etab, eleve, &nouveau, effet, None, Some(dossier)).await?;
        }
    }
    if effet <= aujourdhui {
        sqlx::query(
            "UPDATE ent_eleve SET regime = $3, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&nouveau)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    annoncer(conn, etab, eleve, &actuel, &nouveau, effet, actor).await?;
    Ok(Some(effet))
}

async fn inserer(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    valeur: &str,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
    dossier: Option<Uuid>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_eleve_periode
           (id, etablissement_id, eleve_id, kind, valeur, date_debut, date_fin, source_dossier_id)
         VALUES ($1,$2,$3,'regime',$4,$5,$6,$7)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(valeur)
    .bind(debut)
    .bind(fin)
    .bind(dossier)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Retire le changement programmé par ce dossier s'il n'a pas encore été remplacé ni pris effet.
pub(crate) async fn retirer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    dossier: Uuid,
    actor: Option<Uuid>,
) -> Result<bool, EntDbError> {
    let aujourdhui = crate::finances::date_paris(Utc::now());
    let programmee: Option<(Uuid, String, NaiveDate)> = sqlx::query_as(
        "SELECT id, valeur, date_debut FROM ent_eleve_periode
          WHERE etablissement_id = $1 AND eleve_id = $2 AND source_dossier_id = $3
            AND kind = 'regime' AND date_fin IS NULL AND date_debut > $4 FOR UPDATE",
    )
    .bind(etab)
    .bind(eleve)
    .bind(dossier)
    .bind(aujourdhui)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((id, valeur, debut)) = programmee else {
        return Ok(false);
    };
    sqlx::query("DELETE FROM ent_eleve_periode WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let precedente: Option<(String,)> = sqlx::query_as(
        "UPDATE ent_eleve_periode SET date_fin = NULL
          WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'regime' AND date_fin = $3
          RETURNING valeur",
    )
    .bind(etab)
    .bind(eleve)
    .bind(debut.pred_opt().unwrap_or(debut))
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((ancien,)) = precedente {
        annoncer(conn, etab, eleve, &valeur, &ancien, debut, actor).await?;
    }
    Ok(true)
}

/// Un changement saisi à la main à la date `effet` l'emporte sur les régimes programmés après
/// elle : ils sont retirés et la période précédente rouverte. Rend `true` si quelque chose a été
/// retiré.
pub(crate) async fn abandonner_apres_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    effet: NaiveDate,
) -> Result<bool, EntDbError> {
    let retirees: Vec<(NaiveDate,)> = sqlx::query_as(
        "DELETE FROM ent_eleve_periode
          WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'regime'
            AND source_dossier_id IS NOT NULL AND date_fin IS NULL AND date_debut > $3
          RETURNING date_debut",
    )
    .bind(etab)
    .bind(eleve)
    .bind(effet)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (debut,) in &retirees {
        sqlx::query(
            "UPDATE ent_eleve_periode SET date_fin = NULL
              WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'regime' AND date_fin = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(debut.pred_opt().unwrap_or(*debut))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(!retirees.is_empty())
}

/// Ouverture d'une année : la fiche prend le régime programmé qui vaut à son premier jour.
pub(crate) async fn appliquer_a_l_ouverture_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    debut: NaiveDate,
) -> Result<i64, EntDbError> {
    let r = sqlx::query(
        "UPDATE ent_eleve el SET regime = p.valeur, updated_at = now()
           FROM ent_eleve_periode p
          WHERE el.etablissement_id = $1 AND p.etablissement_id = $1 AND p.eleve_id = el.id
            AND p.kind = 'regime' AND p.source_dossier_id IS NOT NULL
            AND p.date_debut <= $2 AND p.date_fin IS NULL
            AND el.regime IS DISTINCT FROM p.valeur",
    )
    .bind(etab)
    .bind(debut)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(i64::try_from(r.rows_affected()).unwrap_or(0))
}
