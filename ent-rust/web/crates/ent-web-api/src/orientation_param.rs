//! Orientation (socle 37, OR1 et OR8) : paramétrage de l'année (réglages, calendrier national, types d'activité,
//! champs de la fiche Avenir, échelle des avis) et liste des admissions. Le serveur décide des droits.

use chrono::{NaiveDate, NaiveTime};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParametresOri {
    pub annee_id: Uuid,
    pub demi_journees_prevues_defaut: i16,
    pub date_controle_sans_solution: Option<NaiveDate>,
    pub date_cloture_suivi: Option<NaiveDate>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DateCalendrierOri {
    pub id: Uuid,
    pub nature: String,
    pub le: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChampFicheOri {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneAdmissionOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// `accepte`, `en_attente`, `sans_proposition` ou `demission` ; absent tant que rien n'est déclaré.
    pub etat: Option<String>,
    pub voeux_confirmes_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModeCampagneOri {
    pub annee_id: Uuid,
    /// `reel` ou `doublon`.
    pub mode: String,
    pub avis_familles: bool,
}

impl ApiClient {
    /// `GET /orientation/mode`.
    pub async fn ori_mode(&self) -> Result<ModeCampagneOri, ApiError> {
        self.appel(Methode::Get, "/orientation/mode", None).await
    }

    /// `POST /orientation/mode` : réel ou doublon (direction).
    pub async fn ori_mode_maj(&self, mode: &str, avis_familles: bool) -> Result<(), ApiError> {
        self.param_ordre(
            "/orientation/mode",
            serde_json::json!({ "mode": mode, "avis_familles": avis_familles }),
        )
        .await
    }

    async fn param_ordre(&self, chemin: &str, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    /// `GET /orientation/parametres`.
    pub async fn ori_parametres(&self) -> Result<ParametresOri, ApiError> {
        self.appel(Methode::Get, "/orientation/parametres", None)
            .await
    }

    /// `POST /orientation/parametres` ; `version` est celle lue (verrou optimiste).
    pub async fn ori_parametres_maj(
        &self,
        demi_journees: i16,
        controle: Option<NaiveDate>,
        cloture: Option<NaiveDate>,
        version: Option<i32>,
    ) -> Result<ParametresOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/parametres",
            Some(serde_json::json!({
                "demi_journees_prevues_defaut": demi_journees,
                "date_controle_sans_solution": controle,
                "date_cloture_suivi": cloture,
                "version": version,
            })),
        )
        .await
    }

    /// `GET /orientation/calendrier`.
    pub async fn ori_calendrier(&self) -> Result<Vec<DateCalendrierOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/calendrier", None)
            .await
    }

    /// `POST /orientation/calendrier` : pose la date d'une nature (la précédente est retirée, jamais écrasée).
    pub async fn ori_date_poser(
        &self,
        nature: &str,
        le: NaiveDate,
        heure: Option<NaiveTime>,
        source: &str,
    ) -> Result<(), ApiError> {
        self.param_ordre(
            "/orientation/calendrier",
            serde_json::json!({ "nature": nature, "le": le, "heure": heure, "source": source }),
        )
        .await
    }

    /// `POST /orientation/calendrier/{id}/retrait`.
    pub async fn ori_date_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.param_ordre(
            &format!("/orientation/calendrier/{id}/retrait"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/types` : nouveau type d'activité.
    pub async fn ori_type_ajouter(
        &self,
        code: &str,
        libelle: &str,
        compte_demi_journee: bool,
    ) -> Result<(), ApiError> {
        self.param_ordre(
            "/orientation/types",
            serde_json::json!({ "code": code, "libelle": libelle, "compte_demi_journee": compte_demi_journee }),
        )
        .await
    }

    /// `POST /orientation/types/chargement` : charge le catalogue de départ ; renvoie le nombre de types ajoutés.
    pub async fn ori_types_charger(&self) -> Result<usize, ApiError> {
        #[derive(Deserialize)]
        struct Nombre {
            ajoutes: usize,
        }
        let n: Nombre = self
            .appel(
                Methode::Post,
                "/orientation/types/chargement",
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(n.ajoutes)
    }

    /// `POST /orientation/referentiels/{quoi}/{id}/archivage` (`types`, `formations`, `champs`, `avis`).
    pub async fn ori_referentiel_archiver(
        &self,
        quoi: &str,
        id: Uuid,
        archiver: bool,
    ) -> Result<(), ApiError> {
        self.param_ordre(
            &format!("/orientation/referentiels/{quoi}/{id}/archivage"),
            serde_json::json!({ "archiver": archiver }),
        )
        .await
    }

    /// `GET /orientation/fiche-avenir/champs`.
    pub async fn ori_champs_fiche(&self) -> Result<Vec<ChampFicheOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/fiche-avenir/champs", None)
            .await
    }

    /// `POST /orientation/fiche-avenir/champs`.
    pub async fn ori_champ_fiche_ajouter(
        &self,
        code: &str,
        libelle: &str,
        longueur_max: i16,
    ) -> Result<(), ApiError> {
        self.param_ordre(
            "/orientation/fiche-avenir/champs",
            serde_json::json!({ "code": code, "libelle": libelle, "longueur_max": longueur_max }),
        )
        .await
    }

    /// `POST /orientation/avis-chef/valeurs` : nouvelle valeur de l'échelle des avis.
    pub async fn ori_avis_valeur_ajouter(
        &self,
        code: &str,
        libelle: &str,
        rang: i16,
        exige_relecture: bool,
    ) -> Result<(), ApiError> {
        self.param_ordre(
            "/orientation/avis-chef/valeurs",
            serde_json::json!({ "code": code, "libelle": libelle, "rang": rang, "exige_relecture": exige_relecture }),
        )
        .await
    }

    /// `GET /orientation/admissions` : états d'admission du périmètre.
    pub async fn ori_admissions(&self) -> Result<Vec<LigneAdmissionOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/admissions", None)
            .await
    }
}
