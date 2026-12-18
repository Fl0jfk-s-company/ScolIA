//! Cours d'enseignement (socle 5, S4) : routes `/structure/cours*` d'`ent-api`. Types d'`ent-types::structure_cours`.

use chrono::NaiveDate;
use ent_types::structure_cours::{
    CoursDetailDto, CoursDto, CoursFermeDto, EtatRepriseDto, FermerCoursDto, PourvoirCoursDto,
    ServiceCoursDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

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
