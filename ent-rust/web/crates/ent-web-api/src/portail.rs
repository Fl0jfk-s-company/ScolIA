//! Portail (socle 29) : la page « Aujourd'hui » composée par le serveur, et ce qui la règle.
//! Routes d'`ent-api/src/portail.rs` ; les droits sont appliqués par le serveur, qui ne renvoie
//! que les tuiles permises (jamais de tuile 403).

use ent_types::portail::PortailAujourdhui;
use ent_types::portail_perso::*;
use serde::Serialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: Serialize>(b: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(b)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /portail/aujourdhui` : l'accueil de la personne connectée, en une requête. `discret` : demande pour cette fois.
    pub async fn portail_aujourdhui(
        &self,
        discret: Option<bool>,
    ) -> Result<PortailAujourdhui, ApiError> {
        let chemin = match discret {
            Some(d) => format!("/portail/aujourdhui?discret={d}"),
            None => "/portail/aujourdhui".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn portail_session(&self) -> Result<SessionPortail, ApiError> {
        self.appel(Methode::Get, "/portail/session", None).await
    }

    pub async fn portail_resume(&self) -> Result<ResumePortail, ApiError> {
        self.appel(Methode::Get, "/portail/resume", None).await
    }

    pub async fn portail_en_securite(
        &self,
        manquants: Vec<Uuid>,
        retrouves: Vec<Uuid>,
    ) -> Result<EnSecuriteFait, ApiError> {
        self.appel(
            Methode::Post,
            "/portail/alerte/en-securite",
            corps(&EnSecurite {
                manquants,
                retrouves,
            })?,
        )
        .await
    }

    pub async fn portail_preferences(&self) -> Result<PreferencesPortail, ApiError> {
        self.appel(Methode::Get, "/portail/preferences", None).await
    }

    pub async fn portail_preferences_enregistrer(
        &self,
        b: &EnregistrerPreferences,
    ) -> Result<PreferencesPortail, ApiError> {
        self.appel(Methode::Put, "/portail/preferences", corps(b)?)
            .await
    }

    pub async fn portail_etablissements(&self) -> Result<Vec<EtablissementDeLaPersonne>, ApiError> {
        self.appel(Methode::Get, "/portail/etablissements", None)
            .await
    }

    pub async fn rappels(&self) -> Result<Vec<RappelPersonnel>, ApiError> {
        self.appel(Methode::Get, "/portail/rappels", None).await
    }

    pub async fn rappel_creer(&self, b: &EcrireRappel) -> Result<Vec<RappelPersonnel>, ApiError> {
        self.appel(Methode::Post, "/portail/rappels", corps(b)?)
            .await
    }

    pub async fn rappel_modifier(&self, id: Uuid, b: &EcrireRappel) -> Result<(), ApiError> {
        self.appel(Methode::Put, &format!("/portail/rappels/{id}"), corps(b)?)
            .await
    }

    pub async fn rappel_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/portail/rappels/{id}"), None)
            .await
    }

    pub async fn portail_modele(&self, profil: &str) -> Result<ModelePortail, ApiError> {
        self.appel(Methode::Get, &format!("/portail/modeles/{profil}"), None)
            .await
    }

    pub async fn portail_modele_enregistrer(
        &self,
        profil: &str,
        b: &EnregistrerModele,
    ) -> Result<ModelePortail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/portail/modeles/{profil}"),
            corps(b)?,
        )
        .await
    }

    pub async fn portail_voir_comme(&self, profil: &str) -> Result<PortailAujourdhui, ApiError> {
        self.appel(Methode::Get, &format!("/portail/voir-comme/{profil}"), None)
            .await
    }

    pub async fn portail_liens(&self) -> Result<LiensEtablissement, ApiError> {
        self.appel(Methode::Get, "/portail/liens", None).await
    }

    pub async fn portail_liens_enregistrer(
        &self,
        b: &LiensEtablissement,
    ) -> Result<LiensEtablissement, ApiError> {
        self.appel(Methode::Put, "/portail/liens", corps(b)?).await
    }

    pub async fn portail_reglages(&self) -> Result<ReglagePortailEtab, ApiError> {
        self.appel(Methode::Get, "/portail/reglages", None).await
    }

    pub async fn portail_reglages_enregistrer(
        &self,
        b: &ReglagePortailEtab,
    ) -> Result<ReglagePortailEtab, ApiError> {
        self.appel(Methode::Put, "/portail/reglages", corps(b)?)
            .await
    }

    pub async fn portail_journal(&self) -> Result<Vec<JournalPortail>, ApiError> {
        self.appel(Methode::Get, "/portail/journal", None).await
    }

    pub async fn portail_postes(&self) -> Result<Vec<PostePartage>, ApiError> {
        self.appel(Methode::Get, "/portail/postes", None).await
    }

    pub async fn portail_poste_declarer(
        &self,
        b: &CreerPostePartage,
    ) -> Result<PostePartage, ApiError> {
        self.appel(Methode::Post, "/portail/postes", corps(b)?)
            .await
    }

    pub async fn portail_poste_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/portail/postes/{id}"), None)
            .await
    }

    pub async fn portail_audience(&self, jours: i64) -> Result<Audience, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/portail/audience?jours={jours}"),
            None,
        )
        .await
    }

    /// Compte une ouverture d'écran : aucun identifiant n'est envoyé, le serveur ne garde qu'un nombre par jour.
    pub async fn portail_mesurer(&self, ecran: String) -> Result<(), ApiError> {
        let b = CompterEcran {
            ecran,
            support: "web".into(),
        };
        self.appel(Methode::Post, "/portail/audience", corps(&b)?)
            .await
    }

    pub async fn retours_miens(&self) -> Result<Vec<RetourDto>, ApiError> {
        self.appel(Methode::Get, "/retours", None).await
    }

    pub async fn retour_envoyer(&self, b: &EnvoyerRetour) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/retours", corps(b)?).await
    }

    pub async fn retours_a_traiter(&self) -> Result<Vec<RetourDto>, ApiError> {
        self.appel(Methode::Get, "/retours/a-traiter", None).await
    }

    pub async fn retour_traiter(&self, id: Uuid, b: &TraiterRetour) -> Result<(), ApiError> {
        self.appel(Methode::Put, &format!("/retours/{id}"), corps(b)?)
            .await
    }
}
