//! Types JSON des signatures, du parapheur, du libre-service et des gestes sur un document émis (socle 7, lots D2, D3,
//! D6, D12, D13). Aucune règle ici : le serveur décide qui peut lire, signer, lancer, annuler.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une ligne « à signer » (ses documents) ou du parapheur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneASignerDto {
    pub signataire_id: Uuid,
    pub circuit_id: Uuid,
    pub document_id: Uuid,
    pub nature_code: String,
    pub titre: String,
    pub role: String,
    pub echeance: Option<NaiveDate>,
    /// Modes proposés : `passkey`, `code_sms`, `guichet`, `papier`.
    pub modes: Vec<String>,
    /// Formule imprimée quand la signature est donnée par délégation.
    #[serde(default)]
    pub formule_delegation: Option<String>,
}

/// Lancer un circuit de signature sur un document émis.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LancerCircuitDto {
    /// Les responsables de l'élève du document (ou l'élève majeur).
    #[serde(default)]
    pub titulaires: bool,
    /// Agents signataires « pour l'établissement ».
    #[serde(default)]
    pub agents_etablissement: Vec<Uuid>,
    #[serde(default)]
    pub echeance: Option<NaiveDate>,
    /// Les uns après les autres (sinon tous en même temps).
    #[serde(default)]
    pub sequentiel: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CircuitLanceDto {
    pub circuit_id: Uuid,
    pub signataires: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignataireDto {
    pub id: Uuid,
    pub rang: i16,
    pub role: String,
    pub libelle_role: String,
    pub nom: String,
    pub etat: String,
    pub requis: bool,
    pub niveau_obtenu: Option<String>,
    pub methode: Option<String>,
    /// Modes permis pour ce signataire : `passkey`, `code_sms`, `guichet`, `papier`.
    #[serde(default)]
    pub modes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CircuitDto {
    pub id: Uuid,
    pub document_id: Uuid,
    pub nature_code: String,
    pub etat: String,
    pub echeance: Option<NaiveDate>,
    pub complet: bool,
    /// Vrai quand le PDF signé et le dossier de preuve se téléchargent.
    pub pdf_signe: bool,
    pub preuve: bool,
    pub signataires: Vec<SignataireDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifSignatureDto {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefiPasskeyDocumentDto {
    pub defi_id: Uuid,
    pub intention: String,
    pub empreinte: String,
    /// `RequestChallengeResponse` WebAuthn.
    pub options: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignerPasskeyDto {
    pub defi_id: Uuid,
    pub credential: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefiCodeDto {
    pub defi_id: Uuid,
    /// Numéro (ou adresse) masqué où le code vient de partir.
    pub canal_masque: String,
    pub intention: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignerCodeDto {
    pub defi_id: Uuid,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureFaiteDto {
    pub circuit_complet: bool,
    pub avertissement: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationSignaturesDto {
    pub nb_signatures: usize,
    pub conforme: bool,
}

/// Un agent qui peut signer pour l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSignataireDto {
    pub agent_id: Uuid,
    pub nom: String,
}

// ───────────── Libre-service ─────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NatureLibreServiceDto {
    pub nature_code: String,
    pub libelle: String,
    pub ouvert: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnfantLibreServiceDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffreLibreServiceDto {
    pub enfants: Vec<EnfantLibreServiceDto>,
    pub natures: Vec<NatureLibreServiceDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeLibreServiceDto {
    pub nature_code: String,
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageLibreServiceDto {
    pub nature_code: String,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentDemandeDto {
    pub document_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelanceDto {
    pub famille: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanRelanceDto {
    pub relances: usize,
    pub deja_relances: usize,
    pub sans_adresse: usize,
}

/// `POST /signatures/circuits/{id}/prolongation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProlongerCircuitDto {
    pub echeance: NaiveDate,
}

/// `POST /signatures/signataires/{id}/remplacement` : un autre agent signe pour l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemplacerSignataireDto {
    pub agent_id: Uuid,
    pub motif: String,
}

/// `POST /signatures/signataires/{id}/guichet` : l'agent constate la signature faite devant lui.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstatGuichetDto {
    /// `carte_identite`, `passeport`, `titre_sejour`, `permis`, `carte_professionnelle`, `autre`.
    pub identite_vue: String,
    /// Avec le code reçu sur le téléphone du dossier ; sans, la signature est dite « simple ».
    #[serde(default)]
    pub defi_id: Option<Uuid>,
    #[serde(default)]
    pub code: Option<String>,
}

/// `POST /signatures/signataires/{id}/papier` : le scan du papier signé (PDF, JPEG ou PNG).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerPapierDto {
    pub fichier_base64: String,
}

/// `POST /signatures/signataires/{id}/papier/controle`. Le refus demande un motif.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlerPapierDto {
    pub valider: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

/// Issue d'une signature constatée ou d'un papier validé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstatFaitDto {
    pub circuit_complet: bool,
    pub avertissement: Option<String>,
}
