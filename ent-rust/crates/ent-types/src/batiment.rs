//! Échéances réglementaires du bâtiment (I-026). ScolIA ne dit jamais « conforme à la réglementation » : il dit
//! ce qui a été saisi et quand.

use chrono::{Months, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// (code, libellé) des familles de contrôles.
pub const FAMILLES: &[(&str, &str)] = &[
    ("incendie", "Incendie"),
    ("electricite", "Électricité"),
    ("ascenseur", "Ascenseur"),
    ("gaz_chauffage", "Gaz et chauffage"),
    ("cuisine", "Cuisine"),
    ("eau", "Eau"),
    ("air", "Qualité de l'air"),
    ("amiante_radon", "Amiante et radon"),
    ("aires_sport", "Sport et jeux"),
    ("commission", "Commission de sécurité"),
    ("assurance", "Assurances"),
    ("contrat", "Contrats"),
    ("exercice", "Exercices"),
    ("autre", "Autre"),
];

/// (code, libellé) des résultats d'un passage.
pub const RESULTATS: &[(&str, &str)] = &[
    ("conforme", "Sans observation (selon l'intervenant)"),
    ("reserves", "Avec réserves"),
    ("non_conforme", "Non conforme (selon l'intervenant)"),
    ("avis_favorable", "Avis favorable"),
    ("avis_defavorable", "Avis défavorable"),
    ("sans_objet", "Sans objet"),
];

pub fn libelle_de(liste: &[(&str, &'static str)], code: &str) -> &'static str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Inconnu", |(_, l)| l)
}

/// R-BAT1 : prochaine date après un passage (fin de mois : 31 janvier + 1 mois = dernier jour de février).
pub fn prochaine_echeance(fait_le: NaiveDate, periodicite_mois: Option<i32>) -> Option<NaiveDate> {
    let mois = u32::try_from(periodicite_mois?).ok().filter(|m| *m > 0)?;
    fait_le.checked_add_months(Months::new(mois))
}

/// R-BAT2 : état calculé, jamais stocké (`a_dater`, `en_retard`, `bientot`, `a_jour`).
pub fn etat_controle(
    prochaine: Option<NaiveDate>,
    rappel_jours: i32,
    aujourdhui: NaiveDate,
) -> &'static str {
    match prochaine {
        None => "a_dater",
        Some(d) if d < aujourdhui => "en_retard",
        Some(d) if (d - aujourdhui).num_days() <= i64::from(rappel_jours) => "bientot",
        Some(_) => "a_jour",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleDto {
    pub id: Uuid,
    pub batiment_id: Option<Uuid>,
    pub batiment_libelle: Option<String>,
    /// Bâtiment fermé : le contrôle est signalé, jamais supprimé.
    pub batiment_ferme: bool,
    pub famille: String,
    pub libelle: String,
    pub modele_code: Option<String>,
    pub periodicite_mois: Option<i32>,
    pub prochaine_le: Option<NaiveDate>,
    pub rappel_jours: i32,
    pub responsable_user_id: Option<Uuid>,
    pub responsable_nom: Option<String>,
    pub prestataire: Option<String>,
    pub reference_texte: Option<String>,
    pub cg_contrat_id: Option<Uuid>,
    pub actif: bool,
    pub version: i32,
    pub etat: String,
    pub reserves_ouvertes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExerciceAReprendreDto {
    pub alerte_id: Uuid,
    pub jour: NaiveDate,
    pub genre: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContratEcheanceDto {
    pub id: Uuid,
    pub objet: String,
    pub date_fin: NaiveDate,
    pub date_limite_resiliation: NaiveDate,
    pub reconduction_tacite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatimentTableauDto {
    pub aujourdhui: NaiveDate,
    pub peut_gerer: bool,
    pub controles: Vec<ControleDto>,
    pub batiments: Vec<ChoixDto>,
    /// Personnes désignables (vide sans le droit de gérer).
    pub personnels: Vec<ChoixDto>,
    pub exercices: Vec<ExerciceAReprendreDto>,
    /// `None` : pas de droit comptable, l'onglet n'existe pas.
    pub contrats: Option<Vec<ContratEcheanceDto>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReserveDto {
    pub id: Uuid,
    pub libelle: String,
    pub a_lever_le: Option<NaiveDate>,
    pub etat: String,
    pub levee_le: Option<NaiveDate>,
    pub intervention_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageDto {
    pub id: Uuid,
    pub fait_le: NaiveDate,
    pub resultat: String,
    pub intervenant: Option<String>,
    pub observations: Option<String>,
    pub prochaine_calculee: Option<NaiveDate>,
    pub alerte_id: Option<Uuid>,
    pub corrige_passage_id: Option<Uuid>,
    /// Un passage plus récent le corrige : il reste au registre, mais ne fixe plus la prochaine date.
    #[serde(default)]
    pub corrige: bool,
    pub reserves: Vec<ReserveDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceDto {
    pub id: Uuid,
    pub passage_id: Option<Uuid>,
    pub nom: String,
    pub taille: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleDetailDto {
    pub controle: ControleDto,
    pub peut_gerer: bool,
    pub passages: Vec<PassageDto>,
    pub pieces: Vec<PieceDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeleControleDto {
    pub code: String,
    pub famille: String,
    pub libelle: String,
    pub periodicite_mois: Option<i32>,
    /// Équipement qui conditionne le modèle (`ascenseur`, `cuisine`, `gaz`, `gymnase`, `internat`).
    pub equipement: Option<String>,
    pub deja: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliquerModelesControleBody {
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleBody {
    pub batiment_id: Option<Uuid>,
    pub famille: String,
    pub libelle: String,
    pub periodicite_mois: Option<i32>,
    pub prochaine_le: Option<NaiveDate>,
    pub rappel_jours: i32,
    pub responsable_user_id: Option<Uuid>,
    pub prestataire: Option<String>,
    pub reference_texte: Option<String>,
    pub cg_contrat_id: Option<Uuid>,
    pub actif: bool,
    /// Version lue ; obligatoire pour modifier.
    #[serde(default)]
    pub version: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReserveSaisie {
    pub libelle: String,
    pub a_lever_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageBody {
    pub fait_le: NaiveDate,
    pub resultat: String,
    pub intervenant: Option<String>,
    pub observations: Option<String>,
    /// Date choisie avant validation ; absente = calculée d'après la périodicité.
    pub prochaine_le: Option<NaiveDate>,
    #[serde(default)]
    pub alerte_id: Option<Uuid>,
    #[serde(default)]
    pub corrige_passage_id: Option<Uuid>,
    #[serde(default)]
    pub reserves: Vec<ReserveSaisie>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceBody {
    pub nom: String,
    pub mime: Option<String>,
    pub contenu_base64: String,
    #[serde(default)]
    pub passage_id: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn prochaine_date_fin_de_mois_et_29_fevrier() {
        assert_eq!(
            prochaine_echeance(d(2027, 1, 31), Some(1)),
            Some(d(2027, 2, 28))
        );
        assert_eq!(
            prochaine_echeance(d(2028, 1, 31), Some(1)),
            Some(d(2028, 2, 29))
        );
        assert_eq!(
            prochaine_echeance(d(2028, 2, 29), Some(12)),
            Some(d(2029, 2, 28))
        );
        assert_eq!(
            prochaine_echeance(d(2027, 3, 15), Some(60)),
            Some(d(2032, 3, 15))
        );
        assert_eq!(prochaine_echeance(d(2027, 3, 15), None), None);
    }

    #[test]
    fn etats_aux_bornes() {
        let j = d(2027, 3, 10);
        assert_eq!(etat_controle(None, 60, j), "a_dater");
        assert_eq!(etat_controle(Some(d(2027, 3, 9)), 60, j), "en_retard");
        assert_eq!(etat_controle(Some(j), 0, j), "bientot");
        assert_eq!(etat_controle(Some(d(2027, 3, 20)), 10, j), "bientot");
        assert_eq!(etat_controle(Some(d(2027, 3, 21)), 10, j), "a_jour");
    }
}
