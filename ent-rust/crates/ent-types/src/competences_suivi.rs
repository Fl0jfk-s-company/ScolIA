//! Compétences (socle 22, lots C2 et C3a) : types partagés avec le web pour les positionnements d'observation
//! historisés et les synthèses de période. Routes `ent-api/src/competences_c2.rs` et `competences_c3.rs`. Aucune logique
//! métier : le serveur décide (droits, période ouverte, échelle de l'élève, historique), l'écran affiche et contrôle la
//! saisie avant l'envoi.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Statuts qu'un professeur peut saisir (même liste que `ent-db::competences_c2` : « absent » et « dispensé » viennent
/// de l'évaluation du socle 21, jamais d'ici — R-C5).
pub const STATUTS_POSITIONNEMENT: [&str; 3] = ["positionne", "non_evalue", "non_evaluable"];
/// Motifs codés d'une annulation (R-C1).
pub const MOTIFS_ANNULATION: [&str; 4] =
    ["erreur_saisie", "mauvais_eleve", "mauvais_element", "autre"];
/// Motifs internes d'un « non évaluable » (CC-17, UPE2A) : personnel seulement, jamais montrés à la famille ni à l'élève.
pub const MOTIFS_NON_EVALUABLE: [&str; 3] =
    ["allophone_premiere_annee", "adaptation_dispositif", "autre"];
/// Statuts d'une synthèse de période que le professeur peut poser. `non_evalue_prof_absent` est un geste de la direction.
pub const STATUTS_SYNTHESE: [&str; 3] = ["valide", "non_evalue", "non_evalue_prof_absent"];
/// Échelle sur laquelle les synthèses sont exprimées (quatre niveaux).
pub const ECHELLE_SYNTHESE: &str = "maitrise";

/// Corps de `POST /competences/positionnements`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionnerDto {
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    /// Vide : le jour de l'établissement. Jamais dans le futur.
    pub date: Option<NaiveDate>,
    pub statut: String,
    pub niveau: Option<String>,
    /// Motif interne d'un « non évaluable » (CC-17) ; absent pour les autres statuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif: Option<String>,
}

/// Un positionnement tel que le serveur le rend (personnel : tout, annulés marqués).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionnementDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    pub element_code: String,
    pub element_libelle: String,
    #[serde(default)]
    pub composante: Option<String>,
    pub date: NaiveDate,
    pub statut: String,
    #[serde(default)]
    pub niveau_code: Option<String>,
    #[serde(default)]
    pub niveau_libelle: Option<String>,
    #[serde(default)]
    pub echelle_code: Option<String>,
    /// Motif interne d'un « non évaluable » : personnel seulement (CC-17).
    #[serde(default)]
    pub motif_non_evaluable: Option<String>,
    pub source: String,
    pub version: i32,
    #[serde(default)]
    pub auteur_user_id: Option<Uuid>,
    pub publie: bool,
    #[serde(default)]
    pub annule_le: Option<DateTime<Utc>>,
    pub element_retire: bool,
}

/// Une ancienne version d'un positionnement (`GET …/{id}/historique`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionPositionnementDto {
    pub version: i32,
    pub statut: String,
    #[serde(default)]
    pub niveau_code: Option<String>,
    pub auteur_user_id: Uuid,
    pub saisi_le: DateTime<Utc>,
    pub remplace_le: DateTime<Utc>,
}

/// Corps de `POST /competences/positionnements/{id}/annulation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerPositionnementDto {
    pub motif: String,
}

/// `GET /competences/eleves/{id}/syntheses/proposition` : proposition calculée, rien n'est enregistré.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionSyntheseDto {
    #[serde(default)]
    pub rang: Option<i16>,
    #[serde(default)]
    pub niveau_code: Option<String>,
    pub nb_elements: usize,
    pub nb_positionnements: usize,
    pub methode: String,
    pub explication: String,
}

/// Corps de `PUT /competences/syntheses`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValiderSyntheseDto {
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub statut: String,
    pub niveau: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheseDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub statut: String,
    #[serde(default)]
    pub niveau_code: Option<String>,
    #[serde(default)]
    pub proposition_rang: Option<i16>,
    pub different_de_la_proposition: bool,
    pub version: i32,
    pub auteur_user_id: Uuid,
    pub modifie_le: DateTime<Utc>,
}
