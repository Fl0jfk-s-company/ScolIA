//! Orientation (socle 37, lot OR2) : plan de l'année, couverture, activités, public visé, encadrants, intervenants extérieurs,
//! participations et pointage. Le serveur décide des droits (`orientation.plan_gerer`, `orientation.catalogue_gerer`, encadrant de
//! l'activité) ; ce client ne fait qu'appeler.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlanNiveauOri {
    pub niveau_id: Uuid,
    pub niveau_code: String,
    pub niveau_libelle: String,
    pub objectifs: Option<String>,
    pub demi_journees_prevues: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlanOri {
    pub annee_id: Uuid,
    pub existe: bool,
    /// `brouillon` ou `publie`.
    pub etat: String,
    pub publie_le: Option<DateTime<Utc>>,
    pub version: i32,
    pub niveaux: Vec<PlanNiveauOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CouvertureOri {
    pub niveau_id: Uuid,
    pub niveau_code: String,
    pub niveau_libelle: String,
    pub prevues: i32,
    pub planifiees: i32,
    pub activites: i32,
    /// Négatif : il manque des demi-journées.
    pub ecart: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PublicOri {
    pub id: Uuid,
    pub niveau_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EncadrantOri {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IntervenantOri {
    pub id: Uuid,
    pub nom: String,
    pub structure: Option<String>,
    pub domaine: Option<String>,
    pub courriel_pro: Option<String>,
    pub telephone_pro: Option<String>,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ActiviteIntervenantOri {
    pub intervenant: IntervenantOri,
    pub confirme_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ActiviteResumeOri {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    /// `impose` ou `volontaires`.
    pub mode_public: String,
    /// `brouillon`, `publiee`, `tenue`, `bilan` ou `annulee`.
    pub etat: String,
    pub inscrits: i64,
    pub en_attente: i64,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ActiviteOri {
    #[serde(flatten)]
    pub resume: ActiviteResumeOri,
    pub description: Option<String>,
    pub motif_annulation: Option<String>,
    pub bilan: Option<String>,
    pub compte_demi_journee: bool,
    pub public: Vec<PublicOri>,
    pub encadrants: Vec<EncadrantOri>,
    pub intervenants: Vec<ActiviteIntervenantOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParticipationOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// `imposee`, `volontaire` ou `attente`.
    pub inscription: String,
    /// `inconnue`, `present`, `absent` ou `excuse`.
    pub presence: String,
    pub source: Option<String>,
    pub pointe_le: Option<DateTime<Utc>>,
}

/// Saisie d'une activité (création ou modification : `version` = version lue).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaisieActiviteOri {
    pub type_id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    pub mode_public: String,
    pub version: i32,
}

impl SaisieActiviteOri {
    fn corps(&self) -> serde_json::Value {
        serde_json::json!({
            "type_id": self.type_id, "titre": self.titre, "description": self.description,
            "debut": self.debut, "fin": self.fin, "lieu": self.lieu, "capacite": self.capacite,
            "mode_public": self.mode_public, "version": self.version,
        })
    }
}

/// Saisie d'un intervenant extérieur.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieIntervenantOri {
    pub nom: String,
    pub structure: Option<String>,
    pub domaine: Option<String>,
    pub courriel_pro: Option<String>,
    pub telephone_pro: Option<String>,
}

impl SaisieIntervenantOri {
    fn corps(&self) -> serde_json::Value {
        serde_json::json!({
            "nom": self.nom, "structure": self.structure, "domaine": self.domaine,
            "courriel_pro": self.courriel_pro, "telephone_pro": self.telephone_pro,
        })
    }
}

impl ApiClient {
    /// `GET /orientation/annees/{annee}/plan`.
    pub async fn ori_plan(&self, annee: Uuid) -> Result<PlanOri, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/annees/{annee}/plan"),
            None,
        )
        .await
    }

    /// `PUT /orientation/annees/{annee}/plan/niveaux/{niveau}`.
    pub async fn ori_plan_niveau_ecrire(
        &self,
        annee: Uuid,
        niveau: Uuid,
        objectifs: Option<&str>,
        demi_journees: i16,
    ) -> Result<PlanOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/annees/{annee}/plan/niveaux/{niveau}"),
            Some(serde_json::json!({ "objectifs": objectifs, "demi_journees_prevues": demi_journees })),
        )
        .await
    }

    /// `DELETE /orientation/annees/{annee}/plan/niveaux/{niveau}`.
    pub async fn ori_plan_niveau_retirer(
        &self,
        annee: Uuid,
        niveau: Uuid,
    ) -> Result<PlanOri, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/orientation/annees/{annee}/plan/niveaux/{niveau}"),
            None,
        )
        .await
    }

    /// `POST /orientation/annees/{annee}/plan/reprise`.
    pub async fn ori_plan_reprendre(&self, annee: Uuid, source: Uuid) -> Result<PlanOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/plan/reprise"),
            Some(serde_json::json!({ "source": source })),
        )
        .await
    }

    /// `POST /orientation/annees/{annee}/plan/publication`.
    pub async fn ori_plan_publier(&self, annee: Uuid, version: i32) -> Result<PlanOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/plan/publication"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `GET /orientation/annees/{annee}/couverture`.
    pub async fn ori_couverture(&self, annee: Uuid) -> Result<Vec<CouvertureOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/annees/{annee}/couverture"),
            None,
        )
        .await
    }

    /// `GET /orientation/annees/{annee}/activites?etat=`.
    pub async fn ori_activites(
        &self,
        annee: Uuid,
        etat: Option<&str>,
    ) -> Result<Vec<ActiviteResumeOri>, ApiError> {
        let chemin = match etat {
            Some(e) => format!("/orientation/annees/{annee}/activites?etat={e}"),
            None => format!("/orientation/annees/{annee}/activites"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /orientation/annees/{annee}/activites`.
    pub async fn ori_activite_creer(
        &self,
        annee: Uuid,
        s: &SaisieActiviteOri,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/annees/{annee}/activites"),
            Some(s.corps()),
        )
        .await
    }

    /// `GET /orientation/activites/{id}`.
    pub async fn ori_activite(&self, id: Uuid) -> Result<ActiviteOri, ApiError> {
        self.appel(Methode::Get, &format!("/orientation/activites/{id}"), None)
            .await
    }

    /// `PUT /orientation/activites/{id}`.
    pub async fn ori_activite_modifier(
        &self,
        id: Uuid,
        s: &SaisieActiviteOri,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/activites/{id}"),
            Some(s.corps()),
        )
        .await
    }

    /// `DELETE /orientation/activites/{id}` (brouillon seulement).
    pub async fn ori_activite_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("/orientation/activites/{id}"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `POST /orientation/activites/{id}/publication`.
    pub async fn ori_activite_publier(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/activites/{id}/publication"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/annulation`.
    pub async fn ori_activite_annuler(
        &self,
        id: Uuid,
        motif: &str,
        version: i32,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/activites/{id}/annulation"),
            Some(serde_json::json!({ "motif": motif, "version": version })),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/tenue`.
    pub async fn ori_activite_tenir(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/activites/{id}/tenue"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `PUT /orientation/activites/{id}/bilan`.
    pub async fn ori_activite_bilan(
        &self,
        id: Uuid,
        bilan: &str,
        version: i32,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/activites/{id}/bilan"),
            Some(serde_json::json!({ "bilan": bilan, "version": version })),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/public` : un niveau, une classe **ou** un groupe.
    pub async fn ori_public_ajouter(
        &self,
        id: Uuid,
        niveau: Option<Uuid>,
        classe: Option<Uuid>,
        groupe: Option<Uuid>,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/activites/{id}/public"),
            Some(serde_json::json!({ "niveau_id": niveau, "classe_id": classe, "groupe_id": groupe })),
        )
        .await
    }

    /// `DELETE /orientation/activites/{id}/public/{public_id}`.
    pub async fn ori_public_retirer(
        &self,
        id: Uuid,
        public_id: Uuid,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/orientation/activites/{id}/public/{public_id}"),
            None,
        )
        .await
    }

    /// `PUT /orientation/activites/{id}/encadrants/{personne}`.
    pub async fn ori_encadrant_ajouter(
        &self,
        id: Uuid,
        personne: Uuid,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/activites/{id}/encadrants/{personne}"),
            None,
        )
        .await
    }

    /// `DELETE /orientation/activites/{id}/encadrants/{personne}`.
    pub async fn ori_encadrant_retirer(
        &self,
        id: Uuid,
        personne: Uuid,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/orientation/activites/{id}/encadrants/{personne}"),
            None,
        )
        .await
    }

    /// `PUT /orientation/activites/{id}/intervenants/{intervenant}`.
    pub async fn ori_intervenant_lier(
        &self,
        id: Uuid,
        intervenant: Uuid,
        confirme: bool,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/activites/{id}/intervenants/{intervenant}"),
            Some(serde_json::json!({ "confirme": confirme })),
        )
        .await
    }

    /// `DELETE /orientation/activites/{id}/intervenants/{intervenant}`.
    pub async fn ori_intervenant_delier(
        &self,
        id: Uuid,
        intervenant: Uuid,
    ) -> Result<ActiviteOri, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/orientation/activites/{id}/intervenants/{intervenant}"),
            None,
        )
        .await
    }

    /// `GET /orientation/activites/{id}/participations`.
    pub async fn ori_participations(&self, id: Uuid) -> Result<Vec<ParticipationOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/activites/{id}/participations"),
            None,
        )
        .await
    }

    /// `PUT /orientation/activites/{id}/participations/{eleve}` : inscrit un volontaire (ou le met en attente).
    pub async fn ori_inscrire(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<ParticipationOri>, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/activites/{id}/participations/{eleve}"),
            None,
        )
        .await
    }

    /// `DELETE /orientation/activites/{id}/participations/{eleve}`.
    pub async fn ori_desinscrire(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<ParticipationOri>, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/orientation/activites/{id}/participations/{eleve}"),
            None,
        )
        .await
    }

    /// `PUT /orientation/activites/{id}/participations/{eleve}/pointage` : `present`, `absent`, `excuse` ou `inconnue`.
    pub async fn ori_pointer(
        &self,
        id: Uuid,
        eleve: Uuid,
        presence: &str,
    ) -> Result<ParticipationOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/activites/{id}/participations/{eleve}/pointage"),
            Some(serde_json::json!({ "presence": presence })),
        )
        .await
    }

    /// `GET /orientation/intervenants?archives=`.
    pub async fn ori_intervenants(&self, archives: bool) -> Result<Vec<IntervenantOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/intervenants?archives={archives}"),
            None,
        )
        .await
    }

    /// `POST /orientation/intervenants`.
    pub async fn ori_intervenant_creer(
        &self,
        s: &SaisieIntervenantOri,
    ) -> Result<IntervenantOri, ApiError> {
        self.appel(Methode::Post, "/orientation/intervenants", Some(s.corps()))
            .await
    }

    /// `PUT /orientation/intervenants/{id}`.
    pub async fn ori_intervenant_modifier(
        &self,
        id: Uuid,
        s: &SaisieIntervenantOri,
    ) -> Result<IntervenantOri, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/orientation/intervenants/{id}"),
            Some(s.corps()),
        )
        .await
    }

    /// `POST /orientation/intervenants/{id}/archivage`.
    pub async fn ori_intervenant_archiver(
        &self,
        id: Uuid,
        archiver: bool,
    ) -> Result<IntervenantOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/intervenants/{id}/archivage"),
            Some(serde_json::json!({ "archiver": archiver })),
        )
        .await
    }
}
