//! Portail du CDI (socle 45, lots BIB10, BIB11, BIB13) : routes `/cdi/portail/*`, `/cdi/moi/*`, `/cdi/projets*` et
//! `/cdi/commandes*`. Droits et règles sont jugés par le serveur.

use ent_types::cdi_portail::*;
use ent_types::cdi_projets::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn cdi_portail_profil(&self) -> Result<ProfilPortailDto, ApiError> {
        self.appel(Methode::Get, "/cdi/portail/profil", None).await
    }

    pub async fn cdi_portail_regler(
        &self,
        r: &ReglagesPortailDto,
    ) -> Result<ReglagesPortailDto, ApiError> {
        self.appel(Methode::Put, "/cdi/portail/reglages", corps(r)?)
            .await
    }

    pub async fn cdi_portail_notices(&self, q: &str) -> Result<Vec<NoticePortailDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/cdi/portail/notices?q={}",
                crate::voyages::encoder(q.trim())
            ),
            None,
        )
        .await
    }

    pub async fn cdi_selections(&self) -> Result<Vec<SelectionDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/portail/selections", None)
            .await
    }

    pub async fn cdi_selection(&self, id: Uuid) -> Result<DetailSelectionDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/portail/selections/{id}"), None)
            .await
    }

    pub async fn cdi_creer_selection(
        &self,
        n: &NouvelleSelectionDto,
    ) -> Result<SelectionDto, ApiError> {
        self.appel(Methode::Post, "/cdi/portail/selections", corps(n)?)
            .await
    }

    pub async fn cdi_selection_ajouter(
        &self,
        id: Uuid,
        a: &AjouterDocumentDto,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/portail/selections/{id}/notices"),
            corps(a)?,
        )
        .await
    }

    pub async fn cdi_selection_retirer_document(
        &self,
        id: Uuid,
        notice: Uuid,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/portail/selections/{id}/notices/{notice}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_selection_publier(&self, id: Uuid, publier: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/portail/selections/{id}/publication"),
            Some(json!({ "publier": publier })),
        )
        .await
    }

    pub async fn cdi_selection_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/portail/selections/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_avis_publies(&self, notice: Uuid) -> Result<Vec<AvisPublieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/portail/notices/{notice}/avis"),
            None,
        )
        .await
    }

    pub async fn cdi_deposer_avis(&self, notice: Uuid, a: &DeposerAvisDto) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/portail/notices/{notice}/avis"),
            corps(a)?,
        )
        .await
    }

    pub async fn cdi_avis_a_moderer(&self) -> Result<Vec<AvisDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/portail/avis/moderation", None)
            .await
    }

    pub async fn cdi_moderer_avis(&self, id: Uuid, m: &ModererAvisDto) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/portail/avis/{id}/moderation"),
            corps(m)?,
        )
        .await
    }

    pub async fn cdi_mes_avis(&self) -> Result<Vec<AvisDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/moi/avis", None).await
    }

    pub async fn cdi_supprimer_avis(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, &format!("/cdi/moi/avis/{id}/retrait"), None)
            .await
    }

    pub async fn cdi_listes(&self) -> Result<Vec<ListeDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/moi/listes", None).await
    }

    pub async fn cdi_creer_liste(&self, titre: &str) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/cdi/moi/listes",
            Some(json!({ "titre": titre })),
        )
        .await
    }

    pub async fn cdi_supprimer_liste(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/moi/listes/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_ajouter_a_liste(&self, id: Uuid, notice: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/moi/listes/{id}/notices/{notice}"),
            None,
        )
        .await
    }

    pub async fn cdi_retirer_de_liste(&self, id: Uuid, notice: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/moi/listes/{id}/notices/{notice}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_suggestions(&self) -> Result<Vec<SuggestionDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/portail/suggestions", None)
            .await
    }

    pub async fn cdi_suggerer(&self, n: &NouvelleSuggestionDto) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/cdi/portail/suggestions", corps(n)?)
            .await
    }

    pub async fn cdi_repondre_suggestion(
        &self,
        id: Uuid,
        r: &RepondreSuggestionDto,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/portail/suggestions/{id}/reponse"),
            corps(r)?,
        )
        .await
    }

    pub async fn cdi_mes_donnees(&self) -> Result<MesDonneesCdiDto, ApiError> {
        self.appel(Methode::Get, "/cdi/moi/donnees", None).await
    }

    pub async fn cdi_mes_projets(&self) -> Result<Vec<ProjetDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/moi/projets", None).await
    }

    pub async fn cdi_projets(&self) -> Result<Vec<ProjetDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/projets", None).await
    }

    pub async fn cdi_creer_projet(&self, n: &NouveauProjetDto) -> Result<ProjetDto, ApiError> {
        self.appel(Methode::Post, "/cdi/projets", corps(n)?).await
    }

    pub async fn cdi_projet(&self, id: Uuid) -> Result<DetailProjetDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/projets/{id}"), None)
            .await
    }

    pub async fn cdi_clore_projet(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, &format!("/cdi/projets/{id}/cloture"), None)
            .await
    }

    pub async fn cdi_projet_inscrire(
        &self,
        id: Uuid,
        eleve_ids: Vec<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/projets/{id}/inscriptions"),
            corps(&InscrireElevesDto { eleve_ids })?,
        )
        .await
    }

    pub async fn cdi_projet_desinscrire(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/projets/{id}/inscriptions/{eleve}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_commandes(&self) -> Result<Vec<CommandeDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/commandes", None).await
    }

    pub async fn cdi_commande(&self, id: Uuid) -> Result<DetailCommandeDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/commandes/{id}"), None)
            .await
    }

    pub async fn cdi_creer_commande(
        &self,
        n: &NouvelleCommandeDto,
    ) -> Result<CommandeDto, ApiError> {
        self.appel(Methode::Post, "/cdi/commandes", corps(n)?).await
    }

    pub async fn cdi_ajouter_ligne(&self, id: Uuid, n: &NouvelleLigneDto) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/commandes/{id}/lignes"),
            corps(n)?,
        )
        .await
    }

    pub async fn cdi_retirer_ligne(&self, id: Uuid, ligne: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/commandes/{id}/lignes/{ligne}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_envoyer_commande(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, &format!("/cdi/commandes/{id}/envoi"), None)
            .await
    }

    pub async fn cdi_annuler_commande(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/commandes/{id}/annulation"),
            None,
        )
        .await
    }

    pub async fn cdi_receptionner(
        &self,
        ligne: Uuid,
        r: &ReceptionnerDto,
    ) -> Result<ReceptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/commandes/lignes/{ligne}/reception"),
            corps(r)?,
        )
        .await
    }
}
