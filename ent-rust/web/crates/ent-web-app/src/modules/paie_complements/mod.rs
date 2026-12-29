//! Paie, compléments : `/web/paie/organismes` (paiement des organismes) et `/web/paie/garanties` (délégation de pouvoir, clés,
//! revue des consultations, cumul, protections, temps partiel thérapeutique, échéances déléguées, attestation santé et
//! sécurité). Le serveur reste l'autorité : l'écran n'affiche que ce qu'il permet.

mod garanties;
mod organismes;

pub use garanties::PageGarantiesPaie;
pub use organismes::PageOrganismesPaie;

use chrono::NaiveDate;
use ent_web_api::ApiError;

pub(super) fn date_saisie(s: &str, quoi: &str) -> Result<NaiveDate, ApiError> {
    s.trim()
        .parse()
        .map_err(|_| ApiError::Invalide(format!("{quoi} : date attendue.")))
}

pub(super) fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}
