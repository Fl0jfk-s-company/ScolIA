//! Post-bac (socle 51) : unités (BTS, CPGE, UFA, CFA), sous-publics, périodisation, effectifs (lot PBA2) et CPGE (lot PBA4 :
//! convention, inscriptions parallèles, trinômes, colloscope, crédits). `/web/postbac` pour la coordination, `/web/postbac/colles`
//! pour le colleur (ses colles du jour, notes, report). Le serveur juge les droits et les règles ; l'écran affiche.

mod bts;
mod bts_gestes;
mod bts_suite;
mod colles;
mod cpge;
mod cpge_suite;
pub mod modele;
mod mon_colloscope;
mod unites;

pub use bts_suite::{LienMonBts, PageMonBts};
pub use colles::{PageMesColles, ADRESSE_MES_COLLES};
pub use mon_colloscope::{PageMonColloscope, ADRESSE_MON_COLLOSCOPE};
pub use unites::{PagePostbac, ADRESSE_POSTBAC};

use ent_web_api::Choix;
use uuid::Uuid;

/// Libellé d'un choix par son identifiant (l'identifiant brut ne s'affiche jamais).
pub(crate) fn etiquette(choix: &[Choix], id: Uuid) -> String {
    choix
        .iter()
        .find(|c| c.id == id)
        .map_or_else(|| "—".to_string(), |c| c.libelle.clone())
}

pub(crate) fn options(choix: &[Choix]) -> Vec<(String, String)> {
    choix
        .iter()
        .map(|c| (c.id.to_string(), c.libelle.clone()))
        .collect()
}
