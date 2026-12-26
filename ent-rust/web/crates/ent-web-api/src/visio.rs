//! Visio (socle 33, lot VI1) : les routes d'`ent-api/src/visio.rs`, et le fil d'un créneau pour savoir qui admettre.
//! L'établissement et l'acteur viennent de la session ; le serveur vérifie les droits et applique les règles.

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Réponse de `POST /visio/rdv/{creneau_id}/rejoindre`. Le jeton vaut 2 minutes : on le passe au client média et on
/// le laisse tomber ; `Debug` le masque et le type n'est ni `Clone` ni `Serialize`.
#[derive(Deserialize)]
pub struct EntreeVisio {
    /// `attente` ou `admis`.
    pub etat: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub jeton: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}

impl std::fmt::Debug for EntreeVisio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntreeVisio")
            .field("etat", &self.etat)
            .field("role", &self.role)
            .field("jeton", &self.jeton.as_ref().map(|_| "(masqué)"))
            .finish_non_exhaustive()
    }
}

/// Fait du fil d'un créneau (`GET /rencontres/creneaux/{id}/fil`) : seulement ce que la visio lit.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FaitCreneauVisio {
    pub fait: String,
    #[serde(default)]
    pub reserve_par_user_id: Option<Uuid>,
}

impl ApiClient {
    /// `POST /visio/rdv/{creneau_id}/rejoindre` : on peut redemander (salle d'attente).
    pub async fn visio_rejoindre_rdv(&self, creneau: Uuid) -> Result<EntreeVisio, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/visio/rdv/{creneau}/rejoindre"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /visio/rdv/{creneau_id}/admettre` : réservé à l'hôte du rendez-vous.
    pub async fn visio_admettre_rdv(&self, creneau: Uuid, personne: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/visio/rdv/{creneau}/admettre"),
            Some(json!({ "personne_id": personne })),
        )
        .await
        .map(|_| ())
    }

    /// `GET /rencontres/creneaux/{id}/fil` : enseignant du créneau ou organisateur.
    pub async fn fil_creneau_visio(
        &self,
        creneau: Uuid,
    ) -> Result<Vec<FaitCreneauVisio>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rencontres/creneaux/{creneau}/fil"),
            None,
        )
        .await
    }
}
