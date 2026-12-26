//! Types JSON du socle 49 (paie et administration du personnel), lot RH1a : employeur, salariés, IBAN.
//!
//! Aucune règle ici : le serveur décide (droits, validité du NIR et de l'IBAN, validation à deux personnes). **Jamais de
//! `Debug` sur un corps qui porte un NIR ou un IBAN** : une trace ou un message d'erreur ne doit pas pouvoir les afficher.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Corps de `POST /rh/employeurs` (RHP-100).
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerEmployeurBody {
    pub raison_sociale: String,
    pub siret: String,
    /// `3218` ou absent (convention EPNL seule, D-048).
    #[serde(default)]
    pub idcc: Option<String>,
    /// `silae`, `sage`, `ebp`, `charlemagne`, `cabinet` ou `autre` (défaut).
    #[serde(default)]
    pub logiciel_paie: Option<String>,
    #[serde(default)]
    pub gestionnaire_etablissement: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmployeurDto {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siret: String,
    pub idcc: Option<String>,
    pub logiciel_paie: String,
    pub gestionnaire_etablissement: bool,
    pub cree_le: DateTime<Utc>,
    /// Portés au bulletin de paie ; absents tant qu'ils ne sont pas saisis.
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub code_ape: Option<String>,
    /// Décompte des congés payés : `ouvrables` (défaut) ou `ouvres`.
    #[serde(default)]
    pub conges_mode: String,
    /// Codes des jours fériés travaillés chez cet employeur (les autres sont chômés).
    #[serde(default)]
    pub feries_travailles: Vec<String>,
}

/// Corps de `POST /rh/salaries` : fait d'un agent (socle 6) un salarié d'un employeur.
/// Corps de `PUT /rh/employeurs/{id}/conges` (`rh.parametrer`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecompteCongesBody {
    /// `ouvrables` ou `ouvres`.
    pub mode: String,
    #[serde(default)]
    pub feries_travailles: Vec<String>,
    /// Exigé pour changer le mode d'un employeur qui a déjà des soldes : le 1er juin de la période d'acquisition en cours.
    #[serde(default)]
    pub a_compter_du: Option<NaiveDate>,
    /// Exigé pour convertir les soldes existants.
    #[serde(default)]
    pub confirmer_conversion: bool,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnrolerSalarieBody {
    pub agent_id: Uuid,
    pub employeur_id: Uuid,
    pub matricule: String,
    /// Numéro de sécurité sociale (15 caractères, clé contrôlée) ; scellé à l'écriture, jamais renvoyé.
    pub nir: String,
}

/// Un salarié tel que le voit la gestion RH : **masques seulement**.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalarieDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub employeur_id: Uuid,
    pub matricule: String,
    /// Prénom et nom de l'agent, pour ne pas se tromper de personne. `None` si sa fiche ne porte aucun nom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nom: Option<String>,
    pub nir_masque: String,
    pub iban_masque: Option<String>,
    /// Une demande d'IBAN attend sa validation.
    pub iban_en_attente: bool,
    pub opposition_bulletin_electronique: bool,
    pub cree_le: DateTime<Utc>,
}

/// Valeur en clair rendue par un geste qui la demande (journalisé) : NIR ou IBAN.
#[derive(Clone, Serialize, Deserialize)]
pub struct IdentifiantClairDto {
    pub valeur: String,
}

impl std::fmt::Debug for IdentifiantClairDto {
    /// Jamais la valeur : une trace ou un `unwrap` raté ne doit pas afficher un NIR ou un IBAN.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IdentifiantClairDto { valeur: [masquée] }")
    }
}

/// Corps de `POST /rh/salaries/{id}/iban`.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemanderIbanBody {
    pub iban: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeIbanDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub iban_masque: String,
    /// `en_attente`, `valide`, `refuse` ou `remplace`.
    pub etat: String,
    pub demande_par_user_id: Uuid,
    pub demande_le: DateTime<Utc>,
    pub decide_le: Option<DateTime<Utc>>,
    pub refus_motif: Option<String>,
}

/// Corps de `POST /rh/iban-demandes/{id}/decision` : accepter ou refuser (motif codé obligatoire au refus).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionIbanBody {
    pub accepter: bool,
    /// `iban_illisible`, `titulaire_different`, `piece_manquante` ou `autre`.
    #[serde(default)]
    pub motif: Option<String>,
}

// ───────────────────────── Lot RH1b : dossier et pièces ─────────────────────────

/// Une pièce attendue (nature et caractère obligatoire).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PieceAttendueDto {
    pub nature_piece: String,
    pub obligatoire: bool,
}

/// Corps de `PUT /rh/pieces-attendues` : remplace la liste d'un type de contrat (`rh.parametrer`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParametrerPiecesBody {
    /// `cdi`, `cdd`, `alternance`, `vacation` ou `autre`.
    pub type_contrat: String,
    pub pieces: Vec<PieceAttendueDto>,
}

/// Corps de `POST /rh/salaries/{id}/pieces` : rattache un document du socle 7 (domaine « rh », sujet = l'agent).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposerPieceBody {
    pub nature_piece: String,
    pub document_id: Uuid,
    #[serde(default)]
    pub valide_du: Option<NaiveDate>,
    #[serde(default)]
    pub expire_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/salaries/{id}/documents` : téléverse un fichier comme document RH de l'agent (socle 7, domaine « rh »).
/// Le fichier voyage en base64 (même convention que les autres dépôts) ; le serveur en contrôle le type par signature binaire.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeleverserDocumentBody {
    /// Intitulé lisible par le gestionnaire (1 à 200 caractères) ; jamais le nom du fichier.
    pub titre: String,
    pub fichier: crate::cahier::FichierDepotBody,
}

/// Un document RH d'un agent, tel que le liste `GET /rh/salaries/{id}/documents` (sans contenu ni nom de fichier).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentRhDto {
    pub id: Uuid,
    pub titre: String,
    /// `emis`, `depose`, `accepte` ou `verse`.
    pub etat: String,
    pub depose_le: DateTime<Utc>,
    /// Nature de la pièce active du dossier qui s'appuie sur ce document, s'il y en a une.
    pub nature_piece: Option<String>,
}

/// Une pièce active du dossier.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PieceDeposeeDto {
    pub id: Uuid,
    pub nature_piece: String,
    pub document_id: Uuid,
    pub valide_du: Option<NaiveDate>,
    pub expire_le: Option<NaiveDate>,
    pub depose_le: DateTime<Utc>,
}

/// Dossier d'un salarié : pièces actives et complétude pour un type de contrat.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DossierDto {
    pub salarie_id: Uuid,
    pub type_contrat: String,
    pub pieces: Vec<PieceDeposeeDto>,
    /// Pièces obligatoires non déposées.
    pub manquantes: Vec<String>,
    /// Pièces obligatoires déposées mais échues à la date demandée.
    pub expirees: Vec<String>,
    pub complet: bool,
}

// ───────────────────────── Lot RH2a : contrats, avenants, rémunération ─────────────────────────

/// Corps de `POST /rh/salaries/{id}/contrats` : prépare un contrat (`rh.contrat.preparer`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerContratBody {
    /// `cdi`, `cdd`, `alternance`, `vacation` ou `autre`.
    pub type_contrat: String,
    /// CDD seulement : `remplacement`, `accroissement_temporaire`, `saisonnier`, `usage`, `objet_defini`.
    #[serde(default)]
    pub motif_cdd: Option<String>,
    /// Motif « remplacement » seulement : le salarié remplacé.
    #[serde(default)]
    pub remplace_salarie_id: Option<Uuid>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub terme_imprecis: bool,
    /// Points de base : 10 000 = temps plein.
    pub quotite_bps: i32,
    #[serde(default)]
    pub duree_hebdo_minutes: Option<i32>,
    /// Absente : le premier jour du contrat.
    #[serde(default)]
    pub anciennete_du: Option<NaiveDate>,
    #[serde(default)]
    pub essai_fin: Option<NaiveDate>,
    #[serde(default)]
    pub document_id: Option<Uuid>,
}

/// Corps de `POST /rh/contrats/{id}/signature` : date des deux signatures, attestée par la direction (`rh.contrat.signer`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignerBody {
    pub signe_salarie_le: NaiveDate,
    pub signe_employeur_le: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContratDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub type_contrat: String,
    pub motif_cdd: Option<String>,
    pub remplace_salarie_id: Option<Uuid>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub terme_imprecis: bool,
    pub quotite_bps: i32,
    pub duree_hebdo_minutes: Option<i32>,
    pub anciennete_du: NaiveDate,
    pub essai_fin: Option<NaiveDate>,
    pub essai_renouvele_fin: Option<NaiveDate>,
    pub document_id: Option<Uuid>,
    pub etat: String,
    pub signe_salarie_le: Option<NaiveDate>,
    pub signe_employeur_le: Option<NaiveDate>,
    pub fin_le: Option<NaiveDate>,
    pub fin_motif: Option<String>,
    /// Quotité en vigueur au jour demandé, avenants signés compris.
    pub quotite_effective_bps: i32,
    pub avenants: Vec<AvenantDto>,
}

/// Corps de `POST /rh/contrats/{id}/avenants` (`rh.contrat.preparer`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerAvenantBody {
    pub effet_le: NaiveDate,
    /// `quotite`, `poste`, `classification`, `remuneration`, `duree` ou `autre`.
    pub objet: String,
    #[serde(default)]
    pub nouvelle_quotite_bps: Option<i32>,
    #[serde(default)]
    pub nouveau_terme: Option<NaiveDate>,
    #[serde(default)]
    pub document_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AvenantDto {
    pub id: Uuid,
    pub effet_le: NaiveDate,
    pub objet: String,
    pub nouvelle_quotite_bps: Option<i32>,
    pub nouveau_terme: Option<NaiveDate>,
    pub signe_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/contrats/{id}/remunerations` (`paie.remunerations.gerer`) : centimes, jamais de flottant.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixerRemunerationBody {
    pub du: NaiveDate,
    pub salaire_base_mensuel_centimes: i64,
    #[serde(default)]
    pub taux_horaire_centimes: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemunerationDto {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub salaire_base_mensuel_centimes: i64,
    pub taux_horaire_centimes: Option<i64>,
}

// ───────────────────────── Lot RH2b : essai, fins de contrat, échéances ─────────────────────────

/// Corps de `POST /rh/contrats/{id}/essai-renouvele` (`rh.dossier.gerer`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenouvelerEssaiBody {
    pub nouvelle_fin: NaiveDate,
}

/// Corps de `POST /rh/contrats/{id}/fin` (`rh.dossier.gerer`) : rupture ou arrivée du terme.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerminerContratBody {
    pub fin_le: NaiveDate,
    /// `echeance_terme` (arrivée du terme d'un CDD), `demission`, `licenciement`, `rupture_conventionnelle`,
    /// `rupture_periode_essai`, `rupture_anticipee_cdd`, `depart_retraite` ou `autre`.
    pub motif: String,
}

/// Une échéance à surveiller : fin d'essai (J-15) ou terme d'un CDD (J-30).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EcheanceDto {
    pub contrat_id: Uuid,
    pub salarie_id: Uuid,
    /// `fin_essai` ou `terme_cdd`.
    pub nature: String,
    pub le: NaiveDate,
    pub jours_restants: i32,
}

// ───────────────────────── Lot RH3a : compteurs et régime de temps ─────────────────────────

/// Corps de `POST /rh/compteurs/types` (`rh.temps.gerer`) : déclare un type de compteur de l'établissement.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerCompteurBody {
    /// `cp`, `repos`, `heures_annualisees` ou `cet`.
    pub code: String,
    pub libelle: String,
    /// `jours` ou `heures`.
    pub unite: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompteurTypeDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub unite: String,
}

/// Corps de `POST /rh/salaries/{id}/compteurs/{code}/mouvements` (`rh.temps.gerer`). La quantité est en millièmes,
/// **positive** pour une acquisition ou une prise (le serveur donne le signe) ; signée pour une correction ou une reprise.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MouvementCompteurBody {
    /// `acquisition`, `prise`, `correction` ou `reprise` (`recalage_paie` est réservé au retour de paie).
    pub origine: String,
    pub date: NaiveDate,
    pub quantite_milli: i64,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SoldeDto {
    pub code: String,
    pub libelle: String,
    pub unite: String,
    pub solde_milli: i64,
}

/// Corps de `PUT /rh/contrats/{id}/regime-temps` (`rh.temps.gerer`).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirRegimeBody {
    pub du: NaiveDate,
    pub annualise: bool,
    /// Heures annuelles en millièmes (exigées si annualisé, interdites sinon).
    #[serde(default)]
    pub heures_annuelles_milli: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegimeTempsDto {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub annualise: bool,
    pub heures_annuelles_milli: Option<i64>,
}

// ───────────────────────── RH3b : règles d'acquisition, heures, régularisation d'annualisation ─────────────────────────

/// Corps de `PUT /rh/compteurs/{code}/regle-acquisition` (`rh.temps.gerer`) : règle paramétrée, sourcée, datée.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirRegleAcquisitionBody {
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    /// Acquis pour un mois entier de contrat (millièmes de l'unité du compteur).
    pub quantite_mensuelle_milli: i64,
    #[serde(default)]
    pub plafond_milli: Option<i64>,
    pub assimile_absences: bool,
    pub source_texte: String,
    /// Compteur `cp` : mode dans lequel la quantité et le plafond sont écrits (`ouvrables` ou `ouvres`). Absent : `ouvres`
    /// si tous les employeurs sont en jours ouvrés, sinon `ouvrables`.
    #[serde(default)]
    pub conges_mode: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleAcquisitionDto {
    pub id: Uuid,
    pub code: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub quantite_mensuelle_milli: i64,
    pub plafond_milli: Option<i64>,
    pub assimile_absences: bool,
    pub source_texte: String,
    #[serde(default)]
    pub conges_mode: String,
}

/// Résultat d'une acquisition mensuelle : rejouable sans effet (R-RH14).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcquisitionMoisDto {
    pub mois: NaiveDate,
    pub creees: u32,
    pub deja_faites: u32,
    pub sans_effet: u32,
}

/// Corps de `POST /rh/compteurs/reglages-defaut` : début de la règle d'acquisition (mois courant à défaut).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglagesDefautBody {
    #[serde(default)]
    pub depuis: Option<NaiveDate>,
}

/// Résultat d'un passage des compteurs (RH3c).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageCompteursDto {
    pub acquisitions: u32,
    pub decomptes: u32,
    pub recredits: u32,
}

/// Corps de `POST /public/rh/embauche/consulter` (route publique, le jeton fait foi).
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JetonEmbaucheBody {
    pub jeton: String,
}

impl std::fmt::Debug for JetonEmbaucheBody {
    /// Jamais le jeton ni les données d'une personne dans une trace.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JetonEmbaucheBody")
    }
}

/// Ce que voit le porteur d'un lien d'embauche valide : rien d'autre.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmbaucheAccueilDto {
    pub etablissement: String,
    pub prenom: String,
    pub expire_le: DateTime<Utc>,
}

impl std::fmt::Debug for EmbaucheAccueilDto {
    /// Jamais le jeton ni les données d'une personne dans une trace.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EmbaucheAccueilDto")
    }
}

/// Corps de `POST /public/rh/embauche/repondre` : consomme le lien.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmbaucheReponseBody {
    pub jeton: String,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub courriel: Option<String>,
    #[serde(default)]
    pub adresse: Option<String>,
    #[serde(default)]
    pub urgence_nom: Option<String>,
    #[serde(default)]
    pub urgence_telephone: Option<String>,
}

impl std::fmt::Debug for EmbaucheReponseBody {
    /// Jamais le jeton ni les données d'une personne dans une trace.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EmbaucheReponseBody")
    }
}

/// Réponse reçue par lien, lue par la gestion (`GET /rh/salaries/{id}/embauche-reponses`).
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmbaucheReponseDto {
    pub recu_le: DateTime<Utc>,
    pub telephone: Option<String>,
    pub courriel: Option<String>,
    pub adresse: Option<String>,
    pub urgence_nom: Option<String>,
    pub urgence_telephone: Option<String>,
}

impl std::fmt::Debug for EmbaucheReponseDto {
    /// Jamais le jeton ni les données d'une personne dans une trace.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EmbaucheReponseDto")
    }
}

/// Corps de `POST /rh/salaries/{id}/heures` (`rh.temps.gerer`) : heure complémentaire ou supplémentaire (RHP-145).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemanderHeureBody {
    pub le: NaiveDate,
    /// `complementaire` ou `supplementaire`.
    pub nature: String,
    /// Centièmes d'heure (1 h 30 = 150).
    pub duree_centi: i32,
    /// Heure non constatée par ailleurs, attestée par le responsable (RHP-147).
    #[serde(default)]
    pub attestee: bool,
}

/// Corps de décision (validation ou refus, régularisation) ; le motif est obligatoire pour un refus.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionBody {
    pub accepter: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeureDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub le: NaiveDate,
    pub nature: String,
    pub duree_centi: i32,
    pub etat: String,
    pub attestee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegularisationDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub regime_id: Uuid,
    pub heures_annuelles_milli: i64,
    pub heures_faites_milli: i64,
    /// Positif : heures dues par le salarié ; négatif : heures à rémunérer en plus.
    pub ecart_milli: i64,
    /// `proposee`, `appliquee` ou `refusee`.
    pub etat: String,
}

// ───────────────────────── RH4a : période de paie et variables du mois ─────────────────────────

/// Corps de `POST /paie/periodes` (`paie.variables.gerer`) : ouvre (ou retrouve) la période d'un mois pour un employeur.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuvrirPeriodeBody {
    pub employeur_id: Uuid,
    /// Un jour quelconque du mois visé.
    pub mois: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodeDto {
    pub id: Uuid,
    pub employeur_id: Uuid,
    pub mois: NaiveDate,
    /// `ouverte` ou `arretee`.
    pub etat: String,
}

/// Résultat d'une collecte : rejouable sans effet (R-RH14).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportVariablesDto {
    pub creees: u32,
    pub annulees: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariableDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub rubrique_code: String,
    pub rubrique_libelle: String,
    /// `heure`, `jour` (millièmes) ou `centimes`.
    pub unite: String,
    pub quantite: i64,
    pub mois_fait: NaiveDate,
    /// Vrai pour un fait tardif reporté d'un mois déjà arrêté (R-RH15).
    pub regularisation: bool,
    pub source_type: String,
    /// `brouillon`, `validee` ou `annulee`.
    pub etat: String,
}

// ───────────────────────── RH4b/RH4c : décisions, variables posées, contrôles, arrêté ─────────────────────────

/// Corps de `POST /paie/decisions` (`paie.variables.decider`) : prime ou indemnité décidée par la direction (R-RH16).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrendreDecisionBody {
    pub salarie_id: Uuid,
    /// `prime` ou `indemnite`.
    pub nature: String,
    pub montant_centimes: i64,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionPaieDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub nature: String,
    pub montant_centimes: i64,
    pub motif: String,
}

/// Corps de `POST /paie/periodes/{id}/variables` (`paie.variables.gerer`) : variable posée à la main.
/// `prime` et `indemnite` exigent `decision_id` (le montant est alors celui de la décision) ; `retenue`, `acompte`, `avance`
/// et `indemnite_transport` exigent un montant en centimes et un motif.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoserVariableBody {
    pub salarie_id: Uuid,
    pub rubrique: String,
    #[serde(default)]
    pub montant_centimes: Option<i64>,
    #[serde(default)]
    pub decision_id: Option<Uuid>,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotifBody {
    pub motif: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReponseBody {
    pub reponse: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContestationDto {
    pub id: Uuid,
    pub variable_id: Uuid,
    pub salarie_id: Uuid,
    pub motif: String,
    /// `ouverte` ou `repondue`.
    pub etat: String,
    pub reponse: Option<String>,
}

/// Anomalie d'une période (RHP-176).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomaliePeriodeDto {
    pub code: String,
    /// `bloquante` ou `avertissement`.
    pub gravite: String,
    pub salarie_id: Uuid,
    pub message: String,
    /// Vrai quand la personne qui arrête l'a motivée.
    pub motivee: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotiverAnomalieBody {
    pub code: String,
    pub salarie_id: Uuid,
    pub motif: String,
}

// ───────────────────────── RH11 : référentiels datés et sourcés (R-RH51 à R-RH53) ─────────────────────────

/// Saisie d'un paramètre de plateforme (national ou convention EPNL) : appel système, ou route gardée (`paie_taux.rs`).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirParametreBody {
    pub code: String,
    /// Dimension éventuelle (catégorie de grille, tranche) ; vide si aucune.
    #[serde(default)]
    pub cle: String,
    /// `3218` pour la convention EPNL, absent pour une règle nationale.
    #[serde(default)]
    pub idcc: Option<String>,
    pub valeur: i64,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    pub source_texte: String,
    #[serde(default)]
    pub source_url: Option<String>,
}

/// Saisie d'un paramètre propre à l'employeur (`rh.parametrer`, RHP-282).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirParamEmployeurBody {
    pub employeur_id: Uuid,
    pub code: String,
    #[serde(default)]
    pub cle: String,
    pub valeur: i64,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    pub source_texte: String,
    #[serde(default)]
    pub source_url: Option<String>,
}

/// Une version d'un paramètre : `id` et `version` sont ce que garde un bulletin (R-RH51).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametreDto {
    pub id: Uuid,
    pub code: String,
    pub cle: String,
    pub idcc: Option<String>,
    pub version: i32,
    pub valeur: i64,
    /// `centimes`, `millioniemes` (taux ou coefficient × 10⁶) ou `nombre`.
    pub unite: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub source_texte: String,
    pub source_url: Option<String>,
    /// `saisi`, `valide` ou `remplace`.
    pub etat: String,
    pub saisi_par: String,
    pub valide_par: Option<String>,
}

/// Version d'un référentiel à une date : l'empreinte de ce qu'un calcul a utilisé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionReferentielDto {
    pub portee: String,
    pub code: String,
    pub cle: String,
    pub parametre_id: Uuid,
    pub version: i32,
}

// ───────────────────────── Lot RH23 : régime d'un engagement ─────────────────────────

/// Corps de `POST /rh/engagements/{id}/regimes` (`rh.regime.confirmer`) : propose (ou fixe) le régime d'un engagement à une date.
/// Sans `regime_juridique`, le serveur DÉDUIT le régime de la nature et de l'employeur de l'engagement (proposition à confirmer).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposerRegimeBody {
    pub du: NaiveDate,
    #[serde(default)]
    pub regime_juridique: Option<String>,
    #[serde(default)]
    pub payeur_type: Option<String>,
    #[serde(default)]
    pub payeur_organisme_id: Option<Uuid>,
    #[serde(default)]
    pub traitement: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegimeEngagementDto {
    pub id: Uuid,
    pub engagement_id: Uuid,
    /// Nature de l'engagement du socle 6 (`aed`, `maitre_contractuel`…).
    pub nature_engagement: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub regime_juridique: String,
    pub payeur_type: String,
    pub payeur_organisme_id: Option<Uuid>,
    /// `paie`, `suivi_etat`, `suivi` ou `rien`.
    pub traitement: String,
    pub idcc: Option<String>,
    /// `propose` ou `confirme`.
    pub etat: String,
}

/// Corps de `POST /rh/regimes/{id}/changer` (`rh.regime.confirmer`) : clôt le régime à la veille de `du` et ouvre le suivant.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangerRegimeBody {
    pub du: NaiveDate,
    pub regime_juridique: String,
    pub payeur_type: String,
    #[serde(default)]
    pub payeur_organisme_id: Option<Uuid>,
    pub traitement: String,
}

/// « Mon dossier, mes engagements et qui me paie » (RHP-364) : jamais de montant.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonEngagementDto {
    pub nature_engagement: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub regime_juridique: Option<String>,
    pub payeur_type: Option<String>,
    pub traitement: Option<String>,
    pub confirme: bool,
}

/// Effectif par régime (RHP-368) : agrégat, masqué sous le seuil de diffusion (R-RH25).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EffectifRegimeDto {
    pub regime_juridique: String,
    pub traitement: String,
    /// `None` si l'effectif est inférieur au seuil de diffusion.
    pub effectif: Option<i64>,
    pub masque: bool,
}

// ───────────────────────── Lot RH24 : états vers les payeurs externes ─────────────────────────

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerPayeurBody {
    pub libelle: String,
    /// `etat_rectorat`, `etat_dsden`, `eple_mutualisateur`, `dgfip_paye_a_facon` ou `collectivite`.
    pub nature: String,
    #[serde(default)]
    pub organisme_id: Option<Uuid>,
    /// `fichier`, `pdf_signe` ou `demarche_en_ligne`.
    pub format: String,
    /// Jour du mois (1 à 28) avant lequel l'état doit être remis.
    pub jour_limite: i16,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayeurExterneDto {
    pub id: Uuid,
    pub libelle: String,
    pub nature: String,
    pub format: String,
    pub jour_limite: i16,
    pub actif: bool,
}

/// Corps de `POST /rh/payeurs/{id}/etats` (`rh.etats.exporter`) : prépare l'état d'un mois (premier jour du mois).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerEtatBody {
    pub mois: NaiveDate,
}

/// Ligne saisie à la main (service fait, heures) : une nature non médicale de la liste fermée.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirLigneEtatBody {
    pub engagement_id: Uuid,
    pub nature_code: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub heures_centiemes: Option<i64>,
    #[serde(default)]
    pub quantite: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EtatPayeurLigneDto {
    pub id: Uuid,
    pub engagement_id: Uuid,
    pub nature_code: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub heures_centiemes: Option<i64>,
    pub quantite: Option<i64>,
    pub origine: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EtatPayeurDto {
    pub id: Uuid,
    pub payeur_id: Uuid,
    pub mois: NaiveDate,
    pub rang: i32,
    pub rectifie_id: Option<Uuid>,
    /// `prepare`, `controle`, `arrete`, `remis` ou `accuse`.
    pub etat: String,
    pub empreinte: Option<String>,
    pub remis_le: Option<DateTime<Utc>>,
    pub accuse_le: Option<DateTime<Utc>>,
    pub en_retard: bool,
    pub lignes: Vec<EtatPayeurLigneDto>,
}

/// Anomalie relevée par le contrôle d'un état (RHP-345).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControleEtatDto {
    /// `engagement_sans_regime`, `contrat_echu`, `ligne_hors_mois`, `etat_vide`, `ecart_mois_precedent`.
    pub code: String,
    pub engagement_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemettreEtatBody {
    /// Référence de l'accusé, si le payeur l'a déjà donné (sinon `accuser` plus tard).
    #[serde(default)]
    pub accuse_ref: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccuserEtatBody {
    pub accuse_ref: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContesterEtatBody {
    #[serde(default)]
    pub ligne_id: Option<Uuid>,
    pub objet: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContestationEtatDto {
    pub id: Uuid,
    pub etat_id: Uuid,
    pub ligne_id: Option<Uuid>,
    pub objet: String,
    pub traitee: bool,
    pub reponse: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TraiterContestationBody {
    pub reponse: String,
}

/// Mon état de service du mois, avant arrêté (RHP-365) : lignes de mes engagements seulement.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonEtatServiceDto {
    pub etat_id: Uuid,
    pub mois: NaiveDate,
    pub etat: String,
    pub lignes: Vec<EtatPayeurLigneDto>,
}

// ───────────────────────── Lot RH25 : contrats de l'EPLE (AED, AESH, PEC, vacation) ─────────────────────────

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerSuiviPublicBody {
    /// `aed`, `aesh`, `pec` ou `vacation`.
    pub cadre: String,
    pub debut_cumul_le: NaiveDate,
    #[serde(default)]
    pub anciennete_anterieure_jours: i32,
    #[serde(default)]
    pub heures_annuelles_ref: Option<i32>,
    #[serde(default)]
    pub credit_formation_heures: Option<i32>,
    #[serde(default)]
    pub autorisation_ca_ref: Option<String>,
    #[serde(default)]
    pub autorisation_ca_le: Option<NaiveDate>,
    #[serde(default)]
    pub tuteur_agent_id: Option<Uuid>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajSuiviPublicBody {
    #[serde(default)]
    pub pv_installation_objet_id: Option<Uuid>,
    #[serde(default)]
    pub pv_installation_le: Option<NaiveDate>,
    #[serde(default)]
    pub bilan_sortie_le: Option<NaiveDate>,
    #[serde(default)]
    pub cdi_propose_le: Option<NaiveDate>,
    #[serde(default)]
    pub credit_formation_heures: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuiviPublicDto {
    pub id: Uuid,
    pub engagement_id: Uuid,
    pub cadre: String,
    pub debut_cumul_le: NaiveDate,
    pub anciennete_anterieure_jours: i32,
    pub heures_annuelles_ref: i32,
    pub credit_formation_heures: Option<i32>,
    pub autorisation_ca_ref: Option<String>,
    pub autorisation_ca_le: Option<NaiveDate>,
    pub pv_installation_le: Option<NaiveDate>,
    pub tuteur_agent_id: Option<Uuid>,
    pub bilan_sortie_le: Option<NaiveDate>,
    /// Date à laquelle le cumul de services atteint six ans (AED, AESH) ; `None` hors de ces cadres.
    pub cap_legal_le: Option<NaiveDate>,
    pub cdi_propose_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffecterAeshBody {
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    pub heures_hebdo_minutes: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AeshEleveDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub heures_hebdo_minutes: i32,
}

/// Engagement à examiner lors de la revue annuelle des régimes (RHP-367).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EngagementARevoirDto {
    pub engagement_id: Uuid,
    pub nature_engagement: String,
    /// `sans_regime` ou `a_confirmer`.
    pub motif: String,
}

// ───────────────────────── Lot RH2c : recrutement minimal, DPAE, titres de séjour, registre, lien d'embauche ─────────────────────────

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OuvrirPosteBody {
    pub intitule: String,
    /// `cdi`, `cdd`, `alternance`, `vacation` ou `autre`.
    pub type_contrat: String,
    pub quotite_bps: i32,
    pub ouvert_le: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PosteDto {
    pub id: Uuid,
    pub intitule: String,
    pub type_contrat: String,
    pub quotite_bps: i32,
    pub ouvert_le: NaiveDate,
    pub ferme_le: Option<NaiveDate>,
}

/// Candidature minimale : identité et contact seulement.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnregistrerCandidatBody {
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub contact: Option<String>,
    pub recu_le: NaiveDate,
    /// Date de purge ; par défaut un an après la réception, au plus deux ans.
    #[serde(default)]
    pub purger_le: Option<NaiveDate>,
}

impl std::fmt::Debug for EnregistrerCandidatBody {
    /// Jamais l'identité ni le contact d'un candidat dans une trace.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnregistrerCandidatBody")
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CandidatDto {
    pub id: Uuid,
    pub poste_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub contact: Option<String>,
    /// `recu`, `retenu` ou `non_retenu`.
    pub statut: String,
    pub recu_le: NaiveDate,
    pub purger_le: NaiveDate,
}

impl std::fmt::Debug for CandidatDto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CandidatDto")
            .field("id", &self.id)
            .field("statut", &self.statut)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeciderCandidatBody {
    pub retenu: bool,
}

/// Corps de `PUT /rh/contrats/{id}/dpae` (`rh.dossier.gerer`) : attestation de la DPAE faite par ailleurs (jamais déposée par ScolIA).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttesterDpaeBody {
    pub deposee_le: NaiveDate,
    /// Référence de l'accusé de dépôt.
    pub accuse_ref: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DpaeDto {
    pub contrat_id: Uuid,
    pub deposee_le: NaiveDate,
    pub accuse_ref: String,
    /// Déposée après le début du contrat.
    pub tardive: bool,
}

/// Contrat signé dont la DPAE n'est pas attestée (tâche bloquante).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DpaeManquanteDto {
    pub contrat_id: Uuid,
    pub salarie_id: Uuid,
    pub du: NaiveDate,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaisirTitreSejourBody {
    /// `carte_sejour`, `carte_resident`, `recepisse`, `autorisation_travail`, `visa_long_sejour` ou `autre`.
    pub type_titre: String,
    pub valable_du: NaiveDate,
    pub expire_le: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TitreSejourDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub type_titre: String,
    pub valable_du: NaiveDate,
    pub expire_le: NaiveDate,
    pub jours_restants: i64,
    /// `j90`, `j30` ou `echu`.
    pub palier: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LienEmbaucheDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    /// Jeton **rendu une seule fois** à la création ; seule son empreinte est conservée.
    pub jeton: String,
    pub expire_le: DateTime<Utc>,
}

/// Ligne du registre unique du personnel, dérivée des contrats (RR-09, RHP-131).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegistreLigneDto {
    pub contrat_id: Uuid,
    pub salarie_id: Uuid,
    pub matricule: String,
    pub nom: String,
    pub prenom: Option<String>,
    pub type_contrat: String,
    pub entree_le: NaiveDate,
    pub sortie_le: Option<NaiveDate>,
    pub etat: String,
}

/// Alerte de requalification d'une chaîne de CDD (CRH-08) ; seuils marqués [NV] (juriste, Q-RH5).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AlerteRequalificationDto {
    pub salarie_id: Uuid,
    /// `chaine_cdd` (trop de CDD successifs) ou `duree_cumulee` (plus de 18 mois cumulés).
    pub code: String,
    pub nombre_contrats: i32,
    pub jours_cumules: i64,
}

// ───────────────────────── Lot RH9 : collectif et rapports ─────────────────────────

/// Une catégorie d'un rapport d'effectifs (RHP-231) : `effectif` est `None` sous le seuil de diffusion (R-RH25).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CategorieEffectifDto {
    pub categorie: String,
    pub effectif: Option<i64>,
    pub masque: bool,
}

/// Un seuil d'obligation (RHP-232) : seul « atteint ou non » est publié, jamais l'écart.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SeuilObligationDto {
    pub code: String,
    pub libelle: String,
    pub seuil: i64,
    pub atteint: bool,
}

/// Rapport RH agrégé (RHP-231, 232, 234) à une date.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RapportEffectifsDto {
    pub au: NaiveDate,
    pub par_type_contrat: Vec<CategorieEffectifDto>,
    /// `None` quand l'afficher permettrait de retrouver une catégorie masquée, ou sous le seuil de diffusion.
    pub total: Option<i64>,
    pub total_masque: bool,
    pub seuils: Vec<SeuilObligationDto>,
    pub entrees: Option<i64>,
    pub sorties: Option<i64>,
}

/// Masse salariale prévue d'une catégorie (RHP-236), en centimes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CategorieMasseDto {
    pub categorie: String,
    pub effectif: Option<i64>,
    pub masse_base_centimes: Option<i64>,
    pub masque: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MasseSalarialeDto {
    pub mois: NaiveDate,
    pub categories: Vec<CategorieMasseDto>,
    pub total_base_centimes: Option<i64>,
    pub total_masque: bool,
}

/// Comparaison de rémunérations de base par catégorie (RHP-243) : jamais nominative, masquée sous le seuil.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ComparaisonRemunerationDto {
    pub categorie: String,
    pub effectif: Option<i64>,
    pub minimum_centimes: Option<i64>,
    pub mediane_centimes: Option<i64>,
    pub maximum_centimes: Option<i64>,
    pub masque: bool,
}

// ───────────────────────── Lot RH8 : entretiens et formation ─────────────────────────

/// Une échéance d'entretien calculée (RHP-211, 215) : jamais la nature d'une absence.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EcheanceEntretienDto {
    pub salarie_id: Uuid,
    /// `parcours`, `bilan_8_ans` ou `retour_absence`.
    pub type_entretien: String,
    pub echeance_le: NaiveDate,
    pub en_retard: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanifierEntretienBody {
    /// `parcours`, `bilan_8_ans`, `retour_absence` ou `annuel`.
    pub type_entretien: String,
    pub prevu_le: NaiveDate,
    /// Obligatoire pour `retour_absence` : date de reprise.
    #[serde(default)]
    pub reprise_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EcrirePartieBody {
    /// `employeur` ou `salarie`.
    pub partie: String,
    pub texte: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntretienPartieDto {
    pub partie: String,
    pub texte: String,
    pub signee: bool,
    pub signee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntretienDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub type_entretien: String,
    pub prevu_le: NaiveDate,
    pub tenu_le: Option<NaiveDate>,
    /// `planifie`, `tenu`, `clos` ou `annule`.
    pub etat: String,
    pub reprise_le: Option<NaiveDate>,
    /// Le salarié ne voit la partie de l'employeur qu'une fois signée (copie au salarié, RHP-214).
    pub parties: Vec<EntretienPartieDto>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemanderFormationBody {
    pub intitule: String,
    #[serde(default)]
    pub organisme: Option<String>,
    pub heures: i32,
    #[serde(default)]
    pub cout_centimes: i64,
    #[serde(default)]
    pub souhaitee_du: Option<NaiveDate>,
    pub annee_plan: i32,
    #[serde(default)]
    pub entretien_id: Option<Uuid>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeciderFormationBody {
    pub accepter: bool,
    /// Obligatoire en cas de refus.
    #[serde(default)]
    pub motif_refus: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InscrireFormationBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpcoFormationBody {
    /// `a_demander`, `demandee`, `accordee` ou `refusee`.
    pub opco_etat: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FormationDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub origine: String,
    pub intitule: String,
    pub organisme: Option<String>,
    pub heures: i32,
    pub cout_centimes: i64,
    pub annee_plan: i32,
    /// `demandee`, `acceptee`, `refusee`, `inscrite`, `realisee` ou `annulee`.
    pub etat: String,
    pub motif_refus: Option<String>,
    pub inscrit_du: Option<NaiveDate>,
    pub inscrit_au: Option<NaiveDate>,
    pub attestation_le: Option<NaiveDate>,
    pub opco_etat: String,
}

/// Plan de développement des compétences d'une année (RHP-219) : totaux budgétaires (non nominatifs).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanFormationDto {
    pub annee: i32,
    pub demandes: Vec<FormationDto>,
    pub budget_accepte_centimes: i64,
    pub heures_acceptees: i64,
}

/// Réglages du suivi des salariés d'un établissement (`GET`/`PUT /rh/reglages-suivi`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReglagesSuiviDto {
    /// Périodicité de l'entretien de parcours, en mois (48 au plus ; moins par accord).
    pub parcours_mois: i32,
    /// Durée d'absence à partir de laquelle un entretien de retour est proposé, en jours.
    pub retour_absence_jours: i32,
    /// Délai pour tenir cet entretien après la reprise, en jours.
    pub delai_retour_jours: i32,
    /// Le salarié peut-il demander lui-même une formation ?
    pub demande_par_salarie: bool,
}

impl Default for ReglagesSuiviDto {
    fn default() -> Self {
        Self {
            parcours_mois: 48,
            retour_absence_jours: 180,
            delai_retour_jours: 30,
            demande_par_salarie: true,
        }
    }
}

/// Une ligne de la liste des entretiens de l'établissement (`GET /rh/entretiens`), sans le texte des parties.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EntretienListeDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub type_entretien: String,
    pub prevu_le: NaiveDate,
    pub tenu_le: Option<NaiveDate>,
    pub etat: String,
    pub employeur_signee: bool,
    pub salarie_signee: bool,
}

/// « Mon suivi » (`GET /rh/moi/suivi`) : mes entretiens et mes formations, sans identifiant à fournir.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonSuiviDto {
    /// Mes dossiers de salarié (un par employeur) ; vide si je ne suis pas salarié.
    pub salaries: Vec<Uuid>,
    pub entretiens: Vec<EntretienDto>,
    pub formations: Vec<FormationDto>,
    pub demande_ouverte: bool,
}

// ───────────────────────── Lot RH26 : agents de la collectivité ─────────────────────────

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerHabilitationBody {
    pub type_habilitation: String,
    pub obtenue_le: NaiveDate,
    #[serde(default)]
    pub valide_jusqu_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HabilitationDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub type_habilitation: String,
    pub obtenue_le: NaiveDate,
    pub valide_jusqu_au: Option<NaiveDate>,
    pub expiree: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemettreEpiBody {
    pub categorie: String,
    pub remis_le: NaiveDate,
    #[serde(default)]
    pub a_renouveler_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpiDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub categorie: String,
    pub remis_le: NaiveDate,
    pub a_renouveler_le: Option<NaiveDate>,
    pub a_renouveler: bool,
}

/// Déclaration d'un accident de service : le fait seulement, aucune description ni lésion (R-RH6).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerAccidentServiceBody {
    pub survenu_le: NaiveDate,
    /// `etablissement`, `trajet` ou `exterieur`.
    pub lieu: String,
    /// `chute`, `manutention`, `outil`, `circulation`, `produit` ou `autre`.
    pub categorie: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccidentServiceDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub survenu_le: NaiveDate,
    pub lieu: String,
    pub categorie: String,
    pub transmis_collectivite_le: Option<NaiveDate>,
}

/// Une ligne de l'export mensuel vers la collectivité (RHP-359) : nature codée non médicale.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportCollectiviteLigneDto {
    pub agent_id: Uuid,
    pub nature_code: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportCollectiviteDto {
    pub mois: NaiveDate,
    pub lignes: Vec<ExportCollectiviteLigneDto>,
    /// Le même contenu au format texte `agent;nature;du;au` (une ligne par absence).
    pub csv: String,
}

// ───────────────────────── Lot RH12b : profils de cotisation, calcul de la paie ─────────────────────────

/// Proposition de profil à confirmer par la gestionnaire : jamais enregistrée d'office.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PropositionProfilDto {
    pub du: NaiveDate,
    pub population: String,
    pub classification: Option<String>,
    pub couvert_prevoyance: bool,
    pub couvert_mutuelle: bool,
    /// Pourquoi ces valeurs sont proposées, et ce qu'il faut vérifier.
    pub motif: String,
}

/// `GET /rh/contrats/{id}/profil` (`paie.calculer`) : les profils du contrat ; une proposition tant qu'il n'y en a pas.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfilsContratDto {
    pub profils: Vec<ProfilDto>,
    pub proposition: Option<PropositionProfilDto>,
}

/// Corps de `PUT /rh/contrats/{id}/profil` (RHP-283, `paie.calculer`) : profil de cotisation à partir de `du`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AffecterProfilBody {
    pub du: NaiveDate,
    /// `non_cadre`, `cadre`, `apprenti` ou `stagiaire`.
    pub population: String,
    /// Classification EPNL (clé du minimum hiérarchique), absente pour un apprenti ou un stagiaire.
    #[serde(default)]
    pub classification: Option<String>,
    #[serde(default)]
    pub couvert_prevoyance: bool,
    #[serde(default)]
    pub couvert_mutuelle: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfilDto {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub population: String,
    pub classification: Option<String>,
    pub couvert_prevoyance: bool,
    pub couvert_mutuelle: bool,
}

/// Absence du mois : `nature` = `non_remuneree`, `arret` ou `conge` (jamais de motif médical, R-RH6), heures en centièmes.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AbsenceVariable {
    pub nature: String,
    pub heures_centiemes: i64,
}

/// Heures supplémentaires ou complémentaires : `majoration_pm` = 250 000 pour 25 %.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HeuresVariable {
    pub heures_centiemes: i64,
    pub majoration_pm: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PrimeVariable {
    /// 3 à 40 caractères `[a-z0-9_]`.
    pub code: String,
    pub montant_centimes: i64,
    pub soumise: bool,
}

/// Variables arrêtées d'un salarié pour le mois (RH4 les produira ; ici elles sont fournies par l'appelant).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct VariablesSalarie {
    pub salarie_id: Uuid,
    /// Jours calendaires d'absence non rémunérée du mois : ils réduisent le plafond de la sécurité sociale (CSS art. R242-2).
    #[serde(default)]
    pub jours_absence_non_payee: u32,
    #[serde(default)]
    pub absences: Vec<AbsenceVariable>,
    #[serde(default)]
    pub heures_supplementaires: Vec<HeuresVariable>,
    #[serde(default)]
    pub heures_complementaires: Vec<HeuresVariable>,
    #[serde(default)]
    pub primes: Vec<PrimeVariable>,
    #[serde(default)]
    pub maintien_centimes: i64,
    #[serde(default)]
    pub avantages_nature_centimes: i64,
    #[serde(default)]
    pub indemnites_non_soumises_centimes: i64,
    #[serde(default)]
    pub acomptes_centimes: i64,
    #[serde(default)]
    pub saisies_centimes: i64,
    /// Présence dans le mois, 1 000 000 = mois entier ; absente : calculée au jour près depuis le contrat.
    #[serde(default)]
    pub prorata_presence_pm: Option<i64>,
    /// Taux de prélèvement à la source reçu (CRM) ; absent : grille neutre.
    #[serde(default)]
    pub taux_pas_pm: Option<i64>,
}

/// Corps de `POST /paie/calculs` (RHP-284, `paie.calculer`) : la paie du mois de l'employeur.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CalculerPaieBody {
    pub employeur_id: Uuid,
    pub annee: i32,
    pub mois: u32,
    #[serde(default)]
    pub variables: Vec<VariablesSalarie>,
}

/// Corps de `POST /paie/simulations` (RHP-285, `paie.calculer`) : un bulletin sans effet.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SimulerBulletinBody {
    pub employeur_id: Uuid,
    pub annee: i32,
    pub mois: u32,
    pub variables: VariablesSalarie,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AnomaliePaieDto {
    pub code: String,
    /// `bloquante` ou `avertissement`.
    pub gravite: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LigneBulletinDto {
    pub rubrique: String,
    pub libelle: String,
    pub nature: String,
    pub base_centimes: i64,
    pub taux_sal_pm: Option<i64>,
    pub taux_pat_pm: Option<i64>,
    pub montant_sal_centimes: i64,
    pub montant_pat_centimes: i64,
}

/// Un bulletin calculé : jamais de NIR ni d'IBAN.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BulletinPaieDto {
    pub id: Option<Uuid>,
    pub salarie_id: Uuid,
    /// Prénom et nom du salarié, à la consultation d'un calcul (`paie.bulletins.lire`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub salarie_nom: Option<String>,
    pub numero: String,
    pub brut_centimes: i64,
    pub total_cotisations_sal_centimes: i64,
    pub total_cotisations_pat_centimes: i64,
    pub net_social_centimes: i64,
    pub net_imposable_centimes: i64,
    pub pas_centimes: i64,
    pub net_a_payer_centimes: i64,
    pub cout_employeur_centimes: i64,
    pub empreinte: String,
    pub anomalies: Vec<AnomaliePaieDto>,
    pub lignes: Vec<LigneBulletinDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalculPaieDto {
    pub id: Uuid,
    pub employeur_id: Uuid,
    pub annee: i32,
    pub mois: u32,
    /// `calcule`, `valide` ou `annule`.
    pub etat: String,
    pub bulletins: Vec<BulletinPaieDto>,
    /// Salariés sous contrat ce mois-là qui n'ont pas de bulletin dans ce calcul, avec ce qu'il faut faire.
    #[serde(default)]
    pub sans_bulletin: Vec<String>,
}

/// Corps de `POST /paie/calculs/{id}/annulation` : motif de 5 à 300 caractères.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AnnulerCalculBody {
    pub motif: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParametreAbsentDto {
    pub code: String,
    pub cle: String,
}

/// Ce qui empêcherait le calcul de la paie du mois : vide, le calcul peut être lancé.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrecontroleDto {
    pub salaries_sous_contrat: i32,
    /// Un motif par salarié dont le dossier est incomplet (rémunération ou profil), par matricule.
    pub manques: Vec<String>,
    pub parametres_absents: Vec<ParametreAbsentDto>,
}

#[cfg(test)]
mod variables_mobiles {
    use super::*;
    use std::path::PathBuf;

    fn fixture(nom: &str) -> serde_json::Value {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/paie_variables/{nom}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")))
            .unwrap()
    }

    fn u(c: char) -> Uuid {
        Uuid::parse_str(&format!(
            "{0}-{1}-{1}-{1}-{2}",
            c.to_string().repeat(8),
            c.to_string().repeat(4),
            c.to_string().repeat(12),
        ))
        .unwrap()
    }

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let periodes = vec![
            PeriodeDto {
                id: u('1'),
                employeur_id: u('2'),
                mois: d(2026, 12, 1),
                etat: "ouverte".into(),
            },
            PeriodeDto {
                id: u('3'),
                employeur_id: u('2'),
                mois: d(2026, 11, 1),
                etat: "arretee".into(),
            },
        ];
        assert_eq!(
            serde_json::to_value(&periodes).unwrap(),
            fixture("periodes")
        );
        let variables = vec![
            VariableDto {
                id: u('4'),
                salarie_id: u('5'),
                rubrique_code: "heure_supplementaire".into(),
                rubrique_libelle: "Heures supplémentaires".into(),
                unite: "heure".into(),
                quantite: 1500,
                mois_fait: d(2026, 12, 1),
                regularisation: false,
                source_type: "rh_heure".into(),
                etat: "validee".into(),
            },
            VariableDto {
                id: u('6'),
                salarie_id: u('5'),
                rubrique_code: "retenue".into(),
                rubrique_libelle: "Retenue".into(),
                unite: "centimes".into(),
                quantite: -3000,
                mois_fait: d(2026, 12, 1),
                regularisation: false,
                source_type: "manuelle".into(),
                etat: "brouillon".into(),
            },
        ];
        assert_eq!(
            serde_json::to_value(&variables).unwrap(),
            fixture("variables")
        );
        let c = ContestationDto {
            id: u('7'),
            variable_id: u('6'),
            salarie_id: u('5'),
            motif: "Je n'ai pas reçu d'avance ce mois-ci.".into(),
            etat: "ouverte".into(),
            reponse: None,
        };
        assert_eq!(serde_json::to_value(&c).unwrap(), fixture("contestation"));
    }
}

// ── Lots RH17c et RH18c : déclarations DSN, anomalies, retours, taux de prélèvement à la source ──

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnomalieDsnBody {
    pub code: String,
    /// `bloquante` ou `non_bloquante`.
    pub gravite: String,
    pub rubrique: String,
}

/// Corps de `POST /paie/dsn` : le fichier a été généré et contrôlé par `ent-dsn` ; le serveur ne garde que ses métadonnées.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnregistrerDsnBody {
    pub annee: i32,
    pub mois: i32,
    /// `mensuelle`, `arret`, `reprise` ou `fin_contrat`.
    pub nature: String,
    /// Employeur (SIRET) d'une mensuelle ; déduit du salarié pour un signalement.
    #[serde(default)]
    pub employeur_id: Option<Uuid>,
    /// Salarié visé : obligatoire pour un signalement, absent d'une mensuelle.
    #[serde(default)]
    pub salarie_id: Option<Uuid>,
    /// `normale`, `neant` ou `annule_remplace`.
    pub type_declaration: String,
    pub norme: String,
    /// Rang du mois : 0 sauf annule et remplace.
    #[serde(default)]
    pub rang: i32,
    #[serde(default)]
    pub annule_remplace_id: Option<Uuid>,
    #[serde(default)]
    pub objet_id: Option<Uuid>,
    pub empreinte: String,
    /// `production` ou `test_editeur`.
    pub environnement: String,
    #[serde(default)]
    pub anomalies: Vec<AnomalieDsnBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DsnDto {
    pub id: Uuid,
    pub annee: i32,
    pub mois: i32,
    pub nature: String,
    pub type_declaration: String,
    pub norme: String,
    pub rang: i32,
    pub etat: String,
    pub environnement: String,
    pub controle_bloquants: i32,
    pub controle_non_bloquants: i32,
    pub deposee_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotivationDsnBody {
    pub code: String,
    pub motif: String,
}

/// Corps de `POST /paie/dsn/{id}/depot` : une motivation par code d'anomalie non bloquante (R-RH55).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeposerDsnBody {
    pub deposee_le: NaiveDate,
    #[serde(default)]
    pub motivations: Vec<MotivationDsnBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnomalieRetourBody {
    pub code: String,
    /// `bloquante`, `non_bloquante` ou `information`.
    pub gravite: String,
    pub rubrique: String,
    #[serde(default)]
    pub salarie_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TauxPasBody {
    pub salarie_id: Uuid,
    pub taux_centiemes: i64,
    pub date_effet: NaiveDate,
}

/// Corps de `POST /paie/dsn/{id}/retours`. Le serveur contrôle que le retour répond à cette déclaration (empreinte).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetourDsnBody {
    /// `accuse`, `bilan`, `crm_nominatif` ou `crm_cotisations`.
    pub nature: String,
    pub empreinte_declaration: String,
    pub recu_le: NaiveDate,
    #[serde(default)]
    pub objet_id: Option<Uuid>,
    #[serde(default)]
    pub anomalies: Vec<AnomalieRetourBody>,
    #[serde(default)]
    pub taux: Vec<TauxPasBody>,
}

/// Réponse : nouvel état de la déclaration et tâches à créer (libellés sans donnée personnelle).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetourDsnDto {
    pub etat: String,
    pub taches: Vec<TacheDsnDto>,
    pub taux_enregistres: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TacheDsnDto {
    pub libelle: String,
    pub echeance: NaiveDate,
    pub salarie_id: Option<Uuid>,
}

// ───────────────────────── RHP-208 : formations obligatoires ─────────────────────────

/// Corps de `POST /rh/obligations`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DefinirObligationBody {
    pub type_habilitation: String,
    /// Sans fonction : tous les salariés sous contrat.
    pub fonction_id: Option<Uuid>,
    /// Périodicité du recyclage, quand l'attestation ne porte pas d'échéance.
    pub recyclage_mois: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ObligationDto {
    pub id: Uuid,
    pub type_habilitation: String,
    pub fonction_id: Option<Uuid>,
    pub fonction: Option<String>,
    pub recyclage_mois: Option<i32>,
}

/// La situation d'une personne au regard d'une obligation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SituationObligationDto {
    pub agent_id: Uuid,
    pub nom: String,
    pub type_habilitation: String,
    pub echeance: Option<NaiveDate>,
    /// `manquante`, `expiree`, `a_renouveler` ou `a_jour`.
    pub statut: String,
}

/// Attestation d'une formation obligatoire suivie.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AttesterObligationBody {
    pub agent_id: Uuid,
    pub type_habilitation: String,
    pub obtenue_le: NaiveDate,
    pub valide_jusqu_au: Option<NaiveDate>,
}
