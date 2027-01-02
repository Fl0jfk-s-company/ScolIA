//! Finances reliées (socle 2, lot S2-9 ; FIN-01 → FIN-17). Routes
//! `ent-api/src/finances.rs` (préfixes `/finances`, `/scolarite`). Aucune logique
//! métier : l'autorité est `ent-db` (`finances.rs`).
//!
//! Montants : **centimes entiers** (`i64`). États (chaînes) :
//! - pièce : `type_piece` `"facture"` / `"avoir"` ; `statut` `"brouillon"`,
//!   `"emise"`, `"soldee"` ;
//! - échéance : `"a_venir"`, `"payee"`, `"en_retard"` ;
//! - prélèvement : `"prevu"`, `"exporte"`, `"execute"`, `"annule"`, `"rejete"` ;
//! - relance : `"proposee"`, `"envoyee"`, `"annulee"` ;
//! - mode de paiement d'un foyer : `"prelevement"`, `"manuel"`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Paramétrage (FIN-01, FIN-05, FIN-07)
// ---------------------------------------------------------------------------

fn delai_echeance_defaut() -> i16 {
    30
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametresFinancesDto {
    pub mois_debut: i16,
    pub nb_mois: i16,
    pub jour_echeance: i16,
    /// Jour du mois des prélèvements (0 : le jour de l'échéance).
    #[serde(default)]
    pub jour_prelevement: i16,
    pub jours_prenotification: i16,
    pub frais_rejet_centimes: i64,
    pub rejets_avant_manuel: i16,
    pub seuil_absence_jours: i16,
    /// Délai de paiement d'une facture de famille hors facture annuelle, en jours après son émission.
    #[serde(default = "delai_echeance_defaut")]
    pub delai_echeance_famille_jours: i16,
    pub crediteur_nom: Option<String>,
    /// IBAN du créancier (établissement) **masqué** en lecture.
    pub crediteur_iban: Option<String>,
    pub crediteur_bic: Option<String>,
    pub crediteur_ics: Option<String>,
    pub compte_clients: String,
    pub compte_banque: String,
    pub journal_ventes: String,
    pub journal_banque: String,
    /// Paliers de relance (rang, jours de retard, libellé, frais).
    #[serde(default)]
    pub paliers: Vec<PalierRelanceDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PalierRelanceDto {
    pub rang: i16,
    pub jours_retard: i16,
    pub libelle: String,
    pub frais_centimes: i64,
}

/// Corps de `PUT /finances/parametres` : champs absents = inchangés.
/// `crediteur_iban` absent = inchangé (jamais renvoyé en clair).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametresFinancesBody {
    pub mois_debut: Option<i16>,
    pub nb_mois: Option<i16>,
    pub jour_echeance: Option<i16>,
    #[serde(default)]
    pub jour_prelevement: Option<i16>,
    pub jours_prenotification: Option<i16>,
    pub frais_rejet_centimes: Option<i64>,
    pub rejets_avant_manuel: Option<i16>,
    pub seuil_absence_jours: Option<i16>,
    #[serde(default)]
    pub delai_echeance_famille_jours: Option<i16>,
    pub crediteur_nom: Option<String>,
    pub crediteur_iban: Option<String>,
    pub crediteur_bic: Option<String>,
    pub crediteur_ics: Option<String>,
    pub compte_clients: Option<String>,
    pub compte_banque: Option<String>,
    pub journal_ventes: Option<String>,
    pub journal_banque: Option<String>,
    pub paliers: Option<Vec<PalierRelanceDto>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    /// `scolarite`, `restauration`, `internat`, `activite`, `frais`, `bourse`, `reduction`.
    pub categorie: String,
    pub compte_produit: String,
    pub actif: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleBody {
    pub code: String,
    pub libelle: String,
    pub categorie: String,
    pub compte_produit: Option<String>,
    pub actif: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TarifDto {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub article_id: Uuid,
    pub article_code: String,
    pub article_libelle: String,
    pub categorie: String,
    pub niveau: Option<String>,
    pub regime: Option<String>,
    pub qf_min_centimes: Option<i64>,
    pub qf_max_centimes: Option<i64>,
    pub montant_annuel_centimes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TarifBody {
    pub annee_scolaire: String,
    pub article_id: Uuid,
    pub niveau: Option<String>,
    pub regime: Option<String>,
    pub qf_min_centimes: Option<i64>,
    pub qf_max_centimes: Option<i64>,
    pub montant_annuel_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReductionDto {
    /// Réduction en montant annuel (F8) ; alors `taux_bps` vaut 0.
    #[serde(default)]
    pub montant_centimes: Option<i64>,
    pub id: Uuid,
    pub annee_scolaire: String,
    pub code: String,
    pub libelle: String,
    /// `fratrie`, `personnel`, `autre`.
    pub nature: String,
    pub rang_min: Option<i16>,
    pub taux_bps: i32,
    pub categories: Vec<String>,
    /// Élèves bénéficiaires (réductions `personnel` / `autre`).
    #[serde(default)]
    pub eleves: Vec<Uuid>,
    /// Les mêmes avec leur nom et leurs dates, pour savoir à qui la retirer.
    #[serde(default)]
    pub beneficiaires: Vec<BeneficiaireReductionDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeneficiaireReductionDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReductionBody {
    /// Montant annuel réparti sur les mois facturés, à la place d'un taux.
    #[serde(default)]
    pub montant_centimes: Option<i64>,
    pub annee_scolaire: String,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub rang_min: Option<i16>,
    pub taux_bps: i32,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveReductionBody {
    pub eleve_id: Uuid,
    /// Attribution datée (F8) : sans dates, toute l'année.
    #[serde(default)]
    pub du: Option<NaiveDate>,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaremeBourseDto {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub bourse_type_id: Uuid,
    pub echelon: String,
    pub montant_annuel_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaremeBourseBody {
    pub annee_scolaire: String,
    pub bourse_type_id: Uuid,
    pub echelon: String,
    pub montant_annuel_centimes: i64,
}

/// `GET/PUT /finances/echeancier-type?annee=AAAA-AAAA` : dates des échéances.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheancierTypeDto {
    pub annee_scolaire: String,
    pub dates: Vec<NaiveDate>,
    /// Dates reprises de l'année précédente, faute de saisie (EQ080) ; ignoré à l'écriture.
    #[serde(default)]
    pub repris: bool,
}

// ---------------------------------------------------------------------------
// Génération annuelle (FIN-02) et consommations (FIN-06)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerationBody {
    pub annee_scolaire: String,
    /// `true` : calcule sans rien écrire.
    #[serde(default)]
    pub apercu: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportGenerationDto {
    pub annee_scolaire: String,
    pub apercu: bool,
    pub eleves: i64,
    pub lignes_creees: i64,
    pub lignes_deja_presentes: i64,
    pub factures_touchees: i64,
    pub montant_centimes: i64,
    /// Élèves non facturables (sans payeur, sans tarif…) avec le motif.
    pub anomalies: Vec<AnomalieGenerationDto>,
    /// Totaux de l'année (tout ce qui est préparé ou émis) par niveau, régime et nature, face à l'année précédente.
    #[serde(default)]
    pub ventilation: Vec<VentilationGenerationDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VentilationGenerationDto {
    /// `"niveau"`, `"regime"` ou `"nature"`.
    pub axe: String,
    pub cle: String,
    pub montant_centimes: i64,
    pub montant_precedent_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomalieGenerationDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub motif: String,
}

/// `POST /finances/consommations` : une source externe (repas, activité, séjour)
/// produit au plus une ligne par foyer payeur (clé `source`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsommationBody {
    /// Clé de la source, stable et unique (ex. `repas:2026-10:<eleve>`).
    pub source: String,
    pub eleve_id: Uuid,
    pub article_id: Uuid,
    pub libelle: String,
    pub quantite: i32,
    pub montant_unitaire_centimes: i64,
    pub periode_debut: Option<NaiveDate>,
    pub periode_fin: Option<NaiveDate>,
}

/// `GET /finances/consommations?eleve=` : ce qui a déjà été facturé à l'élève, saisie par saisie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsommationDejaDto {
    pub libelle: String,
    pub periode_debut: Option<NaiveDate>,
    pub periode_fin: Option<NaiveDate>,
    /// Total de la saisie, tous foyers payeurs confondus.
    pub total_centimes: i64,
    pub nb_foyers: i64,
    /// `brouillon`, `emise` ou `soldee` (le moins avancé des foyers).
    pub statut: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatSourceDto {
    pub lignes_creees: i64,
    pub lignes_deja_presentes: i64,
    pub factures: Vec<Uuid>,
}

// ---------------------------------------------------------------------------
// Factures, avoirs, échéances (FIN-03 → FIN-05)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactureResumeDto {
    pub id: Uuid,
    pub numero: String,
    pub type_piece: String,
    pub origine: Option<String>,
    pub statut: String,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub libelle: String,
    pub annee_scolaire: Option<String>,
    pub total_centimes: i64,
    pub regle_centimes: i64,
    pub reste_centimes: i64,
    pub facture_origine_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub emise_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneFactureDto {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub eleve: Option<String>,
    pub libelle: String,
    pub categorie: Option<String>,
    pub quantite: i32,
    pub montant_unitaire_centimes: i64,
    pub total_centimes: i64,
    pub periode_debut: Option<NaiveDate>,
    pub periode_fin: Option<NaiveDate>,
    /// D'où vient la ligne, en une phrase (F7).
    #[serde(default)]
    pub explication: Option<String>,
}

/// Ce qu'on veut créditer en lot (F12) : une catégorie de frais d'une année, éventuellement sur une période.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriteresAvoirsLot {
    pub annee_scolaire: String,
    pub categorie: String,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    /// Part de ce qui reste de chaque ligne, en points de base (10 000 = tout).
    pub taux_bps: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAvoirLotDto {
    pub ligne_id: Uuid,
    pub facture_id: Uuid,
    pub facture: String,
    pub compte: String,
    pub eleve: Option<String>,
    pub libelle: String,
    pub reste_centimes: i64,
    pub credit_centimes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuAvoirsLotDto {
    pub lignes: Vec<LigneAvoirLotDto>,
    pub nb_pieces: i64,
    pub total_centimes: i64,
    /// Pièces laissées de côté, avec la raison.
    pub ecartees: Vec<String>,
    /// Signature de la liste vue, à renvoyer pour confirmer.
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppliquerAvoirsLotBody {
    pub criteres: CriteresAvoirsLot,
    pub motif: String,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatAvoirsLotDto {
    pub nb_avoirs: i64,
    pub total_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteProtegeDto {
    pub compte_id: Uuid,
    pub libelle: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectionsDto {
    /// Les familles du personnel sont protégées d'office.
    pub familles_personnel: bool,
    pub comptes: Vec<CompteProtegeDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ProtectionCompteBody {
    pub familles_personnel: Option<bool>,
    pub compte_id: Option<Uuid>,
    pub protege: bool,
    pub motif: String,
}

/// Avoir encore en brouillon. `lot` réunit ceux nés d'un même clic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvoirBrouillonDto {
    pub piece_id: Uuid,
    pub lot: Uuid,
    pub libelle: String,
    pub facture: String,
    pub compte: String,
    pub cree_le: String,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupprimerAvoirsBrouillonsBody {
    /// Une même pièce peut porter des lignes de plusieurs lots : seules celles de ce lot sont retirées.
    pub lot: Uuid,
    pub pieces: Vec<Uuid>,
}

/// Option « consommations selon la garde » d'un élève (FAC-219).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlternanceConsoDto {
    pub actif: bool,
    /// Le dossier porte une résidence alternée en cours : sans elle, l'option n'a pas d'effet.
    pub garde_alternee: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlternanceConsoBody {
    pub actif: bool,
}

/// Ligne d'un brouillon (FAC-153) : pas encore émise, avec son origine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneEnAttenteDto {
    pub facture_id: Uuid,
    /// Compte (foyer) qui recevra la pièce.
    pub compte: String,
    pub eleve: Option<String>,
    pub libelle: String,
    pub total_centimes: i64,
    pub explication: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheanceDto {
    pub id: Uuid,
    pub rang: i32,
    pub libelle: String,
    pub date_echeance: NaiveDate,
    pub montant_centimes: i64,
    pub couvert_centimes: i64,
    pub etat: String,
    /// Prélèvement en cours ou exécuté sur cette échéance.
    pub prelevement: Option<String>,
    /// Suite du dernier prélèvement rejeté de cette échéance, si rien ne l'a remplacé : `representation` (l'établissement le
    /// présentera à nouveau, rien à faire) ou `manuel` (à régler par un autre moyen).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejet_suite: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LettrageDto {
    pub code: String,
    pub piece: String,
    pub piece_id: Uuid,
    pub montant_centimes: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactureDetailDto {
    pub facture: FactureResumeDto,
    pub lignes: Vec<LigneFactureDto>,
    pub echeances: Vec<EcheanceDto>,
    pub lettrages: Vec<LettrageDto>,
    pub avoirs: Vec<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmissionBody {
    pub factures: Vec<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportEmissionDto {
    pub emises: Vec<FactureResumeDto>,
    /// Pièces non émises avec la raison (déjà émise, vide…).
    pub refus: Vec<RefusDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusDto {
    pub id: Uuid,
    pub motif: String,
}

/// `POST /finances/factures/{id}/avoir` : avoir total (sans `montant_centimes`)
/// ou partiel (réparti sur les lignes au prorata), ou ligne par ligne (`lignes`, FAC-173).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvoirBody {
    pub motif: String,
    pub montant_centimes: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lignes: Vec<AvoirLigneBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvoirLigneBody {
    pub ligne_id: Uuid,
    pub montant_centimes: i64,
}

// ---------------------------------------------------------------------------
// SEPA (FIN-10 → FIN-12)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparationBody {
    pub date_execution: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportPreparationDto {
    pub date_execution: Option<NaiveDate>,
    pub prelevements_crees: i64,
    pub prenotifications: i64,
    pub montant_centimes: i64,
    /// Foyers écartés (paiement manuel, sans mandat actif…).
    pub ecartes: Vec<FoyerEcarteDto>,
    /// Familles du lot et leur montant.
    #[serde(default)]
    pub lignes: Vec<FoyerLotDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoyerLotDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    pub montant_centimes: i64,
}

/// `POST /finances/prelevements/reporter` : la famille n'est plus prélevée jusqu'à cette date incluse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportLotBody {
    pub foyer_id: Uuid,
    pub jusqu_au: NaiveDate,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoyerEcarteDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    pub motif: String,
    /// Passé en manuel après un rejet, puis nouveau mandat : la comptable peut le remettre au prélèvement.
    #[serde(default)]
    pub retour_propose: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrelevementDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub facture_id: Uuid,
    pub facture_numero: String,
    pub echeance_id: Option<Uuid>,
    pub montant_centimes: i64,
    pub date_execution: NaiveDate,
    pub statut: String,
    pub presentation: i16,
    pub end_to_end_id: String,
    pub rum: String,
    /// IBAN du débiteur **masqué** (`FR76 •••• 1234`).
    pub iban_masque: String,
    pub prenotifie: bool,
    pub motif_rejet: Option<String>,
}

/// Ligne d'un lot à retirer (`nouveau_centimes` nul) ou à réduire : la famille a réglé ou reçu un avoir depuis la
/// préparation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AjustementLotDto {
    pub prelevement_id: Uuid,
    pub foyer: String,
    pub facture_numero: String,
    pub montant_centimes: i64,
    pub nouveau_centimes: i64,
}

/// `POST /finances/prelevements/export` : `format` `pain008` (défaut) ou `csv`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPrelevementsBody {
    pub date_execution: NaiveDate,
    pub format: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionBody {
    pub date_execution: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportExecutionDto {
    pub executes: i64,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejetBody {
    /// Code ISO 20022 (AM04, AC04, MD01…).
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejetDto {
    pub id: Uuid,
    pub prelevement_id: Uuid,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub facture_id: Uuid,
    pub code_motif: String,
    pub libelle_motif: String,
    pub montant_centimes: i64,
    pub frais_centimes: i64,
    pub facture_frais_id: Option<Uuid>,
    /// `representation` ou `manuel`.
    pub suite: String,
    pub traite_le: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Règlements, lettrage, compte famille (FIN-08, FIN-17)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglementBody {
    pub foyer_id: Uuid,
    pub montant_centimes: i64,
    /// `especes`, `cheque`, `virement`, `cb`, `autre`.
    pub moyen: String,
    pub reference: Option<String>,
    pub recu_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglementDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub montant_centimes: i64,
    pub moyen: String,
    pub reference: Option<String>,
    pub recu_le: NaiveDate,
    pub non_impute_centimes: i64,
    pub imputations: Vec<ImputationDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImputationDto {
    pub facture_id: Uuid,
    pub facture_numero: String,
    pub montant_centimes: i64,
    pub lettrage: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModePaiementBody {
    /// `prelevement` ou `manuel`.
    pub mode: String,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MandatResumeDto {
    pub id: Uuid,
    pub rum: String,
    pub iban_masque: String,
    pub titulaire: String,
    pub statut: String,
    pub signe_at: DateTime<Utc>,
}

/// Compte d'un foyer payeur : vu par la comptabilité ou par le payeur lui-même.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteFoyerDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    pub mode_paiement: String,
    pub solde_centimes: i64,
    pub credit_centimes: i64,
    pub factures: Vec<FactureResumeDto>,
    pub echeances: Vec<EcheanceFoyerDto>,
    pub mandats: Vec<MandatResumeDto>,
    /// Année de cohabitation (F14) : solde lu dans la comptabilité, à la date indiquée ; il n'entre dans aucun calcul.
    #[serde(default)]
    pub soldes_comptabilite: Vec<SoldeComptabiliteDto>,
}

/// Solde d'un payeur « selon la comptabilité au … » (FAC-223). Positif : reste à payer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoldeComptabiliteDto {
    pub payeur: String,
    pub au: NaiveDate,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheanceFoyerDto {
    pub facture_id: Uuid,
    pub facture_numero: String,
    pub echeance: EcheanceDto,
}

// ---------------------------------------------------------------------------
// Relances (FIN-13) et export comptable (FIN-16)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelanceDto {
    pub id: Uuid,
    pub facture_id: Uuid,
    pub facture_numero: String,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub palier: i16,
    pub libelle: String,
    pub montant_du_centimes: i64,
    pub jours_retard: i32,
    pub frais_centimes: i64,
    pub statut: String,
    pub proposee_le: DateTime<Utc>,
    pub decide_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportRelancesDto {
    pub proposees: Vec<RelanceDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportComptableBody {
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerExportBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportComptableDto {
    pub id: Uuid,
    pub numero: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub format: String,
    pub nb_ecritures: i32,
    pub total_debit_centimes: i64,
    pub total_credit_centimes: i64,
    pub empreinte: String,
    pub created_at: DateTime<Utc>,
    /// Export annulé (R-CG14) : ses pièces sont redevenues exportables.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annule_le: Option<DateTime<Utc>>,
    /// Contenu du fichier (création et re-téléchargement).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contenu: Option<String>,
}

// ---------------------------------------------------------------------------
// Paiement en ligne (FIN-09, Q5 non décidée)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatPaiementEnLigneDto {
    pub actif: bool,
    pub prestataire: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentionPaiementBody {
    pub facture_id: Uuid,
    pub montant_centimes: i64,
}

// ---------------------------------------------------------------------------
// Scolarité : changement de régime et sortie (D3, déclencheurs de facturation)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegimeBody {
    /// `externe`, `demi_pension`, `interne`.
    pub regime: String,
    pub date_effet: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortieBody {
    pub date_sortie: NaiveDate,
    pub motif: Option<String>,
}

/// Une facture du relevé de sortie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneReleveSortieDto {
    pub numero: String,
    pub foyer_id: Uuid,
    pub foyer: String,
    pub libelle: String,
    pub emise_le: Option<NaiveDate>,
    pub total_centimes: i64,
    pub regle_centimes: i64,
    pub reste_centimes: i64,
    /// La facture porte aussi un autre élève du foyer.
    pub partagee: bool,
}

/// Ce que coûterait ou rendrait une sortie à cette date, sans rien écrire (F16).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuSortieDto {
    pub date_sortie: NaiveDate,
    /// Relevé de sortie : les factures portant l'élève, avec ce qui reste dû. Vide sans le droit de lire la facturation.
    #[serde(default)]
    pub releve: Vec<LigneReleveSortieDto>,
    /// Avoirs que la sortie proposerait (un par ligne facturée dont des mois sont postérieurs à la sortie).
    pub avoirs: Vec<ApercuAvoirDto>,
    pub total_credit_centimes: i64,
    /// Prélèvements « prévus » sur les seules factures de cet élève, à la date de sortie ou après : l'arrêt est proposé.
    pub prelevements_a_venir: i64,
    pub prelevements_a_venir_centimes: i64,
    /// Échéances postérieures à la sortie, pas encore dans un lot : les prochains lots les prélèveraient.
    #[serde(default)]
    pub echeances_a_venir: i64,
    /// Échéances que les lots ne reprennent plus : l'arrêt est en cours.
    #[serde(default)]
    pub echeances_arretees: i64,
    /// Déjà partis à la banque (ou dans un fichier de lot produit) : jamais modifiés, à traiter à la main avec la famille.
    #[serde(default)]
    pub prelevements_remis: i64,
    /// « Prévus » mais sur une facture partagée avec un frère ou une sœur : jamais arrêtés automatiquement.
    #[serde(default)]
    pub prelevements_partages: i64,
    /// Réglage de l'établissement : l'arrêt se fait seul à l'enregistrement de la sortie.
    #[serde(default)]
    pub arret_automatique: bool,
}

/// Résultat de l'arrêt des prélèvements au départ.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArretPrelevementsDto {
    pub annules: i64,
    pub montant_centimes: i64,
    pub remis: i64,
    pub partages: i64,
    /// Factures dont les échéances postérieures au départ ne seront plus reprises par les lots.
    #[serde(default)]
    pub factures: i64,
    /// Lots déjà préparés qui portaient ces prélèvements : ils ne peuvent plus partir, il faut les annuler et les refaire.
    #[serde(default)]
    pub lots_a_refaire: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuAvoirDto {
    pub libelle: String,
    pub credit_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvenementScolariteDto {
    pub eleve_id: Uuid,
    pub evenement_id: Uuid,
}

/// Espace famille : comptes des foyers dont la personne connectée est payeuse.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EspaceFamilleFinancesDto {
    /// Totaux facturés par enfant et par catégorie, sur les comptes payés (FAC-229).
    #[serde(default)]
    pub par_enfant: Vec<TotalEnfantDto>,
    /// Frais d'un enfant que la personne ne paie pas, quand l'établissement l'ouvre (R-F8).
    #[serde(default)]
    pub releve_informatif: Vec<TotalEnfantDto>,
    pub comptes: Vec<CompteFoyerDto>,
    pub paiement_en_ligne: Option<EtatPaiementEnLigneDto>,
    /// FAC-252 : pour chaque compte payé, ce qu'il faut payer, quand, comment et qui appeler.
    #[serde(default)]
    pub releves: Vec<ReleveSimplifieDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleveSimplifieDto {
    pub foyer_id: Uuid,
    pub en_retard_centimes: i64,
    /// Tout ce qui reste à payer, retard compris.
    pub du_centimes: i64,
    pub prochaine_date: Option<NaiveDate>,
    pub prochaine_centimes: i64,
    /// Phrase prête à afficher : prélèvement, chèque ou virement avec sa référence.
    pub comment_payer: String,
    /// Coordonnées de l'établissement ; vide s'il n'en a pas réglé.
    pub contact: String,
}

/// Un mois comptable (socle 24, lot F9).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodeComptableDto {
    /// Premier jour du mois.
    pub mois: chrono::NaiveDate,
    pub close: bool,
    pub rouverte: bool,
    pub close_par: Option<String>,
    pub close_le: Option<chrono::DateTime<chrono::Utc>>,
    pub motif_reouverture: Option<String>,
    /// Brouillons créés dans le mois (à voir avant de clore).
    pub brouillons: i64,
    /// Pièces et encaissements du mois pas encore exportés vers la comptabilité.
    pub non_exportees: i64,
    pub cloturable: bool,
    pub reouvrable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomalieComptableDto {
    pub code: String,
    pub libelle: String,
    pub bloquante: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodesComptablesDto {
    pub periodes: Vec<PeriodeComptableDto>,
    pub anomalies: Vec<AnomalieComptableDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodeBody {
    pub mois: chrono::NaiveDate,
    /// Exigé à la réouverture.
    #[serde(default)]
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProduitsAvanceLigneDto {
    pub categorie: String,
    pub montant_centimes: i64,
}

/// Produits constatés d'avance à une date (FAC-198).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProduitsAvanceDto {
    pub arret: chrono::NaiveDate,
    pub total_centimes: i64,
    pub lignes: Vec<ProduitsAvanceLigneDto>,
    /// Montants annuels dont l'année scolaire n'est pas datée : à répartir à la main.
    pub annuel_sans_periode_centimes: i64,
}

// ---------------------------------------------------------------------------
// Cohabitation avec la comptabilité externe (socle 24, lot F14)
// ---------------------------------------------------------------------------

/// `POST /finances/cohabitation/exports` : `type` vaut `"faits"` (avec `mois`) ou `"payeurs"`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExportCohabitationBody {
    #[serde(rename = "type")]
    pub type_export: String,
    /// Mois des faits facturables, au format `AAAA-MM`.
    #[serde(default)]
    pub mois: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportCohabitationDto {
    pub nom_fichier: String,
    pub contenu_csv: String,
    pub lignes: i64,
    /// Lignes apparues et disparues depuis l'export précédent ; vide au premier export.
    pub ajouts: Vec<String>,
    pub retraits: Vec<String>,
    pub premier_export: bool,
}

/// `POST /finances/cohabitation/factures` : une facture PDF de la comptabilité et qui elle vise. L'élève est retrouvé par
/// son numéro, sinon par nom, prénom et date de naissance ; le payeur doit être un payeur actuel de l'élève.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DepotFactureExterneBody {
    #[serde(default)]
    pub eleve_numero: String,
    #[serde(default)]
    pub eleve_nom: String,
    #[serde(default)]
    pub eleve_prenom: String,
    #[serde(default)]
    pub eleve_naissance: Option<NaiveDate>,
    pub payeur_nom: String,
    #[serde(default)]
    pub payeur_prenom: String,
    /// Titre sous lequel la famille la verra (« Facture de septembre »).
    pub libelle: String,
    pub nom_fichier: String,
    pub contenu_base64: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepotFactureExterneDto {
    /// `"depose"`, `"deja_depose"` ou `"ecart"`.
    pub issue: String,
    /// Explication d'un écart, ou « sans compte : à envoyer par courrier ».
    pub message: String,
    /// `false` : le payeur n'a pas de compte, la facture est à lui envoyer.
    pub a_un_compte: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcartPayeurDto {
    pub id: Uuid,
    pub fichier_nom: String,
    pub eleve: String,
    pub payeur_fourni: String,
    pub motif: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LeverEcartBody {
    pub resolution: String,
}

/// `POST /finances/cohabitation/soldes` : CSV `numero;nom;prenom;date_naissance;payeur_nom;payeur_prenom;solde`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportSoldesBody {
    pub au: NaiveDate,
    pub contenu_csv: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportSoldesDto {
    pub importes: i64,
    /// Lignes refusées, avec leur numéro dans le fichier et le motif.
    pub refus: Vec<String>,
}

// ---------------------------------------------------------------------------
// Engagements et échantillon avant émission (socle 24, lot F4)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignataireDto {
    pub personne_id: Uuid,
    pub nom: String,
}

/// Le débiteur du contrat d'un élève pour une année. `clause` : `"solidaire"`, `"non_solidaire"` ou `"a_verifier"`
/// (contrat jamais lu : aucun recours n'est proposé).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngagementDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub annee_scolaire: String,
    pub clause: String,
    pub signataires: Vec<SignataireDto>,
    pub a_un_document: bool,
    /// Personnes qui peuvent signer : les responsables de l'élève, et lui-même s'il est majeur.
    pub candidats: Vec<SignataireDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnregistrerEngagementBody {
    pub annee_scolaire: String,
    pub clause: String,
    pub signataires: Vec<Uuid>,
    /// Contrat signé (PDF ou image), obligatoire la première fois qu'on sort de `a_verifier`.
    #[serde(default)]
    pub nom_fichier: Option<String>,
    #[serde(default)]
    pub contenu_base64: Option<String>,
}

/// `POST /finances/factures/echantillon` : cinq pièces tirées au hasard d'un lot, à relire avant de l'émettre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchantillonDto {
    pub pieces: Vec<FactureResumeDto>,
}

// ---------------------------------------------------------------------------
// Remises d'ordre et seuil d'émission (socle 24, lot F6)
// ---------------------------------------------------------------------------

/// Une remise d'ordre préparée, pas encore émise. `montant_centimes` est négatif (au bénéfice de la famille).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionRemiseDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RefusRemiseBody {
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub motif: String,
}

/// `POST /finances/remises` : fermeture, stage ou voyage ; une classe ou des élèves désignés.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RemisePeriodeBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub motif: String,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub eleves: Vec<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemisePeriodeDto {
    pub eleves: i64,
    pub lignes: i64,
}

/// Sous ce montant, une pièce faite seulement de consommations attend la suivante (0 : aucun seuil).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeuilEmissionDto {
    pub seuil_centimes: i64,
    /// Part maximale d'une ligne que les réductions cumulées peuvent retirer, en points de base (F8).
    #[serde(default = "sans_plafond")]
    pub plafond_reductions_bps: i32,
    /// Ouvrir au parent qui ne paie pas le relevé informatif des frais de son enfant mineur (R-F8, F7).
    #[serde(default)]
    pub releve_non_payeur: bool,
}

fn sans_plafond() -> i32 {
    10_000
}

// ---------------------------------------------------------------------------
// Contestations (socle 24, lot F7)
// ---------------------------------------------------------------------------

/// Question d'une famille sur une pièce, ou sur l'une de ses lignes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ContestationBody {
    #[serde(default)]
    pub ligne_id: Option<Uuid>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContestationDto {
    pub id: Uuid,
    pub facture_id: Uuid,
    pub numero: String,
    pub foyer: String,
    /// Libellé de la ligne visée ; vide quand la question porte sur la pièce.
    pub ligne: String,
    pub message: String,
    /// `ouverte` ou `traitee`.
    pub statut: String,
    pub reponse: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReponseContestationBody {
    pub reponse: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TotalEnfantDto {
    pub eleve: String,
    pub annee_scolaire: String,
    pub categorie: String,
    pub total_centimes: i64,
}

/// Aide affectée qui dépasse ce qu'elle a pu couvrir (F8) : à reverser à la famille.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcedentAideDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub accorde_centimes: i64,
    pub deduit_centimes: i64,
    pub a_reverser_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactureOrganismeDto {
    pub facture_id: Uuid,
    pub numero: String,
    pub organisme: String,
    pub total_centimes: i64,
    pub chorus_pro: bool,
    /// Dernière étape de dépôt, s'il y en a une.
    pub canal: Option<String>,
    pub statut: Option<String>,
    pub reference: Option<String>,
    pub le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepotOrganismeBody {
    pub canal: String,
    pub statut: String,
    pub le: NaiveDate,
    #[serde(default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Passage d'une facture en créance perdue (PAY-199).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CreancePerteBody {
    pub numero: String,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreancePerteDto {
    pub facture_id: Uuid,
    pub numero: String,
    pub montant_centimes: i64,
    pub motif: String,
    pub decide_le: DateTime<Utc>,
}

/// FAC-237 : ce que doit un compte débiteur à la date du jour, par ancienneté.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceCompteDto {
    pub foyer_id: Uuid,
    pub foyer: String,
    /// Pas encore à échéance.
    pub a_echoir_centimes: i64,
    /// Retard jusqu'à 30 jours, 31 à 90, 91 à 180, plus de 180.
    pub retards_centimes: [i64; 4],
    /// Échéances gelées (surendettement) : dues mais non réclamables.
    pub gele_centimes: i64,
    /// Créances passées en perte : la dette reste, hors du total.
    pub perte_centimes: i64,
    /// Part attendue d'un organisme (incluse dans les colonnes ci-dessus).
    pub attendu_organisme_centimes: i64,
    /// Ce qui retient ou explique la dette : « échéancier », « question en attente », « report ».
    pub situations: Vec<String>,
}

impl BalanceCompteDto {
    pub fn total_centimes(&self) -> i64 {
        self.a_echoir_centimes + self.retards_centimes.iter().sum::<i64>() + self.gele_centimes
    }

    pub fn retard_centimes(&self) -> i64 {
        self.retards_centimes.iter().sum()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceAgeeDto {
    pub date: NaiveDate,
    /// Les plus gros retards d'abord.
    pub comptes: Vec<BalanceCompteDto>,
    /// Plus de pièces ouvertes que la balance n'en lit : les totaux sont partiels.
    pub tronquee: bool,
}

/// FAC-240 : ce qui a été encaissé pour le compte d'un tiers, par article, et ce qui lui a été reversé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiersArticleDto {
    pub article_id: Uuid,
    pub libelle: String,
    pub encaisse_centimes: i64,
    pub reverse_centimes: i64,
}

impl TiersArticleDto {
    pub fn reste_centimes(&self) -> i64 {
        (self.encaisse_centimes - self.reverse_centimes).max(0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReversementFaitDto {
    pub libelle: String,
    pub montant_centimes: i64,
    pub verse_le: NaiveDate,
    pub reference: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReversementTiersDto {
    pub articles: Vec<TiersArticleDto>,
    pub historique: Vec<ReversementFaitDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReversementTiersBody {
    pub article_id: Uuid,
    pub montant_centimes: i64,
    pub verse_le: NaiveDate,
    pub reference: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CorrectionFactureBody {
    pub motif: String,
}
