//! Types JSON du socle 48, lot CG19 : paramètres réglementaires **datés** (R-CG33 : seuils, taux, références de texte, formats ne sont
//! jamais codés) et notes de version réglementaire. Montants en centimes, taux en points de base (2000 = 20 %).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Valeur d'un paramètre en vigueur à une date.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametreDto {
    pub cle: String,
    pub libelle: String,
    /// `montant_centimes`, `taux_bp` ou `texte`.
    pub genre: String,
    pub valeur_centimes: Option<i64>,
    pub valeur_bp: Option<i32>,
    pub valeur_texte: Option<String>,
    pub valide_du: NaiveDate,
    pub source: String,
    /// Date du prochain changement connu, s'il y en a un.
    pub prochain_changement: Option<NaiveDate>,
}

/// Corps de `POST /comptabilite/reglementation/parametres` (`comptabilite.parametrer`) : nouvelle valeur, strictement postérieure à la
/// dernière (une valeur passée ne se réécrit pas : elle a servi à des états).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixerParametreBody {
    pub cle: String,
    pub valide_du: NaiveDate,
    #[serde(default)]
    pub valeur_centimes: Option<i64>,
    #[serde(default)]
    pub valeur_bp: Option<i32>,
    #[serde(default)]
    pub valeur_texte: Option<String>,
    /// Texte officiel ou décision à l'origine du changement (obligatoire).
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionParametreDto {
    pub valide_du: NaiveDate,
    pub valide_au: Option<NaiveDate>,
    pub valeur_centimes: Option<i64>,
    pub valeur_bp: Option<i32>,
    pub valeur_texte: Option<String>,
    pub source: String,
    pub fixe_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitialisationReglementaireDto {
    pub ajoutes: i64,
}

/// Corps de `POST /comptabilite/reglementation/notes` (`comptabilite.parametrer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublierNoteBody {
    pub titre: String,
    pub contenu: String,
    pub date_effet: NaiveDate,
    #[serde(default)]
    pub cle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteVersionDto {
    pub id: Uuid,
    pub titre: String,
    pub contenu: String,
    pub date_effet: NaiveDate,
    pub cle: Option<String>,
    pub publiee_le: DateTime<Utc>,
}
