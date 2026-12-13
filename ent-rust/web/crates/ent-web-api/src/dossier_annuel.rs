//! Dossier annuel d'assiduité et trace de transmission d'un signalement (socle 12, lot AS9a) : routes
//! `/assiduite/eleves/{id}/dossier-annuel*`, `/moi/eleves/{id}/dossier-assiduite`, `/vs/signalements/{id}/transmission`
//! d'`ent-api`. Le serveur décide des droits (`assiduite.suivre`, `discipline.gerer`) ; l'écran affiche et transmet.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Types d'événements ajoutés à la main (code, libellé).
pub const TYPES_EVENEMENT_DOSSIER: [(&str, &str); 6] = [
    ("entretien", "Entretien"),
    ("commission", "Commission éducative"),
    ("engagement", "Engagement"),
    ("suite", "Suite donnée"),
    ("referent", "Référent désigné"),
    ("note", "Note interne"),
];

/// Outils de transmission (code, libellé).
pub const OUTILS_TRANSMISSION: [(&str, &str); 5] = [
    ("adesco", "ADESCO"),
    ("mimosa", "MIMOSA"),
    ("courrier", "Courrier"),
    ("courriel", "Courriel"),
    ("autre", "Autre outil"),
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EvenementDossier {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub type_libelle: String,
    pub libelle: String,
    pub echeance: Option<NaiveDate>,
    pub visible_famille: bool,
    pub cree_le: DateTime<Utc>,
    pub annule: bool,
    pub annule_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierAnnuel {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub annee_scolaire: String,
    pub etat: String,
    pub referent_user_id: Option<Uuid>,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub evenements: Vec<EvenementDossier>,
    pub nb_contacts: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TransmissionSignalement {
    pub signalement_id: Uuid,
    pub transmis_le: NaiveDate,
    pub outil_code: String,
    pub outil_libelle: String,
    pub reference: Option<String>,
}

#[derive(Serialize)]
struct EvenementCorps<'a> {
    #[serde(rename = "type")]
    type_evenement: &'a str,
    libelle: &'a str,
    echeance: Option<NaiveDate>,
    visible_famille: bool,
}

#[derive(Serialize)]
struct MotifCorps<'a> {
    motif: &'a str,
}

#[derive(Serialize)]
struct TransmissionCorps<'a> {
    transmis_le: NaiveDate,
    outil_code: &'a str,
    reference: Option<&'a str>,
}

fn corps<T: Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /assiduite/eleves/{id}/dossier-annuel` : le dossier de l'année (`None` : pas encore ouvert).
    pub async fn dossier_annuel(&self, eleve: Uuid) -> Result<Option<DossierAnnuel>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/eleves/{eleve}/dossier-annuel"),
            None,
        )
        .await
    }

    /// `POST /assiduite/eleves/{id}/dossier-annuel` : ouvre le dossier (idempotent).
    pub async fn dossier_annuel_ouvrir(&self, eleve: Uuid) -> Result<DossierAnnuel, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/eleves/{eleve}/dossier-annuel"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST …/evenements` : ajoute un événement à la chronologie.
    pub async fn dossier_annuel_ajouter(
        &self,
        eleve: Uuid,
        type_evenement: &str,
        libelle: &str,
        echeance: Option<NaiveDate>,
        visible_famille: bool,
    ) -> Result<EvenementDossier, ApiError> {
        let c = corps(&EvenementCorps {
            type_evenement,
            libelle,
            echeance,
            visible_famille,
        })?;
        self.appel(
            Methode::Post,
            &format!("/assiduite/eleves/{eleve}/dossier-annuel/evenements"),
            Some(c),
        )
        .await
    }

    /// `POST /assiduite/dossier-annuel/evenements/{id}/annulation` : annulation motivée (la trace reste).
    pub async fn dossier_annuel_annuler(
        &self,
        evenement: Uuid,
        motif: &str,
    ) -> Result<EvenementDossier, ApiError> {
        let c = corps(&MotifCorps { motif })?;
        self.appel(
            Methode::Post,
            &format!("/assiduite/dossier-annuel/evenements/{evenement}/annulation"),
            Some(c),
        )
        .await
    }

    /// `POST …/cloture` : clôt le dossier de l'année.
    pub async fn dossier_annuel_clore(&self, eleve: Uuid) -> Result<DossierAnnuel, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/eleves/{eleve}/dossier-annuel/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /vs/signalements/{id}/transmission` : la trace de la transmission (`None` : pas encore notée).
    pub async fn signalement_transmission(
        &self,
        signalement: Uuid,
    ) -> Result<Option<TransmissionSignalement>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vs/signalements/{signalement}/transmission"),
            None,
        )
        .await
    }

    /// `POST /vs/signalements/{id}/transmission` : note « transmis le …, par l'outil … » (direction).
    pub async fn signalement_noter_transmission(
        &self,
        signalement: Uuid,
        transmis_le: NaiveDate,
        outil_code: &str,
        reference: Option<&str>,
    ) -> Result<TransmissionSignalement, ApiError> {
        let c = corps(&TransmissionCorps {
            transmis_le,
            outil_code,
            reference,
        })?;
        self.appel(
            Methode::Post,
            &format!("/vs/signalements/{signalement}/transmission"),
            Some(c),
        )
        .await
    }
}
