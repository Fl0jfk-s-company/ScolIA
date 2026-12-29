//! Absences des personnels (socle 15) : client des rattrapages dus (lot A8, `/personnels/rattrapages`) et des
//! absences collectives, grève et tableau de crise (lot A9, `/personnels/greves`). Les types sont ceux d'`ent-types`.
//!
//! Aucun droit n'est décidé ici : le serveur répond 403 / 404 hors du cercle (un agent ne voit que ses rattrapages ;
//! la liste des grévistes est réservée à la direction et au secrétariat). Méthodes préfixées `absp_`.

use chrono::{NaiveDate, NaiveTime};
use ent_types::absences_personnels::{
    AnnulationGreveDto, AnnulerGreveBody, CocheGrevistesDto, CocherGrevistesBody,
    ConfirmerCreneauBody, DecisionRattrapageBody, DeclarerGreveBody, GrevisteDto,
    HeuresElevesPerduesDto, PlageRattrapageBody, ProlongerRattrapageBody, ProposerCreneauxBody,
    RattrapageDto, TableauCriseDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

fn jour(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

impl ApiClient {
    // ───────────────────────── A8 : rattrapages dus ─────────────────────────

    /// `GET /personnels/rattrapages/moi` : mes rattrapages (jamais ceux d'un autre).
    pub async fn absp_mes_rattrapages(&self) -> Result<Vec<RattrapageDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/rattrapages/moi", None)
            .await
    }

    /// `GET /personnels/rattrapages` : ceux de l'établissement (direction, secrétariat). `ouverts` : sans les clos.
    pub async fn absp_rattrapages(&self, ouverts: bool) -> Result<Vec<RattrapageDto>, ApiError> {
        let q = if ouverts { "?ouverts=true" } else { "" };
        self.appel(Methode::Get, &format!("/personnels/rattrapages{q}"), None)
            .await
    }

    /// `POST /personnels/rattrapages/{id}/creneaux` : l'agent propose un ou plusieurs créneaux (1 à 10).
    pub async fn absp_proposer_creneaux(
        &self,
        id: Uuid,
        creneaux: Vec<PlageRattrapageBody>,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/rattrapages/{id}/creneaux"),
            corps(&ProposerCreneauxBody { creneaux })?,
        )
        .await
    }

    /// `POST …/creneaux/{creneau}/confirmation` : la direction confirme un créneau.
    pub async fn absp_confirmer_creneau(
        &self,
        id: Uuid,
        creneau: Uuid,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/rattrapages/{id}/creneaux/{creneau}/confirmation"),
            corps(&ConfirmerCreneauBody::default())?,
        )
        .await
    }

    /// `POST …/creneaux/{creneau}/attestation` : direction ou CPE atteste que le créneau a été assuré.
    pub async fn absp_attester_creneau(
        &self,
        id: Uuid,
        creneau: Uuid,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/rattrapages/{id}/creneaux/{creneau}/attestation"),
            None,
        )
        .await
    }

    /// `POST /personnels/rattrapages/{id}/prolongation` : nouvelle échéance, motif codé.
    pub async fn absp_prolonger_rattrapage(
        &self,
        id: Uuid,
        echeance: NaiveDate,
        motif_code: &str,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/rattrapages/{id}/prolongation"),
            corps(&ProlongerRattrapageBody {
                echeance,
                motif_code: motif_code.to_string(),
            })?,
        )
        .await
    }

    /// `POST /personnels/rattrapages/{id}/retenue` : requalifier en retenue.
    pub async fn absp_retenue_rattrapage(
        &self,
        id: Uuid,
        motif_code: Option<String>,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/rattrapages/{id}/retenue"),
            corps(&DecisionRattrapageBody { motif_code })?,
        )
        .await
    }

    /// `POST /personnels/rattrapages/{id}/abandon` : abandonner (motif codé obligatoire).
    pub async fn absp_abandonner_rattrapage(
        &self,
        id: Uuid,
        motif_code: Option<String>,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/rattrapages/{id}/abandon"),
            corps(&DecisionRattrapageBody { motif_code })?,
        )
        .await
    }

    /// `GET /personnels/rattrapages/eleves-perdues?du=&au=` : séances d'élèves non assurées (`rcd.gerer`).
    pub async fn absp_heures_eleves_perdues(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<HeuresElevesPerduesDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/personnels/rattrapages/eleves-perdues?du={}&au={}",
                jour(du),
                jour(au)
            ),
            None,
        )
        .await
    }

    // ───────────────────────── A9 : grève et tableau de crise ─────────────────────────

    /// `GET /personnels/greves?jour=` : liste des grévistes du jour (nature sensible : direction et secrétariat).
    pub async fn absp_grevistes(&self, j: NaiveDate) -> Result<Vec<GrevisteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/greves?jour={}", jour(j)),
            None,
        )
        .await
    }

    /// `POST /personnels/greves` : cocher les grévistes d'une demi-journée, en une seule liste.
    pub async fn absp_cocher_grevistes(
        &self,
        body: &CocherGrevistesBody,
    ) -> Result<CocheGrevistesDto, ApiError> {
        self.appel(Methode::Post, "/personnels/greves", corps(body)?)
            .await
    }

    /// `POST /personnels/greves/moi` : se déclarer gréviste après coup (jamais d'avance).
    pub async fn absp_declarer_greve(
        &self,
        j: NaiveDate,
        heure_debut: Option<NaiveTime>,
        heure_fin: Option<NaiveTime>,
    ) -> Result<GrevisteDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/greves/moi",
            corps(&DeclarerGreveBody {
                jour: j,
                heure_debut,
                heure_fin,
            })?,
        )
        .await
    }

    /// `POST /personnels/greves/annulation` : annuler en lot les séances des grévistes d'un jour.
    pub async fn absp_annuler_seances_greve(
        &self,
        j: NaiveDate,
    ) -> Result<AnnulationGreveDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/greves/annulation",
            corps(&AnnulerGreveBody { jour: j })?,
        )
        .await
    }

    /// `GET /personnels/greves/crise?jour=` : tableau de crise (nombres et classes, aucun nom).
    pub async fn absp_tableau_crise(&self, j: NaiveDate) -> Result<TableauCriseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/greves/crise?jour={}", jour(j)),
            None,
        )
        .await
    }

    /// `GET /personnels/greves/retenue.csv?mois=` : jours de grève du mois, pour la retenue (tracé par le serveur).
    pub async fn absp_retenue_greve_csv(&self, mois: NaiveDate) -> Result<Vec<u8>, ApiError> {
        self.absp_csv(&format!(
            "/personnels/greves/retenue.csv?mois={}",
            jour(mois)
        ))
        .await
    }

    /// `GET /personnels/rectorat/absences` : les absences des agents de l'État qui restent à transmettre.
    pub async fn absp_a_transmettre(
        &self,
    ) -> Result<Vec<ent_types::absences_personnels::TransmissionRectoratDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/rectorat/absences", None)
            .await
    }

    /// CSV des absences à transmettre, ou bordereau de celles transmises un jour donné (tracé par le serveur).
    pub async fn absp_rectorat_csv(
        &self,
        transmises_le: Option<NaiveDate>,
    ) -> Result<Vec<u8>, ApiError> {
        let suite = transmises_le.map_or(String::new(), |d| format!("?transmises_le={}", jour(d)));
        self.absp_csv(&format!("/personnels/rectorat/absences.csv{suite}"))
            .await
    }

    /// `POST /personnels/rectorat/transmises`.
    pub async fn absp_marquer_transmises(
        &self,
        absences: Vec<uuid::Uuid>,
    ) -> Result<ent_types::absences_personnels::TransmissionsBilanDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/rectorat/transmises",
            Some(serde_json::json!({ "absences": absences })),
        )
        .await
    }
}
