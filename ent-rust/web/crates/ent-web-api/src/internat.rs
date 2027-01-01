//! Internat (socle 41, lots I2 « La nuit ») : appels de la nuit, pointage, clôture, validation, cas ouverts.
//! Routes d'`ent-api/src/internat_nuit.rs`, types de `ent-types::internat_nuit`. Le serveur décide des droits
//! (`internat.lire`, `internat.appel`, `internat.appel.valider`), du périmètre, des élèves protégés (jamais nommés) et
//! de l'état de l'appel ; l'écran ne calcule rien.

use chrono::NaiveDate;
use ent_types::internat_nuit::{
    AppelDto, AppelOuvertureDto, AppelVueDto, CasDto, ClotureResultatDto, PermissionDto,
    PermissionSaisieDto, PointageResultatDto, PointageSaisieDto, ToutPresentSaisieDto,
    ValidationResultatDto,
};
use ent_types::internat_rentree::{CapaciteDto, TableauRentreeDto};
use ent_types::internat_securite::PresentsNuitDto;
use ent_types::internat_sorties::SortieDuSoirDto;
use ent_types::internat_sorties::{AbsenceDto, DecisionDto, SortieDto, TrancheDto};
use ent_types::internat_vie::{EvenementDto, LiaisonDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /internat/nuits/{nuit}/permissions` (INT-258).
    pub async fn internat_permissions(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<PermissionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits/{nuit}/permissions"),
            None,
        )
        .await
    }

    /// `POST /internat/permissions` : accorder une permission particulière.
    pub async fn internat_accorder_permission(
        &self,
        corps: &PermissionSaisieDto,
    ) -> Result<PermissionDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/internat/permissions", Some(v))
            .await
    }

    pub async fn internat_annuler_permission(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/internat/permissions/{id}/annulation"),
            None,
        )
        .await
    }

    /// `GET /internat/appels?nuit=` : les appels d'une nuit.
    pub async fn internat_appels(&self, nuit: NaiveDate) -> Result<Vec<AppelDto>, ApiError> {
        self.appel(Methode::Get, &format!("/internat/appels?nuit={nuit}"), None)
            .await
    }

    /// `POST /internat/appels` : ouvre un appel (liste figée à l'ouverture).
    pub async fn internat_ouvrir_appel(
        &self,
        corps: &AppelOuvertureDto,
    ) -> Result<AppelVueDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/internat/appels", Some(v)).await
    }

    /// `GET /internat/appels/{id}` : la vue d'appel.
    pub async fn internat_vue_appel(&self, id: Uuid) -> Result<AppelVueDto, ApiError> {
        self.appel(Methode::Get, &format!("/internat/appels/{id}"), None)
            .await
    }

    /// `POST /internat/appels/{id}/pointages`.
    pub async fn internat_pointer(
        &self,
        id: Uuid,
        corps: &PointageSaisieDto,
    ) -> Result<PointageResultatDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/pointages"),
            Some(v),
        )
        .await
    }

    /// `POST /internat/appels/{id}/tous-presents` : tous les élèves d'une chambre.
    pub async fn internat_tous_presents(
        &self,
        id: Uuid,
        corps: &ToutPresentSaisieDto,
    ) -> Result<Vec<PointageResultatDto>, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/tous-presents"),
            Some(v),
        )
        .await
    }

    /// `POST /internat/appels/{id}/cloture`.
    pub async fn internat_cloturer(&self, id: Uuid) -> Result<ClotureResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /internat/appels/{id}/validation`.
    pub async fn internat_valider(&self, id: Uuid) -> Result<ValidationResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/appels/{id}/validation"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /internat/cas?nuit=` : les cas de la nuit.
    pub async fn internat_cas(&self, nuit: NaiveDate) -> Result<Vec<CasDto>, ApiError> {
        self.appel(Methode::Get, &format!("/internat/cas?nuit={nuit}"), None)
            .await
    }

    /// `GET /internat/absences/a-traiter` : absences annoncées à décider ou à arbitrer.
    pub async fn internat_absences_a_traiter(&self) -> Result<Vec<AbsenceDto>, ApiError> {
        self.appel(Methode::Get, "/internat/absences/a-traiter", None)
            .await
    }

    /// `GET /internat/sorties/a-traiter` : sorties demandées, retards en attente, blocages.
    pub async fn internat_sorties_a_traiter(&self) -> Result<Vec<SortieDto>, ApiError> {
        self.appel(Methode::Get, "/internat/sorties/a-traiter", None)
            .await
    }

    /// `POST /internat/absences/{id}/decision`.
    pub async fn internat_decider_absence(
        &self,
        id: Uuid,
        corps: &DecisionDto,
    ) -> Result<AbsenceDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{id}/decision"),
            Some(v),
        )
        .await
    }

    /// `POST /internat/sorties/{id}/decision`.
    pub async fn internat_decider_sortie(
        &self,
        id: Uuid,
        corps: &DecisionDto,
    ) -> Result<SortieDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{id}/decision"),
            Some(v),
        )
        .await
    }

    /// `POST /internat/absences/{id}/arbitrage` : la direction tranche une opposition.
    pub async fn internat_trancher_absence(
        &self,
        id: Uuid,
        corps: &TrancheDto,
    ) -> Result<AbsenceDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{id}/arbitrage"),
            Some(v),
        )
        .await
    }

    /// `POST /internat/sorties/{id}/arbitrage`.
    pub async fn internat_trancher_sortie(
        &self,
        id: Uuid,
        corps: &TrancheDto,
    ) -> Result<SortieDto, ApiError> {
        let v = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{id}/arbitrage"),
            Some(v),
        )
        .await
    }

    /// `GET /internat/securite/presents` : la liste des présents de nuit, horodatée.
    pub async fn internat_presents(&self) -> Result<PresentsNuitDto, ApiError> {
        self.appel(Methode::Get, "/internat/securite/presents", None)
            .await
    }

    /// `GET /internat/nuits/{nuit}/sorties-du-soir` : sorties courtes de la nuit (élèves encore attendus).
    pub async fn internat_sorties_du_soir(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<SortieDuSoirDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits/{nuit}/sorties-du-soir"),
            None,
        )
        .await
    }

    /// `GET /internat/nuits/{nuit}/liaison` : faits de liaison entre la nuit et le jour.
    pub async fn internat_liaison_nuit(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<LiaisonDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits/{nuit}/liaison"),
            None,
        )
        .await
    }

    /// `GET /internat/nuits/{nuit}/evenements` : événements déclarés pendant la nuit.
    pub async fn internat_evenements_nuit(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<EvenementDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits/{nuit}/evenements"),
            None,
        )
        .await
    }

    /// `GET /internat/rentree/capacite?date=` : lits actifs, occupés et libres par unité.
    pub async fn internat_capacite(&self, date: NaiveDate) -> Result<CapaciteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/rentree/capacite?date={date}"),
            None,
        )
        .await
    }

    /// `GET /internat/rentree/tableau?annee_id=` : ce qui est prêt pour chaque interne de l'année.
    pub async fn internat_tableau_rentree(
        &self,
        annee_id: Uuid,
    ) -> Result<TableauRentreeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/rentree/tableau?annee_id={annee_id}"),
            None,
        )
        .await
    }
}
