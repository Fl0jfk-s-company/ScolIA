//! Compléments de la messagerie (socle 16) : charte, écriture discrète, mot de la famille, carte « document »,
//! droits et conservation, résumé de boîte et analyse. Les droits sont décidés par le serveur.

use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Charte {
    pub version: i32,
    pub texte: String,
    pub acceptee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BoiteDiscrete {
    pub boite_id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub message_accueil: Option<String>,
    #[serde(default)]
    pub delai_vise_jours: i16,
    #[serde(default)]
    pub bandeau_urgence: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilOuvertDiscret {
    pub fil_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CarteDocumentVue {
    pub id: Uuid,
    pub message_id: Uuid,
    pub lisible: bool,
    #[serde(default)]
    pub titre: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResumeBoiteVue {
    pub total: usize,
    pub nouveaux: usize,
    pub urgents: usize,
    pub en_retard: usize,
    pub sans_prise: usize,
    #[serde(default)]
    pub prioritaires: Vec<(Uuid, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AnalyseFilVue {
    pub injection_probable: bool,
    pub urgence: bool,
    #[serde(default)]
    pub boite_suggeree: Option<String>,
    pub justificatif_absence_probable: bool,
    #[serde(default)]
    pub carte_proposee: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanDestructionVue {
    pub detruits: i64,
    pub preserves: i64,
    pub echecs_pieces: i64,
}

#[derive(Deserialize)]
struct Clos {
    clos: u64,
}

impl ApiClient {
    pub async fn charte_messagerie(&self) -> Result<Charte, ApiError> {
        self.appel(Methode::Get, "/messagerie/charte", None).await
    }

    pub async fn accepter_charte_messagerie(&self, version: i32) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/messagerie/charte/accepter",
            Some(serde_json::json!({ "version": version })),
        )
        .await
        .map(|_| ())
    }

    pub async fn publier_charte_messagerie(&self, texte: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/messagerie/charte",
            Some(serde_json::json!({ "texte": texte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn boites_discretes(&self) -> Result<Vec<BoiteDiscrete>, ApiError> {
        self.appel(Methode::Get, "/messagerie/discret/boites", None)
            .await
    }

    pub async fn ecrire_discretement(
        &self,
        boite_id: Uuid,
        message: &str,
    ) -> Result<FilOuvertDiscret, ApiError> {
        self.appel(
            Methode::Post,
            "/messagerie/discret",
            Some(serde_json::json!({ "boite_id": boite_id, "message": message })),
        )
        .await
    }

    /// `POST /messages/mots/famille` (MSG-121).
    pub async fn ecrire_mot_famille(
        &self,
        eleve_id: Uuid,
        objet: &str,
        corps: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/messages/mots/famille",
            Some(serde_json::json!({ "eleve_id": eleve_id, "objet": objet, "corps": corps })),
        )
        .await
        .map(|_| ())
    }

    pub async fn cartes_document_du_fil(
        &self,
        fil_id: Uuid,
    ) -> Result<Vec<CarteDocumentVue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messages/fils/{fil_id}/cartes"),
            None,
        )
        .await
    }

    pub async fn joindre_carte_document(
        &self,
        message_id: Uuid,
        document_id: Uuid,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messages/{message_id}/cartes/document"),
            Some(serde_json::json!({ "document_id": document_id })),
        )
        .await
        .map(|_| ())
    }

    pub async fn resume_boite(&self, boite: Uuid) -> Result<ResumeBoiteVue, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/boites/{boite}/resume"),
            None,
        )
        .await
    }

    pub async fn analyse_fil(&self, fil_id: Uuid) -> Result<AnalyseFilVue, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/fils/{fil_id}/analyse"),
            None,
        )
        .await
    }

    pub async fn exporter_echanges_personne(
        &self,
        courriel: &str,
        motif: &str,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            "/messagerie/droits/exporter",
            Some(serde_json::json!({ "courriel": courriel, "motif": motif })),
        )
        .await
    }

    pub async fn rectifier_message(&self, message_id: Uuid, texte: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/messages/{message_id}/rectification"),
            Some(serde_json::json!({ "texte": texte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn effacer_message(&self, message_id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/messages/{message_id}/effacement"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
        .map(|_| ())
    }

    pub async fn executer_elimination(
        &self,
        lot_id: Uuid,
    ) -> Result<BilanDestructionVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/elimination/lots/{lot_id}/executer"),
            None,
        )
        .await
    }

    pub async fn clore_fils_des_eleves_partis(&self) -> Result<u64, ApiError> {
        self.appel::<Clos>(Methode::Post, "/messagerie/clore-sortis", None)
            .await
            .map(|c| c.clos)
    }
}
