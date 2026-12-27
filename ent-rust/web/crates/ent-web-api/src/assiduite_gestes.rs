//! Assiduité, gestes restés sans écran (socle 12) : demandes d'autorisation d'absence (famille, élève majeur,
//! décision), relances d'un épisode, localisation et retard annoncé (accueil), arrêt du mois, trace des exports.
//! Le serveur décide des droits.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Codes de refus d'une demande (connus du serveur).
pub const REFUS_DEMANDE: [(&str, &str); 4] = [
    ("refusee_motif_non_recevable", "Motif non recevable"),
    ("refusee_absences_repetees", "Absences répétées"),
    ("refusee_delai", "Demande trop tardive"),
    ("refusee_autre", "Autre raison"),
];

/// Lieux de localisation (codes connus du serveur).
pub const LIEUX_LOCALISATION: [(&str, &str); 5] = [
    ("infirmerie", "Infirmerie"),
    ("vie_scolaire", "Vie scolaire"),
    ("cdi", "CDI"),
    ("entretien", "Entretien"),
    ("autre_activite", "Autre activité"),
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeAbsence {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_nom: Option<String>,
    #[serde(rename = "type")]
    pub type_demande: String,
    pub jour_debut: NaiveDate,
    pub jour_fin: NaiveDate,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub motif_id: Option<Uuid>,
    pub etat: String,
    pub decision_code: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RelanceEpisode {
    pub id: Uuid,
    pub etape: String,
    pub jour_prevu: NaiveDate,
    pub statut: String,
    pub saut_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ArretDuMois {
    pub mois: NaiveDate,
    pub arrete_maintenant: bool,
    pub eleves: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TraceExport {
    pub id: Uuid,
    pub nature: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub classe: Option<String>,
    pub lignes: i32,
    pub exporte_le: DateTime<Utc>,
}

impl ApiClient {
    /// `GET /assiduite/demandes` : file de l'établissement (personnel) ou demandes d'un enfant (famille).
    pub async fn demandes_absence(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeAbsence>, ApiError> {
        let chemin = match eleve {
            Some(e) => format!("/assiduite/demandes?eleve_id={e}"),
            None => "/assiduite/demandes".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /assiduite/demandes` : demander à l'avance une autorisation d'absence.
    pub async fn demander_autorisation_absence(
        &self,
        eleve: Uuid,
        jour_debut: NaiveDate,
        jour_fin: NaiveDate,
        heures: (Option<NaiveTime>, Option<NaiveTime>),
        motif: Uuid,
    ) -> Result<DemandeAbsence, ApiError> {
        let c = json!({
            "eleve_id": eleve,
            "jour_debut": jour_debut,
            "jour_fin": jour_fin,
            "heure_debut": heures.0,
            "heure_fin": heures.1,
            "motif_id": motif,
        });
        self.appel(Methode::Post, "/assiduite/demandes", Some(c))
            .await
    }

    /// `POST …/{id}/decision` : `accordee`, `refusee` (avec code) ou `transmise_dasen`.
    pub async fn decider_demande_absence(
        &self,
        id: Uuid,
        decision: &str,
        code: Option<&str>,
    ) -> Result<DemandeAbsence, ApiError> {
        let c = json!({ "decision": decision, "decision_code": code });
        self.appel(
            Methode::Post,
            &format!("/assiduite/demandes/{id}/decision"),
            Some(c),
        )
        .await
    }

    /// `POST …/{id}/retirer` : par son demandeur, tant qu'elle attend.
    pub async fn retirer_demande_absence(&self, id: Uuid) -> Result<DemandeAbsence, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/demandes/{id}/retirer"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /assiduite/episodes/{id}/relances`.
    pub async fn relances_episode(&self, id: Uuid) -> Result<Vec<RelanceEpisode>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/episodes/{id}/relances"),
            None,
        )
        .await
    }

    /// `POST /assiduite/situations/localisation` : où est l'élève aujourd'hui (sans motif).
    pub async fn localiser_eleve(&self, eleve: Uuid, lieu: &str) -> Result<(), ApiError> {
        let c = json!({ "eleve_id": eleve, "lieu_code": lieu });
        let _: serde_json::Value = self
            .appel(Methode::Post, "/assiduite/situations/localisation", Some(c))
            .await?;
        Ok(())
    }

    /// `POST /assiduite/situations/retard-annonce` : « il arrive à 10 h ».
    pub async fn annoncer_retard(&self, eleve: Uuid, arrivee: NaiveTime) -> Result<(), ApiError> {
        let c = json!({ "eleve_id": eleve, "heure_arrivee_prevue": arrivee });
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/assiduite/situations/retard-annonce",
                Some(c),
            )
            .await?;
        Ok(())
    }

    /// `POST /assiduite/mois/{AAAA-MM-01}/arreter` : fige le décompte d'un mois terminé.
    pub async fn arreter_mois_assiduite(&self, mois: NaiveDate) -> Result<ArretDuMois, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/mois/{mois}/arreter"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /assiduite/exports/traces`.
    pub async fn traces_export_assiduite(&self) -> Result<Vec<TraceExport>, ApiError> {
        self.appel(Methode::Get, "/assiduite/exports/traces", None)
            .await
    }

    /// `POST /assiduite/eleves/{id}/dossier-annuel/referent`.
    pub async fn dossier_annuel_referent(
        &self,
        eleve: Uuid,
        referent: Uuid,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/assiduite/eleves/{eleve}/dossier-annuel/referent"),
                Some(json!({ "referent_user_id": referent })),
            )
            .await?;
        Ok(())
    }
}
