//! Bourses (socle 26, lot B1) : `GET /moi/bourses` d'`ent-api`. Le serveur décide qui voit quoi (responsables de l'élève,
//! élève majeur) et ne renvoie jamais le texte libre d'un motif : seulement le libellé du motif codé. Montants en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Un dossier de bourse tel que la famille le lit.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierBourseFamille {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub annee_scolaire: String,
    pub campagne_libelle: String,
    pub statut: String,
    pub statut_libelle: String,
    pub echelon: Option<i16>,
    pub montant_annuel_centimes: Option<i64>,
    pub trimestres_centimes: Option<[i64; 3]>,
    pub mode_versement: Option<String>,
    pub motif_libelle: Option<String>,
    pub decide_le: Option<DateTime<Utc>>,
}

impl ApiClient {
    /// `GET /moi/bourses` : les dossiers de bourse des enfants de la personne connectée (ou les siens, si majeure).
    pub async fn bourses_mes_dossiers(&self) -> Result<Vec<DossierBourseFamille>, ApiError> {
        self.appel(Methode::Get, "/moi/bourses", None).await
    }
}

/// Une campagne de bourses (personnel).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampagneBourse {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub libelle: String,
    pub ouverture: NaiveDate,
    pub cloture_prevue: NaiveDate,
    pub close: bool,
}

/// Un dossier de bourse tel que le personnel le lit (motif libre compris).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierBourse {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub echelon: Option<i16>,
    pub montant_annuel_centimes: Option<i64>,
    pub mode_versement: Option<String>,
    pub motif: Option<String>,
    pub motif_code: Option<String>,
    pub reference_externe: Option<String>,
    pub version: i32,
}

impl ApiClient {
    /// `GET /bourses/campagnes` (`bourses.gerer`).
    pub async fn bourses_campagnes(&self) -> Result<Vec<CampagneBourse>, ApiError> {
        self.appel(Methode::Get, "/bourses/campagnes", None).await
    }

    /// `POST /bourses/campagnes` : une campagne par année scolaire (`AAAA-AAAA`).
    pub async fn bourses_creer_campagne(
        &self,
        annee_scolaire: &str,
        libelle: &str,
        ouverture: NaiveDate,
        cloture_prevue: NaiveDate,
    ) -> Result<CampagneBourse, ApiError> {
        let corps = serde_json::json!({
            "annee_scolaire": annee_scolaire, "libelle": libelle,
            "ouverture": ouverture, "cloture_prevue": cloture_prevue,
        });
        self.appel(Methode::Post, "/bourses/campagnes", Some(corps))
            .await
    }

    /// `POST /bourses/campagnes/{id}/cloture` : définitive, idempotente.
    pub async fn bourses_clore_campagne(&self, id: Uuid) -> Result<CampagneBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/campagnes/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /bourses/dossiers?campagne_id=&statut=`.
    pub async fn bourses_dossiers(
        &self,
        campagne: Uuid,
        statut: &str,
    ) -> Result<Vec<DossierBourse>, ApiError> {
        let mut chemin = format!("/bourses/dossiers?campagne_id={campagne}");
        if !statut.is_empty() {
            chemin.push_str(&format!("&statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /bourses/dossiers` : ouvre la demande d'un élève dans une campagne.
    pub async fn bourses_ouvrir_dossier(
        &self,
        campagne: Uuid,
        eleve: Uuid,
        reference: Option<&str>,
    ) -> Result<DossierBourse, ApiError> {
        let corps = serde_json::json!({ "campagne_id": campagne, "eleve_id": eleve, "reference_externe": reference });
        self.appel(Methode::Post, "/bourses/dossiers", Some(corps))
            .await
    }

    /// `POST /bourses/dossiers/{id}/instruction` (version lue obligatoire).
    pub async fn bourses_instruire(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<DossierBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{id}/instruction"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `POST /bourses/dossiers/{id}/accord` : échelon, montant annuel en centimes, mode `deduction` ou `famille`.
    pub async fn bourses_accorder(
        &self,
        id: Uuid,
        version: i32,
        echelon: i16,
        montant_centimes: i64,
        mode: &str,
    ) -> Result<DossierBourse, ApiError> {
        let corps = serde_json::json!({ "version": version, "echelon": echelon, "montant_annuel_centimes": montant_centimes, "mode_versement": mode });
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{id}/accord"),
            Some(corps),
        )
        .await
    }

    /// `POST /bourses/dossiers/{id}/refus` ou `/annulation` : motif obligatoire, motif codé conseillé.
    pub async fn bourses_motiver(
        &self,
        id: Uuid,
        annuler: bool,
        version: i32,
        motif: &str,
        motif_code: Option<&str>,
    ) -> Result<DossierBourse, ApiError> {
        let geste = if annuler { "annulation" } else { "refus" };
        let corps =
            serde_json::json!({ "version": version, "motif": motif, "motif_code": motif_code });
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{id}/{geste}"),
            Some(corps),
        )
        .await
    }
}

/// Une échéance de versement d'une bourse à la famille (lot B4) : un trimestre, un montant en centimes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceBourse {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub versee_le: Option<NaiveDate>,
    pub reference_versement: Option<String>,
}

impl ApiClient {
    /// `GET /bourses/dossiers/{id}/echeances` (`bourses.gerer`).
    pub async fn bourses_echeances(&self, dossier: Uuid) -> Result<Vec<EcheanceBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/dossiers/{dossier}/echeances"),
            None,
        )
        .await
    }

    /// `POST /bourses/dossiers/{id}/echeances` : génère les trois échéances d'un accord versé à la famille (une seule fois).
    pub async fn bourses_generer_echeances(
        &self,
        dossier: Uuid,
    ) -> Result<Vec<EcheanceBourse>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{dossier}/echeances"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /bourses/echeances/{id}/versement` : date et référence du versement, définitif.
    pub async fn bourses_verser_echeance(
        &self,
        echeance: Uuid,
        versee_le: NaiveDate,
        reference: &str,
    ) -> Result<EcheanceBourse, ApiError> {
        let corps = serde_json::json!({ "versee_le": versee_le, "reference": reference });
        self.appel(
            Methode::Post,
            &format!("/bourses/echeances/{echeance}/versement"),
            Some(corps),
        )
        .await
    }
}

/// Une échéance de versement telle que la famille la lit (jamais la référence du versement).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceBourseFamille {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub statut_libelle: String,
    pub versee_le: Option<NaiveDate>,
}

impl ApiClient {
    /// `GET /moi/bourses/echeances` : les versements des dossiers de vos enfants (ou les vôtres, si majeur).
    pub async fn bourses_mes_echeances(&self) -> Result<Vec<EcheanceBourseFamille>, ApiError> {
        self.appel(Methode::Get, "/moi/bourses/echeances", None)
            .await
    }
}
