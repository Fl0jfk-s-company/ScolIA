//! Accueil, sorties et sûreté (socle 14), lot AC3 : avis aux responsables d'une sortie anticipée.
//!
//! * **R-AC13** une remise (AC2) hors fin de journée prévient les **responsables avec autorité parentale** de l'élève
//!   (application et push, jamais de nom de la personne qui l'a pris) ; texte fixe ; consommateur `ac3.accueil_sortie`,
//!   rejouable (clé unique par événement) ; au-delà de 2 h, l'avis n'a plus de sens ; une remise de fin de journée est
//!   routinière : aucun avis.

use crate::campagnes::responsables_de;
use crate::notifications::{notifier_personne_selon, EnvoiAPlanifier};
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use chrono::{Duration, Utc};
use ent_events::types;
use sqlx::PgConnection;

pub const CONSOMMATEUR_SORTIE: &str = "ac3.accueil_sortie";
const TYPES: &[&str] = &[types::ACCUEIL_ELEVE_REMIS];
const AGE_MAX_AVIS_HEURES: i64 = 2;

pub(crate) struct AvisSortie;

/// Texte fixe de l'avis : jamais le nom de la personne qui a pris l'élève.
pub const TITRE_SORTIE: &str = "Sortie de votre enfant";
pub const CORPS_SORTIE: &str = "Votre enfant a quitté l'établissement avec une personne autorisée.";

async fn traiter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let maintenant = Utc::now();
    if e.created_at < maintenant - Duration::hours(AGE_MAX_AVIS_HEURES) {
        tracing::warn!(evenement = %e.id, "avis de sortie trop ancien : non envoyé");
        return Ok(());
    }
    let Some(eleve_id) = e.eleve_id else {
        return Ok(());
    };
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|x| x.to_string())?;
    let motif: Option<(String,)> = sqlx::query_as(
        "SELECT motif FROM ent_accueil_remise WHERE etablissement_id = $1 AND id = $2 AND issue = 'remis'",
    )
    .bind(etab)
    .bind(e.aggregate_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|x| x.to_string())?;
    // Remise introuvable, ou fin de journée (routine) : rien à signaler.
    let Some((motif,)) = motif else {
        return Ok(());
    };
    if motif == "fin_de_journee" {
        return Ok(());
    }
    if !crate::structure_etab::structure::booleen(&mut *tx, etab, "accueil.avis_sortie")
        .await
        .map_err(|x| x.to_string())?
    {
        return Ok(());
    }
    let resp = responsables_de(&mut *tx, etab, &[eleve_id])
        .await
        .map_err(|x| x.to_string())?;
    for r in resp {
        notifier_personne_selon(
            &mut *tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: r.user_id,
                kind: "accueil_sortie",
                titre: TITRE_SORTIE,
                corps: CORPS_SORTIE,
                eleve_id: Some(eleve_id),
                notification_id: None,
                source_type: "evenement",
                source_id: e.id,
                cle_dedup: format!("evt:{}:accueil_sortie", e.id),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["push"],
            },
            e.id,
            maintenant,
            false,
        )
        .await
        .map_err(|x| x.to_string())?;
    }
    Ok(())
}

impl Consommateur for AvisSortie {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_SORTIE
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
