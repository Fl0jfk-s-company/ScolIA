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

/// Un fonds (social ou cantines) avec son plafond annuel et ce qui en reste.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FondsBourse {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub nature: String,
    pub nature_libelle: String,
    pub libelle: String,
    pub plafond_annuel_centimes: i64,
    pub accorde_centimes: i64,
    pub reste_centimes: i64,
    pub en_attente_centimes: i64,
}

/// Une demande au fonds telle que la gestion la lit (identité comprise).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeFonds {
    pub id: Uuid,
    pub fonds_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub reference: String,
    pub statut: String,
    pub cible: String,
    pub cible_libelle: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_code: Option<String>,
    pub motif_libelle: Option<String>,
    pub version: i32,
}

/// Une demande au fonds telle que la commission la lit : référence opaque, jamais l'élève.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeFondsCommission {
    pub id: Uuid,
    pub reference: String,
    pub statut: String,
    pub cible: String,
    pub cible_libelle: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_code: Option<String>,
    pub motif_libelle: Option<String>,
    pub version: i32,
}

impl ApiClient {
    /// `GET /bourses/fonds` (`bourses.gerer`).
    pub async fn bourses_fonds(&self) -> Result<Vec<FondsBourse>, ApiError> {
        self.appel(Methode::Get, "/bourses/fonds", None).await
    }

    /// `POST /bourses/fonds` : un fonds par année et par nature (`social` ou `cantine`), plafond en centimes.
    pub async fn bourses_creer_fonds(
        &self,
        annee_scolaire: &str,
        nature: &str,
        libelle: &str,
        plafond_centimes: i64,
    ) -> Result<FondsBourse, ApiError> {
        let corps = serde_json::json!({
            "annee_scolaire": annee_scolaire, "nature": nature, "libelle": libelle,
            "plafond_annuel_centimes": plafond_centimes,
        });
        self.appel(Methode::Post, "/bourses/fonds", Some(corps))
            .await
    }

    /// `POST /bourses/fonds/{id}/plafond` : jamais sous le total déjà accordé.
    pub async fn bourses_plafond_fonds(
        &self,
        id: Uuid,
        plafond_centimes: i64,
    ) -> Result<FondsBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/{id}/plafond"),
            Some(serde_json::json!({ "plafond_annuel_centimes": plafond_centimes })),
        )
        .await
    }

    /// `GET /bourses/fonds/{id}/demandes?statut=` : lecture de la gestion.
    pub async fn bourses_fonds_demandes(
        &self,
        fonds: Uuid,
        statut: &str,
    ) -> Result<Vec<DemandeFonds>, ApiError> {
        let mut chemin = format!("/bourses/fonds/{fonds}/demandes");
        if !statut.is_empty() {
            chemin.push_str(&format!("?statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /bourses/fonds/{id}/commission?statut=` : lecture pseudonymisée.
    pub async fn bourses_fonds_commission(
        &self,
        fonds: Uuid,
        statut: &str,
    ) -> Result<Vec<DemandeFondsCommission>, ApiError> {
        let mut chemin = format!("/bourses/fonds/{fonds}/commission");
        if !statut.is_empty() {
            chemin.push_str(&format!("?statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /bourses/fonds/demandes` : dépose la demande d'un élève.
    pub async fn bourses_deposer_demande_fonds(
        &self,
        fonds: Uuid,
        eleve: Uuid,
        cible: &str,
        montant_centimes: i64,
    ) -> Result<DemandeFonds, ApiError> {
        let corps = serde_json::json!({
            "fonds_id": fonds, "eleve_id": eleve, "cible": cible, "montant_demande_centimes": montant_centimes,
        });
        self.appel(Methode::Post, "/bourses/fonds/demandes", Some(corps))
            .await
    }

    /// `POST /bourses/fonds/demandes/{id}/commission` (version lue obligatoire).
    pub async fn bourses_demande_en_commission(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<DemandeFonds, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/demandes/{id}/commission"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `POST /bourses/fonds/demandes/{id}/accord` : montant accordé en centimes, au plus le montant demandé.
    pub async fn bourses_accorder_demande_fonds(
        &self,
        id: Uuid,
        version: i32,
        montant_centimes: i64,
    ) -> Result<DemandeFonds, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/demandes/{id}/accord"),
            Some(serde_json::json!({ "version": version, "montant_accorde_centimes": montant_centimes })),
        )
        .await
    }

    /// `POST /bourses/fonds/demandes/{id}/refus` ou `/annulation` : motif codé obligatoire.
    pub async fn bourses_motiver_demande_fonds(
        &self,
        id: Uuid,
        annuler: bool,
        version: i32,
        motif_code: &str,
    ) -> Result<DemandeFonds, ApiError> {
        let geste = if annuler { "annulation" } else { "refus" };
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/demandes/{id}/{geste}"),
            Some(serde_json::json!({ "version": version, "motif_code": motif_code })),
        )
        .await
    }
}
