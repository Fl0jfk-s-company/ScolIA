//! Sessions collectives (AG6) et programmes d'interventions (AG6b) : routes d'`ent-api`.

use ent_types::agenda_programmes::*;
use ent_types::agenda_sessions::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn sessions_collectives(&self) -> Result<ListeSessions, ApiError> {
        self.appel(Methode::Get, "/agenda/sessions", None).await
    }

    pub async fn session_collective(&self, id: Uuid) -> Result<SessionDetail, ApiError> {
        self.appel(Methode::Get, &format!("/agenda/sessions/{id}"), None)
            .await
    }

    pub async fn session_collective_creer(
        &self,
        n: &NouvelleSession,
    ) -> Result<SessionDetail, ApiError> {
        self.appel(Methode::Post, "/agenda/sessions", Some(corps(n)?))
            .await
    }

    pub async fn session_creneau_ajouter(
        &self,
        id: Uuid,
        n: &NouveauCreneau,
    ) -> Result<SessionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/sessions/{id}/creneaux"),
            Some(corps(n)?),
        )
        .await
    }

    pub async fn session_ouvrir(
        &self,
        id: Uuid,
        d: &OuvertureSession,
    ) -> Result<ResultatEnvoi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/sessions/{id}/ouvrir"),
            Some(corps(d)?),
        )
        .await
    }

    pub async fn session_fermer(&self, id: Uuid) -> Result<SessionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/sessions/{id}/fermer"),
            None,
        )
        .await
    }

    /// `creneau = None` : toute la session.
    pub async fn session_annuler(
        &self,
        id: Uuid,
        creneau: Option<Uuid>,
        a: &AnnulationSession,
    ) -> Result<ResultatEnvoi, ApiError> {
        let chemin = match creneau {
            Some(c) => format!("/agenda/sessions/{id}/creneaux/{c}/annuler"),
            None => format!("/agenda/sessions/{id}/annuler"),
        };
        self.appel(Methode::Post, &chemin, Some(corps(a)?)).await
    }

    pub async fn session_message(
        &self,
        id: Uuid,
        m: &MessageSession,
    ) -> Result<ResultatEnvoi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/sessions/{id}/message"),
            Some(corps(m)?),
        )
        .await
    }

    pub async fn session_inscrire(
        &self,
        creneau: Uuid,
        n: &InscrireSession,
    ) -> Result<SessionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/session-creneaux/{creneau}/inscrire"),
            Some(corps(n)?),
        )
        .await
    }

    pub async fn session_desinscrire(&self, inscription: Uuid) -> Result<SessionDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/session-inscriptions/{inscription}/annuler"),
            None,
        )
        .await
    }

    pub async fn session_pointer(
        &self,
        creneau: Uuid,
        p: &PointagesSession,
    ) -> Result<SessionDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/session-creneaux/{creneau}/pointages"),
            Some(corps(p)?),
        )
        .await
    }

    pub async fn session_lien_etat(&self, id: Uuid) -> Result<EtatLienSession, ApiError> {
        self.appel(Methode::Get, &format!("/agenda/sessions/{id}/lien"), None)
            .await
    }

    pub async fn session_lien_activer(
        &self,
        id: Uuid,
        a: &ActivationLien,
    ) -> Result<LienSessionCree, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/sessions/{id}/lien"),
            Some(corps(a)?),
        )
        .await
    }

    pub async fn session_lien_revoquer(&self, id: Uuid) -> Result<EtatLienSession, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/agenda/sessions/{id}/lien"),
            None,
        )
        .await
    }

    /// Page publique, sans session (le jeton voyage dans le corps).
    pub async fn seance_publique(&self, jeton: &str) -> Result<SeancePublique, ApiError> {
        let j = JetonSeance {
            jeton: jeton.to_string(),
        };
        self.appel(Methode::Post, "/public/seances/consulter", Some(corps(&j)?))
            .await
    }

    pub async fn session_voeux_regler(
        &self,
        id: Uuid,
        r: &ReglageVoeux,
    ) -> Result<SessionDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/sessions/{id}/par-voeux"),
            Some(corps(r)?),
        )
        .await
    }

    pub async fn session_voeux_deposer(
        &self,
        id: Uuid,
        v: &SaisieVoeux,
    ) -> Result<SessionDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/sessions/{id}/voeux"),
            Some(corps(v)?),
        )
        .await
    }

    pub async fn session_repartir(
        &self,
        id: Uuid,
        d: &DemandeRepartition,
    ) -> Result<ApercuRepartition, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/sessions/{id}/repartition"),
            Some(corps(d)?),
        )
        .await
    }

    pub async fn session_inscrits_csv(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.absp_csv(&format!("/agenda/sessions/{id}/inscrits.csv"))
            .await
    }

    pub async fn programmes_interventions(&self) -> Result<ListeProgrammes, ApiError> {
        self.appel(Methode::Get, "/agenda/programmes", None).await
    }

    pub async fn programme_interventions(&self, id: Uuid) -> Result<ProgrammeDetail, ApiError> {
        self.appel(Methode::Get, &format!("/agenda/programmes/{id}"), None)
            .await
    }

    pub async fn programme_creer(&self, n: &NouveauProgramme) -> Result<ProgrammeDetail, ApiError> {
        self.appel(Methode::Post, "/agenda/programmes", Some(corps(n)?))
            .await
    }

    pub async fn programme_responsables(
        &self,
        id: Uuid,
        r: &ResponsablesProgramme,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/programmes/{id}/responsables"),
            Some(corps(r)?),
        )
        .await
    }

    pub async fn programme_seance_ajouter(
        &self,
        id: Uuid,
        n: &NouvelleSeanceType,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/programmes/{id}/seances"),
            Some(corps(n)?),
        )
        .await
    }

    pub async fn programme_seance_modifier(
        &self,
        seance: Uuid,
        n: &NouvelleSeanceType,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/programme-seances/{seance}"),
            Some(corps(n)?),
        )
        .await
    }

    pub async fn programme_seance_supprimer(
        &self,
        seance: Uuid,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/agenda/programme-seances/{seance}"),
            None,
        )
        .await
    }

    pub async fn programme_couverture_csv(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/agenda/programmes/{id}/couverture.csv"))
            .await
    }

    pub async fn programme_bilan_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/agenda/programmes/{id}/bilan.pdf"))
            .await
    }

    pub async fn programme_positionner(
        &self,
        seance: Uuid,
        n: &SaisiePositionnement,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/programme-seances/{seance}/positionnements"),
            Some(corps(n)?),
        )
        .await
    }

    pub async fn programme_cahier_seances(
        &self,
        id: Uuid,
    ) -> Result<Vec<ent_types::cahier::SeanceCahierDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/positionnements/{id}/cahier"),
            None,
        )
        .await
    }

    pub async fn programme_cahier_inscrire(&self, id: Uuid, seance: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/positionnements/{id}/cahier/{seance}"),
            None,
        )
        .await
    }

    pub async fn programme_reviser(
        &self,
        id: Uuid,
        n: &SaisiePositionnement,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/positionnements/{id}"),
            Some(corps(n)?),
        )
        .await
    }

    pub async fn programme_decider(
        &self,
        id: Uuid,
        d: &DecisionPositionnement,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/positionnements/{id}/decision"),
            Some(corps(d)?),
        )
        .await
    }

    pub async fn programme_retirer(
        &self,
        id: Uuid,
        r: &RetraitPositionnement,
    ) -> Result<ProgrammeDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/positionnements/{id}/retirer"),
            Some(corps(r)?),
        )
        .await
    }
}
