//! Socle 46, lot DEM8 : projets des élèves, formation des délégués, absences pour mandat. Lectures typées ; les
//! écritures passent par [`ApiClient::post_json`] (le serveur juge droits et règles).

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ProjetEleves {
    pub id: Uuid,
    pub instance_libelle: String,
    pub titre: String,
    pub description: String,
    pub porteurs_texte: Option<String>,
    pub porteur_nom: String,
    pub depose_le: NaiveDate,
    pub echeance: NaiveDate,
    pub en_retard: bool,
    pub etat: String,
    pub avis_favorable: Option<bool>,
    pub avis: Option<String>,
    pub transmis_le: Option<NaiveDate>,
    pub reponse: Option<String>,
    pub repondu_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChoixVieEleves {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuiviProjets {
    pub projets: Vec<ProjetEleves>,
    pub seances_ca: Vec<ChoixVieEleves>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MesProjetsEleves {
    pub depot_possible: Vec<ChoixVieEleves>,
    pub projets: Vec<ProjetEleves>,
    pub formations: Vec<FormationDelegues>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FormationDelegues {
    pub id: Uuid,
    pub intitule: String,
    pub date_formation: NaiveDate,
    pub heure: String,
    pub lieu: Option<String>,
    pub presents: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DelegueFormation {
    pub mandat_id: Uuid,
    pub nom: String,
    pub instances: String,
    pub forme: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AbsenceMandat {
    pub eleve_nom: String,
    pub motif_mandat: String,
    pub jour: NaiveDate,
    pub heure: String,
    pub presence: Option<String>,
    pub absence_statut: Option<String>,
    pub justification_proposee: bool,
}

impl ApiClient {
    pub async fn mes_projets_eleves(&self) -> Result<MesProjetsEleves, ApiError> {
        self.appel(Methode::Get, "/mes-projets-eleves", None).await
    }

    pub async fn projets_eleves(&self) -> Result<SuiviProjets, ApiError> {
        self.appel(Methode::Get, "/vie-eleves/projets", None).await
    }

    pub async fn formations_delegues(&self) -> Result<Vec<FormationDelegues>, ApiError> {
        self.appel(Methode::Get, "/vie-eleves/formations", None)
            .await
    }

    pub async fn delegues_formation(&self) -> Result<Vec<DelegueFormation>, ApiError> {
        self.appel(Methode::Get, "/vie-eleves/delegues", None).await
    }

    pub async fn absences_mandat(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<AbsenceMandat>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vie-eleves/absences?du={du}&au={au}"),
            None,
        )
        .await
    }
}
