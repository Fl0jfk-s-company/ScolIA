//! Compétences (socle 22, lots C2 et C3a) : routes `/competences/positionnements…` et `/competences/…/syntheses…`
//! d'`ent-api`, inchangées ; types d'`ent-types::competences_suivi`. Méthodes préfixées `cmpsv_`. Aucune réponse n'est
//! gardée : le serveur répond `no-store`.

use ent_types::competences_suivi::{
    AnnulerPositionnementDto, PositionnementDto, PositionnerDto, PropositionSyntheseDto,
    SyntheseDto, ValiderSyntheseDto, VersionPositionnementDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /competences/eleves/{id}/positionnements` (`element` : filtre facultatif).
    pub async fn cmpsv_positionnements(
        &self,
        eleve: Uuid,
        element: Option<Uuid>,
    ) -> Result<Vec<PositionnementDto>, ApiError> {
        let chemin = match element {
            Some(e) => format!("/competences/eleves/{eleve}/positionnements?element_id={e}"),
            None => format!("/competences/eleves/{eleve}/positionnements"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// CMP-149 : le bilan tel que la famille le lira.
    pub async fn cmpsv_apercu_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<PositionnementDto>, ApiError> {
        let chemin = format!("/competences/eleves/{eleve}/apercu-famille");
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /competences/positionnements` : saisit, ou corrige par une nouvelle version (même auteur, élève, élément, jour).
    pub async fn cmpsv_positionner(
        &self,
        p: &PositionnerDto,
    ) -> Result<PositionnementDto, ApiError> {
        self.appel(
            Methode::Post,
            "/competences/positionnements",
            Some(corps(p)?),
        )
        .await
    }

    /// `POST /competences/positionnements/{id}/correction` : la direction, avec un motif écrit, même période arrêtée.
    pub async fn cmpsv_corriger(
        &self,
        id: Uuid,
        niveau: Option<&str>,
        motif: &str,
    ) -> Result<PositionnementDto, ApiError> {
        let statut = if niveau.is_some() {
            "positionne"
        } else {
            "non_evalue"
        };
        let corps = serde_json::json!({ "statut": statut, "niveau": niveau, "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/competences/positionnements/{id}/correction"),
            Some(corps),
        )
        .await
    }

    /// `POST /competences/positionnements/{id}/annulation` : motif codé obligatoire, jamais de suppression.
    pub async fn cmpsv_annuler(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<PositionnementDto, ApiError> {
        let b = AnnulerPositionnementDto {
            motif: motif.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/competences/positionnements/{id}/annulation"),
            Some(corps(&b)?),
        )
        .await
    }

    /// `GET /competences/positionnements/{id}/historique` (personnel).
    pub async fn cmpsv_historique(
        &self,
        id: Uuid,
    ) -> Result<Vec<VersionPositionnementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/positionnements/{id}/historique"),
            None,
        )
        .await
    }

    /// `GET /competences/eleves/{id}/syntheses?periode_id=…`.
    pub async fn cmpsv_syntheses(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<Vec<SyntheseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/eleves/{eleve}/syntheses?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `GET /competences/eleves/{id}/syntheses/proposition?periode_id=…&matiere_id=…` : rien n'est enregistré.
    pub async fn cmpsv_proposition(
        &self,
        eleve: Uuid,
        matiere: Uuid,
        periode: Uuid,
    ) -> Result<PropositionSyntheseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/competences/eleves/{eleve}/syntheses/proposition?periode_id={periode}&matiere_id={matiere}"
            ),
            None,
        )
        .await
    }

    /// `PUT /competences/syntheses` : valide ou choisit la synthèse ; corriger crée une version.
    pub async fn cmpsv_valider_synthese(
        &self,
        v: &ValiderSyntheseDto,
    ) -> Result<SyntheseDto, ApiError> {
        self.appel(Methode::Put, "/competences/syntheses", Some(corps(v)?))
            .await
    }
}
