//! Orientation (socle 37, lot OR3) : entretiens d'orientation, rencontres obligatoires, faits partagés par la psychologue et fil
//! de parcours. Le serveur décide des droits (`orientation.entretien_tenir`, `orientation.parcours_lire`,
//! `orientation.fait_psy_partager`, `orientation.plan_gerer`) et de la portée par élève ; ce client ne fait qu'appeler.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParticipantEntretienOri {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub qualite: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntretienOri {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    /// `demande`, `fixe`, `tenu` ou `annule`.
    pub etat: String,
    pub motif: Option<String>,
    pub avec_psy: bool,
    pub prevu_le: Option<DateTime<Utc>>,
    pub tenu_le: Option<DateTime<Utc>>,
    pub auteur: Option<String>,
    pub compte_rendu_masque: bool,
    pub points_abordes: Option<String>,
    pub suites: Option<String>,
    pub suites_publiees_le: Option<DateTime<Utc>>,
    pub motif_annulation: Option<String>,
    pub version: i32,
    #[serde(default)]
    pub participants: Vec<ParticipantEntretienOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RencontreOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// `attendue`, `proposee`, `faite`, `refusee` ou `impossible`.
    pub etat: String,
    pub motif: Option<String>,
    pub entretien_id: Option<Uuid>,
    pub maj_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SyntheseRencontresOri {
    pub attendues: i64,
    pub proposees: i64,
    pub faites: i64,
    pub refusees: i64,
    pub impossibles: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableauRencontresOri {
    pub synthese: SyntheseRencontresOri,
    pub lignes: Vec<RencontreOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FaitPsyOri {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub le: NaiveDate,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilOri {
    /// `entretien`, `psy`, `rencontre` ou `activite`.
    pub genre: String,
    pub le: DateTime<Utc>,
    pub libelle: String,
    pub detail: Option<String>,
}

#[derive(Deserialize)]
struct Ouverture {
    crees: i64,
}

impl ApiClient {
    /// `GET /orientation/rencontres?etat=&a_relancer=`.
    pub async fn ori_rencontres(
        &self,
        etat: Option<&str>,
        a_relancer: bool,
    ) -> Result<TableauRencontresOri, ApiError> {
        let mut q = Vec::new();
        if let Some(e) = etat {
            q.push(format!("etat={e}"));
        }
        if a_relancer {
            q.push("a_relancer=true".to_string());
        }
        let chemin = if q.is_empty() {
            "/orientation/rencontres".to_string()
        } else {
            format!("/orientation/rencontres?{}", q.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /orientation/rencontres/ouverture` : renvoie le nombre de rencontres créées.
    pub async fn ori_rencontres_ouvrir(&self, niveaux: &[Uuid]) -> Result<i64, ApiError> {
        let o: Ouverture = self
            .appel(
                Methode::Post,
                "/orientation/rencontres/ouverture",
                Some(serde_json::json!({ "niveau_ids": niveaux })),
            )
            .await?;
        Ok(o.crees)
    }

    /// `PUT /orientation/rencontres/eleves/{eleve}`.
    pub async fn ori_rencontre_marquer(
        &self,
        eleve: Uuid,
        etat: &str,
        motif: Option<&str>,
    ) -> Result<RencontreOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/rencontres/eleves/{eleve}"),
            Some(serde_json::json!({ "etat": etat, "motif": motif })),
        )
        .await
    }

    /// `GET /orientation/eleves/{eleve}/entretiens`.
    pub async fn ori_entretiens_eleve(&self, eleve: Uuid) -> Result<Vec<EntretienOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/eleves/{eleve}/entretiens"),
            None,
        )
        .await
    }

    /// `POST /orientation/entretiens`.
    pub async fn ori_entretien_demander(
        &self,
        eleve: Uuid,
        nature: &str,
        motif: Option<&str>,
        avec_psy: bool,
        prevu_le: Option<DateTime<Utc>>,
    ) -> Result<EntretienOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/entretiens",
            Some(serde_json::json!({
                "eleve_id": eleve, "nature": nature, "motif": motif,
                "avec_psy": avec_psy, "prevu_le": prevu_le,
            })),
        )
        .await
    }

    /// `PUT /orientation/entretiens/{id}/rendez-vous`.
    pub async fn ori_entretien_fixer(
        &self,
        id: Uuid,
        prevu_le: DateTime<Utc>,
        version: i32,
    ) -> Result<EntretienOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/entretiens/{id}/rendez-vous"),
            Some(serde_json::json!({ "prevu_le": prevu_le, "version": version })),
        )
        .await
    }

    /// `POST /orientation/entretiens/{id}/tenue`.
    pub async fn ori_entretien_tenir(
        &self,
        id: Uuid,
        points: Option<&str>,
        suites: Option<&str>,
        version: i32,
    ) -> Result<EntretienOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/entretiens/{id}/tenue"),
            Some(serde_json::json!({ "points_abordes": points, "suites": suites, "version": version })),
        )
        .await
    }

    /// `POST /orientation/entretiens/{id}/suites` : rend les suites visibles à la famille et à l'élève.
    pub async fn ori_entretien_publier_suites(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<EntretienOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/entretiens/{id}/suites"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `POST /orientation/entretiens/{id}/annulation`.
    pub async fn ori_entretien_annuler(
        &self,
        id: Uuid,
        motif: &str,
        version: i32,
    ) -> Result<EntretienOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/entretiens/{id}/annulation"),
            Some(serde_json::json!({ "motif": motif, "version": version })),
        )
        .await
    }

    /// `GET /orientation/eleves/{eleve}/fil`.
    pub async fn ori_fil_eleve(&self, eleve: Uuid) -> Result<Vec<FilOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/eleves/{eleve}/fil"),
            None,
        )
        .await
    }

    /// `GET /orientation/eleves/{eleve}/faits-psy`.
    pub async fn ori_faits_psy(&self, eleve: Uuid) -> Result<Vec<FaitPsyOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/eleves/{eleve}/faits-psy"),
            None,
        )
        .await
    }

    /// `POST /orientation/eleves/{eleve}/faits-psy`.
    pub async fn ori_fait_psy_partager(
        &self,
        eleve: Uuid,
        le: NaiveDate,
        libelle: &str,
    ) -> Result<FaitPsyOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/eleves/{eleve}/faits-psy"),
            Some(serde_json::json!({ "le": le, "libelle": libelle })),
        )
        .await
    }

    /// `POST /orientation/faits-psy/{id}/retrait`.
    pub async fn ori_fait_psy_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/orientation/faits-psy/{id}/retrait"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(())
    }
}
