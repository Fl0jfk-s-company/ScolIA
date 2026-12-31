//! Emploi du temps, lots T13 et T9 du socle 10 : demandes des professeurs et abonnements iCal.
//! Routes de `ent-api/src/edt_t13.rs` et `edt_t9.rs`. Types propres à ces routes (pas encore dans `ent-types`).
//! Les droits (`edt.demande_faire`, `edt.demande_traiter`, `edt.demande_reglage`, `edt.abonner`) sont décidés par le serveur.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une demande de professeur (déplacement, échange, salle, rattrapage). Jamais de motif interne.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeApi {
    pub id: Uuid,
    pub nature: String,
    pub demandeur_user_id: Uuid,
    pub seance_id: Uuid,
    #[serde(default)]
    pub nouveau_jour: Option<NaiveDate>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub lieu_id: Option<Uuid>,
    #[serde(default)]
    pub collegue_user_id: Option<Uuid>,
    #[serde(default)]
    pub collegue_accepte: Option<bool>,
    #[serde(default)]
    pub raison: Option<String>,
    pub etat: String,
    #[serde(default)]
    pub decision_motif: Option<String>,
    #[serde(default)]
    pub auto: bool,
    pub cree_le: DateTime<Utc>,
    /// Lignes en clair du serveur : qui demande, quelle séance, quelle salle.
    #[serde(default)]
    pub precisions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConflitDemandeApi {
    pub code: String,
    pub dur: bool,
    pub nombre: i64,
}

/// Réponse d'une décision : la demande, et si la modification a été appliquée (sinon les conflits qui l'ont empêchée).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatDemandeApi {
    pub demande: DemandeApi,
    pub appliquee: bool,
    #[serde(default)]
    pub conflits: Vec<ConflitDemandeApi>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AbonnementApi {
    pub id: Uuid,
    pub cible: String,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub expire_le: DateTime<Utc>,
    pub cree_le: DateTime<Utc>,
    #[serde(default)]
    pub dernier_acces_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AbonnementCreeApi {
    pub abonnement: AbonnementApi,
    /// Adresse relative de l'abonnement ; montrée une seule fois.
    pub chemin: String,
}

/// Ce qu'un professeur demande sur une de ses séances.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct DepotDemandeApi {
    pub nature: String,
    pub seance_id: Uuid,
    pub nouveau_jour: Option<NaiveDate>,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub lieu_id: Option<Uuid>,
    pub collegue_seance_id: Option<Uuid>,
    pub raison: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Reglage {
    salle_auto: bool,
}

impl ApiClient {
    /// `GET /edt/demandes` : mes demandes et les échanges qu'un collègue me propose.
    pub async fn edt_mes_demandes(&self) -> Result<Vec<DemandeApi>, ApiError> {
        self.appel(Methode::Get, "/edt/demandes", None).await
    }

    /// `POST /edt/demandes` : déposer une demande (une salle libre peut être acceptée à l'instant).
    pub async fn edt_deposer_demande(
        &self,
        d: &DepotDemandeApi,
    ) -> Result<ResultatDemandeApi, ApiError> {
        let corps = serde_json::to_value(d).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/edt/demandes", Some(corps))
            .await
    }

    /// `GET /edt/demandes/file?etat=` : la file de l'adjoint (par défaut les demandes en attente de sa décision).
    pub async fn edt_file_demandes(&self, etat: Option<&str>) -> Result<Vec<DemandeApi>, ApiError> {
        let chemin = match etat {
            Some(e) => format!("/edt/demandes/file?etat={e}"),
            None => "/edt/demandes/file".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /edt/demandes/{id}/echange` : le collègue accepte ou refuse l'échange proposé.
    pub async fn edt_repondre_echange(
        &self,
        id: Uuid,
        accepte: bool,
    ) -> Result<DemandeApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/edt/demandes/{id}/echange"),
            Some(json!({ "accepte": accepte })),
        )
        .await
    }

    /// `POST /edt/demandes/{id}/annuler` : le demandeur retire sa demande.
    pub async fn edt_annuler_demande(&self, id: Uuid) -> Result<DemandeApi, ApiError> {
        self.appel(Methode::Post, &format!("/edt/demandes/{id}/annuler"), None)
            .await
    }

    /// `POST /edt/demandes/{id}/decision` : l'adjoint accepte (la modification est appliquée avec ses contrôles) ou refuse
    /// (motif obligatoire).
    pub async fn edt_decider_demande(
        &self,
        id: Uuid,
        accepte: bool,
        motif: Option<&str>,
    ) -> Result<ResultatDemandeApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/edt/demandes/{id}/decision"),
            Some(json!({ "accepte": accepte, "motif": motif })),
        )
        .await
    }

    /// `GET /edt/demandes/reglage` : l'auto-acceptation des changements de salle sans conflit.
    pub async fn edt_reglage_salle_auto(&self) -> Result<bool, ApiError> {
        let r: Reglage = self
            .appel(Methode::Get, "/edt/demandes/reglage", None)
            .await?;
        Ok(r.salle_auto)
    }

    /// `PUT /edt/demandes/reglage` (direction).
    pub async fn edt_regler_salle_auto(&self, actif: bool) -> Result<bool, ApiError> {
        let r: Reglage = self
            .appel(
                Methode::Put,
                "/edt/demandes/reglage",
                Some(json!({ "salle_auto": actif })),
            )
            .await?;
        Ok(r.salle_auto)
    }

    /// `GET /edt/abonnements` : mes abonnements iCal actifs (jamais le jeton).
    pub async fn edt_abonnements(&self) -> Result<Vec<AbonnementApi>, ApiError> {
        self.appel(Methode::Get, "/edt/abonnements", None).await
    }

    /// `POST /edt/abonnements` : crée un abonnement (pour soi, ou pour un enfant). L'adresse n'est donnée qu'une fois.
    pub async fn edt_creer_abonnement(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<AbonnementCreeApi, ApiError> {
        self.appel(
            Methode::Post,
            "/edt/abonnements",
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    /// `DELETE /edt/abonnements/{id}` : le lien cesse de fonctionner aussitôt.
    pub async fn edt_revoquer_abonnement(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/edt/abonnements/{id}"), None)
            .await?;
        Ok(())
    }
}
