//! Décès d'un responsable (ADM-04) : corps et compte rendu.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /dossier/personnes/{id}/deces`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecesPersonneBody {
    pub date_deces: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecesPersonneDto {
    pub liens_clos: usize,
    /// Élèves dont cette personne payait : la comptabilité doit désigner un autre payeur.
    pub payeur_de: Vec<Uuid>,
    /// Élèves qui n'ont plus de titulaire de l'autorité parentale.
    pub sans_titulaire: Vec<Uuid>,
}
