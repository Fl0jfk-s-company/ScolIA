//! Inclusion (socle 35, IN1, IN6, IN9 et IN11) : référents, invités, journal, aménagements d'examen, liaisons entre
//! établissements et pilotage. Routes `/inclusion/…` d'`ent-api` ; le serveur juge tout.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct Referent {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub du: NaiveDate,
    pub actif: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Invitation {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub qualite: String,
    pub au: NaiveDate,
    pub nb_eleves: i64,
    pub etat: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EleveConfie {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LigneJournalInclusion {
    pub le: DateTime<Utc>,
    pub acteur_role: String,
    pub objet: String,
    pub action: String,
    #[serde(default)]
    pub acteur_nom: Option<String>,
    #[serde(default)]
    pub eleve_nom: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SessionExamen {
    pub id: Uuid,
    pub examen: String,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub ferme_le: Option<NaiveDate>,
    pub demandes_vivantes: i64,
    pub jours_avant_limite: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AccordeExamen {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub codes_accordes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CandidatExamen {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub mesures: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MesureExamen {
    pub code: String,
    #[serde(default)]
    pub libelle: String,
    pub accordee: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DemandeExamen {
    pub id: Uuid,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub nom: String,
    pub prenom: String,
    pub statut: String,
    pub empreinte: String,
    pub mesures: Vec<MesureExamen>,
    pub a_signer: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AFaireExamen {
    pub libelle: String,
    pub jours_avant_limite: i64,
    pub nom: String,
    pub prenom: String,
    pub motif: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReponseLiaisonVue {
    pub partie: String,
    pub reponse: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Liaison {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub sens: String,
    pub correspondant: String,
    pub statut: String,
    pub empreinte: String,
    pub mesures: Vec<String>,
    #[serde(default)]
    pub mesures_libelles: Vec<String>,
    pub reponses: Vec<ReponseLiaisonVue>,
    pub a_repondre: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CompteEtape {
    pub piste: String,
    pub etape: String,
    pub nombre: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EcheanceDossier {
    pub nom: String,
    pub prenom: String,
    pub piste: String,
    pub echeance: NaiveDate,
    pub en_retard: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TableauInclusion {
    pub dossiers: Vec<CompteEtape>,
    pub echeances: Vec<EcheanceDossier>,
    #[serde(default)]
    pub horizon_jours: i32,
    pub versions_a_signer: i64,
    pub mesures_non_lues: i64,
    pub mesures_a_relancer: i64,
    pub besoins_en_attente: i64,
    pub signalements_ouverts: i64,
    pub reunions_a_clore: i64,
    pub reunions_a_venir_30j: i64,
    pub accompagnements_en_cours: i64,
    pub accompagnements_sans_plage: i64,
    pub minutes_notifiees: i64,
    pub minutes_planifiees: i64,
}

/// `nombre` absent : moins de cinq élèves, masqué par le serveur.
#[derive(Clone, Debug, Deserialize)]
pub struct CelluleStatistique {
    pub rubrique: String,
    pub cle: String,
    pub nombre: Option<i64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConformiteDossier {
    pub piste: String,
    pub etape: String,
    pub echeance: Option<NaiveDate>,
    pub en_vigueur: bool,
    pub signatures: Vec<String>,
    pub lectures: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Conformite {
    pub dossiers: Vec<ConformiteDossier>,
    pub reunions_tenues: i64,
    pub derniere_reunion: Option<NaiveDate>,
    pub accompagnements_en_cours: i64,
    pub signalements_ouverts: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RetourEleve {
    pub libelle: String,
    pub avis: String,
    pub le: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EleveMesure {
    pub nom: String,
    pub prenom: String,
}

impl ApiClient {
    async fn agir_inclusion(&self, chemin: &str, corps: Option<Value>) -> Result<(), ApiError> {
        let _: Value = self.appel(Methode::Post, chemin, corps).await?;
        Ok(())
    }

    pub async fn inclusion_referents(&self) -> Result<Vec<Referent>, ApiError> {
        self.appel(Methode::Get, "/inclusion/referents", None).await
    }

    pub async fn inclusion_referent_designer(&self, agent: Uuid) -> Result<(), ApiError> {
        self.agir_inclusion("/inclusion/referents", Some(json!({ "agent_id": agent })))
            .await
    }

    pub async fn inclusion_referent_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/inclusion/referents/{id}"), None)
            .await
    }

    pub async fn inclusion_invitations(&self) -> Result<Vec<Invitation>, ApiError> {
        self.appel(Methode::Get, "/inclusion/invites", None).await
    }

    /// `qualite` : `enseignant_referent` ou `autre` ; `au` : dernier jour d'accès.
    pub async fn inclusion_inviter(
        &self,
        personne: Uuid,
        qualite: &str,
        au: NaiveDate,
        eleves: &[Uuid],
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            "/inclusion/invites",
            Some(json!({ "personne_id": personne, "qualite": qualite, "du": null, "au": au, "eleves": eleves })),
        )
        .await
    }

    pub async fn inclusion_invitation_revoquer(&self, id: Uuid) -> Result<(), ApiError> {
        self.agir_inclusion(&format!("/inclusion/invites/{id}/revocation"), None)
            .await
    }

    pub async fn inclusion_eleves_confies(&self) -> Result<Vec<EleveConfie>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mes-eleves", None)
            .await
    }

    pub async fn inclusion_journal(&self) -> Result<Vec<LigneJournalInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/journal?limite=200", None)
            .await
    }

    pub async fn inclusion_sessions_examen(&self) -> Result<Vec<SessionExamen>, ApiError> {
        self.appel(Methode::Get, "/inclusion/examens/sessions", None)
            .await
    }

    pub async fn inclusion_session_examen_creer(
        &self,
        examen: &str,
        libelle: &str,
        limite: NaiveDate,
        jour_examen: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            "/inclusion/examens/sessions",
            Some(json!({ "examen": examen, "libelle": libelle, "date_limite": limite, "date_examen": jour_examen })),
        )
        .await
    }

    pub async fn inclusion_session_examen_fermer(&self, id: Uuid) -> Result<(), ApiError> {
        self.agir_inclusion(&format!("/inclusion/examens/sessions/{id}/fermeture"), None)
            .await
    }

    pub async fn inclusion_candidats(&self, id: Uuid) -> Result<Vec<CandidatExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/examens/sessions/{id}/candidats"),
            None,
        )
        .await
    }

    /// `GET /inclusion/examens/sessions/{id}/accordes` : la liste de la session (INC-315), lecture tracée par le serveur.
    pub async fn inclusion_accordes(&self, id: Uuid) -> Result<Vec<AccordeExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/examens/sessions/{id}/accordes"),
            None,
        )
        .await
    }

    pub async fn inclusion_demandes_examen(
        &self,
        id: Uuid,
    ) -> Result<Vec<DemandeExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/examens/sessions/{id}/demandes"),
            None,
        )
        .await
    }

    pub async fn inclusion_demande_preparer(
        &self,
        session: Uuid,
        eleve: Uuid,
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            &format!("/inclusion/examens/sessions/{session}/demandes"),
            Some(json!({ "eleve_id": eleve, "reconduire_de": null })),
        )
        .await
    }

    /// `geste` : `abandon` ou `depot`.
    pub async fn inclusion_demande_geste(&self, id: Uuid, geste: &str) -> Result<(), ApiError> {
        self.agir_inclusion(&format!("/inclusion/examens/demandes/{id}/{geste}"), None)
            .await
    }

    pub async fn inclusion_demande_decider(
        &self,
        id: Uuid,
        mesures: &[(String, bool)],
    ) -> Result<(), ApiError> {
        let mesures: Vec<Value> = mesures
            .iter()
            .map(|(c, a)| json!({ "code": c, "accordee": a }))
            .collect();
        self.agir_inclusion(
            &format!("/inclusion/examens/demandes/{id}/decision"),
            Some(json!({ "mesures": mesures })),
        )
        .await
    }

    pub async fn inclusion_demande_signer(
        &self,
        id: Uuid,
        empreinte: &str,
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            &format!("/inclusion/examens/demandes/{id}/signature"),
            Some(json!({ "empreinte": empreinte })),
        )
        .await
    }

    pub async fn inclusion_examens_a_faire(&self) -> Result<Vec<AFaireExamen>, ApiError> {
        self.appel(Methode::Get, "/inclusion/examens/a-faire", None)
            .await
    }

    pub async fn inclusion_mes_demandes_examen(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DemandeExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/mes-demandes-examen?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_liaisons(&self) -> Result<Vec<Liaison>, ApiError> {
        self.appel(Methode::Get, "/inclusion/liaisons", None).await
    }

    pub async fn inclusion_liaison_proposer(
        &self,
        eleve: Uuid,
        correspondant: &str,
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            "/inclusion/liaisons",
            Some(json!({ "eleve_id": eleve, "correspondant": correspondant })),
        )
        .await
    }

    pub async fn inclusion_liaison_recevoir(
        &self,
        eleve: Uuid,
        correspondant: &str,
        codes: &[String],
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            "/inclusion/liaisons/arrivee",
            Some(json!({ "eleve_id": eleve, "correspondant": correspondant, "codes": codes })),
        )
        .await
    }

    /// `reponse` : `accord` ou `opposition`.
    pub async fn inclusion_liaison_repondre(
        &self,
        id: Uuid,
        reponse: &str,
        empreinte: &str,
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            &format!("/inclusion/liaisons/{id}/reponse"),
            Some(json!({ "reponse": reponse, "empreinte": empreinte })),
        )
        .await
    }

    /// `mode` : `papier` ou `lien`.
    pub async fn inclusion_liaison_transmettre(
        &self,
        id: Uuid,
        mode: &str,
    ) -> Result<(), ApiError> {
        self.agir_inclusion(
            &format!("/inclusion/liaisons/{id}/transmission"),
            Some(json!({ "mode": mode })),
        )
        .await
    }

    /// `geste` : `relecture` ou `abandon`.
    pub async fn inclusion_liaison_geste(&self, id: Uuid, geste: &str) -> Result<(), ApiError> {
        self.agir_inclusion(&format!("/inclusion/liaisons/{id}/{geste}"), None)
            .await
    }

    pub async fn inclusion_mes_liaisons(&self, eleve: Uuid) -> Result<Vec<Liaison>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/mes-liaisons?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_tableau(&self) -> Result<TableauInclusion, ApiError> {
        self.appel(Methode::Get, "/inclusion/pilotage/cycle", None)
            .await
    }

    pub async fn inclusion_statistiques(&self) -> Result<Vec<CelluleStatistique>, ApiError> {
        self.appel(Methode::Get, "/inclusion/pilotage/statistiques", None)
            .await
    }

    pub async fn inclusion_conformite(&self, eleve: Uuid) -> Result<Conformite, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/pilotage/conformite?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_retours_eleve(&self, eleve: Uuid) -> Result<Vec<RetourEleve>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/retours-eleve?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_eleves_par_mesure(
        &self,
        code: &str,
    ) -> Result<Vec<EleveMesure>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/eleves-par-mesure?code={code}"),
            None,
        )
        .await
    }
}
