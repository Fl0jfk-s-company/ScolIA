//! Service « identité et identifiants » d'un élève (socle 2, lots E2 et E3) : changement d'état
//! civil, nom d'usage, confirmation / contestation / révocation d'un identifiant, badge perdu, et
//! les pièces du dossier qui justifient un changement. Le serveur décide de tout (droits, règles de
//! date, pièce admise) ; ce client transporte.

use ent_types::identifiants::{
    BadgePerduBody, ConfirmerIdentifiantBody, IdentifiantDto, MotifIdentifiantBody,
    ResultatIdentifiantDto,
};
use ent_types::identite::{ChangerEtatCivilBody, DefinirUsageBody, ResultatIdentiteDto};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Un document du dossier d'un élève (métadonnées seulement, jamais le contenu).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PieceEleve {
    pub id: Uuid,
    pub titre: String,
    pub tiroir: String,
    pub confidentialite: String,
    /// Faux : le serveur refuse l'ouverture à ce lecteur (autorisation à demander).
    #[serde(default)]
    pub accessible: bool,
}

/// Lien court vers le fichier d'une pièce (`POST /documents/{id}/lien`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LienPiece {
    pub url: String,
}

/// Dépôt d'une pièce justificative (`POST /eleves/{id}/documents`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NouvellePieceEleve {
    pub titre: String,
    pub tiroir: String,
    pub confidentialite: String,
    pub mime_type: String,
    pub contenu_base64: String,
}

impl ApiClient {
    /// `POST /eleves/{id}/identite/changements` (ELV-04) : la personne a changé à une date.
    pub async fn changer_etat_civil_eleve(
        &self,
        eleve: Uuid,
        body: &ChangerEtatCivilBody,
    ) -> Result<ResultatIdentiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/identite/changements"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /eleves/{id}/identite/usages` (ELV-05) : nom ou prénom d'usage.
    pub async fn definir_usage_eleve(
        &self,
        eleve: Uuid,
        body: &DefinirUsageBody,
    ) -> Result<ResultatIdentiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/identite/usages"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /eleves/{id}/identifiants/{identifiant}/confirmer`.
    pub async fn confirmer_identifiant_eleve(
        &self,
        eleve: Uuid,
        identifiant: Uuid,
        source: &str,
    ) -> Result<IdentifiantDto, ApiError> {
        let b = ConfirmerIdentifiantBody {
            source: source.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/identifiants/{identifiant}/confirmer"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `POST /eleves/{id}/identifiants/{identifiant}/contester`.
    pub async fn contester_identifiant_eleve(
        &self,
        eleve: Uuid,
        identifiant: Uuid,
        motif: &str,
    ) -> Result<IdentifiantDto, ApiError> {
        let b = MotifIdentifiantBody {
            motif: motif.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/identifiants/{identifiant}/contester"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `POST /eleves/{id}/identifiants/{identifiant}/revoquer` (la ligne est conservée).
    pub async fn revoquer_identifiant_eleve(
        &self,
        eleve: Uuid,
        identifiant: Uuid,
        motif: &str,
    ) -> Result<IdentifiantDto, ApiError> {
        let b = MotifIdentifiantBody {
            motif: motif.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/identifiants/{identifiant}/revoquer"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `POST /eleves/{id}/badge/perdu` (ELV-41) : l'ancien badge est révoqué, le nouveau actif.
    pub async fn declarer_badge_perdu_eleve(
        &self,
        eleve: Uuid,
        nouveau_badge: Option<String>,
    ) -> Result<Option<ResultatIdentifiantDto>, ApiError> {
        let b = BadgePerduBody { nouveau_badge };
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/badge/perdu"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `GET /eleves/{id}/documents` : les pièces du dossier (métadonnées).
    pub async fn pieces_eleve(&self, eleve: Uuid) -> Result<Vec<PieceEleve>, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve}/documents"), None)
            .await
    }

    /// `POST /documents/{id}/lien` : adresse courte du fichier, droits relus par le serveur.
    pub async fn lien_piece_eleve(&self, document: Uuid) -> Result<LienPiece, ApiError> {
        self.appel(Methode::Post, &format!("/documents/{document}/lien"), None)
            .await
    }

    /// `POST /eleves/{id}/documents` : dépose une pièce ; renvoie son identifiant.
    pub async fn deposer_piece_eleve(
        &self,
        eleve: Uuid,
        piece: &NouvellePieceEleve,
    ) -> Result<PieceEleve, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/documents"),
            Some(corps(piece)?),
        )
        .await
    }
}
