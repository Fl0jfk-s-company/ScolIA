//! Espaces de cours, de groupe, de classe, d'équipe et de projet (`/espaces/{id}/cours/…`, socle 32) : ouverture aux
//! élèves, membres, groupes, reconduction. Le serveur reste seul juge des droits.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct AncrePossible {
    /// `service` ou `instance`.
    pub genre: String,
    pub cible: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct MembreEffectif {
    pub personne_id: Uuid,
    pub nom_affiche: String,
    pub role: String,
    pub est_eleve: bool,
    /// `calcule` ou `ajoute` ; servi aux seuls animateurs.
    pub origine: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct LigneMembre {
    pub le: DateTime<Utc>,
    pub action: String,
    pub detail: Option<String>,
}

impl ApiClient {
    /// Ouvre l'espace aux élèves ; renvoie la date d'ouverture retenue.
    pub async fn espace_cours_ouvrir(
        &self,
        espace: Uuid,
        date: Option<NaiveDate>,
    ) -> Result<NaiveDate, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/ouvrir"),
            Some(json!({ "date": date })),
        )
        .await
    }

    pub async fn espace_cours_archiver(&self, espace: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/archiver"),
            None,
        )
        .await
    }

    pub async fn espace_cours_rouvrir(&self, espace: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/rouvrir"),
            None,
        )
        .await
    }

    pub async fn espace_cours_membres(
        &self,
        espace: Uuid,
    ) -> Result<Vec<MembreEffectif>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/espaces/{espace}/cours/membres"),
            None,
        )
        .await
    }

    pub async fn espace_cours_historique(
        &self,
        espace: Uuid,
    ) -> Result<Vec<LigneMembre>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/espaces/{espace}/cours/membres/historique"),
            None,
        )
        .await
    }

    pub async fn espace_cours_ajouter(
        &self,
        espace: Uuid,
        personne: Uuid,
        role: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/membres"),
            Some(json!({ "personne_id": personne, "role": role })),
        )
        .await
    }

    /// `motif` : code court en minuscules.
    pub async fn espace_cours_retirer(
        &self,
        espace: Uuid,
        personne: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/espaces/{espace}/cours/membres/{personne}?motif={motif}"),
            None,
        )
        .await
    }

    pub async fn espace_cours_role(
        &self,
        espace: Uuid,
        personne: Uuid,
        role: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/membres/{personne}/role"),
            Some(json!({ "role": role })),
        )
        .await
    }

    pub async fn espace_cours_transferer(
        &self,
        espace: Uuid,
        personne: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/transfert"),
            Some(json!({ "personne_id": personne })),
        )
        .await
    }

    pub async fn espace_cours_arrivants(
        &self,
        espace: Uuid,
        depuis_arrivee: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/arrivants"),
            Some(json!({ "depuis_arrivee": depuis_arrivee })),
        )
        .await
    }

    /// Recopie la structure d'un ancien espace dans `espace` ; renvoie le nombre d'éléments repris.
    pub async fn espace_cours_reconduire(
        &self,
        espace: Uuid,
        source: Uuid,
    ) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/cours/reconduire"),
            Some(json!({ "source_id": source })),
        )
        .await
    }

    pub async fn espace_groupes_apercu(
        &self,
        espace: Uuid,
        nombre: usize,
        aleatoire: Option<u64>,
    ) -> Result<Vec<Vec<MembreEffectif>>, ApiError> {
        let mode = match aleatoire {
            Some(graine) => json!({ "aleatoire": { "graine": graine } }),
            None => json!("alphabetique"),
        };
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/groupes/apercu"),
            Some(json!({ "nombre": nombre, "mode": mode })),
        )
        .await
    }

    pub async fn espace_groupes_creer(
        &self,
        espace: Uuid,
        groupes: Vec<(String, Vec<Uuid>)>,
    ) -> Result<Vec<Uuid>, ApiError> {
        let corps: Vec<_> = groupes
            .into_iter()
            .map(|(libelle, eleves)| json!({ "libelle": libelle, "eleves": eleves }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("/espaces/{espace}/groupes"),
            Some(json!(corps)),
        )
        .await
    }

    /// Crée l'espace d'une classe (`genre` = `classe`) ou d'une équipe (`equipe`).
    pub async fn espace_ancre_creer(&self, genre: &str, id: Uuid) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/espaces/ancres",
            Some(json!({ "type": genre, "id": id })),
        )
        .await
    }

    /// Services et instances pour lesquels je peux créer un espace.
    pub async fn espaces_ancres(&self) -> Result<Vec<AncrePossible>, ApiError> {
        self.appel(Methode::Get, "/espaces/ancres", None).await
    }

    /// Crée l'espace d'un service (`famille`) ou d'une instance (identifiant).
    pub async fn espace_ancre_possible_creer(&self, a: &AncrePossible) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/espaces/ancres",
            Some(json!({ "type": a.genre, "id": a.cible })),
        )
        .await
    }

    pub async fn espace_projet_creer(&self, libelle: &str) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/espaces/projets",
            Some(json!({ "libelle": libelle })),
        )
        .await
    }

    /// `regle` : `aucune`, `lecture_seule_eleves`, `depot_sans_lecture` ou `animateurs_seuls`.
    pub async fn espace_dossier_regle(&self, dossier: Uuid, regle: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/espaces/dossiers/{dossier}/regle"),
            Some(json!({ "regle": regle })),
        )
        .await
    }
}
