//! Pièces entrantes de la comptabilité (socle 48, lots CG20 et CG21) : routes `/comptabilite/pieces/*` d'`ent-api`. Antivirus,
//! désarmement, doublon, quarantaine, lecture, contrôles et validation sont décidés par le serveur ; ce client transporte. Le fichier
//! n'est jamais lu ici : un lien pré-signé court mène à la copie d'affichage désarmée.

use ent_types::comptabilite_achats::FactureDetailDto;
use ent_types::comptabilite_pieces::*;
use uuid::Uuid;

use crate::communication::base64_encoder;
use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

fn encoder(valeur: &str) -> String {
    let mut s = String::new();
    for b in valeur.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Adresse de la liste avec ses filtres non vides.
pub fn chemin_liste(f: &FiltrePieces) -> String {
    let mut p: Vec<String> = Vec::new();
    for (k, v) in [
        ("etat", &f.etat),
        ("type_piece", &f.type_piece),
        ("q", &f.q),
    ] {
        if let Some(v) = v.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            p.push(format!("{k}={}", encoder(v)));
        }
    }
    if p.is_empty() {
        "/comptabilite/pieces".to_string()
    } else {
        format!("/comptabilite/pieces?{}", p.join("&"))
    }
}

impl ApiClient {
    /// `GET /comptabilite/pieces?etat=…&type_piece=…&q=…`.
    pub async fn pie_pieces(&self, f: &FiltrePieces) -> Result<Vec<PieceEntranteDto>, ApiError> {
        self.appel(Methode::Get, &chemin_liste(f), None).await
    }

    /// `POST /comptabilite/pieces` : dépôt (le contenu part en base64 ; le serveur déduit le vrai type).
    pub async fn pie_deposer(
        &self,
        nom: &str,
        octets: &[u8],
        canal: &str,
        type_piece: &str,
        fournisseur_id: Option<Uuid>,
    ) -> Result<PieceEntranteDto, ApiError> {
        let b = DeposerPieceBody {
            nom: nom.to_string(),
            contenu_base64: base64_encoder(octets),
            canal: Some(canal.to_string()),
            type_piece: Some(type_piece.to_string()),
            fournisseur_id,
        };
        self.appel(Methode::Post, "/comptabilite/pieces", Some(corps(&b)?))
            .await
    }

    /// `GET /comptabilite/pieces/{id}`.
    pub async fn pie_detail(&self, id: Uuid) -> Result<PieceDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/comptabilite/pieces/{id}"), None)
            .await
    }

    /// `GET /comptabilite/pieces/{id}/lien` : lien court vers la copie d'affichage désarmée.
    pub async fn pie_lien(&self, id: Uuid) -> Result<LienAffichageDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/pieces/{id}/lien"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/pieces/{id}/relire` : nouvelle passe (les ancres du fournisseur choisi s'appliquent).
    pub async fn pie_relire(
        &self,
        id: Uuid,
        fournisseur_id: Option<Uuid>,
    ) -> Result<PieceDetailDto, ApiError> {
        let b = RelirePieceBody { fournisseur_id };
        self.appel(
            Methode::Post,
            &format!("/comptabilite/pieces/{id}/relire"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `POST /comptabilite/pieces/{id}/valider`.
    pub async fn pie_valider(
        &self,
        id: Uuid,
        b: &ValiderPieceBody,
    ) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/pieces/{id}/valider"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/pieces/{id}/classer`.
    pub async fn pie_classer(
        &self,
        id: Uuid,
        type_piece: &str,
    ) -> Result<PieceEntranteDto, ApiError> {
        let b = ClasserPieceBody {
            type_piece: type_piece.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/comptabilite/pieces/{id}/classer"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `POST /comptabilite/pieces/{id}/rejeter`.
    pub async fn pie_rejeter(&self, id: Uuid, motif: &str) -> Result<PieceEntranteDto, ApiError> {
        let b = RejeterPieceBody {
            motif: motif.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/comptabilite/pieces/{id}/rejeter"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `GET /comptabilite/pieces/exactitude`.
    pub async fn pie_exactitude(&self) -> Result<Vec<ExactitudeFournisseurDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/pieces/exactitude", None)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liste_sans_filtre_ni_parametre_vide() {
        assert_eq!(
            chemin_liste(&FiltrePieces::default()),
            "/comptabilite/pieces"
        );
        let f = FiltrePieces {
            etat: Some("a_valider".into()),
            type_piece: Some(" ".into()),
            q: Some("échéance & co".into()),
        };
        assert_eq!(
            chemin_liste(&f),
            "/comptabilite/pieces?etat=a_valider&q=%C3%A9ch%C3%A9ance%20%26%20co"
        );
    }
}
