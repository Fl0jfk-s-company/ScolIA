//! Post-bac, suite du socle 51 (PBA-133, 142, 143, 268, 271 et colloscope de l'étudiant) : client de transport seulement, le
//! serveur juge les droits et les règles. Les documents se téléchargent par de simples liens (cookie de session).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MaColleApi {
    pub id: Uuid,
    pub trinome_numero: i16,
    pub matiere_libelle: Option<String>,
    pub colleur_libelle: Option<String>,
    pub creneau_debut: DateTime<Utc>,
    pub duree_minutes: i32,
    pub salle_libelle: Option<String>,
    pub etat: String,
    pub motif_report: Option<String>,
    pub absent: Option<bool>,
    pub note: Option<f64>,
    pub appreciation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonColloscopeApi {
    pub colles: Vec<MaColleApi>,
    pub camarades: Vec<String>,
    pub credits: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AttestationCpgeApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub annee_id: Uuid,
    pub version: i32,
    pub annee_libelle: String,
    pub unite_libelle: String,
    pub credits: Option<i16>,
    pub delivree_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConcoursApi {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub annee_id: Uuid,
    pub concours: String,
    pub ecole: String,
    pub resultat: String,
    pub origine: String,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneUniversiteApi {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub ine: Option<String>,
    pub numero_etudiant: Option<String>,
    pub inscrit_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListeUniversiteApi {
    pub universite_libelle: String,
    pub lignes: Vec<LigneUniversiteApi>,
    pub exclus: usize,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TransmissionApi {
    pub id: Uuid,
    pub transmise_le: NaiveDate,
    pub nb_etudiants: i32,
    pub universite_libelle: String,
}

/// Choix d'un changement de statut en masse (mêmes champs à l'aperçu et à la confirmation).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SaisieMasse {
    pub eleve_ids: Vec<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub statut: String,
    pub date_effet: NaiveDate,
    pub source: String,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneMasseApi {
    pub eleve_id: Uuid,
    pub libelle: String,
    pub statut_avant: Option<String>,
    pub action: String,
    pub refus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApercuMasseApi {
    pub lignes: Vec<LigneMasseApi>,
    pub ignores: usize,
    pub empreinte: String,
}

#[derive(Deserialize)]
struct Modifies {
    modifies: usize,
}

#[must_use]
pub fn adresse_liste_universite(unite: Uuid, annee: Uuid) -> String {
    format!(
        "{PREFIXE_RELAIS}/postbac/cpge/transmissions/liste.csv?unite_id={unite}&annee_id={annee}"
    )
}

#[must_use]
pub fn adresse_attestation_cpge(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/postbac/cpge/attestations/{id}/pdf")
}

#[must_use]
pub fn adresse_planning_colloscope(colloscope: Uuid, colleur: Option<Uuid>) -> String {
    let base = format!("{PREFIXE_RELAIS}/postbac/cpge/colloscopes/{colloscope}/planning.pdf");
    match colleur {
        Some(c) => format!("{base}?colleur={c}"),
        None => base,
    }
}

#[must_use]
pub fn adresse_mon_planning_colleur() -> String {
    format!("{PREFIXE_RELAIS}/postbac/cpge/mon-planning-colleur.pdf")
}

#[must_use]
pub fn adresse_mon_planning_cpge() -> String {
    format!("{PREFIXE_RELAIS}/postbac/cpge/mon-planning.pdf")
}

impl ApiClient {
    pub async fn cpge_mon_colloscope(&self) -> Result<MonColloscopeApi, ApiError> {
        self.appel(Methode::Get, "/postbac/cpge/mon-colloscope", None)
            .await
    }

    pub async fn cpge_mes_attestations(&self) -> Result<Vec<AttestationCpgeApi>, ApiError> {
        self.appel(Methode::Get, "/postbac/cpge/mon-attestations", None)
            .await
    }

    pub async fn cpge_attestations(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<AttestationCpgeApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/attestations?eleve_id={eleve}"),
            None,
        )
        .await
    }

    pub async fn cpge_delivrer_attestation(
        &self,
        eleve: Uuid,
        annee: Uuid,
    ) -> Result<AttestationCpgeApi, ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "annee_id": annee });
        self.appel(Methode::Post, "/postbac/cpge/attestations", Some(corps))
            .await
    }

    pub async fn cpge_mes_concours(&self) -> Result<Vec<ConcoursApi>, ApiError> {
        self.appel(Methode::Get, "/postbac/cpge/mon-concours", None)
            .await
    }

    pub async fn cpge_concours(&self, annee: Uuid) -> Result<Vec<ConcoursApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/concours?annee_id={annee}"),
            None,
        )
        .await
    }

    /// `eleve` vide : l'étudiant déclare son propre résultat.
    pub async fn cpge_declarer_concours(
        &self,
        eleve: Option<Uuid>,
        annee: Option<Uuid>,
        concours: &str,
        ecole: &str,
        resultat: &str,
    ) -> Result<i32, ApiError> {
        let chemin = if eleve.is_some() {
            "/postbac/cpge/concours"
        } else {
            "/postbac/cpge/mon-concours"
        };
        let corps = serde_json::json!({ "eleve_id": eleve, "annee_id": annee, "concours": concours, "ecole": ecole, "resultat": resultat });
        self.appel(Methode::Post, chemin, Some(corps)).await
    }

    pub async fn cpge_liste_universite(
        &self,
        unite: Uuid,
        annee: Uuid,
    ) -> Result<ListeUniversiteApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/transmissions/apercu?unite_id={unite}&annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn cpge_transmissions(&self, unite: Uuid) -> Result<Vec<TransmissionApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/transmissions?unite_id={unite}"),
            None,
        )
        .await
    }

    pub async fn cpge_constater_transmission(
        &self,
        unite: Uuid,
        annee: Uuid,
        empreinte: &str,
    ) -> Result<Uuid, ApiError> {
        let corps =
            serde_json::json!({ "unite_id": unite, "annee_id": annee, "empreinte": empreinte });
        self.appel(Methode::Post, "/postbac/cpge/transmissions", Some(corps))
            .await
    }

    pub async fn postbac_statut_groupes(&self) -> Result<Vec<crate::Choix>, ApiError> {
        self.appel(Methode::Get, "/postbac/statut/groupes", None)
            .await
    }

    pub async fn postbac_masse_apercu(&self, s: &SaisieMasse) -> Result<ApercuMasseApi, ApiError> {
        let corps = serde_json::to_value(s).map_err(|e| ApiError::Invalide(e.to_string()))?;
        self.appel(Methode::Post, "/postbac/statut/masse/apercu", Some(corps))
            .await
    }

    pub async fn postbac_masse_appliquer(
        &self,
        s: &SaisieMasse,
        empreinte: &str,
    ) -> Result<usize, ApiError> {
        let mut corps = serde_json::to_value(s).map_err(|e| ApiError::Invalide(e.to_string()))?;
        corps["empreinte"] = serde_json::Value::String(empreinte.to_string());
        let m: Modifies = self
            .appel(Methode::Post, "/postbac/statut/masse", Some(corps))
            .await?;
        Ok(m.modifies)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EvaluationLiableApi {
    pub id: Uuid,
    pub titre: String,
    pub date_eval: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MatiereCollesApi {
    pub matiere_id: Uuid,
    pub matiere_libelle: String,
    pub evaluation_id: Option<Uuid>,
    pub liables: Vec<EvaluationLiableApi>,
}

impl ApiClient {
    /// `GET /postbac/cpge/colloscopes/{id}/evaluations`.
    pub async fn cpge_colle_evaluations(
        &self,
        colloscope: Uuid,
    ) -> Result<Vec<MatiereCollesApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/cpge/colloscopes/{colloscope}/evaluations"),
            None,
        )
        .await
    }

    /// Lie ou délie l'évaluation qui reçoit les notes de colle d'une matière.
    pub async fn cpge_colle_evaluation_lier(
        &self,
        colloscope: Uuid,
        matiere: Uuid,
        evaluation: Option<Uuid>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "matiere_id": matiere, "evaluation_id": evaluation });
        self.appel::<()>(
            Methode::Post,
            &format!("/postbac/cpge/colloscopes/{colloscope}/evaluations"),
            Some(corps),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_des_documents() {
        let u = Uuid::from_u128(1);
        assert!(adresse_planning_colloscope(u, None).ends_with("/planning.pdf"));
        assert!(adresse_planning_colloscope(u, Some(u)).contains("?colleur="));
        assert!(adresse_attestation_cpge(u).starts_with(PREFIXE_RELAIS));
    }
}
