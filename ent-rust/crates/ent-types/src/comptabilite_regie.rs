//! Types JSON du socle 48 (comptabilité), lot CG4b suite : **régie d'avances** (CGA-170, CGA-187, S-4815, migration 3103).
//!
//! Aucune règle ici : le serveur décide (droits `regie.gerer` / `regie.depenser`, régisseur désigné, plafonds, délai de justificatif,
//! séparation des tâches). Montants en centimes, jamais de flottant. Une pièce justificative ne sort jamais en clair : un lien court
//! pré-signé est émis après contrôle des droits.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Plafond par défaut d'une dépense en espèces (S-4815) : 150 €.
pub const PLAFOND_DEPENSE_DEFAUT_CENTIMES: i64 = 15_000;
/// Délai par défaut pour photographier le justificatif (CGA-187) : 48 h.
pub const DELAI_JUSTIFICATIF_DEFAUT_HEURES: i32 = 48;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegieDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub regisseur_user_id: Uuid,
    pub plafond_avance_centimes: i64,
    pub plafond_depense_centimes: i64,
    pub delai_justificatif_heures: i32,
    /// `active` ou `close`.
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub motif_cloture: Option<String>,
    /// Solde du compte 543 : avance et reconstitutions, moins restitutions et dépenses validées.
    pub solde_comptable_centimes: i64,
    /// Dépenses saisies mais pas encore validées (justificatif attendu ou à contrôler).
    pub en_attente_centimes: i64,
    /// Dépenses refusées et non régularisées : le régisseur doit les couvrir.
    pub refusees_centimes: i64,
    /// Espèces qui doivent se trouver dans la caisse : solde comptable, moins dépenses en attente et refusées.
    pub especes_attendues_centimes: i64,
    /// Plus grande dépense qui peut être saisie maintenant (plafond par dépense, dans la limite des espèces).
    pub disponible_depense_centimes: i64,
    /// Montant à reconstituer pour revenir au plafond d'avance.
    pub a_reconstituer_centimes: i64,
    pub nb_a_justifier: i32,
    pub nb_en_retard: i32,
    pub avance_consentie: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerRegieBody {
    pub code: String,
    pub libelle: String,
    pub regisseur_user_id: Uuid,
    pub plafond_avance_centimes: i64,
    #[serde(default)]
    pub plafond_depense_centimes: Option<i64>,
    #[serde(default)]
    pub delai_justificatif_heures: Option<i32>,
}

/// Seuls les champs présents changent ; changer le régisseur exige qu'il n'ait aucune dépense en cours.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierRegieBody {
    #[serde(default)]
    pub libelle: Option<String>,
    #[serde(default)]
    pub regisseur_user_id: Option<Uuid>,
    #[serde(default)]
    pub plafond_avance_centimes: Option<i64>,
    #[serde(default)]
    pub plafond_depense_centimes: Option<i64>,
    #[serde(default)]
    pub delai_justificatif_heures: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MouvementBody {
    pub montant_centimes: i64,
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouvementRegieDto {
    pub id: Uuid,
    /// `avance_initiale`, `reconstitution` ou `restitution`.
    pub nature: String,
    pub montant_centimes: i64,
    pub date_mouvement: NaiveDate,
    pub reference: Option<String>,
    pub ecriture_id: Uuid,
    pub cree_par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

/// Photo du justificatif (octets en base64, type et nom indicatifs : le serveur décide du type réel).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FichierRegieBody {
    pub nom: String,
    pub mime_type: String,
    pub contenu_base64: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirDepenseBody {
    pub date_depense: NaiveDate,
    pub montant_centimes: i64,
    pub libelle: String,
    #[serde(default)]
    pub commercant: Option<String>,
    /// Justificatif photographié sur place : la dépense passe directement « à valider ».
    #[serde(default)]
    pub fichier: Option<FichierRegieBody>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposerJustificatifBody {
    pub fichier: FichierRegieBody,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValiderDepenseBody {
    /// Compte de charge (classe 6) où imputer la dépense.
    pub compte_charge_numero: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotifBody {
    pub motif: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FiltreDepensesRegie {
    #[serde(default)]
    pub regie_id: Option<Uuid>,
    #[serde(default)]
    pub etat: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepenseRegieDto {
    pub id: Uuid,
    pub regie_id: Uuid,
    pub regie_code: String,
    pub numero: String,
    pub date_depense: NaiveDate,
    pub montant_centimes: i64,
    pub libelle: String,
    pub commercant: Option<String>,
    /// `a_justifier`, `a_valider`, `validee`, `refusee`, `regularisee` ou `annulee`.
    pub etat: String,
    pub saisi_par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub echeance_justificatif: DateTime<Utc>,
    pub a_justificatif: bool,
    pub justificatif_mime: Option<String>,
    pub justificatif_depose_le: Option<DateTime<Utc>>,
    /// Justificatif absent après l'échéance, ou déposé après elle.
    pub en_retard: bool,
    pub compte_charge_numero: Option<String>,
    pub ecriture_id: Option<Uuid>,
    pub decide_par_user_id: Option<Uuid>,
    pub decide_le: Option<DateTime<Utc>>,
    pub motif: Option<String>,
    pub nb_relances: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienJustificatifRegieDto {
    pub url: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelancesRegieDto {
    pub nb_relancees: i32,
}
