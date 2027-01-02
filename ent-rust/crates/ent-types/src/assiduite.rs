//! Assiduité (socle 12, lots AS14a à AS14c) : types JSON de l'appel v2, des épisodes d'absence, des
//! justificatifs, des avis aux familles et de la vue de la famille.
//!
//! Le JSON est **identique** à celui qu'`ent-api` produit (`ent-db::assiduite_as2`, `_as3`, `_as5`) : mêmes
//! noms de champs. Types de **lecture** pour l'essentiel (les champs inconnus sont ignorés) ; les corps
//! d'écriture ne portent que ce que le serveur accepte. Les états restent des chaînes (`"present"`,
//! `"a_qualifier"`…) ; leur affichage est dans `ent-web-app`. **Aucun motif libre ni note interne** ne figure
//! dans les types destinés au professeur ou à la famille (R-AS21, R-AS22).

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ─── Appel v2 (AS2) ──────────────────────────────────────────────────────────────────────────

/// Ligne d'un appel : jamais de motif.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAppelV2Dto {
    pub eleve_id: Uuid,
    pub etat: String,
    pub minutes_retard: Option<i32>,
    pub lieu_code: Option<String>,
    /// Pré-remplie par une situation connue (déclaration, sortie, localisation…).
    pub pre_remplie: bool,
    /// Libellé court de la situation (« prévenu », « en sortie »…), sans motif.
    pub libelle_court: Option<String>,
    pub version: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eleve_label: Option<String>,
    pub arrivee_vs_attendue: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecapAppelDto {
    pub presents: i64,
    pub absents: i64,
    pub absents_prevenus: i64,
    pub retards: i64,
    pub localises: i64,
    pub attendus_ailleurs: i64,
    pub dispenses: i64,
    pub non_pointes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelV2Dto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub classe: String,
    pub type_activite: String,
    /// `en_cours`, `neutralise` (séance non assurée) ou un état d'appel validé.
    pub etat: String,
    /// `tous_presents` (défaut) ou `presents_seulement`.
    pub mode_pointage: String,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub creneau_id: Option<Uuid>,
    pub matiere_libelle: Option<String>,
    pub delegue_a: Option<Uuid>,
    pub lignes: Vec<LigneAppelV2Dto>,
    pub recapitulatif: RecapAppelDto,
    /// « à 15 h 35 » : cours pas commencé, confirmation à demander avant de valider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cours_a_venir: Option<String>,
    /// Consignes de protection entre deux élèves de la feuille (« ne pas placer A et B ensemble »).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consignes: Vec<String>,
}

/// Corps de `POST /appels/{id}/v2/lot` : la feuille du web part en une fois, avec « Appel fait ».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotFeuilleBody {
    pub lignes: Vec<PointerLigneBody>,
    #[serde(default)]
    pub confirme_non_pointes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchecLigneDto {
    pub eleve_id: Uuid,
    pub message: String,
}

/// Réponse : `valide` seulement si toutes les lignes sont enregistrées **et** l'appel validé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotFeuilleDto {
    pub valide: bool,
    #[serde(default)]
    pub echecs: Vec<EchecLigneDto>,
    /// Refus de la validation alors que les lignes sont enregistrées.
    #[serde(default)]
    pub refus_validation: Option<String>,
}

/// Corps de `POST /appels/{id}/v2/lignes`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerLigneBody {
    pub eleve_id: Uuid,
    /// `present`, `absent`, `retard`, `localise`, `present_dispense`.
    pub etat: String,
    /// Minutes de retard (obligatoire à l'écran pour un retard).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lieu_code: Option<String>,
}

/// Corps de `POST /appels/{id}/v2/valider`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValiderAppelBody {
    /// Confirme que les élèves non pointés (mode « présents seulement ») deviennent absents.
    pub confirme_non_pointes: bool,
}

/// Corps de `POST /appels/{id}/v2/corrections`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrigerLigneBody {
    pub eleve_id: Uuid,
    pub etat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lieu_code: Option<String>,
    /// `erreur_saisie`, `billet_entree`, `oubli`, `correction_vie_scolaire`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif_texte: Option<String>,
    /// Version de la ligne lue : conflit si elle a changé depuis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_base: Option<i32>,
}

/// Une ligne de l'historique d'un pointage (ajout seul).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoLigneDto {
    pub version: i32,
    pub etat_avant: Option<String>,
    pub etat_apres: String,
    pub minutes: Option<i32>,
    pub lieu_code: Option<String>,
    pub auteur_id: Option<Uuid>,
    pub canal: String,
    pub motif_code: Option<String>,
    pub motif_texte: Option<String>,
    pub cree_le: DateTime<Utc>,
}

/// Incohérence entre l'appel et une situation connue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncoherenceV2Dto {
    pub eleve_id: Uuid,
    pub code: String,
}

/// Situation connue (sans le texte libre).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SituationDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nature: String,
    pub debut_jour: NaiveDate,
    pub debut_heure: Option<NaiveTime>,
    pub fin_jour: NaiveDate,
    pub fin_heure: Option<NaiveTime>,
    pub heure_arrivee_prevue: Option<NaiveTime>,
    pub source: String,
    pub lieu_code: Option<String>,
    pub etat: String,
}

// ─── Épisodes, qualification, justificatifs (AS3) ────────────────────────────────────────────────

/// Séance d'un épisode (horaires figés au constat).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceEpisodeDto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub kind: String,
    pub periode: Option<String>,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub prevenue: bool,
    pub retiree: bool,
}

/// Épisode d'absence vu par la vie scolaire (`absences.lire_motif`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EpisodeDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eleve_label: Option<String>,
    pub jour_debut: NaiveDate,
    pub jour_fin: NaiveDate,
    /// `ouvert`, `a_qualifier`, `qualifie`, `retire`.
    pub etat: String,
    pub qualification: String,
    pub nature_code: Option<String>,
    pub motif_id: Option<Uuid>,
    pub prevenue: bool,
    pub source: String,
    pub libelle_famille_code: Option<String>,
    pub version: i32,
    pub seances: Vec<SeanceEpisodeDto>,
    pub justificatifs: i64,
    pub propositions_en_attente: i64,
    #[serde(default)]
    pub textes: Vec<String>,
    #[serde(default)]
    pub note_interne: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatEpisodeDto {
    pub etat: String,
    pub qualification: String,
    pub origine: String,
    pub auteur_id: Option<Uuid>,
    pub motif_code: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionDto {
    pub id: Uuid,
    pub absence_id: Uuid,
    pub qualification: String,
    pub note: Option<String>,
    pub proposee_par: Uuid,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetailEpisodeDto {
    pub episode: EpisodeDto,
    pub historique: Vec<EtatEpisodeDto>,
    pub propositions: Vec<PropositionDto>,
}

/// Une classe de la feuille d'appel de secours (AS-197) : le strict nécessaire pour appeler sur papier.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeuilleSecoursClasseDto {
    pub classe: String,
    /// « 08:00-09:00 Mathématiques ».
    pub seances: Vec<String>,
    pub eleves: Vec<String>,
}

/// Mission de représentation d'un élève délégué (AS-168) : ni absence, ni au bulletin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarerMissionBody {
    pub eleve_id: Uuid,
    pub jour: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    /// Instance ou réunion (conseil de classe, CVL, CA…), lue par la vie scolaire seulement.
    #[serde(default)]
    pub instance: Option<String>,
}

/// Mission telle que l'élève et sa famille la voient (AS-250) : une « instance », sans détail.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionDelegueDto {
    pub jour: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
}

/// Vue de classe du professeur principal (AS-237) : des comptes par élève, aucun motif.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneMaClasseDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub classe: String,
    /// Demi-journées d'absence de l'année scolaire.
    pub demi_journees: i64,
    pub non_justifiees: i64,
    pub retards: i64,
    /// Demi-journées des 30 derniers jours, et des 30 jours d'avant (tendance).
    pub recentes: i64,
    pub precedentes: i64,
}

/// Page de la classe du professeur principal : les absences et retards du jour. `visible` est faux (et la liste
/// vide) à qui n'est pas professeur principal de cette classe, ou si l'établissement a fermé cette vue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseJourDto {
    pub visible: bool,
    pub jour: NaiveDate,
    pub lignes: Vec<LigneClasseJourDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneClasseJourDto {
    pub eleve_id: Uuid,
    pub nom: String,
    /// « matin », « après-midi » ou des heures ; vide pour un simple retard.
    pub absences: Vec<String>,
    pub retards: Vec<String>,
    /// « À régulariser », « Excusée » ou « Non justifiée » ; `None` pour un simple retard.
    pub etat: Option<String>,
    pub motif: Option<String>,
    /// Un motif existe mais il est de santé ou réservé à la vie scolaire.
    pub motif_masque: bool,
    pub demi_journees: i64,
    pub non_justifiees: i64,
    pub recentes: i64,
}

/// Vue du professeur (R-AS21) : seulement l'état de régularisation, aucun motif.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeVueProfesseurDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub jour_debut: NaiveDate,
    pub jour_fin: NaiveDate,
    /// `a_regulariser` ou `regularisee`.
    pub regularisation: String,
    #[serde(default)]
    pub eleve_nom: String,
}

/// Vue de la famille ou de l'élève majeur : libellé à liste fermée, jamais la note interne (R-AS22).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeVueFamilleDto {
    pub id: Uuid,
    pub jour_debut: NaiveDate,
    pub jour_fin: NaiveDate,
    pub prevenue: bool,
    /// Vrai tant que l'épisode attend une décision : la famille peut déposer un justificatif.
    pub a_justifier: bool,
    pub libelle: String,
    pub libelle_code: Option<String>,
}

/// Corps de `POST /assiduite/episodes/{id}/qualification`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualifierEpisodeBody {
    /// `reputee_legitime`, `excuse_valable`, `non_valable`, `sans_motif`.
    pub qualification: String,
    pub version: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nature_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub libelle_famille_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_interne: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposition_id: Option<Uuid>,
}

/// Corps de `POST /assiduite/episodes/masse[/apercu]`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionMasseBody {
    pub absence_ids: Vec<Uuid>,
    pub qualification: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub libelle_famille_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_interne: Option<String>,
    /// Empreinte rendue par l'aperçu ; absente pour demander l'aperçu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empreinte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuMasseDto {
    pub retenus: Vec<Uuid>,
    /// `(épisode, raison codée)`.
    pub ecartes: Vec<(Uuid, String)>,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanMasseDto {
    pub qualifies: Vec<Uuid>,
}

/// Justificatif tel que rendu : jamais le nom d'origine ni la clé d'objet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JustificatifDto {
    pub id: Uuid,
    pub absence_id: Uuid,
    /// `texte`, `piece`, `vu_non_conserve`.
    pub presente: String,
    pub medical: bool,
    pub mime: Option<String>,
    pub taille_octets: Option<i64>,
    pub depose_qualite: String,
    pub conserve_jusqu_au: Option<NaiveDate>,
    pub cree_le: DateTime<Utc>,
    pub detruit_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub texte: Option<String>,
}

/// Corps de `POST /assiduite/episodes/{id}/justificatifs` (texte seul ou pièce).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerJustificatifBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texte: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medical: Option<bool>,
    #[serde(default)]
    pub vu_non_conserve: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienJustificatifDto {
    pub url: String,
    pub expires_at: i64,
}

/// Une lecture d'une pièce justificative (journal réservé à qui peut lire le médical).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LectureJustificatifDto {
    pub justificatif_id: Uuid,
    pub lecteur_user_id: Uuid,
    pub lecteur: String,
    pub medical: bool,
    pub quand: DateTime<Utc>,
}

/// Motif d'établissement (le service ne rend à la famille que les motifs actifs et visibles).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifAsdDto {
    pub id: Uuid,
    pub code: String,
    pub nature_code: String,
    pub libelle: String,
    pub libelle_famille: Option<String>,
    pub visible_famille: bool,
    pub actif: bool,
    #[serde(default)]
    pub piece_demandee: bool,
    #[serde(default)]
    pub sans_piece_jours: i16,
}

/// Nature de motif (liste fermée dont les cinq motifs de L131-8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NatureMotifDto {
    pub code: String,
    pub libelle: String,
    pub legitime_l131_8: bool,
    pub medical: bool,
    pub ordre: i16,
}

// ─── Règle d'assiduité datée (AS1) ───────────────────────────────────────────────────────────

/// Version de la règle d'assiduité : lue (`GET /assiduite/regle-en-vigueur`) et renvoyée, datée, à
/// `POST /assiduite/regles` (les champs en trop sont ignorés par le serveur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleAsdDto {
    pub valide_du: NaiveDate,
    /// `"une_seance"`, `"minutes"` ou `"entiere"`.
    pub definition_demi_journee: String,
    pub seuil_minutes: i32,
    pub heure_coupure: NaiveTime,
    pub type_mois: String,
    #[serde(default)]
    pub profil_id: Option<Uuid>,
    pub seuil_signalement_demi_journees: i32,
    pub delai_consolidation_min: i32,
    pub delai_verification_min: i32,
    pub rythme_relance: String,
    pub seuil_retard_absence_pct: i32,
    pub seuil_absences_repetees: i32,
    pub seuil_retards: i32,
}

// ─── Information des familles (AS5) ──────────────────────────────────────────────────────────────

/// Avis par demi-journée (registre `ent_asd_avis_demi_journee`) : prévu, parti, démenti.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisDemiJourneeDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub jour: NaiveDate,
    /// `matin` ou `apres_midi`.
    pub periode: String,
    pub generation: i16,
    /// `en_attente`, `parti`, `annule`, `dementi`… (chaîne du serveur).
    pub statut: String,
    pub cause_code: Option<String>,
    pub avis_id: Uuid,
    pub dementi_avis_id: Option<Uuid>,
    /// État de l'avis dans le moteur (`planifie`, `en_cours`, `termine`, `annule`).
    pub avis_statut: String,
}

/// Réglages d'information des familles (lecture).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamFamilleDto {
    pub delai_consolidation_min: i16,
    pub rythme_relance: String,
    pub avis_demi_journee_actif: bool,
    pub decision_active: bool,
    pub relance_active: bool,
}

/// Épisode « sans réponse » (J+5) ou à proposer « sans motif » (J+8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeSansReponseDto {
    pub absence_id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_nom: String,
    pub jour_debut: NaiveDate,
    pub jour_fin: NaiveDate,
    pub derniere_etape: String,
    pub courrier_en_cours: bool,
}

/// Pause des relances d'absence d'un élève, en cours ou terminée depuis peu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PauseRelanceDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub du: NaiveDate,
    pub jusqu_au: NaiveDate,
    pub motif: String,
    pub terminee: bool,
}

/// Ce que la famille voit de ses contacts avec la vie scolaire (jamais la note, ni l'auteur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommunicationFamilleDto {
    /// `contact` ou `courrier`.
    pub type_communication: String,
    pub canal: String,
    pub cree_le: DateTime<Utc>,
}

// ─── Accueil (AS-216) ────────────────────────────────────────────────────────────────────────────

/// Ce que l'accueil sait d'un élève à l'instant : jamais un motif, jamais un texte libre.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SituationAccueilDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_label: Option<String>,
    /// En sortie, en voyage, en mission… : attendu ailleurs aujourd'hui.
    pub en_sortie: bool,
    /// Une absence ou un retard a été annoncé par la famille.
    pub prevenu: bool,
    pub heure_arrivee_prevue: Option<NaiveTime>,
    /// Localisé à l'infirmerie, à la vie scolaire, au CDI… (lieu codé).
    pub lieu_code: Option<String>,
    /// Absent à l'appel de ce matin.
    pub absent_ce_matin: bool,
}

// ─── Dossier d'assiduité d'un élève (AS14d) ──────────────────────────────────────────────────────

/// Corps de `POST /assiduite/episodes/{id}/requalification` : le motif codé est obligatoire.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequalifierEpisodeBody {
    pub qualification: String,
    pub version: i32,
    /// `erreur_de_saisie`, `nouvelle_piece`, `decision_direction`, `changement_de_nature`, `autre`.
    pub motif_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nature_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub libelle_famille_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_interne: Option<String>,
}

/// Contact tracé avec une famille (`GET /assiduite/eleves/{id}/contacts`, `assiduite.suivre`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub absence_id: Option<Uuid>,
    /// `telephone`, `sms`, `courriel`, `rencontre`, `courrier`.
    pub canal: String,
    /// Sens du contact (sortant ou entrant), chaîne du serveur.
    pub sens: String,
    /// `joint`, `message_laisse`, `ne_repond_pas`, `numero_faux`, `envoye`, `rencontre_faite`.
    pub issue: String,
    #[serde(default)]
    pub note_interne: Option<String>,
    pub cree_le: DateTime<Utc>,
}

/// Courrier préparé pour une famille (`GET /assiduite/eleves/{id}/courriers`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourrierDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub absence_id: Option<Uuid>,
    /// `relance_absence`, `avis_absence`, `autre`.
    pub nature: String,
    /// `prepare`, `valide`, `poste`, `abandonne`.
    pub statut: String,
    pub prepare_le: DateTime<Utc>,
    pub valide_le: Option<DateTime<Utc>>,
    pub poste_le: Option<DateTime<Utc>>,
    pub abandon_code: Option<String>,
}

/// Courrier à décider ou à poster (`GET /assiduite/courriers`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourrierAFaireDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature: String,
    /// `prepare` ou `valide`.
    pub statut: String,
    pub prepare_le: DateTime<Utc>,
}

/// Numéro signalé faux, à corriger (`GET /assiduite/contacts/numeros-faux`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumeroFauxDto {
    pub contact_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub personne_nom: Option<String>,
    pub cree_le: DateTime<Utc>,
}

/// Rectification postérieure à l'arrêt d'un mois (`GET /assiduite/mois/{mois}/rectifications`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectificationDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub mois: NaiveDate,
    pub avant_demi_journees: i32,
    pub avant_non_justifiees: i32,
    pub apres_demi_journees: i32,
    pub apres_non_justifiees: i32,
    /// `recalcul`, `requalification`, `correction_appel`, `neutralisation`, `calendrier`.
    pub cause: String,
    pub touche_signalement: bool,
    pub cree_le: DateTime<Utc>,
    pub vue_par: Option<Uuid>,
}

// ─── Tableau de bord de la vie scolaire (AS6 + AS14b-bis) ──────────────────────────────────────

/// Une ligne de la file du matin (`GET /assiduite/file-du-matin`). Ni motif, ni note interne, ni texte libre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntreeFileDto {
    pub cle: String,
    /// `urgence` · `non_arrivee` · `apres_presence` · `non_jointe` · `sans_nouvelles` · `appel_non_fait` ·
    /// `incoherence`.
    pub categorie: String,
    #[serde(default)]
    pub raisons: Vec<String>,
    /// 1 (le plus urgent) à 9 : calculé par le serveur (`niveau_de`).
    pub niveau: u8,
    pub rang: u32,
    pub eleve_id: Option<Uuid>,
    pub nom: Option<String>,
    pub prenom: Option<String>,
    pub classe: Option<String>,
    pub mineur: Option<bool>,
    pub vigilance: bool,
    pub depuis: Option<NaiveTime>,
    pub minutes_depuis: Option<i64>,
    pub nb_seances: Option<i64>,
    pub absence_id: Option<Uuid>,
    pub alerte_id: Option<Uuid>,
    pub creneau_id: Option<Uuid>,
    pub classe_seance: Option<String>,
    pub intervenant_user_id: Option<Uuid>,
    pub detail_code: Option<String>,
    pub contacts_joints: i64,
    pub contacts_sans_succes: i64,
    pub pris_par: Option<Uuid>,
    pub pris_jusqua: Option<DateTime<Utc>>,
    /// Autres élèves de la file qui ont un responsable en commun.
    #[serde(default)]
    pub meme_famille: Vec<String>,
}

/// Élève sous vigilance (`GET /assiduite/vigilances`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VigilanceDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub pose_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileDuMatinDto {
    pub jour: NaiveDate,
    pub heure_locale: NaiveTime,
    pub entrees: Vec<EntreeFileDto>,
    #[serde(default)]
    pub compteurs: std::collections::BTreeMap<String, i64>,
    /// Classes dont la personne est CPE référent ce jour-là ; vide : elle voit tout.
    #[serde(default)]
    pub mes_classes: Vec<String>,
}

/// Un élève exclu de cours ce jour, arrivée non confirmée (`GET /assiduite/exclus-du-jour`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExcluDuJourDto {
    pub appel_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub mineur: bool,
    pub depuis: NaiveTime,
    pub minutes_depuis: i64,
    /// Déjà dans le bandeau « Urgent » (au moins 10 minutes sans arrivée).
    pub urgent: bool,
    pub creneau_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExclusDuJourDto {
    pub heure_locale: NaiveTime,
    pub exclus: Vec<ExcluDuJourDto>,
}

/// Disposition d'un panneau : la position dans la liste est le rang.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencePanneauDto {
    pub panneau: String,
    pub replie: bool,
    pub masque: bool,
}

/// `GET /assiduite/tableau/configuration` : heure de bascule de l'établissement (heure locale) et disposition de
/// l'utilisateur (`None` = automatique).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigTableauDto {
    pub heure_bascule: NaiveTime,
    pub preference: Option<Vec<PreferencePanneauDto>>,
}

/// Une activité hors cours et son appel : élément de `GET /assiduite/activites-appelees` et corps du `PUT`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiviteAppeleeDto {
    /// `permanence`, `etude`, `cdi`, `demi_pension` ou `accompagnement`.
    pub type_activite: String,
    pub active: bool,
    /// Un professeur n'y ouvre un appel qu'avec ses propres élèves (sans effet sur l'accompagnement).
    pub reserve_vie_scolaire: bool,
}

/// Corps de `PUT /assiduite/tableau/heure-bascule` et sa réponse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeureBasculeBody {
    pub heure: NaiveTime,
}

/// Corps de `PUT /assiduite/tableau/preference`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferenceTableauBody {
    pub panneaux: Vec<PreferencePanneauDto>,
}

/// Alerte de la vie scolaire (réponse de « je prends » et de « traiter »).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlerteDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub kind: String,
    pub statut: String,
    pub pris_par: Option<Uuid>,
    pub pris_jusqua: Option<DateTime<Utc>>,
    pub cloture_code: Option<String>,
}

/// Réponse de « prévenir maintenant ».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatPrevenirDto {
    pub deja_fait: bool,
    pub destinataires: usize,
    pub sans_destinataire: bool,
}

/// Corps de `POST /assiduite/contacts` (trace d'un contact avec la famille ; note interne jamais visible d'elle).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TracerContactBody {
    pub eleve_id: Uuid,
    pub absence_id: Option<Uuid>,
    pub canal: String,
    pub issue: String,
}
