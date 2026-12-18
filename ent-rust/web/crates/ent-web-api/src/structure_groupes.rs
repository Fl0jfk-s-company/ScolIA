//! Groupes (socle 5, S6) : lecture et fermeture, routes `/structure/groupes*` d'`ent-api`. Types d'
//! `ent-types::structure_groupes`.

use chrono::NaiveDate;
use ent_types::structure_groupes::{FermerGroupeDto, GroupeDetailDto, GroupeDto, GroupeFermeDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Chaîne de requête de la liste des groupes (paramètres inutiles omis).
pub fn requete_groupes(annee_id: Option<Uuid>, nature: &str, fermes: bool) -> String {
    let mut p: Vec<String> = Vec::new();
    if let Some(a) = annee_id {
        p.push(format!("annee_id={a}"));
    }
    if !nature.is_empty() {
        p.push(format!("nature={nature}"));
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
    /// `GET /structure/groupes` (année courante si `annee_id` est absent ; `nature` vide = toutes).
    pub async fn groupes_structure(
        &self,
        annee_id: Option<Uuid>,
        nature: &str,
        fermes: bool,
    ) -> Result<Vec<GroupeDto>, ApiError> {
        let chemin = format!(
            "/structure/groupes{}",
            requete_groupes(annee_id, nature, fermes)
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /structure/groupes/{id}` : le groupe, ses membres du jour et ses cours ouverts.
    pub async fn groupe_detail(&self, id: Uuid) -> Result<GroupeDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/structure/groupes/{id}"), None)
            .await
    }

    /// `POST /structure/groupes/{id}/fermer` : aperçu (`apercu = true`, rien n'est écrit) ou fermeture.
    pub async fn fermer_groupe(
        &self,
        id: Uuid,
        a_la_date: Option<NaiveDate>,
        apercu: bool,
    ) -> Result<GroupeFermeDto, ApiError> {
        let corps = serde_json::to_value(FermerGroupeDto { a_la_date, apercu })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/structure/groupes/{id}/fermer"),
            Some(corps),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_requete_omet_les_parametres_inutiles() {
        assert_eq!(requete_groupes(None, "", false), "");
        assert_eq!(
            requete_groupes(None, "activite", true),
            "?nature=activite&fermes=true"
        );
    }
}
