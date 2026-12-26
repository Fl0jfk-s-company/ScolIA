//! Calendrier de l'année (I-029) : les échéances de l'établissement, sans date nationale codée en dur. Il
//! n'exécute aucune action : il rappelle.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// (code, libellé) des fonctions qui portent un jalon.
pub const FONCTIONS: &[(&str, &str)] = &[
    ("direction", "Direction"),
    ("secretariat", "Secrétariat"),
    ("vie_scolaire", "Vie scolaire"),
    ("comptabilite", "Comptabilité"),
    ("orientation", "Orientation"),
    ("examens", "Examens"),
];

pub fn libelle_fonction(code: &str) -> &'static str {
    FONCTIONS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Inconnue", |(_, l)| l)
}

/// Fenêtre d'ouverture de la tâche : `échéance - avance <= aujourd'hui`.
pub fn dans_la_fenetre(
    echeance: Option<NaiveDate>,
    avance_jours: i32,
    aujourdhui: NaiveDate,
) -> bool {
    echeance.is_some_and(|d| (d - aujourdhui).num_days() <= i64::from(avance_jours))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeDto {
    pub rang: i32,
    pub libelle: String,
    pub fait: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JalonDto {
    pub id: Uuid,
    pub modele_code: Option<String>,
    pub libelle: String,
    pub consigne: Option<String>,
    pub lien: Option<String>,
    pub date_echeance: Option<NaiveDate>,
    /// `calculee`, `saisie` ou `reconduite`.
    pub date_origine: String,
    /// Date que la source propose quand la date a été saisie à la main et s'en écarte.
    pub date_calculee: Option<NaiveDate>,
    /// Date de l'année précédente, en rappel.
    pub ancienne_date: Option<NaiveDate>,
    pub avance_jours: i32,
    pub fonction: String,
    pub responsable_user_id: Option<Uuid>,
    pub responsable_nom: Option<String>,
    pub actif: bool,
    pub fait_le: Option<NaiveDate>,
    pub en_retard: bool,
    /// Le lecteur peut cocher « Fait ».
    pub peut_cocher: bool,
    pub mienne: bool,
    pub version: i32,
    pub etapes: Vec<EtapeDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnneeChoixDto {
    pub id: Uuid,
    pub libelle: String,
    pub courante: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendrierAnneeDto {
    pub aujourdhui: NaiveDate,
    pub annees: Vec<AnneeChoixDto>,
    pub annee_id: Option<Uuid>,
    pub peut_gerer: bool,
    pub jalons: Vec<JalonDto>,
    pub personnels: Vec<PersonneChoixDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeleJalonDto {
    pub code: String,
    pub libelle: String,
    pub fonction: String,
    pub avance_jours: i32,
    pub date_proposee: Option<NaiveDate>,
    pub deja: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliquerJalonsBody {
    pub annee_id: Uuid,
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JalonBody {
    /// Obligatoire à la création.
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    pub libelle: String,
    pub consigne: Option<String>,
    pub lien: Option<String>,
    pub date_echeance: Option<NaiveDate>,
    pub avance_jours: i32,
    pub fonction: String,
    pub responsable_user_id: Option<Uuid>,
    pub actif: bool,
    /// Étapes (création seulement), 15 au plus.
    #[serde(default)]
    pub etapes: Vec<String>,
    #[serde(default)]
    pub version: Option<i32>,
    /// Reprendre la date calculée par la source.
    #[serde(default)]
    pub reprendre_calculee: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitBody {
    pub fait: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconduireBody {
    pub de: Uuid,
    pub vers: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bornes_de_la_fenetre() {
        let d = |j| NaiveDate::from_ymd_opt(2027, 3, j).unwrap();
        assert!(dans_la_fenetre(Some(d(20)), 10, d(10)));
        assert!(!dans_la_fenetre(Some(d(21)), 10, d(10)));
        assert!(
            dans_la_fenetre(Some(d(1)), 0, d(10)),
            "en retard reste ouvert"
        );
        assert!(!dans_la_fenetre(None, 10, d(10)));
    }
}
