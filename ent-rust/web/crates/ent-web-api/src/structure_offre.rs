//! Matières et offre d'enseignements (socle 5, S5) : routes `/structure/matieres` et `/structure/offres`
//! d'`ent-api`. Droits `referentiel.lire` / `referentiel.gerer` vérifiés par le serveur ; types d'
//! `ent-types::structure_offre`.

use ent_types::structure_offre::{
    ApercuFermetureDto, DefusionDto, FermetureOffreDto, FusionDto, FusionnerMatiereDto,
    GroupeOffreDto, IncompatibiliteDto, IncompatibiliteSaisieDto, MatiereDto, MatiereModifDto,
    MatiereSaisieDto, OffreDto, OffreModifDto, OffreSaisieDto, PrerequisSaisieDto,
    RapportFusionDto, RegleChoixDto, RegleChoixSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /structure/matieres/{id}/fusionner` (STR-38).
    /// `POST /structure/matieres/importer` : aperçu, puis création des codes retenus.
    pub async fn importer_matieres(
        &self,
        d: &ent_types::structure_offre::ImporterMatieresDto,
    ) -> Result<ent_types::structure_offre::RapportImportMatieresDto, ApiError> {
        let corps = serde_json::to_value(d).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/structure/matieres/importer", Some(corps))
            .await
    }

    pub async fn fusionner_matieres(
        &self,
        source: Uuid,
        cible: Uuid,
        apercu: bool,
    ) -> Result<RapportFusionDto, ApiError> {
        let corps = serde_json::to_value(FusionnerMatiereDto {
            cible_id: cible,
            apercu,
        })
        .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/structure/matieres/{source}/fusionner"),
            Some(corps),
        )
        .await
    }

    /// `GET /structure/matieres/fusions`.
    pub async fn fusions_matieres(&self) -> Result<Vec<FusionDto>, ApiError> {
        self.appel(Methode::Get, "/structure/matieres/fusions", None)
            .await
    }

    /// `POST /structure/matieres/fusions/{id}/annuler`.
    pub async fn defusionner_matieres(&self, fusion: Uuid) -> Result<DefusionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/matieres/fusions/{fusion}/annuler"),
            None,
        )
        .await
    }

    /// `GET /structure/matieres` (`avec_archivees` : inclut les matières archivées).
    pub async fn matieres_structure(
        &self,
        avec_archivees: bool,
    ) -> Result<Vec<MatiereDto>, ApiError> {
        let chemin = if avec_archivees {
            "/structure/matieres?archivees=true"
        } else {
            "/structure/matieres"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    /// `POST /structure/matieres`.
    pub async fn creer_matiere_structure(
        &self,
        s: &MatiereSaisieDto,
    ) -> Result<MatiereDto, ApiError> {
        self.appel(Methode::Post, "/structure/matieres", Some(corps(s)?))
            .await
    }

    /// `PUT /structure/matieres/{id}`.
    pub async fn modifier_matiere_structure(
        &self,
        id: Uuid,
        m: &MatiereModifDto,
    ) -> Result<MatiereDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/matieres/{id}"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /structure/matieres/{id}/archiver` ou `/desarchiver`.
    pub async fn archiver_matiere_structure(
        &self,
        id: Uuid,
        archiver: bool,
    ) -> Result<MatiereDto, ApiError> {
        let action = if archiver { "archiver" } else { "desarchiver" };
        self.appel(
            Methode::Post,
            &format!("/structure/matieres/{id}/{action}"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /structure/offres` (année courante si `annee_id` est absent).
    pub async fn offres_structure(
        &self,
        annee_id: Option<Uuid>,
    ) -> Result<Vec<OffreDto>, ApiError> {
        let chemin = match annee_id {
            Some(a) => format!("/structure/offres?annee_id={a}"),
            None => "/structure/offres".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /structure/offres/{id}/fermer` : aperçu sans `confirmer`, fermeture avec.
    pub async fn fermer_offre_structure(
        &self,
        id: Uuid,
        f: &FermetureOffreDto,
    ) -> Result<ApercuFermetureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/offres/{id}/fermer"),
            Some(corps(f)?),
        )
        .await
    }

    /// `POST /structure/offres/{id}/rouvrir`.
    pub async fn rouvrir_offre_structure(&self, id: Uuid) -> Result<OffreDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/offres/{id}/rouvrir"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /structure/offres`.
    pub async fn creer_offre_structure(&self, s: &OffreSaisieDto) -> Result<OffreDto, ApiError> {
        self.appel(Methode::Post, "/structure/offres", Some(corps(s)?))
            .await
    }

    /// `PUT /structure/offres/{id}`.
    pub async fn modifier_offre_structure(
        &self,
        id: Uuid,
        m: &OffreModifDto,
    ) -> Result<OffreDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/offres/{id}"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /structure/offres/{id}/groupes` : associe un groupe à l'offre.
    pub async fn associer_groupe_offre(
        &self,
        id: Uuid,
        groupe_id: Uuid,
    ) -> Result<OffreDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/offres/{id}/groupes"),
            Some(corps(&GroupeOffreDto { groupe_id })?),
        )
        .await
    }

    /// `DELETE /structure/offres/{id}/groupes/{groupe_id}` : dissocie un groupe de l'offre.
    pub async fn dissocier_groupe_offre(
        &self,
        id: Uuid,
        groupe_id: Uuid,
    ) -> Result<OffreDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/structure/offres/{id}/groupes/{groupe_id}"),
            None,
        )
        .await
    }

    /// `POST /structure/offres/{id}/prerequis`.
    pub async fn ajouter_prerequis_offre(
        &self,
        id: Uuid,
        p: &PrerequisSaisieDto,
    ) -> Result<OffreDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/offres/{id}/prerequis"),
            Some(corps(p)?),
        )
        .await
    }

    /// `DELETE /structure/prerequis/{id}` (réponse vide).
    pub async fn retirer_prerequis_offre(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/structure/prerequis/{id}"), None)
            .await?;
        Ok(())
    }

    /// `GET /structure/regles-choix?annee_id=`.
    pub async fn regles_choix_structure(
        &self,
        annee_id: Uuid,
    ) -> Result<Vec<RegleChoixDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/regles-choix?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `POST /structure/regles-choix`.
    pub async fn creer_regle_choix_structure(
        &self,
        s: &RegleChoixSaisieDto,
    ) -> Result<RegleChoixDto, ApiError> {
        self.appel(Methode::Post, "/structure/regles-choix", Some(corps(s)?))
            .await
    }

    /// `POST /structure/regles-choix/{id}/archiver` (réponse vide).
    pub async fn archiver_regle_choix_structure(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/structure/regles-choix/{id}/archiver"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(())
    }

    /// `GET /structure/incompatibilites?annee_id=`.
    pub async fn incompatibilites_structure(
        &self,
        annee_id: Uuid,
    ) -> Result<Vec<IncompatibiliteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/incompatibilites?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `POST /structure/incompatibilites`.
    pub async fn declarer_incompatibilite_structure(
        &self,
        s: &IncompatibiliteSaisieDto,
    ) -> Result<IncompatibiliteDto, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/incompatibilites",
            Some(corps(s)?),
        )
        .await
    }

    /// `POST /structure/incompatibilites/{id}/archiver` (réponse vide).
    pub async fn archiver_incompatibilite_structure(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/structure/incompatibilites/{id}/archiver"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(())
    }
}
