//! Publications de l'établissement (socle 17, AN1b) : routes `/publications` d'`ent-api`. Le droit et la portée de
//! l'auteur (`annonces.publier`), l'aperçu chiffré et le contrôle du lien des responsables sont jugés par le serveur.

use chrono::NaiveDate;
use ent_types::publications::{
    ApercuPublicationDto, ConfirmationPublicationBody, CorrectionBody, HistoriquePublicationDto,
    NouvellePublicationBody, ProgrammationBody, PublicationDto, PublicationFilDto,
    RubriquePublicationDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /publications` : mes publications (tout l'établissement pour qui publie à ce niveau).
    pub async fn publications(&self) -> Result<Vec<PublicationDto>, ApiError> {
        self.appel(Methode::Get, "/publications", None).await
    }

    /// `POST /publications` : brouillon.
    pub async fn creer_publication(
        &self,
        b: &NouvellePublicationBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(Methode::Post, "/publications", Some(corps(b)?))
            .await
    }

    /// `POST /publications/{id}/apercu` : calcule les destinataires, n'envoie rien.
    pub async fn apercu_publication(&self, id: Uuid) -> Result<ApercuPublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/apercu"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /publications/{id}/publier` : confirmation de l'aperçu (le serveur recalcule et compare l'empreinte).
    pub async fn publier_publication(
        &self,
        id: Uuid,
        b: &ConfirmationPublicationBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/publier"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /publications/{id}/retirer` : motif obligatoire.
    pub async fn retirer_publication(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/retirer"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /publications/fil` : ce qui m'a été adressé.
    pub async fn fil_publications(&self) -> Result<Vec<PublicationFilDto>, ApiError> {
        self.appel(Methode::Get, "/publications/fil", None).await
    }

    /// `POST /publications/{id}/lue`.
    pub async fn marquer_publication_lue(&self, id: Uuid) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/lue"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /publications/rubriques`.
    pub async fn rubriques_publications(&self) -> Result<Vec<RubriquePublicationDto>, ApiError> {
        self.appel(Methode::Get, "/publications/rubriques", None)
            .await
    }

    // ───────────── Cycle de vie (AN2a) ─────────────

    /// `GET /publications/a-valider` : ce qui attend mon second regard (autres auteurs, portée établissement).
    pub async fn publications_a_valider(&self) -> Result<Vec<PublicationDto>, ApiError> {
        self.appel(Methode::Get, "/publications/a-valider", None)
            .await
    }

    /// `PUT /publications/{id}` : modifie un brouillon ou une publication renvoyée (nouvelle version).
    pub async fn modifier_publication(
        &self,
        id: Uuid,
        titre: &str,
        chapeau: Option<&str>,
        corps: &str,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/publications/{id}"),
            Some(json!({ "titre": titre, "chapeau": chapeau, "corps": corps })),
        )
        .await
    }

    /// `POST /publications/{id}/soumettre`.
    pub async fn soumettre_publication(&self, id: Uuid) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/soumettre"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /publications/{id}/valider` : avec l'empreinte de l'aperçu vu par le valideur.
    pub async fn valider_publication(
        &self,
        id: Uuid,
        b: &ConfirmationPublicationBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/valider"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /publications/{id}/renvoyer` : commentaire obligatoire.
    pub async fn renvoyer_publication(
        &self,
        id: Uuid,
        commentaire: &str,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/renvoyer"),
            Some(json!({ "commentaire": commentaire })),
        )
        .await
    }

    /// `POST /publications/{id}/programmer`.
    pub async fn programmer_publication(
        &self,
        id: Uuid,
        b: &ProgrammationBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/programmer"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /publications/{id}/annuler-programmation`.
    pub async fn annuler_programmation_publication(
        &self,
        id: Uuid,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/annuler-programmation"),
            Some(json!({})),
        )
        .await
    }

    /// `PUT /publications/{id}/affichage` : fin d'affichage (`None` : sans fin).
    pub async fn regler_affichage_publication(
        &self,
        id: Uuid,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/publications/{id}/affichage"),
            Some(json!({ "jusqu_au": jusqu_au })),
        )
        .await
    }

    /// `PUT /publications/{id}/epingle` : fin d'épingle (`None` : désépingler).
    pub async fn epingler_publication(
        &self,
        id: Uuid,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/publications/{id}/epingle"),
            Some(json!({ "jusqu_au": jusqu_au })),
        )
        .await
    }

    /// `POST /publications/{id}/corriger` : nouvelle version avec motif.
    pub async fn corriger_publication(
        &self,
        id: Uuid,
        b: &CorrectionBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/corriger"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /publications/{id}/historique` : versions et journal.
    pub async fn historique_publication(
        &self,
        id: Uuid,
    ) -> Result<HistoriquePublicationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/publications/{id}/historique"),
            None,
        )
        .await
    }
}
