//! Socle 46, lots DEM7 et DEM13 : annuaire des élus, accords, associations, conservation. Lectures typées ; les écritures
//! simples passent par [`ApiClient::post_json`].

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EluAnnuaire {
    pub instance_libelle: String,
    pub college_libelle: Option<String>,
    pub qualite: String,
    pub nom: String,
    pub classe: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RepresentantAsso {
    pub id: Uuid,
    pub nom: String,
    pub qualite: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AssociationPublique {
    pub id: Uuid,
    pub nom: String,
    pub presentation: Option<String>,
    pub contact_public: Option<String>,
    pub representants: Vec<RepresentantAsso>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AnnuaireElus {
    pub elus: Vec<EluAnnuaire>,
    pub associations: Vec<AssociationPublique>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccordAsso {
    pub association_id: Uuid,
    pub nom: String,
    pub accorde: bool,
    pub depuis: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MesAccords {
    pub concerne: bool,
    pub accords: Vec<AccordAsso>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AssociationGeree {
    pub association: AssociationPublique,
    pub consentants: u32,
    pub dernier_export: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ExportAssociation {
    pub nom_fichier: String,
    pub nombre: u32,
    pub csv: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DureeConservation {
    pub categorie: String,
    pub duree_mois: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ElectionAPurger {
    pub election_id: Uuid,
    pub libelle: String,
    pub categorie: String,
    pub date_scrutin: NaiveDate,
    pub purgeable_le: NaiveDate,
    pub electeurs: u32,
    pub emargements: u32,
    pub reclamations: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PurgeElection {
    pub election_id: Uuid,
    pub libelle: String,
    pub le: DateTime<Utc>,
    pub electeurs: u32,
    pub emargements: u32,
    pub reclamations: u32,
    pub duree_mois: i16,
    pub visa_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConservationElections {
    pub durees: Vec<DureeConservation>,
    pub apercu: Vec<ElectionAPurger>,
    pub purges: Vec<PurgeElection>,
}

impl ApiClient {
    pub async fn annuaire_elus(&self) -> Result<AnnuaireElus, ApiError> {
        self.appel(Methode::Get, "/elus/annuaire", None).await
    }

    pub async fn mes_accords_associations(&self) -> Result<MesAccords, ApiError> {
        self.appel(Methode::Get, "/elus/mes-accords", None).await
    }

    pub async fn associations_parents(&self) -> Result<Vec<AssociationGeree>, ApiError> {
        self.appel(Methode::Get, "/elus/associations", None).await
    }

    pub async fn association_exporter(&self, id: Uuid) -> Result<ExportAssociation, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/elus/associations/{id}/export"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn conservation_elections(&self) -> Result<ConservationElections, ApiError> {
        self.appel(Methode::Get, "/elus/conservation", None).await
    }
}
