//! Allocation de PFMP (socle 39, lot ST6) : mode suivi, rien n'est transmis à ApLyPro ni à l'ASP. Aucune coordonnée
//! bancaire ne figure dans ces structures.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Niveaux dont les montants sont connus (code, libellé).
pub const NIVEAUX_ALLOCATION: [(&str, &str); 30] = [
    ("cap_1", "CAP, 1re année"),
    ("cap_2", "CAP, 2e année"),
    ("cap_un_an", "CAP en un an"),
    ("cap3_1", "CAP en trois ans, 1re année"),
    ("cap3_2", "CAP en trois ans, 2e année"),
    ("cap3_3", "CAP en trois ans, 3e année"),
    ("bac_2de", "Bac pro, seconde"),
    ("bac_1re", "Bac pro, première"),
    ("bac_tle", "Bac pro, terminale"),
    ("bac_un_an", "Bac pro en un an"),
    ("bma_1", "BMA / DTMS, 1re année"),
    ("bma_2", "BMA / DTMS, 2e année"),
    ("bma_un_an", "BMA / DTMS en un an"),
    ("bnma_1", "BNMA, 1re année"),
    ("bnma_2", "BNMA, 2e année"),
    ("bnma_3", "BNMA, 3e année"),
    ("bnma_un_an", "BNMA en un an"),
    ("cs_3", "Certificat de spécialisation, niveau 3"),
    ("cs_4", "Certificat de spécialisation, niveau 4"),
    ("fcil_3", "FCIL, niveau 3"),
    ("fcil_4", "FCIL, niveau 4"),
    ("avenir_3", "AvenirPro+, après un niveau 3"),
    ("avenir_4", "AvenirPro+, après un niveau 4"),
    ("capa_1", "CAP agricole, 1re année"),
    ("capa_2", "CAP agricole, 2e année"),
    ("capa_un_an", "CAP agricole en un an"),
    ("agri_2de", "Bac pro agricole, seconde"),
    ("agri_1re", "Bac pro agricole, première"),
    ("agri_tle", "Bac pro agricole, terminale"),
    ("agri_un_an", "Bac pro agricole en un an"),
];

pub fn libelle_niveau(code: &str) -> Option<&'static str> {
    NIVEAUX_ALLOCATION.iter().find(|n| n.0 == code).map(|n| n.1)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaremeAllocationDto {
    pub niveau: String,
    pub libelle: String,
    pub annee_entree: i32,
    /// 0 : référence fournie par ScolIA ; au-delà : version saisie par l'établissement.
    pub version: u32,
    pub forfait_centimes: u32,
    pub plafond_centimes: Option<u32>,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NouveauBaremeBody {
    pub niveau: String,
    pub annee_entree: i32,
    pub forfait_centimes: u32,
    pub plafond_centimes: Option<u32>,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributionBody {
    pub eleve_id: Uuid,
    pub annee_debut: i32,
    pub niveau: String,
    pub annee_entree: i32,
    #[serde(default)]
    pub cas_particulier: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributionDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub annee_debut: i32,
    pub niveau: String,
    pub niveau_libelle: String,
    pub annee_entree: i32,
    pub forfait_centimes: u32,
    pub plafond_centimes: Option<u32>,
    pub cas_particulier: Option<String>,
    pub autorisation_le: Option<NaiveDate>,
    /// `proposee`, `validee`, `retiree`.
    pub etat: String,
    /// Somme retenue sur les périodes déjà calculées.
    pub retenu_centimes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifAllocationBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutorisationAllocationBody {
    pub recue_le: NaiveDate,
    pub titulaire_personne_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitulaireAllocationBody {
    pub personne_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceAllocationBody {
    /// `identite`, `filiation`, `rib`, `autorisation`, `convention`, `avenant`, `attestation`, `autre`.
    pub type_piece: String,
    pub recue_le: NaiveDate,
    /// Où la pièce est rangée. Jamais de numéro de compte.
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceAllocationDto {
    pub id: Uuid,
    pub type_piece: String,
    pub recue_le: NaiveDate,
    pub reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneAllocationDto {
    pub personne_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitAllocationDto {
    pub nature: String,
    pub detail: Option<String>,
    pub le: NaiveDate,
}

/// Décision, pièces et historique d'un élève : le dossier de preuve.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierAllocationDto {
    pub attribution: AttributionDto,
    pub titulaires: Vec<PersonneAllocationDto>,
    pub titulaire_choisi: Option<Uuid>,
    pub pieces: Vec<PieceAllocationDto>,
    /// Types de pièces encore attendus.
    pub pieces_manquantes: Vec<String>,
    pub periodes: Vec<LigneAllocationDto>,
    pub faits: Vec<FaitAllocationDto>,
}

/// Une PFMP dans le tableau de l'année.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAllocationDto {
    pub stage_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub classe: Option<String>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    /// `manquante`, `a_signer`, `signee`.
    pub attestation: String,
    pub echeance: Option<NaiveDate>,
    pub en_retard: bool,
    /// `a_calculer`, `calculee`, `controlee`, `reportee_aplypro`, `versement_constate`.
    pub etat: String,
    /// Les champs suivants sont vides pour qui ne gère pas l'allocation.
    pub attribution_id: Option<Uuid>,
    pub jours_payes: Option<u32>,
    pub montant_centimes: Option<u32>,
    pub rattrapage: bool,
    pub beneficiaire_type: Option<String>,
    pub beneficiaire: Option<String>,
    /// Points à traiter (codes).
    pub signaux: Vec<String>,
    pub montant_aplypro_centimes: Option<u32>,
    pub verse_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauAllocationDto {
    pub annee_debut: i32,
    pub lignes: Vec<LigneAllocationDto>,
    pub attributions: Vec<AttributionDto>,
    pub peut_gerer: bool,
    pub peut_valider: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalculAllocationBody {
    pub attribution_id: Uuid,
    /// Jours attestés sans droit (semaine « poursuite d'études »).
    #[serde(default)]
    pub jours_non_ouvrant: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportAllocationBody {
    /// Montant relu dans ApLyPro, pour comparer.
    #[serde(default)]
    pub montant_aplypro_centimes: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersementAllocationBody {
    pub verse_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparaisonAllocationBody {
    pub montant_aplypro_centimes: u32,
}

/// Ce que l'élève ou le responsable voit d'une PFMP.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaPeriodeAllocationDto {
    pub stage_id: Uuid,
    pub eleve: String,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub etat: String,
    /// Connus une fois l'état contrôlé.
    pub jours_payes: Option<u32>,
    pub montant_centimes: Option<u32>,
    pub verse_le: Option<NaiveDate>,
}

/// Autorisation annuelle qu'un titulaire peut donner pour son enfant mineur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonAutorisationAllocationDto {
    pub attribution_id: Uuid,
    pub eleve: String,
    pub annee_debut: i32,
    pub autorisation_le: Option<NaiveDate>,
    pub peut_autoriser: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesAllocationsDto {
    pub periodes: Vec<MaPeriodeAllocationDto>,
    pub autorisations: Vec<MonAutorisationAllocationDto>,
}
