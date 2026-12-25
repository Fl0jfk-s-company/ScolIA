//! Pilotage agrégé des paiements (socle 25, lot P11) : `GET /paiements/pilotage` d'`ent-api`. Le serveur décide (droit
//! `facturation.pilotage`, cloisonnement, seuil de diffusion) ; ce client transporte. Aucune donnée nominative.

use ent_types::paiements_pilotage::PilotagePaiementsDto;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/pilotage`.
    pub async fn pilotage_paiements(&self) -> Result<PilotagePaiementsDto, ApiError> {
        self.appel(Methode::Get, "/paiements/pilotage", None).await
    }
}
