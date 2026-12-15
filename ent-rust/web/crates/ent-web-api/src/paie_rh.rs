//! Socle 49 (paie), lot RH-W1 : lectures « Mon espace salarié » : `/rh/mon-dossier`, `/rh/mes-contrats`,
//! `/rh/compteurs/moi` d'`ent-api`, inchangées. Le serveur renvoie 404 à un agent sans fiche de salarié ;
//! types d'`ent-types::paie_rh`. Aucun NIR ni IBAN ne passe par ces lectures.

use ent_types::paie_rh::{ContratDto, DossierDto, SoldeDto};

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /rh/mon-dossier` : pièces déposées, manquantes et échues de mes fiches de salarié.
    pub async fn rh_mon_dossier(&self) -> Result<Vec<DossierDto>, ApiError> {
        self.appel(Methode::Get, "/rh/mon-dossier", None).await
    }

    /// `GET /rh/mes-contrats` : mes contrats et avenants.
    pub async fn rh_mes_contrats(&self) -> Result<Vec<ContratDto>, ApiError> {
        self.appel(Methode::Get, "/rh/mes-contrats", None).await
    }

    /// `GET /rh/compteurs/moi` : mes soldes de congés, repos et heures.
    pub async fn rh_mes_compteurs(&self) -> Result<Vec<SoldeDto>, ApiError> {
        self.appel(Methode::Get, "/rh/compteurs/moi", None).await
    }
}
