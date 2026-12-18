//! Registre du courrier (socle 7, lots D10 et D12) : routes `/documents/courrier…` d'`ent-api`, inchangées. Les droits
//! (`documents.courrier.gerer`) et la visibilité des courriers C3 sont décidés par le serveur ; types d'
//! `ent-types::documents_courrier`.

use ent_types::documents_courrier::{
    AffectationCourrierBody, CourrierDto, FiltreCourrier, SaisieArrivee, SaisieDepart,
    SuiteCourrier,
};
use serde_json::json;
use uuid::Uuid;

use crate::communication::encoder_requete;
use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Chaîne de requête du filtre (paramètres vides omis, valeurs encodées).
pub fn requete_courrier(f: &FiltreCourrier) -> String {
    let mut p: Vec<String> = Vec::new();
    if let Some(s) = f.sens.as_deref().filter(|s| !s.is_empty()) {
        p.push(format!("sens={}", encoder_requete(s)));
    }
    if let Some(s) = f.suite.as_deref().filter(|s| !s.is_empty()) {
        p.push(format!("suite={}", encoder_requete(s)));
    }
    if let Some(d) = f.du {
        p.push(format!("du={d}"));
    }
    if let Some(d) = f.au {
        p.push(format!("au={d}"));
    }
    if let Some(t) = f.texte.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        p.push(format!("texte={}", encoder_requete(t)));
    }
    if p.is_empty() {
        String::new()
    } else {
        format!("?{}", p.join("&"))
    }
}

impl ApiClient {
    /// `GET /documents/courrier` : recherche dans le registre (200 lignes au plus).
    pub async fn courriers(&self, f: &FiltreCourrier) -> Result<Vec<CourrierDto>, ApiError> {
        let chemin = format!("/documents/courrier{}", requete_courrier(f));
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /documents/courrier/mon` : mes courriers arrivés encore à traiter.
    pub async fn mon_courrier(&self) -> Result<Vec<CourrierDto>, ApiError> {
        self.appel(Methode::Get, "/documents/courrier/mon", None)
            .await
    }

    /// `GET /documents/courrier/en-retard` : arrivées non traitées depuis plus de 8 jours.
    pub async fn courriers_en_retard(&self) -> Result<Vec<CourrierDto>, ApiError> {
        self.appel(Methode::Get, "/documents/courrier/en-retard", None)
            .await
    }

    /// `POST /documents/courrier/arrivees` : enregistrer un courrier arrivé.
    pub async fn enregistrer_courrier_arrive(
        &self,
        b: &SaisieArrivee,
    ) -> Result<CourrierDto, ApiError> {
        self.appel(
            Methode::Post,
            "/documents/courrier/arrivees",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /documents/courrier/departs` : enregistrer un courrier parti.
    pub async fn enregistrer_courrier_parti(
        &self,
        b: &SaisieDepart,
    ) -> Result<CourrierDto, ApiError> {
        self.appel(
            Methode::Post,
            "/documents/courrier/departs",
            Some(corps(b)?),
        )
        .await
    }

    /// `PUT /documents/courrier/{id}/affectation` : affecter à une personne et/ou un service.
    pub async fn affecter_courrier(
        &self,
        id: Uuid,
        b: &AffectationCourrierBody,
    ) -> Result<CourrierDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/documents/courrier/{id}/affectation"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /documents/courrier/{id}/suite` : traiter ou classer.
    pub async fn changer_suite_courrier(
        &self,
        id: Uuid,
        suite: SuiteCourrier,
    ) -> Result<CourrierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/documents/courrier/{id}/suite"),
            Some(json!({ "suite": suite })),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requete_vide_sans_point_d_interrogation() {
        assert_eq!(requete_courrier(&FiltreCourrier::default()), "");
    }

    #[test]
    fn requete_encodee_et_sans_parametre_vide() {
        let f = FiltreCourrier {
            sens: Some("arrivee".into()),
            suite: Some(String::new()),
            du: None,
            au: None,
            texte: Some(" 100% été & co ".into()),
        };
        assert_eq!(
            requete_courrier(&f),
            "?sens=arrivee&texte=100%25%20%C3%A9t%C3%A9%20%26%20co"
        );
    }
}
