//! Périodisations et grilles horaires versionnées (socle 5, S7) : routes `/structure/periodisations*`,
//! `/structure/periodes/{id}` et `/structure/grilles*` d'`ent-api`. Droits `referentiel.lire` /
//! `referentiel.gerer` vérifiés par le serveur ; types d'`ent-types::structure_periodes`.

use ent_types::structure_periodes::{
    CibleSaisieDto, ControlePeriodisationDto, CoupureGrilleDto, GrilleModifDto, GrilleSaisieDto,
    GrilleStructureDto, ModelePeriodesDto, PeriodeModifDto, PeriodeSaisieDto, PeriodisationDto,
    PeriodisationSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /structure/annees/{id}/periodisations` (`archivees` : inclut les archivées).
    pub async fn periodisations_structure(
        &self,
        annee_id: Uuid,
        archivees: bool,
    ) -> Result<Vec<PeriodisationDto>, ApiError> {
        let chemin = if archivees {
            format!("/structure/annees/{annee_id}/periodisations?archivees=true")
        } else {
            format!("/structure/annees/{annee_id}/periodisations")
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /structure/annees/{id}/periodisations`.
    pub async fn creer_periodisation_structure(
        &self,
        annee_id: Uuid,
        s: &PeriodisationSaisieDto,
    ) -> Result<PeriodisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/annees/{annee_id}/periodisations"),
            Some(corps(s)?),
        )
        .await
    }

    /// `GET /structure/annees/{id}/periodisations/modeles` : trimestres et semestres pré-découpés.
    pub async fn modeles_periodisation_structure(
        &self,
        annee_id: Uuid,
    ) -> Result<Vec<ModelePeriodesDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/annees/{annee_id}/periodisations/modeles"),
            None,
        )
        .await
    }

    /// `GET /structure/annees/{id}/periodisations/controle` (STR-32).
    pub async fn controle_periodisation_structure(
        &self,
        annee_id: Uuid,
    ) -> Result<ControlePeriodisationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/annees/{annee_id}/periodisations/controle"),
            None,
        )
        .await
    }

    /// `PUT /structure/periodisations/{id}/periodes` : remplace les périodes.
    pub async fn remplacer_periodes_structure(
        &self,
        id: Uuid,
        periodes: &[PeriodeSaisieDto],
    ) -> Result<PeriodisationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/periodisations/{id}/periodes"),
            Some(corps(&periodes)?),
        )
        .await
    }

    /// `PUT /structure/periodisations/{id}/cibles` : remplace les cibles.
    pub async fn assigner_periodisation_structure(
        &self,
        id: Uuid,
        cibles: &[CibleSaisieDto],
    ) -> Result<PeriodisationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/periodisations/{id}/cibles"),
            Some(corps(&cibles)?),
        )
        .await
    }

    /// `POST /structure/periodisations/{id}/archiver`.
    pub async fn archiver_periodisation_structure(
        &self,
        id: Uuid,
    ) -> Result<PeriodisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/periodisations/{id}/archiver"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `PUT /structure/periodes/{id}` : modifie une période (la périodisation revient entière).
    pub async fn modifier_periode_structure(
        &self,
        id: Uuid,
        m: &PeriodeModifDto,
    ) -> Result<PeriodisationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/periodes/{id}"),
            Some(corps(m)?),
        )
        .await
    }

    /// `GET /structure/grilles` : toutes les versions de grille.
    pub async fn grilles_structure(&self) -> Result<Vec<GrilleStructureDto>, ApiError> {
        self.appel(Methode::Get, "/structure/grilles", None).await
    }

    /// `POST /structure/grilles` : nouvelle version.
    pub async fn versionner_grille_structure(
        &self,
        s: &GrilleSaisieDto,
    ) -> Result<GrilleStructureDto, ApiError> {
        self.appel(Methode::Post, "/structure/grilles", Some(corps(s)?))
            .await
    }

    /// `PUT /structure/grilles/{id}` : remplace une version qui n'a pas commencé.
    pub async fn remplacer_grille_structure(
        &self,
        id: Uuid,
        m: &GrilleModifDto,
    ) -> Result<GrilleStructureDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/grilles/{id}"),
            Some(corps(m)?),
        )
        .await
    }

    /// `DELETE /structure/grilles/{id}` : supprime une version qui n'a pas commencé (réponse vide).
    pub async fn supprimer_grille_structure(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/structure/grilles/{id}"), None)
            .await?;
        Ok(())
    }

    /// `POST /structure/grilles/{code}/coupure` : change la coupure matin / après-midi à partir d'une date.
    pub async fn coupure_grille_structure(
        &self,
        code: &str,
        c: &CoupureGrilleDto,
    ) -> Result<GrilleStructureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/grilles/{code}/coupure"),
            Some(corps(c)?),
        )
        .await
    }
}
