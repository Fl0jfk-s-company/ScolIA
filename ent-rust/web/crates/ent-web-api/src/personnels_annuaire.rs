//! Annuaire du personnel et fiche d'organisation d'un agent (socle 6, lots P1 et P11a) : routes
//! `/personnels/annuaire` et `/personnels/agents/{id}` d'`ent-api`, inchangées. Les droits (annuaire pour tout le
//! personnel, fiche pour `personnels.lire`) sont décidés par le serveur ; types d'`ent-types::personnels`.

use ent_types::personnels::{
    AgentResumeDto, FicheAgentDto, IdentifiantAgentBody, IdentifiantAgentDto, InvitationDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::communication::encoder_requete as encoder;
use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /personnels/annuaire` : `etats` séparés par des virgules (défaut du serveur : `actif`).
    /// Le texte de recherche est encodé ici ; jamais de téléphone dans la réponse.
    pub async fn annuaire_personnel(
        &self,
        recherche: &str,
        etats: &str,
    ) -> Result<Vec<AgentResumeDto>, ApiError> {
        let mut chemin = format!("/personnels/annuaire?limite=200&etat={}", encoder(etats));
        let q = recherche.trim();
        if !q.is_empty() {
            chemin.push_str(&format!("&q={}", encoder(q)));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /personnels/agents/{id}` : fiche d'organisation (`personnels.lire`).
    pub async fn fiche_agent(&self, id: Uuid) -> Result<FicheAgentDto, ApiError> {
        self.appel(Methode::Get, &format!("/personnels/agents/{id}"), None)
            .await
    }

    /// `GET /personnels/agents/{id}/invitations` : invitations de l'agent, sans jeton ni adresse en clair.
    pub async fn invitations_agent(&self, agent: Uuid) -> Result<Vec<InvitationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/agents/{agent}/invitations"),
            None,
        )
        .await
    }

    /// `POST /personnels/agents/{id}/invitations` (201), canal `email` : lien valable 7 jours envoyé à l'adresse
    /// de la fiche. Le canal QR n'est pas proposé ici (le lien ne s'affiche qu'au guichet).
    pub async fn inviter_agent_par_email(
        &self,
        agent: Uuid,
        profil: &str,
    ) -> Result<InvitationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/agents/{agent}/invitations"),
            Some(json!({ "canal": "email", "profil": profil })),
        )
        .await
    }

    /// `POST /personnels/agents/{id}/identifiants` (201) : identifiant externe (STS, GAR…).
    pub async fn ajouter_identifiant_agent(
        &self,
        agent: Uuid,
        b: &IdentifiantAgentBody,
    ) -> Result<IdentifiantAgentDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/agents/{agent}/identifiants"),
            Some(json!(b)),
        )
        .await
    }

    /// `POST /personnels/identifiants/{id}/clore` (204).
    pub async fn clore_identifiant_agent(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/identifiants/{id}/clore"),
            None,
        )
        .await
    }

    /// `POST /personnels/invitations/{id}/annuler`.
    pub async fn annuler_invitation(&self, id: Uuid) -> Result<InvitationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/invitations/{id}/annuler"),
            None,
        )
        .await
    }

    /// `POST /personnels/invitations/{id}/relancer` (201) : nouvelle invitation par e-mail.
    pub async fn relancer_invitation(&self, id: Uuid) -> Result<InvitationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/invitations/{id}/relancer"),
            None,
        )
        .await
    }
}

impl ApiClient {
    /// `POST /imports/sts-agents/apercu` : lecture d'un export STS-web et aperçu (aucune écriture).
    pub async fn sts_apercu(
        &self,
        b: &ent_types::personnels::ImportStsBody,
    ) -> Result<ent_types::personnels::ApercuStsDto, ApiError> {
        let corps =
            serde_json::to_value(b).map_err(|_| ApiError::Decodage("requête illisible".into()))?;
        self.appel(Methode::Post, "/imports/sts-agents/apercu", Some(corps))
            .await
    }

    /// `POST /imports/sts-agents/appliquer` : crée les agents sans correspondance (relit le fichier).
    pub async fn sts_appliquer(
        &self,
        b: &ent_types::personnels::ImportStsBody,
    ) -> Result<ent_types::personnels::ResultatImportStsDto, ApiError> {
        let corps =
            serde_json::to_value(b).map_err(|_| ApiError::Decodage("requête illisible".into()))?;
        self.appel(Methode::Post, "/imports/sts-agents/appliquer", Some(corps))
            .await
    }
}
