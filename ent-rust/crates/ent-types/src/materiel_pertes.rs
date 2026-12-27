//! Socle 44, lot RM6 : formes des échanges `/materiel/pertes*`. Montants en centimes.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagePertesDto {
    pub contestation_jours: i16,
    /// La personne qui a décidé la facturation ne peut pas juger la contestation (coché par défaut). Décoché, c'est
    /// permis et noté au journal.
    #[serde(default = "coche")]
    pub autre_personne_decide: bool,
}

fn coche() -> bool {
    true
}

impl Default for ReglagePertesDto {
    fn default() -> Self {
        Self {
            contestation_jours: 30,
            autre_personne_decide: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaremeSaisieDto {
    pub categorie: String,
    /// `deliberation_ca` ou `decision_organisme`.
    pub decision_type: String,
    pub reference: String,
    pub decision_le: NaiveDate,
    pub applicable_du: NaiveDate,
    pub pct_annee1: i16,
    pub pct_annee2: i16,
    pub pct_annee3: i16,
    pub pct_annee4: i16,
    pub pct_leger: i16,
    pub pct_moyen: i16,
    pub pct_fort: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierPerteDto {
    pub id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub categorie: String,
    pub personne: String,
    /// Faux pour un personnel : aucune facturation possible ici.
    pub eleve: bool,
    /// `perte`, `vol` ou `degradation`.
    pub nature: String,
    pub gravite: Option<String>,
    pub description: Option<String>,
    pub declare_le: NaiveDate,
    /// Constat de remise présent (sans lui, une dégradation n'est pas facturable).
    pub constat_remise: bool,
    pub annee_service: Option<i16>,
    pub valeur_neuf_centimes: Option<i64>,
    pub decision: Option<String>,
    pub montant_centimes: Option<i64>,
    pub motif: Option<String>,
    pub transmis_le: Option<NaiveDate>,
    pub transmis_ref: Option<String>,
    pub contestation: Option<String>,
    pub issue: Option<String>,
    pub reponse: Option<String>,
    /// L'acteur peut contester (responsable, élève majeur ou personnel concerné, dans le délai).
    pub contestable: bool,
    /// Déjà transmis puis réduit ou annulé : un avoir est à émettre.
    pub avoir_a_emettre: bool,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PretConcerneDto {
    pub pret_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub personne: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PertesTableauDto {
    pub gerer: bool,
    pub reglage: ReglagePertesDto,
    pub baremes: Vec<BaremeSaisieDto>,
    pub dossiers: Vec<DossierPerteDto>,
    /// Prêts sur lesquels l'acteur peut ouvrir un dossier.
    pub prets: Vec<PretConcerneDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarationPerteDto {
    pub pret_id: Uuid,
    pub nature: String,
    pub gravite: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalculPerteDto {
    pub valeur_neuf_centimes: i64,
    /// Année scolaire de mise en service (2025 = 2025-2026) ; absente : date d'acquisition du bien.
    pub annee_service: Option<i16>,
    pub gravite: Option<String>,
}

/// Proposition du système : ce n'est pas un montant dû.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionPerteDto {
    pub montant_centimes: i64,
    pub bareme_reference: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionPerteDto {
    /// `facturer`, `remise_gracieuse`, `recherche` ou `retrouve`.
    pub decision: String,
    pub motif: Option<String>,
    pub valeur_neuf_centimes: Option<i64>,
    pub annee_service: Option<i16>,
    pub gravite: Option<String>,
    /// Montant décidé (au plus la proposition).
    pub montant_centimes: Option<i64>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContestationPerteDto {
    pub texte: String,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevuePerteDto {
    /// `maintenue`, `reduite` ou `annulee`.
    pub issue: String,
    pub reponse: String,
    pub montant_centimes: Option<i64>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionPerteDto {
    pub dossier_ids: Vec<Uuid>,
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPertesDto {
    pub csv: String,
    pub lignes: i64,
}
