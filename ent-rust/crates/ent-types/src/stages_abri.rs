//! Socle 39 (stages), lot ST3a : **mise à l'abri** (`39_STAGES.md` §32, STG-330 à STG-333, règle R-SG28). Un
//! signalement de violence, de harcèlement ou de danger imputé à l'organisme coupe tout ce que l'organisme reçoit ou
//! voit pour ce stage. Lu du seul référent et de la direction.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Numéros nationaux au choix de l'établissement : (numéro, à quoi il sert). Le 17 et le 112 sont toujours affichés.
pub const NUMEROS_NATIONAUX: [(&str, &str); 3] = [
    ("119", "Allô enfance en danger"),
    ("3018", "harcèlement et violences numériques"),
    ("3919", "Violences Femmes Info"),
];

/// La mise à l'abri d'un stage : la dernière, en cours ou levée.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbriStageDto {
    pub actif: bool,
    pub declenche_le: Option<DateTime<Utc>>,
    /// `true` : déclenchée à la réception d'un signalement, sans geste humain.
    pub automatique: bool,
    pub levee_le: Option<DateTime<Utc>>,
    pub levee_motif: Option<String>,
    /// Dernière fois qu'un humain a prévenu l'organisme.
    pub prevenu_le: Option<DateTime<Utc>>,
    /// `courriel` ou `autre` (téléphone, courrier, de vive voix).
    pub prevenu_par: Option<String>,
    /// Message neutre préparé, sans motif. Il ne part que sur un geste de la direction.
    pub message_sujet: String,
    pub message_texte: String,
    pub destinataires: Vec<String>,
    /// Direction : déclencher, prévenir l'organisme, lever.
    pub peut_agir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrevenirOrganismeBody {
    /// `true` : envoyer le message préparé ; `false` : noter que l'organisme a été prévenu autrement.
    pub par_courriel: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeverAbriBody {
    /// Motif interne, lu du seul référent et de la direction.
    pub motif: String,
}

/// Réglages de l'établissement pour la mise à l'abri.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesAbriDto {
    pub numero_national: String,
    /// Prévenu en plus du référent et de la direction à chaque signalement protégé.
    #[serde(default)]
    pub astreinte_courriel: Option<String>,
    /// Affiché à l'élève à côté des numéros d'urgence.
    #[serde(default)]
    pub astreinte_telephone: Option<String>,
}
