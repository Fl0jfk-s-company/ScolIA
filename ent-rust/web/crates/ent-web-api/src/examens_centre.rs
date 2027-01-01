//! Examens (socle 38), lot EX16 : centre d'examen et tableau de bord. Routes d'`ent-api/src/examens_ex16.rs`, inchangées ; les
//! types JSON reprennent ceux du serveur (`ent-db::examens_ex16`). Le serveur décide de tout (droits, ordre des étapes, purge).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une session d'examens (`GET /examens/sessions`), réduite à ce que l'écran du centre utilise.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SessionExamenDto {
    pub id: Uuid,
    pub nature: String,
    pub titre: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChaineEpreuveDto {
    pub epreuve_id: Uuid,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub recu_le: Option<DateTime<Utc>>,
    pub coffre: Option<String>,
    pub ouverte_le: Option<DateTime<Utc>>,
    pub scelles_intacts: Option<bool>,
    pub observation: Option<String>,
    pub remis_le: Option<DateTime<Utc>>,
    pub nombre_copies: Option<i32>,
    pub etape: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuiviCentreDto {
    pub session_id: Uuid,
    pub titre: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub candidats_exterieurs: i64,
    pub surveillants_convoques: i64,
    pub purgee: bool,
    pub epreuves: Vec<ChaineEpreuveDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PurgeDto {
    pub session_id: Uuid,
    pub candidats: i32,
    pub surveillants: i32,
    pub purgee_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReceptionSujetsDto {
    pub recu_le: DateTime<Utc>,
    pub coffre: String,
    pub temoin_1: Uuid,
    pub temoin_2: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OuvertureEnveloppesDto {
    pub ouverte_le: DateTime<Utc>,
    pub temoin_1: Uuid,
    pub temoin_2: Uuid,
    pub scelles_intacts: bool,
    pub observation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RemiseCopiesDto {
    pub remis_le: DateTime<Utc>,
    pub nombre_copies: i32,
    pub remis_a: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneTableauBordDto {
    pub session_id: Uuid,
    pub titre: String,
    pub nature: String,
    pub etat: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub epreuves: i64,
    pub epreuves_sans_salle: i64,
    pub salles_sans_responsable: i64,
    pub incidents_ouverts: i64,
    pub candidats: i64,
    pub candidats_avec_mesure: i64,
    pub prete: bool,
    pub problemes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IndicateursExamensDto {
    pub sessions: i64,
    pub sessions_pretes: i64,
    pub epreuves: i64,
    pub candidats: i64,
    pub candidats_avec_mesure: i64,
    pub incidents: i64,
    pub incidents_ouverts: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TableauBordExamensDto {
    pub lignes: Vec<LigneTableauBordDto>,
    pub indicateurs: IndicateursExamensDto,
    #[serde(default)]
    pub reussite: Vec<ReussiteExamenDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReussiteExamenDto {
    pub examen_code: String,
    pub session_libelle: String,
    pub presents: Option<i64>,
    pub admis: Option<i64>,
    pub taux_pct: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct CreeDto {
    id: Uuid,
}

fn corps<T: Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /examens/sessions` (gestion).
    pub async fn examens_sessions_liste(&self) -> Result<Vec<SessionExamenDto>, ApiError> {
        self.appel(Methode::Get, "/examens/sessions", None).await
    }

    /// `GET /examens/centre/sessions/{id}/suivi`.
    pub async fn examens_centre_suivi(&self, session: Uuid) -> Result<SuiviCentreDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/centre/sessions/{session}/suivi"),
            None,
        )
        .await
    }

    /// `POST /examens/centre/sessions/{id}/purge` : possible après la fin de la session seulement.
    pub async fn examens_centre_purger(&self, session: Uuid) -> Result<PurgeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/centre/sessions/{session}/purge"),
            None,
        )
        .await
    }

    /// `POST /examens/centre/epreuves/{id}/reception` (201).
    pub async fn examens_centre_reception(
        &self,
        epreuve: Uuid,
        r: &ReceptionSujetsDto,
    ) -> Result<Uuid, ApiError> {
        let c: CreeDto = self
            .appel(
                Methode::Post,
                &format!("/examens/centre/epreuves/{epreuve}/reception"),
                corps(r)?,
            )
            .await?;
        Ok(c.id)
    }

    /// `POST /examens/centre/epreuves/{id}/ouverture` (201).
    pub async fn examens_centre_ouverture(
        &self,
        epreuve: Uuid,
        o: &OuvertureEnveloppesDto,
    ) -> Result<Uuid, ApiError> {
        let c: CreeDto = self
            .appel(
                Methode::Post,
                &format!("/examens/centre/epreuves/{epreuve}/ouverture"),
                corps(o)?,
            )
            .await?;
        Ok(c.id)
    }

    /// `POST /examens/centre/epreuves/{id}/bordereau` (201).
    pub async fn examens_centre_bordereau(
        &self,
        epreuve: Uuid,
        b: &RemiseCopiesDto,
    ) -> Result<Uuid, ApiError> {
        let c: CreeDto = self
            .appel(
                Methode::Post,
                &format!("/examens/centre/epreuves/{epreuve}/bordereau"),
                corps(b)?,
            )
            .await?;
        Ok(c.id)
    }

    /// `GET /examens/tableau-de-bord`.
    pub async fn examens_tableau_bord(&self) -> Result<TableauBordExamensDto, ApiError> {
        self.appel(Methode::Get, "/examens/tableau-de-bord", None)
            .await
    }
}
