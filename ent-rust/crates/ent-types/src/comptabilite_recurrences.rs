//! Socle 48, lot CG3b : demandes d'achat récurrentes, relances du valideur, propositions de regroupement en commande.
//!
//! Une récurrence prépare un **brouillon** de demande à chaque échéance ; elle ne soumet jamais (le propriétaire relit et soumet).

use crate::comptabilite_achats::LigneDemandeBody;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Réglages d'achats d'une entité (relances, rattrapage des échéances manquées).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AchatsParametreDto {
    pub relance_apres_jours: i32,
    pub relance_intervalle_jours: i32,
    pub relance_max: i32,
    pub rattrapage_max_jours: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierAchatsParametreBody {
    #[serde(default)]
    pub relance_apres_jours: Option<i32>,
    #[serde(default)]
    pub relance_intervalle_jours: Option<i32>,
    #[serde(default)]
    pub relance_max: Option<i32>,
    #[serde(default)]
    pub rattrapage_max_jours: Option<i32>,
}

/// Saisie d'une demande récurrente (création, et remplacement complet à la modification).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerRecurrenceBody {
    pub objet: String,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
    #[serde(default)]
    pub fournisseur_suggere: Option<String>,
    #[serde(default)]
    pub lieu_livraison: Option<String>,
    #[serde(default)]
    pub justification: Option<String>,
    /// `hebdomadaire` ou `mensuelle`.
    pub periodicite: String,
    /// Hebdomadaire : 1 (lundi) à 7 (dimanche).
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    /// Mensuelle : 1 à 28.
    #[serde(default)]
    pub jour_du_mois: Option<i16>,
    pub date_debut: NaiveDate,
    #[serde(default)]
    pub date_fin: Option<NaiveDate>,
    #[serde(default)]
    pub lignes: Vec<LigneDemandeBody>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EtatRecurrenceBody {
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OccurrenceDto {
    pub echeance: NaiveDate,
    /// `generee`, `ignoree` ou `echec`.
    pub issue: String,
    pub demande_id: Option<Uuid>,
    pub demande_numero: Option<String>,
    pub detail: Option<String>,
    pub le: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecurrenceDto {
    pub id: Uuid,
    pub objet: String,
    pub demandeur_user_id: Uuid,
    pub fournisseur_id: Option<Uuid>,
    pub fournisseur_suggere: Option<String>,
    pub lieu_livraison: Option<String>,
    pub justification: Option<String>,
    pub periodicite: String,
    pub jour_semaine: Option<i16>,
    pub jour_du_mois: Option<i16>,
    pub date_debut: NaiveDate,
    pub date_fin: Option<NaiveDate>,
    pub prochaine_echeance: Option<NaiveDate>,
    /// `active`, `suspendue` ou `terminee`.
    pub etat: String,
    pub motif_etat: Option<String>,
    pub nb_lignes: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecurrenceDetailDto {
    pub recurrence: RecurrenceDto,
    pub lignes: Vec<LigneDemandeBody>,
    /// Les 20 dernières échéances traitées, la plus récente d'abord.
    pub occurrences: Vec<OccurrenceDto>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreRecurrences {
    /// `mes` (défaut) ou `toutes` (valideur).
    #[serde(default)]
    pub portee: Option<String>,
}

/// Résultat d'une génération : échéances traitées (brouillons préparés, ignorées ou en échec).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenerationRecurrenceDto {
    pub occurrences: Vec<OccurrenceDto>,
}

/// Demande soumise en attente de décision, avec son âge et ses relances.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DemandeEnAttenteDto {
    pub demande_id: Uuid,
    pub numero: String,
    pub objet: String,
    pub demandeur_user_id: Uuid,
    pub total_ht_centimes: i64,
    pub etape_attendue: String,
    pub soumise_le: DateTime<Utc>,
    pub jours_attente: i64,
    pub nb_relances: i64,
    pub derniere_relance_le: Option<DateTime<Utc>>,
    /// La relance manuelle est possible (propriétaire, au moins un jour depuis la dernière relance).
    pub relance_possible: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreEnAttente {
    /// `mes` (défaut : mes demandes soumises) ou `a_traiter` (celles que je dois décider).
    #[serde(default)]
    pub portee: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RelanceResultatDto {
    pub nb_destinataires: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DemandeRegroupableDto {
    pub demande_id: Uuid,
    pub numero: String,
    pub objet: String,
    pub total_ht_centimes: i64,
    pub date_souhaitee: Option<NaiveDate>,
}

/// Demandes validées d'un même fournisseur, non encore commandées : candidates à un bon de commande unique.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupeRegroupableDto {
    pub fournisseur_id: Uuid,
    pub fournisseur_numero: String,
    pub nb_demandes: i64,
    pub total_ht_centimes: i64,
    pub demandes: Vec<DemandeRegroupableDto>,
}
