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
    /// `ecart_decision` ou `attente_decision`.
    #[serde(default)]
    pub coherence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DestinationAffOri {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CorrespondanceAffOri {
    pub formation_id: Uuid,
    pub formation: String,
    pub etablissement: String,
    pub destination_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CorrespondancesAffOri {
    pub destinations: Vec<DestinationAffOri>,
    pub formations: Vec<CorrespondanceAffOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PreparationAffOri {
    pub eleves_prepares: i64,
    pub voeux_crees: i64,
    pub sans_correspondance: i64,
    pub deja_saisis: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RejetImportOri {
    pub ligne: usize,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanImportOri {
    pub enregistres: usize,
    pub rejets: Vec<RejetImportOri>,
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
    pub async fn ori_aff_ouvrir(
        &self,
        nb_voeux_max: Option<i16>,
        prevenir: bool,
    ) -> Result<(), ApiError> {
        self.ori5_ordre(
            "/orientation/affectation/campagne",
            serde_json::json!({ "nb_voeux_max": nb_voeux_max, "prevenir": prevenir }),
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

    /// `GET /orientation/affectation/correspondances`.
    pub async fn ori_aff_correspondances(&self) -> Result<CorrespondancesAffOri, ApiError> {
        self.appel(
            Methode::Get,
            "/orientation/affectation/correspondances",
            None,
        )
        .await
    }

    /// `POST /orientation/affectation/formations/{id}/destination`.
    pub async fn ori_aff_destination(
        &self,
        formation: Uuid,
        destination: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.ori5_ordre(
            &format!("/orientation/affectation/formations/{formation}/destination"),
            serde_json::json!({ "destination_id": destination }),
        )
        .await
    }

    /// `POST /orientation/affectation/preparation`.
    pub async fn ori_aff_preparer(&self) -> Result<PreparationAffOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/affectation/preparation",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /orientation/affectation/relance` : nombre de familles relancées.
    pub async fn ori_aff_relancer(&self) -> Result<i64, ApiError> {
        #[derive(Deserialize)]
        struct R {
            familles_relancees: i64,
        }
        let r: R = self
            .appel(
                Methode::Post,
                "/orientation/affectation/relance",
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(r.familles_relancees)
    }

    /// `POST /orientation/affectation/resultats/import`.
    pub async fn ori_aff_importer(&self, contenu: &str) -> Result<BilanImportOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/affectation/resultats/import",
            Some(serde_json::json!({ "contenu": contenu })),
        )
        .await
    }

    /// `POST /orientation/formations` : ajoute une formation au catalogue.
    pub async fn ori_formation_ajouter(
        &self,
        libelle: &str,
        etablissement: &str,
        commune: Option<&str>,
        statut: &str,
        uai: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori5_ordre(
            "/orientation/formations",
            serde_json::json!({ "libelle": libelle, "etablissement_libelle": etablissement, "commune": commune, "statut": statut, "uai": uai }),
        )
        .await
    }

    /// `GET /orientation/formations` : catalogue des formations cibles.
    pub async fn ori_formations(&self) -> Result<Vec<FormationOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/formations", None)
            .await
    }
}
