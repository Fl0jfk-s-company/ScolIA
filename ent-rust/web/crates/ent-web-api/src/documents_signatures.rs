//! Signatures, parapheur, libre-service et gestes sur un document émis (socle 7, lots D2, D3, D6, D12) ; vérification
//! publique d'un document (lot D3, sans session). Types d'`ent-types::documents_signature` ; le serveur décide de tout.

use ent_types::documents_signature::{
    AgentSignataireDto, BilanRelanceDto, CircuitDto, CircuitLanceDto, ConstatFaitDto,
    ConstatGuichetDto, ControlerPapierDto, DefiCodeDto, DefiPasskeyDocumentDto,
    DemandeLibreServiceDto, DeposerPapierDto, DocumentDemandeDto, LancerCircuitDto,
    LigneASignerDto, MotifSignatureDto, NatureLibreServiceDto, OffreLibreServiceDto,
    ProlongerCircuitDto, ReglageLibreServiceDto, RelanceDto, RemplacerSignataireDto,
    SignatureFaiteDto, SignerCodeDto, SignerPasskeyDto, VerificationSignaturesDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

/// Adresse du PDF à lire avant de signer (téléchargement par le navigateur avec le cookie de session).
pub fn lien_document_a_signer(signataire_id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/signatures/signataires/{signataire_id}/document")
}

/// Adresse d'une pièce d'un circuit terminé (`signe` ou `preuve`).
pub fn lien_piece_circuit(circuit_id: Uuid, piece: &str) -> String {
    format!("{PREFIXE_RELAIS}/signatures/circuits/{circuit_id}/pieces/{piece}")
}

/// Adresse du scan d'un papier signé, à contrôler.
pub fn lien_papier_signataire(signataire_id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/signatures/signataires/{signataire_id}/papier")
}

fn corps<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_else(|_| json!({}))
}

impl ApiClient {
    pub async fn libre_service_offre(&self) -> Result<OffreLibreServiceDto, ApiError> {
        self.appel(Methode::Get, "/documents/libre-service", None)
            .await
    }

    pub async fn libre_service_demander(
        &self,
        d: &DemandeLibreServiceDto,
    ) -> Result<DocumentDemandeDto, ApiError> {
        self.appel(Methode::Post, "/documents/libre-service", Some(corps(d)))
            .await
    }

    pub async fn libre_service_reglages(&self) -> Result<Vec<NatureLibreServiceDto>, ApiError> {
        self.appel(Methode::Get, "/documents/libre-service/reglages", None)
            .await
    }

    pub async fn libre_service_regler(&self, r: &ReglageLibreServiceDto) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Put,
                "/documents/libre-service/reglages",
                Some(corps(r)),
            )
            .await?;
        Ok(())
    }

    /// `POST /documents/non-ouverts/relance` : relance les familles qui n'ont pas ouvert leurs documents.
    pub async fn documents_relancer(&self, famille: &str) -> Result<BilanRelanceDto, ApiError> {
        let b = RelanceDto {
            famille: famille.to_string(),
        };
        self.appel(
            Methode::Post,
            "/documents/non-ouverts/relance",
            Some(corps(&b)),
        )
        .await
    }

    pub async fn document_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        let b = MotifSignatureDto {
            motif: motif.to_string(),
        };
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/documents/{id}/annulation"),
                Some(corps(&b)),
            )
            .await?;
        Ok(())
    }

    pub async fn document_reemettre(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        let b = MotifSignatureDto {
            motif: motif.to_string(),
        };
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/documents/{id}/reemission"),
                Some(corps(&b)),
            )
            .await?;
        Ok(())
    }

    pub async fn circuits_du_document(&self, id: Uuid) -> Result<Vec<CircuitDto>, ApiError> {
        self.appel(Methode::Get, &format!("/documents/{id}/circuits"), None)
            .await
    }

    pub async fn circuit_lancer(
        &self,
        id: Uuid,
        d: &LancerCircuitDto,
    ) -> Result<CircuitLanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/documents/{id}/circuits"),
            Some(corps(d)),
        )
        .await
    }

    pub async fn circuit_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        let b = MotifSignatureDto {
            motif: motif.to_string(),
        };
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/signatures/circuits/{id}/annulation"),
                Some(corps(&b)),
            )
            .await?;
        Ok(())
    }

    pub async fn circuit_verifier(&self, id: Uuid) -> Result<VerificationSignaturesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/signatures/circuits/{id}/verification"),
            None,
        )
        .await
    }

    pub async fn signatures_a_signer(&self) -> Result<Vec<LigneASignerDto>, ApiError> {
        self.appel(Methode::Get, "/signatures/a-signer", None).await
    }

    pub async fn signatures_parapheur(&self) -> Result<Vec<LigneASignerDto>, ApiError> {
        self.appel(Methode::Get, "/signatures/parapheur", None)
            .await
    }

    pub async fn signatures_agents(&self) -> Result<Vec<AgentSignataireDto>, ApiError> {
        self.appel(Methode::Get, "/signatures/agents", None).await
    }

    pub async fn signature_refuser(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        let b = MotifSignatureDto {
            motif: motif.to_string(),
        };
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/signatures/signataires/{id}/refus"),
                Some(corps(&b)),
            )
            .await?;
        Ok(())
    }

    pub async fn signature_defi_passkey(
        &self,
        id: Uuid,
    ) -> Result<DefiPasskeyDocumentDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/defi"),
            None,
        )
        .await
    }

    pub async fn signature_passkey(
        &self,
        s: &SignerPasskeyDto,
    ) -> Result<SignatureFaiteDto, ApiError> {
        self.appel(Methode::Post, "/signatures/passkey", Some(corps(s)))
            .await
    }

    pub async fn circuit_prolonger(
        &self,
        id: Uuid,
        d: &ProlongerCircuitDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/circuits/{id}/prolongation"),
            Some(corps(d)),
        )
        .await
    }

    pub async fn signataire_remplacer(
        &self,
        id: Uuid,
        d: &RemplacerSignataireDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/remplacement"),
            Some(corps(d)),
        )
        .await
    }

    pub async fn guichet_envoyer_code(&self, id: Uuid) -> Result<DefiCodeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/guichet/code"),
            None,
        )
        .await
    }

    pub async fn guichet_constater(
        &self,
        id: Uuid,
        d: &ConstatGuichetDto,
    ) -> Result<ConstatFaitDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/guichet"),
            Some(corps(d)),
        )
        .await
    }

    pub async fn papier_deposer(&self, id: Uuid, d: &DeposerPapierDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/papier"),
            Some(corps(d)),
        )
        .await
    }

    pub async fn papier_controler(&self, id: Uuid, d: &ControlerPapierDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/papier/controle"),
            Some(corps(d)),
        )
        .await
    }

    pub async fn signature_envoyer_code(&self, id: Uuid) -> Result<DefiCodeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/code"),
            None,
        )
        .await
    }

    pub async fn signature_code(
        &self,
        id: Uuid,
        s: &SignerCodeDto,
    ) -> Result<SignatureFaiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/signatures/signataires/{id}/code/verification"),
            Some(corps(s)),
        )
        .await
    }

    /// Vérification **publique** d'un document par son code (sans session).
    pub async fn verifier_par_code(&self, code: &str) -> Result<Value, ApiError> {
        let chemin = format!("/verifier/{}", crate::communication::encoder_requete(code));
        self.appel(Methode::Get, &chemin, None).await
    }

    /// Vérification **publique** par dépôt du PDF reçu : l'empreinte est comparée, rien n'est conservé.
    pub async fn verifier_par_depot(&self, pdf: Vec<u8>) -> Result<Value, ApiError> {
        let (statut, octets) = crate::transport::envoyer_fichier(
            &self.url("/verifier"),
            self.auth(),
            "application/pdf",
            pdf,
        )
        .await?;
        if !(200..300).contains(&statut) {
            return Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ));
        }
        serde_json::from_slice(&octets)
            .map_err(|_| ApiError::Invalide("réponse de vérification illisible".into()))
    }
}
