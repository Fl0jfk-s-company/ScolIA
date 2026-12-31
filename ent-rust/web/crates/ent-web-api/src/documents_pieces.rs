//! Pièces demandées aux familles hors inscriptions (socle 7, lot D5). Le serveur décide de tout.

use ent_types::documents_pieces::{
    AnnulerDemandePieceBody, ControlerPieceBody, DemanderPieceBody, DemandesCreeesDto,
    DeposerPieceBody, PieceAControlerDto, PieceManquanteDto, PiecesSujetDto, TypePieceDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

/// Adresse du PDF désarmé d'une pièce (téléchargement avec le cookie de session).
pub fn lien_fichier_piece(piece_id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/documents/pieces/{piece_id}/fichier")
}

fn corps<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_else(|_| json!({}))
}

impl ApiClient {
    pub async fn pieces_types(&self) -> Result<Vec<TypePieceDto>, ApiError> {
        self.appel(Methode::Get, "/documents/pieces/types", None)
            .await
    }

    pub async fn pieces_demander(
        &self,
        b: &DemanderPieceBody,
    ) -> Result<DemandesCreeesDto, ApiError> {
        self.appel(Methode::Post, "/documents/pieces/demandes", Some(corps(b)))
            .await
    }

    pub async fn pieces_annuler(&self, id: Uuid, motif: String) -> Result<(), ApiError> {
        let b = AnnulerDemandePieceBody { motif };
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/documents/pieces/demandes/{id}/annuler"),
                Some(corps(&b)),
            )
            .await?;
        Ok(())
    }

    pub async fn pieces_relancer(&self, id: Uuid) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/documents/pieces/demandes/{id}/relancer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn pieces_deposer(
        &self,
        demande_id: Uuid,
        b: &DeposerPieceBody,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/documents/pieces/demandes/{demande_id}/depot"),
                Some(corps(b)),
            )
            .await?;
        Ok(())
    }

    pub async fn pieces_de_l_eleve(
        &self,
        eleve_id: Uuid,
    ) -> Result<Vec<PieceManquanteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/documents/pieces/eleves/{eleve_id}"),
            None,
        )
        .await
    }

    pub async fn pieces_mes_demandes(&self) -> Result<Vec<PiecesSujetDto>, ApiError> {
        self.appel(Methode::Get, "/documents/pieces/mes-demandes", None)
            .await
    }

    pub async fn pieces_a_controler(&self) -> Result<Vec<PieceAControlerDto>, ApiError> {
        self.appel(Methode::Get, "/documents/pieces/a-controler", None)
            .await
    }

    pub async fn pieces_controler(
        &self,
        piece_id: Uuid,
        b: &ControlerPieceBody,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/documents/pieces/{piece_id}/controle"),
                Some(corps(b)),
            )
            .await?;
        Ok(())
    }
}
