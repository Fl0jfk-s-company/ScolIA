//! CDI (socle 45, lot BIB5) : récolement, désherbage, import du catalogue.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouveauRecolementCdi {
    pub libelle: String,
    /// Absent : tout le fonds.
    #[serde(default)]
    pub localisation_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecolementCdiDto {
    pub id: Uuid,
    pub libelle: String,
    pub localisation_id: Option<Uuid>,
    pub ouvert_le: NaiveDate,
    pub clos_le: Option<NaiveDate>,
    pub scannes: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScanRecolementCdi {
    pub code_barres: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneRecolementCdi {
    pub exemplaire_id: Uuid,
    pub code_barres: String,
    pub titre: String,
}

/// Le constat d'une campagne : rien n'a changé dans le fonds tant qu'aucune décision n'est prise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanRecolementCdi {
    pub attendus: i64,
    pub scannes: i64,
    /// Nombre réel ; `manquants` n'en détaille que les premiers.
    pub manquants_total: i64,
    pub manquants: Vec<LigneRecolementCdi>,
    pub en_pret_mais_presents: Vec<LigneRecolementCdi>,
    pub mal_ranges: Vec<LigneRecolementCdi>,
    pub inconnus: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CloreRecolementCdi {
    /// Parmi les manquants, ceux à déclarer perdus ; les autres restent à chercher.
    #[serde(default)]
    pub perdus: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionDesherbageCdi {
    pub exemplaire_id: Uuid,
    pub code_barres: String,
    pub titre: String,
    pub acquis_le: Option<NaiveDate>,
    pub dernier_pret: Option<NaiveDate>,
    pub etat: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportCatalogueCdi {
    /// `titre;auteur;isbn;nature;nombre;cote`, une ligne d'en-tête.
    pub csv: String,
    pub localisation_id: Uuid,
    /// Vrai : ne rien écrire, seulement dire ce qui se passerait.
    pub apercu: bool,
}

/// Export UNIMARC (ISO 2709) d'un SIGB.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportUnimarcCdi {
    /// Le fichier, tel quel, en base64 (il n'est pas forcément en UTF-8).
    pub fichier_base64: String,
    pub localisation_id: Uuid,
    /// Vrai : ne rien écrire, seulement dire ce qui se passerait.
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatImportCdi {
    pub notices: i64,
    pub exemplaires: i64,
    /// Lignes écartées : « ligne 4 : … ».
    pub erreurs: Vec<String>,
    /// Lot écrit par cet import, à donner pour l'annuler (absent à l'aperçu).
    #[serde(default)]
    pub lot_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotImportCdiDto {
    pub id: Uuid,
    /// `csv` ou `marc`.
    pub format: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub annule_le: Option<chrono::DateTime<chrono::Utc>>,
    pub notices: i64,
    pub exemplaires: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulationImportCdiDto {
    pub exemplaires_retires: i64,
    pub notices_retirees: i64,
    /// Exemplaires gardés parce qu'ils ont déjà servi.
    pub conserves: i64,
}
