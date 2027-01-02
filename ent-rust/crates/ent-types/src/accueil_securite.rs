//! Types JSON des routes `/accueil/securite/*` (socle 14, lot AC5 : comptes rendus, registre de sécurité, rappels).

use crate::accueil::AlerteDto;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionSaisieDto {
    pub libelle: String,
    pub responsable: String,
    pub echeance: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CompteRenduSaisieDto {
    #[serde(default)]
    pub observations: String,
    #[serde(default)]
    pub duree_minutes: Option<i32>,
    #[serde(default)]
    pub actions: Vec<ActionSaisieDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActionSecuriteDto {
    pub id: Uuid,
    pub libelle: String,
    pub responsable: String,
    pub echeance: NaiveDate,
    pub faite_le: Option<DateTime<Utc>>,
    /// Échéance passée et action pas faite.
    pub en_retard: bool,
}

/// Compte rendu d'une alerte. `id` absent : brouillon pré-rempli, pas encore enregistré.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteRenduDto {
    pub id: Option<Uuid>,
    pub alerte: AlerteDto,
    pub eleves_en_classe: i32,
    pub internes: i32,
    pub visiteurs: i32,
    pub en_securite: i32,
    pub manquants: i32,
    pub duree_minutes: Option<i32>,
    pub observations: String,
    pub actions: Vec<ActionSecuriteDto>,
    pub redige_par_nom: Option<String>,
    pub redige_le: Option<DateTime<Utc>>,
    pub valide_par_nom: Option<String>,
    pub valide_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntreeRegistreDto {
    pub alerte: AlerteDto,
    pub compte_rendu_redige: bool,
    pub valide_le: Option<DateTime<Utc>>,
}

/// Rappel d'exercice d'une nature. `etat` : `sans_rappel`, `jamais`, `en_retard`, `bientot`, `a_jour`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RappelExerciceDto {
    pub kind: String,
    pub frequence_mois: i32,
    /// Périodicité proposée par défaut (l'établissement n'a rien réglé).
    pub par_defaut: bool,
    pub dernier_exercice: Option<NaiveDate>,
    pub a_faire_avant: Option<NaiveDate>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistreSecuriteDto {
    pub entrees: Vec<EntreeRegistreDto>,
    /// Actions des comptes rendus validés, pas encore faites.
    pub actions_ouvertes: Vec<ActionSecuriteDto>,
    pub rappels: Vec<RappelExerciceDto>,
    /// Le lecteur peut valider et régler la périodicité.
    pub peut_valider: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrequenceSaisieDto {
    pub kind: String,
    /// 0 : pas de rappel.
    pub frequence_mois: i32,
}

/// Planification d'un exercice (AS11).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExerciceSaisieDto {
    pub kind: String,
    pub scenario: String,
    pub prevu_le: NaiveDate,
    #[serde(default)]
    pub observateurs: String,
}

/// Préalables cochés avant le lancement (ACS-292).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrealablesDto {
    pub forces_prevenues: bool,
    pub communaute_informee: bool,
    pub eleves_besoins_prepares: bool,
    pub sans_arme_factice: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstatDto {
    pub texte: String,
    pub auteur_nom: String,
    pub le: DateTime<Utc>,
}

/// Durées mesurées sur l'alerte de l'exercice, en secondes depuis le déclenchement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChronometrageDto {
    pub premier_pointage: Option<i64>,
    pub dernier_pointage: Option<i64>,
    pub levee: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExerciceDto {
    pub id: Uuid,
    pub kind: String,
    /// Vide pour qui ne prépare pas les exercices.
    pub scenario: String,
    pub observateurs: String,
    pub prevu_le: NaiveDate,
    pub prealables: PrealablesDto,
    /// `prevu`, `en_cours`, `realise` ou `annule`.
    pub etat: String,
    /// Le même scénario a déjà servi au précédent exercice de cette nature.
    pub scenario_repete: bool,
    pub chronometrage: ChronometrageDto,
    pub familles_informees_le: Option<DateTime<Utc>>,
    pub transmis_le: Option<DateTime<Utc>>,
    pub transmis_a: Option<String>,
    pub constats: Vec<ConstatDto>,
}

/// Exercices faits depuis le 1er septembre, par nature, face à ce que demande la périodicité réglée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteurExerciceDto {
    pub kind: String,
    pub faits: i64,
    pub attendus: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExercicesDto {
    pub exercices: Vec<ExerciceDto>,
    pub compteurs: Vec<CompteurExerciceDto>,
    /// Planifie, coche les préalables, transmet.
    pub peut_preparer: bool,
    /// Lance l'exercice et informe les familles.
    pub peut_lancer: bool,
}

/// Message aux familles, constat ou destinataire de la transmission.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TexteExerciceDto {
    pub texte: String,
}
