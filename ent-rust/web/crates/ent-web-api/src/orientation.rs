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
pub struct MonActiviteOri {
    pub id: Uuid,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub volontaires: bool,
    pub inscription: Option<String>,
    pub presence: Option<String>,
    pub complet: bool,
    pub ouverte: bool,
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

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneSuiviOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub rencontre: Option<String>,
    pub activites_manquees: i64,
    pub carnet_recent: i64,
    pub voeux_affelnet: i64,
    pub affelnet_saisi: bool,
    pub admission: Option<String>,
    pub fiche_avenir: Option<String>,
    pub sans_solution: bool,
    pub reorientation_en_cours: bool,
    pub a_relancer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneNiveauOri {
    pub niveau_id: Uuid,
    pub libelle: String,
    pub eleves: i64,
    pub demi_journees_prevues: Option<i16>,
    pub demi_journees_tenues: i64,
    pub rencontres_attendues: i64,
    pub rencontres_faites: i64,
    pub affelnet_saisis: i64,
    pub fiches_validees: i64,
    pub fiches_reportees: i64,
    pub avis_a_donner: i64,
    pub sans_solution_ouverts: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EvenementFilOri {
    pub quand: DateTime<Utc>,
    pub nature: String,
    pub titre: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommentaireCarnetOri {
    pub texte: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntreeCarnetOri {
    pub id: Uuid,
    pub nature: String,
    pub titre: String,
    pub contenu: Option<String>,
    pub visibilite: String,
    pub modifie_le: DateTime<Utc>,
    #[serde(default)]
    pub version: i32,
    #[serde(default)]
    pub commentaires: Vec<CommentaireCarnetOri>,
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

    /// `POST /orientation/entretiens` : demande d'entretien pour un élève.
    pub async fn ori_entretien_demander(&self, eleve: Uuid, motif: &str) -> Result<(), ApiError> {
        self.ori_ordre(
            "/orientation/entretiens",
            serde_json::json!({ "eleve_id": eleve, "motif": motif }),
        )
        .await
    }

    /// `POST /orientation/entretiens/{id}/planification`.
    pub async fn ori_entretien_planifier(
        &self,
        id: Uuid,
        responsable: Uuid,
        prevu_le: DateTime<Utc>,
        lieu: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/entretiens/{id}/planification"),
            serde_json::json!({ "responsable_user_id": responsable, "prevu_le": prevu_le, "lieu": lieu }),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/inscriptions`.
    pub async fn ori_inscrire(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/inscriptions"),
            serde_json::json!({ "eleve_id": eleve }),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/inscriptions/{eleve}/retrait`.
    pub async fn ori_desinscrire(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/inscriptions/{eleve}/retrait"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/activites/{id}/encadrants`.
    pub async fn ori_encadrant_ajouter(&self, id: Uuid, user: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/activites/{id}/encadrants"),
            serde_json::json!({ "user_id": user }),
        )
        .await
    }

    /// `GET /orientation/tableau/eleves?a_relancer=` : suivi des élèves du périmètre.
    pub async fn ori_suivi_eleves(&self, a_relancer: bool) -> Result<Vec<LigneSuiviOri>, ApiError> {
        let q = if a_relancer { "?a_relancer=true" } else { "" };
        self.appel(
            Methode::Get,
            &format!("/orientation/tableau/eleves{q}"),
            None,
        )
        .await
    }

    /// `GET /orientation/tableau/niveaux` : vue de direction par niveau.
    pub async fn ori_suivi_niveaux(&self) -> Result<Vec<LigneNiveauOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/tableau/niveaux", None)
            .await
    }

    /// `GET /orientation/psy/faits` : les entretiens que la psychologue a elle-même partagés.
    pub async fn ori_faits_psy(&self) -> Result<Vec<FaitPsyOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/psy/faits", None)
            .await
    }

    /// `POST /orientation/psy/faits` : partage un fait d'entretien, sans contenu.
    pub async fn ori_fait_psy_partager(
        &self,
        eleve: Uuid,
        tenu_le: &str,
        avec_famille: bool,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/orientation/psy/faits",
                Some(serde_json::json!({ "eleve_id": eleve, "tenu_le": tenu_le, "avec_famille": avec_famille })),
            )
            .await?;
        Ok(())
    }

    /// `POST /orientation/psy/faits/{id}/retrait`.
    pub async fn ori_fait_psy_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/orientation/psy/faits/{id}/retrait"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(())
    }

    /// `GET /orientation/fil?eleve_id=`.
    pub async fn ori_fil(&self, eleve: Uuid) -> Result<Vec<EvenementFilOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/fil?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `GET /orientation/carnet?eleve_id=` : carnet d'un élève, selon ce que le serveur laisse voir.
    pub async fn ori_carnet(&self, eleve: Uuid) -> Result<Vec<EntreeCarnetOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/carnet?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `GET /orientation/eleves/{id}/activites` : activités publiées, vues par l'élève ou sa famille.
    pub async fn ori_activites_eleve(&self, eleve: Uuid) -> Result<Vec<MonActiviteOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/eleves/{eleve}/activites"),
            None,
        )
        .await
    }

    /// Inscription (`true`) ou désinscription de l'élève par lui-même.
    pub async fn ori_m_inscrire(
        &self,
        eleve: Uuid,
        activite: Uuid,
        inscrire: bool,
    ) -> Result<(), ApiError> {
        let suite = if inscrire { "inscription" } else { "retrait" };
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/orientation/eleves/{eleve}/activites/{activite}/{suite}"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(())
    }

    /// `GET /orientation/eleves/{id}/rencontres` : famille (son enfant) ou élève (les siennes).
    pub async fn ori_rencontres_eleve(&self, eleve: Uuid) -> Result<Vec<RencontreOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/eleves/{eleve}/rencontres"),
            None,
        )
        .await
    }

    /// `GET /orientation/eleves/{id}/entretiens` : la famille et l'élève ne reçoivent que les suites publiées.
    pub async fn ori_entretiens_eleve(&self, eleve: Uuid) -> Result<Vec<EntretienOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/eleves/{eleve}/entretiens"),
            None,
        )
        .await
    }

    /// `POST /orientation/rencontres/{id}/reponse` : la famille accepte la date, ou décline avec un motif.
    pub async fn ori_rencontre_repondre(
        &self,
        id: Uuid,
        accepte: bool,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/rencontres/{id}/reponse"),
            serde_json::json!({ "accepte": accepte, "motif": motif }),
        )
        .await
    }

    /// `POST /orientation/carnet/{id}/modification` (élève) ; `version` lue évite d'écraser un autre onglet.
    pub async fn ori_carnet_modifier(
        &self,
        id: Uuid,
        titre: &str,
        contenu: Option<&str>,
        visibilite: &str,
        version: i32,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/carnet/{id}/modification"),
            serde_json::json!({ "titre": titre, "contenu": contenu, "visibilite": visibilite, "version": version }),
        )
        .await
    }

    pub async fn ori_carnet_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/carnet/{id}/suppression"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/carnet/{id}/commentaires` (équipe).
    pub async fn ori_carnet_commenter(&self, id: Uuid, texte: &str) -> Result<(), ApiError> {
        self.ori_ordre(
            &format!("/orientation/carnet/{id}/commentaires"),
            serde_json::json!({ "texte": texte }),
        )
        .await
    }

    /// `GET /orientation/carnet` : le carnet de l'élève connecté.
    pub async fn ori_mon_carnet(&self) -> Result<Vec<EntreeCarnetOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/carnet", None).await
    }

    /// `POST /orientation/carnet` : l'élève écrit dans son carnet.
    pub async fn ori_carnet_ecrire(
        &self,
        nature: &str,
        titre: &str,
        contenu: Option<&str>,
        visibilite: &str,
    ) -> Result<(), ApiError> {
        self.ori_ordre(
            "/orientation/carnet",
            serde_json::json!({ "nature": nature, "titre": titre, "contenu": contenu, "visibilite": visibilite }),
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

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct FaitPsyOri {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub tenu_le: String,
    pub avec_famille: bool,
}
