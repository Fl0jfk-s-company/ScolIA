//! Courriers, convocations et listes : routes `/courriers/…` d'`ent-api`. Les droits sont décidés par le serveur,
//! document par document : la liste renvoyée ne contient que ce que la personne peut produire.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChampCourrier {
    pub cle: String,
    pub libelle: String,
    pub requis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableCourrier {
    pub cle: String,
    pub colonnes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModeleCourrier {
    pub code: String,
    pub titre: String,
    pub domaine: String,
    pub champs: Vec<ChampCourrier>,
    pub tables: Vec<TableCourrier>,
    #[serde(default)]
    pub a_relire: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct CibleCourrier {
    pub eleve_id: Option<Uuid>,
    pub destinataire_id: Option<Uuid>,
    pub agent_id: Option<Uuid>,
    pub classe: Option<String>,
    pub du: Option<chrono::NaiveDate>,
    pub au: Option<chrono::NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DestinataireCourrier {
    pub personne_id: Uuid,
    pub nom: String,
    pub adresse_protegee: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CourrierPrepare {
    pub champs: BTreeMap<String, String>,
    pub tables: BTreeMap<String, Vec<Vec<String>>>,
    pub destinataires: Vec<DestinataireCourrier>,
    pub destinataire: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DemandeCourrier {
    pub cible: CibleCourrier,
    pub champs: BTreeMap<String, String>,
    pub tables: BTreeMap<String, Vec<Vec<String>>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SelectionSerie {
    pub classe: Option<String>,
    pub eleve_ids: Vec<Uuid>,
    pub du: Option<chrono::NaiveDate>,
    pub au: Option<chrono::NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneSerie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub champs: BTreeMap<String, String>,
    pub manquants: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ApercuSerie {
    pub sensible: bool,
    /// Faux : document destiné à une autorité ou à un tiers, à garder en PDF.
    pub deposable: bool,
    pub eleves: Vec<LigneSerie>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CasSerie {
    pub eleve_id: Uuid,
    pub champs: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LotSerie {
    pub du: Option<chrono::NaiveDate>,
    pub au: Option<chrono::NaiveDate>,
    pub champs: BTreeMap<String, String>,
    pub eleves: Vec<CasSerie>,
    pub confirme: bool,
    pub sensible_confirme: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EcarteSerie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FichierSerie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub pdf_base64: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ProduitSerie {
    pub documents: Vec<FichierSerie>,
    pub groupe_base64: Option<String>,
    pub ecartes: Vec<EcarteSerie>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct DepotSerie {
    pub deposes: usize,
    pub deja: usize,
    pub ecartes: Vec<EcarteSerie>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CertificatEmis {
    pub nom: String,
    pub pdf_base64: String,
    /// Faux : aucun destinataire n'a de compte, le certificat est à imprimer ou à envoyer.
    pub depose: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ApercuCourrier {
    pub nom: String,
    pub pdf_base64: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ReglageCourrier {
    pub corps: Option<String>,
    pub ajout: Option<String>,
    #[serde(default)]
    pub texte_fourni: String,
}

impl ApiClient {
    /// `GET /courriers/modeles`.
    pub async fn modeles_courriers(&self) -> Result<Vec<ModeleCourrier>, ApiError> {
        self.appel(Methode::Get, "/courriers/modeles", None).await
    }

    /// `POST /courriers/{code}/preparer` : ce que le serveur sait déjà.
    pub async fn preparer_courrier(
        &self,
        code: &str,
        cible: &CibleCourrier,
    ) -> Result<CourrierPrepare, ApiError> {
        let corps = serde_json::to_value(cible).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/courriers/{code}/preparer"),
            Some(corps),
        )
        .await
    }

    /// `POST /courriers/{code}/apercu` : le PDF, en base64.
    pub async fn produire_courrier(
        &self,
        code: &str,
        d: &DemandeCourrier,
    ) -> Result<ApercuCourrier, ApiError> {
        let corps = serde_json::to_value(d).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/courriers/{code}/apercu"),
            Some(corps),
        )
        .await
    }

    async fn serie<T: serde::de::DeserializeOwned>(
        &self,
        code: &str,
        action: &str,
        d: &impl Serialize,
    ) -> Result<T, ApiError> {
        let corps = serde_json::to_value(d).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/courriers/{code}/serie/{action}"),
            Some(corps),
        )
        .await
    }

    /// `POST /courriers/{code}/serie/preparer` : les élèves de la classe ou de la liste, pré-remplis.
    pub async fn preparer_serie(
        &self,
        code: &str,
        s: &SelectionSerie,
    ) -> Result<ApercuSerie, ApiError> {
        self.serie(code, "preparer", s).await
    }

    /// `POST /courriers/{code}/serie/pdf` : un PDF par élève et un PDF groupé.
    pub async fn produire_serie(&self, code: &str, l: &LotSerie) -> Result<ProduitSerie, ApiError> {
        self.serie(code, "pdf", l).await
    }

    /// `POST /courriers/{code}/serie/deposer` : dans l'espace des familles, après confirmation.
    pub async fn deposer_serie(&self, code: &str, l: &LotSerie) -> Result<DepotSerie, ApiError> {
        self.serie(code, "deposer", l).await
    }

    /// `POST /documents/certificats-radiation/{eleve_id}` : élève parti.
    pub async fn certificat_radiation(&self, eleve_id: Uuid) -> Result<CertificatEmis, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/documents/certificats-radiation/{eleve_id}"),
            None,
        )
        .await
    }

    /// `POST /documents/certificats-scolarite/{eleve_id}` : émet le certificat du jour et le rend en PDF.
    pub async fn certificat_scolarite(&self, eleve_id: Uuid) -> Result<CertificatEmis, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/documents/certificats-scolarite/{eleve_id}"),
            None,
        )
        .await
    }

    /// `GET /courriers/{code}/reglage`.
    pub async fn reglage_courrier(&self, code: &str) -> Result<ReglageCourrier, ApiError> {
        self.appel(Methode::Get, &format!("/courriers/{code}/reglage"), None)
            .await
    }

    /// `PUT /courriers/{code}/reglage` : texte propre à l'établissement (vide : texte fourni).
    pub async fn regler_courrier(
        &self,
        code: &str,
        corps: Option<&str>,
        ajout: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel::<Option<serde_json::Value>>(
            Methode::Put,
            &format!("/courriers/{code}/reglage"),
            Some(json!({ "corps": corps, "ajout": ajout })),
        )
        .await
        .map(|_| ())
    }
}
