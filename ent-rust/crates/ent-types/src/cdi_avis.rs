//! Relances et avis du CDI (socle 45, §10.5) : rien ne part sans confirmation d'une personne.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisCdiDto {
    pub cle: String,
    /// `rappel`, `retard_famille`, `retard_pp`, `reservation` ou `manuel_a_rendre`.
    pub sorte: String,
    pub libelle: String,
    /// Zéro : personne n'a de compte, à dire de vive voix.
    pub destinataires: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisAEnvoyerDto {
    /// Faux le week-end, les jours fériés, de fermeture et de vacances.
    pub envoi_possible: bool,
    pub avis: Vec<AvisCdiDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnvoyerAvisCdi {
    pub cles: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageAvisCdi {
    /// R-CDI3 bis : avant 15 ans, les responsables voient le titre d'un document en retard de 21 jours.
    pub titre_parents_moins_15: bool,
    pub information_pp: bool,
}
