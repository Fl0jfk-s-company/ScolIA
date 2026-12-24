//! Absences injustifiées des boursiers (socle 12, lot AS11a) : `GET /assiduite/export/bourses[.csv]`. Le serveur décide des
//! droits (`bourses.gerer`) ; ScolIA donne des jours et un trimestre, jamais une somme.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Adresse du CSV (lien de téléchargement).
pub const ADRESSE_EXPORT_BOURSES_CSV: &str =
    "/web/api/assiduite/export/bourses.csv?depassement=true";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JoursInjustifiesBourse {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub annee_scolaire: String,
    pub jusqu_au: NaiveDate,
    pub demi_journees: usize,
    pub jours: usize,
    pub demi_journee_en_plus: bool,
    pub depasse: bool,
    pub jours_au_dela: usize,
    pub trimestre_franchissement: Option<u8>,
    pub franchi_le: Option<NaiveDate>,
    pub par_trimestre: [usize; 3],
}

impl ApiClient {
    /// `GET /assiduite/export/bourses?depassement=` : décompte des boursiers de l'année en cours.
    pub async fn absences_boursiers(
        &self,
        seulement_depassement: bool,
    ) -> Result<Vec<JoursInjustifiesBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/export/bourses?depassement={seulement_depassement}"),
            None,
        )
        .await
    }
}
