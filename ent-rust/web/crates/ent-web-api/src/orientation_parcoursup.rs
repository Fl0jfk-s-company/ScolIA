//! Orientation (socle 37, OR7) : vœux Parcoursup, fiche Avenir, avis du chef d'établissement.
//! Le serveur juge les droits (élève, famille, équipe) et contrôle les termes interdits de la fiche ; ce client appelle.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VoeuPsupOri {
    pub id: Uuid,
    pub type_formation: String,
    pub formation_libelle: String,
    pub etablissement_libelle: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ValeurFicheOri {
    pub champ_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub longueur_max: i16,
    pub texte: Option<String>,
    /// Termes à reprendre ; vide pour l'élève et la famille.
    pub alertes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FicheOri {
    pub id: Uuid,
    pub version: i32,
    /// `brouillon`, `validee`, `reportee` ou `figee`.
    pub etat: String,
    pub a_reporter_de_nouveau: bool,
    pub motif_correction: Option<String>,
    pub validee_le: Option<DateTime<Utc>>,
    pub reportee_le: Option<DateTime<Utc>>,
    pub figee_le: Option<DateTime<Utc>>,
    pub valeurs: Vec<ValeurFicheOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneFicheOri {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub etat: String,
    pub a_reporter_de_nouveau: bool,
    pub champs_remplis: i64,
    pub champs_total: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AvancementFichesOri {
    pub brouillons: i64,
    pub validees: i64,
    pub reportees: i64,
    pub figees: i64,
    pub lignes: Vec<LigneFicheOri>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FigeageOri {
    pub figees: i64,
    pub brouillons_restants: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AvisOri {
    pub id: Uuid,
    pub voeu_id: Uuid,
    pub formation_libelle: String,
    pub avis_code: String,
    pub avis_libelle: String,
    pub exige_relecture: bool,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LotAvisOri {
    pub valides: i64,
    /// Avis laissés à relire un à un.
    pub a_relire: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ValeurAvisOri {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub rang: i16,
    pub exige_relecture: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SourceFicheOri {
    pub id: Uuid,
    pub periode: String,
    pub matiere: Option<String>,
    pub texte: String,
    pub alertes: Vec<String>,
    pub choix: Option<String>,
    pub texte_vu: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AvisSuggereOri {
    pub texte_conseil: String,
    pub conseil_du: String,
    pub valeur_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DelegationFicheOri {
    pub id: Uuid,
    pub delegue: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LectureFicheOri {
    pub lecteur: String,
    pub dernier_le: DateTime<Utc>,
    pub nombre: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeCorrectionOri {
    pub id: Uuid,
    pub texte: String,
    pub reponse: Option<String>,
}

impl ApiClient {
    async fn psup_ordre(&self, chemin: &str, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    /// `GET /orientation/parcoursup/voeux?eleve_id=`.
    pub async fn psup_voeux(&self, eleve: Uuid) -> Result<Vec<VoeuPsupOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/parcoursup/voeux?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `POST /orientation/parcoursup/voeux` : l'élève déclare un vœu, toujours facultatif.
    pub async fn psup_voeu_declarer(
        &self,
        type_formation: &str,
        formation: &str,
        etablissement: Option<&str>,
    ) -> Result<(), ApiError> {
        self.psup_ordre(
            "/orientation/parcoursup/voeux",
            serde_json::json!({
                "type_formation": type_formation,
                "formation_libelle": formation,
                "etablissement_libelle": etablissement,
            }),
        )
        .await
    }

    /// `POST /orientation/parcoursup/voeux/{id}/retrait`.
    pub async fn psup_voeu_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/voeux/{id}/retrait"),
            serde_json::json!({}),
        )
        .await
    }

    /// `GET /orientation/parcoursup/fiche?eleve_id=`.
    pub async fn psup_fiche(&self, eleve: Uuid) -> Result<Option<FicheOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/parcoursup/fiche?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `POST /orientation/parcoursup/eleves/{id}/fiche/valeurs`.
    pub async fn psup_fiche_saisir(
        &self,
        eleve: Uuid,
        champ: Uuid,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/valeurs"),
            serde_json::json!({ "champ_id": champ, "texte": texte }),
        )
        .await
    }

    /// `POST /orientation/parcoursup/eleves/{id}/fiche/validation`.
    pub async fn psup_fiche_valider(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/validation"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/parcoursup/eleves/{id}/fiche/report`.
    pub async fn psup_fiche_reporter(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/report"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/parcoursup/eleves/{id}/fiche/correction`.
    pub async fn psup_fiche_corriger(&self, eleve: Uuid, motif: &str) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/correction"),
            serde_json::json!({ "motif": motif }),
        )
        .await
    }

    /// `GET /orientation/parcoursup/fiches/avancement`.
    pub async fn psup_avancement(&self) -> Result<AvancementFichesOri, ApiError> {
        self.appel(
            Methode::Get,
            "/orientation/parcoursup/fiches/avancement",
            None,
        )
        .await
    }

    /// `POST /orientation/parcoursup/fiches/figeage`.
    pub async fn psup_figer(&self) -> Result<FigeageOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/parcoursup/fiches/figeage",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /orientation/parcoursup/avis?eleve_id=`.
    pub async fn psup_avis(&self, eleve: Uuid) -> Result<Vec<AvisOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/parcoursup/avis?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `POST /orientation/parcoursup/avis` : propose un avis pour un vœu.
    pub async fn psup_avis_proposer(&self, voeu: Uuid, valeur: Uuid) -> Result<(), ApiError> {
        self.psup_ordre(
            "/orientation/parcoursup/avis",
            serde_json::json!({ "voeu_id": voeu, "valeur_id": valeur }),
        )
        .await
    }

    /// `POST /orientation/parcoursup/avis/{id}/validation` ; `relu` atteste la relecture d'un avis qui l'exige.
    pub async fn psup_avis_valider(&self, id: Uuid, relu: bool) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/avis/{id}/validation"),
            serde_json::json!({ "relu": relu }),
        )
        .await
    }

    /// `POST /orientation/parcoursup/avis/lot-validation`.
    pub async fn psup_avis_lot(&self) -> Result<LotAvisOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/parcoursup/avis/lot-validation",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// Appréciations validées proposées à la reprise, avec leur origine.
    pub async fn psup_fiche_sources(&self, eleve: Uuid) -> Result<Vec<SourceFicheOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/sources"),
            None,
        )
        .await
    }

    pub async fn psup_fiche_source_choisir(
        &self,
        eleve: Uuid,
        appreciation: Uuid,
        choix: Option<&str>,
    ) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/sources/{appreciation}"),
            serde_json::json!({ "choix": choix }),
        )
        .await
    }

    /// L'avis du dernier conseil de classe et la valeur qu'il suggère pour l'avis du chef.
    pub async fn psup_avis_suggestion(
        &self,
        eleve: Uuid,
    ) -> Result<Option<AvisSuggereOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/parcoursup/eleves/{eleve}/avis-suggestion"),
            None,
        )
        .await
    }

    pub async fn psup_delegations(&self, eleve: Uuid) -> Result<Vec<DelegationFicheOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/delegations"),
            None,
        )
        .await
    }

    pub async fn psup_deleguer(&self, eleve: Uuid, delegue: Uuid) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/delegations"),
            serde_json::json!({ "delegue_user_id": delegue }),
        )
        .await
    }

    pub async fn psup_delegation_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/delegations/{id}/retrait"),
            serde_json::json!({}),
        )
        .await
    }

    pub async fn psup_lectures(&self, eleve: Uuid) -> Result<Vec<LectureFicheOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/parcoursup/eleves/{eleve}/fiche/lectures"),
            None,
        )
        .await
    }

    /// Demandes de correction : l'élève sans `eleve`, le rédacteur avec.
    pub async fn psup_corrections(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeCorrectionOri>, ApiError> {
        let chemin = match eleve {
            Some(e) => format!("/orientation/parcoursup/fiche/demandes?eleve_id={e}"),
            None => "/orientation/parcoursup/fiche/demandes".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn psup_correction_demander(&self, texte: &str) -> Result<(), ApiError> {
        self.psup_ordre(
            "/orientation/parcoursup/fiche/demandes",
            serde_json::json!({ "texte": texte }),
        )
        .await
    }

    pub async fn psup_correction_repondre(&self, id: Uuid, reponse: &str) -> Result<(), ApiError> {
        self.psup_ordre(
            &format!("/orientation/parcoursup/fiche/demandes/{id}/reponse"),
            serde_json::json!({ "reponse": reponse }),
        )
        .await
    }

    /// `GET /orientation/avis-chef/valeurs` : échelle des avis de l'année.
    pub async fn psup_avis_valeurs(&self) -> Result<Vec<ValeurAvisOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/avis-chef/valeurs", None)
            .await
    }
}
