//! Pré-contrôle avant le LSU (socle 22, C8a) et éléments du programme travaillés (C3b).

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct EleveSansIne {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ManqueMatiere {
    pub matiere_id: Uuid,
    pub matiere_libelle: String,
    pub syntheses_manquantes: i64,
    pub elements_travailles_absents: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PreControle {
    pub effectif: i64,
    pub mode: String,
    pub sans_ine: Vec<EleveSansIne>,
    pub matieres: Vec<ManqueMatiere>,
    pub projets_sans_eleves: Vec<String>,
    pub peut_completer: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TexteTravaille {
    pub matiere_id: Uuid,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElementsTravailles {
    pub classe_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub texte: String,
    pub version_attendue: Option<i32>,
}

impl ApiClient {
    pub async fn cmp_pre_controle(
        &self,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<PreControle, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/pre-controle?classe_id={classe}&periode_id={periode}"),
            None,
        )
        .await
    }

    pub async fn cmp_relancer(&self, classe: Uuid, periode: Uuid) -> Result<u32, ApiError> {
        let corps = serde_json::json!({ "classe_id": classe, "periode_id": periode });
        let r: serde_json::Value = self
            .appel(
                Methode::Post,
                "/competences/pre-controle/relance",
                Some(corps),
            )
            .await?;
        Ok(r.get("personnes")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32)
    }

    /// Éléments travaillés d'une classe (CMP-144 : reprise d'un autre groupe).
    pub async fn cmp_elements_de_classe(
        &self,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<Vec<TexteTravaille>, ApiError> {
        let chemin =
            format!("/competences/classes/{classe}/elements-travailles?periode_id={periode}");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn cmp_elements_travailles(&self, e: &ElementsTravailles) -> Result<(), ApiError> {
        let corps = serde_json::to_value(e).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<serde_json::Value>(
            Methode::Put,
            "/competences/elements-travailles",
            Some(corps),
        )
        .await
        .map(|_| ())
    }
}
