//! Casier et distributions (`/casier/…`, socle 32 ET7) : remettre un document à des élèves, suivre l'ouverture, retirer ;
//! côté élève et famille, lire ce qu'on a reçu.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Lien, Methode};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct EleveCasier {
    pub eleve_id: Uuid,
    pub nom_affiche: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct SuiviRemise {
    pub remise_id: Uuid,
    pub nom_affiche: String,
    pub ouvert_le: Option<DateTime<Utc>>,
    pub retire: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct EnvoiCasier {
    pub id: Uuid,
    pub nom: String,
    pub consigne: Option<String>,
    pub a_montrer_famille: bool,
    pub disponible_le: NaiveDate,
    pub destinataires: Vec<SuiviRemise>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct RemiseRecue {
    pub remise_id: Uuid,
    pub nom: String,
    pub consigne: Option<String>,
    pub de_nom: String,
    pub recu_le: NaiveDate,
    pub ouvert: bool,
    pub retire: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ReglageBureautique {
    /// `eteinte` ou `simulee`.
    pub conversion: String,
    pub peut_regler: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct ResultatConversion {
    pub message: String,
}

fn enfant_q(enfant: Option<Uuid>) -> String {
    enfant.map(|e| format!("?enfant={e}")).unwrap_or_default()
}

impl ApiClient {
    pub async fn bureautique_reglage(&self) -> Result<ReglageBureautique, ApiError> {
        self.appel(Methode::Get, "/bureautique/reglage", None).await
    }

    pub async fn bureautique_regler(&self, simulee: bool) -> Result<(), ApiError> {
        let mode = if simulee { "simulee" } else { "eteinte" };
        self.appel(
            Methode::Put,
            "/bureautique/reglage",
            Some(json!({ "conversion": mode })),
        )
        .await
    }

    pub async fn bureautique_convertir(
        &self,
        element: Uuid,
    ) -> Result<ResultatConversion, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/elements/{element}/conversion"),
            None,
        )
        .await
    }

    pub async fn casier_eleves(&self, espace: Uuid) -> Result<Vec<EleveCasier>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/espaces/{espace}/casier/eleves"),
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn casier_remettre(
        &self,
        element: Uuid,
        espace: Uuid,
        eleves: Vec<Uuid>,
        consigne: &str,
        famille: bool,
        disponible_le: Option<NaiveDate>,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/casier/remises",
            Some(json!({
                "element_id": element,
                "espace_id": espace,
                "eleves": eleves,
                "consigne": consigne,
                "a_montrer_famille": famille,
                "disponible_le": disponible_le,
            })),
        )
        .await
    }

    pub async fn casier_envois(&self) -> Result<Vec<EnvoiCasier>, ApiError> {
        self.appel(Methode::Get, "/casier/remises", None).await
    }

    /// Retire une remise, ou toute la distribution quand `remise` est absente.
    pub async fn casier_retirer(
        &self,
        distribution: Uuid,
        remise: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/casier/remises/{distribution}/retirer"),
            Some(json!({ "remise_id": remise })),
        )
        .await
    }

    pub async fn casier_relancer(&self, distribution: Uuid) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/casier/remises/{distribution}/relancer"),
            None,
        )
        .await
    }

    /// Mon casier (élève), ou celui d'un enfant pour ce qui a été montré à la famille.
    pub async fn casier_recu(&self, enfant: Option<Uuid>) -> Result<Vec<RemiseRecue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/casier/recu{}", enfant_q(enfant)),
            None,
        )
        .await
    }

    pub async fn casier_lien(&self, remise: Uuid, enfant: Option<Uuid>) -> Result<Lien, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/casier/recu/{remise}/lien{}", enfant_q(enfant)),
            None,
        )
        .await
    }
}
