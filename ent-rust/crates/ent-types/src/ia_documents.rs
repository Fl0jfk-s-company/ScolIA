//! Socle 30 (assistant IA), lot CH7b : base documentaire de l'établissement. JSON identique à celui de `ent-api/src/ia.rs` (routes `/ia/documents*`).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Recherche ou question dans les documents publiés pour la personne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionDocumentIaBody {
    pub question: String,
}

/// Un document publié qui correspond : titre et court extrait, jamais le texte entier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDocumentIa {
    pub id: Uuid,
    pub titre: String,
    pub extrait: String,
}

/// Réponse : texte de l'assistant (absent si aucun modèle n'a répondu) et sources, toujours montrées.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseDocumentIa {
    pub reponse: Option<String>,
    pub sources: Vec<SourceDocumentIa>,
    pub avec_modele: bool,
    pub mention: Option<String>,
}

/// Création d'une entrée de documentation (`ia.parametrer`). Public : `personnels`, `familles`, `eleves` ou `tous`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerDocumentIaBody {
    pub titre: String,
    pub public_vise: String,
    pub texte: String,
    #[serde(default)]
    pub document_source_id: Option<Uuid>,
}

/// Une entrée vue par la gestion. État : `a_valider`, `validee` ou `retiree`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentGereIa {
    pub id: Uuid,
    pub titre: String,
    pub public_vise: String,
    pub etat: String,
    pub cree_par: Uuid,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub validee_le: Option<chrono::DateTime<chrono::Utc>>,
    pub retiree_le: Option<chrono::DateTime<chrono::Utc>>,
}
