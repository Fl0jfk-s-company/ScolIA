//! PAI (socle 34, lot S3) : routes `/sante/pai-v2…` d'`ent-api`. Qui lit quoi (cercle de soins, direction,
//! titulaires, élève) et les conditions de signature sont jugés par le serveur ; les types du serveur vivent dans
//! `ent-db`, on en lit ici la forme JSON.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LignePai {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub version_en_vigueur: Option<i32>,
    pub version_a_signer: Option<i32>,
    pub echeance: Option<NaiveDate>,
    pub couvert_jusqu: Option<NaiveDate>,
    pub oppositions_ouvertes: i64,
    pub a_regulariser: bool,
    #[serde(default)]
    pub soins_suspendus: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConsignePai {
    pub code: String,
    pub libelle: String,
    pub audiences: Vec<String>,
    #[serde(default)]
    pub suspendue: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SignaturePaiV2 {
    pub partie: String,
    pub mode: String,
    pub signe_le: DateTime<Utc>,
    pub signataire_nom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VersionPai {
    pub version: i32,
    /// `a_signer`, `en_vigueur`, `remplacee`, `abandonnee`.
    pub statut: String,
    pub sorties: String,
    pub ordonnance_requise: bool,
    pub medecin_externe: bool,
    pub consignes: Vec<ConsignePai>,
    pub empreinte: String,
    pub signatures: Vec<SignaturePaiV2>,
    pub manquantes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct OppositionPai {
    pub id: Uuid,
    pub version: i32,
    pub recue_le: NaiveDate,
    pub consignes_contestees: Vec<String>,
    pub decision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ReconductionPai {
    pub motif: String,
    pub jusqu_au: NaiveDate,
    pub revue: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PaiDetail {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub etat: String,
    /// `cercle`, `organisation` (direction), `titulaire`, `eleve`.
    pub lecture: String,
    pub echeance: Option<NaiveDate>,
    pub soins_suspendus: bool,
    pub couvert_jusqu: Option<NaiveDate>,
    pub versions: Vec<VersionPai>,
    pub oppositions: Option<Vec<OppositionPai>>,
    pub reconductions: Option<Vec<ReconductionPai>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PaiAChef {
    pub pai_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub version: i32,
    pub empreinte: String,
}

/// Une ligne du tableau de rentrée (SAN-191) : ce qui reste à faire avant la rentrée.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneRentree {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub a_rediger: bool,
    pub a_signer: bool,
    pub ordonnance_attendue: bool,
    pub a_renouveler: bool,
    pub reconduction_a_revoir: bool,
    pub majeur_a_signer: bool,
    pub trousse_presente: bool,
}

/// Une ligne du relevé (SAN-313) : ce qui est en place pour chaque élève, sans motif.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneReleve {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub consignes_publiees: i64,
    pub trousse_presente: bool,
    pub adultes_formes: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct SerieChef {
    pub pai_id: Uuid,
    pub version: i32,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatSerieChef {
    pub ok: bool,
    pub erreur: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ConsigneSaisie {
    pub code: String,
    pub audiences: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct VersionSaisie {
    pub sorties: String,
    pub ordonnance_requise: bool,
    pub medecin_externe: bool,
    pub consignes: Vec<ConsigneSaisie>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SignatureSaisie {
    pub version: i32,
    pub empreinte: String,
    pub partie: String,
    pub date_document: Option<NaiveDate>,
    pub signataire_nom: Option<String>,
    pub personne_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize)]
pub struct OppositionSaisie {
    pub version: i32,
    pub personne_id: Uuid,
    pub recue_le: NaiveDate,
    pub consignes_contestees: Vec<String>,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn pai_rentree(&self) -> Result<Vec<LigneRentree>, ApiError> {
        self.appel(Methode::Get, "/sante/pai-v2/rentree", None)
            .await
    }

    pub async fn pai_releve(&self) -> Result<Vec<LigneReleve>, ApiError> {
        self.appel(Methode::Get, "/sante/pai-v2/releve", None).await
    }

    pub async fn pai_registre(&self) -> Result<Vec<LignePai>, ApiError> {
        self.appel(Methode::Get, "/sante/pai-v2/registre", None)
            .await
    }

    pub async fn pai_eleve(&self, eleve: Uuid) -> Result<Option<PaiDetail>, ApiError> {
        self.appel(Methode::Get, &format!("/sante/eleves/{eleve}/pai-v2"), None)
            .await
    }

    pub async fn pai_ouvrir(
        &self,
        eleve: Uuid,
        origine: &str,
        echeance: Option<NaiveDate>,
    ) -> Result<PaiDetail, ApiError> {
        let c = serde_json::json!({ "eleve_id": eleve, "origine": origine, "echeance": echeance });
        self.appel(Methode::Post, "/sante/pai-v2", Some(c)).await
    }

    pub async fn pai_version(&self, pai: Uuid, v: &VersionSaisie) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/versions"),
            corps(v)?,
        )
        .await
    }

    pub async fn pai_signer(&self, pai: Uuid, s: &SignatureSaisie) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/signatures"),
            corps(s)?,
        )
        .await
    }

    pub async fn pai_opposer(
        &self,
        pai: Uuid,
        o: &OppositionSaisie,
    ) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/oppositions"),
            corps(o)?,
        )
        .await
    }

    pub async fn pai_decider(
        &self,
        pai: Uuid,
        opposition: Uuid,
        decision: &str,
    ) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/oppositions/{opposition}/decision"),
            Some(serde_json::json!({ "decision": decision })),
        )
        .await
    }

    pub async fn pai_ordonnance(
        &self,
        pai: Uuid,
        recue_le: NaiveDate,
        echeance: NaiveDate,
    ) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/ordonnances"),
            Some(serde_json::json!({ "recue_le": recue_le, "echeance": echeance })),
        )
        .await
    }

    pub async fn pai_retirer(&self, pai: Uuid, motif: &str) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/retrait"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn pai_reconduire(
        &self,
        pai: Uuid,
        jusqu_au: NaiveDate,
        motif: &str,
    ) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/reconduction"),
            Some(serde_json::json!({ "jusqu_au": jusqu_au, "motif": motif })),
        )
        .await
    }

    pub async fn pai_revoir(&self, pai: Uuid) -> Result<PaiDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/pai-v2/{pai}/reconduction/revue"),
            None,
        )
        .await
    }

    pub async fn pai_a_signer_chef(&self) -> Result<Vec<PaiAChef>, ApiError> {
        self.appel(Methode::Get, "/sante/pai-v2/a-signer-chef", None)
            .await
    }

    pub async fn pai_signer_chef(
        &self,
        serie: &[SerieChef],
    ) -> Result<Vec<ResultatSerieChef>, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/pai-v2/signatures-chef",
            corps(&serie)?,
        )
        .await
    }
}
