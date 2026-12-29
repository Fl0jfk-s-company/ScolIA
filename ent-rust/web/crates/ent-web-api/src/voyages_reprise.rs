//! Lot V0d (socle 42) : reprise des séjours de l'application actuelle. L'export est envoyé tel quel au serveur, qui le
//! valide, rapproche les élèves et décide ; rien n'est contrôlé ici.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RapportSejoursDto {
    pub crees: usize,
    pub mis_a_jour: usize,
    pub intacts_scolia: usize,
    pub participants_rapproches: usize,
    pub participants_a_rapprocher: usize,
    pub refus_des_familles: usize,
    pub accords_a_attester: usize,
    pub ecarts: usize,
    #[serde(default)]
    pub statuts_inconnus: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ControleRepriseDto {
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LigneBasculeDto {
    pub id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub proprietaire: String,
    pub participants_total: i64,
    pub participants_a_rapprocher: i64,
    pub ecarts_non_traites: i64,
    pub pieces_attendues: i32,
    pub pieces_copiees: i32,
    pub controles: Vec<ControleRepriseDto>,
    pub basculable: bool,
    pub sortie_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcartRepriseDto {
    pub id: Uuid,
    pub detail: String,
    pub traite_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ParticipantRepriseDto {
    pub source_id: String,
    pub nom_source: Option<String>,
    pub prenom_source: Option<String>,
    pub classe_source: Option<String>,
}

#[derive(Deserialize)]
struct Basculee {
    sortie_id: Uuid,
}

impl ApiClient {
    pub async fn voyage_reprise_importer(
        &self,
        gel: NaiveDate,
        fin_vol: NaiveDate,
        sejours: serde_json::Value,
    ) -> Result<RapportSejoursDto, ApiError> {
        self.appel(
            Methode::Post,
            "/voyages/reprise/importer",
            Some(serde_json::json!({ "params": { "gel": gel, "fin_vol": fin_vol }, "sejours": sejours })),
        )
        .await
    }

    pub async fn voyage_reprise_tableau(&self) -> Result<Vec<LigneBasculeDto>, ApiError> {
        self.appel(Methode::Get, "/voyages/reprise/tableau", None)
            .await
    }

    pub async fn voyage_reprise_ecarts(&self, id: Uuid) -> Result<Vec<EcartRepriseDto>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/reprise/{id}/ecarts"), None)
            .await
    }

    pub async fn voyage_reprise_a_rapprocher(
        &self,
        id: Uuid,
    ) -> Result<Vec<ParticipantRepriseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/reprise/{id}/a-rapprocher"),
            None,
        )
        .await
    }

    pub async fn voyage_reprise_rapprocher(
        &self,
        id: Uuid,
        participant_source_id: &str,
        eleve_id: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/reprise/{id}/rapprocher"),
            Some(serde_json::json!({ "participant_source_id": participant_source_id, "eleve_id": eleve_id })),
        )
        .await
    }

    pub async fn voyage_reprise_porteur(
        &self,
        id: Uuid,
        personne_id: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/reprise/{id}/porteur"),
            Some(serde_json::json!({ "personne_id": personne_id })),
        )
        .await
    }

    pub async fn voyage_reprise_pieces(&self, id: Uuid, copiees: i32) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/reprise/{id}/pieces"),
            Some(serde_json::json!({ "copiees": copiees })),
        )
        .await
    }

    pub async fn voyage_reprise_ecart_traiter(&self, ecart: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/reprise/ecarts/{ecart}/traiter"),
            None,
        )
        .await
    }

    pub async fn voyage_reprise_deroger(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/reprise/{id}/deroger"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn voyage_reprise_basculer(&self, id: Uuid) -> Result<Uuid, ApiError> {
        let r: Basculee = self
            .appel(
                Methode::Post,
                &format!("/voyages/reprise/{id}/basculer"),
                Some(serde_json::json!({ "confirme": true })),
            )
            .await?;
        Ok(r.sortie_id)
    }

    pub async fn voyage_reprise_retour_arriere(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/reprise/{id}/retour-arriere"),
            None,
        )
        .await
    }
}
