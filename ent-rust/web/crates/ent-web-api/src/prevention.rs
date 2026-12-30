//! Prévention des atteintes aux élèves (migration 7010) : routes `/prevention…` d'`ent-api`. Le serveur décide de tout
//! (droits, désignations, 404 neutre) ; ce client transporte. Aucune réponse d'élève ne passe par ces routes.

use ent_types::prevention::{
    CampagneDetailDto, CampagneDto, CampagneFamilleDto, DesignerBody, EntretienFaitBody,
    EtatSeanceBody, FaitGraveDto, NouveauFaitGraveBody, NouvelEntretienBody, NouvelleCampagneBody,
    NouvelleEnveloppeBody, NouvelleSeanceBody, OppositionBody, ReglagesPreventionDto,
    TransmissionFaitBody,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct SourceFaitApi {
    pub source_type: String,
    pub source_id: Uuid,
    pub date_faits: chrono::NaiveDate,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct TypeIncidentFaitApi {
    pub id: Uuid,
    pub libelle: String,
    pub a_verifier: bool,
}

impl ApiClient {
    pub async fn prevention_reglages(&self) -> Result<ReglagesPreventionDto, ApiError> {
        self.appel(Methode::Get, "/prevention/reglages", None).await
    }

    pub async fn prevention_regler(&self, r: &ReglagesPreventionDto) -> Result<(), ApiError> {
        self.prevention_envoyer("/prevention/reglages", Some(corps(r)?))
            .await
    }

    pub async fn prevention_campagnes(&self) -> Result<Vec<CampagneDto>, ApiError> {
        self.appel(Methode::Get, "/prevention/campagnes", None)
            .await
    }

    pub async fn prevention_creer_campagne(
        &self,
        b: &NouvelleCampagneBody,
    ) -> Result<(), ApiError> {
        self.prevention_envoyer("/prevention/campagnes", Some(corps(b)?))
            .await
    }

    pub async fn prevention_campagne(&self, id: Uuid) -> Result<CampagneDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/prevention/campagnes/{id}"), None)
            .await
    }

    pub async fn prevention_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.prevention_envoyer(&format!("/prevention/campagnes/{id}/cloture"), None)
            .await
    }

    pub async fn prevention_designer(&self, id: Uuid, b: &DesignerBody) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/campagnes/{id}/designations"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prevention_retirer_designe(&self, designation: Uuid) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/designations/{designation}/retrait"),
            None,
        )
        .await
    }

    pub async fn prevention_prevoir_seance(
        &self,
        campagne: Uuid,
        b: &NouvelleSeanceBody,
    ) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/campagnes/{campagne}/seances"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prevention_etat_seance(
        &self,
        seance: Uuid,
        b: &EtatSeanceBody,
    ) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/seances/{seance}/etat"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prevention_sceller(&self, b: &NouvelleEnveloppeBody) -> Result<(), ApiError> {
        self.prevention_envoyer("/prevention/enveloppes", Some(corps(b)?))
            .await
    }

    pub async fn prevention_detruire(&self, enveloppe: Uuid) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/enveloppes/{enveloppe}/destruction"),
            None,
        )
        .await
    }

    /// Nombre de responsables prévenus.
    pub async fn prevention_informer_familles(&self, campagne: Uuid) -> Result<u64, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/prevention/campagnes/{campagne}/information-familles"),
                None,
            )
            .await?;
        Ok(v.get("prevenus").and_then(|n| n.as_u64()).unwrap_or(0))
    }

    pub async fn prevention_opposition(
        &self,
        campagne: Uuid,
        b: &OppositionBody,
    ) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/campagnes/{campagne}/oppositions"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prevention_retirer_opposition(&self, opposition: Uuid) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/oppositions/{opposition}/retrait"),
            None,
        )
        .await
    }

    pub async fn prevention_ouvrir_entretien(
        &self,
        campagne: Uuid,
        b: &NouvelEntretienBody,
    ) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/campagnes/{campagne}/entretiens"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prevention_entretien_fait(
        &self,
        entretien: Uuid,
        b: &EntretienFaitBody,
    ) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/entretiens/{entretien}/fait"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prevention_famille(&self) -> Result<Vec<CampagneFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/prevention/famille", None).await
    }

    pub async fn prevention_famille_opposer(
        &self,
        campagne: Uuid,
        eleve: Uuid,
        opposer: bool,
    ) -> Result<(), ApiError> {
        let geste = if opposer { "opposition" } else { "retrait" };
        self.prevention_envoyer(
            &format!("/prevention/famille/campagnes/{campagne}/{geste}"),
            Some(corps(&OppositionBody { eleve_id: eleve })?),
        )
        .await
    }

    pub async fn prevention_faits_graves(&self) -> Result<Vec<FaitGraveDto>, ApiError> {
        self.appel(Methode::Get, "/prevention/faits-graves", None)
            .await
    }

    pub async fn prevention_noter_fait(&self, b: &NouveauFaitGraveBody) -> Result<(), ApiError> {
        self.prevention_envoyer("/prevention/faits-graves", Some(corps(b)?))
            .await
    }

    pub async fn prevention_transmettre_fait(
        &self,
        fait: Uuid,
        b: &TransmissionFaitBody,
    ) -> Result<(), ApiError> {
        self.prevention_envoyer(
            &format!("/prevention/faits-graves/{fait}/transmission"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn prevention_sources_faits(&self) -> Result<Vec<SourceFaitApi>, ApiError> {
        self.appel(Methode::Get, "/prevention/faits-graves/sources", None)
            .await
    }

    pub async fn prevention_noter_depuis_source(
        &self,
        source: &SourceFaitApi,
        categorie: &str,
        resume: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/prevention/faits-graves/sources",
            Some(serde_json::json!({ "source_type": source.source_type, "source_id": source.source_id,
                "categorie": categorie, "resume": resume })),
        )
        .await
    }

    pub async fn prevention_types_incident(&self) -> Result<Vec<TypeIncidentFaitApi>, ApiError> {
        self.appel(Methode::Get, "/prevention/faits-graves/types", None)
            .await
    }

    pub async fn prevention_regler_type_incident(
        &self,
        id: Uuid,
        a_verifier: bool,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/prevention/faits-graves/types/{id}"),
            Some(serde_json::json!({ "a_verifier": a_verifier })),
        )
        .await
    }

    /// Écriture dont la réponse (identifiant ou rien) n'est pas lue.
    async fn prevention_envoyer(
        &self,
        chemin: &str,
        b: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, b).await?;
        Ok(())
    }
}
