//! Socle 17, lots AN8 (représentants, associations, partenaires, pastorale) et AN12 (écran du hall).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Mandat de représentant : ce que voit la direction (nom) ou le représentant lui-même.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MandatDto {
    pub id: Uuid,
    /// `representant_classe` | `bureau_association`.
    pub type_mandat: String,
    pub classe_id: Option<Uuid>,
    pub classe: Option<String>,
    pub organisation: String,
    /// Nom du titulaire : rendu à la seule direction.
    pub titulaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MandatBody {
    pub email: String,
    pub type_mandat: String,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    pub organisation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionRepresentantBody {
    pub mandat_id: Uuid,
    pub titre: String,
    pub corps: String,
}

/// Publication de représentants : des nombres, jamais un nom de destinataire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationRepresentantDto {
    pub id: Uuid,
    pub titre: String,
    pub corps: String,
    pub statut: String,
    pub organisation: String,
    pub auteur_est_moi: bool,
    pub publiee_le: Option<DateTime<Utc>>,
    pub nb_destinataires: i64,
    /// `None` : moins de 5 lectures, le nombre exact n'est pas montré (R-PB64).
    pub nb_lues: Option<i64>,
    pub suspendue: bool,
    pub suspension_limite: Option<String>,
    pub suspension_motif: Option<String>,
    pub autorite_saisie_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuRepresentantDto {
    pub nb_destinataires: usize,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspensionBody {
    /// `injure` | `diffamation` | `vie_privee` | `commercial` | `politique` | `laicite`.
    pub limite: String,
    pub motif: String,
}

/// Saisie d'une information de partenaire par la direction ou le secrétariat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartenaireBody {
    pub partenaire: String,
    pub titre: String,
    pub corps: String,
    #[serde(default)]
    pub offre_commerciale: bool,
    #[serde(default)]
    pub avantage_collectif: bool,
    /// Les familles de tout l'établissement ; élèves compris si vrai.
    #[serde(default)]
    pub avec_eleves: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcranDto {
    pub id: Uuid,
    pub libelle: String,
    pub emplacement: String,
    pub heure_debut: String,
    pub heure_fin: String,
    pub revoque: bool,
    /// Horaires d'ouverture de l'établissement montrés sur l'écran (vide : rien).
    #[serde(default)]
    pub horaires: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcranBody {
    pub libelle: String,
    pub emplacement: String,
    /// `HH:MM`.
    pub heure_debut: String,
    pub heure_fin: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HorairesEcranBody {
    pub horaires: String,
}

/// Le jeton n'est rendu qu'à la déclaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcranCreeDto {
    pub ecran: EcranDto,
    pub jeton: String,
}

/// Publication qui peut être marquée pour l'écran.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateEcranDto {
    pub id: Uuid,
    pub titre: String,
    pub marquee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarqueEcranBody {
    pub afficher: bool,
    /// Confirmation humaine : le texte ne cite ni élève ni personnel.
    #[serde(default)]
    pub sans_nom_confirme: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JetonEcranBody {
    pub jeton: String,
}

/// Flux public : aucun identifiant, aucun auteur, aucune personne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FluxEcranDto {
    pub emplacement: String,
    pub ouvert: bool,
    pub publications: Vec<ArticleEcranDto>,
    /// Consigne neutre de l'alerte réelle en cours ; affichée même hors des heures.
    #[serde(default)]
    pub alerte: Option<String>,
    #[serde(default)]
    pub menus: Vec<String>,
    #[serde(default)]
    pub horaires: String,
    #[serde(default)]
    pub cours_annules: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleEcranDto {
    pub titre: String,
    pub chapeau: Option<String>,
    pub corps: String,
}
