//! Formulaires, moteur du socle 18 (lots FO2 et FO3) : routes `/frm/*` d'`ent-api`. Droits (`formulaires.creer`,
//! `formulaires.valider`, `formulaires.gerer`), portée, seuil de validation, sensibilité, conditions et répondant calculé sont
//! décidés par le serveur ; ce client transporte.

use ent_types::frm::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /frm` : les formulaires que la personne peut gérer (les siens, ou tous avec `formulaires.gerer`).
    pub async fn frm_lister(&self) -> Result<Vec<FrmFormulaireDto>, ApiError> {
        self.appel(Methode::Get, "/frm", None).await
    }

    /// `GET /frm/modeles`.
    pub async fn frm_modeles(&self) -> Result<Vec<FrmModeleDto>, ApiError> {
        self.appel(Methode::Get, "/frm/modeles", None).await
    }

    /// `POST /frm`.
    pub async fn frm_creer(&self, b: &NouveauFrmBody) -> Result<FrmFormulaireDto, ApiError> {
        self.appel(Methode::Post, "/frm", Some(corps(b)?)).await
    }

    /// `POST /frm/modeles/{code}`.
    pub async fn frm_depuis_modele(
        &self,
        code: &str,
        titre: Option<String>,
    ) -> Result<FrmFormulaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/modeles/{code}"),
            Some(corps(&DepuisModeleBody { titre })?),
        )
        .await
    }

    /// `GET /frm/{id}`.
    pub async fn frm_lire(&self, id: Uuid) -> Result<FrmFormulaireDto, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}"), None).await
    }

    /// `DELETE /frm/{id}` : seul un brouillon jamais publié se supprime.
    pub async fn frm_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/frm/{id}"), None)
            .await
    }

    /// `POST /frm/{id}/reglages`.
    pub async fn frm_regler(
        &self,
        id: Uuid,
        b: &ReglagesFrmBody,
    ) -> Result<FrmFormulaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/reglages"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /frm/{id}/structure` (dernière version, ou `?numero=`).
    pub async fn frm_structure(&self, id: Uuid) -> Result<FrmStructureDto, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/structure"), None)
            .await
    }

    /// `POST /frm/{id}/sections`.
    pub async fn frm_ajouter_section(
        &self,
        id: Uuid,
        b: &NouvelleSectionBody,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/frm/{id}/sections"),
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }

    /// `POST /frm/{id}/questions`.
    pub async fn frm_ajouter_question(
        &self,
        id: Uuid,
        b: &NouvelleQuestionBody,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/frm/{id}/questions"),
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }

    /// `DELETE /frm/{id}/questions/{question}`.
    pub async fn frm_retirer_question(&self, id: Uuid, question: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/frm/{id}/questions/{question}"),
            None,
        )
        .await
    }

    /// `POST /frm/{id}/questions/{question}/libelle` : correction de libellé tracée.
    pub async fn frm_corriger_libelle(
        &self,
        id: Uuid,
        question: Uuid,
        b: &LibelleFrmBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/questions/{question}/libelle"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /frm/{id}/conditions`.
    pub async fn frm_ajouter_condition(
        &self,
        id: Uuid,
        b: &NouvelleConditionBody,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/frm/{id}/conditions"),
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }

    /// `GET /frm/{id}/audience` : aperçu en nombres.
    pub async fn frm_apercu_audience(&self, id: Uuid) -> Result<ApercuAudienceFrm, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/audience"), None)
            .await
    }

    /// `PUT /frm/{id}/audience` : remplace les lignes d'audience.
    pub async fn frm_definir_audience(
        &self,
        id: Uuid,
        criteres: &[CritereFrm],
    ) -> Result<ApercuAudienceFrm, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/frm/{id}/audience"),
            Some(corps(&criteres)?),
        )
        .await
    }

    /// `POST /frm/{id}/publier`.
    pub async fn frm_publier(
        &self,
        id: Uuid,
        changement: Option<String>,
    ) -> Result<BilanPublicationFrm, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/publier"),
            Some(corps(&PublicationFrmBody { changement })?),
        )
        .await
    }

    /// `POST /frm/{id}/valider` (`formulaires.valider`, jamais l'auteur).
    pub async fn frm_valider(
        &self,
        id: Uuid,
        changement: Option<String>,
    ) -> Result<BilanPublicationFrm, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/valider"),
            Some(corps(&PublicationFrmBody { changement })?),
        )
        .await
    }

    /// `POST /frm/{id}/refuser-validation`.
    pub async fn frm_refuser_validation(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/refuser-validation"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /frm/{id}/retirer-validation` : l'auteur reprend un formulaire soumis.
    pub async fn frm_retirer_validation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/retirer-validation"),
            None,
        )
        .await
    }

    /// `POST /frm/{id}/versions` : nouvelle version en brouillon, copie du dernier état.
    pub async fn frm_nouvelle_version(&self, id: Uuid) -> Result<FrmStructureDto, ApiError> {
        self.appel(Methode::Post, &format!("/frm/{id}/versions"), None)
            .await
    }

    /// `POST /frm/{id}/dupliquer`.
    pub async fn frm_dupliquer(&self, id: Uuid) -> Result<FrmFormulaireDto, ApiError> {
        self.appel(Methode::Post, &format!("/frm/{id}/dupliquer"), None)
            .await
    }

    /// `POST /frm/{id}/clore`, `/rouvrir` ou `/archiver`.
    pub async fn frm_cycle(&self, id: Uuid, geste: &str) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/frm/{id}/{geste}"), None)
            .await
    }

    /// `GET /frm/a-repondre`.
    pub async fn frm_a_repondre(&self) -> Result<Vec<ARepondreFrm>, ApiError> {
        self.appel(Methode::Get, "/frm/a-repondre", None).await
    }

    /// `GET /frm/{id}/eleves/{eleve}` : la structure publiée vue par le répondant.
    pub async fn frm_pour_repondre(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<FrmStructureDto, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/eleves/{eleve}"), None)
            .await
    }

    /// `POST /frm/{id}/repondre`.
    pub async fn frm_repondre(
        &self,
        id: Uuid,
        b: &ReponseFrmBody,
    ) -> Result<RecuReponseFrm, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/repondre"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /accords/eleves/{id}/desaccords`.
    pub async fn frm_desaccords(&self, eleve: Uuid) -> Result<Vec<DesaccordFrm>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accords/eleves/{eleve}/desaccords"),
            None,
        )
        .await
    }

    /// `POST /accords/desaccords`.
    pub async fn frm_declarer_desaccord(
        &self,
        b: &DeclarerDesaccordBody,
    ) -> Result<DesaccordFrm, ApiError> {
        self.appel(Methode::Post, "/accords/desaccords", Some(corps(b)?))
            .await
    }

    /// `POST /accords/desaccords/{id}/lever`.
    pub async fn frm_lever_desaccord(
        &self,
        id: Uuid,
        b: &LeverDesaccordBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accords/desaccords/{id}/lever"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /frm/{id}/repondre-anonyme` : participation à un sondage anonyme (aucun élève, aucune correction).
    pub async fn frm_repondre_anonyme(
        &self,
        id: Uuid,
        b: &ReponseAnonymeBody,
    ) -> Result<RecuAnonymeFrm, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/repondre-anonyme"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /frm/{id}/anonymat`.
    pub async fn frm_anonymat(&self, id: Uuid) -> Result<EtatAnonymatFrm, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/anonymat"), None)
            .await
    }

    /// `POST /frm/{id}/texte-libre` (avant la publication d'un sondage anonyme).
    pub async fn frm_texte_libre(
        &self,
        id: Uuid,
        actif: bool,
    ) -> Result<EtatAnonymatFrm, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/texte-libre"),
            Some(serde_json::json!({ "actif": actif })),
        )
        .await
    }

    /// `GET /frm/{id}/resultats`.
    pub async fn frm_resultats(&self, id: Uuid) -> Result<ResultatsFrm, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/resultats"), None)
            .await
    }

    /// `GET /frm/{id}/resultats/ventilation?question_id=&par=` (`classe` ou `niveau`).
    pub async fn frm_ventilation(
        &self,
        id: Uuid,
        question: Uuid,
        par: &str,
    ) -> Result<VentilationFrm, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/frm/{id}/resultats/ventilation?question_id={question}&par={par}"),
            None,
        )
        .await
    }

    /// `GET /frm/{id}/suivi`.
    pub async fn frm_suivi(&self, id: Uuid) -> Result<SuiviFrm, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/suivi"), None)
            .await
    }

    /// `GET /frm/{id}/export` : CSV journalisé côté serveur.
    pub async fn frm_exporter(&self, id: Uuid) -> Result<ExportFrm, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/export"), None)
            .await
    }

    /// `POST /frm/{id}/resultats/publication`.
    pub async fn frm_publier_resultats(&self, id: Uuid, publier: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/frm/{id}/resultats/publication"),
            Some(serde_json::json!({ "publier": publier })),
        )
        .await
    }

    /// `GET /frm/resultats-publies` : les résultats publiés dont je suis destinataire.
    pub async fn frm_resultats_a_lire(&self) -> Result<Vec<ResultatALireFrm>, ApiError> {
        self.appel(Methode::Get, "/frm/resultats-publies", None)
            .await
    }

    /// `GET /frm/{id}/resultats-publies`.
    pub async fn frm_resultats_publies(&self, id: Uuid) -> Result<ResultatsFrm, ApiError> {
        self.appel(Methode::Get, &format!("/frm/{id}/resultats-publies"), None)
            .await
    }
}
