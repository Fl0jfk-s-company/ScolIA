//! Internat (socle 41, lot I4) : sorties de groupe (création, soumission, décision, annulation, invitations, départ,
//! retour, clôture). Routes d'`ent-api/src/internat_vie.rs`. Le serveur décide des droits, des accords des titulaires
//! et de qui peut partir ; l'écran ne calcule rien.

use chrono::NaiveDate;
use ent_types::internat_vie::{
    AnnulationGroupeDto, AppelGroupeDto, ClotureGroupeDto, DecisionGroupeDto, ElevesAjoutDto,
    EncadrantAjoutDto, PreparationSortieDto, ReglageSortiesProfesseursDto, RelanceSortieDto,
    ResultatAppelDto, ResultatRelanceDto, SortieGroupeDto, SortieGroupeResumeDto,
    SortieGroupeSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/sorties-groupe?du=&au=`.
    pub async fn internat_groupes(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SortieGroupeResumeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/sorties-groupe?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /internat/sorties-groupe/{id}`.
    pub async fn internat_groupe(&self, id: Uuid) -> Result<SortieGroupeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/sorties-groupe/{id}"),
            None,
        )
        .await
    }

    /// `POST /internat/sorties-groupe` : crée un brouillon.
    pub async fn internat_creer_groupe(
        &self,
        saisie: &SortieGroupeSaisieDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/sorties-groupe",
            Some(corps(saisie)?),
        )
        .await
    }

    async fn geste_groupe<T: serde::de::DeserializeOwned>(
        &self,
        id: Uuid,
        suite: &str,
        c: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties-groupe/{id}/{suite}"),
            c,
        )
        .await
    }

    /// `POST …/soumission` : soumet à la direction.
    pub async fn internat_soumettre_groupe(&self, id: Uuid) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "soumission", None).await
    }

    /// `POST …/decision` : la direction accepte ou refuse (motif codé).
    pub async fn internat_decider_groupe(
        &self,
        id: Uuid,
        d: &DecisionGroupeDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "decision", Some(corps(d)?)).await
    }

    /// `POST …/annulation` : annule (motif codé).
    pub async fn internat_annuler_groupe(
        &self,
        id: Uuid,
        a: &AnnulationGroupeDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "annulation", Some(corps(a)?)).await
    }

    /// `POST …/eleves` : invite des élèves (une demande d'accord part aux titulaires).
    pub async fn internat_inviter_groupe(
        &self,
        id: Uuid,
        e: &ElevesAjoutDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "eleves", Some(corps(e)?)).await
    }

    /// `POST …/depart` : appel de départ.
    pub async fn internat_depart_groupe(
        &self,
        id: Uuid,
        a: &AppelGroupeDto,
    ) -> Result<Vec<ResultatAppelDto>, ApiError> {
        self.geste_groupe(id, "depart", Some(corps(a)?)).await
    }

    /// `POST …/retour` : appel de retour.
    pub async fn internat_retour_groupe(
        &self,
        id: Uuid,
        a: &AppelGroupeDto,
    ) -> Result<Vec<ResultatAppelDto>, ApiError> {
        self.geste_groupe(id, "retour", Some(corps(a)?)).await
    }

    /// `POST …/cloture` : clôt avec un bilan codé.
    pub async fn internat_clore_groupe(
        &self,
        id: Uuid,
        c: &ClotureGroupeDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, "cloture", Some(corps(c)?)).await
    }

    /// `GET /internat/sorties-groupe-preparation` : droit de préparer, réglage, internes invitables.
    pub async fn internat_preparation_groupe(&self) -> Result<PreparationSortieDto, ApiError> {
        self.appel(Methode::Get, "/internat/sorties-groupe-preparation", None)
            .await
    }

    /// `PUT /internat/sorties-groupe-reglage` : les professeurs peuvent-ils préparer des sorties ?
    pub async fn internat_regler_groupes(&self, autorise: bool) -> Result<(), ApiError> {
        let b = ReglageSortiesProfesseursDto {
            professeurs_peuvent_creer: autorise,
        };
        self.appel::<()>(
            Methode::Put,
            "/internat/sorties-groupe-reglage",
            Some(corps(&b)?),
        )
        .await
    }

    /// `POST …/relance` : familles sans réponse, ou direction.
    pub async fn internat_relancer_groupe(
        &self,
        id: Uuid,
        cible: &str,
    ) -> Result<ResultatRelanceDto, ApiError> {
        let b = RelanceSortieDto {
            cible: cible.to_string(),
        };
        self.geste_groupe(id, "relance", Some(corps(&b)?)).await
    }

    /// `POST …/encadrants` : ajoute un accompagnateur (compte du personnel).
    /// `POST …/encadrants/{user}/retrait`.
    pub async fn internat_retirer_accompagnateur(
        &self,
        id: Uuid,
        user: Uuid,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, &format!("encadrants/{user}/retrait"), None)
            .await
    }

    /// `POST …/encadrants/remplacement` : fait tracé pendant la sortie.
    pub async fn internat_remplacer_accompagnateur(
        &self,
        id: Uuid,
        ancien_user_id: Uuid,
        nouveau_user_id: Uuid,
    ) -> Result<SortieGroupeDto, ApiError> {
        let c = serde_json::json!({ "ancien_user_id": ancien_user_id, "nouveau_user_id": nouveau_user_id });
        self.geste_groupe(id, "encadrants/remplacement", Some(c))
            .await
    }

    /// `POST …/eleves/{eleve}/retrait`.
    pub async fn internat_retirer_eleve(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(id, &format!("eleves/{eleve}/retrait"), None)
            .await
    }

    /// `POST …/retour/annulation` : remet « parti » un élève pointé rentré par erreur.
    pub async fn internat_annuler_retour(
        &self,
        id: Uuid,
        eleve_id: Uuid,
        motif_code: &str,
    ) -> Result<serde_json::Value, ApiError> {
        let c = serde_json::json!({ "eleve_id": eleve_id, "motif_code": motif_code });
        self.geste_groupe(id, "retour/annulation", Some(c)).await
    }

    pub async fn internat_ajouter_accompagnateur(
        &self,
        id: Uuid,
        user_id: Uuid,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.geste_groupe(
            id,
            "encadrants",
            Some(corps(&EncadrantAjoutDto { user_id })?),
        )
        .await
    }
}
