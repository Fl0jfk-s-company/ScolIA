//! Automatismes de facturation : exceptions par élève ou foyer, tri des brouillons, contrôles « élève sans facture », crédits
//! d'avance, pause des relances et réglages. Routes `ent-api/src/finances_auto.rs` ; l'autorité est `ent-db/finances_auto.rs`.
//! Montants en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesFacturationAutoDto {
    /// Les retards sont recherchés chaque nuit (les relances restent à confirmer).
    pub relances_nocturnes: bool,
    /// Écart avec l'an dernier au-delà duquel un brouillon est « à vérifier » (2000 = 20 %).
    pub ecart_a_verifier_bps: i32,
    /// Au-delà, une exception doit être validée par la direction.
    pub exception_seuil_direction_centimes: i64,
    /// Les aides du fonds social accordées sont déduites des factures.
    pub aides_deduites: bool,
    /// Une avance n'est déduite d'une facture qu'avec l'accord du foyer.
    #[serde(default)]
    pub accord_payeur_credit: bool,
    /// Jour du mois (1 à 28) où le lot de prélèvements est préparé et annoncé à la comptabilité ; vide : jamais.
    #[serde(default)]
    pub lot_prelevement_jour: Option<i16>,
    /// Au départ d'un élève, les prélèvements encore « prévus » de ses seules factures sont annulés sans confirmation
    /// (sinon l'arrêt est proposé et confirmé en un clic). Un prélèvement déjà remis à la banque n'est jamais modifié.
    #[serde(default)]
    pub arret_prelevements_depart_auto: bool,
    /// La famille qui règle elle-même est prévenue quelques jours (réglable) avant une échéance.
    #[serde(default = "coche")]
    pub info_avant_echeance: bool,
}

fn coche() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExceptionDto {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub eleve_id: Option<Uuid>,
    pub foyer_id: Option<Uuid>,
    /// Nom de l'élève ou du foyer.
    pub cible: String,
    pub categorie: String,
    pub montant_centimes: Option<i64>,
    pub taux_bps: Option<i32>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub motif: String,
    /// `a_valider`, `active`, `refusee` ou `arretee`.
    pub statut: String,
    /// La personne connectée peut le valider ou le refuser. Rempli par la liste.
    #[serde(default)]
    pub decidable: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExceptionBody {
    pub annee_scolaire: String,
    pub eleve_id: Option<Uuid>,
    pub foyer_id: Option<Uuid>,
    pub categorie: String,
    pub montant_centimes: Option<i64>,
    pub taux_bps: Option<i32>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub motif: String,
}

/// Un brouillon à émettre, avec ce qui mérite un regard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrouillonTriDto {
    pub id: Uuid,
    pub type_piece: String,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub libelle: String,
    pub annee_scolaire: Option<String>,
    pub total_centimes: i64,
    /// Total annuel facturé au même foyer l'année précédente.
    pub an_dernier_centimes: Option<i64>,
    /// Vide : « sans remarque ».
    pub remarques: Vec<String>,
    pub mise_de_cote: bool,
}

/// Une anomalie trouvée par les contrôles de l'année.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    /// `sans_facture`, `sans_cantine`, `sans_internat`, `parti_facture` ou `payeur_manquant`.
    pub code: String,
    pub libelle: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ControleNormalBody {
    pub annee_scolaire: String,
    pub eleve_id: Uuid,
    pub code: String,
    pub motif: String,
}

/// Argent d'avance d'un foyer qui peut être déduit d'une facture ouverte du même foyer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditDeductibleDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    /// `reglement` (trop-perçu) ou `avoir`.
    pub piece: String,
    pub piece_id: Uuid,
    pub libelle: String,
    pub disponible_centimes: i64,
    pub facture_id: Uuid,
    pub facture_numero: String,
    pub deduction_centimes: i64,
    /// Faux quand l'accord du foyer est demandé et pas encore donné.
    pub accord: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeductionChoisie {
    pub piece: String,
    pub piece_id: Uuid,
    pub facture_id: Uuid,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeductionsBody {
    pub deductions: Vec<DeductionChoisie>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReserverCreditBody {
    pub piece: String,
    pub piece_id: Uuid,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PauseRelanceDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub jusqu_au: NaiveDate,
    pub motif: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PauseRelanceBody {
    pub foyer_id: Uuid,
    pub jusqu_au: NaiveDate,
    pub motif: String,
}

/// Relances confirmées ou annulées en un geste.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RelancesLotBody {
    pub relances: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelancesLotDto {
    pub envoyees: i64,
    /// Devenues sans objet (déjà réglées).
    pub annulees: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MiseDeCoteBody {
    pub mettre_de_cote: bool,
}

/// Résultat d'un « mettre à jour les brouillons ».
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActualisationDto {
    pub eleves_recalcules: i64,
    pub ajustements: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

/// Listes de l'établissement pour saisir un tarif sans faute de frappe (EQ012).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoixTarifsDto {
    pub niveaux: Vec<String>,
    pub classes: Vec<ChoixDto>,
    pub formations: Vec<ChoixDto>,
    pub sites: Vec<ChoixDto>,
}

/// Nombre d'élèves présents qu'un tarif d'une grille concerne aujourd'hui.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectifTarifDto {
    pub tarif_id: Uuid,
    pub eleves: i64,
}

/// Tarif retenu pour un élève et un article, avec la raison (et la correction à la main en cours).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TarifRetenuDto {
    pub article_id: Uuid,
    pub article: String,
    /// `None` : aucun tarif de la grille ne convient.
    pub montant_annuel_centimes: Option<i64>,
    pub raison: String,
    /// Correction à la main en cours.
    pub forcage_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TarifForceBody {
    pub annee_scolaire: String,
    pub eleve_id: Uuid,
    pub article_id: Uuid,
    pub montant_annuel_centimes: i64,
    pub motif: String,
}

/// Écart entre ce qui est facturé à un élève pour un article et ce que les tarifs d'aujourd'hui donnent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcartDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub article_id: Uuid,
    pub article: String,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub facture_centimes: i64,
    pub attendu_centimes: i64,
    /// Positif : complément ; négatif : avoir.
    pub ecart_centimes: i64,
    /// Autres régularisations sur cet article (sortie, régime) : à calculer à la main.
    pub a_la_main: bool,
    /// Une pièce est déjà en brouillon pour cet écart : préparer à nouveau la remplace.
    pub prepare: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct EcartChoisi {
    pub eleve_id: Uuid,
    pub article_id: Uuid,
    pub foyer_id: Uuid,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RegularisationsBody {
    pub annee_scolaire: String,
    pub ecarts: Vec<EcartChoisi>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccordCreditDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    pub donne: bool,
    /// L'établissement demande cet accord avant de déduire une avance.
    pub demande: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccordCreditBody {
    pub foyer_id: Uuid,
    pub donne: bool,
}

// ---------- Repas au réel : brouillons d'une période, par foyer ----------

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RepasPeriodeBody {
    pub annee_scolaire: String,
    /// Article de restauration vendu au repas (unité « repas »).
    pub article_id: Uuid,
    pub du: chrono::NaiveDate,
    pub au: chrono::NaiveDate,
    /// Article « repas » auquel facturer les paniers apportés par la famille ; absent : ils ne sont pas facturés.
    #[serde(default)]
    pub article_panier_id: Option<Uuid>,
    /// Élèves laissés de côté à la main.
    #[serde(default)]
    pub exclus: Vec<Uuid>,
    /// `true` : calcule sans rien écrire.
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepasLigneDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub repas: i64,
    /// Paniers famille remis sur la période (comptés seulement si un article panier est choisi).
    #[serde(default)]
    pub paniers: i64,
    /// Jours de remise accordée des mois validés, déjà retirés des repas.
    #[serde(default)]
    pub remises: i64,
    pub prix_centimes: Option<i64>,
    pub total_centimes: i64,
    /// Pourquoi rien n'est facturé à cet élève ; absent : il l'est.
    pub ecarte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepasPeriodeDto {
    pub apercu: bool,
    pub lignes: Vec<RepasLigneDto>,
    pub total_centimes: i64,
    /// Lignes de facture posées (une par élève et par payeur).
    pub posees: i64,
}
