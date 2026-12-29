//! Types JSON du socle 41 pour les écrans d'encadrement (lot I6) et le pilotage (lot I12 : registre des internes,
//! indicateurs). Les vues d'encadrement miroitent celles d'`ent-db/src/internat_encadrement.rs` (mêmes champs),
//! que le web et les applis ne peuvent pas importer.
//!
//! Aucune règle ici : le serveur décide. Aucune donnée de santé (R-IT6).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ───────────────────────── Encadrement de nuit ─────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BesoinEncadrementDto {
    pub id: Uuid,
    pub batiment_id: Uuid,
    /// 1 lundi … 7 dimanche.
    pub jour_semaine: i16,
    pub effectif_min: i16,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BesoinEncadrementSaisieDto {
    pub batiment_id: Uuid,
    pub jour_semaine: i16,
    pub effectif_min: i16,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AstreinteNiveauDto {
    pub niveau: i16,
    pub user_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AstreinteDeclarationDto {
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// Deux ou trois personnes distinctes, le premier niveau d'abord.
    pub chaine: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceNuitDto {
    pub id: Uuid,
    pub batiment_id: Uuid,
    pub nuit: NaiveDate,
    pub user_id: Uuid,
    pub fonction: String,
    pub pris_le: Option<DateTime<Utc>>,
    pub fin_le: Option<DateTime<Utc>>,
    pub transmission_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceNuitSaisieDto {
    pub batiment_id: Uuid,
    pub nuit: NaiveDate,
    pub user_id: Uuid,
    /// `aed`, `maitre_internat`, `cpe_loge`, `veilleur`.
    pub fonction: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrouEncadrementDto {
    pub batiment_id: Uuid,
    pub nuit: NaiveDate,
    pub besoin: i16,
    pub planifies: i16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtatEncadrementDto {
    pub nuit: NaiveDate,
    pub trous: Vec<TrouEncadrementDto>,
    pub astreinte_complete: bool,
}

// ───────────────────────── Registre des internes (INT-235, R. 442-1) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistreInternesDto {
    pub id: Uuid,
    pub au_date: NaiveDate,
    pub produit_le: DateTime<Utc>,
    pub nb_lignes: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistreLigneDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub sexe: Option<String>,
    pub adresse: String,
    pub responsables: String,
    pub entree: NaiveDate,
    pub sortie: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistreDetailDto {
    pub registre: RegistreInternesDto,
    pub lignes: Vec<RegistreLigneDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegistreProduireDto {
    /// Jour auquel le registre est arrêté ; défaut : aujourd'hui.
    #[serde(default)]
    pub au_date: Option<NaiveDate>,
}

// ───────────────────────── Indicateurs (INT-230, INT-231) ─────────────────────────

/// Agrégats d'une période : aucun nom, aucun identifiant d'élève.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndicateursInternatDto {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub internes: i64,
    pub lits: i64,
    pub lits_occupes: i64,
    pub appels_ouverts: i64,
    pub appels_valides: i64,
    /// Attendus marqués absents au dernier pointage de la nuit (nombre de couples élève et nuit).
    pub absences_constatees: i64,
    pub cas_ouverts: i64,
    pub cas_clos: i64,
    /// Délai moyen de clôture des cas clos de la période, en minutes.
    pub delai_moyen_cloture_min: Option<i64>,
    pub evenements: i64,
    pub evenements_critiques: i64,
    pub exercices: i64,
    pub exercices_de_nuit: i64,
}

// ───────────────────────── Honorabilité (INT-219) et purges (INT-237) ─────────────────────────

/// Vérification d'honorabilité en vigueur d'une personne : statut, date, échéance. Rien d'autre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HonorabiliteDto {
    pub user_id: Uuid,
    /// `valide` ou `non_valide`.
    pub statut: String,
    pub verifie_le: NaiveDate,
    pub echeance: NaiveDate,
    /// Valide et non échue aujourd'hui.
    pub a_jour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HonorabiliteSaisieDto {
    pub user_id: Uuid,
    pub statut: String,
    pub verifie_le: NaiveDate,
    pub echeance: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PurgeInternatDto {
    pub categorie: String,
    /// `None` : aucune règle validée, rien ne se purge.
    pub duree_mois: Option<i32>,
    /// Date limite incluse.
    pub jusqu_au: Option<NaiveDate>,
    /// Lignes échues (aperçu) ou détruites (exécution).
    pub lignes: i64,
}

/// INT-251 : une alerte adressée à la chaîne d'astreinte.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AstreinteAlerteDto {
    pub source_id: Uuid,
    /// `alerte` (critique) ou `cas` (élève non retrouvé, non rentré…).
    pub genre: String,
    pub nuit: chrono::NaiveDate,
    pub niveau: i16,
    pub user_id: Uuid,
    pub envoyee_le: chrono::DateTime<chrono::Utc>,
    pub accusee_le: Option<chrono::DateTime<chrono::Utc>>,
    /// Vrai si l'alerte m'est adressée.
    pub moi: bool,
}
