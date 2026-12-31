//! Publication des versions d'emploi du temps (socle 10, lot T5, EDT-150 à EDT-156) : routes `/edt/versions/*` et
//! `/edt/annees/{id}/publications` d'`ent-api`, inchangées. Les droits (`edt.publication_lire`, `edt.publier`,
//! `edt.revenir_version`, `edt.forcer_conflit`) sont décidés par le serveur ; les types sont ceux d'`ent-types::edt_t5`.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::edt_t5::{
    AnnonceEdtDto, ApercuPublicationDto, CmdPublierDto, DifferencesVersionsDto,
    RapportControlesDto, ResultatIndividuelleDto, ResultatPublicationDto, SignalementEdtDto,
    SignalerBody, TraiterSignalementBody, VersionHistoriqueDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Résultat d'une publication refusée (409 : contrôles bloquants listés dans le corps) ; `None` pour toute autre
/// erreur (le corps d'un 409 est alors un texte simple).
pub fn bloquants_de(erreur: &ApiError) -> Option<ResultatPublicationDto> {
    match erreur {
        ApiError::Conflit(corps) => serde_json::from_str(corps).ok(),
        _ => None,
    }
}

/// Paramètres de fenêtre (`a_partir_du`, `au`) d'un contrôle ou d'un aperçu.
fn fenetre(a_partir_du: Option<NaiveDate>, au: Option<NaiveDate>) -> String {
    let mut v = Vec::new();
    if let Some(d) = a_partir_du {
        v.push(format!("a_partir_du={d}"));
    }
    if let Some(d) = au {
        v.push(format!("au={d}"));
    }
    if v.is_empty() {
        String::new()
    } else {
        format!("?{}", v.join("&"))
    }
}

impl ApiClient {
    /// `POST /edt/versions/{id}/diffusion` : avancer ou retarder la diffusion aux familles.
    pub async fn edt_regler_diffusion(
        &self,
        version: Uuid,
        diffusion_le: DateTime<Utc>,
    ) -> Result<ResultatPublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/edt/versions/{version}/diffusion"),
            Some(json!({ "diffusion_le": diffusion_le })),
        )
        .await
    }

    /// `POST /edt/individuelles` : version individuelle d'un élève.
    pub async fn edt_publier_individuelle(
        &self,
        commande: &serde_json::Value,
    ) -> Result<ResultatIndividuelleDto, ApiError> {
        self.appel(
            Methode::Post,
            "/edt/individuelles",
            Some(commande.clone()),
        )
        .await
    }

    pub async fn edt_mes_annonces(&self) -> Result<Vec<AnnonceEdtDto>, ApiError> {
        self.appel(Methode::Get, "/edt/annonces/moi", None).await
    }

    pub async fn edt_signalements(
        &self,
        version: Uuid,
    ) -> Result<Vec<SignalementEdtDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/versions/{version}/signalements"),
            None,
        )
        .await
    }

    pub async fn edt_signaler(&self, version: Uuid, texte: String) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/edt/versions/{version}/signalements"),
            Some(json!(SignalerBody { texte })),
        )
        .await
    }

    pub async fn edt_traiter_signalement(
        &self,
        signalement: Uuid,
        reponse: Option<String>,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/edt/signalements/{signalement}/traiter"),
            Some(json!(TraiterSignalementBody { reponse })),
        )
        .await
    }

    /// `GET /edt/annees/{id}/publications` : versions de l'année et leur historique de publication.
    pub async fn edt_publications(
        &self,
        annee: Uuid,
    ) -> Result<Vec<VersionHistoriqueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/annees/{annee}/publications"),
            None,
        )
        .await
    }

    /// `GET /edt/versions/{id}/controles` : contrôles sans écriture.
    pub async fn edt_controler_version(
        &self,
        version: Uuid,
        a_partir_du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<RapportControlesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/edt/versions/{version}/controles{}",
                fenetre(a_partir_du, au)
            ),
            None,
        )
        .await
    }

    /// `GET /edt/versions/{id}/apercu` : la vraie bascule, annulée ; rien n'est écrit.
    pub async fn edt_apercu_publication(
        &self,
        version: Uuid,
        a_partir_du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<ApercuPublicationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/versions/{version}/apercu{}", fenetre(a_partir_du, au)),
            None,
        )
        .await
    }

    /// `POST /edt/versions/{id}/publier` : 201 publiée ou annoncée, 200 déjà faite, 409 contrôles bloquants
    /// (voir [`bloquants_de`]).
    pub async fn edt_publier_version(
        &self,
        version: Uuid,
        commande: &CmdPublierDto,
    ) -> Result<ResultatPublicationDto, ApiError> {
        let corps =
            serde_json::to_value(commande).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/edt/versions/{version}/publier"),
            Some(corps),
        )
        .await
    }

    /// `POST /edt/versions/{id}/diffuser` : avance la diffusion d'une version annoncée.
    pub async fn edt_diffuser_version(
        &self,
        version: Uuid,
    ) -> Result<ResultatPublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/edt/versions/{version}/diffuser"),
            None,
        )
        .await
    }

    /// `DELETE /edt/versions/{id}/annonce` : retire l'annonce d'une version non diffusée.
    pub async fn edt_retirer_annonce(&self, version: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/edt/versions/{version}/annonce"),
            None,
        )
        .await
    }

    /// `POST /edt/versions/{id}/retour-arriere` : retire l'annonce, rétablit la version remplacée, ou publie une
    /// copie de la précédente à partir de `a_partir_du` (au plus tôt demain ; le passé ne change pas).
    pub async fn edt_retour_arriere(
        &self,
        version: Uuid,
        a_partir_du: Option<NaiveDate>,
    ) -> Result<ResultatPublicationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/edt/versions/{version}/retour-arriere"),
            Some(json!({ "a_partir_du": a_partir_du })),
        )
        .await
    }

    /// `GET /edt/versions/difference?de=&vers=` : cours ajoutés, retirés, modifiés entre deux versions.
    pub async fn edt_differences_versions(
        &self,
        de: Uuid,
        vers: Uuid,
    ) -> Result<DifferencesVersionsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/versions/difference?de={de}&vers={vers}"),
            None,
        )
        .await
    }
}
