//! Orientation (socle 37) : plan par niveau, activités, participants et pointage, entretiens, rencontres obligatoires.
//! Le serveur décide des droits (`orientation.gerer`, portée par élève) ; ce client ne fait qu'appeler.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlanNiveauOri {
    pub niveau_id: Uuid,
    pub niveau: String,
    pub objectifs: Option<String>,
    pub demi_journees_prevues: i16,
    pub version: i32,
    pub planifiees: i64,
    pub tenues: i64,
    /// Aucune activité prévue : à combler.
    pub trou: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TypeActiviteOri {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub compte_demi_journee: bool,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ActiviteOri {
    pub id: Uuid,
    pub type_id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    /// `impose` ou `volontaires`.
    pub mode_public: String,
    pub compte_demi_journee: bool,
    pub etat: String,
    pub version: i32,
    pub participants: i64,
    pub en_attente: i64,
}

/// Nouvelle activité : un type, un titre, des horaires (UTC), un mode.
#[derive(Clone, Debug)]
pub struct SaisieActiviteOri {
    pub type_id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    pub mode_public: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParticipantOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub inscription: String,
    pub presence: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntretienOri {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demande_origine: String,
    pub motif: String,
    /// `demande`, `planifie`, `tenu` ou `annule`.
    pub etat: String,
    pub prevu_le: Option<DateTime<Utc>>,
    pub lieu: Option<String>,
    pub points_abordes: Option<String>,
    pub suites_convenues: Option<String>,
    pub suites_publiees: bool,
    pub tenu_le: Option<DateTime<Utc>>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampagneOri {
    pub id: Uuid,
    pub niveau: String,
    pub periode_debut: NaiveDate,
    pub periode_fin: NaiveDate,
    pub attendues: i64,
    pub proposees: i64,
    pub confirmees: i64,
    pub faites: i64,
    pub refusees: i64,
    pub impossibles: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RencontreOri {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// `attendue`, `proposee`, `confirmee`, `faite`, `refusee` ou `impossible`.
    pub etat: String,
    pub prevue_le: Option<DateTime<Utc>>,
    pub faite_le: Option<NaiveDate>,
    pub motif: Option<String>,
    pub version: i32,
}

impl SaisieActiviteOri {
    fn corps(&self) -> serde_json::Value {
        serde_json::json!({
            "type_id": self.type_id, "titre": self.titre, "description": self.description,
            "debut": self.debut, "fin": self.fin, "lieu": self.lieu,
            "capacite": self.capacite, "mode_public": self.mode_public,
        })
    }
}

impl ApiClient {
    async fn ori_ordre(&self, chemin: &str, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    /// `GET /orientation/plan` (année courante).
    pub async fn ori_plan(&self) -> Result<Vec<PlanNiveauOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/plan", None).await
    }

    /// `POST /orientation/plan`.
    pub async fn ori_plan_maj(
        &self,
        niveau: Uuid,
        objectifs: Option<&str>,
        demi_journees: i16,
        version: Option<i32>,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            "/orientation/plan",
            serde_json::json!({
                "niveau_id": niveau, "objectifs": objectifs,
                "demi_journees_prevues": demi_journees, "version": version,
            }),
        )
        .await
    }

    /// `GET /orientation/types`.
    pub async fn ori_types(&self) -> Result<Vec<TypeActiviteOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/types", None).await
    }

    /// `GET /orientation/activites`.
    pub async fn ori_activites(&self) -> Result<Vec<ActiviteOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/activites", None)
            .await
    }

    /// `POST /orientation/activites`.
    pub async fn ori_activite_creer(&self, s: &SaisieActiviteOri) -> Result<(), ApiError> {
        self.ori_ordre("/orientation/activites", s.corps()).await
    }

    /// `POST /orientation/activites/{id}/publication`.
    pub async fn ori_activite_publier(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/publication"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/annulation`.
    pub async fn ori_activite_annuler(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/annulation"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/cloture`.
    pub async fn ori_activite_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/cloture"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/public` : ajoute un niveau au public visé.
    pub async fn ori_public_niveau(&self, id: Uuid, niveau: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/public"),
            serde_json::json!({ "niveau_id": niveau }),
        )
        .await
    }

    /// `GET /orientation/activites/{id}/participants`.
    pub async fn ori_participants(&self, id: Uuid) -> Result<Vec<ParticipantOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/activites/{id}/participants"),
            None,
        )
        .await
    }

    /// `POST /orientation/activites/{id}/presences/{eleve}`.
    pub async fn ori_pointer(&self, id: Uuid, eleve: Uuid, presence: &str) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/presences/{eleve}"),
            serde_json::json!({ "presence": presence }),
        )
        .await
    }

    /// `GET /orientation/entretiens/a-traiter`.
    pub async fn ori_entretiens_a_traiter(&self) -> Result<Vec<EntretienOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/entretiens/a-traiter", None)
            .await
    }

    /// `POST /orientation/entretiens/{id}/compte-rendu`.
    pub async fn ori_entretien_tenir(
        &self,
        id: Uuid,
        points: &str,
        suites: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/entretiens/{id}/compte-rendu"),
            serde_json::json!({ "points_abordes": points, "suites_convenues": suites }),
        )
        .await
    }

    /// `POST /orientation/entretiens/{id}/suites/publication`.
    pub async fn ori_entretien_publier_suites(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/entretiens/{id}/suites/publication"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/entretiens/{id}/annulation`.
    pub async fn ori_entretien_annuler(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/entretiens/{id}/annulation"),
            serde_json::json!({}),
        )
        .await
    }

    /// `GET /orientation/rencontres/campagnes`.
    pub async fn ori_campagnes(&self) -> Result<Vec<CampagneOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/rencontres/campagnes", None)
            .await
    }

    /// `POST /orientation/rencontres/campagnes`.
    pub async fn ori_campagne_ouvrir(
        &self,
        niveau: Uuid,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            "/orientation/rencontres/campagnes",
            serde_json::json!({ "niveau_id": niveau, "periode_debut": debut, "periode_fin": fin }),
        )
        .await
    }

    /// `GET /orientation/rencontres/campagnes/{id}/tableau`.
    pub async fn ori_tableau(&self, campagne: Uuid) -> Result<Vec<RencontreOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/rencontres/campagnes/{campagne}/tableau"),
            None,
        )
        .await
    }

    /// `POST /orientation/rencontres/{id}/proposition`.
    pub async fn ori_rencontre_proposer(
        &self,
        id: Uuid,
        prevue_le: DateTime<Utc>,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/rencontres/{id}/proposition"),
            serde_json::json!({ "prevue_le": prevue_le }),
        )
        .await
    }

    /// `POST /orientation/rencontres/{id}/cloture` : `faite`, `refusee` ou `impossible`.
    pub async fn ori_rencontre_clore(
        &self,
        id: Uuid,
        issue: &str,
        faite_le: Option<NaiveDate>,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/rencontres/{id}/cloture"),
            serde_json::json!({ "issue": issue, "faite_le": faite_le, "motif": motif }),
        )
        .await
    }
}
