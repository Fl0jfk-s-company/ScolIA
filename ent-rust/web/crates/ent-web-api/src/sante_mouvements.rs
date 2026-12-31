//! Mouvements de l'infirmerie (socle 34, lot S2a, écrans SW1) : routes `/sante/infirmerie/etat`,
//! `/sante/mouvements/…` d'`ent-api`, inchangées. Ni motif ni soin : le serveur ne les porte pas. Les droits
//! (`sante.envoyer`, `sante.registre.saisir`, `sante.mouvements.lire`), le cercle de soins et le module en N-0
//! sont décidés par le serveur. Les types du serveur vivent dans `ent-db` : on en lit ici la forme JSON.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FermetureSante {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin_prevue: Option<DateTime<Utc>>,
    pub motif: String,
    pub rouverte_le: Option<DateTime<Utc>>,
}

/// Infirmerie ouverte ou fermée, et pourquoi (`fermeture` ou `sans_soignant`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EtatInfirmerie {
    pub ouverte: bool,
    #[serde(default)]
    pub cause: Option<String>,
    #[serde(default)]
    pub fermeture: Option<FermetureSante>,
    #[serde(default)]
    pub consigne: Option<String>,
}

/// Un mouvement tel que l'infirmerie le lit : aucun motif, aucun soin.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MouvementSante {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    #[serde(default)]
    pub classe: Option<String>,
    /// `envoye`, `venu_seul`, `premiers_secours`.
    pub origine: String,
    pub urgent: bool,
    pub envoye_le: Option<DateTime<Utc>>,
    pub arrivee_le: Option<DateTime<Utc>>,
    pub a_posteriori: bool,
    /// `journee`, `nuit_internat`, `sortie`.
    pub contexte: String,
    pub confidentiel: bool,
    pub repos_jusqua: Option<DateTime<Utc>>,
    #[serde(default)]
    pub issue: Option<String>,
    pub secours_numero: Option<String>,
    #[serde(default)]
    pub mesures: Vec<String>,
    pub a_valider: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FileInfirmerie {
    pub infirmerie: EtatInfirmerie,
    pub en_route: Vec<MouvementSante>,
    pub presents: Vec<MouvementSante>,
    pub a_valider: Vec<MouvementSante>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EleveSignale {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub depuis: DateTime<Utc>,
    pub en_repos: bool,
    pub urgent: bool,
}

/// « Qui est à l'infirmerie » vu de la vie scolaire : ni motif, ni soin, ni mouvement confidentiel.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VueVieScolaireSante {
    pub infirmerie: EtatInfirmerie,
    pub presents: Vec<EleveSignale>,
    pub en_route: Vec<EleveSignale>,
    pub a_rechercher: Vec<EleveSignale>,
}

/// Billet de retour : jamais de motif. `statut` : `en_route`, `non_arrive`, `retour_en_classe`, `pris_en_charge`.
/// Accusé d'une « urgence en classe » : personnes prévenues et numéros à composer.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct UrgenceEnvoyee {
    pub prevenus: usize,
    pub numeros: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EnvoiSuivi {
    pub mouvement_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub envoye_le: DateTime<Utc>,
    pub statut: String,
    pub retour_le: Option<DateTime<Utc>>,
}

impl ApiClient {
    /// `POST /sante/mouvements/premiers-secours` : codes de mesures seulement, aucun texte libre.
    pub async fn sante_premiers_secours(
        &self,
        eleve: Uuid,
        contexte: &str,
        mesures: &[String],
        issue: &str,
        secours_numero: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel::<serde::de::IgnoredAny>(
            Methode::Post,
            "/sante/mouvements/premiers-secours",
            Some(json!({
                "eleve_id": eleve,
                "contexte": contexte,
                "mesures": mesures,
                "issue": issue,
                "secours_numero": secours_numero,
            })),
        )
        .await
        .map(|_| ())
    }
}

impl ApiClient {
    /// `GET /sante/infirmerie/etat`.
    pub async fn sante_etat_infirmerie(&self) -> Result<EtatInfirmerie, ApiError> {
        self.appel(Methode::Get, "/sante/infirmerie/etat", None)
            .await
    }

    /// `GET /sante/mouvements/envois` : mes envois du jour (billet de retour).
    pub async fn sante_mes_envois(&self) -> Result<Vec<EnvoiSuivi>, ApiError> {
        self.appel(Methode::Get, "/sante/mouvements/envois", None)
            .await
    }

    /// `POST /sante/urgence-classe` (SAN-308) : alerte l'infirmerie et la vie scolaire, sans aucun motif.
    pub async fn sante_urgence_classe(
        &self,
        lieu: &str,
        eleve: Option<Uuid>,
    ) -> Result<UrgenceEnvoyee, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/urgence-classe",
            Some(json!({ "lieu": lieu, "eleve_id": eleve })),
        )
        .await
    }

    /// `POST /sante/mouvements/envois` : envoie un élève à l'infirmerie.
    pub async fn sante_envoyer(&self, eleve: Uuid, urgent: bool) -> Result<EnvoiSuivi, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/mouvements/envois",
            Some(json!({ "eleve_id": eleve, "urgent": urgent })),
        )
        .await
    }

    /// `POST /sante/mouvements/arrivees` : arrivée à l'infirmerie, maintenant.
    pub async fn sante_arrivee(
        &self,
        eleve: Uuid,
        contexte: &str,
        confidentiel: bool,
    ) -> Result<MouvementSante, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/mouvements/arrivees",
            Some(json!({ "eleve_id": eleve, "contexte": contexte, "confidentiel": confidentiel })),
        )
        .await
    }

    /// `GET /sante/mouvements/file` : file de l'infirmerie (soignants du cercle).
    pub async fn sante_file_infirmerie(&self) -> Result<FileInfirmerie, ApiError> {
        self.appel(Methode::Get, "/sante/mouvements/file", None)
            .await
    }

    /// `GET /sante/mouvements/vie-scolaire` : présents, en route, à rechercher.
    pub async fn sante_vue_vie_scolaire(&self) -> Result<VueVieScolaireSante, ApiError> {
        self.appel(Methode::Get, "/sante/mouvements/vie-scolaire", None)
            .await
    }

    /// `POST /sante/mouvements/{id}/repos` : repos de 5 à 120 minutes.
    pub async fn sante_repos(&self, id: Uuid, minutes: i64) -> Result<MouvementSante, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/mouvements/{id}/repos"),
            Some(json!({ "minutes": minutes })),
        )
        .await
    }

    /// `POST /sante/mouvements/{id}/issue` : issue du mouvement (`retour_classe`, `secours`, …).
    pub async fn sante_issue(
        &self,
        id: Uuid,
        issue: &str,
        secours_numero: Option<&str>,
    ) -> Result<MouvementSante, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/mouvements/{id}/issue"),
            Some(json!({ "issue": issue, "secours_numero": secours_numero })),
        )
        .await
    }

    /// `POST /sante/mouvements/{id}/validation` : valide des premiers secours saisis par la vie scolaire.
    pub async fn sante_valider_premiers_secours(
        &self,
        id: Uuid,
    ) -> Result<MouvementSante, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/mouvements/{id}/validation"),
            Some(json!({})),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrat : `POST /sante/mouvements/envois` rend un billet de retour (`EnvoiSuivi`), pas un mouvement.
    #[test]
    fn l_envoi_se_lit_comme_un_billet_de_retour() {
        let json = r#"{"mouvement_id":"00000000-0000-0000-0000-000000000001",
            "eleve_id":"00000000-0000-0000-0000-000000000002","eleve_nom":"Léa M.",
            "envoye_le":"2026-12-22T08:00:00Z","statut":"en_route","retour_le":null}"#;
        let e: EnvoiSuivi = serde_json::from_str(json).expect("réponse du serveur");
        assert_eq!(e.statut, "en_route");
    }
}
