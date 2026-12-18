//! Types JSON des routes `/documents/coffre*` et de mise à disposition du socle 7 (lots D4 et D12) : le coffre de la
//! famille, de l'élève et de l'agent, les accusés d'ouverture, les mises à disposition.
//!
//! Aucune règle ici : le serveur décide (lien avec autorité parentale relu au jour, sensibilité, document annulé ou remplacé,
//! parents séparés). Les réponses ne portent jamais le contenu d'un document : seulement son titre, sa nature et ses dates.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Filtres du coffre (adresse : `?eleve_id&pour_moi&annee&famille`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltreCoffreDto {
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    /// Les documents qui ne parlent d'aucun élève (« pour moi »).
    #[serde(default)]
    pub pour_moi: bool,
    #[serde(default)]
    pub annee: Option<i32>,
    /// Préfixe du code de nature (`inscriptions.`, `eleve.`…).
    #[serde(default)]
    pub famille: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneCoffreDto {
    pub mise_a_disposition_id: Uuid,
    pub document_id: Uuid,
    pub nature_code: String,
    pub titre: String,
    #[serde(default)]
    pub numero_affiche: Option<String>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub sensibilite: String,
    pub depuis: DateTime<Utc>,
    /// Vide tant que le document n'a jamais été ouvert.
    #[serde(default)]
    pub premiere_ouverture_le: Option<DateTime<Utc>>,
    pub numero_version: i32,
}

/// Un accusé d'ouverture (personnel : registre des documents et lecture du domaine).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccuseDto {
    pub mise_a_disposition_id: Uuid,
    /// `personne`, `eleve` ou `agent`.
    pub titulaire: String,
    pub destinataire: String,
    pub canal: String,
    pub depuis: DateTime<Utc>,
    #[serde(default)]
    pub premiere_ouverture_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub retiree_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub retrait_motif: Option<String>,
    /// La nature demande l'accusé (convocation, notification).
    pub accuse_demande: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NonOuvertDto {
    pub document_id: Uuid,
    pub mise_a_disposition_id: Uuid,
    pub nature_code: String,
    pub depuis: DateTime<Utc>,
}

/// Destinataire d'une mise à disposition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
pub enum DestinataireDto {
    Personne(Uuid),
    Eleve(Uuid),
    Agent(Uuid),
}

/// Corps de `POST /documents/{id}/mises-a-disposition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MettreADispositionDto {
    pub destinataire: DestinataireDto,
}

/// Corps de `POST /documents/mises-a-disposition/{id}/retrait` et `/rendre` : le motif est obligatoire (3 à 500 caractères).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifDto {
    pub motif: String,
}

/// Réponse d'une mise à disposition créée ou rendue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MiseADispositionDto {
    pub mise_a_disposition_id: Uuid,
}

/// Réponse d'un retrait : `ouvert_avant` signale que le titulaire avait déjà ouvert le document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetraitDto {
    pub ouvert_avant: bool,
}

/// Filtres du registre des documents émis (`GET /documents/registre?eleve_id&nature_code&etat&limite`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltreRegistreDto {
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub nature_code: Option<String>,
    #[serde(default)]
    pub etat: Option<String>,
    /// De 1 à 500 (100 par défaut).
    #[serde(default)]
    pub limite: Option<i64>,
}

/// Une ligne du registre : le titre véritable si le droit du domaine couvre le sujet, le titre neutre sinon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneRegistreDto {
    pub document_id: Uuid,
    pub nature_code: String,
    #[serde(default)]
    pub numero_affiche: Option<String>,
    pub etat: String,
    pub titre: String,
    /// Le titre est neutre : le lecteur n'a pas le droit du domaine sur ce document.
    pub titre_neutre_servi: bool,
    pub sensibilite: String,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub version_courante: i32,
    pub cree_le: DateTime<Utc>,
}

/// Un destinataire possible d'une mise à disposition (`GET /documents/{id}/destinataires`) : une aide, jamais un droit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinatairePossibleDto {
    pub destinataire: DestinataireDto,
    pub libelle: String,
    /// Le destinataire a un compte : le document arrivera dans son coffre.
    pub au_coffre: bool,
}
