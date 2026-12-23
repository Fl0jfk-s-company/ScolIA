//! Comptabilité, régie d'avances (socle 48, lot CG4b suite) : routes `/comptabilite/regies/*` d'`ent-api`. Droits `regie.gerer` et
//! `regie.depenser`, régisseur désigné, plafonds, délai de justificatif et séparation des tâches sont décidés par le serveur ; ce
//! client transporte. La photo du justificatif part en base64, son type réel est décidé par le serveur.

use ent_types::comptabilite_regie::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /comptabilite/regies`.
    pub async fn cg_regies(&self) -> Result<Vec<RegieDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/regies", None).await
    }

    /// `POST /comptabilite/regies`.
    pub async fn cg_creer_regie(&self, b: &CreerRegieBody) -> Result<RegieDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/regies", Some(corps(b)?))
            .await
    }

    /// `PUT /comptabilite/regies/{id}`.
    pub async fn cg_modifier_regie(
        &self,
        id: Uuid,
        b: &ModifierRegieBody,
    ) -> Result<RegieDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/regies/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/regies/{id}/mouvements`.
    pub async fn cg_regie_mouvements(&self, id: Uuid) -> Result<Vec<MouvementRegieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/regies/{id}/mouvements"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/regies/{id}/{avance|reconstitution|restitution}`.
    pub async fn cg_regie_mouvement(
        &self,
        id: Uuid,
        nature: &str,
        montant_centimes: i64,
        reference: Option<String>,
    ) -> Result<MouvementRegieDto, ApiError> {
        let chemin = match nature {
            "avance" => "avance",
            "restitution" => "restitution",
            _ => "reconstitution",
        };
        self.appel(
            Methode::Post,
            &format!("/comptabilite/regies/{id}/{chemin}"),
            Some(corps(&MouvementBody {
                montant_centimes,
                reference,
            })?),
        )
        .await
    }

    /// `POST /comptabilite/regies/{id}/clore`.
    pub async fn cg_clore_regie(&self, id: Uuid, motif: String) -> Result<RegieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/regies/{id}/clore"),
            Some(corps(&MotifBody { motif })?),
        )
        .await
    }

    /// `GET /comptabilite/regies/depenses?regie_id=…&etat=…`.
    pub async fn cg_depenses_regie(
        &self,
        regie_id: Option<Uuid>,
        etat: Option<&str>,
    ) -> Result<Vec<DepenseRegieDto>, ApiError> {
        let mut chemin = "/comptabilite/regies/depenses".to_string();
        let mut sep = '?';
        if let Some(r) = regie_id {
            chemin.push_str(&format!("{sep}regie_id={r}"));
            sep = '&';
        }
        if let Some(e) = etat.filter(|e| e.chars().all(|c| c.is_ascii_lowercase() || c == '_')) {
            chemin.push_str(&format!("{sep}etat={e}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /comptabilite/regies/{id}/depenses`.
    pub async fn cg_saisir_depense_regie(
        &self,
        regie_id: Uuid,
        b: &SaisirDepenseBody,
    ) -> Result<DepenseRegieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/regies/{regie_id}/depenses"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/regies/depenses/{id}/justificatif`.
    pub async fn cg_deposer_justificatif_regie(
        &self,
        id: Uuid,
        fichier: FichierRegieBody,
    ) -> Result<DepenseRegieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/regies/depenses/{id}/justificatif"),
            Some(corps(&DeposerJustificatifBody { fichier })?),
        )
        .await
    }

    /// `GET /comptabilite/regies/depenses/{id}/justificatif/lien` : lien court pré-signé.
    pub async fn cg_lien_justificatif_regie(
        &self,
        id: Uuid,
    ) -> Result<LienJustificatifRegieDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/regies/depenses/{id}/justificatif/lien"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/regies/depenses/{id}/valider`.
    pub async fn cg_valider_depense_regie(
        &self,
        id: Uuid,
        compte_charge_numero: String,
    ) -> Result<DepenseRegieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/regies/depenses/{id}/valider"),
            Some(corps(&ValiderDepenseBody {
                compte_charge_numero,
            })?),
        )
        .await
    }

    /// `POST /comptabilite/regies/depenses/{id}/{refuser|regulariser|annuler}` (motif obligatoire).
    pub async fn cg_decision_depense_regie(
        &self,
        id: Uuid,
        action: &str,
        motif: String,
    ) -> Result<DepenseRegieDto, ApiError> {
        let chemin = match action {
            "refuser" => "refuser",
            "regulariser" => "regulariser",
            _ => "annuler",
        };
        self.appel(
            Methode::Post,
            &format!("/comptabilite/regies/depenses/{id}/{chemin}"),
            Some(corps(&MotifBody { motif })?),
        )
        .await
    }

    /// `POST /comptabilite/regies/relances`.
    pub async fn cg_relancer_regies(&self) -> Result<RelancesRegieDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/regies/relances", None)
            .await
    }
}
