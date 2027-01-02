//! Types JSON du socle 48 (comptabilité), lot CG1 : entité, exercices, plan, tiers, écritures.
//!
//! Aucune règle ici : le serveur décide (droits, équilibre, période ouverte, immuabilité). Montants en centimes (R-CG5), jamais
//! de flottant. **Aucun nom d'élève ni de famille** (R-CG21) : un tiers « famille » se désigne par son numéro (`C000123`).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Corps de `POST /comptabilite/entite` (`comptabilite.parametrer`) : crée l'entité de l'établissement, son plan ANC 2018-06,
/// ses journaux et ses schémas livrés.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerEntiteBody {
    pub raison_sociale: String,
    #[serde(default)]
    pub siren: Option<String>,
    /// `prive_sous_contrat` (défaut), `prive_hors_contrat`, `public_eple` ou `autre`.
    #[serde(default)]
    pub regime: Option<String>,
    /// Seuil de double validation d'une opération diverse (centimes) ; absent : aucun seuil.
    #[serde(default)]
    pub seuil_double_validation_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntiteDto {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siren: Option<String>,
    pub regime: String,
    pub tva_regime: String,
    pub seuil_double_validation_centimes: Option<i64>,
    pub nb_comptes: i64,
    pub nb_journaux: i64,
    pub nb_schemas: i64,
}

/// Corps de `POST /comptabilite/exercices` (`comptabilite.parametrer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuvrirExerciceBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodeDto {
    pub id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    /// `ouverte` ou `close`.
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExerciceDto {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `ouvert`, `en_cloture` ou `clos`.
    pub etat: String,
    pub periodes: Vec<PeriodeDto>,
}

/// Corps de `POST /comptabilite/comptes` : un **sous-compte** d'un compte du plan livré (D-048).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterCompteBody {
    pub numero: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteDto {
    pub id: Uuid,
    pub numero: String,
    pub libelle: String,
    pub classe: i16,
    /// `general` ou `tiers_collectif`.
    pub nature: String,
    pub parent_numero: Option<String>,
    pub actif: bool,
    pub sensible: bool,
}

/// Corps de `POST /comptabilite/tiers` (`comptabilite.parametrer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerTiersBody {
    /// `famille`, `fournisseur`, `client`, `personnel`, `financeur` ou `autre`.
    pub type_tiers: String,
    /// Compte payeur du socle 24 : exigé pour une famille, refusé sinon.
    #[serde(default)]
    pub fin_compte_id: Option<Uuid>,
    /// Compte collectif ; par défaut 411 (famille, client), 401 (fournisseur), 421 (personnel), 441 (financeur), 467 (autre).
    #[serde(default)]
    pub compte_collectif_numero: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiersDto {
    pub id: Uuid,
    pub numero: String,
    pub type_tiers: String,
    pub compte_collectif_numero: String,
}

/// Une imputation d'un fait : un montant, son rôle dans le schéma, et si le schéma le demande le compte et le tiers.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImputationFait {
    /// Rôle du montant dans le schéma : `ttc`, `produit`, `reduction`, `tva`, `montant`…
    pub role: String,
    pub montant_centimes: i64,
    /// Compte demandé par une ligne de source `fait` (produit d'un article, catégorie d'achat).
    #[serde(default)]
    pub compte_numero: Option<String>,
    /// Tiers de la ligne, si le schéma l'exige (source `tiers`).
    #[serde(default)]
    pub tiers_id: Option<Uuid>,
}

/// Un fait comptabilisable (R-CG1) : l'écriture naît du fait par le schéma de son type, en brouillard, de façon idempotente par
/// (type, identifiant, version).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaitComptable {
    pub type_fait: String,
    pub fait_id: Uuid,
    pub version: i32,
    pub date_fait: NaiveDate,
    #[serde(default)]
    pub date_piece: Option<NaiveDate>,
    #[serde(default)]
    pub piece_ref: Option<String>,
    pub libelle: String,
    /// Code de journal imposé (sinon le premier journal du type du schéma).
    #[serde(default)]
    pub journal_code: Option<String>,
    #[serde(default)]
    pub parallele: bool,
    pub imputations: Vec<ImputationFait>,
}

/// Ligne d'une opération diverse (`POST /comptabilite/operations-diverses`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneOdBody {
    pub compte_numero: String,
    /// Section de l'axe « activité » pour une ligne de charge ou de produit (classes 6 et 7) : répartition entière sur cette section.
    #[serde(default)]
    pub section_activite_id: Option<Uuid>,
    #[serde(default)]
    pub tiers_id: Option<Uuid>,
    #[serde(default)]
    pub libelle: Option<String>,
    #[serde(default)]
    pub debit_centimes: i64,
    #[serde(default)]
    pub credit_centimes: i64,
    #[serde(default)]
    pub echeance: Option<NaiveDate>,
}

/// Corps de `POST /comptabilite/operations-diverses` (`comptabilite.saisir`) : crée un brouillard, jamais une écriture validée.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirOdBody {
    /// Journal de saisie ; `OD` par défaut.
    #[serde(default)]
    pub journal_code: Option<String>,
    pub date_ecriture: NaiveDate,
    #[serde(default)]
    pub date_piece: Option<NaiveDate>,
    /// Pièce obligatoire (R-CG13) sauf dans le journal des à-nouveaux.
    #[serde(default)]
    pub piece_ref: Option<String>,
    pub libelle: String,
    pub lignes: Vec<LigneOdBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneEcritureDto {
    pub id: Uuid,
    pub ordre: i16,
    pub compte_numero: String,
    pub compte_libelle: String,
    pub tiers_numero: Option<String>,
    pub libelle: Option<String>,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcritureDto {
    pub id: Uuid,
    pub journal_code: String,
    /// `brouillard` ou `validee`.
    pub etat: String,
    pub numero: Option<i64>,
    pub date_ecriture: NaiveDate,
    pub date_piece: Option<NaiveDate>,
    pub piece_ref: Option<String>,
    pub libelle: String,
    pub origine_type: Option<String>,
    pub saisie_manuelle: bool,
    pub contrepasse_ecriture_id: Option<Uuid>,
    pub total_centimes: i64,
    pub empreinte: Option<String>,
    pub valide_le: Option<DateTime<Utc>>,
    pub lignes: Vec<LigneEcritureDto>,
}

/// Corps de `POST /comptabilite/ecritures/valider` (`comptabilite.valider`) : tout ou rien.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValiderBody {
    pub ecriture_ids: Vec<Uuid>,
}

/// Corps de `POST /comptabilite/ecritures/{id}/contrepasser` (`comptabilite.valider`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContrepasserBody {
    pub motif: String,
    /// Date de la contrepassation ; absente : le jour (Europe/Paris), ou la première période ouverte (R-CG8).
    #[serde(default)]
    pub date: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceLigneDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomalieDto {
    /// `trou_numerotation`, `empreinte_invalide`, `chainage_rompu`, `desequilibre`.
    pub code: String,
    pub journal_code: String,
    pub numero: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegriteDto {
    pub exercice_id: Uuid,
    pub ecritures_controlees: i64,
    pub anomalies: Vec<AnomalieDto>,
}

/// Corps de `POST /comptabilite/faits/finances` (`comptabilite.saisir`) : comptabilise, en brouillard, les faits des socles 24 et 25
/// de la période (factures et avoirs émis, règlements, rejets de prélèvement) qui n'ont pas encore d'écriture. Rejouable sans effet.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComptabiliserFinancesBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
}

/// Un fait que le moteur n'a pas pu comptabiliser : il reste à traiter, rien n'est écrit pour lui.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaitRefuseDto {
    pub type_fait: String,
    /// Numéro de la pièce (facture, avoir ou facture réglée) ; jamais un nom.
    pub piece: String,
    pub motif: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportFaitsDto {
    pub factures: i64,
    pub avoirs: i64,
    pub encaissements: i64,
    pub rejets: i64,
    /// Pertes sur créances (654) passées par ce rattrapage.
    #[serde(default)]
    pub pertes: i64,
    pub refuses: Vec<FaitRefuseDto>,
}

/// Fichier des écritures comptables d'un exercice (FEC, article A47 A-1 du LPF), produit à la demande (`comptabilite.exporter`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FecDto {
    /// `SirenFECAAAAMMJJ` (date de fin d'exercice), extension `.txt`.
    pub nom_fichier: String,
    /// Exercice non clos : fichier provisoire.
    pub provisoire: bool,
    pub nb_ecritures: i64,
    pub nb_lignes: i64,
    /// Anomalies relevées par le validateur de format (vide : aucune). Le fichier est remis tel quel, anomalies comprises.
    pub controles: Vec<String>,
    /// Contenu : en-tête puis une ligne par ligne d'écriture, champs séparés par une tabulation, UTF-8.
    pub contenu: String,
}

/// Un export FEC conservé (CG8b) : numéro continu par exercice, contenu et empreinte figés. Sans le contenu (liste).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FecExportDto {
    pub id: Uuid,
    pub exercice_id: Uuid,
    /// Numéro continu par exercice, à partir de 1.
    pub numero: i32,
    pub nom_fichier: String,
    pub provisoire: bool,
    pub nb_ecritures: i64,
    pub nb_lignes: i64,
    pub nb_anomalies: i32,
    /// SHA-256 du contenu, en hexadécimal.
    pub empreinte: String,
    pub produit_le: DateTime<Utc>,
    pub annule_le: Option<DateTime<Utc>>,
    pub annule_motif: Option<String>,
}

/// Un export FEC conservé, relu à l'identique (CG8b) : le contenu est celui de la production, vérifié contre son empreinte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FecTelechargementDto {
    pub export: FecExportDto,
    pub contenu: String,
}

/// Annulation d'un export FEC conservé (motif obligatoire).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerFecBody {
    pub motif: String,
}

/// Un contrôle de pré-clôture d'un exercice (CG13a).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleClotureDto {
    pub code: String,
    pub libelle: String,
    pub ok: bool,
    pub detail: Option<String>,
}

/// Pré-clôture d'un exercice : contrôles et résultat provisoire (CG13a). `pret` : tous les contrôles sont verts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreclotureDto {
    pub exercice_id: Uuid,
    pub controles: Vec<ControleClotureDto>,
    /// Excédent (positif) ou déficit (négatif) : produits moins charges, en centimes.
    pub resultat_centimes: i64,
    pub pret: bool,
}

/// Clôture définitive d'un exercice et à-nouveaux de l'exercice suivant (CG13a).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClotureExerciceDto {
    pub exercice_id: Uuid,
    pub prochain_exercice_id: Uuid,
    /// Écriture d'à-nouveaux validée (absente si l'exercice ne porte aucune écriture).
    pub ecriture_a_nouveaux_id: Option<Uuid>,
    pub nb_lignes: i64,
    pub resultat_centimes: i64,
}

/// Une ligne des comptes annuels (CG13b) : un poste du bilan ou du compte de résultat, avec sa colonne N-1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatAnnuelLigneDto {
    /// `bilan_actif`, `bilan_passif` ou `resultat`.
    pub etat_type: String,
    pub code: String,
    pub libelle: String,
    pub ordre: i16,
    pub montant_centimes: i64,
    /// Repris tel quel de l'état figé de l'exercice précédent, s'il existe.
    pub montant_n1_centimes: Option<i64>,
}

/// Comptes annuels d'un exercice (CG13b) : version de travail ou état figé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatAnnuelDto {
    pub id: Uuid,
    pub exercice_id: Uuid,
    pub version: i32,
    /// `brouillon` ou `fige`.
    pub etat: String,
    pub total_actif_centimes: i64,
    pub total_passif_centimes: i64,
    /// Excédent (positif) ou déficit (négatif).
    pub resultat_centimes: i64,
    pub lignes: Vec<EtatAnnuelLigneDto>,
}

/// Poids d'une section dans une clé de répartition (CG11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClePartBody {
    pub section_id: Uuid,
    pub poids: i64,
}

/// Corps de `PUT /comptabilite/analytique/cles` (`comptabilite.parametrer`) : définit ou remplace une clé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirCleBody {
    pub code: String,
    pub libelle: String,
    /// `surface`, `effectifs` ou `manuelle`.
    pub mode: String,
    pub parts: Vec<ClePartBody>,
}

/// Une clé de répartition et ses poids (CG11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleRepartitionDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub mode: String,
    pub parts: Vec<ClePartDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClePartDto {
    pub section_id: Uuid,
    pub section_code: String,
    pub poids: i64,
}

/// Corps de `POST /comptabilite/analytique/lignes/{id}/cle` (`comptabilite.saisir`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppliquerCleBody {
    pub cle_code: String,
}

/// Corps de `PUT /comptabilite/exercices/{id}/unites` (`comptabilite.parametrer`) : quantité d'une unité d'œuvre d'une section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirUniteBody {
    pub section_id: Uuid,
    /// `repas`, `nuitee`, `eleve` ou `jour`.
    pub code: String,
    pub quantite: i64,
}

/// Coût de revient d'une unité d'œuvre d'une section : charges validées de la section divisées par la quantité.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoutUniteDto {
    pub unite: String,
    pub quantite: i64,
    pub cout_unitaire_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheseSectionDto {
    pub section_code: String,
    pub section_libelle: String,
    pub charges_centimes: i64,
    pub produits_centimes: i64,
    /// Produits moins charges.
    pub resultat_centimes: i64,
    pub couts: Vec<CoutUniteDto>,
}

/// Synthèse d'un axe : réalisé, unités d'œuvre et coûts de revient par section (CG11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntheseDto {
    pub axe_code: String,
    pub sections: Vec<SyntheseSectionDto>,
    pub charges_non_reparties_centimes: i64,
    pub produits_non_repartis_centimes: i64,
}

/// Une ligne du journal des actes comptables (CGA-353).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActeComptableDto {
    pub le: DateTime<Utc>,
    /// Nom de l'auteur, « automatique » pour un passage de fond, vide si le compte n'existe plus.
    pub acteur: String,
    pub action: String,
    pub detail: Option<String>,
}

/// Un sceau d'inaltérabilité posé sur un exercice (CG16a).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceauDto {
    pub id: Uuid,
    pub exercice_id: Uuid,
    pub numero: i32,
    pub nb_ecritures: i64,
    pub nb_journaux: i32,
    pub empreinte: String,
    pub signature: String,
    pub scelle_le: DateTime<Utc>,
}

/// Résultat du contrôle d'un sceau (CG16a) : conforme, ou la liste des anomalies relevées.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceauControleDto {
    pub sceau_id: Uuid,
    pub numero: i32,
    pub scelle_le: DateTime<Utc>,
    pub conforme: bool,
    pub anomalies: Vec<String>,
}

/// Ligne de la balance d'ouverture reprise à la bascule (CG18). Le tiers se désigne par son numéro, jamais par un nom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneRepriseBody {
    pub compte_numero: String,
    pub tiers_numero: Option<String>,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

/// Corps de `POST /comptabilite/exercices/{id}/reprise` (`comptabilite.parametrer`) : balance d'ouverture et totaux déclarés de la
/// balance de clôture officielle (l'écart doit être nul).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReprendreBalanceBody {
    pub reference: String,
    pub total_debit_centimes: i64,
    pub total_credit_centimes: i64,
    pub lignes: Vec<LigneRepriseBody>,
}

/// Résultat d'une reprise : l'écriture d'à-nouveaux validée (CG18).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepriseDto {
    pub ecriture_id: Uuid,
    pub nb_lignes: i64,
    pub total_centimes: i64,
}

/// Une ligne d'une écriture de l'archive d'exercice (CG16b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveLigneDto {
    pub ordre: i16,
    pub compte_numero: String,
    pub tiers_numero: Option<String>,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

/// Une écriture validée de l'archive, avec son empreinte chaînée (CG16b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveEcritureDto {
    pub journal_code: String,
    pub numero: i64,
    pub date_ecriture: NaiveDate,
    pub date_piece: Option<NaiveDate>,
    pub piece_ref: Option<String>,
    pub libelle: String,
    pub empreinte: String,
    pub empreinte_precedente: Option<String>,
    pub lignes: Vec<ArchiveLigneDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveTeteDto {
    pub journal_code: String,
    pub dernier_numero: i64,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveSceauDto {
    pub numero: i32,
    pub nb_ecritures: i64,
    pub empreinte: String,
    pub signature: String,
    pub tetes: Vec<ArchiveTeteDto>,
}

/// Archive d'un exercice (CG16b) : écritures validées, empreintes et sceaux, vérifiable hors ligne avec l'outil `ent-verif`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveExerciceDto {
    pub version: u32,
    pub etablissement_id: Uuid,
    pub exercice_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub ecritures: Vec<ArchiveEcritureDto>,
    pub sceaux: Vec<ArchiveSceauDto>,
}

/// Une section d'un axe analytique (une activité, un séjour, un pôle, un site).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub actif: bool,
    /// Section née d'un autre socle (un séjour du socle 42), sinon absente.
    pub source_type: Option<String>,
}

/// Un axe analytique fixe et ses sections (D-048 : activité, séjour, pôle ou discipline, site).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxeDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub sections: Vec<SectionDto>,
}

/// Corps de `POST /comptabilite/analytique/sections` (`comptabilite.parametrer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerSectionBody {
    pub axe_code: String,
    pub code: String,
    pub libelle: String,
}

/// Part d'une ligne d'écriture sur une section.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartAnalytiqueBody {
    pub section_id: Uuid,
    pub montant_centimes: i64,
}

/// Corps de `PUT /comptabilite/analytique/lignes/{id}` (`comptabilite.saisir`) : remplace la répartition de la ligne sur l'axe des
/// sections citées. Le total des parts égale le montant de la ligne ; écriture en brouillard seulement.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepartirLigneBody {
    pub parts: Vec<PartAnalytiqueBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealiseSectionDto {
    pub section_code: String,
    pub section_libelle: String,
    /// Charges (classe 6) nettes, en centimes.
    pub charges_centimes: i64,
    /// Produits (classe 7) nets, en centimes.
    pub produits_centimes: i64,
}

/// Réalisé d'un exercice par section d'un axe, sur les écritures **validées** (`comptabilite::realise`, §7.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealiseDto {
    pub axe_code: String,
    pub sections: Vec<RealiseSectionDto>,
    /// Charges et produits des écritures validées qui n'ont pas de section sur cet axe.
    pub charges_non_reparties_centimes: i64,
    pub produits_non_repartis_centimes: i64,
}

// ── Budget (lot CG2, §10) ───────────────────────────────────────────────────────────────────────────────────────

/// Corps de `POST /comptabilite/budgets` (`budget.preparer`) : crée la première version d'un exercice, ou une **décision modificative**
/// (nouvelle version copiée de la dernière version votée) quand l'exercice a déjà un budget voté.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerBudgetBody {
    pub exercice_id: Uuid,
    pub libelle: String,
    /// Première version seulement : copier le réalisé de l'exercice précédent (comptes de charge et de produit) comme point de départ.
    #[serde(default)]
    pub partir_du_realise_precedent: bool,
}

/// Corps de `PUT /comptabilite/budgets/{id}/lignes` (`budget.preparer`) : fixe le montant d'un compte (0 retire la ligne).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneBudgetBody {
    pub compte_numero: String,
    pub montant_centimes: i64,
    #[serde(default)]
    pub commentaire: Option<String>,
}

/// Corps de `POST /comptabilite/budgets/{id}/proposition` (`budget.preparer`) : d'où tirer les montants proposés.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PropositionBudgetBody {
    /// Simulation de tarifs (socle 24) dont le produit prévu alimente les comptes de produit.
    #[serde(default)]
    pub simulation_id: Option<Uuid>,
    /// Mois de référence de la masse salariale de base (socle 49).
    #[serde(default)]
    pub masse_mois: Option<NaiveDate>,
    /// Nombre de mensualités (12 par défaut, 13 avec un treizième mois).
    #[serde(default)]
    pub mensualites: Option<i16>,
    /// Charges patronales, en pour cent de la masse salariale (42 par défaut).
    #[serde(default)]
    pub charges_patronales_pour_cent: Option<i16>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LigneProposeeDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    /// Montant aujourd'hui inscrit au brouillon (0 : pas de ligne).
    pub actuel_centimes: i64,
    pub propose_centimes: i64,
    pub origine: String,
}

/// Une proposition : rien n'est écrit tant que les lignes ne sont pas renvoyées par `lignes-en-lot`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PropositionBudgetDto {
    pub lignes: Vec<LigneProposeeDto>,
    pub avertissements: Vec<String>,
}

/// Corps de `POST /comptabilite/budgets/{id}/lignes-en-lot` : les lignes vérifiées, toutes écrites ou aucune.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LignesBudgetLotBody {
    pub lignes: Vec<LigneBudgetBody>,
}

/// Corps de `POST /comptabilite/enveloppes/repartition` (`budget.preparer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepartitionCreditsBody {
    pub exercice_id: Uuid,
    pub total_centimes: i64,
    /// Part fixe donnée à chaque discipline avant la répartition du reste.
    #[serde(default)]
    pub socle_centimes: i64,
    /// `heures` (heures d'enseignement) ou `eleves` (élèves inscrits à la matière).
    pub base: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreditDisciplineDto {
    pub libelle: String,
    /// Heures hebdomadaires en centièmes, ou nombre d'élèves, selon la base.
    pub poids: i64,
    pub montant_centimes: i64,
    /// Une enveloppe de ce nom existe déjà pour l'exercice.
    pub deja_creee: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepartitionCreditsDto {
    pub base: String,
    pub lignes: Vec<CreditDisciplineDto>,
    pub avertissements: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreditSaisiBody {
    pub libelle: String,
    pub montant_centimes: i64,
}

/// Corps de `POST /comptabilite/enveloppes/repartition/creer` : les montants vérifiés, une enveloppe par discipline.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerCreditsBody {
    pub exercice_id: Uuid,
    pub lignes: Vec<CreditSaisiBody>,
}

/// Corps de `POST /comptabilite/budgets/{id}/voter` (`budget.voter`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoterBudgetBody {
    pub date_vote: NaiveDate,
    /// Instance qui a voté (conseil d'administration de l'OGEC, de l'EPLE…).
    pub instance: String,
    /// Référence de la délibération (socle 46), facultative.
    #[serde(default)]
    pub deliberation_ref: Option<String>,
}

/// Une version de budget, sans ses lignes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetDto {
    pub id: Uuid,
    pub exercice_id: Uuid,
    pub version: i32,
    /// `initial` ou `rectificatif`.
    pub nature: String,
    /// `brouillon`, `propose` ou `vote`.
    pub etat: String,
    pub libelle: String,
    pub date_vote: Option<NaiveDate>,
    pub instance: Option<String>,
    pub deliberation_ref: Option<String>,
    pub total_charges_centimes: i64,
    pub total_produits_centimes: i64,
}

/// Ligne d'un budget : un compte de charge ou de produit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneBudgetDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    pub classe: i16,
    pub montant_centimes: i64,
    pub commentaire: Option<String>,
}

/// Une version et ses lignes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetDetailDto {
    pub budget: BudgetDto,
    pub lignes: Vec<LigneBudgetDto>,
}

/// Suivi d'un compte : budget voté, réalisé sur les écritures **validées**, disponible, taux et alerte (80 % puis 100 %).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviBudgetLigneDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    pub classe: i16,
    pub vote_centimes: i64,
    pub realise_centimes: i64,
    /// Voté − réalisé (négatif : dépassement).
    pub disponible_centimes: i64,
    /// Réalisé / voté en pour cent entier ; `None` sans montant voté.
    pub taux_pour_cent: Option<i64>,
    /// `ok`, `alerte_80` (au moins 80 %), `depasse` (au moins 100 %) ou `hors_budget` (réalisé sans ligne votée).
    pub niveau: String,
}

/// Suivi d'un exercice sur son budget courant (dernière version votée).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiviBudgetDto {
    pub budget: Option<BudgetDto>,
    pub lignes: Vec<SuiviBudgetLigneDto>,
    pub vote_charges_centimes: i64,
    pub realise_charges_centimes: i64,
    pub vote_produits_centimes: i64,
    pub realise_produits_centimes: i64,
}

// ── Trésorerie (lot CG7b, §11) ──────────────────────────────────────────────────────────────────────────────────

/// Corps de `POST /comptabilite/tresorerie/comptes` (`tresorerie.gerer`). L'IBAN n'est jamais conservé en clair : seule sa forme masquée et
/// une empreinte (comparaison) le sont.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerCompteBancaireBody {
    pub libelle: String,
    /// Compte comptable `512…` de la même entité.
    pub compte_numero: String,
    pub iban: String,
    #[serde(default)]
    pub bic: Option<String>,
    /// Point de départ du rapprochement : solde de la banque (et de la comptabilité) au début de ce jour.
    pub date_depart: NaiveDate,
    pub solde_depart_centimes: i64,
}

/// Un compte bancaire de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteBancaireDto {
    pub id: Uuid,
    pub libelle: String,
    pub compte_numero: String,
    pub iban_masque: String,
    pub bic: Option<String>,
    pub date_depart: NaiveDate,
    pub solde_depart_centimes: i64,
    pub actif: bool,
    /// Solde du compte 512 dans les écritures validées (depuis le point de départ).
    pub solde_comptable_centimes: i64,
    pub nb_a_rapprocher: i64,
}

/// Corps de `POST /comptabilite/tresorerie/comptes/{id}/releves` : le **contenu** du fichier (CAMT.053, OFX ou CSV `;`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImporterReleveBody {
    /// `camt053`, `ofx` ou `csv`.
    pub format: String,
    pub contenu: String,
}

/// Résultat d'un import de relevé (idempotent : le même fichier réimporté renvoie le relevé existant).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleveDto {
    pub id: Uuid,
    pub format: String,
    pub date_debut: NaiveDate,
    pub date_fin: NaiveDate,
    pub solde_initial_centimes: i64,
    pub solde_final_centimes: i64,
    pub nb_mouvements: i32,
    pub nb_nouveaux: i32,
    pub nb_avant_depart: i32,
    pub deja_importe: bool,
}

/// Un mouvement du relevé : positif = encaissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouvementBancaireDto {
    pub id: Uuid,
    pub date_operation: NaiveDate,
    pub date_valeur: Option<NaiveDate>,
    pub montant_centimes: i64,
    pub libelle: String,
    pub reference: Option<String>,
    pub contrepartie: Option<String>,
    /// `a_rapprocher`, `rapproche` ou `ignore`.
    pub etat: String,
    pub motif_ignore: Option<String>,
}

/// Corps de `POST …/mouvements/{id}/rapprocher` : les lignes d'écriture du compte 512 qui correspondent (leur somme = le montant).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RapprocherBody {
    pub ligne_ids: Vec<Uuid>,
}

/// Corps portant un motif (ignorer un mouvement, défaire un rapprochement, annuler une opération de caisse…).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotifTresorerieBody {
    pub motif: String,
}

/// Une ligne d'écriture du compte bancaire, candidate (avec son score, 0 à 100) ou en attente de pointage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneBanqueDto {
    pub ligne_id: Uuid,
    pub ecriture_id: Uuid,
    pub date_ecriture: NaiveDate,
    pub piece_ref: Option<String>,
    pub libelle: String,
    /// Débit − crédit : positif = encaissement.
    pub montant_centimes: i64,
    pub score: i16,
}

/// Bilan d'un passage de rapprochement automatique.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapprochementAutoDto {
    pub rapproches: i32,
    /// Plusieurs candidats aussi bons : à trancher à la main.
    pub ambigus: i32,
    pub sans_candidat: i32,
    /// Part des mouvements examinés rapprochés automatiquement, en pour cent entier.
    pub taux_pour_cent: i32,
}

/// Corps de `POST …/etats` : prépare l'état du mois (`YYYY-MM-01`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerEtatBody {
    pub mois: NaiveDate,
}

/// État de rapprochement mensuel : soldes, éléments en attente de part et d'autre et écart inexpliqué (à zéro pour être signé).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatRapprochementDto {
    pub id: Uuid,
    pub compte_bancaire_id: Uuid,
    pub mois: NaiveDate,
    pub solde_releve_centimes: i64,
    pub solde_comptable_centimes: i64,
    pub mouvements_en_attente_centimes: i64,
    pub nb_mouvements_en_attente: i32,
    pub ecritures_en_attente_centimes: i64,
    pub nb_ecritures_en_attente: i32,
    pub ecart_inexplique_centimes: i64,
    /// `prepare` ou `signe`.
    pub etat: String,
    pub prepare_par: Uuid,
    pub signe_par: Option<Uuid>,
    pub empreinte: String,
}

/// Corps de `POST /comptabilite/tresorerie/caisses` (`tresorerie.gerer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerCaisseBody {
    pub libelle: String,
    /// Compte comptable `53…`.
    pub compte_numero: String,
    pub plafond_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaisseDto {
    pub id: Uuid,
    pub libelle: String,
    pub compte_numero: String,
    pub plafond_centimes: i64,
    pub solde_theorique_centimes: i64,
    pub au_dessus_du_plafond: bool,
    pub actif: bool,
}

/// Corps de `POST …/caisses/{id}/operations`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationCaisseBody {
    pub date_operation: NaiveDate,
    /// `entree` ou `sortie`.
    pub sens: String,
    pub montant_centimes: i64,
    pub libelle: String,
    #[serde(default)]
    pub piece_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationCaisseDto {
    pub id: Uuid,
    pub date_operation: NaiveDate,
    pub sens: String,
    pub montant_centimes: i64,
    pub libelle: String,
    pub piece_ref: Option<String>,
    pub annulee: bool,
    pub motif_annulation: Option<String>,
}

/// Corps de `POST …/caisses/{id}/comptages` : le montant réellement compté.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComptageCaisseBody {
    pub date_comptage: NaiveDate,
    pub solde_compte_centimes: i64,
    /// Obligatoire quand le compté diffère du théorique.
    #[serde(default)]
    pub motif_ecart: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComptageCaisseDto {
    pub id: Uuid,
    pub date_comptage: NaiveDate,
    pub solde_theorique_centimes: i64,
    pub solde_compte_centimes: i64,
    pub ecart_centimes: i64,
    pub motif_ecart: Option<String>,
    pub fait_par: Uuid,
    pub verifie_par: Option<Uuid>,
}

/// Corps de `POST /comptabilite/tresorerie/previsions` : une entrée ou sortie attendue que la comptabilité ne connaît pas encore.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrevisionBody {
    pub date_prevue: NaiveDate,
    /// Positif : encaissement attendu ; négatif : décaissement attendu.
    pub montant_centimes: i64,
    /// `paie`, `subvention`, `impot`, `emprunt` ou `autre`.
    pub nature: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrevisionDto {
    pub id: Uuid,
    pub date_prevue: NaiveDate,
    pub montant_centimes: i64,
    pub nature: String,
    pub libelle: String,
}

/// Une semaine du prévisionnel de trésorerie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemainePrevisionDto {
    pub debut: NaiveDate,
    /// Échéances clients non lettrées (la première semaine reprend ce qui est en retard).
    pub encaissements_clients_centimes: i64,
    /// Échéances fournisseurs non lettrées (négatif).
    pub decaissements_fournisseurs_centimes: i64,
    /// Prévisions saisies à la main.
    pub manuel_centimes: i64,
    pub solde_fin_centimes: i64,
}

/// Prévisionnel de trésorerie sur N semaines à partir du solde comptable des comptes bancaires actifs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrevisionnelDto {
    pub solde_depart_centimes: i64,
    pub semaines: Vec<SemainePrevisionDto>,
    /// Première semaine dont le solde de fin est négatif : alerte de trésorerie.
    pub premiere_semaine_negative: Option<NaiveDate>,
}

// ───────────────────────── Lot CG9b : lettrage, balance du cabinet, dossier de révision ─────────────────────────

/// Corps de `POST /comptabilite/lettrage` (`comptabilite.saisir`) : réunit des lignes validées d'un même compte et d'un même tiers
/// dont le total débit égale le total crédit.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LettrerBody {
    pub ligne_ids: Vec<Uuid>,
}

/// Corps de `POST /comptabilite/lettrage/{id}/delettrer` (`comptabilite.valider`) : le motif est obligatoire.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DelettrerBody {
    pub motif: String,
}

/// Corps de `POST /comptabilite/lettrage/automatique` (`comptabilite.saisir`). Sans `appliquer`, le serveur ne fait que proposer.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LettrageAutoBody {
    #[serde(default)]
    pub compte_numero: Option<String>,
    #[serde(default)]
    pub appliquer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneLettrableDto {
    pub ligne_id: Uuid,
    pub ecriture_id: Uuid,
    pub ecriture_numero: Option<i64>,
    pub journal_code: String,
    pub date_ecriture: NaiveDate,
    pub piece_ref: Option<String>,
    pub libelle: Option<String>,
    pub compte_numero: String,
    /// Numéro du tiers (`C000123`), jamais un nom (R-CG21) ; le nom d'un tiers famille n'est donné qu'avec `facturation.lire`.
    pub tiers_numero: Option<String>,
    pub tiers_nom: Option<String>,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
    pub echeance: Option<NaiveDate>,
    pub lettrage_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LettrageDto {
    pub id: Uuid,
    pub code: String,
    pub compte_numero: String,
    pub tiers_numero: Option<String>,
    /// `manuel` ou `automatique`.
    pub mode: String,
    /// `piece` ou `montant` (lettrage automatique seulement).
    pub regle: Option<String>,
    pub nb_lignes: i32,
    pub montant_centimes: i64,
    pub lettre_le: DateTime<Utc>,
    pub delettre_le: Option<DateTime<Utc>>,
    pub delettre_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionLettrageDto {
    pub compte_numero: String,
    pub tiers_numero: Option<String>,
    pub regle: String,
    pub ligne_ids: Vec<Uuid>,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportLettrageAutoDto {
    pub appliquee: bool,
    pub propositions: Vec<PropositionLettrageDto>,
    /// Lots créés (vide tant que `appliquer` est faux).
    pub lettrages: Vec<LettrageDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneBalanceCabinetBody {
    pub compte_numero: String,
    #[serde(default)]
    pub libelle: Option<String>,
    #[serde(default)]
    pub debit_centimes: i64,
    #[serde(default)]
    pub credit_centimes: i64,
}

/// Corps de `POST /comptabilite/rapprochement-cabinet` (`comptabilite.valider`) : soit `lignes`, soit `csv` (`compte;libellé;débit;crédit`,
/// séparateur `;` ou tabulation, virgule décimale, en-tête facultatif).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImporterBalanceCabinetBody {
    pub exercice_id: Uuid,
    pub date_balance: NaiveDate,
    pub source: String,
    #[serde(default)]
    pub csv: Option<String>,
    #[serde(default)]
    pub lignes: Vec<LigneBalanceCabinetBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceCabinetDto {
    pub id: Uuid,
    pub exercice_id: Uuid,
    pub date_balance: NaiveDate,
    pub source: String,
    pub nb_comptes: i32,
    pub importee_le: DateTime<Utc>,
    pub annulee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcartCabinetDto {
    pub compte_numero: String,
    pub libelle: Option<String>,
    /// Solde débiteur positif, créditeur négatif.
    pub cabinet_solde_centimes: i64,
    pub scolia_solde_centimes: i64,
    pub ecart_centimes: i64,
    /// `concordant`, `ecart`, `absent_scolia` ou `absent_cabinet`.
    pub statut: String,
    pub justification: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapprochementCabinetDto {
    pub balance: BalanceCabinetDto,
    pub comptes: Vec<EcartCabinetDto>,
    pub nb_ecarts: i64,
    pub nb_ecarts_non_justifies: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JustifierEcartBody {
    pub compte_numero: String,
    pub justification: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnulerBalanceCabinetBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionCompteDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    pub nb_lignes: i64,
    pub solde_centimes: i64,
    /// Lignes dont l'écriture n'a pas de pièce (justificatif manquant).
    pub nb_lignes_sans_piece: i64,
    /// Lignes non lettrées (comptes de tiers et comptes de classe 4 seulement).
    pub nb_lignes_non_lettrees: i64,
    /// `a_revoir`, `prepare` ou `revu`.
    pub statut: String,
    pub commentaire: Option<String>,
    pub prepare_le: Option<DateTime<Utc>>,
    pub revu_le: Option<DateTime<Utc>>,
    /// Écart avec la dernière balance du cabinet non annulée, s'il y en a une.
    pub ecart_cabinet_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierRevisionDto {
    pub exercice_id: Uuid,
    pub nb_comptes: i64,
    pub nb_revus: i64,
    pub comptes: Vec<RevisionCompteDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerRevisionBody {
    pub exercice_id: Uuid,
    pub compte_numero: String,
    #[serde(default)]
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisaRevisionBody {
    pub exercice_id: Uuid,
    pub compte_numero: String,
}

// ── États de contrôle (lot CG9, §21.7 : CGA-236 et CGA-237) ─────────────────────────────────────────────────────

/// Une ligne du grand livre d'un compte (écritures **validées** seulement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrandLivreLigneDto {
    pub date_ecriture: NaiveDate,
    pub journal_code: String,
    pub numero: Option<i64>,
    pub piece_ref: Option<String>,
    pub libelle: String,
    /// Numéro du tiers (`C000123`), jamais un nom (R-CG21).
    pub tiers_numero: Option<String>,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
    /// Solde progressif après la ligne (débit − crédit), report de début de période compris.
    pub solde_centimes: i64,
}

/// Grand livre d'un compte sur une période.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrandLivreDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    /// Solde (débit − crédit) des écritures validées antérieures au début de la période.
    pub report_centimes: i64,
    pub lignes: Vec<GrandLivreLigneDto>,
    pub total_debit_centimes: i64,
    pub total_credit_centimes: i64,
    pub solde_centimes: i64,
}

/// Récapitulatif d'un journal sur une période.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalRecapDto {
    pub journal_code: String,
    pub journal_libelle: String,
    pub nb_ecritures: i64,
    pub premier_numero: Option<i64>,
    pub dernier_numero: Option<i64>,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

/// Une ligne de la balance détaillée, à une date.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceDetailLigneDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
    pub solde_debiteur_centimes: i64,
    pub solde_crediteur_centimes: i64,
}

/// Balance à la date `au` (toute l'ouverture de l'exercice si absente) : totaux et soldes par compte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceDetailleeDto {
    pub au: Option<NaiveDate>,
    pub lignes: Vec<BalanceDetailLigneDto>,
    pub total_debit_centimes: i64,
    pub total_credit_centimes: i64,
}

/// Solde d'un tiers par ancienneté (échéance, à défaut date d'écriture) ; les montants non lettrés les plus anciens sont réglés en premier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceAgeeLigneDto {
    pub tiers_numero: String,
    pub type_tiers: String,
    pub non_echu_centimes: i64,
    pub jusqu_a_30_centimes: i64,
    pub de_31_a_60_centimes: i64,
    pub de_61_a_90_centimes: i64,
    pub plus_de_90_centimes: i64,
    /// Règlements reçus ou versés en avance, au-delà de ce qui était dû.
    pub avance_centimes: i64,
    pub total_centimes: i64,
}

/// Balance âgée : créances (familles, clients, financeurs, personnel) et dettes (fournisseurs), par numéro de tiers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceAgeeDto {
    pub au: NaiveDate,
    pub creances: Vec<BalanceAgeeLigneDto>,
    pub dettes: Vec<BalanceAgeeLigneDto>,
    pub total_creances_centimes: i64,
    pub total_dettes_centimes: i64,
}

// ── Immobilisations, subventions, fonds dédiés (lot CG10, §15) ──────────────────────────────────────────────────

/// Catégories d'immobilisation : le plan livré en fixe les comptes (immobilisation, amortissement).
pub const CATEGORIES_IMMOBILISATION: [&str; 5] = [
    "logiciel",
    "construction",
    "materiel",
    "informatique",
    "mobilier",
];

/// Corps de `POST /comptabilite/immobilisations` (`immobilisations.gerer`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerImmobilisationBody {
    pub libelle: String,
    /// `logiciel`, `construction`, `materiel`, `informatique` ou `mobilier`.
    pub categorie: String,
    pub mise_en_service: NaiveDate,
    /// Coût d'acquisition hors taxe récupérable, en centimes.
    pub cout_centimes: i64,
    /// Durée d'amortissement linéaire en mois (1 à 600) ; absente : bien non amorti (terrain, œuvre).
    #[serde(default)]
    pub duree_mois: Option<i32>,
    /// Section analytique de l'activité qui porte la dotation (sinon « administration »).
    #[serde(default)]
    pub section_id: Option<Uuid>,
    /// Référence de la facture d'achat (pièce).
    #[serde(default)]
    pub facture_ref: Option<String>,
    /// Fiche du bien du socle 44, si elle existe.
    #[serde(default)]
    pub bien_id: Option<Uuid>,
    /// Subvention d'investissement qui a financé le bien.
    #[serde(default)]
    pub subvention_id: Option<Uuid>,
}

/// Corps de `POST /comptabilite/immobilisations/{id}/sortir`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SortirImmobilisationBody {
    pub date_sortie: NaiveDate,
    /// `cession`, `rebut`, `perte` ou `don`.
    pub motif: String,
    /// Prix de cession, pour une cession.
    #[serde(default)]
    pub prix_cession_centimes: Option<i64>,
}

/// Corps de `PUT /comptabilite/immobilisations/{id}` : corrige un bien sans dotation en vigueur.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrigerImmobilisationBody {
    pub cout_centimes: i64,
    pub mise_en_service: NaiveDate,
    /// Vide : bien non amorti.
    #[serde(default)]
    pub duree_mois: Option<i32>,
}

/// Corps de `POST /comptabilite/immobilisations/{id}/dotations/{exercice_id}/annuler`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnulerDotationBody {
    pub motif: String,
}

/// Un bien en valeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImmobilisationDto {
    pub id: Uuid,
    /// `I000001`…
    pub numero: String,
    pub libelle: String,
    pub categorie: String,
    pub compte_immobilisation: String,
    pub compte_amortissement: String,
    pub mise_en_service: NaiveDate,
    pub cout_centimes: i64,
    /// `lineaire` ou `non_amorti`.
    pub mode: String,
    pub duree_mois: Option<i32>,
    pub section_id: Option<Uuid>,
    pub facture_ref: Option<String>,
    pub bien_id: Option<Uuid>,
    pub subvention_id: Option<Uuid>,
    /// Somme des dotations déjà proposées (brouillard ou validées).
    pub amorti_propose_centimes: i64,
    /// Coût moins amortissements proposés.
    pub valeur_nette_centimes: i64,
    pub sortie_le: Option<NaiveDate>,
    pub sortie_motif: Option<String>,
    pub prix_cession_centimes: Option<i64>,
}

/// Une ligne du plan d'amortissement : un exercice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LignePlanAmortissementDto {
    pub exercice_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// Dotation calculée de l'exercice.
    pub dotation_centimes: i64,
    /// Cumul à la fin de l'exercice.
    pub cumul_centimes: i64,
    pub valeur_nette_centimes: i64,
    /// Écriture de dotation déjà proposée pour cet exercice.
    pub ecriture_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanAmortissementDto {
    pub immobilisation: ImmobilisationDto,
    pub lignes: Vec<LignePlanAmortissementDto>,
}

/// Corps de `POST /comptabilite/immobilisations/dotations` : propose en brouillard les dotations d'un exercice.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposerDotationsBody {
    pub exercice_id: Uuid,
}

/// Une écriture proposée par `proposer_dotations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DotationProposeeDto {
    /// Numéro du bien (`I000001`) ou de la subvention (`S000001`).
    pub objet: String,
    /// `dotation` ou `quote_part`.
    pub nature: String,
    pub montant_centimes: i64,
    pub ecriture_id: Uuid,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportDotationsDto {
    pub proposees: Vec<DotationProposeeDto>,
    /// Biens déjà traités pour cet exercice, biens sans dotation à passer.
    pub deja_proposees: i64,
    pub sans_dotation: i64,
}

/// Corps de `POST /comptabilite/subventions`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerSubventionBody {
    pub objet: String,
    /// `fonctionnement` ou `investissement`.
    pub nature: String,
    pub publique: bool,
    pub montant_centimes: i64,
    pub notifiee_le: NaiveDate,
    /// Tiers « financeur » déjà créé.
    #[serde(default)]
    pub financeur_tiers_id: Option<Uuid>,
}

/// Corps de `POST /comptabilite/subventions/{id}/recevoir`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecevoirSubventionBody {
    pub montant_centimes: i64,
    pub date_reception: NaiveDate,
    /// Référence du relevé ou de la pièce (obligatoire pour l'écriture).
    pub piece_ref: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubventionDto {
    pub id: Uuid,
    /// `S000001`…
    pub numero: String,
    pub objet: String,
    pub nature: String,
    pub publique: bool,
    pub montant_centimes: i64,
    pub notifiee_le: NaiveDate,
    pub recue_centimes: i64,
    /// Quote-part déjà virée au résultat (investissement) ou fonds dédiés cumulés (fonctionnement).
    pub reprise_centimes: i64,
}

/// Corps de `PUT /comptabilite/fonds-dedies` : fonds dédiés d'une subvention de fonctionnement à la clôture d'un exercice.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FondsDedieBody {
    pub subvention_id: Uuid,
    pub exercice_id: Uuid,
    /// Montant non utilisé à reporter sur l'exercice suivant.
    pub report_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FondsDedieDto {
    pub subvention_id: Uuid,
    pub subvention_numero: String,
    pub exercice_id: Uuid,
    /// Fonds reportés de l'exercice précédent, repris cette année.
    pub emploi_centimes: i64,
    pub report_centimes: i64,
}

// ---------------------------------------------------------------------------
// Schémas comptables (CG1, consultation) : livrés et versionnés par ScolIA, jamais un schéma libre.
// ---------------------------------------------------------------------------

/// Une ligne d'un schéma : rôle du montant, sens et provenance du compte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaLigneDto {
    pub ordre: i16,
    pub role_montant: String,
    /// `D` (débit) ou `C` (crédit).
    pub sens: String,
    /// `fixe` (compte du schéma), `fait` (compte fourni par le domaine) ou `tiers` (compte collectif du tiers).
    pub source_compte: String,
    pub compte_numero: Option<String>,
    pub compte_libelle: Option<String>,
    pub optionnel: bool,
}

/// Une version d'un schéma comptable : le fait générateur, le journal et les lignes de l'écriture produite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaComptableDto {
    pub id: Uuid,
    pub type_fait: String,
    pub libelle: String,
    pub journal_type: String,
    pub version: i32,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub lignes: Vec<SchemaLigneDto>,
}

// ---------------------------------------------------------------------------
// Régimes des fonctions pendant l'année de doublon (CG8b, CGA-301).
// ---------------------------------------------------------------------------

/// Régime en vigueur d'une fonction : `reel` (ScolIA fait foi), `parallele` (l'outil actuel fait foi, ScolIA suit) ou `hors_scolia`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegimeFonctionDto {
    /// `budget_achats`, `factures_paiements`, `facturation_familles`, `realise_produits` ou `rapprochement_caisse`.
    pub fonction: String,
    pub regime: String,
    /// `true` tant que la direction n'a rien décidé : le régime est la valeur par défaut du doublon.
    pub par_defaut: bool,
    pub motif: Option<String>,
    pub decide_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecideRegimeBody {
    pub fonction: String,
    pub regime: String,
    pub motif: String,
}

// ───────────────────────── Inventaire et arrêté (CG13a) ─────────────────────────

/// Réglages de clôture de l'entité.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglagesCloture {
    /// Une écriture d'inventaire ne se valide pas par son auteur.
    pub inventaire_double_validation: bool,
    /// À la clôture, les rattachements (factures non parvenues, constatés d'avance…) sont extournés au premier jour suivant.
    pub extourne_automatique: bool,
    /// Clôture refusée tant que des livraisons sans facture ne sont pas rattachées.
    pub cloture_exige_inventaire: bool,
    /// Factures, règlements et rejets comptabilisés en brouillard par le passage planifié.
    #[serde(default = "oui")]
    pub comptabilisation_auto: bool,
}

fn oui() -> bool {
    true
}

/// Livraison reçue sans facture à la fin de l'exercice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionFnpDto {
    pub commande_id: Uuid,
    pub commande_numero: String,
    pub fournisseur: String,
    pub compte_numero: String,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneInventaireDto {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub montant_centimes: i64,
    pub ecriture_id: Uuid,
    /// `brouillard` ou `validee`.
    pub etat: String,
    pub extournee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArreteDto {
    pub organe: String,
    pub date_arrete: NaiveDate,
    /// Écritures datées dans l'exercice et créées après l'arrêté.
    pub ecritures_apres: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventaireDto {
    pub exercice_id: Uuid,
    pub propositions_fnp: Vec<PropositionFnpDto>,
    pub lignes: Vec<LigneInventaireDto>,
    pub arrete: Option<ArreteDto>,
    pub reglages: ReglagesCloture,
}

/// Passe une ligne d'inventaire. `commande_id` : reprend la proposition (montant et compte calculés). Sinon `compte_numero`
/// (compte de charge ou de produit) et `montant_centimes`, ou une période de service pour les constatés d'avance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasserInventaireBody {
    pub nature: String,
    #[serde(default)]
    pub commande_id: Option<Uuid>,
    #[serde(default)]
    pub libelle: Option<String>,
    #[serde(default)]
    pub compte_numero: Option<String>,
    /// Compte de rattachement (408100, 486000…) ; celui de la nature par défaut.
    #[serde(default)]
    pub contrepartie_numero: Option<String>,
    #[serde(default)]
    pub montant_centimes: Option<i64>,
    #[serde(default)]
    pub service_du: Option<NaiveDate>,
    #[serde(default)]
    pub service_au: Option<NaiveDate>,
    #[serde(default)]
    pub piece_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArreterComptesBody {
    pub organe: String,
    pub date_arrete: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeverArreteBody {
    pub motif: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostArreteBody {
    pub motif: String,
    pub ecriture: SaisirOdBody,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneLivreInventaireDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    pub tiers_numero: Option<String>,
    /// Débiteur positif.
    pub solde_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivreInventaireDto {
    pub exercice_id: Uuid,
    pub au: NaiveDate,
    pub soldes: Vec<LigneLivreInventaireDto>,
    pub empreinte: String,
    /// `Some(true)` : identique au livre scellé à la clôture ; `None` : exercice pas encore clos.
    pub conforme_au_sceau: Option<bool>,
}

// --- CG13b : affectation du résultat, annexe et paquet de publication -----------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneAffectationBody {
    /// Compte de fonds propres ou de report à nouveau (classes 10 et 11).
    pub compte_numero: String,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffecterResultatBody {
    pub organe: String,
    pub date_deliberation: NaiveDate,
    /// Référence du procès-verbal de la délibération.
    pub reference: String,
    pub lignes: Vec<LigneAffectationBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectationDto {
    pub organe: String,
    pub date_deliberation: NaiveDate,
    pub reference: String,
    pub ecriture_id: Uuid,
    /// `brouillard` ou `validee`.
    pub etat: String,
}

/// Variation d'un compte sur l'exercice, chaque montant dans le sens naturel du compte.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariationCompteDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    pub ouverture_centimes: i64,
    pub augmentations_centimes: i64,
    pub diminutions_centimes: i64,
    pub cloture_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheanceTiersDto {
    pub compte_numero: String,
    pub compte_libelle: String,
    /// `creance` ou `dette`.
    pub sens: String,
    pub a_un_an_centimes: i64,
    pub au_dela_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexteAnnexeDto {
    pub rubrique: String,
    pub texte: String,
    /// Repris de l'exercice précédent et pas encore enregistré sur celui-ci.
    pub repris: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnexeDto {
    pub exercice_id: Uuid,
    pub resultat_centimes: i64,
    pub immobilisations: Vec<VariationCompteDto>,
    pub amortissements: Vec<VariationCompteDto>,
    pub fonds_propres: Vec<VariationCompteDto>,
    pub provisions: Vec<VariationCompteDto>,
    pub fonds_dedies: Vec<VariationCompteDto>,
    pub echeances: Vec<EcheanceTiersDto>,
    pub contributions_volontaires: Vec<VariationCompteDto>,
    pub textes: Vec<TexteAnnexeDto>,
    pub affectation: Option<AffectationDto>,
    /// Subventions de l'exercice (comptes 74) : au-delà du seuil légal, commissaire aux comptes et publication (L612-4).
    pub subventions_centimes: i64,
    pub publication_obligatoire: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TexteAnnexeBody {
    pub rubrique: String,
    pub texte: String,
}

/// Recensement d'une contribution volontaire en nature (classe 8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContributionVolontaireBody {
    /// `benevolat`, `mise_a_disposition`, `prestation` ou `don_en_nature`.
    pub nature: String,
    pub libelle: String,
    pub montant_centimes: i64,
    pub date: NaiveDate,
    pub piece_ref: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaquetPublicationDto {
    pub nom: String,
    pub contenu: String,
}

// --- CG18 : reprise des immobilisations et balance N-1 ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneImmobilisationRepriseBody {
    pub libelle: String,
    /// `logiciel`, `construction`, `materiel`, `informatique` ou `mobilier`.
    pub categorie: String,
    pub mise_en_service: NaiveDate,
    pub cout_centimes: i64,
    /// Amortissements déjà pratiqués à l'ouverture.
    #[serde(default)]
    pub cumul_centimes: i64,
    /// Durée restant à amortir à l'ouverture ; absente : bien non amorti ou totalement amorti.
    #[serde(default)]
    pub duree_restante_mois: Option<i32>,
    #[serde(default)]
    pub facture_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReprendreImmobilisationsBody {
    /// Accepter un écart entre les biens repris et la balance d'ouverture.
    #[serde(default)]
    pub accepter_ecart: bool,
    pub lignes: Vec<LigneImmobilisationRepriseBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcartRepriseDto {
    pub compte_numero: String,
    pub biens_centimes: i64,
    pub balance_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepriseImmobilisationsDto {
    pub nb_biens: i64,
    pub ecarts: Vec<EcartRepriseDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LigneBalanceN1Body {
    pub compte_numero: String,
    #[serde(default)]
    pub debit_centimes: i64,
    #[serde(default)]
    pub credit_centimes: i64,
}

/// Balance de clôture de l'exercice précédent, tenu ailleurs (classes 1 à 7) : elle ne sert qu'à la colonne N-1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BalanceN1Body {
    pub lignes: Vec<LigneBalanceN1Body>,
}

// --- CG2 : enveloppes par discipline et variation du budget ----------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PosteEnveloppeBody {
    pub poste: String,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerEnveloppeBody {
    pub exercice_id: Uuid,
    /// `pole`, `discipline`, `sejour` ou `projet`.
    pub nature: String,
    pub libelle: String,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    #[serde(default)]
    pub membres: Vec<Uuid>,
    pub postes: Vec<PosteEnveloppeBody>,
}

/// Virement entre deux postes, d'une même enveloppe (responsable) ou de deux (direction).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VirementEnveloppeBody {
    pub source_enveloppe_id: Uuid,
    pub source_poste: String,
    pub cible_enveloppe_id: Uuid,
    pub cible_poste: String,
    pub montant_centimes: i64,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DepassementEnveloppeBody {
    pub poste: String,
    pub montant_centimes: i64,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PosteEnveloppeDto {
    pub poste: String,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneEnveloppeDto {
    pub user_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnveloppeDto {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub responsable: Option<PersonneEnveloppeDto>,
    pub membres: Vec<PersonneEnveloppeDto>,
    pub postes: Vec<PosteEnveloppeDto>,
    pub credits_centimes: i64,
    pub engage_centimes: i64,
    /// Négatif : dépassement.
    pub disponible_centimes: i64,
    /// Demandes d'achat rattachées (numéro d'objet, montant toutes taxes).
    pub demandes: Vec<DemandeEnveloppeDto>,
    pub est_responsable: bool,
    /// Dépassements demandés, pas encore décidés.
    pub depassements: Vec<DemandeDepassementDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeDepassementDto {
    pub id: Uuid,
    pub poste: String,
    pub montant_centimes: i64,
    pub motif: String,
    pub demandeur: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeciderDepassementBody {
    pub accorde: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeEnveloppeDto {
    pub demande_id: Uuid,
    pub objet: String,
    pub etat: String,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnveloppesDto {
    pub exercice_id: Option<Uuid>,
    pub peut_creer: bool,
    pub peut_decider: bool,
    pub enveloppes: Vec<EnveloppeDto>,
    /// Personnes désignables (pour qui peut créer des enveloppes).
    pub possibles: Vec<PersonneEnveloppeDto>,
    /// Demandes en cours de la personne, à rattacher.
    pub mes_demandes: Vec<DemandeEnveloppeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RattacherDemandeBody {
    pub demande_id: Uuid,
}

/// Variation appliquée à un brouillon de budget, en points de base (250 = +2,5 %).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariationBudgetBody {
    pub charges_bp: i32,
    pub produits_bp: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichierBudgetDto {
    pub nom: String,
    pub contenu_base64: String,
}

// --- CG12 : commande publique et pièces d'engagement -----------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilleCommandeDto {
    pub famille: String,
    pub montant_ht_centimes: i64,
    pub seuil_ht_centimes: i64,
    /// `ok`, `alerte_80` ou `depasse`.
    pub etat: String,
    pub nb_fournisseurs: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteurCommandeDto {
    pub actif: bool,
    pub familles: Vec<FamilleCommandeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglerCompteurBody {
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportEngagementsDto {
    pub nom: String,
    pub contenu: String,
    pub nb_lignes: i64,
}
