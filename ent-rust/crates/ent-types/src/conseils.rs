//! Types JSON du socle 23, lot B1 « conseils de classe : modèle et planification ».
//!
//! Aucune règle ici : le serveur décide (droits, machine d'états, refus et avertissements). Aucune donnée d'élève
//! hors l'élève d'un invité « pour un cas » ; aucune mention ni appréciation n'entre dans ces types.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MentionTypeSaisieDto {
    pub code: String,
    pub libelle: String,
    /// `distinction` ou `mise_en_garde` (jamais « avertissement » ni « blâme » : sanctions, R. 511-13).
    pub nature: String,
    #[serde(default = "vrai")]
    pub imprimee: bool,
    #[serde(default)]
    pub ordre: i16,
    #[serde(default)]
    pub regle_moyenne_min: Option<f64>,
    #[serde(default)]
    pub regle_aucune_sous: Option<f64>,
    #[serde(default)]
    pub regle_absences_nj_max: Option<i16>,
}

fn vrai() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MentionTypeDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub imprimee: bool,
    pub ordre: i16,
    pub regle_moyenne_min: Option<f64>,
    pub regle_aucune_sous: Option<f64>,
    pub regle_absences_nj_max: Option<i16>,
    pub archivee: bool,
}

/// Un conseil à planifier. `debut` et `fin` sont des instants UTC ; l'heure locale de l'établissement sert aux
/// avertissements d'horaire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConseilSaisieDto {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    #[serde(default)]
    pub serie_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    #[serde(default)]
    pub fin: Option<DateTime<Utc>>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    pub president_user_id: Uuid,
    #[serde(default)]
    pub secretaire_user_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClasseDeSerieDto {
    pub classe_id: Uuid,
    pub debut: DateTime<Utc>,
    #[serde(default)]
    pub fin: Option<DateTime<Utc>>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
}

/// Une série (période, niveau) et les conseils de ses classes (BUL-105).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerieSaisieDto {
    pub periode_id: Uuid,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    pub libelle: String,
    pub president_user_id: Uuid,
    pub classes: Vec<ClasseDeSerieDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConseilReportDto {
    pub debut: DateTime<Utc>,
    #[serde(default)]
    pub fin: Option<DateTime<Utc>>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotifDto {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DelegationSaisieDto {
    /// Un conseil OU une série, jamais les deux.
    #[serde(default)]
    pub conseil_id: Option<Uuid>,
    #[serde(default)]
    pub serie_id: Option<Uuid>,
    pub delegue_user_id: Uuid,
    pub du: DateTime<Utc>,
    pub au: DateTime<Utc>,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticipantSaisieDto {
    pub user_id: Uuid,
    /// `president`, `pp`, `professeur`, `cpe`, `psyen`, `delegue_parents`, `delegue_eleves`, `invite_cas`, `secretaire`.
    pub role: String,
    /// Obligatoire pour `invite_cas` (l'invité n'accède qu'au point de cet élève, R-B6), interdit sinon.
    #[serde(default)]
    pub eleve_cas_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticipantDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub eleve_cas_id: Option<Uuid>,
    pub presence: String,
}

/// Avertissements de planification (code stable, jamais bloquants).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvertissementDto {
    /// `horaire_parents_delegues`, `peu_de_conseils`, `participant_en_conflit`.
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConseilDto {
    pub id: Uuid,
    pub serie_id: Option<Uuid>,
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
    pub salle_id: Option<Uuid>,
    pub president_user_id: Uuid,
    pub secretaire_user_id: Option<Uuid>,
    pub etat: String,
    pub version: i32,
    #[serde(default)]
    pub avertissements: Vec<AvertissementDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerieDto {
    pub id: Uuid,
    pub libelle: String,
    pub periode_id: Uuid,
    pub niveau_id: Option<Uuid>,
    pub conseils: Vec<ConseilDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TransitionDto {
    pub de: Option<String>,
    pub vers: String,
    pub par_user_id: Option<Uuid>,
    pub le: DateTime<Utc>,
    pub motif: Option<String>,
}

// ───────────────────────── Lot B2 : préparation du conseil ─────────────────────────

/// Dépôt d'un avis ou d'une note au président pour un élève (BUL-124, BUL-125). Le redéposer remplace le précédent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvisSaisieDto {
    pub eleve_id: Uuid,
    /// `avis` (lisible des acteurs du conseil) ou `note_president` (lisible de son auteur et du président seulement).
    pub nature: String,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvisDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub auteur_user_id: Uuid,
    pub nature: String,
    pub texte: String,
    pub modifie_le: DateTime<Utc>,
}

/// Marquage d'un élève « à discuter » (BUL-122) : un motif parmi une liste fermée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarquageSaisieDto {
    pub eleve_id: Uuid,
    pub motif_code: String,
}

/// Un élève à discuter : les motifs distincts et le nombre de personnes qui l'ont marqué. Jamais d'auteur ni de texte.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EleveADiscuterDto {
    pub eleve_id: Uuid,
    pub motifs: Vec<String>,
    pub nb_marqueurs: i64,
}

/// État de préparation d'un conseil (BUL-126) : des nombres, aucun contenu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtatPreparationDto {
    pub conseil_id: Uuid,
    pub etat: String,
    pub effectif: i64,
    pub eleves_avec_avis: i64,
    pub eleves_marques: i64,
    pub notes_au_president: i64,
    pub professeurs_convoques: i64,
    pub professeurs_sans_avis: i64,
}

// ───────────────────────── Lot B3 : la séance ─────────────────────────

/// Émargement d'un participant (BUL-135) : `present`, `distance`, `excuse` ou `absent`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EmargementDto {
    pub user_id: Uuid,
    pub presence: String,
    /// BUL-464 : la confidentialité a été rappelée et acceptée (délégués).
    #[serde(default)]
    pub confidentialite: bool,
}

/// Arrêt de l'examen d'un élève (BUL-139 à BUL-145) : tout est proposition du conseil, jamais décision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArretExamenDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub appreciation_conseil: Option<String>,
    /// `tres_favorable`, `favorable` ou `doit_faire_ses_preuves` (R-B12).
    #[serde(default)]
    pub avis_examen: Option<String>,
    /// `passage`, `redoublement` (avec son motif pédagogique), `orientation` ou `aucune`.
    #[serde(default)]
    pub proposition_nature: Option<String>,
    #[serde(default)]
    pub proposition_motif: Option<String>,
    /// Mentions retenues (0 à n), parmi les types actifs de l'établissement.
    #[serde(default)]
    pub mention_type_ids: Vec<Uuid>,
    /// Motif d'une modification d'un examen déjà arrêté (obligatoire alors).
    #[serde(default)]
    pub motif_modification: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExamenDto {
    pub eleve_id: Uuid,
    pub etat: String,
    pub appreciation_conseil: Option<String>,
    pub avis_examen: Option<String>,
    pub proposition_nature: Option<String>,
    pub proposition_motif: Option<String>,
    pub mention_type_ids: Vec<Uuid>,
    pub delegues_sortis: bool,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeleguesSortisDto {
    pub eleve_id: Uuid,
    pub sortis: bool,
}

/// Arrêt en lot des élèves « sans remarque » (BUL-147) : aucune appréciation, mention ni proposition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArretEnLotDto {
    pub eleve_ids: Vec<Uuid>,
}

// ───────────────────────── Lot B4 : procès-verbal et synthèse des délégués ─────────────────────────

/// Notes du procès-verbal (BUL-148) : jamais de cas individuel hors présence des délégués. Au moins un des deux textes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PvSaisieDto {
    #[serde(default)]
    pub texte_synthese: Option<String>,
    #[serde(default)]
    pub interventions_delegues: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PvDto {
    pub conseil_id: Uuid,
    /// `brouillon` ou `valide` (figé).
    pub etat: String,
    pub texte_synthese: Option<String>,
    pub interventions_delegues: Option<String>,
    pub valide_par: Option<Uuid>,
    pub valide_le: Option<DateTime<Utc>>,
    pub version: i32,
}

/// Une décision du conseil au procès-verbal : mentions et propositions, sans l'appréciation ni les échanges (§7.6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionPvDto {
    pub eleve_id: Uuid,
    pub mention_type_ids: Vec<Uuid>,
    pub proposition_nature: Option<String>,
    pub avis_examen: Option<String>,
}

/// Aperçu du procès-verbal à relire par le président (BUL-150) : séance, présences, décisions, notes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PvApercuDto {
    pub conseil_id: Uuid,
    pub debut: DateTime<Utc>,
    pub president_user_id: Uuid,
    pub presents: Vec<Uuid>,
    pub excuses: Vec<Uuid>,
    pub absents: Vec<Uuid>,
    pub decisions: Vec<DecisionPvDto>,
    pub pv: Option<PvDto>,
}

/// Compte rendu anonyme pour les délégués des parents (BUL-152) : aucune donnée individuelle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyntheseDelegueSaisieDto {
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SyntheseDelegueDto {
    pub conseil_id: Uuid,
    pub texte: String,
    pub valide_par: Option<Uuid>,
    pub valide_le: Option<DateTime<Utc>>,
    /// À renvoyer à la validation : le président valide ce qu'il a relu, pas une version plus récente.
    pub modifie_le: DateTime<Utc>,
}

// ───────────────────────── Écrans : accueil et fiche d'un conseil ─────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConseilResumeDto {
    pub id: Uuid,
    pub classe: String,
    pub periode: String,
    pub debut: DateTime<Utc>,
    /// `debut` à l'heure de l'établissement, pour l'affichage (`JJ/MM/AAAA HH:MM`).
    pub debut_local: String,
    pub salle: Option<String>,
    pub president: String,
    pub etat: String,
}

/// Page d'accueil des conseils. Les listes de choix ne sont remplies que pour qui planifie.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccueilConseilsDto {
    pub conseils: Vec<ConseilResumeDto>,
    pub peut_planifier: bool,
    pub peut_parametrer: bool,
    pub classes: Vec<ChoixDto>,
    pub periodes: Vec<ChoixDto>,
    pub salles: Vec<ChoixDto>,
    pub personnel: Vec<ChoixDto>,
    pub mentions: Vec<MentionTypeDto>,
    /// BUL-114 : séries des années passées, à reprendre.
    #[serde(default)]
    pub series_passees: Vec<ChoixDto>,
}

/// BUL-114 : reprendre la série d'une année passée, 52 semaines plus tard par année d'écart.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopieSerieDto {
    pub source_serie_id: Uuid,
    pub periode_id: Uuid,
    pub libelle: String,
    pub president_user_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopieSerieResultatDto {
    pub planifies: u32,
    /// Classes de la série reprise sans classe de même code cette année.
    pub classes_absentes: Vec<String>,
}

/// Planification saisie à l'heure de l'établissement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanifierBody {
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    pub jour: chrono::NaiveDate,
    pub heure: chrono::NaiveTime,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    pub president_user_id: Uuid,
    #[serde(default)]
    pub secretaire_user_id: Option<Uuid>,
}

/// BUL-105 : les conseils de plusieurs classes à la suite, le même jour, à partir d'une heure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerieLocaleBody {
    pub periode_id: Uuid,
    pub libelle: String,
    pub president_user_id: Uuid,
    pub jour: chrono::NaiveDate,
    pub heure: chrono::NaiveTime,
    /// Minutes entre deux débuts (15 à 240).
    pub intervalle_minutes: u32,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    /// Dans l'ordre de passage.
    pub classes: Vec<Uuid>,
}

/// Nombre de personnes convoquées (ou prévenues de l'annulation).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConvocationDto {
    pub personnes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReporterBody {
    pub jour: chrono::NaiveDate,
    pub heure: chrono::NaiveTime,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    pub motif: String,
}

/// `POST /conseils/{id}/seance/rouvrir` (BUL-170).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReouvertureDto {
    pub motif: String,
    /// 48 h par défaut.
    #[serde(default)]
    pub heures: Option<i64>,
    pub eleve_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DelegationBody {
    pub delegue_user_id: Uuid,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticipantNommeDto {
    pub user_id: Uuid,
    pub nom: String,
    pub role: String,
    pub presence: String,
    #[serde(default)]
    pub confidentialite_acceptee: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EleveConseilDto {
    pub eleve_id: Uuid,
    pub nom: String,
    /// Moyenne générale de la période, telle que la classe la calcule (absente si aucune note publiée).
    pub moyenne_generale: Option<f64>,
    pub absences: i64,
    pub absences_non_justifiees: i64,
    pub retards: i64,
    /// BUL-140 : mentions que les règles de l'établissement proposent ; jamais appliquées seules (R-V20).
    #[serde(default)]
    pub mentions_proposees: Vec<Uuid>,
    /// BUL-463 : l'élève est un délégué du conseil ou l'enfant d'un parent délégué : « délégués sortis » est proposé.
    #[serde(default)]
    pub delegue_concerne: bool,
}

/// Une matière du dossier « en un clic » (BUL-120) : réservé au personnel du conseil, statistiques complètes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DossierMatiereDto {
    pub matiere: String,
    pub moyenne: Option<f64>,
    /// Moyenne de la période de notes précédente : « ce qui a changé ».
    pub precedente: Option<f64>,
    pub classe: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Appréciation validée par le professeur ; absente tant qu'elle ne l'est pas.
    pub appreciation: Option<String>,
    /// Synthèse de compétences validée.
    pub synthese: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MentionPasseeDto {
    pub periode: String,
    pub mentions: Vec<String>,
    pub appreciation: Option<String>,
}

/// Seuils des signaux du dossier (EVA-209). 0 dans `nb_matieres` ou `absences_nj` éteint le signal.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReglageAlertesDto {
    pub moyenne_sous: f64,
    pub baisse: f64,
    pub matiere_sous: f64,
    pub nb_matieres: i16,
    pub absences_nj: i16,
}

impl Default for ReglageAlertesDto {
    fn default() -> Self {
        Self {
            moyenne_sous: 10.0,
            baisse: 2.0,
            matiere_sous: 8.0,
            nb_matieres: 2,
            absences_nj: 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DossierEleveDto {
    pub eleve_id: Uuid,
    pub moyenne_generale: Option<f64>,
    pub moyenne_precedente: Option<f64>,
    pub matieres: Vec<DossierMatiereDto>,
    /// Matières notées dont l'appréciation n'est pas encore validée.
    pub sans_appreciation: u32,
    /// Conseils précédents tenus, le plus récent d'abord.
    pub mentions_passees: Vec<MentionPasseeDto>,
    /// Signaux calculés (EVA-209), jamais une décision.
    pub alertes: Vec<String>,
    /// Vœux d'orientation de l'élève les plus récents, dans son ordre.
    #[serde(default)]
    pub voeux: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FicheConseilDto {
    pub conseil: ConseilResumeDto,
    pub classe_id: Uuid,
    pub periode_id: Uuid,
    /// Période de notes qui sert ce conseil : celle qu'attendent les pages des moyennes et des bulletins.
    #[serde(default)]
    pub periode_de_notes_id: Option<Uuid>,
    pub president_user_id: Uuid,
    pub secretaire: Option<String>,
    pub participants: Vec<ParticipantNommeDto>,
    /// Vide pour qui n'est pas acteur du conseil (planification seule).
    pub eleves: Vec<EleveConseilDto>,
    pub mentions: Vec<MentionTypeDto>,
    pub personnel: Vec<ChoixDto>,
    pub peut_planifier: bool,
    pub peut_deleguer: bool,
    pub peut_preparer: bool,
    /// Pendant une réouverture : fin du délai et élèves concernés.
    #[serde(default)]
    pub rouvert_jusqu_au: Option<String>,
    #[serde(default)]
    pub rouvert_eleves: Vec<Uuid>,
    pub preside: bool,
    pub secretaire_de_seance: bool,
    pub moi: Uuid,
}
