//! Socle 37 : vœux et résultats d'affectation, admission, consentements des anciens, copies d'une année à l'autre et
//! modification d'une activité. Le serveur juge chaque droit.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VoeuEleveOri {
    pub id: Uuid,
    pub rang: i16,
    pub formation: String,
    pub etablissement: String,
    pub origine: String,
    pub demarche_requise: bool,
    pub demarche_faite_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatEleveOri {
    pub id: Uuid,
    pub tour: i16,
    pub issue: String,
    pub formation: Option<String>,
    pub rang_liste: Option<i16>,
    pub declare_par: String,
    pub confirme: bool,
    pub inscrit_le: Option<NaiveDate>,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AdmissionOri {
    pub etat: Option<String>,
    pub voeux_confirmes_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConsentementOri {
    pub nature: String,
    pub donne_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreActiviteOri {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EquipeActiviteOri {
    pub encadrants: Vec<MembreActiviteOri>,
    pub publics: Vec<MembreActiviteOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EleveSansActiviteOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

impl ApiClient {
    async fn ori_geste(&self, chemin: &str, corps: Value) -> Result<(), ApiError> {
        self.appel::<Value>(Methode::Post, chemin, Some(corps))
            .await
            .map(|_| ())
    }

    pub async fn ori_voeux_eleve(&self, eleve: Uuid) -> Result<Vec<VoeuEleveOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/affectation/eleves/{eleve}/voeux"),
            None,
        )
        .await
    }

    pub async fn ori_voeu_ajouter(
        &self,
        eleve: Uuid,
        formation: Uuid,
        rang: i16,
    ) -> Result<(), ApiError> {
        self.ori_geste(
            "/orientation/affectation/voeux",
            json!({ "eleve_id": eleve, "formation_id": formation, "rang": rang }),
        )
        .await
    }

    pub async fn ori_voeu_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/affectation/voeux/{id}/retrait"),
            json!({}),
        )
        .await
    }

    pub async fn ori_voeu_demarche(&self, id: Uuid, le: NaiveDate) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/affectation/voeux/{id}/demarche"),
            json!({ "le": le }),
        )
        .await
    }

    pub async fn ori_saisie_demander(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/affectation/eleves/{eleve}/saisie/demande"),
            json!({}),
        )
        .await
    }

    pub async fn ori_saisie_corriger(&self, eleve: Uuid, motif: &str) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/affectation/eleves/{eleve}/saisie/correction"),
            json!({ "motif": motif }),
        )
        .await
    }

    pub async fn ori_resultats_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ResultatEleveOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/affectation/eleves/{eleve}/resultats"),
            None,
        )
        .await
    }

    /// Résultat annoncé par la famille, à confirmer par le secrétariat.
    pub async fn ori_resultat_declarer(
        &self,
        eleve: Uuid,
        tour: i16,
        issue: &str,
        formation: Option<Uuid>,
        rang: Option<i16>,
    ) -> Result<(), ApiError> {
        self.ori_geste(
            "/orientation/affectation/resultats/declaration",
            json!({ "eleve_id": eleve, "tour": tour, "issue": issue, "formation_id": formation, "rang_liste": rang }),
        )
        .await
    }

    pub async fn ori_resultat_confirmer(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/affectation/resultats/{id}/confirmation"),
            json!({}),
        )
        .await
    }

    pub async fn ori_inscription_declarer(
        &self,
        id: Uuid,
        le: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/affectation/resultats/{id}/inscription"),
            json!({ "le": le }),
        )
        .await
    }

    pub async fn ori_mon_admission(&self) -> Result<Option<AdmissionOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/admission", None)
            .await
    }

    pub async fn ori_admission_declarer(&self, etat: &str) -> Result<(), ApiError> {
        self.appel::<Value>(
            Methode::Put,
            "/orientation/admission",
            Some(json!({ "etat": etat })),
        )
        .await
        .map(|_| ())
    }

    pub async fn ori_voeux_confirmes(&self) -> Result<(), ApiError> {
        self.ori_geste("/orientation/admission/voeux-confirmes", json!({}))
            .await
    }

    pub async fn ori_reorientation_abandonner(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/reorientations/{id}/abandon"),
            json!({}),
        )
        .await
    }

    pub async fn ori_mes_consentements(&self) -> Result<Vec<ConsentementOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/anciens/consentements", None)
            .await
    }

    pub async fn ori_consentir(&self, nature: &str) -> Result<(), ApiError> {
        self.ori_geste(
            "/orientation/anciens/consentements",
            json!({ "nature": nature }),
        )
        .await
    }

    pub async fn ori_consentement_retirer(&self, nature: &str) -> Result<(), ApiError> {
        self.ori_geste(
            "/orientation/anciens/consentements/retrait",
            json!({ "nature": nature }),
        )
        .await
    }

    pub async fn ori_devenir_effacer(&self) -> Result<(), ApiError> {
        self.ori_geste("/orientation/devenir/effacement", json!({}))
            .await
    }

    pub async fn ori_referentiels_copier(&self, de: Uuid, vers: Uuid) -> Result<(), ApiError> {
        self.ori_geste(
            "/orientation/referentiels/copie",
            json!({ "de": de, "vers": vers }),
        )
        .await
    }

    pub async fn ori_plan_copier(&self, de: Uuid, vers: Uuid) -> Result<(), ApiError> {
        self.ori_geste("/orientation/plan/copie", json!({ "de": de, "vers": vers }))
            .await
    }

    pub async fn ori_equipe(&self, activite: Uuid) -> Result<EquipeActiviteOri, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/activites/{activite}/equipe"),
            None,
        )
        .await
    }

    pub async fn ori_encadrant_retirer(&self, activite: Uuid, user: Uuid) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/activites/{activite}/encadrants/{user}/retrait"),
            json!({}),
        )
        .await
    }

    pub async fn ori_public_retirer(&self, activite: Uuid, public: Uuid) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/activites/{activite}/public/{public}/retrait"),
            json!({}),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn ori_activite_modifier(
        &self,
        id: Uuid,
        titre: &str,
        description: Option<String>,
        debut: DateTime<Utc>,
        fin: DateTime<Utc>,
        lieu: Option<String>,
        capacite: Option<i32>,
        version: i32,
    ) -> Result<(), ApiError> {
        self.ori_geste(
            &format!("/orientation/activites/{id}/modification"),
            json!({
                "titre": titre, "description": description, "debut": debut, "fin": fin,
                "lieu": lieu, "capacite": capacite, "version": version,
            }),
        )
        .await
    }

    /// Élèves du niveau qui n'ont aucune activité d'orientation.
    pub async fn ori_sans_activite(
        &self,
        niveau: Uuid,
    ) -> Result<Vec<EleveSansActiviteOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/niveaux/{niveau}/sans-activite"),
            None,
        )
        .await
    }

    pub async fn ori_reorientations_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<crate::ReorientationOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/reorientations?eleve_id={eleve}"),
            None,
        )
        .await
    }

    pub async fn ori_reorientation_demander(
        &self,
        eleve: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.ori_geste(
            "/orientation/reorientations",
            json!({ "eleve_id": eleve, "motif": motif }),
        )
        .await
    }
}
