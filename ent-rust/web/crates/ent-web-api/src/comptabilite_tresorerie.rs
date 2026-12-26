//! Trésorerie de la comptabilité (socle 48, lot CG7b) : routes `/comptabilite/tresorerie/*` d'`ent-api`. Rapprochement,
//! signature d'état et plafond de caisse sont décidés par le serveur ; ce client transporte. Aucun IBAN en clair en lecture.

use ent_types::comptabilite::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn tre_comptes(&self) -> Result<Vec<CompteBancaireDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/tresorerie/comptes", None)
            .await
    }

    pub async fn tre_creer_compte(
        &self,
        b: &CreerCompteBancaireBody,
    ) -> Result<CompteBancaireDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/tresorerie/comptes",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn tre_desactiver_compte(&self, id: Uuid) -> Result<CompteBancaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/comptes/{id}/desactiver"),
            Some(json!({})),
        )
        .await
    }

    pub async fn tre_importer_releve(
        &self,
        compte: Uuid,
        b: &ImporterReleveBody,
    ) -> Result<ReleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/comptes/{compte}/releves"),
            Some(corps(b)?),
        )
        .await
    }

    /// `etat` : `a_rapprocher`, `rapproche`, `ignore` ou vide (tous).
    pub async fn tre_mouvements(
        &self,
        compte: Uuid,
        etat: Option<&str>,
    ) -> Result<Vec<MouvementBancaireDto>, ApiError> {
        let mut chemin = format!("/comptabilite/tresorerie/comptes/{compte}/mouvements");
        if let Some(e) =
            etat.filter(|e| e.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') && !e.is_empty())
        {
            chemin.push_str(&format!("?etat={e}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn tre_lignes_a_pointer(
        &self,
        compte: Uuid,
    ) -> Result<Vec<LigneBanqueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/tresorerie/comptes/{compte}/lignes"),
            None,
        )
        .await
    }

    pub async fn tre_rapprocher_auto(
        &self,
        compte: Uuid,
    ) -> Result<RapprochementAutoDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/comptes/{compte}/rapprocher-auto"),
            Some(json!({})),
        )
        .await
    }

    pub async fn tre_etats(&self, compte: Uuid) -> Result<Vec<EtatRapprochementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/tresorerie/comptes/{compte}/etats"),
            None,
        )
        .await
    }

    pub async fn tre_preparer_etat(
        &self,
        compte: Uuid,
        b: &PreparerEtatBody,
    ) -> Result<EtatRapprochementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/comptes/{compte}/etats"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn tre_signer_etat(&self, etat: Uuid) -> Result<EtatRapprochementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/etats/{etat}/signer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn tre_candidats(&self, mouvement: Uuid) -> Result<Vec<LigneBanqueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/tresorerie/mouvements/{mouvement}/candidats"),
            None,
        )
        .await
    }

    pub async fn tre_rapprocher(
        &self,
        mouvement: Uuid,
        b: &RapprocherBody,
    ) -> Result<MouvementBancaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/mouvements/{mouvement}/rapprocher"),
            Some(corps(b)?),
        )
        .await
    }

    /// `action` : `defaire` ou `ignorer`, avec un motif.
    pub async fn tre_decider_mouvement(
        &self,
        mouvement: Uuid,
        action: &str,
        motif: &str,
    ) -> Result<MouvementBancaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/mouvements/{mouvement}/{action}"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn tre_rouvrir_mouvement(
        &self,
        mouvement: Uuid,
    ) -> Result<MouvementBancaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/mouvements/{mouvement}/rouvrir"),
            Some(json!({})),
        )
        .await
    }

    pub async fn tre_caisses(&self) -> Result<Vec<CaisseDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/tresorerie/caisses", None)
            .await
    }

    pub async fn tre_creer_caisse(&self, b: &CreerCaisseBody) -> Result<CaisseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/tresorerie/caisses",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn tre_operations(&self, caisse: Uuid) -> Result<Vec<OperationCaisseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/tresorerie/caisses/{caisse}/operations"),
            None,
        )
        .await
    }

    pub async fn tre_operation(
        &self,
        caisse: Uuid,
        b: &OperationCaisseBody,
    ) -> Result<OperationCaisseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/caisses/{caisse}/operations"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/tresorerie/operations/{id}/annuler` (204, sans corps).
    pub async fn tre_annuler_operation(
        &self,
        operation: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/operations/{operation}/annuler"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn tre_comptages(&self, caisse: Uuid) -> Result<Vec<ComptageCaisseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/tresorerie/caisses/{caisse}/comptages"),
            None,
        )
        .await
    }

    pub async fn tre_comptage(
        &self,
        caisse: Uuid,
        b: &ComptageCaisseBody,
    ) -> Result<ComptageCaisseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/caisses/{caisse}/comptages"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/tresorerie/caisses/{id}/cloturer` : solde nul et dernier comptage vérifié exigés par le serveur.
    pub async fn tre_cloturer_caisse(&self, caisse: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/comptabilite/tresorerie/caisses/{caisse}/cloturer"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }

    pub async fn tre_verifier_comptage(
        &self,
        comptage: Uuid,
    ) -> Result<ComptageCaisseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/tresorerie/comptages/{comptage}/verifier"),
            Some(json!({})),
        )
        .await
    }

    pub async fn tre_previsions(&self) -> Result<Vec<PrevisionDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/tresorerie/previsions", None)
            .await
    }

    pub async fn tre_saisir_prevision(&self, b: &PrevisionBody) -> Result<PrevisionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/tresorerie/previsions",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn tre_retirer_prevision(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/comptabilite/tresorerie/previsions/{id}"),
            None,
        )
        .await
    }

    pub async fn tre_previsionnel(
        &self,
        semaines: Option<u32>,
    ) -> Result<PrevisionnelDto, ApiError> {
        let chemin = match semaines {
            Some(n) => format!("/comptabilite/tresorerie/previsionnel?semaines={n}"),
            None => "/comptabilite/tresorerie/previsionnel".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }
}
