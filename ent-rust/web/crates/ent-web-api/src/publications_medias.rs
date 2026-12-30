//! Socle 17, lots AN5 et AN7 : images des publications (accords d'image jugés par le serveur à chaque affichage),
//! signalements, traductions relues et courriers papier.

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ImagePublicationDto {
    pub id: Uuid,
    pub texte_alternatif: String,
    /// `visible` | `accord_manquant` | `masquee`.
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignalementImageDto {
    pub id: Uuid,
    pub publication_id: Uuid,
    pub image_id: Uuid,
    pub titre: String,
    pub motif_code: String,
    #[serde(default)]
    pub commentaire: Option<String>,
    pub masque_image: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TraductionDto {
    pub id: Uuid,
    pub langue: String,
    pub falc: bool,
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    pub relue: bool,
}

/// Adresse d'une image pour une balise `<img>` (cookie de session, par le relais ; 404 sans droit ou sans accord).
pub fn adresse_image_publication(publication: Uuid, image: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/publications/{publication}/images/{image}")
}

/// Lot de courriers papier (PDF).
pub fn lien_courriers_publication(publication: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/publications/{publication}/courriers.pdf")
}

impl ApiClient {
    pub async fn images_publication(&self, id: Uuid) -> Result<Vec<ImagePublicationDto>, ApiError> {
        self.appel(Methode::Get, &format!("/publications/{id}/images"), None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn ajouter_image_publication(
        &self,
        id: Uuid,
        content_type: &str,
        contenu_base64: &str,
        texte_alternatif: &str,
        aucune_personne: bool,
        eleves: &[Uuid],
    ) -> Result<ImagePublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/images"),
            Some(json!({
                "content_type": content_type,
                "contenu_base64": contenu_base64,
                "texte_alternatif": texte_alternatif,
                "aucune_personne": aucune_personne,
                "eleves": eleves,
            })),
        )
        .await
    }

    /// Élèves auteurs d'une production montrée par l'image (accord « publication des productions »).
    pub async fn declarer_auteurs_image(
        &self,
        id: Uuid,
        image: Uuid,
        eleves: &[Uuid],
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/images/{image}/auteurs"),
            Some(json!({ "eleves": eleves })),
        )
        .await
    }

    pub async fn supprimer_image_publication(&self, id: Uuid, image: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/publications/{id}/images/{image}"),
            None,
        )
        .await
    }

    pub async fn signaler_image_publication(
        &self,
        id: Uuid,
        image: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/images/{image}/signaler"),
            Some(json!({ "motif_code": motif })),
        )
        .await
    }

    pub async fn signalements_images(&self) -> Result<Vec<SignalementImageDto>, ApiError> {
        self.appel(Methode::Get, "/publications/signalements", None)
            .await
    }

    pub async fn traiter_signalement_image(
        &self,
        id: Uuid,
        maintenir: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/signalements/{id}/traiter"),
            Some(json!({ "maintenir": maintenir })),
        )
        .await
    }

    pub async fn traductions_publication(&self, id: Uuid) -> Result<Vec<TraductionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/publications/{id}/traductions"),
            None,
        )
        .await
    }

    pub async fn saisir_traduction_publication(
        &self,
        id: Uuid,
        langue: &str,
        falc: bool,
        titre: &str,
        corps: &str,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/traductions"),
            Some(json!({ "langue": langue, "falc": falc, "titre": titre, "corps": corps })),
        )
        .await
    }

    pub async fn relire_traduction_publication(
        &self,
        id: Uuid,
        traduction: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/traductions/{traduction}/relire"),
            Some(json!({})),
        )
        .await
    }
}
