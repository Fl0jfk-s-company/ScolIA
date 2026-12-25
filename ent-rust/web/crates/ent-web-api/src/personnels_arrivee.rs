//! Arrivée guidée d'un agent (socle 6, lot P11b, PRS-28) : l'assistant enchaîne les routes existantes d'`ent-api`
//! (`/personnels/agents`, `/personnels/agents/{id}/engagements`, `/personnels/agents/{id}/fonctions`,
//! `/personnels/fonctions`), inchangées. Droit `personnels.gerer` décidé par le serveur ; types d'`ent-types::personnels`.

use ent_types::personnels::{
    AgentCreeDto, AgentFonctionBody, AgentFonctionDto, CorrespondanceAgentDto,
    CorrespondancesAConfirmerDto, CreerAgentBody, EngagementBody, EngagementDto,
    FonctionCatalogueDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Réponse de la création d'un agent : créé, ou correspondances à trancher (aucune écriture dans ce cas).
#[derive(Clone, Debug, PartialEq)]
pub enum ResultatCreationAgent {
    Cree(AgentCreeDto),
    AConfirmer(Vec<CorrespondanceAgentDto>),
}

/// Lit le corps 409 de la création : seul le code `correspondances_a_confirmer` est une réponse attendue.
pub fn lire_correspondances(corps: &str) -> Option<Vec<CorrespondanceAgentDto>> {
    let dto: CorrespondancesAConfirmerDto = serde_json::from_str(corps).ok()?;
    (dto.code == "correspondances_a_confirmer").then_some(dto.correspondances)
}

impl ApiClient {
    /// `POST /personnels/import` : aperçu ou création depuis un tableau collé.
    pub async fn importer_personnel(
        &self,
        b: &ent_types::personnels::ImportPersonnelBody,
    ) -> Result<ent_types::personnels::ResultatImportPersonnelDto, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/personnels/import", Some(corps))
            .await
    }

    /// `GET /personnels/fonctions` : catalogue des fonctions (fournies et propres à l'établissement).
    pub async fn fonctions_catalogue(&self) -> Result<Vec<FonctionCatalogueDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/fonctions", None)
            .await
    }

    /// `POST /personnels/agents` : 201 avec l'agent, ou 409 `correspondances_a_confirmer` (rendu en
    /// [`ResultatCreationAgent::AConfirmer`] : rien n'a été écrit).
    pub async fn creer_agent(
        &self,
        corps: &CreerAgentBody,
    ) -> Result<ResultatCreationAgent, ApiError> {
        let json = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        match self
            .appel::<AgentCreeDto>(Methode::Post, "/personnels/agents", Some(json))
            .await
        {
            Ok(c) => Ok(ResultatCreationAgent::Cree(c)),
            Err(ApiError::Conflit(corps)) => match lire_correspondances(&corps) {
                Some(l) => Ok(ResultatCreationAgent::AConfirmer(l)),
                None => Err(ApiError::Conflit(corps)),
            },
            Err(e) => Err(e),
        }
    }

    /// `POST /personnels/agents/{id}/engagements` (201).
    pub async fn ajouter_engagement(
        &self,
        agent: Uuid,
        corps: &EngagementBody,
    ) -> Result<EngagementDto, ApiError> {
        let json = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/personnels/agents/{agent}/engagements"),
            Some(json),
        )
        .await
    }

    /// `POST /personnels/agents/{id}/fonctions` (201).
    pub async fn ajouter_fonction_agent(
        &self,
        agent: Uuid,
        corps: &AgentFonctionBody,
    ) -> Result<AgentFonctionDto, ApiError> {
        let json = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/personnels/agents/{agent}/fonctions"),
            Some(json),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seul_le_code_attendu_donne_des_correspondances() {
        let corps = r#"{"code":"correspondances_a_confirmer","correspondances":[{"personne_id":"00000000-0000-0000-0000-000000000001","nom":"Durand","prenom":null,"email_masque":null,"raison":"nom","a_un_compte":false,"est_agent":false}]}"#;
        assert_eq!(lire_correspondances(corps).map(|l| l.len()), Some(1));
        assert!(
            lire_correspondances(&corps.replace("correspondances_a_confirmer", "autre")).is_none()
        );
        assert!(lire_correspondances("chevauchement d'engagement").is_none());
    }
}
