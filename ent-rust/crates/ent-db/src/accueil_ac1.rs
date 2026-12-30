//! Accueil, sorties et sûreté (socle 14), lot AC1 : avis à la personne visitée et export CSV du registre.
//!
//! * **R-AC7** à l'arrivée d'un visiteur, la **personne visitée** reçoit un avis (application et push, jamais d'e-mail ni
//!   de SMS) au texte fixe : **aucun nom de visiteur** (un écran verrouillé n'a pas à le montrer), seulement le motif
//!   codé ; une visite d'un service sans personne n'envoie rien. Consommateur `ac1.accueil_avis`, rejouable (clé unique
//!   par événement) ; un événement vieux de plus de 2 h n'est plus signalé (le visiteur a été reçu ou est reparti).
//! * **R-AC8** l'export CSV du registre suit les règles de la relecture (`accueil.registre`, 31 jours, journal),
//!   neutralise les formules de tableur et rend les heures en UTC (colonne nommée).

use crate::internat_securite::champ_csv;
use crate::notifications::{notifier_personne_selon, EnvoiAPlanifier};
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_events::types;
use sqlx::PgConnection;
use std::sync::Arc;
use uuid::Uuid;

pub const CONSOMMATEUR_ACCUEIL: &str = "ac1.accueil_avis";
const TYPES: &[&str] = &[types::ACCUEIL_VISITE_ARRIVEE];
/// Au-delà, l'avis d'arrivée n'a plus de sens.
const AGE_MAX_AVIS_HEURES: i64 = 2;

pub fn consommateurs_accueil() -> Vec<Arc<dyn Consommateur>> {
    vec![
        Arc::new(AvisAccueil),
        Arc::new(crate::accueil_ac3::AvisSortie),
    ]
}

struct AvisAccueil;

/// Texte fixe de l'avis selon le motif (codes de la migration 2280) ; jamais de nom.
pub fn corps_avis(motif: &str) -> &'static str {
    match motif {
        "rendez_vous" => "Un visiteur venu pour un rendez-vous vous attend à l'accueil.",
        "parent" => "Un parent vous attend à l'accueil.",
        "candidat_famille" => "Une famille candidate vous attend à l'accueil.",
        "livraison" => "Une livraison pour vous est arrivée à l'accueil.",
        "prestataire" | "intervenant" => "Un intervenant extérieur vous attend à l'accueil.",
        "inspection" | "officiel" => "Une visite officielle vous attend à l'accueil.",
        _ => "Un visiteur vous attend à l'accueil.",
    }
}

fn trop_ancien(cree_le: DateTime<Utc>, maintenant: DateTime<Utc>) -> bool {
    cree_le < maintenant - Duration::hours(AGE_MAX_AVIS_HEURES)
}

async fn traiter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let maintenant = Utc::now();
    if trop_ancien(e.created_at, maintenant) {
        tracing::warn!(evenement = %e.id, "avis d'arrivée de visiteur trop ancien : non envoyé");
        return Ok(());
    }
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .map_err(|x| x.to_string())?;
    let visite: Option<(Option<Uuid>, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT visite_user_id, motif, depart_le FROM ent_accueil_visite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(e.aggregate_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|x| x.to_string())?;
    // Visite d'un service, déjà repartie ou introuvable : rien à signaler.
    let Some((Some(user_id), motif, None)) = visite else {
        return Ok(());
    };
    notifier_personne_selon(
        &mut *tx,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id,
            kind: "accueil_visiteur",
            titre: "Un visiteur vous attend",
            corps: corps_avis(&motif),
            eleve_id: None,
            notification_id: None,
            source_type: "evenement",
            source_id: e.id,
            cle_dedup: format!("evt:{}:accueil_visiteur", e.id),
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
    Ok(())
}

impl Consommateur for AvisAccueil {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_ACCUEIL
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

fn rfc(d: Option<DateTime<Utc>>) -> String {
    d.map(|x| x.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

impl PgEnt {
    /// Export CSV du registre sur une période (R-AC8) : mêmes droits, bornes et journal que la relecture.
    pub async fn registre_visites_csv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<String, EntDbError> {
        let visites = self
            .lister_visites_a(etab, actor, role, du, au, maintenant)
            .await?;
        let mut s = String::from(
            "arrivee_utc,depart_utc,motif,nom,prenom,organisme,service_visite,badge,piece_vue,accompagnants,anonymisee\n",
        );
        for v in visites {
            let champs = [
                rfc(Some(v.arrivee_le)),
                rfc(v.depart_le),
                v.motif.clone(),
                v.nom.clone().unwrap_or_default(),
                v.prenom.clone().unwrap_or_default(),
                v.organisme.clone().unwrap_or_default(),
                v.service_visite.clone().unwrap_or_default(),
                v.badge_numero.clone().unwrap_or_default(),
                if v.piece_verifiee { "oui" } else { "non" }.to_string(),
                v.nb_accompagnants.to_string(),
                if v.anonymisee { "oui" } else { "non" }.to_string(),
            ];
            s.push_str(
                &champs
                    .iter()
                    .map(|c| champ_csv(c))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            s.push('\n');
        }
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textes_fixes_sans_nom() {
        for m in crate::accueil_ac0::MOTIFS_VISITE {
            assert!(corps_avis(m).ends_with("à l'accueil."), "{m}");
        }
    }

    #[test]
    fn age_max() {
        let n = Utc::now();
        assert!(trop_ancien(n - Duration::hours(3), n));
        assert!(!trop_ancien(n - Duration::minutes(30), n));
    }
}
