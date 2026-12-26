//! IBAN de remboursement saisi et lots de virements sortants (socle 25, lot P7b) : routes `/paiements/mes-ibans/*`,
//! `/paiements/mes-credits/{id}/remboursement-iban` et `/paiements/lots-remboursement/*` d'`ent-api`. Le serveur décide (payeur
//! seul, signature, double validation du lot) ; ce client transporte. Aucun IBAN complet ne revient jamais : seul le masque.

use chrono::NaiveDate;
use ent_types::comptabilite_achats::FichierVirementDto;
use ent_types::paiements_recouvrement::RemboursementFamilleDto;
use ent_types::paiements_virements::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paiements/mes-ibans` : mes comptes de remboursement (masqués).
    pub async fn mes_ibans(&self) -> Result<Vec<IbanSaisiDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/mes-ibans", None).await
    }

    /// `POST /paiements/mes-ibans` : le payeur déclare un compte ; il reste à le signer.
    pub async fn iban_declarer(
        &self,
        foyer: Uuid,
        iban: &str,
        bic: Option<&str>,
        titulaire: &str,
    ) -> Result<IbanSaisiDto, ApiError> {
        let c = json!({ "foyer_id": foyer, "iban": iban, "bic": bic, "titulaire": titulaire });
        self.appel(Methode::Post, "/paiements/mes-ibans", Some(c))
            .await
    }

    /// `POST …/mes-ibans/{id}/signature/demarrage` : défi passkey et texte à lire.
    pub async fn iban_defi(&self, id: Uuid) -> Result<DefiSignatureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-ibans/{id}/signature/demarrage"),
            None,
        )
        .await
    }

    /// `POST …/mes-ibans/{id}/signature` : assertion issue du défi.
    pub async fn iban_signer(
        &self,
        id: Uuid,
        defi_id: Uuid,
        credential: serde_json::Value,
    ) -> Result<IbanSaisiDto, ApiError> {
        let c = json!({ "defi_id": defi_id, "credential": credential });
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-ibans/{id}/signature"),
            Some(c),
        )
        .await
    }

    /// `POST …/mes-ibans/{id}/retrait` : le payeur retire un compte, définitivement.
    pub async fn iban_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-ibans/{id}/retrait"),
            None,
        )
        .await
    }

    /// `POST …/mes-credits/{id}/remboursement-iban` : virement sur un compte signé.
    pub async fn mon_credit_rembourser_iban(
        &self,
        credit: Uuid,
        iban_saisi: Uuid,
    ) -> Result<RemboursementFamilleDto, ApiError> {
        let c = json!({ "iban_saisi_id": iban_saisi });
        self.appel(
            Methode::Post,
            &format!("/paiements/mes-credits/{credit}/remboursement-iban"),
            Some(c),
        )
        .await
    }

    /// `GET /paiements/lots-remboursement`.
    pub async fn lots_remboursement(&self) -> Result<Vec<LotRemboursementDto>, ApiError> {
        self.appel(Methode::Get, "/paiements/lots-remboursement", None)
            .await
    }

    /// `POST /paiements/lots-remboursement` : regroupe des remboursements validés par virement.
    pub async fn lot_remboursement_preparer(
        &self,
        ids: &[Uuid],
        date_execution: NaiveDate,
    ) -> Result<LotRemboursementDto, ApiError> {
        let c = json!({ "remboursement_ids": ids, "date_execution": date_execution });
        self.appel(Methode::Post, "/paiements/lots-remboursement", Some(c))
            .await
    }

    /// `POST …/annulation` : motif obligatoire ; `fichier_non_depose` doit être vrai si le fichier du lot a déjà été produit.
    pub async fn lot_remboursement_annuler(
        &self,
        id: Uuid,
        motif: &str,
        fichier_non_depose: bool,
    ) -> Result<LotRemboursementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/lots-remboursement/{id}/annulation"),
            Some(json!({ "motif": motif, "fichier_non_depose": fichier_non_depose })),
        )
        .await
    }

    /// Gestes d'un lot : `soumission`, `remise` (référence facultative), `annulation` (motif).
    pub async fn lot_remboursement_geste(
        &self,
        id: Uuid,
        geste: &str,
        texte: Option<&str>,
    ) -> Result<LotRemboursementDto, ApiError> {
        let corps = match geste {
            "soumission" => None,
            "remise" => Some(json!({ "reference": texte })),
            _ => Some(json!({ "motif": texte })),
        };
        self.appel(
            Methode::Post,
            &format!("/paiements/lots-remboursement/{id}/{geste}"),
            corps,
        )
        .await
    }

    /// `POST …/validation` : réauthentification par mot de passe (R-CG23).
    pub async fn lot_remboursement_valider(
        &self,
        id: Uuid,
        mot_de_passe: &str,
    ) -> Result<LotRemboursementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paiements/lots-remboursement/{id}/validation"),
            Some(json!({ "mot_de_passe": mot_de_passe })),
        )
        .await
    }

    /// `GET …/fichier` : fichier pain.001 du lot validé.
    pub async fn lot_remboursement_fichier(
        &self,
        id: Uuid,
    ) -> Result<FichierVirementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paiements/lots-remboursement/{id}/fichier"),
            None,
        )
        .await
    }
}
