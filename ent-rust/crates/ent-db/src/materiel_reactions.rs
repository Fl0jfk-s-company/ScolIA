//! Socle 44, raccord avec l'internat (socle 41) : `internat.intervention_demandee` devient une demande d'intervention.
//!
//! La demande porte l'identifiant de l'événement d'internat : un second passage n'en crée pas une autre. Rien de ce qui
//! s'est passé n'est recopié, seulement le lieu : les services techniques n'ont pas à lire le récit de la nuit.

use std::sync::Arc;

use chrono::Utc;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};

pub const CONSOMMATEUR_MATERIEL: &str = "m44.materiel_internat";

/// Nom publié par le socle 41 (`ent_events::types::INTERNAT_INTERVENTION_DEMANDEE`).
pub(crate) const INTERVENTION_INTERNAT: &str = "internat.intervention_demandee";
const TYPES: &[&str] = &[INTERVENTION_INTERNAT];

pub fn consommateurs_materiel() -> Vec<Arc<dyn Consommateur>> {
    vec![Arc::new(InterventionInternat)]
}

struct InterventionInternat;

async fn traiter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let texte = |x: sqlx::Error| x.to_string();
    // La demande a toujours un auteur ; sans lui, rien à ouvrir.
    let Some(demandeur) = e
        .actor_user_id
        .as_deref()
        .and_then(|u| Uuid::parse_str(u).ok())
    else {
        tracing::warn!(evenement = %e.id, "demande d'intervention d'internat sans auteur : ignorée");
        return Ok(());
    };
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .map_err(texte)?;
    let id_de = |cle: &str| {
        e.payload
            .get(cle)
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
    };
    let chambre: Option<String> = sqlx::query_scalar(
        "SELECT 'chambre ' || code || ' (' || batiment || ')' FROM ent_internat_chambre WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id_de("chambre_id"))
    .fetch_optional(&mut *tx)
    .await
    .map_err(texte)?;
    let zone: Option<String> = sqlx::query_scalar(
        "SELECT libelle FROM ent_internat_zone WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id_de("zone_id"))
    .fetch_optional(&mut *tx)
    .await
    .map_err(texte)?;
    let lieu: String = format!(
        "Internat, {}",
        chambre.or(zone).unwrap_or_else(|| "lieu à préciser".into())
    )
    .chars()
    .take(120)
    .collect();
    let cree = sqlx::query(
        "INSERT INTO ent_materiel_intervention (id, etablissement_id, lieu_libelle, demandeur_user_id, nature, urgence, description)
         VALUES ($1, $2, $3, $4, 'panne', 'normale', 'Intervention demandée par l''internat.')
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(e.aggregate_id)
    .bind(etab)
    .bind(&lieu)
    .bind(demandeur)
    .execute(&mut *tx)
    .await
    .map_err(texte)?
    .rows_affected();
    if cree == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO ent_materiel_intervention_suivi (id, etablissement_id, intervention_id, vers_etat, par_user_id)
         VALUES ($1, $2, $3, 'ouverte', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(e.aggregate_id)
    .bind(demandeur)
    .execute(&mut *tx)
    .await
    .map_err(texte)?;
    crate::materiel_astreinte::alerter(tx, etab, e.aggregate_id, Utc::now())
        .await
        .map_err(|x| x.to_string())
        .map(|_| ())
}

impl Consommateur for InterventionInternat {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_MATERIEL
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(traiter(tx, evt))
    }
}
