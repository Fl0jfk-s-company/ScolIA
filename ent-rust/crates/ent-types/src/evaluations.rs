//! Évaluations, conseils de classe, bulletins et livrets (socle 2, lot S2-7).
//!
//! Types échangés par les routes `/evaluations/*` d'`ent-api` (produits tels quels par
//! `ent-db`). Les moyennes sont **déjà arrondies** par le serveur selon la règle de
//! l'établissement (`arrondi`) : le frontend n'en recalcule aucune.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ───────────────────────────── Référentiels ─────────────────────────────

/// Un service d'enseignement (prof × matière × classe ou groupe) évaluable.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServiceEvaluationDto {
    pub service_id: Uuid,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    /// Code de la classe ou du groupe (« 4B », « 4B-G1 »).
    pub cible_code: String,
    pub matiere_id: Uuid,
    pub matiere_libelle: String,
    pub prof_user_id: Uuid,
    pub professeur_principal: bool,
}

/// Période de notes et son verrou (`ouverte`, `partielle_appreciations`, `fermee`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeriodeNotesDto {
    /// Période **de notes** (`ent_note_periode`) : grilles, bulletins, conseils, secrétariat, synthèses de compétences.
    pub id: Uuid,
    /// Période **de l'année** (`ent_periode`) à laquelle elle correspond : c'est elle qu'attendent le relevé (V7), la fin de
    /// période (V8) et le pilotage (V10). `None` si la correspondance n'est pas établie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub periode_annee_id: Option<Uuid>,
    pub code: String,
    pub libelle: String,
    pub date_debut: NaiveDate,
    pub date_fin: NaiveDate,
    pub statut: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatutPeriodeBody {
    pub statut: String,
    /// Motif écrit : **obligatoire** pour rouvrir une période fermée (V0, D2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif: Option<String>,
}

/// Une ligne du journal (ajout seul) des changements de statut d'une période.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalPeriodeDto {
    pub id: Uuid,
    pub periode_id: Uuid,
    pub statut_avant: String,
    pub statut_apres: String,
    pub motif: Option<String>,
    pub acteur_user_id: Uuid,
    /// Nom de la personne (vide si son compte n'existe plus).
    #[serde(default)]
    pub acteur_nom: String,
    pub cree_le: DateTime<Utc>,
}

/// Règles de calcul de l'année en cours (`arrondi` : `centieme`, `dixieme`, `demi_point`).
/// En écriture, un champ absent garde sa valeur actuelle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReglesCalculDto {
    pub arrondi: String,
    pub absent_compte_zero: bool,
    /// Devoir non rendu : `exclu` ou `zero`.
    #[serde(default)]
    pub non_rendu: Option<String>,
    /// Évaluation bonus : `ignore`, `comme_normale` ou `points_au_dessus`.
    #[serde(default)]
    pub bonus: Option<String>,
    /// Seuil, en points, au-dessus duquel les points comptent (`points_au_dessus`).
    #[serde(default)]
    pub bonus_seuil: Option<f64>,
    /// Moyenne générale : `ponderee` (coefficients) ou `non_ponderee`.
    #[serde(default)]
    pub generale: Option<String>,
    /// Moyenne annuelle : `moyenne_periodes` ou `toutes_evaluations`.
    #[serde(default)]
    pub annuelle: Option<String>,
    /// Arrêt automatique des notes à la date prévue (coché par défaut). Absent : inchangé.
    #[serde(default)]
    pub arret_auto: Option<bool>,
    /// Lecture seule : posé au premier arrêt de période, la méthode annuelle ne change plus.
    #[serde(default)]
    pub figees: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CoefMatiereBody {
    /// Cible : une classe (exception) ou un niveau, jamais les deux.
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    pub matiere_id: Uuid,
    pub coef: f64,
    /// Absent : garde la valeur actuelle de la cible.
    #[serde(default)]
    pub hors_moyenne_generale: Option<bool>,
    /// Retire le coefficient propre à la cible, qui reprend alors celui hérité.
    #[serde(default)]
    pub retirer: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChoixNomDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChoixClasseDto {
    pub id: Uuid,
    pub code: String,
    pub mef_id: Option<Uuid>,
    pub niveau_id: Option<Uuid>,
    /// Matières enseignées à la classe (vide tant qu'aucun enseignement n'est attribué).
    pub matieres: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoefSousMatiereDto {
    pub id: Uuid,
    pub libelle: String,
    pub matiere_libelle: String,
    /// Absent : aucun coefficient propre, la sous-matière pèse 1.
    pub coef: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CoefSousMatiereBody {
    pub matiere_id: Uuid,
    #[serde(default)]
    pub coef: f64,
    /// Retire le coefficient : la sous-matière reprend 1.
    #[serde(default)]
    pub retirer: bool,
}

/// Coefficient en vigueur aujourd'hui ; sans cible renseignée, c'est le coefficient par défaut.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoefLigneDto {
    pub matiere_id: Uuid,
    pub classe_id: Option<Uuid>,
    pub mef_id: Option<Uuid>,
    pub niveau_id: Option<Uuid>,
    pub coef: f64,
    pub hors_moyenne_generale: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CoefficientsDto {
    pub matieres: Vec<ChoixNomDto>,
    pub niveaux: Vec<ChoixNomDto>,
    pub classes: Vec<ChoixClasseDto>,
    pub lignes: Vec<CoefLigneDto>,
    /// Sous-matières (matières rattachées à une autre) et leur poids dans la moyenne de la matière.
    #[serde(default)]
    pub sous_matieres: Vec<CoefSousMatiereDto>,
}

// ───────────────────────────── Grille ─────────────────────────────

/// Moyenne, minimum, maximum d'une série (arrondis) ; `effectif` = élèves comptés.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct StatsDto {
    pub moyenne: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub effectif: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DevoirGrilleDto {
    pub id: Uuid,
    pub titre: String,
    pub date_devoir: NaiveDate,
    pub coef: f64,
    pub sur: f64,
    pub publie_le: Option<DateTime<Utc>>,
    pub stats: StatsDto,
}

/// Résultat d'un élève à un devoir : `statut` = `note`, `absent`, `dispense`, `non_note`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultatDto {
    pub devoir_id: Uuid,
    pub statut: String,
    pub valeur: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LigneGrilleDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub resultats: Vec<ResultatDto>,
    pub moyenne: Option<f64>,
    pub appreciation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GrilleDto {
    pub service: ServiceEvaluationDto,
    pub periode: PeriodeNotesDto,
    /// Saisie et modification des notes possibles (période `ouverte`).
    pub saisie_ouverte: bool,
    /// Saisie des appréciations possible (`ouverte` ou `partielle_appreciations`).
    pub appreciations_ouvertes: bool,
    pub arrondi: String,
    pub devoirs: Vec<DevoirGrilleDto>,
    pub lignes: Vec<LigneGrilleDto>,
    /// Statistiques des moyennes de la matière sur la grille.
    pub stats: StatsDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreerDevoirGrilleBody {
    pub service_id: Uuid,
    pub periode_id: Uuid,
    pub titre: String,
    pub date_devoir: NaiveDate,
    pub coef: f64,
    pub sur: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaisieResultatBody {
    pub eleve_id: Uuid,
    pub statut: String,
    pub valeur: Option<f64>,
}

/// Saisie groupée sur un devoir : seulement les cellules modifiées.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaisieGrilleBody {
    pub resultats: Vec<SaisieResultatBody>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefusSaisieDto {
    pub eleve_id: Uuid,
    pub motif: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RapportSaisieDto {
    pub enregistres: u32,
    pub inchanges: u32,
    pub refuses: Vec<RefusSaisieDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorrigerNoteBody {
    pub eleve_id: Uuid,
    pub statut: String,
    pub valeur: Option<f64>,
    pub motif: String,
}

// ───────────────────────────── Vue classe ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatiereColonneDto {
    pub matiere_id: Uuid,
    pub libelle: String,
    pub coef: f64,
    pub stats: StatsDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LigneClasseDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Même ordre que `VueClasseDto::matieres`.
    pub moyennes: Vec<Option<f64>>,
    pub moyenne_generale: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VueClasseDto {
    pub classe_id: Uuid,
    pub classe_code: String,
    pub periode: PeriodeNotesDto,
    pub arrondi: String,
    pub matieres: Vec<MatiereColonneDto>,
    pub lignes: Vec<LigneClasseDto>,
    pub stats_generale: StatsDto,
}

// ───────────────────────────── Appréciations ─────────────────────────────

/// Appréciation de matière (`matiere_id`) ou générale du professeur principal (`None`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppreciationBody {
    pub eleve_id: Uuid,
    pub periode_id: Uuid,
    pub matiere_id: Option<Uuid>,
    pub texte: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppreciationDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub periode_id: Uuid,
    pub matiere_id: Option<Uuid>,
    pub texte: String,
    /// Alerte EVA-06 : matières avec moyenne mais sans appréciation (générale seulement).
    pub matieres_sans_appreciation: Vec<String>,
}

// ───────────────────────────── Conseil de classe ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreerConseilBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    pub jour: NaiveDate,
    pub heure: NaiveTime,
    pub lieu: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConseilDto {
    pub id: Uuid,
    pub classe_id: Option<Uuid>,
    pub classe: String,
    pub periode_id: Option<Uuid>,
    pub periode_libelle: String,
    pub jour: NaiveDate,
    pub heure: NaiveTime,
    pub lieu: String,
    pub statut: String,
}

/// Avis du conseil sur un vœu (ORI-02) et réponse de la famille (ORI-03).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoeuAvisDto {
    pub voeu_id: Uuid,
    /// Avis du conseil (masqué aux familles avant la publication du bulletin).
    pub avis_id: Option<Uuid>,
    pub rang: i16,
    pub filiere_libelle: String,
    pub avis: Option<String>,
    pub motivation: String,
    pub reponse_famille: Option<String>,
}

/// Décision du conseil pour un élève (EVA-09). Mentions et décisions [H].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionConseilDto {
    pub appreciation: String,
    pub mention: Option<String>,
    pub decision_code: Option<String>,
    pub avis_orientation: Option<String>,
    pub decided_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreparationEleveDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub moyenne_generale: Option<f64>,
    /// Matières avec moyenne mais sans appréciation du professeur.
    pub appreciations_manquantes: Vec<String>,
    pub appreciation_generale: Option<String>,
    /// `None` : non communiqué (l'acteur ne suit pas l'élève en vie scolaire).
    pub absences: Option<i64>,
    pub absences_non_justifiees: Option<i64>,
    pub retards: Option<i64>,
    /// `None` : non communiqué (sans `suivi.eleve` sur l'élève).
    pub sanctions: Option<i64>,
    pub decision: Option<DecisionConseilDto>,
    pub voeux: Vec<VoeuAvisDto>,
}

/// Tableau de préparation du conseil (EVA-08), calculé à la demande.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreparationConseilDto {
    pub conseil: ConseilDto,
    pub periode: Option<PeriodeNotesDto>,
    pub arrondi: String,
    pub moyenne_classe: Option<f64>,
    pub appreciations_manquantes: u32,
    pub appreciations_generales_manquantes: u32,
    /// L'acteur peut saisir les décisions (direction ou professeur principal).
    pub peut_decider: bool,
    /// Mentions que l'établissement ne propose pas (codes).
    #[serde(default)]
    pub mentions_ecartees: Vec<String>,
    /// La décision (passage, redoublement, orientation) est réservée à la direction, et l'acteur n'en est pas.
    #[serde(default)]
    pub decision_reservee: bool,
    /// Instant de la dernière décision enregistrée (élèves partis compris) : à renvoyer dans [`TenirConseilBody`].
    /// Donné seulement à qui peut décider.
    #[serde(default)]
    pub decisions_le: Option<DateTime<Utc>>,
    pub eleves: Vec<PreparationEleveDto>,
}

/// « Conseil tenu » : fige les décisions que l'acteur a sous les yeux.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TenirConseilBody {
    /// `PreparationConseilDto::decisions_le` au moment de l'affichage (`None` : aucune décision). Une décision
    /// enregistrée depuis par quelqu'un d'autre donne un conflit au lieu d'être figée sans avoir été lue.
    pub decisions_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionConseilBody {
    pub eleve_id: Uuid,
    pub appreciation: String,
    pub mention: Option<String>,
    pub decision_code: Option<String>,
    pub avis_orientation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvisVoeuBody {
    pub voeu_id: Uuid,
    pub avis: String,
    pub motivation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReponseFamilleBody {
    pub reponse: String,
}

// ───────────────────────────── Bilan de cycle ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComposanteNiveauDto {
    pub composante: String,
    pub niveau: i16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanCycleBody {
    pub eleve_id: Uuid,
    pub cycle: i16,
    pub composantes: Vec<ComposanteNiveauDto>,
    pub synthese: String,
    /// Composantes dites « non évaluables » (jamais imprimé), à la place d'un niveau.
    #[serde(default)]
    pub non_evaluables: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanCycleDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub cycle: i16,
    pub statut: String,
    pub synthese: String,
    pub composantes: Vec<ComposanteNiveauDto>,
    pub valide_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub non_evaluables: Vec<String>,
    #[serde(default)]
    pub version: i32,
    #[serde(default)]
    pub vise_le: Option<DateTime<Utc>>,
    /// Familles seulement : ma prise de connaissance de la version en cours.
    #[serde(default)]
    pub pris_connaissance: bool,
}

// ───────────────────────────── Bilan de fin de cycle (C4) ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanLigneDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub bilan_id: Option<Uuid>,
    /// `aucun`, `brouillon`, `valide` (arrêté) ou `vise`.
    pub statut: String,
    pub renseignees: i64,
    pub avis: i64,
    pub connaissances: i64,
    /// CMP-246 : (composante, niveau choisi ; vide : non évaluable). Une composante absente n'est pas renseignée.
    #[serde(default)]
    pub niveaux: Vec<(String, Option<i16>)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanClasseDto {
    /// Vide : la classe n'est pas en fin de cycle.
    pub cycle: Option<i16>,
    pub peut_viser: bool,
    pub lignes: Vec<BilanLigneDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanAvisDto {
    pub composante: String,
    pub auteur: String,
    pub niveau_suggere: Option<i16>,
    pub texte: String,
    pub de_moi: bool,
}

/// Élément récemment positionné dans une composante : un appui, jamais une valeur pré-remplie.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanAppuiDto {
    pub composante: String,
    pub element: String,
    pub niveau: String,
    pub le: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanDossierDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub cycle: i16,
    pub bilan: Option<BilanCycleDto>,
    /// (code, libellé) des huit composantes du socle.
    pub composantes: Vec<(String, String)>,
    pub avis: Vec<BilanAvisDto>,
    pub appuis: Vec<BilanAppuiDto>,
    pub connaissances: Vec<String>,
    pub peut_saisir: bool,
    pub peut_arreter: bool,
    pub peut_viser: bool,
    /// CMP-164 : proposition calculée sur l'année, à côté du choix, jamais pré-cochée.
    #[serde(default)]
    pub propositions: Vec<BilanPropositionDto>,
    /// CMP-248 : appuis demandés à des collègues.
    #[serde(default)]
    pub demandes: Vec<BilanDemandeDto>,
    /// Collègues qui enseignent à la classe (pour demander un appui ; vide si l'on ne suit pas la classe).
    #[serde(default)]
    pub collegues: Vec<(Uuid, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanPropositionDto {
    pub composante: String,
    pub niveau: i16,
    pub explication: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanDemandeDto {
    pub composante: String,
    pub destinataire: String,
    pub echeance: chrono::NaiveDate,
    pub repondue: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemandeAppuiBody {
    pub composante: String,
    pub user_id: Uuid,
    pub echeance: chrono::NaiveDate,
}

/// CMP-254 : visa en lot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisaLotDto {
    pub vises: u32,
    /// (élève, motif d'exclusion).
    pub exclus: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvisBilanBody {
    pub composante: String,
    pub niveau_suggere: Option<i16>,
    pub texte: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouvrirBilanBody {
    pub motif: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnaissancePapierBody {
    pub signataire: String,
}

// ───────────────────────────── Bulletins ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletinLigneDto {
    pub matiere: String,
    pub coef: f64,
    pub moyenne: Option<f64>,
    /// Moyenne de l'année dans la matière (bulletin de la dernière période).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moyenne_annuelle: Option<f64>,
    pub moyenne_classe: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub appreciation: Option<String>,
    /// Présentation réglable : absents des bulletins générés avant elle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub professeur: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regroupement: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evolution: Option<f64>,
    /// Éléments du programme travaillés sur la période, saisis par le professeur.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<String>,
    /// Synthèse de compétences validée par le professeur pour la période (« Maîtrise satisfaisante »).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synthese: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletinConseilDto {
    pub appreciation: String,
    pub mention: Option<String>,
    pub decision_code: Option<String>,
    pub avis_orientation: Option<String>,
}

/// Instantané figé d'un bulletin : tout ce que le PDF affiche, et rien d'autre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletinContenuDto {
    pub etablissement: String,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub classe: String,
    pub periode_code: String,
    pub periode_libelle: String,
    pub date_debut: NaiveDate,
    pub date_fin: NaiveDate,
    pub arrondi: String,
    pub lignes: Vec<BulletinLigneDto>,
    pub moyenne_generale: Option<f64>,
    pub moyenne_generale_classe: Option<f64>,
    pub appreciation_generale: Option<String>,
    pub conseil: Option<BulletinConseilDto>,
    pub absences: i64,
    pub absences_non_justifiees: i64,
    pub retards: i64,
    pub version: i32,
    pub motif: Option<String>,
    /// Présentation figée à la génération. `None` : bulletin antérieur aux réglages (ancienne mise en page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation: Option<crate::bulletin_reglages::PresentationBulletinDto>,
    /// Rubriques hors notes, figées à la génération ; chacune est vide quand il n'y a rien à montrer.
    #[serde(default, skip_serializing_if = "RubriquesBulletinDto::est_vide")]
    pub rubriques: RubriquesBulletinDto,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RubriquesBulletinDto {
    pub projets: Vec<ProjetBulletinDto>,
    pub stages: Vec<StageBulletinDto>,
    pub attestations: Vec<String>,
    /// Imprimés sur le seul exemplaire de la famille.
    pub accompagnements: Vec<String>,
    pub bilan_cycle: Option<BilanCycleBulletinDto>,
}

impl RubriquesBulletinDto {
    pub fn est_vide(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjetBulletinDto {
    pub genre: String,
    pub intitule: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageBulletinDto {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub lieu: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilanCycleBulletinDto {
    pub cycle: String,
    /// (domaine du socle, niveau de maîtrise en mots).
    pub domaines: Vec<(String, String)>,
}

/// Une version de bulletin (`genere`, `publie`, `remplace`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletinDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub periode_id: Uuid,
    pub version: i32,
    pub statut: String,
    pub empreinte: String,
    pub genere_le: DateTime<Utc>,
    pub publie_le: Option<DateTime<Utc>>,
    pub motif: Option<String>,
    /// Faux quand l'établissement ne reçoit pas les demandes d'explication en ligne : le bouton est masqué.
    #[serde(default = "explication_ouverte")]
    pub explication_possible: bool,
}

fn explication_ouverte() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletinDetailDto {
    pub bulletin: BulletinDto,
    pub contenu: BulletinContenuDto,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenererBulletinsBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    /// Obligatoire quand une version existe déjà (régénération après correction).
    pub motif: Option<String>,
    /// R-B13 : un conseil prévu et pas encore tenu bloque la génération, sauf choix explicite.
    #[serde(default)]
    pub sans_conseil: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PublierBulletinsBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RapportBulletinsDto {
    /// Versions créées ou publiées par l'opération.
    pub bulletins: Vec<BulletinDto>,
    /// Élèves dont le bulletin était déjà à jour (aucune nouvelle version).
    pub inchanges: u32,
    /// V3c (M4) : alertes pour la direction (jamais pour les familles) : évaluations de la période **jamais publiées**
    /// (leurs résultats ne sont pas dans les moyennes imprimées), une ligne par évaluation (titre, date).
    #[serde(default)]
    pub alertes: Vec<String>,
    /// Génération : aucun conseil **tenu** pour la classe et la période, donc bulletins sans rubrique du conseil (BD2).
    /// Une information pour l'écran, jamais un blocage.
    #[serde(default)]
    pub conseil_non_tenu: bool,
}

// ───────────────────────────── Consultation famille / élève ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleveEvaluationDto {
    pub titre: String,
    pub date_devoir: NaiveDate,
    pub coef: f64,
    pub sur: f64,
    pub statut: String,
    pub valeur: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleveMatiereDto {
    pub matiere_id: Uuid,
    pub matiere_libelle: String,
    pub moyenne: Option<f64>,
    pub moyenne_classe: Option<f64>,
    pub evaluations: Vec<ReleveEvaluationDto>,
}

/// Relevé d'un élève pour une période : **seulement les évaluations publiées**.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleveEleveDto {
    pub eleve_id: Uuid,
    pub periode: PeriodeNotesDto,
    pub arrondi: String,
    pub matieres: Vec<ReleveMatiereDto>,
    pub moyenne_generale: Option<f64>,
}

// ───────────────────────────── Exports ─────────────────────────────

/// Fichier de livret (LSU, LSL) et avertissement [NV] à afficher avant tout usage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportLivretDto {
    pub id: Uuid,
    pub format: String,
    pub nom_fichier: String,
    pub contenu: String,
    pub avertissement: String,
    pub anomalies: Vec<String>,
    pub nb_eleves: u32,
    pub empreinte: String,
}

// ───────────────────────── Demande d'explication sur un bulletin (socle 23, BUL-260) ─────────────────────────

/// Une demande d'explication sur une appréciation ou une mention d'un bulletin publié.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemandeExplicationSaisieDto {
    /// `appreciation`, `mention`, `moyenne` ou `autre`.
    pub cible: String,
    /// Matière concernée (facultative, 120 caractères au plus).
    #[serde(default)]
    pub matiere: Option<String>,
    /// Le message (1 à 1000 caractères, sans information de santé).
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemandeExplicationDto {
    pub id: Uuid,
    pub bulletin_id: Uuid,
    pub eleve_id: Uuid,
    pub cible: String,
    pub matiere: Option<String>,
    pub message: String,
    /// `ouverte` ou `repondue`.
    pub etat: String,
    pub reponse: Option<String>,
    pub repondu_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

/// Une demande à traiter par le personnel : la demande et l'élève concerné.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DemandeATraiterDto {
    pub demande: DemandeExplicationDto,
    pub eleve_nom: String,
    pub eleve_prenom: String,
}

/// La réponse du personnel (1 à 1500 caractères).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReponseDemandeDto {
    pub reponse: String,
}
