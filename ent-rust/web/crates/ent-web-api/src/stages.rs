//! Stages (socle 39, lot ST1 (a)) : dispositifs, paramètres, organismes, sites, contacts, périodes. Routes `/stages/*`
//! d'`ent-api/src/stages.rs` et routes historiques `/entreprises` (carnet) ; types d'`ent-types::stages`. Les droits
//! (`stages.lire`, `stages.parametrer`, `stages.organismes.gerer`, `stages.periodes.gerer`), le verrou de version, les
//! états et les règles de dates sont décidés par le serveur.

use ent_types::referentiel::AnneeScolaireDto;
use ent_types::stages::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /referentiel/annees` : les années scolaires (pour choisir celle des périodes).
    pub async fn stages_annees(&self) -> Result<Vec<AnneeScolaireDto>, ApiError> {
        self.appel(Methode::Get, "/referentiel/annees", None).await
    }

    /// `GET /stages/dispositifs`.
    pub async fn stages_dispositifs(&self) -> Result<Vec<DispositifStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/dispositifs", None).await
    }

    /// `PUT /stages/dispositifs/{code}` : activer ou désactiver un dispositif.
    pub async fn stages_activer_dispositif(&self, code: &str, actif: bool) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/stages/dispositifs/{code}"),
                Some(json!({ "actif": actif })),
            )
            .await?;
        Ok(())
    }

    /// `GET /stages/parametres`.
    pub async fn stages_parametres(&self) -> Result<ParametresStageDto, ApiError> {
        self.appel(Methode::Get, "/stages/parametres", None).await
    }

    /// `PUT /stages/parametres` (champ absent = inchangé, `null` = effacer).
    pub async fn stages_modifier_parametres(
        &self,
        b: &ModifierParametresStageBody,
    ) -> Result<ParametresStageDto, ApiError> {
        self.appel(Methode::Put, "/stages/parametres", corps(b)?)
            .await
    }

    /// `GET /entreprises` : le carnet d'organismes (route historique).
    pub async fn stages_carnet(&self) -> Result<Vec<OrganismeListeDto>, ApiError> {
        self.appel(Methode::Get, "/entreprises", None).await
    }

    /// `POST /entreprises` : ajouter un organisme au carnet (SIRET contrôlé et dédoublonné par le serveur).
    pub async fn stages_creer_organisme(
        &self,
        b: &CreerOrganismeBody,
    ) -> Result<OrganismeListeDto, ApiError> {
        self.appel(Methode::Post, "/entreprises", corps(b)?).await
    }

    /// `GET /stages/organismes/{id}`.
    pub async fn stages_organisme(&self, id: Uuid) -> Result<OrganismeStageDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/organismes/{id}"), None)
            .await
    }

    /// `PUT /stages/organismes/{id}`.
    pub async fn stages_modifier_organisme(
        &self,
        id: Uuid,
        b: &ModifierOrganismeBody,
    ) -> Result<OrganismeStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/organismes/{id}"), corps(b)?)
            .await
    }

    /// `POST /stages/organismes/{id}/etat`.
    pub async fn stages_changer_etat_organisme(
        &self,
        id: Uuid,
        b: &ChangerEtatOrganismeBody,
    ) -> Result<OrganismeStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/organismes/{id}/etat"),
            corps(b)?,
        )
        .await
    }

    /// `GET /stages/organismes/{id}/sites`.
    pub async fn stages_sites(&self, organisme: Uuid) -> Result<Vec<SiteStageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/organismes/{organisme}/sites"),
            None,
        )
        .await
    }

    /// `POST /stages/organismes/{id}/sites`.
    pub async fn stages_creer_site(
        &self,
        organisme: Uuid,
        b: &SiteStageBody,
    ) -> Result<SiteStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/organismes/{organisme}/sites"),
            corps(b)?,
        )
        .await
    }

    /// `PUT /stages/sites/{id}`.
    pub async fn stages_modifier_site(
        &self,
        id: Uuid,
        b: &SiteStageBody,
    ) -> Result<SiteStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/sites/{id}"), corps(b)?)
            .await
    }

    /// `GET /stages/organismes/{id}/contacts` (réservé à `stages.organismes.gerer`).
    pub async fn stages_contacts(&self, organisme: Uuid) -> Result<Vec<ContactStageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/organismes/{organisme}/contacts"),
            None,
        )
        .await
    }

    /// `POST /stages/organismes/{id}/contacts`.
    pub async fn stages_creer_contact(
        &self,
        organisme: Uuid,
        b: &ContactStageBody,
    ) -> Result<ContactStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/organismes/{organisme}/contacts"),
            corps(b)?,
        )
        .await
    }

    /// `PUT /stages/contacts/{id}`.
    pub async fn stages_modifier_contact(
        &self,
        id: Uuid,
        b: &ContactStageBody,
    ) -> Result<ContactStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/contacts/{id}"), corps(b)?)
            .await
    }

    /// `POST /stages/contacts/{id}/desactiver`.
    pub async fn stages_desactiver_contact(&self, id: Uuid, version: i32) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/stages/contacts/{id}/desactiver"),
                Some(json!({ "version": version })),
            )
            .await?;
        Ok(())
    }

    /// `GET /stages/periodes?annee_id=&etat=`.
    pub async fn stages_periodes(
        &self,
        f: &FiltrePeriodesStage,
    ) -> Result<Vec<PeriodeStageDto>, ApiError> {
        let mut params = Vec::new();
        if let Some(a) = f.annee_id {
            params.push(format!("annee_id={a}"));
        }
        if let Some(e) = f.etat.as_deref().filter(|e| !e.is_empty()) {
            params.push(format!("etat={e}"));
        }
        let chemin = if params.is_empty() {
            "/stages/periodes".to_string()
        } else {
            format!("/stages/periodes?{}", params.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /stages/periodes`.
    pub async fn stages_creer_periode(
        &self,
        b: &CreerPeriodeStageBody,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(Methode::Post, "/stages/periodes", corps(b)?)
            .await
    }

    /// `PUT /stages/periodes/{id}`.
    pub async fn stages_modifier_periode(
        &self,
        id: Uuid,
        b: &ModifierPeriodeStageBody,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/periodes/{id}"), corps(b)?)
            .await
    }

    /// `POST /stages/periodes/{id}/publier`.
    pub async fn stages_publier_periode(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/periodes/{id}/publier"),
            Some(json!({ "version": version })),
        )
        .await
    }

    /// `POST /stages/periodes/{id}/fermer`.
    pub async fn stages_fermer_periode(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/periodes/{id}/fermer"),
            Some(json!({ "version": version })),
        )
        .await
    }

    // ───────────── Dossiers de stage (lot ST1 (b)) ─────────────

    /// `GET /stages/dossiers?periode_id=&eleve_id=&etat=`.
    pub async fn stages_dossiers(
        &self,
        f: &FiltreStagesDossiers,
    ) -> Result<Vec<StageListeDto>, ApiError> {
        let mut params = Vec::new();
        if let Some(p) = f.periode_id {
            params.push(format!("periode_id={p}"));
        }
        if let Some(e) = f.eleve_id {
            params.push(format!("eleve_id={e}"));
        }
        if let Some(e) = f.etat.as_deref().filter(|e| !e.is_empty()) {
            params.push(format!("etat={e}"));
        }
        let chemin = if params.is_empty() {
            "/stages/dossiers".to_string()
        } else {
            format!("/stages/dossiers?{}", params.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /stages/dossiers/{id}` : dossier, exigences, contrôles et journal.
    pub async fn stages_dossier(&self, id: Uuid) -> Result<StageDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/dossiers/{id}"), None)
            .await
    }

    /// `POST /stages/dossiers`.
    pub async fn stages_creer_dossier(&self, b: &CreerStageBody) -> Result<StageDto, ApiError> {
        self.appel(Methode::Post, "/stages/dossiers", corps(b)?)
            .await
    }

    /// `PUT /stages/dossiers/{id}` : remplace la fiche.
    pub async fn stages_modifier_dossier(
        &self,
        id: Uuid,
        b: &ModifierStageBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/dossiers/{id}"), corps(b)?)
            .await
    }

    /// `PUT /stages/dossiers/{id}/horaires`.
    pub async fn stages_definir_horaires(
        &self,
        id: Uuid,
        b: &DefinirHorairesBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/stages/dossiers/{id}/horaires"),
            corps(b)?,
        )
        .await
    }

    /// `PUT /stages/dossiers/{id}/activites`.
    pub async fn stages_definir_activites(
        &self,
        id: Uuid,
        b: &DefinirActivitesBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/stages/dossiers/{id}/activites"),
            corps(b)?,
        )
        .await
    }

    /// `POST /stages/dossiers/{id}/transitions`.
    pub async fn stages_transition(
        &self,
        id: Uuid,
        b: &TransitionStageBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/transitions"),
            corps(b)?,
        )
        .await
    }

    /// `GET /stages/referents` : le personnel qu'on peut désigner référent.
    pub async fn stages_referents(&self) -> Result<Vec<ReferentStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/referents", None).await
    }
}
