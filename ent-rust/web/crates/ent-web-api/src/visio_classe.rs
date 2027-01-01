//! Visio (socle 33) : ce qui se passe dans la salle (modération, main levée, conversation, signalement, sondage,
//! sous-groupes, charte, préférences) et ce qui se lit après (présence, historique). Les droits et les règles sont
//! ceux du serveur.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, EntreeVisio, Methode};

/// Un geste de modération, tel que le serveur l'attend (`geste` et ses paramètres).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "geste", rename_all = "snake_case")]
pub enum GesteModeration {
    AdmettreTous,
    Cohote {
        personne_id: Uuid,
    },
    Parole {
        personne_id: Uuid,
        donnee: bool,
    },
    Partage {
        personne_id: Uuid,
        autorise: bool,
    },
    CouperMicro {
        personne_id: Option<Uuid>,
    },
    EteindreCamera {
        personne_id: Uuid,
    },
    VerrouillerMicros {
        verrouille: bool,
    },
    VerrouillerCameras {
        verrouille: bool,
    },
    VerrouillerSalle {
        verrouille: bool,
    },
    Chat {
        ouvert: bool,
    },
    Exclure {
        personne_id: Uuid,
        motif_code: String,
    },
    Prolonger,
    BaisserMain {
        personne_id: Uuid,
    },
    TraiterSignalement {
        signalement_id: Uuid,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SondageSalleVisio {
    pub id: Uuid,
    pub question: String,
    pub nominatif: bool,
    pub clos: bool,
    /// (rang, libellé, nombre de réponses si on a le droit de le voir).
    pub options: Vec<(i16, String, Option<i64>)>,
    #[serde(default)]
    pub reponses: Vec<(Uuid, i16)>,
    pub ma_reponse: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SousGroupeSalleVisio {
    pub id: Uuid,
    pub rang: i16,
    pub fin_prevue: DateTime<Utc>,
    pub membres: Vec<Uuid>,
}

/// Dispositif « suit à distance » en vigueur (VIS-246), sans motif.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DistanceVisio {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

/// Présence proposée d'un élève à un cours à distance.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PresenceVisioProposee {
    pub eleve_id: Uuid,
    pub nom: String,
    /// `present`, `retard`, `sorti_tot` ou `jamais_connecte`.
    pub statut: String,
    pub minutes: i32,
    pub deconnexions: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConnexionVisio {
    pub session_id: Uuid,
    pub contexte: String,
    pub entree_le: DateTime<Utc>,
    pub sortie_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesSalleVisio {
    pub audio_seul: bool,
    pub camera_coupee: bool,
    pub flou_arriere_plan: bool,
    pub agrandir_partage: bool,
    pub epingler_interprete: bool,
    pub raccourcis_clavier: bool,
}

impl Default for PreferencesSalleVisio {
    fn default() -> Self {
        Self {
            audio_seul: false,
            camera_coupee: false,
            flou_arriere_plan: false,
            agrandir_partage: false,
            epingler_interprete: true,
            raccourcis_clavier: true,
        }
    }
}

#[derive(Deserialize)]
struct Charte {
    lue: bool,
}

/// Année scolaire en cours, telle que le serveur la compte (année civile du jour de Paris).
pub fn annee_charte(maintenant: DateTime<Utc>) -> i32 {
    maintenant.year()
}

impl ApiClient {
    async fn visio_salle_geste(&self, chemin: String, corps: Value) -> Result<(), ApiError> {
        self.appel::<Value>(Methode::Post, &chemin, Some(corps))
            .await
            .map(|_| ())
    }

    pub async fn visio_moderer(
        &self,
        session: Uuid,
        geste: &GesteModeration,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(geste).map_err(|_| ApiError::Invalide(String::new()))?;
        self.visio_salle_geste(format!("/visio/sessions/{session}/moderation"), corps)
            .await
    }

    pub async fn visio_lever_main(&self, session: Uuid, levee: bool) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/main"),
            json!({ "levee": levee }),
        )
        .await
    }

    /// `nature` : `message`, `reaction` ou `annonce` (hôte). Sans destinataire : à toute la salle.
    pub async fn visio_ecrire(
        &self,
        session: Uuid,
        nature: &str,
        texte: &str,
        destinataire: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/messages"),
            json!({ "nature": nature, "texte": texte, "destinataire_id": destinataire }),
        )
        .await
    }

    pub async fn visio_signaler(&self, session: Uuid, motif: &str) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/signaler"),
            json!({ "motif_code": motif }),
        )
        .await
    }

    /// Conseil ou instance : ces personnes sortent de la salle pendant une délibération et devront y être réadmises.
    pub async fn visio_mettre_a_part(
        &self,
        session: Uuid,
        personnes: &[Uuid],
    ) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/mettre-a-part"),
            json!({ "personnes": personnes }),
        )
        .await
    }

    pub async fn visio_conserver_chat(&self, session: Uuid) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/conserver-chat"),
            json!({}),
        )
        .await
    }

    pub async fn visio_sondage(
        &self,
        session: Uuid,
    ) -> Result<Option<SondageSalleVisio>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/visio/sessions/{session}/sondage"),
            None,
        )
        .await
    }

    pub async fn visio_lancer_sondage(
        &self,
        session: Uuid,
        question: &str,
        options: &[String],
        nominatif: bool,
    ) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/sondage"),
            json!({ "question": question, "options": options, "nominatif": nominatif }),
        )
        .await
    }

    /// Répondre (`rang`) ou, pour l'hôte, clore (`None`).
    pub async fn visio_repondre_sondage(
        &self,
        session: Uuid,
        sondage: Uuid,
        rang: Option<i16>,
    ) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/sondage/{sondage}"),
            json!({ "rang": rang }),
        )
        .await
    }

    pub async fn visio_former_sous_groupes(
        &self,
        session: Uuid,
        groupes: &[Vec<Uuid>],
        duree_min: i64,
    ) -> Result<Vec<SousGroupeSalleVisio>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/visio/sessions/{session}/sous-groupes"),
            Some(json!({ "groupes": groupes, "duree_min": duree_min })),
        )
        .await
    }

    pub async fn visio_rappeler_sous_groupes(&self, session: Uuid) -> Result<(), ApiError> {
        self.visio_salle_geste(
            format!("/visio/sessions/{session}/sous-groupes/rappeler"),
            json!({}),
        )
        .await
    }

    pub async fn visio_entrer_sous_groupe(
        &self,
        session: Uuid,
        groupe: Uuid,
    ) -> Result<EntreeVisio, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/visio/sessions/{session}/sous-groupes/{groupe}/entrer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn visio_charte_lue(&self) -> Result<bool, ApiError> {
        let c: Charte = self.appel(Methode::Get, "/visio/charte", None).await?;
        Ok(c.lue)
    }

    pub async fn visio_accuser_charte(&self) -> Result<(), ApiError> {
        self.visio_salle_geste("/visio/charte".to_string(), json!({}))
            .await
    }

    pub async fn visio_distances(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<DistanceVisio>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/visio/distances?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// Vie scolaire et direction : tous les cours de la période.
    pub async fn visio_distance_poser(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel::<Value>(
            Methode::Post,
            "/visio/distances",
            Some(json!({ "eleve_id": eleve, "du": du, "au": au })),
        )
        .await
        .map(|_| ())
    }

    pub async fn visio_distance_lever(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<Value>(
            Methode::Patch,
            &format!("/visio/distances/{id}"),
            Some(json!({ "au": null })),
        )
        .await
        .map(|_| ())
    }

    pub async fn visio_preferences(&self) -> Result<PreferencesSalleVisio, ApiError> {
        self.appel(Methode::Get, "/visio/preferences", None).await
    }

    pub async fn visio_enregistrer_preferences(
        &self,
        p: PreferencesSalleVisio,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(p).map_err(|_| ApiError::Invalide(String::new()))?;
        self.appel::<Value>(Methode::Put, "/visio/preferences", Some(corps))
            .await
            .map(|_| ())
    }

    /// Présence proposée d'un cours clos (professeur de la séance ou vie scolaire). Rien n'est écrit dans l'appel.
    pub async fn visio_presence_seance(
        &self,
        seance: Uuid,
    ) -> Result<Vec<PresenceVisioProposee>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/visio/seances/{seance}/presence"),
            None,
        )
        .await
    }

    pub async fn visio_historique(&self) -> Result<Vec<ConnexionVisio>, ApiError> {
        self.appel(Methode::Get, "/visio/historique", None).await
    }
}
