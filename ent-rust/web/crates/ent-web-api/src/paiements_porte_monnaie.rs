//! Porte-monnaie de cantine (socle 25, lot P9) : routes `/paiements/porte-monnaies*` et `/paiements/mon-porte-monnaie`
//! d'`ent-api`. Le serveur décide (droits, solde jamais refusé pour un repas, plancher en alerte seulement) ; ce client transporte.

use ent_types::paiements_porte_monnaie::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /paiements/porte-monnaies` : ceux d'un foyer, ou de l'établissement.
    pub async fn porte_monnaies(
        &self,
        foyer: Option<Uuid>,
    ) -> Result<Vec<PorteMonnaieDto>, ApiError> {
        let chemin = match foyer {
            Some(f) => format!("/paiements/porte-monnaies?foyer_id={f}"),
            None => "/paiements/porte-monnaies".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /paiements/porte-monnaies/eleves` : les élèves d'un foyer qui n'ont pas encore de porte-monnaie.
    pub async fn porte_monnaie_eleves_sans(
        &self,
        foyer: Uuid,
    ) -> Result<Vec<EleveSansPorteMonnaieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/porte-monnaies/eleves?foyer_id={foyer}"),
            None,
        )
        .await
    }

    /// `POST /paiements/porte-monnaies`.
    pub async fn porte_monnaie_ouvrir(
        &self,
        b: &OuvrirPorteMonnaieBody,
    ) -> Result<PorteMonnaieDto, ApiError> {
        self.appel(Methode::Post, "/paiements/porte-monnaies", Some(corps(b)?))
            .await
    }

    /// `POST /paiements/porte-monnaies/{id}/recharge`.
    pub async fn porte_monnaie_recharger(
        &self,
        id: Uuid,
        b: &RechargeBody,
    ) -> Result<MouvementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/porte-monnaies/{id}/recharge"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /paiements/porte-monnaies/{id}/mouvements`.
    pub async fn porte_monnaie_mouvements(&self, id: Uuid) -> Result<Vec<MouvementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/porte-monnaies/{id}/mouvements"),
            None,
        )
        .await
    }

    /// `POST /paiements/porte-monnaies/{id}/mouvements/{mvt}/annulation`.
    pub async fn porte_monnaie_annuler(
        &self,
        id: Uuid,
        mvt: Uuid,
        b: &AnnulerMouvementBody,
    ) -> Result<MouvementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/porte-monnaies/{id}/mouvements/{mvt}/annulation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /paiements/porte-monnaies/tarifs`.
    pub async fn porte_monnaie_tarifs(&self) -> Result<Vec<TarifDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/porte-monnaies/tarifs", None)
            .await
    }

    /// `PUT /paiements/porte-monnaies/tarifs`.
    pub async fn porte_monnaie_tarif_poser(&self, b: &TarifBody) -> Result<TarifDto, ApiError> {
        self.appel(
            Methode::Put,
            "/paiements/porte-monnaies/tarifs",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /paiements/mon-porte-monnaie` : le solde de mes enfants (famille) ou le mien (élève, solde seul).
    pub async fn mon_porte_monnaie(&self) -> Result<Vec<MonPorteMonnaieDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mon-porte-monnaie", None)
            .await
    }
}
