//! Socle 27, G1, G2 et G9 : registre des traitements, durées de conservation, analyse d'impact et mentions. Types
//! d'`ent-types::rgpd_conformite`.

use ent_types::rgpd_conformite::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /rgpd/vos-donnees` : ce que l'établissement fait des données de la personne connectée.
    pub async fn vos_donnees(&self) -> Result<VosDonneesDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/vos-donnees", None).await
    }

    /// `GET /rgpd/pourquoi/{cible}` : pourquoi une catégorie est gardée.
    pub async fn pourquoi_garde_t_on(&self, cible: &str) -> Result<PourquoiDto, ApiError> {
        let uri = format!("/rgpd/pourquoi/{cible}");
        self.appel(Methode::Get, &uri, None).await
    }

    /// `GET /rgpd/revue-annuelle`.
    pub async fn revue_annuelle(&self) -> Result<RevueAnnuelleDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/revue-annuelle", None).await
    }

    /// `POST /rgpd/revue-annuelle`.
    pub async fn revue_annuelle_enregistrer(
        &self,
        b: &RevueAnnuelleBody,
    ) -> Result<RevueAnnuelleDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/revue-annuelle", corps(b)?)
            .await
    }

    /// `GET /rgpd/rapport-annuel` : l'année scolaire en cours.
    pub async fn rapport_annuel(&self) -> Result<RapportAnnuelDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/rapport-annuel", None).await
    }

    /// `GET /rgpd/conformite` : ce qui reste à faire, et l'état des documents.
    pub async fn conformite(&self) -> Result<TableauConformiteDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/conformite", None).await
    }

    /// `POST /rgpd/conformite/documents/{code}`.
    pub async fn conformite_document(
        &self,
        code: &str,
        b: &DocumentBody,
    ) -> Result<TableauConformiteDto, ApiError> {
        let uri = format!("/rgpd/conformite/documents/{code}");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `PUT /rgpd/conformite/statut` : public, privé sous contrat ou privé hors contrat.
    pub async fn conformite_statut(
        &self,
        b: &StatutEtablissementBody,
    ) -> Result<PolitiqueConservationDto, ApiError> {
        self.appel(Methode::Put, "/rgpd/conformite/statut", corps(b)?)
            .await
    }

    /// `GET /rgpd/registre`.
    pub async fn registre_traitements(&self) -> Result<RegistreDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/registre", None).await
    }

    /// `POST /rgpd/registre/propositions` : garder les textes proposés pour toutes les fiches restantes.
    pub async fn registre_garder_propositions(&self) -> Result<RegistreDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/registre/propositions", None)
            .await
    }

    /// `POST /rgpd/registre/validation`.
    pub async fn registre_valider(&self) -> Result<RegistreDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/registre/validation", None)
            .await
    }

    /// `POST /rgpd/registre/fiches/{code}`.
    pub async fn registre_enregistrer_fiche(
        &self,
        code: &str,
        b: &FicheBody,
    ) -> Result<RegistreDto, ApiError> {
        let uri = format!("/rgpd/registre/fiches/{code}");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `POST /rgpd/registre/hors-scolia`.
    pub async fn registre_ajouter_local(
        &self,
        b: &TraitementLocalBody,
    ) -> Result<RegistreDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/registre/hors-scolia", corps(b)?)
            .await
    }

    /// `DELETE /rgpd/registre/hors-scolia/{code}`.
    pub async fn registre_retirer_local(&self, code: &str) -> Result<RegistreDto, ApiError> {
        let uri = format!("/rgpd/registre/hors-scolia/{code}");
        self.appel(Methode::Delete, &uri, None).await
    }

    /// `POST /rgpd/registre/fiches/{code}/destinataires`.
    pub async fn registre_ajouter_destinataire(
        &self,
        code: &str,
        b: &DestinataireBody,
    ) -> Result<RegistreDto, ApiError> {
        let uri = format!("/rgpd/registre/fiches/{code}/destinataires");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `POST /rgpd/registre/fiches/{code}/destinataires/retrait`.
    pub async fn registre_retirer_destinataire(
        &self,
        code: &str,
        b: &DestinataireRetraitBody,
    ) -> Result<RegistreDto, ApiError> {
        let uri = format!("/rgpd/registre/fiches/{code}/destinataires/retrait");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `GET /rgpd/sous-traitants`.
    pub async fn sous_traitants(&self) -> Result<SousTraitantsDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/sous-traitants", None).await
    }

    /// `POST /rgpd/sous-traitants` : un prestataire propre à l'établissement.
    pub async fn sous_traitants_ajouter(
        &self,
        b: &SousTraitantLocalDto,
    ) -> Result<SousTraitantsDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/sous-traitants", corps(b)?)
            .await
    }

    /// `POST /rgpd/sous-traitants/retrait`.
    pub async fn sous_traitants_retirer(
        &self,
        b: &SousTraitantRetraitBody,
    ) -> Result<SousTraitantsDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/sous-traitants/retrait", corps(b)?)
            .await
    }

    /// `POST /rgpd/sous-traitants/annonces/{id}/objection`.
    pub async fn sous_traitants_objecter(
        &self,
        annonce: Uuid,
        b: &ObjectionBody,
    ) -> Result<SousTraitantsDto, ApiError> {
        let uri = format!("/rgpd/sous-traitants/annonces/{annonce}/objection");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `GET /rgpd/registre/historique` : qui a changé quoi.
    pub async fn registre_historique(&self) -> Result<Vec<ChangementRegistreDto>, ApiError> {
        self.appel(Methode::Get, "/rgpd/registre/historique", None)
            .await
    }

    /// `GET /rgpd/durees`.
    pub async fn durees_conservation(&self) -> Result<PolitiqueConservationDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/durees", None).await
    }

    /// `POST /rgpd/durees/chargement` : reprendre les durées proposées.
    pub async fn durees_charger(&self) -> Result<PolitiqueConservationDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/durees/chargement", None)
            .await
    }

    /// `POST /rgpd/durees/{code}`.
    pub async fn durees_ajuster(
        &self,
        code: &str,
        b: &AjusterDureeBody,
    ) -> Result<PolitiqueConservationDto, ApiError> {
        let uri = format!("/rgpd/durees/{code}");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `POST /rgpd/durees/validation`.
    pub async fn durees_valider(
        &self,
        b: &ValiderDureesBody,
    ) -> Result<PolitiqueConservationDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/durees/validation", corps(b)?)
            .await
    }

    /// `GET /rgpd/analyse-impact`.
    pub async fn analyse_impact(&self) -> Result<AnalyseImpactDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/analyse-impact", None).await
    }

    /// `POST /rgpd/analyse-impact/reponses`.
    pub async fn analyse_impact_repondre(
        &self,
        b: &ReponseBody,
    ) -> Result<AnalyseImpactDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/analyse-impact/reponses", corps(b)?)
            .await
    }

    /// `POST /rgpd/analyse-impact/redaction`.
    pub async fn analyse_impact_rediger(
        &self,
        b: &RedactionBody,
    ) -> Result<AnalyseImpactDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/analyse-impact/redaction", corps(b)?)
            .await
    }

    /// `POST /rgpd/analyse-impact/traitements` : ajouter ou retirer une fiche couverte par le brouillon.
    pub async fn analyse_impact_lier(
        &self,
        b: &LierTraitementBody,
    ) -> Result<AnalyseImpactDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/analyse-impact/traitements", corps(b)?)
            .await
    }

    /// `POST /rgpd/analyse-impact/validation`.
    pub async fn analyse_impact_valider(&self) -> Result<AnalyseImpactDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/analyse-impact/validation", None)
            .await
    }

    /// `GET /rgpd/mentions` : le texte de chaque public.
    pub async fn mentions_information(&self) -> Result<Vec<MentionDto>, ApiError> {
        self.appel(Methode::Get, "/rgpd/mentions", None).await
    }

    /// `POST /rgpd/mentions/{public}/publication`.
    pub async fn mentions_publier(&self, public: &str) -> Result<MentionDto, ApiError> {
        let uri = format!("/rgpd/mentions/{public}/publication");
        self.appel(Methode::Post, &uri, None).await
    }
}
