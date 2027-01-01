//! Parcours et résultats venus d'ailleurs (socle 21, lot V5) : routes `/eva/v5/*` d'`ent-api`. Le serveur décide de tout.

use ent_types::evaluations_v5::{
    AppreciationExterneFamilleDto, CompterExterneBody, DeclarerEnseignementExterneBody,
    DeclarerResultatExterneBody, EnseignementExterneDto, ParcoursPeriodeDto,
    PoserMoyenneStatutBody, PublierMoyenneExterneBody, ResultatExterneDto,
    ResultatExterneFamilleDto, RetirerExterneBody, RetirerMoyenneExterneBody,
    SaisirMoyenneExterneBody,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn eva5_parcours(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<ParcoursPeriodeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v5/eleves/{eleve}/parcours?periode_id={periode}"),
            None,
        )
        .await
    }

    pub async fn eva5_externes(&self, eleve: Uuid) -> Result<Vec<ResultatExterneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v5/eleves/{eleve}/externes"),
            None,
        )
        .await
    }

    /// Ce que la famille et l'élève voient : publié et compté seulement.
    pub async fn eva5_externes_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ResultatExterneFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v5/eleves/{eleve}/externes-famille"),
            None,
        )
        .await
    }

    pub async fn eva5_declarer_externe(
        &self,
        b: &DeclarerResultatExterneBody,
    ) -> Result<ResultatExterneDto, ApiError> {
        self.appel(Methode::Post, "/eva/v5/externes", corps(b)?)
            .await
    }

    pub async fn eva5_compter_externe(
        &self,
        id: Uuid,
        b: &CompterExterneBody,
    ) -> Result<ResultatExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v5/externes/{id}/compter"),
            corps(b)?,
        )
        .await
    }

    pub async fn eva5_publier_externe(&self, id: Uuid) -> Result<ResultatExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v5/externes/{id}/publier"),
            None,
        )
        .await
    }

    pub async fn eva5_retirer_externe(
        &self,
        id: Uuid,
        b: &RetirerExterneBody,
    ) -> Result<ResultatExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v5/externes/{id}/retirer"),
            corps(b)?,
        )
        .await
    }

    pub async fn eva5_enseignements(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<EnseignementExterneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v5/eleves/{eleve}/enseignements-externes"),
            None,
        )
        .await
    }

    pub async fn eva5_declarer_enseignement(
        &self,
        b: &DeclarerEnseignementExterneBody,
    ) -> Result<EnseignementExterneDto, ApiError> {
        self.appel(Methode::Post, "/eva/v5/enseignements-externes", corps(b)?)
            .await
    }

    pub async fn eva5_saisir_moyenne(
        &self,
        enseignement: Uuid,
        b: &SaisirMoyenneExterneBody,
    ) -> Result<EnseignementExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v5/enseignements-externes/{enseignement}/moyennes"),
            corps(b)?,
        )
        .await
    }

    pub async fn eva5_publier_moyenne(
        &self,
        moyenne: Uuid,
        b: &PublierMoyenneExterneBody,
    ) -> Result<EnseignementExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v5/moyennes-externes/{moyenne}/publier"),
            corps(b)?,
        )
        .await
    }

    pub async fn eva5_retirer_publication_moyenne(
        &self,
        moyenne: Uuid,
        b: &RetirerMoyenneExterneBody,
    ) -> Result<EnseignementExterneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v5/moyennes-externes/{moyenne}/retirer-publication"),
            corps(b)?,
        )
        .await
    }
}

impl ApiClient {
    pub async fn eva5_moyenne_statut(
        &self,
        eleve: Uuid,
        b: &PoserMoyenneStatutBody,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<()>(
            Methode::Post,
            &format!("/eva/v5/eleves/{eleve}/moyennes-statut"),
            Some(corps),
        )
        .await
    }

    pub async fn eva5_appreciations_externes_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<AppreciationExterneFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v5/eleves/{eleve}/appreciations-externes-famille"),
            None,
        )
        .await
    }
}
