//! Socle 10, lot T4 : « où est… », élèves sans cours, présence, accusé d'un changement, écran du hall.

use chrono::{NaiveDate, NaiveTime};
use ent_types::edt_t4::{
    AffichageCreeDto, AffichageHallDto, ChangementAConfirmerDto, EcranHallDto, EleveSansCoursDto,
    MaintenantDto, PresenceDto, ReleveLocalisationDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /edt/maintenant/eleves/{id}` : lecture journalisée, pour l'usage annoncé.
    pub async fn maintenant_eleve(&self, id: Uuid, usage: &str) -> Result<MaintenantDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/maintenant/eleves/{id}?usage={usage}"),
            None,
        )
        .await
    }

    /// `GET /edt/maintenant/professeurs/{id}`.
    pub async fn maintenant_personnel(&self, user_id: Uuid) -> Result<PresenceDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/maintenant/professeurs/{user_id}"),
            None,
        )
        .await
    }

    /// `GET /edt/sans-cours` (plage facultative : les deux bornes ou aucune).
    pub async fn eleves_sans_cours(
        &self,
        jour: NaiveDate,
        plage: Option<(NaiveTime, NaiveTime)>,
    ) -> Result<Vec<EleveSansCoursDto>, ApiError> {
        let mut chemin = format!("/edt/sans-cours?jour={jour}");
        if let Some((d, f)) = plage {
            chemin.push_str(&format!(
                "&debut={}&fin={}",
                d.format("%H:%M:%S"),
                f.format("%H:%M:%S")
            ));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /edt/localisation/releve`.
    pub async fn releve_localisation(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ReleveLocalisationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/localisation/releve?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /edt/changements-a-confirmer` (les miens).
    pub async fn changements_a_confirmer(&self) -> Result<Vec<ChangementAConfirmerDto>, ApiError> {
        self.appel(Methode::Get, "/edt/changements-a-confirmer", None)
            .await
    }

    /// `POST /edt/changements-a-confirmer/{id}/vu`.
    pub async fn confirmer_changement(&self, modification: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/edt/changements-a-confirmer/{modification}/vu"),
            None,
        )
        .await
    }

    /// `GET /edt/affichages`.
    pub async fn affichages_hall(&self) -> Result<Vec<AffichageHallDto>, ApiError> {
        self.appel(Methode::Get, "/edt/affichages", None).await
    }

    /// `POST /edt/affichages`.
    pub async fn creer_affichage_hall(&self, libelle: &str) -> Result<AffichageCreeDto, ApiError> {
        let corps = serde_json::json!({ "libelle": libelle });
        self.appel(Methode::Post, "/edt/affichages", Some(corps))
            .await
    }

    /// `DELETE /edt/affichages/{id}`.
    pub async fn revoquer_affichage_hall(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("/edt/affichages/{id}"), None)
            .await
    }

    /// `GET /edt/hall/{jeton}` (sans session).
    pub async fn ecran_hall(&self, jeton: &str) -> Result<EcranHallDto, ApiError> {
        self.appel(Methode::Get, &format!("/edt/hall/{jeton}"), None)
            .await
    }
}
