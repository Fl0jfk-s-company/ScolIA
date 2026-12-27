//! Types JSON du socle 4, lot A5 : procuration temporaire (ADM-83), carte de retrait (ADM-92) et vérification à
//! l'accueil. Aucune règle ici : le serveur décide.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Demande d'un titulaire (espace famille).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcurationDemandeDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub telephone: Option<String>,
    pub relation: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `signer_quotidien`, `justifier_absence`, `remise`, `recevoir_urgences`.
    pub droits: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcurationDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nom: String,
    pub prenom: String,
    pub telephone: Option<String>,
    pub relation: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub droits: Vec<String>,
    /// `demandee`, `active`, `refusee`, `revoquee`, `terminee` (active dont la date de fin est passée).
    pub statut: String,
    pub refus_motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    /// Secrétariat seulement : le nom correspond à une personne visée par une interdiction.
    #[serde(default)]
    pub interdiction: bool,
    /// Secrétariat seulement : fiches existantes du même nom, pour rattacher sans doublon.
    #[serde(default)]
    pub fiches_proches: Vec<FicheProcheDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FicheProcheDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProcurationDecisionDto {
    pub accepter: bool,
    /// Rattacher à une fiche existante ; sinon une fiche est créée.
    #[serde(default)]
    pub personne_id: Option<Uuid>,
    #[serde(default)]
    pub motif: Option<String>,
}

/// Personne à qui une carte peut être émise aujourd'hui.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarteEligibleDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub relation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarteRetraitDto {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub emise_le: DateTime<Utc>,
    pub expire_le: NaiveDate,
    pub revoquee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CartesEleveDto {
    pub eleve_id: Uuid,
    pub eligibles: Vec<CarteEligibleDto>,
    pub cartes: Vec<CarteRetraitDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarteEmissionDto {
    pub personne_id: Uuid,
    /// Au plus un an ; un an par défaut.
    #[serde(default)]
    pub expire_le: Option<NaiveDate>,
}

/// Carte émise : seule réponse qui porte le code (le serveur n'en garde que l'empreinte).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CarteEmiseDto {
    pub id: Uuid,
    pub code: String,
    /// Modules du QR code (une chaîne de `0`/`1` par ligne, `1` = sombre, sans zone de silence).
    pub qr: Vec<String>,
    pub expire_le: NaiveDate,
    pub eleve: String,
    pub personne: String,
}

impl std::fmt::Debug for CarteEmiseDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CarteEmiseDto")
            .field("id", &self.id)
            .field("code", &"***")
            .finish()
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CarteVerificationDto {
    pub code: String,
}

impl std::fmt::Debug for CarteVerificationDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CarteVerificationDto { code: *** }")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarteVerifieeDto {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub classe: Option<String>,
    pub personne_id: Uuid,
    pub personne_nom: String,
    pub personne_prenom: String,
    pub relation: Option<String>,
    /// `autorisee`, `interdite`, `sans_cible`, `non_autorisee` (jugé aujourd'hui).
    pub verdict: String,
    pub absent_ce_matin: bool,
    pub en_sortie: bool,
    pub prevenu: bool,
    pub acces_interdit: bool,
}
