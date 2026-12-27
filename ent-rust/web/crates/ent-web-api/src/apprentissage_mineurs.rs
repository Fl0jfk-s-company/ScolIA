//! Apprentissage, lot PBA10 (mineurs en travaux réglementés et référents) : `/apprentissage/*` d'`ent-api`. Le serveur juge les
//! droits (`apprentissage.derogations`) et les règles. Aucune donnée médicale : un avis d'aptitude n'est qu'une date.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AptitudeJeune {
    pub id: Uuid,
    pub derogation_id: Uuid,
    pub avis_le: NaiveDate,
    pub valide_jusqu_au: NaiveDate,
    pub formation_securite_le: Option<NaiveDate>,
    pub encadrant_personne_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConformiteAtelier {
    pub mineur: bool,
    pub conforme: bool,
    pub manques: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AtelierReglementeApi {
    pub id: Uuid,
    pub derogation_id: Uuid,
    pub lieu_libelle: String,
    pub groupe_id: Option<Uuid>,
    pub activite_id: Option<Uuid>,
    pub libelle: String,
}

/// Groupe ou activité qu'on peut déclarer (`nature` : `groupe` ou `activite`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CibleAtelierApi {
    pub nature: String,
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InscritAtelierApi {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub mineur: bool,
    pub manques: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PersonneInterneApi {
    pub personne_id: Uuid,
    pub nom: String,
}

fn encoder(v: &str) -> String {
    let mut s = String::with_capacity(v.len());
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

impl ApiClient {
    pub async fn apprentissage_designer_referent(
        &self,
        nature: &str,
        personne: Uuid,
        du: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "nature": nature, "personne_id": personne, "du": du });
        self.appel(Methode::Post, "/apprentissage/referents", Some(corps))
            .await
    }

    pub async fn apprentissage_aptitudes(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<AptitudeJeune>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/eleves/{eleve}/aptitudes"),
            None,
        )
        .await
    }

    pub async fn apprentissage_formation_securite(
        &self,
        aptitude: Uuid,
        le: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/aptitudes/{aptitude}/formation"),
            Some(serde_json::json!({ "le": le })),
        )
        .await
    }

    pub async fn apprentissage_designer_encadrant(
        &self,
        aptitude: Uuid,
        personne: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/aptitudes/{aptitude}/encadrant"),
            Some(serde_json::json!({ "personne_id": personne })),
        )
        .await
    }

    pub async fn apprentissage_conformite(
        &self,
        eleve: Uuid,
        derogation: Uuid,
        jour: NaiveDate,
    ) -> Result<ConformiteAtelier, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/atelier/conformite?eleve={eleve}&derogation={derogation}&jour={jour}"),
            None,
        )
        .await
    }

    pub async fn apprentissage_ateliers(&self) -> Result<Vec<AtelierReglementeApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/ateliers", None)
            .await
    }

    pub async fn apprentissage_cibles_atelier(&self) -> Result<Vec<CibleAtelierApi>, ApiError> {
        self.appel(Methode::Get, "/apprentissage/ateliers/cibles", None)
            .await
    }

    pub async fn apprentissage_declarer_atelier(
        &self,
        derogation: Uuid,
        groupe: Option<Uuid>,
        activite: Option<Uuid>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "derogation_id": derogation, "groupe_id": groupe, "activite_id": activite });
        self.appel(Methode::Post, "/apprentissage/ateliers", Some(corps))
            .await
    }

    pub async fn apprentissage_retirer_atelier(&self, atelier: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/apprentissage/ateliers/{atelier}/retirer"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn apprentissage_inscrits_atelier(
        &self,
        atelier: Uuid,
    ) -> Result<Vec<InscritAtelierApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/ateliers/{atelier}/inscrits"),
            None,
        )
        .await
    }

    pub async fn apprentissage_personnes_internes(
        &self,
        q: &str,
    ) -> Result<Vec<PersonneInterneApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/apprentissage/personnes-internes?q={}", encoder(q)),
            None,
        )
        .await
    }
}
