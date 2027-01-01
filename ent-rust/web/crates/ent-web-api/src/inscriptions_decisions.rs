//! Décisions d'admission (socle 3, lot I5) : routes `/inscriptions/*` d'`ent-api/src/inscriptions_decisions.rs` ;
//! types d'`ent-types::inscriptions_decisions`. Les droits (`inscriptions.decider`, `inscriptions.avis`…), les
//! règles de capacité, de déport, de plage calme et de publication restent décidés par le serveur ; ce client transporte.

use ent_types::inscriptions_decisions::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

fn filtre(campagne: Option<Uuid>, statut: Option<&str>) -> String {
    let mut p = Vec::new();
    if let Some(c) = campagne {
        p.push(format!("campagne_id={c}"));
    }
    if let Some(s) = statut {
        p.push(format!("statut={s}"));
    }
    if p.is_empty() {
        String::new()
    } else {
        format!("?{}", p.join("&"))
    }
}

impl ApiClient {
    /// `GET /inscriptions/dossiers/{id}/decisions` : l'historique des décisions.
    pub async fn inscription_decisions(&self, dossier: Uuid) -> Result<Vec<DecisionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/decisions"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/decisions`.
    pub async fn inscription_decider(
        &self,
        dossier: Uuid,
        b: &DecisionCompleteBody,
    ) -> Result<DecisionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/decisions"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/decisions/revoir` : revenir sur une décision déjà prise.
    pub async fn inscription_revoir_decision(
        &self,
        dossier: Uuid,
        b: &DecisionCompleteBody,
    ) -> Result<DecisionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/decisions/revoir"),
            corps(b)?,
        )
        .await
    }

    /// `GET /inscriptions/decisions/{id}/courrier.pdf` : le courrier à l'en-tête de l'établissement.
    pub async fn inscription_courrier_pdf(&self, decision: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/inscriptions/decisions/{decision}/courrier.pdf")),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `GET /inscriptions/decisions/{id}/courrier` : l'objet et le corps du courrier à la famille.
    pub async fn inscription_courrier(&self, decision: Uuid) -> Result<CourrierDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/decisions/{decision}/courrier"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/decisions/{id}/publier`.
    pub async fn inscription_publier_decision(
        &self,
        decision: Uuid,
        b: &PublierBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/decisions/{decision}/publier"),
            corps(b)?,
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/avis`.
    pub async fn inscription_avis(&self, dossier: Uuid) -> Result<Vec<AvisDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/avis"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/avis`.
    pub async fn inscription_donner_avis(
        &self,
        dossier: Uuid,
        b: &AvisBody,
    ) -> Result<AvisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/avis"),
            corps(b)?,
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/deport`.
    pub async fn inscription_deport(&self, dossier: Uuid) -> Result<DeportEtatDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/deport"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/deport` : se déporter (conflit d'intérêts).
    pub async fn inscription_se_deporter(
        &self,
        dossier: Uuid,
        motif: &str,
    ) -> Result<DeportEtatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/deport"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/conditions`.
    pub async fn inscription_conditions(
        &self,
        dossier: Uuid,
    ) -> Result<ConditionsDossierDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/conditions"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/conditions/reevaluer`.
    pub async fn inscription_reevaluer_conditions(
        &self,
        dossier: Uuid,
    ) -> Result<ConditionsDossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/conditions/reevaluer"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/campagnes/{id}/affectes` : lire ou importer la liste des élèves affectés.
    pub async fn inscription_importer_affectes(
        &self,
        campagne: Uuid,
        b: &crate::ImportAffectesBody,
    ) -> Result<crate::ImportAffectesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{campagne}/affectes"),
            corps(b)?,
        )
        .await
    }

    pub async fn inscription_contacts(
        &self,
    ) -> Result<Vec<crate::ContactInscriptionDto>, ApiError> {
        self.appel(Methode::Get, "/inscriptions/contacts", None)
            .await
    }

    pub async fn inscription_avis_externes(
        &self,
        dossier: uuid::Uuid,
    ) -> Result<Vec<crate::AvisExterneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/avis-externes"),
            None,
        )
        .await
    }

    pub async fn inscription_demander_avis_externe(
        &self,
        dossier: uuid::Uuid,
        b: &crate::DemandeAvisExterneBody,
    ) -> Result<Vec<crate::AvisExterneDto>, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/avis-externes"),
            Some(corps),
        )
        .await
    }

    pub async fn inscription_sessions_tests(
        &self,
        campagne: uuid::Uuid,
    ) -> Result<Vec<crate::SessionTestDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/campagnes/{campagne}/sessions-tests"),
            None,
        )
        .await
    }

    pub async fn inscription_creer_session_test(
        &self,
        campagne: uuid::Uuid,
        b: &crate::SessionTestBody,
    ) -> Result<Vec<crate::SessionTestDto>, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{campagne}/sessions-tests"),
            Some(corps),
        )
        .await
    }

    pub async fn inscription_ajouter_candidats_test(
        &self,
        session: uuid::Uuid,
        dossiers: Vec<uuid::Uuid>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "dossiers": dossiers });
        self.appel::<Option<serde_json::Value>>(
            Methode::Post,
            &format!("/inscriptions/sessions-tests/{session}/candidats"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    pub async fn inscription_convoquer_session_test(
        &self,
        session: uuid::Uuid,
    ) -> Result<u32, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/sessions-tests/{session}/convocations"),
            None,
        )
        .await
    }

    pub async fn inscription_presence_test(
        &self,
        session: uuid::Uuid,
        dossier: uuid::Uuid,
        presence: Option<&str>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "dossier_id": dossier, "presence": presence });
        self.appel::<Option<serde_json::Value>>(
            Methode::Post,
            &format!("/inscriptions/sessions-tests/{session}/presence"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    pub async fn depart_documents(
        &self,
        depart: uuid::Uuid,
    ) -> Result<Vec<crate::DocumentTransmissibleDto>, ApiError> {
        self.appel(Methode::Get, &format!("/departs/{depart}/documents"), None)
            .await
    }

    pub async fn depart_transmissions(
        &self,
        depart: uuid::Uuid,
    ) -> Result<Vec<crate::TransmissionDepartDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/departs/{depart}/transmissions"),
            None,
        )
        .await
    }

    pub async fn depart_fermer_lien(
        &self,
        depart: Uuid,
        transmission: Uuid,
    ) -> Result<Vec<crate::TransmissionDepartDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/departs/{depart}/transmissions/{transmission}/fermer"),
            None,
        )
        .await
    }

    pub async fn depart_transmettre(
        &self,
        depart: uuid::Uuid,
        b: &crate::TransmissionBody,
    ) -> Result<Vec<crate::TransmissionDepartDto>, ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/departs/{depart}/transmissions"),
            Some(corps),
        )
        .await
    }

    pub async fn inscription_publier_sur_le_site(
        &self,
        campagne: uuid::Uuid,
        visible: bool,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "visible": visible });
        self.appel::<Option<serde_json::Value>>(
            Methode::Post,
            &format!("/inscriptions/campagnes/{campagne}/page-publique"),
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    /// `id` absent : nouveau contact.
    pub async fn inscription_enregistrer_contact(
        &self,
        id: Option<Uuid>,
        b: &crate::ContactInscriptionBody,
    ) -> Result<Vec<crate::ContactInscriptionDto>, ApiError> {
        let chemin = match id {
            Some(id) => format!("/inscriptions/contacts/{id}"),
            None => "/inscriptions/contacts".to_string(),
        };
        self.appel(Methode::Post, &chemin, corps(b)?).await
    }

    pub async fn inscription_supprimer_contact(
        &self,
        id: Uuid,
    ) -> Result<Vec<crate::ContactInscriptionDto>, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/inscriptions/contacts/{id}"),
            None,
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/frais` : frais et acompte déjà facturés au titre du dossier.
    pub async fn inscription_frais(
        &self,
        dossier: Uuid,
    ) -> Result<Vec<crate::FraisInscriptionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{dossier}/frais"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/frais`.
    pub async fn inscription_facturer_frais(
        &self,
        dossier: Uuid,
        b: &crate::FraisInscriptionBody,
    ) -> Result<Vec<crate::FraisInscriptionDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/frais"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/conditions/{code}/remplir`.
    pub async fn inscription_remplir_condition(
        &self,
        dossier: Uuid,
        code: &str,
        b: &RemplirConditionBody,
    ) -> Result<ConditionsDossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/conditions/{code}/remplir"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/conditions/{code}/lever` : lever une condition, avec son motif.
    pub async fn inscription_lever_condition(
        &self,
        dossier: Uuid,
        code: &str,
        motif: &str,
    ) -> Result<ConditionsDossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{dossier}/conditions/{code}/lever"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /inscriptions/campagnes/{id}/conditions` : les conditions de confirmation exigées par la campagne.
    pub async fn inscription_conditions_campagne(
        &self,
        campagne: Uuid,
    ) -> Result<Vec<String>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/campagnes/{campagne}/conditions"),
            None,
        )
        .await
    }

    /// `PUT /inscriptions/campagnes/{id}/conditions`.
    pub async fn inscription_definir_conditions_campagne(
        &self,
        campagne: Uuid,
        b: &ConditionsCampagneBody,
    ) -> Result<Vec<String>, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/inscriptions/campagnes/{campagne}/conditions"),
            corps(b)?,
        )
        .await
    }

    /// `GET /inscriptions/offres/{id}/liste-attente`.
    pub async fn inscription_liste_attente(
        &self,
        offre: Uuid,
    ) -> Result<ListeAttenteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/offres/{offre}/liste-attente"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/offres/{id}/liste-attente/designer` : désigner les suivants pour les places libres.
    pub async fn inscription_designer_suivants(
        &self,
        offre: Uuid,
    ) -> Result<ListeAttenteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/offres/{offre}/liste-attente/designer"),
            None,
        )
        .await
    }

    /// `GET /inscriptions/propositions` : les places proposées, filtrées par campagne et statut.
    pub async fn inscription_propositions(
        &self,
        campagne: Option<Uuid>,
        statut: Option<&str>,
    ) -> Result<Vec<PropositionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/propositions{}", filtre(campagne, statut)),
            None,
        )
        .await
    }

    /// `POST /inscriptions/propositions/{id}/envoyer`.
    pub async fn inscription_envoyer_proposition(
        &self,
        id: Uuid,
        b: &EnvoyerPropositionBody,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/propositions/{id}/envoyer"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/propositions/{id}/ecarter`.
    pub async fn inscription_ecarter_proposition(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/propositions/{id}/ecarter"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /inscriptions/propositions/{id}/accepter-au-guichet`.
    pub async fn inscription_accepter_au_guichet(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/propositions/{id}/accepter-au-guichet"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn inscription_rappeler_proposition(
        &self,
        id: Uuid,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/propositions/{id}/rappeler"),
            None,
        )
        .await
    }

    pub async fn inscription_prolonger_proposition(
        &self,
        id: Uuid,
        body: &ProlongerPropositionBody,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/propositions/{id}/prolonger"),
            corps(body)?,
        )
        .await
    }

    /// `POST /inscriptions/propositions/{id}/constater-expiration`.
    pub async fn inscription_constater_expiration(
        &self,
        id: Uuid,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/propositions/{id}/constater-expiration"),
            None,
        )
        .await
    }

    /// `GET /inscriptions/commissions`.
    pub async fn inscription_commissions(
        &self,
        campagne: Option<Uuid>,
        statut: Option<&str>,
    ) -> Result<Vec<CommissionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/commissions{}", filtre(campagne, statut)),
            None,
        )
        .await
    }

    /// `POST /inscriptions/commissions`.
    pub async fn inscription_creer_commission(
        &self,
        b: &CommissionBody,
    ) -> Result<CommissionDto, ApiError> {
        self.appel(Methode::Post, "/inscriptions/commissions", corps(b)?)
            .await
    }

    /// `GET /inscriptions/commissions/{id}`.
    pub async fn inscription_commission(&self, id: Uuid) -> Result<CommissionDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/commissions/{id}"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/commissions/{id}/dossiers` : ajouter ou retirer des dossiers à l'ordre du jour.
    pub async fn inscription_commission_dossiers(
        &self,
        id: Uuid,
        b: &CommissionDossiersBody,
    ) -> Result<CommissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/commissions/{id}/dossiers"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/commissions/{id}/decisions` : décisions en lot, avec le récapitulatif par dossier.
    pub async fn inscription_commission_decisions(
        &self,
        id: Uuid,
        b: &DecisionsEnLotBody,
    ) -> Result<RecapitulatifLotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/commissions/{id}/decisions"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/commissions/{id}/publier`.
    pub async fn inscription_commission_publier(
        &self,
        id: Uuid,
        b: &PublierBody,
    ) -> Result<PublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/commissions/{id}/publier"),
            corps(b)?,
        )
        .await
    }

    /// `POST /inscriptions/commissions/{id}/cloturer`.
    pub async fn inscription_commission_cloturer(
        &self,
        id: Uuid,
        b: &CommissionClotureBody,
    ) -> Result<CommissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/commissions/{id}/cloturer"),
            corps(b)?,
        )
        .await
    }
}
