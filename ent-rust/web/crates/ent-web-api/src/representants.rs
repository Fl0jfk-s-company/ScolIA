//! Socle 46, lots DEM7 et DEM11 : boîte des représentants des parents et vote de séance. Les écritures passent par
//! [`ApiClient::post_json`].

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DestinationRep {
    pub classe_id: Option<Uuid>,
    pub libelle: String,
    pub representants: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageRep {
    pub auteur: String,
    pub de_moi: bool,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilRep {
    pub id: Uuid,
    pub sujet: String,
    pub destinataire: String,
    pub recu: bool,
    pub messages: Vec<MessageRep>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PublicationRep {
    pub id: Uuid,
    pub destinataire: String,
    pub auteur: String,
    pub titre: String,
    pub texte: String,
    pub publie_le: DateTime<Utc>,
    pub de_moi: bool,
    pub retirable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EspaceRepresentants {
    pub destinations: Vec<DestinationRep>,
    pub mes_representations: Vec<DestinationRep>,
    pub fils: Vec<FilRep>,
    pub publications: Vec<PublicationRep>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DesignationRep {
    pub id: Uuid,
    pub classe: String,
    pub nom: String,
    pub du: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ScrutinSeance {
    pub id: Uuid,
    pub point_id: Uuid,
    pub intitule: String,
    pub instance_libelle: String,
    pub secret: bool,
    pub votants: u32,
    pub attendus: u32,
    pub mes_voix: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VoteSeanceEtat {
    pub actif: bool,
    pub scrutins: Vec<ScrutinSeance>,
}

impl ApiClient {
    pub async fn representants_espace(&self) -> Result<EspaceRepresentants, ApiError> {
        self.appel(Methode::Get, "/representants", None).await
    }

    pub async fn representants_designations(&self) -> Result<Vec<DesignationRep>, ApiError> {
        self.appel(Methode::Get, "/representants/designations", None)
            .await
    }

    pub async fn mes_votes_seance(&self) -> Result<VoteSeanceEtat, ApiError> {
        self.appel(Methode::Get, "/vote-seance/mes-votes", None)
            .await
    }

    pub async fn vote_seance_suivi(&self, seance: Uuid) -> Result<VoteSeanceEtat, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vote-seance/seances/{seance}"),
            None,
        )
        .await
    }
}
