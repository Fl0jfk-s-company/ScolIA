//! Fiche d'urgence v2 (socle 34, lot S2c, SAN-207) et arrivée des secours (lot S2a) : routes
//! `GET /sante/eleves/{id}/fiche-urgence` et `POST /sante/mouvements/{id}/secours-arrives` d'`ent-api`,
//! inchangées. Qui lit quoi (cercle de soins, accompagnant, audience du contexte), les joignables autorisés et la
//! trace de consultation sont décidés par le serveur. Les types vivent dans `ent-db` : on en lit la forme JSON.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, ConsigneSante, Joignable, Methode, TrousseConsigne};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct NumeroUrgence {
    pub numero: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FicheUrgenceSante {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub date_naissance: Option<NaiveDate>,
    pub contexte: String,
    /// `minimale` ou `cercle`.
    pub niveau: String,
    #[serde(default)]
    pub joignables: Vec<Joignable>,
    #[serde(default)]
    pub consignes: Vec<ConsigneSante>,
    #[serde(default)]
    pub trousses: Vec<TrousseConsigne>,
    #[serde(default)]
    pub conduite_a_tenir: Option<String>,
    #[serde(default)]
    pub consigne_direction: Option<String>,
    #[serde(default)]
    pub soins_suspendus: Option<String>,
    #[serde(default)]
    pub adultes_formes: Vec<String>,
    #[serde(default)]
    pub numeros: Vec<NumeroUrgence>,
    pub consigne_generale: String,
    /// Filigrane nominatif d'impression (lecteur, date et heure locales).
    pub filigrane: String,
}

impl ApiClient {
    /// `GET /sante/eleves/{id}/fiche-urgence?contexte=` : `classe`, `sortie`, `nuit` ou `accompagnement`
    /// (consultation tracée par le serveur).
    pub async fn sante_fiche_urgence_v2(
        &self,
        eleve: Uuid,
        contexte: &str,
    ) -> Result<FicheUrgenceSante, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/sante/eleves/{eleve}/fiche-urgence?contexte={contexte}"),
            None,
        )
        .await
    }

    /// `POST /sante/mouvements/{id}/secours-arrives` : heure d'arrivée des secours (absente : maintenant).
    pub async fn sante_secours_arrives(
        &self,
        mouvement: Uuid,
        arrives_le: Option<DateTime<Utc>>,
    ) -> Result<(), ApiError> {
        self.appel::<serde::de::IgnoredAny>(
            Methode::Post,
            &format!("/sante/mouvements/{mouvement}/secours-arrives"),
            Some(json!({ "arrives_le": arrives_le })),
        )
        .await
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrat : la fiche v2 telle que le serveur la sérialise.
    #[test]
    fn la_fiche_v2_se_lit() {
        let json = r#"{"eleve_id":"00000000-0000-0000-0000-000000000001","nom":"M","prenom":"Léa",
            "classe":null,"date_naissance":null,"contexte":"classe","niveau":"minimale","joignables":[],
            "consignes":[],"trousses":[],"conduite_a_tenir":null,"consigne_direction":null,
            "soins_suspendus":null,"adultes_formes":["A. B."],
            "numeros":[{"numero":"15","libelle":"SAMU"}],"consigne_generale":"Appeler le 15.",
            "filigrane":"Fiche confidentielle"}"#;
        let f: FicheUrgenceSante = serde_json::from_str(json).expect("réponse du serveur");
        assert_eq!(f.numeros[0].numero, "15");
        assert_eq!(f.adultes_formes.len(), 1);
    }
}
