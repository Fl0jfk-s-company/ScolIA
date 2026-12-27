//! Discipline (socle 13, lots D7 et D13) : gels, effacement, archive, droit d'accès, journal des accès, contestation
//! des faits, sanction prononcée hors ScolIA. Routes d'`ent-api/src/discipline_d7.rs` et `discipline_d13.rs` ; droits,
//! listes fermées, délais et refus sont décidés par le serveur.

use chrono::NaiveDate;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};
use effacement::*;

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /discipline/gels`.
    pub async fn discipline_geler(&self, b: &GelBody) -> Result<GelDto, ApiError> {
        self.appel(Methode::Post, "/discipline/gels", corps(b)?)
            .await
    }

    /// `POST /discipline/gels/{id}` : revue reportée.
    pub async fn discipline_revoir_gel(
        &self,
        id: Uuid,
        revue_le: NaiveDate,
    ) -> Result<GelDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/gels/{id}"),
            Some(json!({ "geste": "revoir", "revue_le": revue_le })),
        )
        .await
    }

    /// `POST /discipline/gels/{id}` : levée motivée.
    pub async fn discipline_lever_gel(&self, id: Uuid, motif: &str) -> Result<GelDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/gels/{id}"),
            Some(json!({ "geste": "lever", "motif": motif })),
        )
        .await
    }

    /// `GET /discipline/effacement?jusqu_au=`.
    pub async fn discipline_tableau_effacement(
        &self,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<TableauEffacementDto, ApiError> {
        let chemin = match jusqu_au {
            Some(d) => format!("/discipline/effacement?jusqu_au={d}"),
            None => "/discipline/effacement".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /discipline/effacement/demandes`.
    pub async fn discipline_demander_effacement(
        &self,
        b: &DemandeEffacementBody,
    ) -> Result<DemandeEffacementDto, ApiError> {
        self.appel(Methode::Post, "/discipline/effacement/demandes", corps(b)?)
            .await
    }

    /// `GET /discipline/effacement/demandes` (famille, élève).
    pub async fn discipline_mes_demandes_effacement(
        &self,
    ) -> Result<Vec<DemandeEffacementDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/effacement/demandes", None)
            .await
    }

    /// `POST /discipline/effacement/demandes/{id}/decision`.
    pub async fn discipline_decider_effacement(
        &self,
        id: Uuid,
        accepter: bool,
        motif: Option<&str>,
    ) -> Result<DemandeEffacementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/effacement/demandes/{id}/decision"),
            Some(json!({ "accepter": accepter, "motif": motif })),
        )
        .await
    }

    /// `POST /discipline/eleves/{id}/fin-scolarite`.
    pub async fn discipline_fin_scolarite(
        &self,
        eleve: Uuid,
        terme_le: NaiveDate,
    ) -> Result<FinScolariteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/eleves/{eleve}/fin-scolarite"),
            Some(json!({ "terme_le": terme_le })),
        )
        .await
    }

    /// `GET /discipline/sanctions/{id}/attestation-effacement`.
    pub async fn discipline_attestation_effacement(
        &self,
        sanction: Uuid,
    ) -> Result<AttestationEffacementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/sanctions/{sanction}/attestation-effacement"),
            None,
        )
        .await
    }

    /// `POST /discipline/eleves/{id}/archive` : consultation sur motif codé (tracée).
    pub async fn discipline_consulter_archive(
        &self,
        eleve: Uuid,
        motif: &str,
    ) -> Result<Vec<TexteArchiveDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/eleves/{eleve}/archive"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /discipline/eleves/{id}/extraction` (tracée).
    pub async fn discipline_extraire_dossier(
        &self,
        eleve: Uuid,
    ) -> Result<ExtraitDossierDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/eleves/{eleve}/extraction"),
            None,
        )
        .await
    }

    /// `GET /discipline/eleves/{id}/journal-acces` (tracée).
    pub async fn discipline_journal_acces(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<AccesDossierDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/eleves/{eleve}/journal-acces"),
            None,
        )
        .await
    }

    /// `GET /discipline/procedures/{id}/contestations`.
    pub async fn discipline_contestations_faits(
        &self,
        procedure: Uuid,
    ) -> Result<Vec<ContestationFaitsDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/procedures/{procedure}/contestations"),
            None,
        )
        .await
    }

    /// `POST /discipline/procedures/{id}/contestations`.
    pub async fn discipline_contester_faits(
        &self,
        procedure: Uuid,
        texte: &str,
    ) -> Result<ContestationFaitsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{procedure}/contestations"),
            Some(json!({ "texte": texte })),
        )
        .await
    }

    /// `POST /discipline/sanctions-enregistrees` (lot D13).
    pub async fn discipline_enregistrer_sanction_externe(
        &self,
        b: &SanctionExterneBody,
    ) -> Result<SanctionEnregistreeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/discipline/sanctions-enregistrees",
            corps(b)?,
        )
        .await
    }
}

/// Types propres au client web (les mêmes champs que ceux servis par le serveur).
pub mod effacement {
    use chrono::{DateTime, NaiveDate, Utc};
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct GelBody {
        pub eleve_id: Uuid,
        pub motif: String,
        pub reference: Option<String>,
        pub motivation: String,
        pub debut: Option<NaiveDate>,
        pub revue_le: Option<NaiveDate>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct GelDto {
        pub id: Uuid,
        pub eleve_id: Uuid,
        pub motif_code: String,
        pub reference: Option<String>,
        pub motivation: String,
        pub debut: NaiveDate,
        pub revue_le: NaiveDate,
        pub pose_le: DateTime<Utc>,
        pub leve_le: Option<DateTime<Utc>>,
        pub levee_motif: Option<String>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct DemandeEffacementBody {
        pub eleve_id: Option<Uuid>,
        pub qualite: Option<String>,
        pub demandee_le: Option<NaiveDate>,
        pub nouvel_etablissement: Option<String>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct DemandeEffacementDto {
        pub id: Uuid,
        pub eleve_id: Uuid,
        pub qualite: String,
        pub demandee_le: NaiveDate,
        pub nouvel_etablissement: Option<String>,
        pub reponse_due_le: NaiveDate,
        pub decision: Option<String>,
        pub decision_motif: Option<String>,
        pub decidee_le: Option<DateTime<Utc>>,
        pub executee_le: Option<DateTime<Utc>>,
        pub sanctions_effacees: Option<i16>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct FinScolariteDto {
        pub id: Uuid,
        pub eleve_id: Uuid,
        pub terme_le: NaiveDate,
        pub constatee_le: DateTime<Utc>,
        pub executee_le: Option<DateTime<Utc>>,
        pub sanctions_effacees: Option<i16>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct EffacementAVenirDto {
        pub sanction_id: Uuid,
        pub eleve_id: Uuid,
        pub categorie: String,
        pub decision_le: NaiveDate,
        pub efface_prevu_le: Option<NaiveDate>,
        pub gele: bool,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct EffacementFaitDto {
        pub sanction_id: Uuid,
        pub echeance: NaiveDate,
        pub motif: String,
        pub efface_le: DateTime<Utc>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct TableauEffacementDto {
        pub a_venir: Vec<EffacementAVenirDto>,
        pub faits: Vec<EffacementFaitDto>,
        pub demandes_ouvertes: Vec<DemandeEffacementDto>,
        pub gels_actifs: Vec<GelDto>,
        pub gels_a_revoir: usize,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct AttestationEffacementDto {
        pub sanction_id: Uuid,
        pub eleve_id: Uuid,
        pub categorie: String,
        pub libelle: String,
        pub decision_le: NaiveDate,
        pub efface_le: DateTime<Utc>,
        pub motif: String,
        pub motif_libelle: String,
        pub texte: String,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct TexteArchiveDto {
        pub sanction_id: Uuid,
        pub objet_type: String,
        pub objet_id: Uuid,
        pub colonne: String,
        pub texte: Option<String>,
        pub archive_le: DateTime<Utc>,
        pub sort_final_le: NaiveDate,
        pub elimine_le: Option<DateTime<Utc>>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct AccesDossierDto {
        pub cree_le: DateTime<Utc>,
        pub objet_type: String,
        pub action: String,
        pub acteur_user_id: Option<Uuid>,
        pub origine: String,
        pub motif_code: Option<String>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct ContestationFaitsDto {
        pub id: Uuid,
        pub procedure_id: Uuid,
        pub texte: String,
        pub deposee_le: DateTime<Utc>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct ExtraitObservationDto {
        pub cree_le: DateTime<Utc>,
        pub sens: String,
        pub texte: String,
        pub etat: String,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct ExtraitIncidentDto {
        pub incident_id: Uuid,
        pub numero: String,
        pub survenu_le: DateTime<Utc>,
        pub lieu_type: String,
        pub role: String,
        pub texte_famille: Option<String>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct ExtraitPunitionDto {
        pub numero: String,
        pub nature: String,
        pub motif_famille: String,
        pub etat: String,
        pub donnee_le: DateTime<Utc>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct ExtraitSanctionDto {
        pub sanction_id: Uuid,
        pub categorie: String,
        pub decision_le: NaiveDate,
        pub etat: String,
        pub faits_reproches: String,
        pub motivation: Option<String>,
        pub efface_prevu_le: Option<NaiveDate>,
        pub efface_le: Option<DateTime<Utc>>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct ExtraitDossierDto {
        pub eleve_id: Uuid,
        pub extrait_le: DateTime<Utc>,
        pub observations: Vec<ExtraitObservationDto>,
        pub incidents: Vec<ExtraitIncidentDto>,
        pub punitions: Vec<ExtraitPunitionDto>,
        pub sanctions: Vec<ExtraitSanctionDto>,
        pub contestations: Vec<ContestationFaitsDto>,
        /// (motif, début, toujours actif)
        pub gels: Vec<(String, NaiveDate, bool)>,
        pub demandes_effacement: Vec<DemandeEffacementDto>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct SanctionExterneBody {
        pub eleve_id: Uuid,
        pub decision_le: NaiveDate,
        pub categorie: String,
        pub autorite: String,
        pub service: Option<String>,
        pub duree_jours: Option<i16>,
        pub debut: Option<NaiveDate>,
        pub heures: Option<i16>,
        pub sursis: String,
        pub sursis_jours: Option<i16>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct SanctionEnregistreeDto {
        pub sanction_id: Uuid,
        pub numero: String,
        pub procedure_id: Uuid,
        pub efface_prevu_le: Option<NaiveDate>,
    }
}
