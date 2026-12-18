//! Enseignements suivis par un élève (socle 5, S5) : routes `/structure/eleves/{id}/enseignements*`,
//! `/structure/enseignements/{id}/*` et `/structure/enseignements-*` d'`ent-api`. Droits et règles de choix vérifiés
//! par le serveur ; types d'`ent-types::structure_enseignements`.

use ent_types::structure_enseignements::{
    ComparaisonRepriseDto, DecisionEnseignementDto, EnseignementEleveDto, HistoEnseignementDto,
    IncoherenceEnseignementDto, ModificationEnseignementsDto, ResultatModificationDto,
    ViolationChoixDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Un choix refusé par une règle bloquante répond 409 avec `{ "erreur", "violations": [{ "message" }] }` : le
/// message affiché reprend l'erreur et les messages des écarts (une phrase par écart), jamais le JSON brut.
pub fn message_conflit(corps: &str) -> String {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(corps) else {
        return corps.to_string();
    };
    let mut lignes: Vec<String> = Vec::new();
    if let Some(e) = v.get("erreur").and_then(|e| e.as_str()) {
        lignes.push(e.to_string());
    }
    if let Some(l) = v.get("violations").and_then(|l| l.as_array()) {
        lignes.extend(
            l.iter()
                .filter_map(|x| x.get("message").and_then(|m| m.as_str()))
                .map(str::to_string),
        );
    }
    if lignes.is_empty() {
        corps.to_string()
    } else {
        lignes.join(" ; ")
    }
}

impl ApiClient {
    /// `GET /structure/eleves/{id}/enseignements` (année courante si `annee_id` est absent ; `actifs` : seulement
    /// les enseignements suivis ou en attente).
    pub async fn enseignements_eleve(
        &self,
        eleve_id: Uuid,
        annee_id: Option<Uuid>,
        actifs: bool,
    ) -> Result<Vec<EnseignementEleveDto>, ApiError> {
        let mut p: Vec<String> = Vec::new();
        if let Some(a) = annee_id {
            p.push(format!("annee_id={a}"));
        }
        if actifs {
            p.push("actifs=true".to_string());
        }
        let requete = if p.is_empty() {
            String::new()
        } else {
            format!("?{}", p.join("&"))
        };
        self.appel(
            Methode::Get,
            &format!("/structure/eleves/{eleve_id}/enseignements{requete}"),
            None,
        )
        .await
    }

    /// `POST /structure/eleves/{id}/enseignements` : ajoute et quitte en une transaction (aperçu si `apercu`).
    /// Un refus par une règle bloquante (409) est ramené à une phrase.
    pub async fn modifier_enseignements_eleve(
        &self,
        eleve_id: Uuid,
        m: &ModificationEnseignementsDto,
    ) -> Result<ResultatModificationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/eleves/{eleve_id}/enseignements"),
            Some(corps(m)?),
        )
        .await
        .map_err(|e| match e {
            ApiError::Conflit(c) => ApiError::Conflit(message_conflit(&c)),
            autre => autre,
        })
    }

    /// `GET /structure/eleves/{id}/enseignements/controle` : les écarts aux règles de l'ensemble suivi.
    pub async fn controle_enseignements_eleve(
        &self,
        eleve_id: Uuid,
        annee_id: Uuid,
    ) -> Result<Vec<ViolationChoixDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/eleves/{eleve_id}/enseignements/controle?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `GET /structure/enseignements/{id}/historique`.
    pub async fn historique_enseignement(
        &self,
        id: Uuid,
    ) -> Result<Vec<HistoEnseignementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/enseignements/{id}/historique"),
            None,
        )
        .await
    }

    /// `POST /structure/enseignements/{id}/decision` : accepte ou refuse un choix en attente.
    pub async fn decider_enseignement(
        &self,
        id: Uuid,
        d: &DecisionEnseignementDto,
    ) -> Result<EnseignementEleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/enseignements/{id}/decision"),
            Some(corps(d)?),
        )
        .await
    }

    /// `GET /structure/enseignements-incoherences` (aujourd'hui si `jour` est absent).
    pub async fn incoherences_enseignements(
        &self,
        annee_id: Uuid,
    ) -> Result<Vec<IncoherenceEnseignementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/enseignements-incoherences?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `GET /structure/enseignements-reprise`.
    pub async fn comparaison_reprise_enseignements(
        &self,
    ) -> Result<ComparaisonRepriseDto, ApiError> {
        self.appel(Methode::Get, "/structure/enseignements-reprise", None)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_conflit_se_lit_en_phrases() {
        let c = r#"{"erreur":"choix refusé par une règle de l'offre","violations":[{"code":"regle_max","bloquant":true,"message":"Une seule langue 2."},{"code":"hors_cible","bloquant":true,"message":"Hors du niveau visé."}],"enseignements":[]}"#;
        assert_eq!(
            message_conflit(c),
            "choix refusé par une règle de l'offre ; Une seule langue 2. ; Hors du niveau visé."
        );
        assert_eq!(message_conflit("capacité atteinte"), "capacité atteinte");
        assert_eq!(message_conflit("{}"), "{}");
    }
}
