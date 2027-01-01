//! Relevés bancaires et rapprochement (socle 25, lots P5a et P5b) : routes `/paiements/banque/*` d'`ent-api`. Le serveur
//! décide (droits, certitude du rapprochement, idempotence) ; ce client transporte. Aucun IBAN complet ne revient jamais.

use ent_types::paiements_banque::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/banque/releves`.
    pub async fn releves_bancaires(&self) -> Result<Vec<ReleveDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/banque/releves", None)
            .await
    }

    /// `GET /paiements/banque/profils`.
    pub async fn profils_import(&self) -> Result<Vec<ProfilImportDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/banque/profils", None)
            .await
    }

    /// `POST /paiements/banque/profils` : corps de `ProfilImportBody` (colonnes numérotées à partir de 0).
    pub async fn profil_import_creer(
        &self,
        corps: serde_json::Value,
    ) -> Result<ProfilImportDto, ApiError> {
        self.appel(Methode::Post, "/paiements/banque/profils", Some(corps))
            .await
    }

    /// `POST /paiements/banque/releves` : le contenu du fichier (XML camt ou CSV) en texte.
    /// `compte_confirme` : la personne a vérifié que le compte, encore inconnu, est bien celui de l'établissement.
    pub async fn releve_importer(
        &self,
        format: &str,
        contenu: &str,
        profil_id: Option<Uuid>,
        compte_confirme: bool,
    ) -> Result<ImportReleveDto, ApiError> {
        let c = serde_json::json!({ "format": format, "contenu": contenu, "profil_id": profil_id, "compte_confirme": compte_confirme });
        self.appel(Methode::Post, "/paiements/banque/releves", Some(c))
            .await
    }

    /// `POST /paiements/banque/rapprochement` : rapproche ce qui est certain.
    pub async fn rapprocher(
        &self,
        releve_id: Option<Uuid>,
    ) -> Result<RapprochementResultatDto, ApiError> {
        let c = serde_json::json!({ "releve_id": releve_id });
        self.appel(Methode::Post, "/paiements/banque/rapprochement", Some(c))
            .await
    }

    /// `GET /paiements/banque/exceptions`.
    pub async fn exceptions_bancaires(&self) -> Result<Vec<ExceptionDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/banque/exceptions", None)
            .await
    }

    /// `GET /paiements/banque/etat?mois=AAAA-MM`.
    pub async fn etat_rapprochement(
        &self,
        mois: Option<&str>,
    ) -> Result<EtatRapprochementDto, ApiError> {
        let chemin = match mois {
            Some(m) => format!("/paiements/banque/etat?mois={m}"),
            None => "/paiements/banque/etat".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /paiements/banque/lignes/{id}/affectation` : choix humain pour une ligne de la file.
    pub async fn ligne_affecter(
        &self,
        ligne: Uuid,
        cible: &str,
        objet_id: Option<Uuid>,
        motif: Option<&str>,
    ) -> Result<RapprochementDto, ApiError> {
        let c = serde_json::json!({ "cible": cible, "objet_id": objet_id, "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/paiements/banque/lignes/{ligne}/affectation"),
            Some(c),
        )
        .await
    }

    /// `GET /paiements/banque/releves/{id}/lignes?etat=rapprochees`.
    pub async fn releve_lignes_rapprochees(
        &self,
        releve: Uuid,
    ) -> Result<Vec<LigneReleveDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/banque/releves/{releve}/lignes?etat=rapprochees"),
            None,
        )
        .await
    }

    /// `POST /paiements/banque/rapprochements/{id}/annulation`.
    pub async fn rapprochement_annuler(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<RapprochementDto, ApiError> {
        let c = serde_json::json!({ "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/paiements/banque/rapprochements/{id}/annulation"),
            Some(c),
        )
        .await
    }
}
