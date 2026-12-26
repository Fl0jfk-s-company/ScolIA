//! Publications de l'établissement (socle 17, AN1b) : routes `/publications` d'`ent-api`. Le droit et la portée de
//! l'auteur (`annonces.publier`), l'aperçu chiffré et le contrôle du lien des responsables sont jugés par le serveur.

use chrono::NaiveDate;
use ent_types::publications::{
    ApercuPublicationDto, ApercuRelanceDto, ConfirmationPublicationBody, CorrectionBody,
    FamilleNonToucheeDto, HistoriquePublicationDto, NouvellePublicationBody, PriseConnaissanceDto,
    ProgrammationBody, PublicationDto, PublicationFilDto, ReglagesSuiviBody, RelanceFaiteDto,
    RubriquePublicationDto, SuiviPublicationDto,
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

    // ───────────── Suivi, prise de connaissance, relances (AN3) ─────────────

    /// `PUT /publications/{id}/suivi-reglages` : prise de connaissance demandée (avec échéance), information due.
    pub async fn regler_suivi_publication(
        &self,
        id: Uuid,
        b: &ReglagesSuiviBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/publications/{id}/suivi-reglages"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /publications/{id}/prise-de-connaissance` : le geste du destinataire.
    pub async fn prendre_connaissance_publication(
        &self,
        id: Uuid,
    ) -> Result<PriseConnaissanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/prise-de-connaissance"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /publications/{id}/suivi` : qui est touché, qui ne l'est pas (auteur et direction).
    pub async fn suivi_publication(&self, id: Uuid) -> Result<SuiviPublicationDto, ApiError> {
        self.appel(Methode::Get, &format!("/publications/{id}/suivi"), None)
            .await
    }

    /// `POST /publications/{id}/relance/apercu` : qui serait relancé.
    pub async fn apercu_relance_publication(&self, id: Uuid) -> Result<ApercuRelanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/relance/apercu"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /publications/{id}/relance` : confirmation de l'aperçu (le serveur recalcule et compare l'empreinte).
    pub async fn relancer_publication(
        &self,
        id: Uuid,
        b: &ConfirmationPublicationBody,
    ) -> Result<RelanceFaiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/relance"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /publications/familles-non-touchees` : au moins trois informations dues non lues en trente jours.
    pub async fn familles_non_touchees(&self) -> Result<Vec<FamilleNonToucheeDto>, ApiError> {
        self.appel(Methode::Get, "/publications/familles-non-touchees", None)
            .await
    }
}

/// Tableur de la preuve de diffusion aux personnels (téléchargement par le navigateur avec le cookie de session).
pub fn lien_preuve_diffusion(id: uuid::Uuid) -> String {
    format!("{}/publications/{id}/preuve.csv", crate::PREFIXE_RELAIS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_preuve_de_diffusion_passe_par_le_relais() {
        assert_eq!(
            lien_preuve_diffusion(uuid::Uuid::nil()),
            "/web/api/publications/00000000-0000-0000-0000-000000000000/preuve.csv"
        );
    }
}
