//! Socle 51, lot PBA5 (suite) : réglage et suivi des boursiers, listes CROUS de l'année, information préalable et libre-service
//! de l'étudiant (`/postbac/crous/*`, `/postbac/mon-dossier-bourse/*`). Le serveur juge les droits et les règles.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageBourseApi {
    pub seuil_presence_pct: i32,
    pub periode_jours: i32,
    pub delai_justificatif_jours: i32,
    pub delai_information_jours: i32,
    pub conservation_listes_ans: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BoursierSuiviApi {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub source: String,
    pub attendues: i64,
    pub manquees: i64,
    pub presence_pct: Option<i64>,
    pub sous_seuil: bool,
    pub premiere_absence: Option<NaiveDate>,
    pub signalable: bool,
    pub apprenti_depuis: Option<NaiveDate>,
    pub parti_le: Option<NaiveDate>,
    pub deja_signale: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResumeListeCrousApi {
    pub id: Uuid,
    pub preparee_le: NaiveDate,
    pub signee: bool,
    pub transmise: bool,
    pub lignes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MaDemandeBourseApi {
    pub id: Uuid,
    pub echeance: NaiveDate,
    pub repondue: bool,
    pub reponse_texte: Option<String>,
    pub issue: Option<String>,
    #[serde(default)]
    pub piece: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonInformationBourseApi {
    pub id: Uuid,
    pub nature: String,
    pub date_fait: NaiveDate,
    pub informe_le: NaiveDate,
    pub repondre_avant: NaiveDate,
    pub observation: Option<String>,
    pub liste_signee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PersonneBourseApi {
    pub user_id: Uuid,
    pub nom: String,
    pub designation_id: Option<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct MonDossierBourseApi {
    pub boursier: bool,
    pub majeur: bool,
    pub demandes: Vec<MaDemandeBourseApi>,
    pub informations: Vec<MonInformationBourseApi>,
    pub personnes: Vec<PersonneBourseApi>,
}

impl MonDossierBourseApi {
    /// Rien à montrer : ni bourse, ni demande, ni information.
    pub fn vide(&self) -> bool {
        !self.boursier && self.demandes.is_empty() && self.informations.is_empty()
    }
}

/// Pièce jointe à une demande de justificatif (téléchargement par le gestionnaire).
pub fn lien_justificatif_crous(demande: Uuid) -> String {
    format!(
        "{}/postbac/crous/justificatifs/{demande}/piece",
        crate::PREFIXE_RELAIS
    )
}

impl ApiClient {
    pub async fn postbac_bourse_reglage(&self) -> Result<ReglageBourseApi, ApiError> {
        self.appel(Methode::Get, "/postbac/crous/reglage", None)
            .await
    }

    pub async fn postbac_bourse_reglage_ecrire(&self, r: ReglageBourseApi) -> Result<(), ApiError> {
        let corps = serde_json::json!({
            "seuil_presence_pct": r.seuil_presence_pct,
            "periode_jours": r.periode_jours,
            "delai_justificatif_jours": r.delai_justificatif_jours,
            "delai_information_jours": r.delai_information_jours,
            "conservation_listes_ans": r.conservation_listes_ans,
        });
        self.appel(Methode::Post, "/postbac/crous/reglage", Some(corps))
            .await
    }

    pub async fn postbac_boursiers_suivi(
        &self,
        annee: Uuid,
    ) -> Result<Vec<BoursierSuiviApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/crous/suivi?annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn postbac_listes(&self, annee: Uuid) -> Result<Vec<ResumeListeCrousApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/crous/listes?annee_id={annee}"),
            None,
        )
        .await
    }

    /// `canal` : `application`, `courrier` ou `main_propre`.
    pub async fn postbac_liste_informer(&self, ligne: Uuid, canal: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/postbac/crous/lignes/{ligne}/informer"),
                Some(serde_json::json!({ "canal": canal })),
            )
            .await?;
        Ok(())
    }

    pub async fn postbac_mon_dossier_bourse(&self) -> Result<MonDossierBourseApi, ApiError> {
        self.appel(Methode::Get, "/postbac/mon-dossier-bourse", None)
            .await
    }

    async fn bourse_geste(&self, chemin: String, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, &chemin, Some(corps)).await?;
        Ok(())
    }

    pub async fn postbac_mon_justificatif(
        &self,
        demande: Uuid,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.bourse_geste(
            format!("/postbac/mon-dossier-bourse/justificatifs/{demande}"),
            serde_json::json!({ "texte": texte }),
        )
        .await
    }

    pub async fn postbac_mon_observation(
        &self,
        information: Uuid,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.bourse_geste(
            format!("/postbac/mon-dossier-bourse/informations/{information}"),
            serde_json::json!({ "texte": texte }),
        )
        .await
    }

    pub async fn postbac_designer(&self, personne: Uuid) -> Result<(), ApiError> {
        self.bourse_geste(
            "/postbac/mon-dossier-bourse/designations".to_string(),
            serde_json::json!({ "user_id": personne }),
        )
        .await
    }

    pub async fn postbac_designation_revoquer(&self, designation: Uuid) -> Result<(), ApiError> {
        self.bourse_geste(
            format!("/postbac/mon-dossier-bourse/designations/{designation}/revoquer"),
            serde_json::json!({}),
        )
        .await
    }
}
