//! Sites, bâtiments et salles de l'établissement (socle 5, lot S2) : routes `/structure/sites`, `/structure/batiments`
//! et `/structure/salles*` d'`ent-api`, inchangées. Les droits (`referentiel.lire`, `referentiel.gerer`) sont décidés
//! par le serveur ; les types sont ceux d'`ent-types::structure`.

use chrono::NaiveDate;
use ent_types::structure::{
    BatimentDto, LieuDto, LieuSaisieDto, RapportImportSallesDto, SalleDetailDto, SalleSaisieDto,
    SiteDetailDto, SiteModifDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /structure/sites` : sites avec le nombre de salles ouvertes.
    pub async fn structure_sites(&self) -> Result<Vec<SiteDetailDto>, ApiError> {
        self.appel(Methode::Get, "/structure/sites", None).await
    }

    /// `PUT /structure/sites/{id}` : un champ absent est conservé, une chaîne vide efface.
    pub async fn structure_modifier_site(
        &self,
        id: Uuid,
        modif: &SiteModifDto,
    ) -> Result<SiteDetailDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/sites/{id}"),
            Some(corps(modif)?),
        )
        .await
    }

    /// `POST /structure/sites/{id}/fermer` : refusée (409) tant qu'une salle du site est ouverte.
    pub async fn structure_fermer_site(
        &self,
        id: Uuid,
        ferme_le: NaiveDate,
    ) -> Result<SiteDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/sites/{id}/fermer"),
            Some(json!({ "ferme_le": ferme_le })),
        )
        .await
    }

    /// `POST /structure/sites/{id}/rouvrir`.
    pub async fn structure_rouvrir_site(&self, id: Uuid) -> Result<SiteDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/sites/{id}/rouvrir"),
            None,
        )
        .await
    }

    /// `GET /structure/batiments` : tous les bâtiments, ou ceux d'un site.
    pub async fn structure_batiments(
        &self,
        site: Option<Uuid>,
    ) -> Result<Vec<BatimentDto>, ApiError> {
        let chemin = match site {
            Some(s) => format!("/structure/batiments?site_id={s}"),
            None => "/structure/batiments".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /structure/batiments` (201) : le code est mis en majuscules par le serveur.
    pub async fn structure_creer_batiment(
        &self,
        site: Uuid,
        code: &str,
        libelle: &str,
    ) -> Result<BatimentDto, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/batiments",
            Some(json!({ "site_id": site, "code": code, "libelle": libelle })),
        )
        .await
    }

    /// `POST /structure/batiments/{id}/fermer`.
    pub async fn structure_fermer_batiment(
        &self,
        id: Uuid,
        ferme_le: NaiveDate,
    ) -> Result<BatimentDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/batiments/{id}/fermer"),
            Some(json!({ "ferme_le": ferme_le })),
        )
        .await
    }

    /// `GET /structure/salles` : salles d'un site ou de tout l'établissement, avec ou sans les salles fermées.
    pub async fn structure_salles(
        &self,
        site: Option<Uuid>,
        inclure_fermees: bool,
    ) -> Result<Vec<SalleDetailDto>, ApiError> {
        let mut params = Vec::new();
        if let Some(s) = site {
            params.push(format!("site_id={s}"));
        }
        if inclure_fermees {
            params.push("inclure_fermees=true".to_string());
        }
        let chemin = if params.is_empty() {
            "/structure/salles".to_string()
        } else {
            format!("/structure/salles?{}", params.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /structure/salles` (201).
    pub async fn structure_creer_salle(
        &self,
        salle: &SalleSaisieDto,
    ) -> Result<SalleDetailDto, ApiError> {
        self.appel(Methode::Post, "/structure/salles", Some(corps(salle)?))
            .await
    }

    /// `PUT /structure/salles/{id}` : remplace la salle (tous les champs sont envoyés).
    pub async fn structure_modifier_salle(
        &self,
        id: Uuid,
        salle: &SalleSaisieDto,
    ) -> Result<SalleDetailDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/salles/{id}"),
            Some(corps(salle)?),
        )
        .await
    }

    /// `POST /structure/salles/{id}/fermer` : refusée (409) tant qu'un créneau d'emploi du temps l'utilise.
    pub async fn structure_fermer_salle(
        &self,
        id: Uuid,
        ferme_le: NaiveDate,
    ) -> Result<SalleDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/salles/{id}/fermer"),
            Some(json!({ "ferme_le": ferme_le })),
        )
        .await
    }

    /// `GET /structure/lieux` : les lieux extérieurs, fermés compris.
    pub async fn structure_lieux_exterieurs(&self) -> Result<Vec<LieuDto>, ApiError> {
        self.appel(Methode::Get, "/structure/lieux", None).await
    }

    /// `POST /structure/lieux`, ou `PUT /structure/lieux/{id}` si le lieu existe.
    pub async fn structure_enregistrer_lieu(
        &self,
        id: Option<Uuid>,
        saisie: &LieuSaisieDto,
    ) -> Result<LieuDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        match id {
            None => {
                self.appel(Methode::Post, "/structure/lieux", Some(corps))
                    .await
            }
            Some(id) => {
                self.appel(Methode::Put, &format!("/structure/lieux/{id}"), Some(corps))
                    .await
            }
        }
    }

    /// `POST /structure/lieux/{id}/fermer`.
    pub async fn structure_fermer_lieu(
        &self,
        id: Uuid,
        ferme_le: NaiveDate,
    ) -> Result<LieuDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/lieux/{id}/fermer"),
            Some(json!({ "ferme_le": ferme_le })),
        )
        .await
    }

    /// `POST /structure/salles/import` : `apercu = true` joue l'import puis l'annule (rien n'est écrit).
    pub async fn structure_importer_salles(
        &self,
        csv: &str,
        apercu: bool,
    ) -> Result<RapportImportSallesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/salles/import",
            Some(json!({ "csv": csv, "apercu": apercu })),
        )
        .await
    }
}

/// Une ligne du journal des changements de structure.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct JournalStructureLigne {
    pub action: String,
    pub le: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub libelle: Option<String>,
    #[serde(default)]
    pub par_nom: Option<String>,
}

impl crate::ApiClient {
    /// `GET /structure/journal?objet=` : les derniers changements d'une famille d'objets.
    pub async fn journal_structure(
        &self,
        objet: &str,
    ) -> Result<Vec<JournalStructureLigne>, crate::ApiError> {
        self.appel(
            crate::Methode::Get,
            &format!("/structure/journal?objet={objet}&limite=50"),
            None,
        )
        .await
    }
}
