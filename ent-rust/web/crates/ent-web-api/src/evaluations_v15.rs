//! Évaluations, lot V15 « secrétariat des bulletins » (socle 21, EVA-244 à EVA-255) : contrôle avant publication,
//! publication programmée, lots d'impression, duplicata, guichet, archives, registre annuel, dossier de transfert.
//! Routes `/eva/v15/*` d'`ent-api/src/evaluations_v15.rs` ; types d'`ent-types::evaluations_v15`. Les droits du
//! secrétariat, la relecture des destinataires à l'instant et le silence sur les motifs de protection sont décidés
//! par le serveur.

use ent_types::evaluations_v15::*;
use uuid::Uuid;

use crate::transport::envoyer_octets_post;
use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /eva/v15/controles` (EVA-246) : contrôle d'une classe et d'une période, rien n'est publié.
    pub async fn eva15_controler(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<ControleBulletinsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/eva/v15/controles",
            corps(&ControlerBulletinsBody {
                classe_id,
                periode_id,
            })?,
        )
        .await
    }

    /// `GET /eva/v15/programmations?classe_id=&periode_id=`.
    pub async fn eva15_programmations(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<Vec<ProgrammationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v15/programmations?classe_id={classe_id}&periode_id={periode_id}"),
            None,
        )
        .await
    }

    /// `POST /eva/v15/programmations` (EVA-247, direction).
    pub async fn eva15_programmer(
        &self,
        b: &ProgrammerPublicationBody,
    ) -> Result<ProgrammationDto, ApiError> {
        self.appel(Methode::Post, "/eva/v15/programmations", corps(b)?)
            .await
    }

    /// `POST /eva/v15/programmations/{id}/annuler` (motif obligatoire).
    pub async fn eva15_annuler(&self, id: Uuid, motif: &str) -> Result<ProgrammationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v15/programmations/{id}/annuler"),
            corps(&AnnulerProgrammationBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `POST /eva/v15/lots` (EVA-248 initial, EVA-249 rectificatif).
    pub async fn eva15_lot(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
        nature: &str,
    ) -> Result<LotImpressionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/eva/v15/lots",
            corps(&ProduireLotBody {
                classe_id,
                periode_id,
                nature: nature.to_string(),
            })?,
        )
        .await
    }

    /// `GET /eva/v15/non-ouverts` (BUL-208) : destinataires en ligne qui n'ont pas ouvert le bulletin.
    pub async fn eva15_non_ouverts(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<NonOuvertsBulletinsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v15/non-ouverts?classe_id={classe_id}&periode_id={periode_id}"),
            None,
        )
        .await
    }

    /// `POST /eva/v15/non-ouverts/relancer`.
    pub async fn eva15_relancer(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<RelanceBulletinsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v15/non-ouverts/relancer?classe_id={classe_id}&periode_id={periode_id}"),
            None,
        )
        .await
    }

    /// `POST /eva/v15/bulletins/{id}/remise` (BUL-207).
    pub async fn eva15_remise(
        &self,
        bulletin: Uuid,
        b: &RemiseBulletinBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eva/v15/bulletins/{bulletin}/remise"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v15/bulletins/{id}/destinataires` (BUL-209).
    pub async fn eva15_ajouter_destinataires(
        &self,
        bulletin: Uuid,
    ) -> Result<AjoutDestinatairesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v15/bulletins/{bulletin}/destinataires"),
            None,
        )
        .await
    }

    /// `POST /eva/v15/releves` (EVA-250) : les relevés d'une classe en un PDF.
    pub async fn eva15_releves(
        &self,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<Vec<u8>, ApiError> {
        self.octets_post(
            "/eva/v15/releves",
            corps(&ProduireRelevesBody {
                classe_id,
                periode_id,
            })?,
        )
        .await
    }

    /// `GET /eva/v15/eleves/{id}/guichet` (EVA-244) : qui peut recevoir un document, jamais un motif.
    pub async fn eva15_guichet(&self, eleve: Uuid) -> Result<GuichetEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v15/eleves/{eleve}/guichet"),
            None,
        )
        .await
    }

    /// `POST /eva/v15/archives/recherche` (EVA-252) : au moins un critère, 50 résultats au plus.
    pub async fn eva15_archives(
        &self,
        b: &RechercheArchivesBody,
    ) -> Result<Vec<EleveArchiveDto>, ApiError> {
        self.appel(Methode::Post, "/eva/v15/archives/recherche", corps(b)?)
            .await
    }

    /// `POST /eva/v15/registres` (EVA-254).
    pub async fn eva15_registre(&self, b: &RegistreBody) -> Result<RegistreDto, ApiError> {
        self.appel(Methode::Post, "/eva/v15/registres", corps(b)?)
            .await
    }

    /// `POST /eva/v15/duplicata` (EVA-251) : octets du PDF « Duplicata délivré le … ».
    /// `GET /eva/v15/lots/{id}/impression` : tous les bulletins du lot en un fichier.
    pub async fn eva15_impression_lot(&self, lot: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/eva/v15/lots/{lot}/impression"))
            .await
    }

    pub async fn eva15_duplicata(&self, b: &DuplicataBody) -> Result<Vec<u8>, ApiError> {
        self.octets_post("/eva/v15/duplicata", corps(b)?).await
    }

    /// `POST /eva/v15/eleves/{id}/transfert` (EVA-255) : octets du dossier de transfert.
    pub async fn eva15_transfert(&self, eleve: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_post(&format!("/eva/v15/eleves/{eleve}/transfert"), None)
            .await
    }

    /// `GET /eva/v15/fichiers/{nature}/{id}` : bordereau d'un lot (`lot`), registre (`registre`) ou transfert.
    pub async fn eva15_fichier(&self, nature: &str, id: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/eva/v15/fichiers/{nature}/{id}")),
            self.auth(),
        )
        .await?;
        resultat_octets(statut, octets)
    }

    async fn octets_post(
        &self,
        chemin: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = envoyer_octets_post(&self.url(chemin), self.auth(), corps).await?;
        resultat_octets(statut, octets)
    }
}

fn resultat_octets(statut: u16, octets: Vec<u8>) -> Result<Vec<u8>, ApiError> {
    if (200..300).contains(&statut) {
        Ok(octets)
    } else {
        Err(ApiError::depuis_statut(
            statut,
            String::from_utf8_lossy(&octets).into_owned(),
        ))
    }
}
