//! BTS, lot PBA3-b : crédits, attestation, stages, pondération, tableau, « Mon BTS », pièces et bénéfices.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use ent_types::cahier::FichierDepotBody;

use crate::{ApiClient, ApiError, BeneficeBts, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CreditBts {
    pub epreuve_id: Uuid,
    pub epreuve_code: String,
    pub unite_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub credits: i16,
    pub facultative: bool,
    pub acquis: Option<bool>,
    pub fondement: Option<String>,
    pub propose_fondement: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AttestationBts {
    pub id: Uuid,
    pub referentiel_id: Uuid,
    pub specialite_code: String,
    pub conseil_consulte_le: NaiveDate,
    pub total_credits: i16,
    pub delivree_le: DateTime<Utc>,
    pub remplacee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StageControleBts {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub voie: String,
    pub semaines_dixiemes: i64,
    pub minimum_semaines: Option<i16>,
    pub sous_minimum: bool,
    pub gratification: bool,
    pub plafond: bool,
    pub sans_objet: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PonderationLigneBts {
    pub agent_nom: String,
    pub heures_centiemes: i64,
    pub ponderees_centiemes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PonderationBts {
    pub coefficient_centiemes: i64,
    pub source: String,
    pub lignes: Vec<PonderationLigneBts>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableauBts {
    pub referentiels_brouillon: i64,
    pub candidats_actifs: i64,
    pub candidats_sans_mode: i64,
    pub ccf_a_30_jours: i64,
    pub habilitations_a_echeance: i64,
    pub benefices_non_decides: i64,
    pub attestations_a_delivrer: i64,
    pub stages_sous_minimum: i64,
    pub alerte_habilitation_jours: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonModeBts {
    pub epreuve_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub mode: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonCcfBts {
    pub libelle: String,
    pub prevue_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonCreditBts {
    pub unite_code: String,
    pub libelle: String,
    pub credits: i16,
    pub acquis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonStageBts {
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonBts {
    pub candidat_id: Uuid,
    #[serde(default)]
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_nom: String,
    pub specialite: String,
    pub session: i16,
    pub voie: String,
    pub forme: String,
    pub modes: Vec<MonModeBts>,
    pub ccf_a_venir: Vec<MonCcfBts>,
    pub benefices: Vec<BeneficeBts>,
    pub credits: Vec<MonCreditBts>,
    pub total_credits: i64,
    pub attestations: Vec<AttestationBts>,
    pub stages: Vec<MonStageBts>,
}

/// Durée de stage attendue par le référentiel, par voie.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ExigenceStageBts {
    pub id: Uuid,
    pub voie: String,
    pub annee_formation: Option<i16>,
    pub semaines_min: i16,
    pub semaines_max: Option<i16>,
    pub epreuve_id: Option<Uuid>,
}

/// Dernier mode d'une épreuve d'un candidat (`origine` : `deduit` ou `decision`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModeBts {
    pub epreuve_id: Uuid,
    pub epreuve_code: String,
    pub mode: String,
    pub origine: String,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SessionPrepareeBts {
    pub exa_session_id: Uuid,
    pub epreuves_ccf: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SynchroCcfBts {
    pub ajoutes: i64,
    pub retires: i64,
}

#[derive(Deserialize)]
struct PieceDeposee {
    objet_id: Uuid,
}

impl ApiClient {
    pub async fn bts_deposer_piece(&self, depot: &FichierDepotBody) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({ "nom": depot.nom, "mime_type": depot.mime_type, "contenu_base64": depot.contenu_base64 });
        let r: PieceDeposee = self
            .appel(Methode::Post, "/postbac/bts/pieces", Some(corps))
            .await?;
        Ok(r.objet_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn bts_saisir_benefice(
        &self,
        eleve: Uuid,
        specialite: &str,
        epreuve: &str,
        note_centiemes: i32,
        session: i16,
        forme: &str,
        releve: Uuid,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "eleve_id": eleve, "specialite_code": specialite, "epreuve_code": epreuve, "note_centiemes": note_centiemes,
            "session_obtention": session, "forme_origine": forme, "releve_objet_id": releve,
        });
        self.appel(Methode::Post, "/postbac/bts/benefices", Some(corps))
            .await
    }

    pub async fn bts_credits(
        &self,
        eleve: Uuid,
        referentiel: Uuid,
    ) -> Result<Vec<CreditBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/eleves/{eleve}/credits?referentiel_id={referentiel}"),
            None,
        )
        .await
    }

    /// Décide l'acquisition ou le retrait d'une épreuve.
    pub async fn bts_decider_credit(
        &self,
        eleve: Uuid,
        referentiel: Uuid,
        epreuve: Uuid,
        acquis: bool,
        fondement: &str,
        motif: Option<&str>,
    ) -> Result<usize, ApiError> {
        let corps = serde_json::json!({
            "referentiel_id": referentiel,
            "lignes": [{ "epreuve_id": epreuve, "acquis": acquis, "fondement": fondement, "motif": motif }],
        });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/eleves/{eleve}/credits"),
            Some(corps),
        )
        .await
    }

    pub async fn bts_diplome(
        &self,
        eleve: Uuid,
        referentiel: Uuid,
        preuve: Option<Uuid>,
        reference: &str,
    ) -> Result<usize, ApiError> {
        let corps = serde_json::json!({ "referentiel_id": referentiel, "preuve_objet_id": preuve, "reference": reference });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/eleves/{eleve}/credits/diplome"),
            Some(corps),
        )
        .await
    }

    pub async fn bts_attestations(&self, eleve: Uuid) -> Result<Vec<AttestationBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/eleves/{eleve}/attestations"),
            None,
        )
        .await
    }

    pub async fn bts_delivrer_attestation(
        &self,
        eleve: Uuid,
        referentiel: Uuid,
        conseil_le: NaiveDate,
    ) -> Result<Uuid, ApiError> {
        let corps =
            serde_json::json!({ "referentiel_id": referentiel, "conseil_consulte_le": conseil_le });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/eleves/{eleve}/attestations"),
            Some(corps),
        )
        .await
    }

    /// PDF du relevé de notes post-bac d'un étudiant pour une période de notes (le serveur juge le droit de lecture).
    pub async fn postbac_releve_pdf(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!(
                "/postbac/eleves/{eleve}/releve-notes/{periode}/pdf"
            )),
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

    pub async fn bts_attestation_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/postbac/bts/attestations/{id}/pdf")),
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

    pub async fn bts_stages(&self, classe: Uuid) -> Result<Vec<StageControleBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/stages/controle?classe_id={classe}"),
            None,
        )
        .await
    }

    pub async fn bts_ponderation(&self, annee: Uuid) -> Result<PonderationBts, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/ponderation?annee_id={annee}"),
            None,
        )
        .await
    }

    pub async fn bts_tableau(&self) -> Result<TableauBts, ApiError> {
        self.appel(Methode::Get, "/postbac/bts/tableau", None).await
    }

    pub async fn bts_regler_alerte(&self, jours: i64) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/postbac/bts/reglages/alerte-habilitation",
            Some(serde_json::json!({ "jours": jours })),
        )
        .await
    }

    pub async fn bts_ajouter_stage(
        &self,
        referentiel: Uuid,
        voie: &str,
        annee_formation: Option<i16>,
        semaines_min: i16,
        semaines_max: Option<i16>,
        epreuve: Option<Uuid>,
    ) -> Result<Uuid, ApiError> {
        let corps = serde_json::json!({
            "voie": voie, "annee_formation": annee_formation, "semaines_min": semaines_min,
            "semaines_max": semaines_max, "epreuve_id": epreuve,
        });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/referentiels/{referentiel}/stages"),
            Some(corps),
        )
        .await
    }

    pub async fn bts_retirer_classe(&self, classe_bts: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/postbac/bts/classes/{classe_bts}"),
            None,
        )
        .await
    }

    pub async fn bts_retirer_candidat(&self, candidat: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/postbac/bts/candidats/{candidat}"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn bts_modes(&self, candidat: Uuid) -> Result<Vec<ModeBts>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/bts/candidats/{candidat}/modes"),
            None,
        )
        .await
    }

    /// Décision humaine motivée sur une épreuve ; `benefice` accompagne le mode « bénéfice », et lui seul.
    pub async fn bts_decider_mode(
        &self,
        candidat: Uuid,
        epreuve: Uuid,
        mode: &str,
        motif: &str,
        piece: Option<Uuid>,
        benefice: Option<Uuid>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({
            "epreuve_id": epreuve, "mode": mode, "motif": motif, "piece_objet_id": piece, "benefice_id": benefice,
        });
        self.appel(
            Methode::Post,
            &format!("/postbac/bts/candidats/{candidat}/modes/decision"),
            Some(corps),
        )
        .await
    }

    pub async fn bts_preparer_session(
        &self,
        referentiel: Uuid,
        session: i16,
        annee: Uuid,
    ) -> Result<SessionPrepareeBts, ApiError> {
        let corps = serde_json::json!({ "referentiel_id": referentiel, "session": session, "annee_id": annee });
        self.appel(Methode::Post, "/postbac/bts/sessions/preparer", Some(corps))
            .await
    }

    pub async fn bts_synchroniser_session(
        &self,
        referentiel: Uuid,
        session: i16,
    ) -> Result<SynchroCcfBts, ApiError> {
        let corps = serde_json::json!({ "referentiel_id": referentiel, "session": session });
        self.appel(
            Methode::Post,
            "/postbac/bts/sessions/synchroniser",
            Some(corps),
        )
        .await
    }

    pub async fn bts_moi(&self) -> Result<Vec<MonBts>, ApiError> {
        self.appel(Methode::Get, "/postbac/bts/moi", None).await
    }
}
