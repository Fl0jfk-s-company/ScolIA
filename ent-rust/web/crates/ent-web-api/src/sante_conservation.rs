//! Conservation, destruction et dossier de liaison des données de santé (socle 34, lot S9) : routes
//! `/sante/conservation/…` et `/sante/liaison/…`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DureeConservation {
    pub categorie: String,
    pub libelle: String,
    pub depart: String,
    pub mois: Option<i32>,
    pub defaut: Option<i32>,
    /// Présent quand l'établissement a enregistré sa durée.
    #[serde(default)]
    pub fixee_le: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneEchue {
    pub categorie: String,
    pub libelle: String,
    pub eleve_id: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
    pub nb: i64,
    pub reference_max: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DonneesEchues {
    pub lignes: Vec<LigneEchue>,
    pub autres: usize,
    pub objets_en_attente: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LigneADetruire {
    pub categorie: String,
    pub eleve_id: Option<Uuid>,
    pub nb: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ResultatDestruction {
    pub lignes: usize,
    pub enregistrements: i64,
    pub objets_en_attente: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Destruction {
    pub categorie: String,
    pub nb_lignes: i32,
    pub duree_mois: i32,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct GelDossier {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TitulaireAccord {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LiaisonFaite {
    pub accord_le: NaiveDate,
    pub destinataire: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AccordsLiaison {
    pub majeur: bool,
    pub titulaires: Vec<TitulaireAccord>,
    pub historique: Vec<LiaisonFaite>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DemandeLiaison {
    pub accord_de: String,
    pub personne_id: Option<Uuid>,
    pub accord_le: Option<NaiveDate>,
    pub destinataire: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LiaisonPai {
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub sorties: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LiaisonConsigne {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LiaisonVaccination {
    pub statut: String,
    pub echeance: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LiaisonInaptitude {
    pub nature: String,
    pub incapacites: Vec<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DossierLiaison {
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub prepare_le: NaiveDate,
    pub pai: Vec<LiaisonPai>,
    pub consignes: Vec<LiaisonConsigne>,
    pub vaccination: Option<LiaisonVaccination>,
    pub inaptitudes: Vec<LiaisonInaptitude>,
}

fn corps<T: Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|x| ApiError::Decodage(x.to_string()))
}

impl ApiClient {
    pub async fn sante_durees(&self) -> Result<Vec<DureeConservation>, ApiError> {
        self.appel(Methode::Get, "/sante/conservation/durees", None)
            .await
    }

    pub async fn sante_duree_fixer(
        &self,
        categorie: &str,
        mois: Option<i32>,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/sante/conservation/durees",
            Some(serde_json::json!({ "categorie": categorie, "mois": mois })),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_echus(&self) -> Result<DonneesEchues, ApiError> {
        self.appel(Methode::Get, "/sante/conservation/echus", None)
            .await
    }

    pub async fn sante_detruire(
        &self,
        confirmation: &str,
        lignes: &[LigneADetruire],
    ) -> Result<ResultatDestruction, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/conservation/destructions",
            Some(serde_json::json!({ "confirmation": confirmation, "lignes": lignes })),
        )
        .await
    }

    pub async fn sante_destructions(&self) -> Result<Vec<Destruction>, ApiError> {
        self.appel(Methode::Get, "/sante/conservation/destructions", None)
            .await
    }

    pub async fn sante_effacer_pieces(&self) -> Result<i64, ApiError> {
        self.appel(Methode::Post, "/sante/conservation/objets", None)
            .await
    }

    pub async fn sante_gels(&self) -> Result<Vec<GelDossier>, ApiError> {
        self.appel(Methode::Get, "/sante/conservation/gels", None)
            .await
    }

    pub async fn sante_geler(&self, eleve: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/sante/conservation/gels",
            Some(serde_json::json!({ "eleve_id": eleve, "motif": motif })),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_degeler(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/conservation/gels/{id}/levee"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_liaison_accords(&self, eleve: Uuid) -> Result<AccordsLiaison, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/sante/liaison/eleves/{eleve}"),
            None,
        )
        .await
    }

    pub async fn sante_liaison_preparer(
        &self,
        eleve: Uuid,
        d: &DemandeLiaison,
    ) -> Result<DossierLiaison, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/liaison/eleves/{eleve}"),
            Some(corps(d)?),
        )
        .await
    }
}
