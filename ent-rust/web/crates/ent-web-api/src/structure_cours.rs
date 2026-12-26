//! Cours d'enseignement (socle 5, S4) : routes `/structure/cours*` d'`ent-api`. Types d'`ent-types::structure_cours`.

use chrono::NaiveDate;
use ent_types::structure_cours::{
    CoursDetailDto, CoursDto, CoursFermeDto, EtatRepriseDto, FermerCoursDto, PourvoirCoursDto,
    ServiceCoursDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Saisie d'un cours (`POST /structure/cours`).
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize)]
pub struct NouveauCours {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classe_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groupe_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matiere_id: Option<Uuid>,
    /// Obligatoire sans matière ; sinon le serveur prend le libellé de la matière.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libelle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heures_hebdo: Option<f64>,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Chaîne de requête de la liste des cours (paramètres inutiles omis).
pub fn requete_cours(annee_id: Option<Uuid>, vacants: bool, fermes: bool) -> String {
    let mut p: Vec<String> = Vec::new();
    if let Some(a) = annee_id {
        p.push(format!("annee_id={a}"));
    }
    if vacants {
        p.push("vacants=true".into());
    }
    if fermes {
        p.push("fermes=true".into());
    }
    if p.is_empty() {
        String::new()
    } else {
        format!("?{}", p.join("&"))
    }
}

impl ApiClient {
    /// `GET /structure/cours` (année courante si `annee_id` est absent).
    pub async fn cours_structure(
        &self,
        annee_id: Option<Uuid>,
        vacants: bool,
        fermes: bool,
    ) -> Result<Vec<CoursDto>, ApiError> {
        let chemin = format!(
            "/structure/cours{}",
            requete_cours(annee_id, vacants, fermes)
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /structure/cours` : ce qui est enseigné à une classe ou à un groupe (exactement l'un des deux).
    pub async fn creer_cours(&self, c: &NouveauCours) -> Result<CoursDto, ApiError> {
        self.appel(Methode::Post, "/structure/cours", Some(corps(c)?))
            .await
    }

    /// `GET /structure/cours/{id}` : le cours et ses professeurs (droit de gestion).
    pub async fn cours_detail(&self, id: Uuid) -> Result<CoursDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/structure/cours/{id}"), None)
            .await
    }

    /// `GET /structure/cours/reprise`.
    pub async fn reprise_cours(&self) -> Result<EtatRepriseDto, ApiError> {
        self.appel(Methode::Get, "/structure/cours/reprise", None)
            .await
    }

    /// `POST /structure/cours/{id}/services` : pose un professeur sur le cours.
    pub async fn pourvoir_cours(
        &self,
        id: Uuid,
        b: &PourvoirCoursDto,
    ) -> Result<ServiceCoursDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/cours/{id}/services"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /structure/cours/{id}/fermer`.
    pub async fn fermer_cours(
        &self,
        id: Uuid,
        a_la_date: NaiveDate,
    ) -> Result<CoursFermeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/cours/{id}/fermer"),
            Some(corps(&FermerCoursDto { a_la_date })?),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_requete_omet_les_parametres_inutiles() {
        assert_eq!(requete_cours(None, false, false), "");
        assert_eq!(requete_cours(None, true, false), "?vacants=true");
        let a = Uuid::nil();
        assert_eq!(
            requete_cours(Some(a), true, true),
            format!("?annee_id={a}&vacants=true&fermes=true")
        );
    }
}
