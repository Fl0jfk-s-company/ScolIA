//! Socle 27, paliers G6 à G8 et G10 : fin de conservation, blocages (« ne pas supprimer »), relectures avant
//! suppression, archives, réquisitions, fin de contrat. Routes `/rgpd/*` d'`ent-api` ; types d'`ent-types::conservation`.
//!
//! Les fichiers (bordereaux, certificat, paquet d'archives) n'ont pas de méthode : ce sont de simples liens sous
//! `/web/api` (cookie de session).

use ent_types::conservation::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /rgpd/conservation` : la vue d'ensemble.
    pub async fn rgpd_cons_vue(&self) -> Result<ConservationDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/conservation", None).await
    }

    /// `GET /rgpd/conservation/intermediaire` : les dossiers gardés en retrait (lecture tracée).
    pub async fn rgpd_cons_intermediaire(&self) -> Result<Vec<IntermediaireDto>, ApiError> {
        self.appel(Methode::Get, "/rgpd/conservation/intermediaire", None)
            .await
    }

    /// `POST /rgpd/conservation/intermediaire/retour` : remettre un dossier en usage courant.
    pub async fn rgpd_cons_rendre(&self, b: &RendreReq) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/rgpd/conservation/intermediaire/retour",
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/conservation/mise-a-jour` : recenser tout de suite ce que la tâche de nuit recense.
    pub async fn rgpd_cons_mise_a_jour(&self) -> Result<ConservationDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/conservation/mise-a-jour", None)
            .await
    }

    /// `GET /rgpd/conservation/gels` : les blocages, ouverts d'abord.
    pub async fn rgpd_cons_gels(&self) -> Result<Vec<GelDto>, ApiError> {
        self.appel(Methode::Get, "/rgpd/conservation/gels", None)
            .await
    }

    /// `POST /rgpd/conservation/gels` : bloquer la suppression d'un élève.
    pub async fn rgpd_cons_gel_poser(&self, b: &PoserGelReq) -> Result<Vec<GelDto>, ApiError> {
        self.appel(Methode::Post, "/rgpd/conservation/gels", corps(b)?)
            .await
    }

    /// `POST /rgpd/conservation/gels/{id}/levee` : lever un blocage, avec motif.
    pub async fn rgpd_cons_gel_lever(
        &self,
        id: Uuid,
        b: &ConservationMotifReq,
    ) -> Result<Vec<GelDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/gels/{id}/levee"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/conservation/gels/{id}/revue` : repousser la date de revue.
    pub async fn rgpd_cons_gel_revue(
        &self,
        id: Uuid,
        b: &RevueGelReq,
    ) -> Result<Vec<GelDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/gels/{id}/revue"),
            corps(b)?,
        )
        .await
    }

    /// `GET /rgpd/conservation/lots` : les relectures avant suppression.
    pub async fn rgpd_cons_lots(&self) -> Result<Vec<LotDto>, ApiError> {
        self.appel(Methode::Get, "/rgpd/conservation/lots", None)
            .await
    }

    /// `POST /rgpd/conservation/lots` : préparer une relecture.
    pub async fn rgpd_cons_lot_proposer(&self, b: &ProposerLotReq) -> Result<LotDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/conservation/lots", corps(b)?)
            .await
    }

    /// `GET /rgpd/conservation/lots/{id}` : une relecture.
    pub async fn rgpd_cons_lot(&self, id: Uuid) -> Result<LotDto, ApiError> {
        self.appel(Methode::Get, &format!("/rgpd/conservation/lots/{id}"), None)
            .await
    }

    /// `POST /rgpd/conservation/lots/{id}/echantillon` : ouvrir l'échantillon (tracé).
    pub async fn rgpd_cons_echantillon(&self, id: Uuid) -> Result<LotEchantillonDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/lots/{id}/echantillon"),
            None,
        )
        .await
    }

    /// `POST /rgpd/conservation/lots/{id}/retrait` : retirer un dossier, avec motif.
    pub async fn rgpd_cons_retirer(
        &self,
        id: Uuid,
        b: &RetirerDuLotReq,
    ) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/lots/{id}/retrait"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/conservation/lots/{id}/tri` : dossiers à remettre aux archives.
    pub async fn rgpd_cons_tri(&self, id: Uuid, b: &TriArchivesReq) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/lots/{id}/tri"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/conservation/lots/{id}/validation` : valider (mot de passe ou passkey).
    pub async fn rgpd_cons_valider(
        &self,
        id: Uuid,
        b: &ConfirmationReq,
    ) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/lots/{id}/validation"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/conservation/lots/{id}/visa` : noter le visa du service d'archives.
    pub async fn rgpd_cons_visa(&self, id: Uuid, b: &VisaReq) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/lots/{id}/visa"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/conservation/lots/{id}/annulation` : annuler la relecture, avec motif.
    pub async fn rgpd_cons_annuler(
        &self,
        id: Uuid,
        b: &ConservationMotifReq,
    ) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/lots/{id}/annulation"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/conservation/lots/{id}/execution` : exécuter : irréversible.
    pub async fn rgpd_cons_executer(
        &self,
        id: Uuid,
        b: &ConfirmationReq,
    ) -> Result<LotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/conservation/lots/{id}/execution"),
            corps(b)?,
        )
        .await
    }

    /// `GET /rgpd/archives` : versements et années closes.
    pub async fn rgpd_archives(&self) -> Result<ArchivesDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/archives", None).await
    }

    /// `POST /rgpd/archives` : préparer un versement.
    pub async fn rgpd_archives_preparer(
        &self,
        b: &PreparerVersementReq,
    ) -> Result<VersementDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/archives", corps(b)?).await
    }

    /// `POST /rgpd/archives/{id}/transmission` : noter la transmission.
    pub async fn rgpd_archives_transmettre(
        &self,
        id: Uuid,
        b: &TransmettreVersementReq,
    ) -> Result<VersementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/archives/{id}/transmission"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/archives/{id}/accuse` : noter l'accusé de réception.
    pub async fn rgpd_archives_accuser(
        &self,
        id: Uuid,
        b: &AccuserVersementReq,
    ) -> Result<VersementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/archives/{id}/accuse"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/archives/{id}/annulation` : annuler un versement.
    pub async fn rgpd_archives_annuler(
        &self,
        id: Uuid,
        b: &ConservationMotifReq,
    ) -> Result<VersementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/archives/{id}/annulation"),
            corps(b)?,
        )
        .await
    }

    /// `GET /rgpd/requisitions` : les réquisitions.
    pub async fn rgpd_requisitions(&self) -> Result<Vec<RequisitionDto>, ApiError> {
        self.appel(Methode::Get, "/rgpd/requisitions", None).await
    }

    /// `POST /rgpd/requisitions` : enregistrer une réquisition.
    pub async fn rgpd_requisition_enregistrer(
        &self,
        b: &RequisitionReq,
    ) -> Result<Vec<RequisitionDto>, ApiError> {
        self.appel(Methode::Post, "/rgpd/requisitions", corps(b)?)
            .await
    }

    /// `POST /rgpd/requisitions/{id}/remises` : noter une remise.
    pub async fn rgpd_requisition_remise(
        &self,
        id: Uuid,
        b: &RemiseRequisitionReq,
    ) -> Result<Vec<RequisitionDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/requisitions/{id}/remises"),
            corps(b)?,
        )
        .await
    }

    /// `POST /rgpd/requisitions/{id}/cloture` : clore.
    pub async fn rgpd_requisition_clore(
        &self,
        id: Uuid,
        b: &ConservationMotifReq,
    ) -> Result<Vec<RequisitionDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rgpd/requisitions/{id}/cloture"),
            corps(b)?,
        )
        .await
    }

    /// `GET /rgpd/fin-contrat` : la fin de contrat en cours.
    pub async fn rgpd_fin_contrat(&self) -> Result<FinContratPageDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/fin-contrat", None).await
    }

    /// `POST /rgpd/fin-contrat` : annoncer la fin du contrat.
    pub async fn rgpd_fin_contrat_annoncer(
        &self,
        b: &AnnoncerFinContratReq,
    ) -> Result<FinContratPageDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/fin-contrat", corps(b)?)
            .await
    }

    /// `POST /rgpd/fin-contrat/export` : noter la vérification de l'export.
    pub async fn rgpd_fin_contrat_export(
        &self,
        b: &ExportVerifieReq,
    ) -> Result<FinContratPageDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/fin-contrat/export", corps(b)?)
            .await
    }

    /// `POST /rgpd/fin-contrat/archives` : constater la remise des archives.
    pub async fn rgpd_fin_contrat_archives(
        &self,
        b: &ArchivesRemisesReq,
    ) -> Result<FinContratPageDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/fin-contrat/archives", corps(b)?)
            .await
    }

    /// `POST /rgpd/fin-contrat/approbation` : approuver la suppression.
    pub async fn rgpd_fin_contrat_approuver(
        &self,
        b: &ConfirmationReq,
    ) -> Result<FinContratPageDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/fin-contrat/approbation", corps(b)?)
            .await
    }

    /// `POST /rgpd/fin-contrat/annulation` : annuler la fin de contrat.
    pub async fn rgpd_fin_contrat_annuler(
        &self,
        b: &ConservationMotifReq,
    ) -> Result<FinContratPageDto, ApiError> {
        self.appel(Methode::Post, "/rgpd/fin-contrat/annulation", corps(b)?)
            .await
    }

    /// `GET /rgpd/mes-etablissements` : les établissements suivis, en nombres.
    pub async fn rgpd_mes_etablissements(
        &self,
    ) -> Result<Vec<ConformiteEtablissementDto>, ApiError> {
        self.appel(Methode::Get, "/rgpd/mes-etablissements", None)
            .await
    }
}
