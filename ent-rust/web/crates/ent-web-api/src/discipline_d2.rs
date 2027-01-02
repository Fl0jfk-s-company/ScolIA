//! Discipline (socle 13, lot D2) : punitions et retenues. Routes `/discipline/punitions*` et
//! `/discipline/retenues*` d'`ent-api/src/discipline_d2.rs` ; types d'`ent-types::discipline_d2`. Les droits
//! (`punitions.donner`, `discipline.retenues.gerer`), le motif écrit pour la famille, le préavis et les transitions
//! d'état sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::discipline_d2::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Saisie d'un type du catalogue de punitions ; la nature d'un type existant ne change pas.
#[derive(Clone, Debug, serde::Serialize)]
pub struct TypePunitionSaisie {
    pub id: Option<Uuid>,
    pub nature: String,
    pub libelle: String,
    pub duree_defaut_minutes: Option<i16>,
    pub actif: bool,
    pub ordre: i16,
}

impl ApiClient {
    /// `GET /discipline/punitions/types` : le catalogue de l'établissement.
    pub async fn discipline_types_punition(&self) -> Result<Vec<TypePunitionDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/punitions/types", None)
            .await
    }

    /// `POST /discipline/punitions/types` : créer (`id` absent) ou modifier un type (`discipline.parametrer`).
    pub async fn discipline_enregistrer_type_punition(
        &self,
        t: &TypePunitionSaisie,
    ) -> Result<TypePunitionDto, ApiError> {
        self.appel(Methode::Post, "/discipline/punitions/types", corps(t)?)
            .await
    }

    /// `POST /discipline/punitions` : donner une punition (une par élève).
    pub async fn discipline_donner_punitions(
        &self,
        b: &DonnerPunitionsBody,
    ) -> Result<Vec<PunitionDonneeDto>, ApiError> {
        self.appel(Methode::Post, "/discipline/punitions", corps(b)?)
            .await
    }

    /// `GET /discipline/punitions/miennes` : les punitions que j'ai données.
    pub async fn discipline_mes_punitions(&self) -> Result<Vec<PunitionDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/punitions/miennes", None)
            .await
    }

    /// `GET /discipline/punitions/a-suivre` (vie scolaire).
    pub async fn discipline_punitions_a_suivre(&self) -> Result<Vec<PunitionASuivreDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/punitions/a-suivre", None)
            .await
    }

    /// `POST /discipline/punitions/{id}/effectuee`.
    pub async fn discipline_punition_effectuee(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/punitions/{id}/effectuee"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/punitions/{id}/annuler` (`lever` : `/lever`), avec le motif écrit.
    pub async fn discipline_annuler_ou_lever_punition(
        &self,
        id: Uuid,
        lever: bool,
        motif: &str,
    ) -> Result<(), ApiError> {
        let action = if lever { "lever" } else { "annuler" };
        self.appel(
            Methode::Post,
            &format!("/discipline/punitions/{id}/{action}"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /discipline/punitions/{id}/retenue` : affecter à une séance ; `preavis_court` accepte explicitement
    /// un préavis de moins de deux jours ouvrés (tracé).
    pub async fn discipline_affecter_retenue(
        &self,
        id: Uuid,
        seance: Uuid,
        preavis_court: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/punitions/{id}/retenue"),
            Some(json!({ "seance_id": seance, "preavis_court": preavis_court })),
        )
        .await
    }

    /// `GET /discipline/retenues/seances?du=&au=` : le planning.
    pub async fn discipline_planning_retenues(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceRetenueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/retenues/seances?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /discipline/retenues/seances` : une séance ponctuelle.
    pub async fn discipline_creer_seance_retenue(
        &self,
        b: &NouvelleSeanceRetenueBody,
    ) -> Result<SeanceRetenueDto, ApiError> {
        self.appel(Methode::Post, "/discipline/retenues/seances", corps(b)?)
            .await
    }

    /// `GET /discipline/retenues/gabarits` : les retenues de chaque semaine.
    pub async fn discipline_gabarits_retenue(&self) -> Result<Vec<GabaritRetenueDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/retenues/gabarits", None)
            .await
    }

    /// `POST /discipline/retenues/gabarits`.
    pub async fn discipline_creer_gabarit_retenue(
        &self,
        b: &NouveauGabaritRetenueBody,
    ) -> Result<GabaritRetenueDto, ApiError> {
        self.appel(Methode::Post, "/discipline/retenues/gabarits", corps(b)?)
            .await
    }

    /// `POST /discipline/retenues/gabarits/{id}/actif`.
    pub async fn discipline_activer_gabarit_retenue(
        &self,
        id: Uuid,
        actif: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/retenues/gabarits/{id}/actif"),
            Some(json!({ "actif": actif })),
        )
        .await
    }

    /// `POST /discipline/retenues/generer` : les séances des modèles actifs sur la période.
    pub async fn discipline_generer_seances_retenue(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<BilanGenerationRetenueDto, ApiError> {
        self.appel(
            Methode::Post,
            "/discipline/retenues/generer",
            Some(json!({ "du": du, "au": au })),
        )
        .await
    }

    /// `GET /discipline/retenues/seances/{id}` : la liste du surveillant, sans motif ni donneur.
    pub async fn discipline_liste_retenue(&self, id: Uuid) -> Result<ListeRetenueDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/retenues/seances/{id}"),
            None,
        )
        .await
    }

    /// `POST /discipline/retenues/seances/{id}/pointer` : présence et travail rendu.
    pub async fn discipline_pointer_retenue(
        &self,
        id: Uuid,
        lignes: &[PointageBody],
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/retenues/seances/{id}/pointer"),
                Some(json!({ "lignes": lignes })),
            )
            .await?;
        Ok(())
    }

    /// `POST /discipline/retenues/seances/{id}/clore`.
    pub async fn discipline_clore_seance(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/retenues/seances/{id}/clore"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/retenues/seances/{id}/annuler` : motif, et séance de report (sinon « à planifier »).
    pub async fn discipline_annuler_seance(
        &self,
        id: Uuid,
        motif: &str,
        report_vers: Option<Uuid>,
    ) -> Result<BilanReportDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/retenues/seances/{id}/annuler"),
            Some(json!({ "motif": motif, "report_vers": report_vers })),
        )
        .await
    }
}

impl ApiClient {
    /// `POST /appels/{id}/discipline/exclusion` : exclure un élève du cours depuis l'appel.
    pub async fn discipline_exclure_du_cours(
        &self,
        appel_id: Uuid,
        eleve_id: Uuid,
        motif_famille: &str,
        travail: &str,
        accompagne_par: &str,
    ) -> Result<PunitionDonneeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/appels/{appel_id}/discipline/exclusion"),
            Some(json!({
                "eleve_id": eleve_id,
                "motif_famille": motif_famille,
                "travail": travail,
                "accompagne_par": accompagne_par,
            })),
        )
        .await
    }

    /// `POST /appels/{id}/discipline/appel-vie-scolaire` : renvoie le nombre de personnes prévenues (DIS-325).
    pub async fn discipline_appeler_vie_scolaire(
        &self,
        appel_id: Uuid,
        eleve_id: Option<Uuid>,
        lieu: &str,
    ) -> Result<usize, ApiError> {
        let r: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/appels/{appel_id}/discipline/appel-vie-scolaire"),
                Some(json!({ "eleve_id": eleve_id, "lieu": lieu })),
            )
            .await?;
        Ok(r["prevenus"].as_u64().unwrap_or(0) as usize)
    }

    /// `GET /discipline/exclusions?jour=` : les élèves exclus de cours ce jour-là.
    pub async fn discipline_exclusions(
        &self,
        jour: NaiveDate,
    ) -> Result<Vec<ExclusionVueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/exclusions?jour={jour}"),
            None,
        )
        .await
    }

    /// `POST /discipline/exclusions/{id}/arrivee` : la vie scolaire confirme l'arrivée.
    pub async fn discipline_confirmer_arrivee(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/exclusions/{id}/arrivee"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/exclusions/{id}/rapport` : le professeur rend son compte rendu ; renvoie les avertissements de contenu.
    pub async fn discipline_rapport_exclusion(
        &self,
        id: Uuid,
        texte: &str,
    ) -> Result<Vec<String>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/exclusions/{id}/rapport"),
            Some(json!({ "texte": texte })),
        )
        .await
    }

    /// `GET /discipline/confiscations` : objets non rendus.
    pub async fn discipline_confiscations(&self) -> Result<Vec<ConfiscationDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/confiscations", None)
            .await
    }

    /// `POST /discipline/confiscations`.
    pub async fn discipline_confisquer(
        &self,
        b: &NouvelleConfiscationBody,
    ) -> Result<ConfiscationDto, ApiError> {
        self.appel(Methode::Post, "/discipline/confiscations", corps(b)?)
            .await
    }

    /// `POST /discipline/confiscations/{id}/rendre`.
    pub async fn discipline_rendre_objet(&self, id: Uuid, rendu_a: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/confiscations/{id}/rendre"),
            Some(json!({ "rendu_a": rendu_a })),
        )
        .await
    }

    /// `GET /discipline/contestations` (direction).
    pub async fn discipline_contestations(&self) -> Result<Vec<ContestationDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/contestations", None)
            .await
    }

    /// `POST /discipline/contestations/{id}/repondre`.
    pub async fn discipline_repondre_contestation(
        &self,
        id: Uuid,
        issue: &str,
        reponse: &str,
    ) -> Result<ContestationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/contestations/{id}/repondre"),
            Some(json!({ "issue": issue, "reponse": reponse })),
        )
        .await
    }

    /// `POST /discipline/punitions/{id}/contester` (responsable légal).
    pub async fn discipline_contester_punition(
        &self,
        id: Uuid,
        texte: &str,
    ) -> Result<ContestationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/punitions/{id}/contester"),
            Some(json!({ "texte": texte })),
        )
        .await
    }

    /// `GET /eleves/{id}/discipline/punitions-famille`.
    pub async fn discipline_punitions_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<PunitionFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/discipline/punitions-famille"),
            None,
        )
        .await
    }

    /// `GET /eleves/{id}/discipline/observations` (personnel).
    pub async fn discipline_observations_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ObservationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/discipline/observations"),
            None,
        )
        .await
    }

    /// `POST /discipline/observations`.
    pub async fn discipline_observer(
        &self,
        b: &NouvelleObservationBody,
    ) -> Result<Vec<ObservationDto>, ApiError> {
        self.appel(Methode::Post, "/discipline/observations", corps(b)?)
            .await
    }

    /// `POST /discipline/observations/{id}/retirer`.
    pub async fn discipline_retirer_observation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/observations/{id}/retirer"),
            Some(json!({})),
        )
        .await
    }
}

/// Types des écrans du quotidien, propres au client web (les mêmes champs que ceux servis par le serveur).
pub mod quotidien {
    use chrono::{DateTime, NaiveDate, Utc};
    use uuid::Uuid;

    /// Objet confisqué non rendu (`GET /discipline/confiscations`).
    #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub struct ConfiscationDto {
        pub id: Uuid,
        pub eleve_id: Uuid,
        pub eleve_nom: String,
        pub objet: String,
        pub description: Option<String>,
        pub remise_prevue: String,
        pub confisque_le: DateTime<Utc>,
    }

    /// `POST /discipline/confiscations`.
    #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub struct NouvelleConfiscationBody {
        pub eleve_id: Uuid,
        pub objet: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub description: Option<String>,
        pub remise_prevue: String,
    }

    /// Contestation d'une punition par la famille (`GET /discipline/contestations`).
    #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub struct ContestationDto {
        pub id: Uuid,
        pub punition_id: Uuid,
        pub numero: String,
        pub eleve_id: Uuid,
        pub eleve_nom: String,
        pub classe: Option<String>,
        pub texte: String,
        pub recue_le: DateTime<Utc>,
        pub echeance: NaiveDate,
        pub issue: Option<String>,
        pub reponse: Option<String>,
    }

    /// Punition vue par la famille (`GET /eleves/{id}/discipline/punitions-famille`).
    #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub struct PunitionFamilleDto {
        pub id: Uuid,
        pub numero: String,
        pub type_libelle: String,
        pub motif: String,
        pub travail: Option<String>,
        pub echeance: Option<NaiveDate>,
        pub donnee_le: DateTime<Utc>,
        pub etat_libelle: String,
        pub retenue_debut: Option<DateTime<Utc>>,
        pub retenue_lieu: Option<String>,
        pub contestable: bool,
        pub contestation_en_cours: bool,
        #[serde(default)]
        pub contestation_issue: Option<String>,
        #[serde(default)]
        pub contestation_reponse: Option<String>,
    }

    /// Observation sur un élève (`GET /eleves/{id}/discipline/observations`).
    #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub struct ObservationDto {
        pub id: Uuid,
        pub eleve_id: Uuid,
        #[serde(default)]
        pub auteur_user_id: Option<Uuid>,
        pub sens: String,
        pub texte: String,
        pub visible_famille: bool,
        pub etat: String,
        pub cree_le: DateTime<Utc>,
    }

    /// `POST /discipline/observations`.
    #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    pub struct NouvelleObservationBody {
        pub eleves: Vec<Uuid>,
        pub sens: String,
        pub texte: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub visible_famille: Option<bool>,
    }
}
use quotidien::*;
