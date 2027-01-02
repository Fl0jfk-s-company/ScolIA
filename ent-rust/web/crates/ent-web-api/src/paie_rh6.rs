//! Socle 49 (paie), lots RH-W3 et RH-W6 : lectures et gestes des échéances (`/rh/echeances/*`, RH6b) et de la santé et
//! sécurité au travail (`/rh/sst/*`, RH7) d'`ent-api`, inchangés. Types d'`ent-types::paie_rh6` et `paie_rh7`.

use chrono::NaiveDate;
use ent_types::paie_rh21::{CampagneDto, NoteVersionDto};
use ent_types::paie_rh6::{EcheanceFaiteDto, EcheanceSuiviDto, RecalculEcheancesDto};
use ent_types::paie_rh7::{AccidentDto, AffichageEtatDto, DuerpVersionDto, VisiteDto};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /rh/echeances/tableau` : échéances ouvertes, dépassées d'abord.
    pub async fn rh_tableau_echeances(
        &self,
        horizon_jours: i64,
    ) -> Result<Vec<EcheanceSuiviDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/echeances/tableau?horizon_jours={horizon_jours}"),
            None,
        )
        .await
    }

    /// `POST /rh/echeances/recalculer` : recalcul pour tout l'établissement.
    pub async fn rh_recalculer_echeances(&self) -> Result<RecalculEcheancesDto, ApiError> {
        self.appel(Methode::Post, "/rh/echeances/recalculer", Some(json!({})))
            .await
    }

    /// `POST /rh/echeances/{id}/faite` : marque l'échéance faite, avec une note de preuve.
    pub async fn rh_echeance_faite(
        &self,
        id: Uuid,
        note: &str,
    ) -> Result<EcheanceFaiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/echeances/{id}/faite"),
            Some(json!({ "preuve_note": note })),
        )
        .await
    }

    /// `GET /rh/sst/visites` : visites, toutes ou d'un état.
    pub async fn rh_visites(&self, etat: Option<&str>) -> Result<Vec<VisiteDto>, ApiError> {
        let chemin = match etat {
            Some(e) => format!("/rh/sst/visites?etat={e}"),
            None => "/rh/sst/visites".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /rh/sst/accidents?a_traiter=true` : accidents dont la déclaration ou le signalement DSN reste à faire.
    pub async fn rh_accidents_a_traiter(&self) -> Result<Vec<AccidentDto>, ApiError> {
        self.appel(Methode::Get, "/rh/sst/accidents?a_traiter=true", None)
            .await
    }

    /// `GET /rh/sst/accidents` : tous les accidents, bénins compris (registre).
    pub async fn rh_accidents_registre(&self) -> Result<Vec<AccidentDto>, ApiError> {
        self.appel(Methode::Get, "/rh/sst/accidents", None).await
    }

    /// `GET /rh/sst/amenagements?salarie_id=…` : aménagements de poste en vigueur d'un salarié.
    pub async fn rh_amenagements_salarie(
        &self,
        salarie: Uuid,
    ) -> Result<Vec<serde_json::Value>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/sst/amenagements?salarie_id={salarie}"),
            None,
        )
        .await
    }

    /// `GET /rh/moi/amenagements` : le salarié lit les siens.
    pub async fn rh_mes_amenagements_poste(&self) -> Result<Vec<serde_json::Value>, ApiError> {
        self.appel(Methode::Get, "/rh/moi/amenagements", None).await
    }

    /// `POST /rh/sst/accidents/{id}/declaree` : déclaration à la caisse faite à la date donnée.
    pub async fn rh_accident_declare(
        &self,
        id: Uuid,
        le: NaiveDate,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/sst/accidents/{id}/declaree"),
            Some(json!({ "le": le })),
        )
        .await
    }

    /// `POST /rh/sst/accidents/{id}/signalement-dsn` : signalement DSN fait à la date donnée.
    pub async fn rh_accident_signale_dsn(
        &self,
        id: Uuid,
        le: NaiveDate,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/sst/accidents/{id}/signalement-dsn"),
            Some(json!({ "le": le })),
        )
        .await
    }

    /// `GET /rh/sst/duerp` : versions du document unique, la plus récente d'abord.
    pub async fn rh_versions_duerp(&self) -> Result<Vec<DuerpVersionDto>, ApiError> {
        self.appel(Methode::Get, "/rh/sst/duerp", None).await
    }

    /// `GET /rh/sst/affichages` : les affichages obligatoires et leur dernier contrôle.
    pub async fn rh_affichages(&self) -> Result<Vec<AffichageEtatDto>, ApiError> {
        self.appel(Methode::Get, "/rh/sst/affichages", None).await
    }

    /// `POST /rh/sst/affichages` : contrôle d'un affichage (conforme, ou non conforme avec une note).
    pub async fn rh_controler_affichage(
        &self,
        code: &str,
        verifie_le: NaiveDate,
        conforme: bool,
        note: Option<&str>,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/sst/affichages",
            Some(json!({ "code": code, "verifie_le": verifie_le, "conforme": conforme, "note": note })),
        )
        .await
    }

    /// `GET /paie/campagne/{annee}` : campagne de fin d'année (RH21).
    pub async fn paie_campagne(&self, annee: i32) -> Result<CampagneDto, ApiError> {
        self.appel(Methode::Get, &format!("/paie/campagne/{annee}"), None)
            .await
    }

    /// `POST /paie/campagne/{annee}/etapes/{code}/faite` : étape faite avec sa preuve.
    pub async fn paie_campagne_etape_faite(
        &self,
        annee: i32,
        code: &str,
        preuve: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/paie/campagne/{annee}/etapes/{code}/faite"),
                Some(json!({ "preuve_note": preuve })),
            )
            .await?;
        Ok(())
    }

    /// `GET /paie/notes-version?annee=` : notes de version d'une année.
    pub async fn paie_notes_version(&self, annee: i32) -> Result<Vec<NoteVersionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/notes-version?annee={annee}"),
            None,
        )
        .await
    }

    /// `POST /paie/notes-version` : rédige une note de version.
    pub async fn paie_note_rediger(
        &self,
        annee: i32,
        titre: &str,
        contenu: &str,
    ) -> Result<NoteVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/notes-version",
            Some(json!({ "annee": annee, "titre": titre, "contenu": contenu })),
        )
        .await
    }

    /// `POST /paie/notes-version/{id}/signature` : signature par une autre personne que le rédacteur.
    pub async fn paie_note_signer(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/paie/notes-version/{id}/signature"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }
}
