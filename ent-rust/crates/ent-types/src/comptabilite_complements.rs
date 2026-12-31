//! Types JSON des compléments du socle 48 (comptabilité) : demandes d'achat partagées et import de devis (CG3a), contrôles des
//! fournisseurs (CG5), avis et revue des paiements (CG7a), dépenses en devise (CG7b), analytique (CG11) et dossier des procédures
//! (CG16b). Aucune règle ici : le serveur décide. Montants en centimes, **aucun IBAN**.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::comptabilite_achats::LigneDemandeBody;

// ───────────────────────── CG3a ─────────────────────────

/// Personne à qui l'on peut ouvrir une demande (elle a le droit de demander).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneDto {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuteurLigneDto {
    pub ligne_id: Uuid,
    pub ordre: i16,
    pub designation: String,
    pub user_id: Uuid,
    pub nom: String,
}

/// Partage d'une demande : le coordinateur (son demandeur), les contributeurs et l'auteur de chaque ligne.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartageDemandeDto {
    pub demande_id: Uuid,
    pub coordinateur_user_id: Uuid,
    pub contributeurs: Vec<PersonneDto>,
    pub lignes: Vec<AuteurLigneDto>,
    /// La demande accepte encore des lignes (brouillon ou à compléter).
    pub ouverte: bool,
    /// Celui qui lit en est le coordinateur.
    pub je_coordonne: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterContributeurBody {
    pub user_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterLigneDemandeBody {
    pub ligne: LigneDemandeBody,
}

/// Import d'un panier ou d'un devis collé : une ligne par article, `désignation ; quantité ; prix unitaire [; taux de TVA]`
/// (point-virgule ou tabulation). `apercu` ne change rien.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImporterLignesBody {
    pub texte: String,
    #[serde(default)]
    pub compte_numero: Option<String>,
    #[serde(default)]
    pub categorie_code: Option<String>,
    /// Taux appliqué aux lignes qui n'en portent pas (points de base ; 2000 par défaut).
    #[serde(default)]
    pub tva_bp: Option<i32>,
    /// Les prix collés sont TTC : ils sont ramenés au HT.
    #[serde(default)]
    pub prix_ttc: bool,
    #[serde(default)]
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneImporteeDto {
    pub designation: String,
    pub quantite: i32,
    pub pu_ht_centimes: i64,
    pub tva_bp: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportLignesDto {
    pub lignes: Vec<LigneImporteeDto>,
    /// Lignes non comprises, avec la raison (« ligne 3 : quantité illisible »).
    pub rejets: Vec<String>,
    pub importe: bool,
}

// ───────────────────────── CG5 ─────────────────────────

/// Un IBAN de fournisseur identique à celui d'un salarié ou d'une famille payeuse. Ni l'IBAN ni la personne ne sont rendus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollisionIbanDto {
    pub fournisseur_id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
    /// `salarie`, `payeur`.
    pub categories: Vec<String>,
    /// `ouverte`, `levee_proposee` ou `levee`.
    pub etat: String,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeverCollisionBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteretDto {
    pub id: Uuid,
    pub declarant_nom: String,
    pub qualite: String,
    pub fournisseur_id: Option<Uuid>,
    pub fournisseur: Option<String>,
    pub nature: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerInteretBody {
    pub declarant_nom: String,
    pub qualite: String,
    #[serde(default)]
    pub fournisseur_id: Option<Uuid>,
    pub nature: String,
    pub debut: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClorerInteretBody {
    pub fin: NaiveDate,
}

/// Commande passée à un fournisseur déclaré pendant la période de la déclaration (liste pour le commissaire aux comptes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandeSignaleeDto {
    pub commande_numero: String,
    pub cree_le: DateTime<Utc>,
    pub fournisseur: String,
    pub declarant_nom: String,
    pub nature: String,
}

/// Chaîne de suppléance : les valideurs dans l'ordre de sollicitation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuppleanceDto {
    pub chaine: Vec<PersonneDto>,
    /// Personnes qui peuvent valider un lot.
    pub possibles: Vec<PersonneDto>,
    /// Moins de deux valideurs possibles : la double validation ne peut pas se faire (R-CG45).
    pub moins_de_deux: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirSuppleanceBody {
    pub user_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttesterIbanBody {
    pub dernier_paiement_le: NaiveDate,
    pub outil_origine: String,
}

/// IBAN en attente qui peut être repris par attestation (aucun IBAN déjà validé sur la fiche).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IbanAAttesterDto {
    pub banque_id: Uuid,
    pub fournisseur_numero: String,
    pub raison_sociale: String,
    pub iban_masque: String,
}

// ───────────────────────── CG7 ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaiementReglageDto {
    pub structure_reduite: bool,
    pub avis_paiement: bool,
    pub delai_suppleance_heures: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModifierPaiementReglageBody {
    #[serde(default)]
    pub structure_reduite: Option<bool>,
    #[serde(default)]
    pub avis_paiement: Option<bool>,
    #[serde(default)]
    pub delai_suppleance_heures: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotRevueDto {
    pub numero: String,
    pub total_centimes: i64,
    pub remis_le: DateTime<Utc>,
    pub double_validation: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevueMensuelleDto {
    /// Premier jour du mois.
    pub mois: NaiveDate,
    pub lots: Vec<LotRevueDto>,
    pub total_centimes: i64,
    pub signee_le: Option<DateTime<Utc>>,
    pub observations: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignerRevueBody {
    pub mois: NaiveDate,
    pub mot_de_passe: String,
    #[serde(default)]
    pub observations: Option<String>,
}

/// Dépense ou avance (en euros) à laquelle on peut attacher le montant d'origine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjetDeviseDto {
    /// `regie_depense`, `regie_avance` ou `note_frais_ligne`.
    pub objet_type: String,
    pub objet_id: Uuid,
    pub libelle: String,
    pub jour: NaiveDate,
    pub montant_eur_centimes: i64,
    pub devise: Option<String>,
    pub montant_origine_centimes: Option<i64>,
    pub taux_millionieme: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirDeviseBody {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub devise: String,
    pub montant_origine_centimes: i64,
    /// D'où vient le montant en euros (« relevé de carte du 3 mars »).
    pub source_taux: String,
}

// ───────────────────────── CG11 ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleAnalytiqueDto {
    pub id: Uuid,
    pub compte_prefixe: Option<String>,
    pub categorie_article: Option<String>,
    pub section_id: Uuid,
    pub section_libelle: String,
    pub axe_code: String,
    pub actif: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerRegleAnalytiqueBody {
    #[serde(default)]
    pub compte_prefixe: Option<String>,
    #[serde(default)]
    pub categorie_article: Option<String>,
    pub section_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MontantCategorieDto {
    pub categorie: String,
    pub montant_centimes: i64,
}

/// Emploi des contributions des familles (CGA-244, C. éduc. R442-48) : produits par nature d'article, charges par activité.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmploiContributionsDto {
    pub exercice_id: Uuid,
    pub produits: Vec<MontantCategorieDto>,
    pub charges: Vec<MontantCategorieDto>,
    pub total_produits_centimes: i64,
    pub total_charges_centimes: i64,
}

// ───────────────────────── CG16b ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierProceduresDto {
    pub id: Uuid,
    pub exercice_id: Uuid,
    pub version: i32,
    pub empreinte: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierProceduresContenuDto {
    pub dossier: DossierProceduresDto,
    pub contenu: String,
}
