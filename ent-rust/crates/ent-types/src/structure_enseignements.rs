//! Enseignements suivis par un élève (socle 5, lot S5) : JSON des routes `/structure/eleves/{id}/enseignements*`,
//! `/structure/enseignements/{id}/*` et `/structure/enseignements-*` d'`ent-api` (types serveur :
//! `ent-db::structure_enseignements`). Droits (périmètre D-022 en lecture, `referentiel.gerer` en écriture), règles de
//! choix et capacités sont côté serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un enseignement suivi (ou choisi, refusé, retiré, quitté) par un élève.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EnseignementEleveDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub offre_id: Uuid,
    pub offre_code: String,
    pub offre_libelle: String,
    #[serde(default)]
    pub matiere_id: Option<Uuid>,
    pub modalite: String,
    /// `choisi`, `accepte`, `refuse`, `retire`, `quitte`.
    pub etat: String,
    pub choisi_le: NaiveDate,
    #[serde(default)]
    pub debut_le: Option<NaiveDate>,
    #[serde(default)]
    pub quitte_le: Option<NaiveDate>,
    /// `changement_en_cours_annee`, `abandon_fin_premiere`, `fermeture_offre`, `depart`, `correction`.
    #[serde(default)]
    pub fin_nature: Option<String>,
    /// Texte libre : réservé aux gestionnaires (absent pour les autres lecteurs).
    #[serde(default)]
    pub motif: Option<String>,
    /// `favorable`, `defavorable`, `reserve`.
    #[serde(default)]
    pub avis: Option<String>,
    pub source: String,
}

/// Une ligne de l'historique d'un enseignement (ajout seul côté serveur).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HistoEnseignementDto {
    #[serde(default)]
    pub de_etat: Option<String>,
    pub vers_etat: String,
    #[serde(default)]
    pub effet_le: Option<NaiveDate>,
    #[serde(default)]
    pub fin_nature: Option<String>,
    #[serde(default)]
    pub motif: Option<String>,
    pub le: DateTime<Utc>,
}

/// Un enseignement à ajouter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AjoutEnseignementDto {
    pub offre_id: Uuid,
    /// Dépasser une capacité atteinte (tracé au journal côté serveur).
    pub forcer_capacite: bool,
}

/// Un enseignement à quitter (nature de fin et motif obligatoires).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SortieEnseignementDto {
    pub offre_id: Uuid,
    pub fin_nature: String,
    pub motif: String,
}

/// Corps de `POST /structure/eleves/{id}/enseignements` : ajouts et sorties en une transaction ; `apercu = true` ne
/// fait que dire ce qui se passerait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModificationEnseignementsDto {
    pub annee_id: Uuid,
    pub ajouter: Vec<AjoutEnseignementDto>,
    pub quitter: Vec<SortieEnseignementDto>,
    /// Date d'effet ; absente : aujourd'hui, dans le fuseau de l'établissement.
    pub effet: Option<NaiveDate>,
    /// Exiger aussi les minimums des règles (choix achevé) ; sinon ce ne sont que des avertissements.
    pub exiger_complet: bool,
    pub apercu: bool,
}

/// Un écart à une règle de choix.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ViolationChoixDto {
    /// `offre_inconnue`, `offre_fermee`, `hors_cible`, `capacite_atteinte`, `regle_max`, `regle_min`,
    /// `incompatibilite`, `prerequis_manquant`, `prerequis_non_verifiable`, `date_limite_depassee`,
    /// `contexte_inconnu`.
    pub code: String,
    pub bloquant: bool,
    #[serde(default)]
    pub offre_id: Option<Uuid>,
    #[serde(default)]
    pub regle_id: Option<Uuid>,
    pub message: String,
}

/// Réponse d'une modification (écrite ou aperçu).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatModificationDto {
    pub ecrit: bool,
    pub apercu: bool,
    #[serde(default)]
    pub violations: Vec<ViolationChoixDto>,
    #[serde(default)]
    pub enseignements: Vec<EnseignementEleveDto>,
}

/// Corps de `POST /structure/enseignements/{id}/decision` (admission sur avis, test ou dossier).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DecisionEnseignementDto {
    /// `accepter` ou `refuser`.
    pub decision: String,
    /// `favorable`, `defavorable` ou `reserve` ; obligatoire pour accepter une offre non libre.
    pub avis: Option<String>,
    pub effet: Option<NaiveDate>,
    pub motif: Option<String>,
    pub forcer_capacite: bool,
}

/// Incohérence entre ce que l'élève suit et les groupes dont il est membre.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IncoherenceEnseignementDto {
    /// `sans_groupe`, `plusieurs_groupes`, `groupe_sans_choix`, `offre_sans_groupe`.
    pub cause: String,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub offre_id: Uuid,
    #[serde(default)]
    pub enseignement_id: Option<Uuid>,
    #[serde(default)]
    pub nb_groupes: i32,
}

/// Comparaison avec la reprise des options historiques.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ComparaisonRepriseDto {
    pub heritees: i64,
    pub reprises: i64,
    pub a_traiter: i64,
}
