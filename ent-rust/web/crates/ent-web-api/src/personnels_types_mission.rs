//! Types de mission du personnel (socle 6, lot P11h, PRS-64) : routes `/personnels/missions/types` d'`ent-api`,
//! inchangées. Création avec `missions.types.gerer` (décidé par le serveur) ; types d'`ent-types::personnels_missions`.

use ent_types::personnels_missions::{CreerTypeMissionBody, TypeMissionDto};

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /personnels/missions/types` : types fournis par ScolIA et propres à l'établissement.
    pub async fn types_de_mission(&self) -> Result<Vec<TypeMissionDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/missions/types", None)
            .await
    }

    /// `POST /personnels/missions/types` : crée un type propre à l'établissement.
    pub async fn creer_type_de_mission(
        &self,
        corps: &CreerTypeMissionBody,
    ) -> Result<TypeMissionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/missions/types",
            serde_json::to_value(corps).ok(),
        )
        .await
    }
}
