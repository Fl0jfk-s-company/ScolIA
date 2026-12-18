//! Orientation (socle 37, OR5) : Affelnet. ScolIA prépare et trace, il ne transmet rien : campagne, vœux, liste de saisie du
//! secrétariat, résultats par tour, affectés non inscrits. Le serveur juge les droits et la portée.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampagneAffOri {
    pub id: Uuid,
    pub nb_voeux_max: i16,
    pub eleves_avec_voeux: i64,
    pub saisis: i64,
    pub saisies_demandees_non_saisies: i64,
    pub affectes: i64,
    pub liste_supplementaire: i64,
    pub non_affectes: i64,
    pub affectes_non_inscrits: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VoeuAffOri {
    pub id: Uuid,
    pub rang: i16,
    pub formation: String,
    pub etablissement: String,
    pub demarche_requise: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneSaisieOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub ine: Option<String>,
    pub voeux: Vec<VoeuAffOri>,
    /// `aucun_voeu`, `code_bcn_manquant:<rang>` ou `uai_manquant:<rang>`.
    pub manque: Vec<String>,
    pub saisie_demandee: bool,
    pub saisi_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatAffOri {
    pub tour: i16,
    /// `affecte`, `liste_supplementaire` ou `non_affecte`.
    pub issue: String,
    pub formation: Option<String>,
    pub etablissement: Option<String>,
    pub rang_liste: Option<i16>,
    pub declare_par: String,
    pub confirme: bool,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NonInscritOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub tour: i16,
    pub formation: Option<String>,
    pub etablissement: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FormationOri {
    pub id: Uuid,
    pub libelle: String,
    pub etablissement_libelle: String,
    pub archive: bool,
}

impl ApiClient {
    async fn ori5_ordre(&self, chemin: &str, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    /// `GET /orientation/affectation/campagne`.
    pub async fn ori_aff_campagne(&self) -> Result<CampagneAffOri, ApiError> {
        self.appel(Methode::Get, "/orientation/affectation/campagne", None)
            .await
    }

    /// `POST /orientation/affectation/campagne`.
    pub async fn ori_aff_ouvrir(&self, nb_voeux_max: Option<i16>) -> Result<(), ApiError> {
        self.ori5_ordre(
            "/orientation/affectation/campagne",
            serde_json::json!({ "nb_voeux_max": nb_voeux_max }),
        )
        .await
    }

    /// `GET /orientation/affectation/liste-saisie`.
    pub async fn ori_aff_liste_saisie(&self) -> Result<Vec<LigneSaisieOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/affectation/liste-saisie", None)
            .await
    }

    /// `POST /orientation/affectation/eleves/{id}/saisie/coche` : « saisi dans Affelnet ».
    pub async fn ori_aff_cocher(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.ori5_ordre(
            &format!("/orientation/affectation/eleves/{eleve}/saisie/coche"),
            serde_json::json!({}),
        )
        .await
    }

    /// `GET /orientation/affectation/eleves/{id}/resultats`.
    pub async fn ori_aff_resultats(&self, eleve: Uuid) -> Result<Vec<ResultatAffOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/affectation/eleves/{eleve}/resultats"),
            None,
        )
        .await
    }

    /// `POST /orientation/affectation/resultats` : saisie du secrétariat pour un tour.
    pub async fn ori_aff_resultat_saisir(
        &self,
        eleve: Uuid,
        tour: i16,
        issue: &str,
        formation: Option<Uuid>,
        rang: Option<i16>,
    ) -> Result<(), ApiError> {
        self.ori5_ordre(
            "/orientation/affectation/resultats",
            serde_json::json!({
                "eleve_id": eleve, "tour": tour, "issue": issue,
                "formation_id": formation, "rang_liste": rang,
            }),
        )
        .await
    }

    /// `GET /orientation/affectation/non-inscrits`.
    pub async fn ori_aff_non_inscrits(&self) -> Result<Vec<NonInscritOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/affectation/non-inscrits", None)
            .await
    }

    /// `GET /orientation/formations` : catalogue des formations cibles.
    pub async fn ori_formations(&self) -> Result<Vec<FormationOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/formations", None)
            .await
    }
}
