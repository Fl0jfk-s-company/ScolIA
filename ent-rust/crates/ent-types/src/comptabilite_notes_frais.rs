//! Types JSON du socle 48 (comptabilité), lot CG6b : **notes de frais** (`48_COMPTABILITE.md` §11.4, CCG-31, R-CG22, R-CG54).
//!
//! Aucune règle ici : le serveur décide (droits, séparation des tâches, plafonds, barème kilométrique). Montants en centimes (R-CG5),
//! jamais de flottant. Un agent ne se désigne que par son identifiant d'utilisateur et le numéro de son tiers « personnel »
//! (`S000012`) : aucun nom ne figure dans les écritures (R-CG21).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Réglages des notes de frais d'une entité.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFraisParametreDto {
    /// Au-delà, la direction valide en plus du responsable.
    pub plafond_note_centimes: i64,
    /// Une ligne au-dessus exige un motif de dérogation à la soumission.
    pub plafond_ligne_centimes: i64,
    /// Ancienneté maximale d'une dépense à la soumission (jours).
    pub anciennete_max_jours: i32,
}

/// Corps de `PUT /comptabilite/notes-frais/parametres` (`comptabilite.parametrer`) : seuls les champs présents changent.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierNoteFraisParametreBody {
    #[serde(default)]
    pub plafond_note_centimes: Option<i64>,
    #[serde(default)]
    pub plafond_ligne_centimes: Option<i64>,
    #[serde(default)]
    pub anciennete_max_jours: Option<i32>,
}

/// Une tranche de puissance fiscale du barème kilométrique d'une année : d × `tranche1` jusqu'à `d1_max_km`, d × `tranche2` + forfait
/// jusqu'à `d2_max_km`, d × `tranche3` au-delà. Coefficients en millièmes d'euro par kilomètre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaremeKmDto {
    pub id: Uuid,
    pub annee: i32,
    pub cv_min: i16,
    pub cv_max: i16,
    pub d1_max_km: i32,
    pub d2_max_km: i32,
    pub tranche1_milli: i32,
    pub tranche2_milli: i32,
    pub tranche2_forfait_centimes: i64,
    pub tranche3_milli: i32,
    /// Valeurs livrées non encore confirmées par l'expert-comptable.
    pub a_confirmer: bool,
}

/// Corps de `PUT /comptabilite/notes-frais/bareme/{id}` (`comptabilite.parametrer`) : les champs présents changent ; la ligne est alors
/// marquée confirmée.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierBaremeKmBody {
    #[serde(default)]
    pub d1_max_km: Option<i32>,
    #[serde(default)]
    pub d2_max_km: Option<i32>,
    #[serde(default)]
    pub tranche1_milli: Option<i32>,
    #[serde(default)]
    pub tranche2_milli: Option<i32>,
    #[serde(default)]
    pub tranche2_forfait_centimes: Option<i64>,
    #[serde(default)]
    pub tranche3_milli: Option<i32>,
}

/// Filtre de `GET /comptabilite/notes-frais/bareme/estimer` : indemnité d'un trajet, cumul de l'agent compris.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EstimerKmQuery {
    pub date: Option<NaiveDate>,
    pub distance_km: i32,
    pub cv_fiscaux: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstimationKmDto {
    pub annee: i32,
    pub distance_km: i32,
    pub cv_fiscaux: i16,
    /// Kilomètres déjà indemnisés pour cet agent sur l'année (notes non annulées ni refusées).
    pub cumul_avant_km: i32,
    pub indemnite_centimes: i64,
}

/// Ligne saisie d'une note : une dépense (TTC et taux de TVA) ou un trajet kilométrique (distance et puissance fiscale).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneNoteFraisBody {
    pub date_depense: Option<NaiveDate>,
    /// `repas`, `transport`, `hebergement`, `peage_parking`, `fournitures`, `autre` ou `kilometrique`.
    pub nature: String,
    pub libelle: String,
    /// Dépense : montant TTC avancé (obligatoire). Kilométrique : ignoré, le barème décide.
    #[serde(default)]
    pub montant_ttc_centimes: Option<i64>,
    /// Points de base (2000 = 20 %) ; 0 par défaut.
    #[serde(default)]
    pub tva_bp: Option<i32>,
    /// Compte de charge (classe 6) ; à défaut, celui de la nature.
    #[serde(default)]
    pub compte_numero: Option<String>,
    #[serde(default)]
    pub trajet: Option<String>,
    #[serde(default)]
    pub distance_km: Option<i32>,
    #[serde(default)]
    pub cv_fiscaux: Option<i16>,
    /// Pièce justificative : objet du socle 7, déjà déposé. Obligatoire à la soumission pour toute dépense (hors kilométrique).
    #[serde(default)]
    pub justificatif_objet_id: Option<Uuid>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerNoteFraisBody {
    pub objet: String,
    #[serde(default)]
    pub lignes: Vec<LigneNoteFraisBody>,
}

/// Corps de `PUT /comptabilite/notes-frais/{id}` (brouillon ou « à compléter ») : `lignes` présent remplace toutes les lignes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierNoteFraisBody {
    #[serde(default)]
    pub objet: Option<String>,
    #[serde(default)]
    pub lignes: Option<Vec<LigneNoteFraisBody>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SoumettreNoteFraisBody {
    /// Obligatoire si une ligne dépasse le plafond de ligne.
    #[serde(default)]
    pub derogation_plafond_motif: Option<String>,
}

/// Décision sur une note : le motif est obligatoire pour refuser, renvoyer ou annuler.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionNoteFraisBody {
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglerNoteFraisBody {
    /// `virement` ou `cheque`.
    pub moyen: String,
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreNotesFrais {
    /// `mes` (défaut), `a_valider`, `a_comptabiliser`, `a_regler` ou `toutes` (valideur ou comptable).
    #[serde(default)]
    pub portee: Option<String>,
    #[serde(default)]
    pub etat: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFraisDto {
    pub id: Uuid,
    pub numero: String,
    pub agent_user_id: Uuid,
    pub objet: String,
    /// `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `comptabilisee`, `payee` ou `annulee`.
    pub etat: String,
    pub total_ht_centimes: i64,
    pub total_tva_centimes: i64,
    pub total_ttc_centimes: i64,
    pub nb_lignes: i32,
    /// `responsable` ou `direction` : qui doit au moins valider (fixé à la soumission).
    pub niveau_requis: Option<String>,
    pub etape_attendue: Option<String>,
    pub derogation_plafond_motif: Option<String>,
    pub soumise_le: Option<DateTime<Utc>>,
    pub valide_1_par_user_id: Option<Uuid>,
    pub valide_1_le: Option<DateTime<Utc>>,
    pub valide_2_par_user_id: Option<Uuid>,
    pub valide_2_le: Option<DateTime<Utc>>,
    pub motif_decision: Option<String>,
    pub annulee_motif: Option<String>,
    /// Numéro du tiers « personnel » (créé à la comptabilisation).
    pub tiers_numero: Option<String>,
    pub comptabilisee_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneNoteFraisDto {
    pub id: Uuid,
    pub ordre: i16,
    pub date_depense: NaiveDate,
    pub nature: String,
    pub libelle: String,
    pub montant_ht_centimes: i64,
    pub tva_bp: i32,
    pub montant_tva_centimes: i64,
    pub montant_ttc_centimes: i64,
    pub compte_numero: String,
    pub trajet: Option<String>,
    pub distance_km: Option<i32>,
    pub cv_fiscaux: Option<i16>,
    pub cumul_avant_km: Option<i32>,
    pub justificatif_objet_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionNoteFraisDto {
    pub etape: String,
    pub decision: String,
    pub par_user_id: Uuid,
    pub le: DateTime<Utc>,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglementNoteFraisDto {
    pub moyen: String,
    pub montant_centimes: i64,
    pub date_reglement: NaiveDate,
    pub reference: Option<String>,
    pub regle_par_user_id: Uuid,
    pub regle_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteFraisDetailDto {
    pub note: NoteFraisDto,
    pub lignes: Vec<LigneNoteFraisDto>,
    pub decisions: Vec<DecisionNoteFraisDto>,
    pub reglement: Option<ReglementNoteFraisDto>,
    /// Contrôles non bloquants : plafond de ligne dépassé, justificatif manquant, dépense ancienne…
    pub alertes: Vec<String>,
}

/// Total par personne (R-CG54) : la direction ne voit jamais le détail des notes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotalNotesFraisAgentDto {
    pub agent_user_id: Uuid,
    pub nb_notes: i64,
    pub total_ttc_centimes: i64,
}

/// Corps de `POST /comptabilite/notes-frais/justificatifs` (`achats.demander`) : la photo ou le PDF du ticket, en base64. Le type réel
/// est déduit du contenu ; ce que déclare le client n'est jamais cru.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposerJustificatifBody {
    pub nom: String,
    pub contenu_base64: String,
}

/// Justificatif déposé : `objet_id` se place dans `justificatif_objet_id` d'une ligne de note.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JustificatifDeposeDto {
    pub objet_id: Uuid,
    pub nom: String,
    pub mime: String,
    pub taille_octets: i64,
}

/// Lien pré-signé court vers un justificatif.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LienJustificatifDto {
    pub url: String,
    pub expires_at: i64,
}
