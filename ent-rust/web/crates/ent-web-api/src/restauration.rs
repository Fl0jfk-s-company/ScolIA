//! Restauration (socle 40, lots R0 et R1) : passages au self, consignes du jour, volumes de la
//! cuisine, activités, points de service, formules. Routes d'`ent-api/src/routes.rs` (section
//! « repas »). Les types sont ceux de la réponse JSON : le serveur décide des droits
//! (`repas.scanner`, `repas.gerer`), du jour (Paris), du délai d'une saisie a posteriori et du
//! masquage : **ni numéro de badge ni empreinte** ne sont jamais renvoyés (RR-07).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une consigne alimentaire : code du catalogue et libellé, jamais de diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConsigneAlimentaireDto {
    pub code: String,
    pub libelle: String,
}

/// Ce que le self voit des consignes d'un élève au passage.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "etat", rename_all = "snake_case")]
pub enum ConsignesPassageDto {
    Disponibles {
        consignes: Vec<ConsigneAlimentaireDto>,
    },
    SanteDesactivee,
    Indisponibles,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PassageRepasDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub activite_id: Uuid,
    pub jour: NaiveDate,
    pub source: String,
    #[serde(default)]
    pub eleve_nom: Option<String>,
    #[serde(default)]
    pub eleve_prenom: Option<String>,
    /// Cause codée si le passage a été saisi après coup.
    #[serde(default)]
    pub a_posteriori: Option<String>,
    /// Présent seulement dans la réponse d'un scan.
    #[serde(default)]
    pub consignes: Option<ConsignesPassageDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ActiviteRepasDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub kind: String,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VolumeLigneDto {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub activite_code: String,
    pub kind: String,
    pub nb_prevus: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VolumesRepasDto {
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub lignes: Vec<VolumeLigneDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConsigneContrainteDto {
    pub code: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConsignesEleveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub contraintes: Vec<ConsigneContrainteDto>,
}

/// Liste du jour des consignes : disponible, ou renvoi à l'infirmerie quand la santé n'est pas gérée.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "etat", rename_all = "snake_case")]
pub enum ConsignesDuJourDto {
    Disponibles { eleves: Vec<ConsignesEleveDto> },
    SanteDesactivee { message: String },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PointServiceDto {
    pub id: Uuid,
    pub libelle: String,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FormuleRepasDto {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub code: String,
    pub ouverte_dp: bool,
    pub ouverte_internes: bool,
    pub ouverte_externes: bool,
    pub ouverte_commensaux: bool,
    #[serde(default)]
    pub heure_limite_reservation: Option<String>,
    pub veille: bool,
    #[serde(default)]
    pub heure_limite_annulation: Option<String>,
    pub annulation_forfait_permise: bool,
}

#[derive(Serialize)]
struct ScanBody<'a> {
    badge: &'a str,
    kind: &'a str,
    jour: Option<NaiveDate>,
    cause_a_posteriori: Option<&'a str>,
}

impl ApiClient {
    /// `GET /repas/activites`.
    pub async fn activites_repas(&self) -> Result<Vec<ActiviteRepasDto>, ApiError> {
        self.appel(Methode::Get, "/repas/activites", None).await
    }

    /// `GET /repas/passages?jour=`.
    pub async fn passages_repas(&self, jour: NaiveDate) -> Result<Vec<PassageRepasDto>, ApiError> {
        self.appel(Methode::Get, &format!("/repas/passages?jour={jour}"), None)
            .await
    }

    /// `POST /repas/passages/scan` : le badge est lu côté serveur, jamais conservé en clair.
    pub async fn scanner_badge_repas(
        &self,
        badge: &str,
        kind: &str,
        jour: Option<NaiveDate>,
        cause_a_posteriori: Option<&str>,
    ) -> Result<PassageRepasDto, ApiError> {
        let corps = serde_json::to_value(ScanBody {
            badge,
            kind,
            jour,
            cause_a_posteriori,
        })
        .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/repas/passages/scan", Some(corps))
            .await
    }

    /// `POST /repas/passages/{id}/annuler` : fait correctif avec cause codée.
    pub async fn annuler_passage_repas(
        &self,
        passage: Uuid,
        cause: &str,
    ) -> Result<PassageRepasDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/repas/passages/{passage}/annuler"),
            Some(serde_json::json!({ "cause": cause })),
        )
        .await
    }

    /// `GET /repas/consignes` : consignes alimentaires du jour pour la restauration.
    pub async fn consignes_du_jour_repas(&self) -> Result<ConsignesDuJourDto, ApiError> {
        self.appel(Methode::Get, "/repas/consignes", None).await
    }

    /// `GET /repas/volumes?debut=&fin=` : repas prévus par jour et par activité (cuisine).
    pub async fn volumes_repas(
        &self,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<VolumesRepasDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/repas/volumes?debut={debut}&fin={fin}"),
            None,
        )
        .await
    }

    /// `GET /repas/points-service`.
    pub async fn points_service_repas(&self) -> Result<Vec<PointServiceDto>, ApiError> {
        self.appel(Methode::Get, "/repas/points-service", None)
            .await
    }

    /// `GET /repas/formules`.
    pub async fn formules_repas(&self) -> Result<Vec<FormuleRepasDto>, ApiError> {
        self.appel(Methode::Get, "/repas/formules", None).await
    }
}
