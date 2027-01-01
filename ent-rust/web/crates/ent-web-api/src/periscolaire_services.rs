//! Socle 43, PS5, PS9 et PS10 : routes `ent-api/src/periscolaire_services.rs`. Types `ent_types::periscolaire_services`.

use ent_types::periscolaire_services::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, ClientAccueilPublic, Methode, PREFIXE_RELAIS};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Fichier des abonnés d'une autorité organisatrice (`region`, `departement`, `commune`…).
pub fn adresse_export_autorite(organisateur: &str) -> String {
    // Le code d'organisateur n'est fait que de lettres.
    let o: String = organisateur
        .chars()
        .filter(|c| c.is_ascii_lowercase())
        .collect();
    format!("{PREFIXE_RELAIS}/transports/export-autorite.csv?organisateur={o}")
}

impl ClientAccueilPublic {
    pub async fn suivi_partenaire(&self, jeton: &str) -> Result<SuiviPartenaireDto, ApiError> {
        let b = SuiviPartenaireBody {
            jeton: jeton.trim().to_string(),
        };
        self.appel(Methode::Post, "/offres-partenaires-suivi", Some(corps(&b)?))
            .await
    }
}

impl ApiClient {
    pub async fn transports_adaptes(&self) -> Result<Vec<TransportAdapteDto>, ApiError> {
        self.appel(Methode::Get, "/transports/adaptes", None).await
    }

    pub async fn transports_creer_adapte(&self, b: &TransportAdapteBody) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/transports/adaptes", Some(corps(b)?))
            .await
    }

    pub async fn transports_clore_adapte(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/transports/adaptes/{id}/cloture"),
            None,
        )
        .await
    }

    pub async fn transports_dernier_car(&self) -> Result<Vec<DernierCarDto>, ApiError> {
        self.appel(Methode::Get, "/transports/dernier-car", None)
            .await
    }

    pub async fn transports_prevenir_dernier_car(
        &self,
        b: &PrevenirDernierCarBody,
    ) -> Result<PrevenusDto, ApiError> {
        self.appel(Methode::Post, "/transports/dernier-car", Some(corps(b)?))
            .await
    }

    pub async fn transports_historique(&self, ligne: Uuid) -> Result<Vec<FaitLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/transports/lignes/{ligne}/historique"),
            None,
        )
        .await
    }

    pub async fn transports_noter_incident(
        &self,
        ligne: Uuid,
        b: &IncidentLigneBody,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/transports/lignes/{ligne}/incidents"),
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }

    pub async fn transports_tracer_exercice(
        &self,
        ligne: Uuid,
        b: &ExerciceCarBody,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/transports/lignes/{ligne}/exercices"),
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }

    pub async fn transports_covoiturage_a_regarder(
        &self,
    ) -> Result<Vec<CompteCovoitARegarderDto>, ApiError> {
        self.appel(Methode::Get, "/transports/covoiturage-a-regarder", None)
            .await
    }

    pub async fn services_infos(&self) -> Result<Vec<InfoServiceDto>, ApiError> {
        self.appel(Methode::Get, "/services/infos", None).await
    }

    pub async fn services_publier_info(&self, b: &InfoServiceBody) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/services/infos", Some(corps(b)?))
            .await
    }

    pub async fn services_retirer_info(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/services/infos/{id}"), None)
            .await
    }

    pub async fn services_indicateurs(&self) -> Result<IndicateursServicesDto, ApiError> {
        self.appel(Methode::Get, "/services/indicateurs", None)
            .await
    }

    pub async fn famille_infos_services(&self) -> Result<Vec<InfoServiceDto>, ApiError> {
        self.appel(Methode::Get, "/famille/services/infos", None)
            .await
    }

    pub async fn covoiturage(&self) -> Result<CovoiturageDto, ApiError> {
        self.appel(Methode::Get, "/famille/covoiturage", None).await
    }

    pub async fn covoiturage_publier(&self, b: &AnnonceCovoitBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/famille/covoiturage", Some(corps(b)?))
            .await
    }

    pub async fn covoiturage_retirer(&self) -> Result<(), ApiError> {
        self.appel(Methode::Delete, "/famille/covoiturage", None)
            .await
    }

    pub async fn covoiturage_demander(&self, annonce: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/covoiturage/annonces/{annonce}/demande"),
            None,
        )
        .await
    }

    pub async fn covoiturage_repondre(
        &self,
        contact: Uuid,
        accepter: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/covoiturage/contacts/{contact}/reponse"),
            Some(corps(&ReponseContactBody { accepter })?),
        )
        .await
    }

    pub async fn partenariats_conventions(&self) -> Result<Vec<ConventionDto>, ApiError> {
        self.appel(Methode::Get, "/partenariats-conventions", None)
            .await
    }

    pub async fn partenariat_enregistrer_convention(
        &self,
        offre: Uuid,
        b: &ConventionBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/partenariats/{offre}/convention"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn partenariat_creer_acces(
        &self,
        offre: Uuid,
    ) -> Result<AccesPartenaireDto, ApiError> {
        self.appel(Methode::Post, &format!("/partenariats/{offre}/acces"), None)
            .await
    }

    pub async fn partenariat_revoquer_acces(&self, offre: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/partenariats/{offre}/acces"),
            None,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_export_passe_par_le_relais_sans_injection() {
        assert_eq!(
            adresse_export_autorite("region"),
            "/web/api/transports/export-autorite.csv?organisateur=region"
        );
        assert!(!adresse_export_autorite("a&b=1").contains('&'));
    }
}
