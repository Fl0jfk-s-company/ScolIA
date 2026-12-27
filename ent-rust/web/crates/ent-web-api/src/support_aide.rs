//! Comparaison avec l'outil officiel, support de l'éditeur, état du service et aide (socle 28, MS7 à MS10). Routes
//! d'`ent-api/src/support_aide.rs`.

use ent_types::aide::{AideVue, FicheVue, MarquerAide};
use ent_types::doublon::{
    ComparerMesNotes, DeposerDoublon, DoublonVue, EcartVue, MesNotesComparees, TraiterEcart,
};
use ent_types::etat_service::EtatService;
use ent_types::mise_en_service::CocherEtape;
use ent_types::support_editeur::*;
use serde::Serialize;
use uuid::Uuid;

use crate::communication::encoder_requete;
use crate::{ApiClient, ApiError, Methode};

const DOUBLON: &str = "/mise-en-service/doublon";

fn corps<T: Serialize>(b: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(b)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn doublon(&self) -> Result<DoublonVue, ApiError> {
        self.appel(Methode::Get, DOUBLON, None).await
    }

    /// Rend l'identifiant du dépôt, pour en montrer les écarts.
    pub async fn doublon_deposer(&self, b: &DeposerDoublon) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, DOUBLON, corps(b)?).await
    }

    /// Le professeur compare un de ses cours ; rien n'est gardé.
    pub async fn doublon_mes_notes(
        &self,
        b: &ComparerMesNotes,
    ) -> Result<MesNotesComparees, ApiError> {
        self.appel(Methode::Post, &format!("{DOUBLON}/mes-notes"), corps(b)?)
            .await
    }

    pub async fn doublon_ecarts(&self, depot: Uuid) -> Result<Vec<EcartVue>, ApiError> {
        self.appel(Methode::Get, &format!("{DOUBLON}/{depot}"), None)
            .await
    }

    pub async fn doublon_traiter(&self, ecart: Uuid, b: &TraiterEcart) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("{DOUBLON}/ecarts/{ecart}"),
            corps(b)?,
        )
        .await
    }

    pub async fn support(&self) -> Result<SupportVue, ApiError> {
        self.appel(Methode::Get, "/support", None).await
    }

    /// Rend le numéro de la demande.
    pub async fn support_ouvrir(&self, b: &OuvrirDemande) -> Result<i32, ApiError> {
        self.appel(Methode::Post, "/support", corps(b)?).await
    }

    pub async fn support_changer(&self, demande: Uuid, etat: &str) -> Result<(), ApiError> {
        let b = ChangerDemande { etat: etat.into() };
        self.appel(Methode::Put, &format!("/support/{demande}"), corps(&b)?)
            .await
    }

    pub async fn support_ecrire(&self, demande: Uuid, b: &EcrireDemande) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/support/{demande}/messages"),
            corps(b)?,
        )
        .await
    }

    pub async fn support_decider(&self, id: Uuid, b: &DeciderAutorisation) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/support/autorisations/{id}"),
            corps(b)?,
        )
        .await
    }

    pub async fn support_revoquer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/support/autorisations/{id}"),
            None,
        )
        .await
    }

    pub async fn etat_service(&self) -> Result<EtatService, ApiError> {
        self.appel(Methode::Get, "/etat-service", None).await
    }

    pub async fn etat_service_alerte(&self, oui: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/etat-service/alerte",
            corps(&CocherEtape { faite: oui })?,
        )
        .await
    }

    pub async fn aide(&self) -> Result<AideVue, ApiError> {
        self.appel(Methode::Get, "/aide", None).await
    }

    pub async fn aide_chercher(&self, question: &str) -> Result<Vec<FicheVue>, ApiError> {
        let q = encoder_requete(question);
        self.appel(Methode::Get, &format!("/aide/recherche?q={q}"), None)
            .await
    }

    pub async fn aide_ecran(&self, chemin: &str) -> Result<Vec<FicheVue>, ApiError> {
        let e = encoder_requete(chemin);
        self.appel(Methode::Get, &format!("/aide/recherche?ecran={e}"), None)
            .await
    }

    pub async fn aide_marquer(&self, code: &str, fait: bool) -> Result<(), ApiError> {
        let b = MarquerAide {
            code: code.into(),
            fait,
        };
        self.appel(Methode::Put, "/aide/suivi", corps(&b)?).await
    }
}
