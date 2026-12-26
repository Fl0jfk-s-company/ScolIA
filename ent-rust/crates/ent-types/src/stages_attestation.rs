//! Attestation de stage, semaines dues et évaluation de l'accueil (socle 39, lot ST5).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Prépare (ou corrige) l'attestation. Sans `jours_absents`, ceux signalés pendant le stage sont repris ; sans
/// `activites`, celles de la convention.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparerAttestationBody {
    pub jours_absents: Option<Vec<NaiveDate>>,
    pub activites: Option<Vec<String>>,
    /// Obligatoire pour remplacer une attestation existante.
    pub motif_correction: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttestationStageDto {
    pub id: Uuid,
    pub numero: u32,
    /// `a_signer`, `signee`.
    pub etat: String,
    pub jours_prevus: u32,
    pub jours_effectifs: u32,
    pub jours_absents: Vec<NaiveDate>,
    /// Semaines effectives, en dixièmes (45 = 4,5 semaines).
    pub semaines_dixiemes: u32,
    pub activites: Vec<String>,
    /// Un scan déposé attend d'être contrôlé.
    pub papier_a_controler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContestationStageDto {
    pub id: Uuid,
    pub auteur: String,
    pub jours: Vec<NaiveDate>,
    pub motif: String,
    /// `ouverte`, `acceptee`, `rejetee`.
    pub etat: String,
    pub reponse: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierAttestationDto {
    pub attestation: Option<AttestationStageDto>,
    pub contestations: Vec<ContestationStageDto>,
    pub peut_preparer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContesterAttestationBody {
    #[serde(default)]
    pub jours: Vec<NaiveDate>,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraiterContestationBody {
    pub acceptee: bool,
    pub reponse: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PapierAttestationBody {
    pub fichier_base64: String,
}

/// Ce que le tuteur voit de l'attestation depuis son lien de suivi.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienAttestationDto {
    /// `a_signer`, `papier_recu`, `signee`.
    pub etat: String,
    pub jours_prevus: u32,
    pub jours_effectifs: u32,
    pub jours_absents: Vec<NaiveDate>,
    pub activites: Vec<String>,
}

/// Une ligne du tableau des semaines d'une classe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemainesEleveDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub semaines_dixiemes: u32,
    pub jours_effectifs: u32,
    /// Stages terminés ou signés sans attestation signée.
    pub attestations_manquantes: u32,
    pub manquantes_dixiemes: u32,
    pub certifie_le: Option<NaiveDate>,
    /// Le décompte certifié ne correspond plus aux attestations du jour.
    pub certification_perimee: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemainesClasseDto {
    pub semaines_dues: Option<u16>,
    pub eleves: Vec<SemainesEleveDto>,
    pub peut_certifier: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseStageDto {
    pub classe: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemainesDuesBody {
    pub semaines: u16,
}

/// Évaluation de l'accueil par l'élève : notes de 1 (pas du tout) à 4 (tout à fait).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisAccueilBody {
    pub accueil: u8,
    pub encadrement: u8,
    pub activites: u8,
    pub securite: u8,
    pub recommande: bool,
    pub commentaire: Option<String>,
}

/// Un stage de l'élève connecté (ou de son enfant), pour l'attestation et l'évaluation de l'accueil.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonAttestationDto {
    pub stage_id: Uuid,
    pub eleve: String,
    pub organisme: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub attestation: Option<AttestationStageDto>,
    pub contestation_en_cours: bool,
    pub peut_evaluer_accueil: bool,
    pub accueil_evalue: bool,
}

/// Agrégat par organisme : moyennes en dixièmes (35 = 3,5 sur 4). Aucun nom d'élève.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccueilOrganismeDto {
    pub organisme_id: Uuid,
    pub organisme: String,
    pub reponses: u32,
    pub accueil: u32,
    pub encadrement: u32,
    pub activites: u32,
    pub securite: u32,
    pub recommandent: u32,
    pub commentaires: Vec<String>,
}
