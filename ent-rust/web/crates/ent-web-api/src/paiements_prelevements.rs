//! Prélèvements SEPA (socle 25, lots P3a et P3b) : routes `/paiements/creanciers`, `/paiements/prenotifications` et
//! `/paiements/lots` d'`ent-api`. Le serveur décide (droits, seconde validation, délais, contrôles) ; ce client transporte.
//! Aucun IBAN complet ne revient jamais : seul le masque.

use ent_types::paiements_prelevements::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/creanciers` : versions du créancier (comptabilité).
    pub async fn creanciers(&self) -> Result<Vec<CreancierDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/creanciers", None)
            .await
    }

    /// `POST /paiements/creanciers` : propose une nouvelle version ; une autre personne doit la valider.
    pub async fn creancier_proposer(
        &self,
        nom: &str,
        ics: &str,
        iban: &str,
        bic: Option<&str>,
        adresse: &AdresseCreancierDto,
    ) -> Result<CreancierDto, ApiError> {
        let c = serde_json::json!({
            "nom": nom, "ics": ics, "iban": iban, "bic": bic,
            "adresse": {
                "rue": adresse.rue, "numero": adresse.numero, "code_postal": adresse.code_postal,
                "ville": adresse.ville, "pays": adresse.pays,
            },
        });
        self.appel(Methode::Post, "/paiements/creanciers", Some(c))
            .await
    }

    /// `POST /paiements/creanciers/{id}/validation` : seconde validation.
    pub async fn creancier_valider(&self, id: Uuid) -> Result<CreancierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/creanciers/{id}/validation"),
            None,
        )
        .await
    }

    /// `POST /paiements/creanciers/{id}/refus` : refus motivé.
    pub async fn creancier_refuser(&self, id: Uuid, motif: &str) -> Result<CreancierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/creanciers/{id}/refus"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /paiements/prenotifications` : celles de l'établissement (comptabilité) ou de mes foyers (payeur).
    pub async fn prenotifications(&self) -> Result<Vec<PrenotificationDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/prenotifications", None)
            .await
    }

    /// `POST /paiements/prenotifications/preparer` : prépare et remet celles qui manquent.
    pub async fn prenotifications_preparer(&self) -> Result<RapportPrenotificationsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/prenotifications/preparer",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /paiements/prenotifications/{id}/courrier` : remise par courrier attestée (jour `AAAA-MM-JJ`).
    pub async fn prenotification_courrier(
        &self,
        id: Uuid,
        jour: &str,
        reference: &str,
    ) -> Result<PrenotificationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/prenotifications/{id}/courrier"),
            Some(serde_json::json!({ "jour": jour, "reference": reference })),
        )
        .await
    }

    /// `POST /paiements/prenotifications/{id}/annulation` : annulation motivée.
    pub async fn prenotification_annuler(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<PrenotificationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/prenotifications/{id}/annulation"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /paiements/lots`.
    pub async fn lots(&self) -> Result<Vec<LotDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/lots", None).await
    }

    /// `GET /paiements/lots/{id}` : lignes, écartés expliqués et contrôle.
    pub async fn lot_detail(&self, id: Uuid) -> Result<LotDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/paiements/lots/{id}"), None)
            .await
    }

    /// `POST /paiements/lots` : prépare le lot du mois (`AAAA-MM`).
    pub async fn lot_refaire(&self, b: &PreparerLotBody) -> Result<LotDetailDto, ApiError> {
        self.appel(Methode::Post, "/paiements/lots", Some(serde_json::json!(b)))
            .await
    }

    pub async fn lot_preparer(&self, mois: &str) -> Result<LotDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paiements/lots",
            Some(serde_json::json!({ "mois": mois })),
        )
        .await
    }

    /// `POST /paiements/lots/{id}/validation` : validation (puis seconde validation au-delà du seuil).
    pub async fn lot_valider(&self, id: Uuid) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/lots/{id}/validation"),
            None,
        )
        .await
    }

    /// `GET /paiements/lots/{id}/fichier` : le fichier pain.008 (XML, contrôlé côté serveur).
    pub async fn lot_fichier(&self, id: Uuid) -> Result<String, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/paiements/lots/{id}/fichier")),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(String::from_utf8_lossy(&octets).into_owned())
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `POST /paiements/lots/{id}/remise` : la comptabilité atteste avoir déposé le fichier à la banque (`depose_le` : dépôt déjà fait).
    pub async fn lot_remettre(
        &self,
        id: Uuid,
        reference: Option<&str>,
        depose_le: Option<chrono::NaiveDate>,
    ) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/lots/{id}/remise"),
            Some(serde_json::json!({ "mode": "portail", "reference": reference, "depose_le": depose_le })),
        )
        .await
    }

    /// `POST /paiements/lots/{id}/execution` : constate l'exécution (sans relevé, à J+5 ouvrés).
    pub async fn lot_constater(&self, id: Uuid) -> Result<ExecutionLotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/lots/{id}/execution"),
            None,
        )
        .await
    }

    /// `POST /paiements/lots/{id}/annulation` : annulation motivée ; `non_depose` atteste qu'un fichier produit n'a pas été déposé.
    pub async fn lot_annuler(
        &self,
        id: Uuid,
        motif: &str,
        non_depose: bool,
    ) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/lots/{id}/annulation"),
            Some(serde_json::json!({ "motif": motif, "non_depose": non_depose })),
        )
        .await
    }
}
