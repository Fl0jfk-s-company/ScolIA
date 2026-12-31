//! Absences des personnels (socle 15, lots A0–A1) : types JSON des routes
//! `ent-api/src/absences_personnels.rs` (préfixe `/personnels/absences`).
//! Conception : `docs/socles/15_ABSENCES_PERSONNELS.md`. Aucune logique métier.
//!
//! Deux niveaux de lecture, **deux types distincts** (R-AP3, §23.4 point 3) :
//! * [`AbsenceOrganisationDto`] : ce que voient ceux qui organisent la journée. Il n'a **aucun champ de
//!   nature, de traitement ni de décision** : la projection « organisation » est une structure
//!   différente, pas un filtre d'affichage ; un test parcourt le JSON pour le vérifier ;
//! * [`AbsenceDto`] : le cercle RH (l'agent lui-même, direction, secrétariat, circuit), avec la nature.
//!
//! Les codes (état, traitement, nature, employeur…) restent des chaînes : la liste fermée vit dans
//! `ent-db` et dans la base.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une plage d'une absence discontinue (ABP-115).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlageBody {
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
}

/// `POST /personnels/absences` (ABP-100, 101, 106 à 109, 114 à 117). Sans `agent_id` : l'agent connecté.
/// Les dates sont **inclusives** et en jour de l'établissement ; sans heures : journée entière.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeclarerAbsenceBody {
    #[serde(default)]
    pub agent_id: Option<Uuid>,
    /// Code d'une nature active et permise pour l'engagement ; absent = « je préciserai » (`inconnue`).
    #[serde(default)]
    pub nature_code: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    /// Absence discontinue : si présent, remplace `debut` / `fin` (qui deviennent l'enveloppe).
    #[serde(default)]
    pub plages: Vec<PlageBody>,
    /// 200 caractères, natures non sensibles seulement (R-AP1) ; refusé sinon.
    #[serde(default)]
    pub texte_libre: Option<String>,
    /// « Je prolongerai » : la fin est une estimation.
    #[serde(default)]
    pub fin_provisoire: bool,
    /// Préférence de traitement exprimée par l'agent (ABP-107) : proposée au valideur, jamais imposée.
    #[serde(default)]
    pub preference_traitement: Option<String>,
    /// Double engagement : limite la déclaration à cet engagement (ABP-106).
    #[serde(default)]
    pub engagement_id: Option<Uuid>,
}

/// `POST /personnels/absences/signalements` (ABP-102, 103) : **sans nature**, aucun effet extérieur tant
/// qu'elle n'est pas confirmée (R-AP46).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignalerAbsenceBody {
    pub agent_id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
}

/// Corps commun des décisions (valider, refuser, rouvrir, annuler, traiter, clore).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionBody {
    /// Valider : traitement des heures (§9.3) ; imposé par la nature si elle est non discrétionnaire.
    #[serde(default)]
    pub traitement: Option<String>,
    /// Code court (`erreur_saisie`, `non_conforme`, …) ; jamais un diagnostic.
    #[serde(default)]
    pub raison_code: Option<String>,
    /// Note de 1000 caractères, visible des seuls instructeurs ; contrôlée comme un texte sortant (R-AP41).
    #[serde(default)]
    pub note: Option<String>,
    /// Traiter : voie de transmission (`rectorat`, `dsden`, `paie`, `comptabilite`, `autre`).
    #[serde(default)]
    pub voie_transmission: Option<String>,
}

/// `POST /personnels/absences/{id}/requalifier` (ABP-128).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequalifierBody {
    pub nature_code: String,
    #[serde(default)]
    pub raison_code: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// `POST /personnels/absences/{id}/confirmer` (ABP-112) : l'agent confirme une absence signalée et peut
/// en préciser la nature (ABP-117 : « je préciserai plus tard » devient une nature).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmerBody {
    #[serde(default)]
    pub nature_code: Option<String>,
}

/// `POST /personnels/absences/{id}/arret-recu` (ABP-131) : l'instructeur note la réception de l'arrêt
/// (échéance de 48 h, R-AP16 ; ScolIA ne sanctionne pas).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArretRecuBody {
    /// Sans identifiant : le dernier arrêt non encore reçu.
    #[serde(default)]
    pub arret_id: Option<Uuid>,
}

/// `POST /personnels/absences/{id}/prolonger` (ABP-110) ou `/ecourter` (ABP-111) : nouvelle dernière
/// journée (inclusive).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangerFinBody {
    pub fin: NaiveDate,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
}

/// `POST /personnels/absences/{id}/decision-externe` (ABP-288, 289) : l'employeur décide, l'établissement
/// enregistre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionExterneBody {
    /// `rectorat`, `dsden`, `employeur_mutualisateur`, `autre`.
    pub employeur: String,
    /// `accordee`, `refusee`, `requalifiee`.
    pub decision: String,
    /// Requise si `requalifiee`.
    #[serde(default)]
    pub nature_code: Option<String>,
    pub le: NaiveDate,
}

/// `POST /personnels/absences/circuit-regles` (ABP-259 : règle de valideur ou d'instructeur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerRegleCircuitBody {
    /// `etat`, `ogec` ou `tous`.
    pub employeur: String,
    #[serde(default)]
    pub famille: Option<String>,
    /// `valideur`, `instructeur`, `informe`.
    pub role: String,
    pub agent_id: Uuid,
    #[serde(default)]
    pub rang: Option<i16>,
}

/// Une ligne du circuit figé d'une absence (ABP-120).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CircuitLigneDto {
    pub role: String,
    pub agent_id: Uuid,
    pub rang: i16,
    /// `regle`, `responsable_fonctionnel`, `defaut`, `delegation`.
    pub source: String,
    /// Nom de la personne désignée, pour que le circuit dise qui décide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_nom: Option<String>,
}

/// Une absence vue par le **cercle RH** : l'agent lui-même, la direction, le secrétariat. La nature n'y
/// figure que si l'appelant a le droit de la lire (`nature_code` absent sinon).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AbsenceDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_label: Option<String>,
    pub etat: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub fin_provisoire: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nature_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nature_libelle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texte_libre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traitement: Option<String>,
    /// `interne` : la direction décide ; `externe` : l'établissement prend en compte, l'employeur décide.
    pub decision: String,
    /// `agent`, `rappel`, ou absent (signalée, non confirmée).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmee_par: Option<String>,
    /// L'absence regroupe un second engagement (double engagement, R-AP4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absence_liee_id: Option<Uuid>,
    #[serde(default)]
    pub circuit: Vec<CircuitLigneDto>,
}

/// Une absence vue par **ceux qui organisent** (R-AP3) : **aucun champ de nature**, de traitement, de
/// décision, de texte libre ni de circuit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbsenceOrganisationDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_label: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    /// `true` : confirmée par l'agent ou par un rappel tracé ; `false` : signalée seulement, à ne pas
    /// annoncer à l'extérieur (R-AP46).
    pub confirmee: bool,
}

/// Une réponse de déclaration : une absence par engagement touché, et les chevauchements à confirmer
/// (proposition seulement, jamais un blocage : AD-06, ABP-108).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeclarationDto {
    pub absences: Vec<AbsenceDto>,
    #[serde(default)]
    pub chevauchements: Vec<Uuid>,
}

/// Une nature proposée à l'agent pour son engagement (liste courte, dans ses mots).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NatureDto {
    pub code: String,
    pub libelle: String,
    pub famille: String,
    /// Le texte libre est permis pour cette nature (jamais pour une nature sensible).
    pub texte_libre_permis: bool,
    pub piece_attendue: String,
}

/// Un fait du journal d'une absence (ABP-134) : cercle RH seulement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalAbsenceDto {
    pub le: DateTime<Utc>,
    pub action: String,
    pub auteur_user_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colonne: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valeur_avant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valeur_apres: Option<String>,
}

/// Une règle de circuit (paramétrage).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegleCircuitDto {
    pub id: Uuid,
    pub employeur: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub famille: Option<String>,
    pub role: String,
    pub agent_id: Uuid,
    pub rang: i16,
}

/// **Port « absences validées non remplacées »** (socles 10 et 19, D-058) : une séance dont l'enseignant
/// est absent (absence validée ou prise en compte) et qui n'a pas de remplaçant. Aucun motif, aucune
/// nature, aucun nom d'agent (donnée personnelle) : seulement ce qu'il faut pour dire « cours de 4ᵉ B
/// supprimé » et libérer la salle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceSansEnseignantDto {
    pub absence_id: Uuid,
    pub creneau_id: Uuid,
    pub jour: NaiveDate,
    pub classe: String,
    pub matiere_libelle: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub salle: Option<String>,
    /// `non_remplacee` (aucun remplaçant nommé) ou `annulee` (la séance est supprimée).
    pub statut: String,
}

// ───────────────────────── Lot A2 : pièces, fil, conservation ─────────────────────────
// Ces DTO ne sont lisibles que du cercle RH (l'agent, le circuit, l'instructeur, la direction) : aucun ne
// porte un nom de fichier (minimisation) ni, hors fil, un texte libre. Aucun DTO du niveau « organisation »
// n'en dérive.

/// Dépôt d'une pièce : le fichier est envoyé en base64 comme les pièces du cahier de textes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerPieceBody {
    /// `arret` | `justificatif` | `convocation` | `autre`.
    pub type_piece: String,
    pub fichier: crate::cahier::FichierDepotBody,
    /// Pour un arrêt : l'agent confirme n'avoir déposé que les volets 2 et 3, jamais le volet 1 (R-08).
    #[serde(default)]
    pub volet_1_exclu: bool,
}

/// Une pièce d'une absence (sans nom de fichier).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceAbsenceDto {
    pub id: Uuid,
    pub absence_id: Uuid,
    pub type_piece: String,
    /// `deposee` | `retiree` | `purgee`.
    pub etat: String,
    pub taille_octets: i64,
    pub mime: String,
    pub deposee_par_user_id: Uuid,
    pub deposee_le: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retiree_le: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purge_prevue_le: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purgee_le: Option<DateTime<Utc>>,
}

/// Lien pré-signé court vers une pièce (5 minutes au plus), émis après contrôle du droit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienPieceDto {
    pub url: String,
    pub expires_at: i64,
}

/// Qui a lu une pièce, et quand (ABP-144 : l'agent voit les lectures de SES pièces).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LecturePieceDto {
    pub piece_id: Uuid,
    pub lecteur_user_id: Uuid,
    pub le: DateTime<Utc>,
}

/// Un message du fil de l'absence (ajout seul, 4 000 caractères, jamais de pièce jointe).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageAbsenceDto {
    pub id: Uuid,
    pub auteur_user_id: Uuid,
    /// `agent` | `valideur` | `instructeur` | `direction` (jamais saisi par le client).
    pub role_affiche: String,
    pub texte: String,
    pub le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PosterMessageBody {
    pub texte: String,
}

/// Gel de conservation (contentieux) : suspend la purge de l'absence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GelDto {
    pub id: Uuid,
    pub absence_id: Uuid,
    pub motif: String,
    pub du: NaiveDate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub au: Option<NaiveDate>,
    pub pose_par_user_id: Uuid,
    pub pose_le: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leve_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoserGelBody {
    pub motif: String,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

/// Purge d'une pièce à la demande (ABP-161) : un **code** de motif, jamais un texte libre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgerPieceBody {
    /// `demande_agent` | `erreur_depot` | `contentieux_clos` | `autre`.
    pub motif_code: String,
}

/// Une purge à venir (ABP-162) : la pièce, sa date, et si un gel la suspend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgeAVenirDto {
    pub absence_id: Uuid,
    pub piece_id: Uuid,
    pub type_piece: String,
    pub etat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purge_prevue_le: Option<NaiveDate>,
    pub gelee: bool,
}

/// Résultat d'un passage de la purge programmée (ABP-160).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanPurgeDto {
    pub dates_calculees: u32,
    pub pieces_purgees: u32,
    pub messages_supprimes: u32,
    /// Pièces dont la date est échue mais suspendue par un gel.
    pub pieces_gelees: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfidentialiteBody {
    pub renforcee: bool,
}

/// Une échéance à suivre par l'instructeur (ABP-147) : arrêt non encore reçu, pièce attendue manquante.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheanceAbsenceDto {
    pub absence_id: Uuid,
    /// `arret_a_recevoir` | `piece_manquante`.
    pub genre: String,
    pub echeance_le: DateTime<Utc>,
    /// Nombre de relances déjà faites (plafonné par S-1502).
    pub relances: u32,
}

// ───────────────────────────── Lot A3 : impact, tableaux, files ─────────────────────────────
// Niveau « organisation » (§18.1) : AUCUN de ces DTO ne porte la nature, le motif, un traitement, une
// décision ni une pièce. L'agent n'y est nommé que dans le tableau, et jamais pour une absence en
// confidentialité renforcée vue d'un profil qui n'y a pas droit.

/// La séance (socle 10) touchée par une absence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceImpactDto {
    pub seance_id: Uuid,
    pub creneau_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub matiere_libelle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub salle: Option<String>,
}

/// Un impact : ce qu'une absence touche, et où en est son traitement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactDto {
    pub id: Uuid,
    pub absence_id: Uuid,
    /// `seance` (poste et engagement : ports des autres socles, non branchés).
    pub type_impact: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seance: Option<SeanceImpactDto>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    /// `a_traiter` · `propose` · `sollicite` · `remplace` · `autre_cours` · `deplace` · `continuite` · `annule`
    /// · `supplee` · `sans_objet` · `non_assure` (§10.2).
    pub etat: String,
    /// CAP-46 : la séance a disparu d'une nouvelle version d'EDT alors qu'une réponse y était posée.
    pub a_revoir: bool,
}

/// Compte d'impacts par état (tableau et tableau de bord).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteursImpactDto {
    pub a_traiter: u32,
    pub propose: u32,
    pub sollicite: u32,
    pub remplace: u32,
    pub autre_cours: u32,
    pub deplace: u32,
    pub continuite: u32,
    pub annule: u32,
    pub supplee: u32,
    pub sans_objet: u32,
    pub non_assure: u32,
}

impl CompteursImpactDto {
    pub fn ajouter(&mut self, etat: &str) {
        match etat {
            "a_traiter" => self.a_traiter += 1,
            "propose" => self.propose += 1,
            "sollicite" => self.sollicite += 1,
            "remplace" => self.remplace += 1,
            "autre_cours" => self.autre_cours += 1,
            "deplace" => self.deplace += 1,
            "continuite" => self.continuite += 1,
            "annule" => self.annule += 1,
            "supplee" => self.supplee += 1,
            "sans_objet" => self.sans_objet += 1,
            "non_assure" => self.non_assure += 1,
            _ => {}
        }
    }
}

/// Un impact dans le tableau, avec l'agent (masqué en confidentialité renforcée).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactTableauDto {
    pub impact: ImpactDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_label: Option<String>,
}

/// Une heure du tableau : les séances qui commencent à cette heure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneTableauDto {
    pub heure_debut: NaiveTime,
    pub impacts: Vec<ImpactTableauDto>,
}

/// Tableau « ce matin » / « demain » (§10.4) : absents du jour, impacts par heure et par état.
/// Les effectifs attendus, les salles libres et les familles prévenues viennent des lots A4 et du socle 10.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauJourDto {
    pub jour: NaiveDate,
    pub absents: Vec<AbsenceOrganisationDto>,
    pub lignes: Vec<LigneTableauDto>,
    pub compteurs: CompteursImpactDto,
}

/// Compteurs du tableau de bord (ABP-174).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteursTableauDeBordDto {
    pub a_valider: u32,
    pub a_traiter: u32,
    pub seances_a_couvrir_aujourdhui: u32,
}

/// « Prochaine étape » d'une absence : qui doit agir, et quoi (ABP-172).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProchaineEtapeDto {
    /// `agent` | `valideur` | `instructeur` | `employeur` | `personne`.
    pub acteur: String,
    /// Code court : `confirmer` · `valider` · `instruire` · `traiter` · `decision_externe` · `clore` · `rien`.
    pub action: String,
}

/// Présence d'un agent (ABP-155) : jamais la nature ni le lieu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceDto {
    pub agent_id: Uuid,
    /// `oui` | `non` | `inconnu`.
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdtReferenceBody {
    pub actif: bool,
}

/// Interrupteur « EDT de référence » (R-AP45, ABP-272) : conditionne tout effet vers les familles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdtReferenceDto {
    pub actif: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose_le: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose_par_user_id: Option<Uuid>,
}

/// Seuil réglable de la mention « répond rarement aux sollicitations » (A11f, ABP-262) : nombre de demandes
/// restées sans réponse sur douze mois au-delà duquel la mention est posée (avec la moitié des demandes
/// traitées). La mention n'est jamais montrée au professeur concerné (R-AP2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParametresAbsencesDto {
    /// Valeur en vigueur pour l'établissement (1 à 20).
    pub seuil_sans_reponse_min: i16,
    /// Valeur d'origine, appliquée tant que l'établissement n'a rien réglé.
    pub seuil_sans_reponse_defaut: i16,
    /// Vrai si l'établissement a réglé sa propre valeur.
    pub regle: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifie_le: Option<DateTime<Utc>>,
}

/// Règle le seuil de la mention (direction, droit `parametrer`) : de 1 à 20.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModifierParametresAbsencesBody {
    pub seuil_sans_reponse_min: i16,
}

/// Bilan d'un recalcul d'impacts (tâche planifiée, ABP-151).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanImpactDto {
    pub absences: u32,
    pub impacts: u32,
    pub a_revoir: u32,
}

// ───────────────────────────── Lot A4 : réponse et sollicitation ─────────────────────────────
// Niveau « organisation » : aucun de ces DTO ne porte la nature, le motif ni un texte libre de l'absence ;
// les contraintes d'un collègue ne sont jamais nommées à un autre (D-033 B, R-AP37).

/// Un remplaçant possible pour un impact, avec ses raisons affichées (§11.2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionDto {
    pub agent_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nom: Option<String>,
    /// Enseigne déjà la matière de la séance.
    pub meme_discipline: bool,
    /// Séances déjà tenues ce jour-là (charge de la journée).
    pub seances_ce_jour: u32,
    /// Équité : remplacements déjà acceptés sur l'année (les moins sollicités d'abord).
    pub remplacements_faits: u32,
    /// Mention **neutre et non chiffrée** : « répond rarement aux sollicitations ». Posée seulement au-delà d'un
    /// seuil (voir `repond_rarement`). Ce DTO n'est servi qu'à la personne qui organise les remplacements ; le
    /// professeur concerné et ses collègues ne le reçoivent jamais (décision de Florian, 2026-11-16).
    #[serde(default)]
    pub repond_rarement: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolliciterBody {
    pub agent_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelVolontairesBody {
    pub agents: Vec<Uuid>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefuserSollicitationBody {
    /// Motif légitime codé : `absent` · `autre_service` · `delai` · `autre` (jamais un texte libre).
    #[serde(default)]
    pub refus_code: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerSeanceBody {
    /// Sortie anticipée des élèves : refusée tant que les familles n'ont pas été prévenues (R-13, R-AP24).
    #[serde(default)]
    pub sortie_anticipee: bool,
}

/// Une sollicitation ou une désignation, vue de l'agent concerné (ABP-158) ou de l'organisation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SollicitationDto {
    pub id: Uuid,
    pub impact_id: Uuid,
    pub agent_id: Uuid,
    /// `sollicitation` | `designation` | `appel_volontaires`.
    pub mode: String,
    /// `envoyee` · `acceptee` · `refusee` · `expiree` · `annulee` · `designee`.
    pub etat: String,
    pub envoyee_le: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire_le: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repondue_le: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accuse_le: Option<DateTime<Utc>>,
    /// La séance à couvrir (jamais la nature de l'absence).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seance: Option<SeanceImpactDto>,
    /// Message neutre prêt à afficher ou à envoyer : aucune nature, aucun mot exclu (R-AP41).
    pub message: String,
}

/// Bilan d'un passage des tâches de sollicitation (expiration, alertes).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanSollicitationsDto {
    pub expirees: u32,
    pub accuses_manquants: u32,
}

// ─────────────────────────── Lot A5 : absence longue et suppléance (migration 2306) ───────────────────────────

/// ABP-180 : demander une suppléance à l'employeur (rectorat, diocèse, IA-IPR / DPE). Aucun texte libre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemanderSuppleanceBody {
    /// `rectorat` · `ia_dpe` · `diocese` · `autre`.
    pub destinataire: String,
    /// Référence du courrier ou du dossier chez l'employeur (60 caractères, sans mot exclu).
    #[serde(default)]
    pub reference: Option<String>,
    /// Date à laquelle le suppléant est attendu.
    #[serde(default)]
    pub souhaitee_du: Option<NaiveDate>,
}

/// ABP-180 : consigner la réponse de l'employeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseSuppleanceBody {
    /// `proposee` (un suppléant est proposé) · `refusee` · `sans_suite`.
    pub issue: String,
    /// Obligatoire avec `proposee` : un agent connu de l'établissement (à créer au socle 6 s'il est nouveau).
    #[serde(default)]
    pub suppleant_agent_id: Option<Uuid>,
    #[serde(default)]
    pub suppleant_du: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeSuppleanceDto {
    pub id: Uuid,
    pub absence_id: Uuid,
    pub destinataire: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub souhaitee_du: Option<NaiveDate>,
    /// `demandee` · `proposee` · `acceptee` · `refusee` · `sans_suite` · `annulee`.
    pub etat: String,
    pub demandee_le: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reponse_le: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suppleant_agent_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suppleant_du: Option<NaiveDate>,
}

/// ABP-181 : nommer un suppléant sur le service de l'absent (port `nommer_suppleant` du socle 6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NommerSuppleantAbsenceBody {
    pub service_id: Uuid,
    pub agent_id: Uuid,
    pub du: NaiveDate,
    /// Absent : jusqu'au retour du titulaire.
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

/// L'état du remplacement d'une absence (EDT-228) : ce que voient les familles, jamais la nature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatRemplacementDto {
    pub absence_id: Uuid,
    /// `en_recherche` · `propose` · `nomme` · `en_cours` · `termine`.
    pub etape: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suppleant_agent_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a_partir_du: Option<NaiveDate>,
    pub etape_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NominationSuppleantDto {
    pub absence_id: Uuid,
    pub service_id: Uuid,
    pub agent_id: Uuid,
    pub du: NaiveDate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub au: Option<NaiveDate>,
    /// Séances de l'absence passées à `supplee` (celles qui restaient à traiter à partir de la date).
    pub seances_supplees: u32,
    /// Séances de la période déjà couvertes par une autre réponse (RCD, collègue) : à lever par la direction si
    /// le suppléant les reprend.
    pub seances_deja_repondues: u32,
    pub remplacement: EtatRemplacementDto,
}

/// Bilan d'un passage de la tâche d'état du remplacement.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanRemplacementDto {
    pub absences: u32,
    pub etapes_changees: u32,
}

// ─────────────────────────── Lot A6 : remplacement de courte durée, RCD (migration 2307) ───────────────────────────

/// ABP-220 : créer le plan RCD de l'année (trame), ou ABP-221 : en tirer une nouvelle version.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanRcdBody {
    /// Année scolaire du plan ; absente : l'année courante de l'établissement.
    #[serde(default)]
    pub annee_id: Option<Uuid>,
    /// Objectifs du plan (1 000 caractères, sans mot exclu).
    #[serde(default)]
    pub objectifs: Option<String>,
    /// Délai de prévenance d'un volontaire, en heures (0 à 168, défaut 24) : lu par la sollicitation (R-AP36).
    #[serde(default)]
    pub delai_prevenance_heures: Option<i16>,
    #[serde(default)]
    pub continuite_numerique: Option<bool>,
    #[serde(default)]
    pub referent_agent_id: Option<Uuid>,
}

/// ABP-222 et ABP-223 : faits de procédure du plan (au moins un champ).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcedurePlanRcdBody {
    /// Date de l'avis du conseil pédagogique.
    #[serde(default)]
    pub avis_cp_le: Option<NaiveDate>,
    /// Date de présentation au conseil d'administration (public) ou à l'instance de l'établissement (privé).
    #[serde(default)]
    pub presente_le: Option<NaiveDate>,
    /// `ca` · `instance_etablissement`.
    #[serde(default)]
    pub instance: Option<String>,
    /// Date de transmission au recteur.
    #[serde(default)]
    pub transmis_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanRcdDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub version: i32,
    /// `brouillon` · `presente` · `transmis` · `archive`.
    pub etat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objectifs: Option<String>,
    pub delai_prevenance_heures: i16,
    pub continuite_numerique: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referent_agent_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avis_cp_le: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presente_le: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transmis_le: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub campagne_lancee_le: Option<DateTime<Utc>>,
    /// Comptes rendus déjà produits pour cette version (au moins deux par an, R-03).
    pub comptes_rendus: i64,
    pub cree_le: DateTime<Utc>,
}

/// ABP-224 : produire un compte rendu depuis les remontées d'une période.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteRenduRcdBody {
    pub periode_du: NaiveDate,
    pub periode_au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteRenduRcdDto {
    pub id: Uuid,
    pub plan_id: Uuid,
    pub le: NaiveDate,
    pub periode_du: NaiveDate,
    pub periode_au: NaiveDate,
    pub heures_prevues: f64,
    pub heures_absence: f64,
    pub heures_remplacees: f64,
    pub remontees: i32,
}

/// ABP-226 : s'engager comme volontaire (soi-même) ; ABP-227 : modifier ou mettre fin (à date).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngagementRcdBody {
    /// Sans valeur : l'agent connecté. Un autre agent : droit `personnels.rcd.gerer`.
    #[serde(default)]
    pub agent_id: Option<Uuid>,
    pub volume_heures: f64,
    /// `pacte` · `hse` · `autre`.
    pub statut: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModifierEngagementRcdBody {
    #[serde(default)]
    pub volume_heures: Option<f64>,
    #[serde(default)]
    pub statut: Option<String>,
    /// Nouvelle fin d'engagement : la date de fin (« mettre fin à date »).
    #[serde(default)]
    pub au: Option<NaiveDate>,
    /// Vrai : l'engagement est terminé (retiré du vivier) ; `au` est alors ramenée à aujourd'hui si elle est plus tardive.
    #[serde(default)]
    pub terminer: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngagementRcdDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub annee_id: Uuid,
    pub volume_heures: f64,
    pub statut: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `actif` · `termine`.
    pub etat: String,
}

/// Compteurs d'un volontaire : sollicité, accepté, refusé (dont motif légitime), fait, restant (§12.2).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteurRcdDto {
    pub engagement: EngagementRcdDto,
    pub sollicitees: i64,
    pub acceptees: i64,
    pub refusees: i64,
    /// Refus avec un motif légitime codé (R-AP34).
    pub refusees_motif_legitime: i64,
    /// Heures des séances acceptées (désignation comprise), à venir comme passées.
    pub heures_acceptees: f64,
    /// Heures des séances acceptées dont l'heure de fin est passée.
    pub heures_faites: f64,
    /// Volume restant (volume engagé moins heures acceptées), jamais négatif.
    pub heures_restantes: f64,
    /// Le volume engagé est atteint ou dépassé : alerte, pas de blocage (l'accord vaut).
    pub volume_atteint: bool,
    /// Position par rapport à la médiane des volontaires, **sans nommer personne** :
    /// `en_dessous` · `dans_la_mediane` · `au_dessus` (heures acceptées).
    pub position: String,
}

/// ABP-228 : état du vivier (agrégé par statut ; les compteurs nominatifs sont réservés à la direction).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VivierRcdDto {
    pub annee_id: Uuid,
    pub volontaires: i64,
    pub volume_engage: f64,
    pub heures_acceptees: f64,
    pub compteurs: Vec<CompteurRcdDto>,
}

/// Une ligne de remontée : **aucun identifiant de personne, aucune nature fine** (R-02, §12.3).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneRemonteeRcdDto {
    pub discipline_code: String,
    pub niveau_code: String,
    /// Catégorie nationale du motif (`raison_sante` · `evenement_familial` · `formation` · `institutionnel` ·
    /// `convenance_personnelle` · `en_attente_de_motif` · `non_detaille` si l'effectif est trop faible).
    pub categorie_nationale: String,
    /// `remplacement` · `autre_cours` · `deplacement` · `continuite` · `annulation` · `suppleance` · `aucune`.
    pub mode_continuite: String,
    pub heures_prevues: f64,
    pub heures_absence: f64,
    pub heures_remplacees: f64,
    /// Agents distincts du regroupement, **seulement s'ils sont au moins 3** ; absent sous le seuil (affiché « < 3 »)
    /// et la catégorie est alors `non_detaille` (masquage des petits effectifs, S-1512, à confirmer avec le DPO).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effectif: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemonteeRcdDto {
    pub id: Uuid,
    /// Lundi de la semaine remontée.
    pub semaine: NaiveDate,
    /// `preparee` · `controlee` · `transmise` · `rejetee`.
    pub etat: String,
    pub preparee_le: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controlee_le: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transmise_le: Option<DateTime<Utc>>,
    pub lignes: Vec<LigneRemonteeRcdDto>,
}

/// ABP-229 : préparer la remontée d'une semaine (lundi ; absente : la semaine passée).
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PreparerRemonteeBody {
    #[serde(default)]
    pub semaine: Option<NaiveDate>,
}

/// Bilan de la tâche hebdomadaire de préparation.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanRemonteesDto {
    pub etablissements: u32,
    pub preparees: u32,
}

// ─────────────────────────── Lot A7 : heures et états (migrations 2308 et 2310) ───────────────────────────

/// Une heure constatée (§14) : un fait, jamais une déclaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeureDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seance_id: Option<Uuid>,
    /// `rcd` · `hse` · `mission_pacte` · `rattrapage_du` · `service_non_fait` · `vacation`.
    pub nature: String,
    /// Durée constatée (celle de l'heure telle qu'elle a été figée, jamais réécrite).
    pub duree_minutes: i32,
    /// Somme des régularisations (signées) faites après la figeure : durée effective = durée + régularisation.
    pub regularisation_minutes: i32,
    pub le: NaiveDate,
    /// Premier jour du mois du fait.
    pub mois: NaiveDate,
    /// `etat` (agent de l'État) · `ogec`.
    pub employeur: String,
    /// `constatee` · `contestee` · `validee` · `figee` · `exportee`.
    pub etat: String,
    /// `appel` (appel fait, socle 12) · `attestation` · `saisie` (sans séance).
    pub preuve: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etat_mensuel_id: Option<Uuid>,
}

/// CAP-56 : une séance remplacée, terminée, sans appel ni heure : au remplaçant de l'attester.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceAAttesterDto {
    pub seance_id: Uuid,
    pub le: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub matiere: String,
}

/// ABP-200 : mes heures, et ce qui manque.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesHeuresDto {
    pub heures: Vec<HeureDto>,
    pub a_attester: Vec<SeanceAAttesterDto>,
}

/// ABP-202 : attester qu'une séance remplacée a été assurée (sans appel).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttesterBody {
    pub seance_id: Uuid,
}

/// ABP-201 : contester une heure (motif codé : `duree_erronee` · `seance_non_assuree` · `mauvais_agent` · `doublon` ·
/// `oubli` · `autre`) ; note libre de 500 caractères au plus, sans mot exclu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContesterHeureBody {
    pub raison_code: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// Corriger (heure non figée) ou régulariser (heure figée ou exportée) : la durée demandée, 0 pour annuler.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrigerHeureBody {
    pub duree_minutes: i32,
    pub raison_code: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// Saisie d'une heure sans séance (HSE hors séance, mission Pacte, vacation, service non fait) : jamais un remplacement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaisirHeureBody {
    pub agent_id: Uuid,
    pub nature: String,
    pub duree_minutes: i32,
    pub le: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltreHeures {
    #[serde(default)]
    pub agent_id: Option<Uuid>,
    #[serde(default)]
    pub mois: Option<NaiveDate>,
    #[serde(default)]
    pub nature: Option<String>,
    #[serde(default)]
    pub etat: Option<String>,
}

/// ABP-203 : valider les heures d'un mois (ou d'un agent).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValiderHeuresBody {
    pub mois: NaiveDate,
    #[serde(default)]
    pub agent_id: Option<Uuid>,
    /// `etat` · `ogec` : limite la validation à un employeur (l'écran n'en montre qu'un à la fois). Absent : tout le
    /// périmètre du valideur.
    #[serde(default)]
    pub employeur: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanValidationDto {
    pub validees: u32,
    /// Heures du valideur lui-même, laissées à un autre.
    pub laissees_a_un_autre: u32,
    /// Heures contestées du mois, à régler avant de figer l'état.
    pub contestees_restantes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanHeuresDto {
    pub etablissements: u32,
    pub constatees: u32,
}

/// ABP-204 : figer l'état mensuel d'un employeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FigerEtatBody {
    pub mois: NaiveDate,
    /// `etat` · `ogec`.
    pub employeur: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatLigneDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub nature: String,
    /// Signée : une régularisation à la baisse est négative.
    pub duree_minutes: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heure_id: Option<Uuid>,
    /// Ligne d'origine corrigée, pour une régularisation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regularisation_de_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatMensuelDto {
    pub id: Uuid,
    pub mois: NaiveDate,
    pub employeur: String,
    /// `fige` · `signe` · `exporte`.
    pub etat: String,
    pub fige_le: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signe_le: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exporte_le: Option<DateTime<Utc>>,
    pub total_minutes: i64,
    pub lignes: Vec<EtatLigneDto>,
}

/// ABP-208 : la régularisation posée (reportée sur le prochain état de l'employeur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegularisationDto {
    pub heure_id: Uuid,
    pub fait_id: Uuid,
    pub duree_avant: i32,
    pub duree_apres: i32,
    pub delta_minutes: i32,
}

/// ABP-219 : l'état annuel des heures d'un agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAnnuelleDto {
    pub mois: NaiveDate,
    pub nature: String,
    pub minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatAnnuelDto {
    pub agent_id: Uuid,
    pub annee_id: Uuid,
    pub total_minutes: i64,
    pub par_mois: Vec<LigneAnnuelleDto>,
}

/// ABP-207 : préparer les éléments variables de paie d'un mois (salariés de l'OGEC).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparerPaieBody {
    pub mois: NaiveDate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanPaieDto {
    pub crees: u32,
    pub regularisations: u32,
}

/// Un élément variable de paie : nature **codée**, jamais un libellé (AD-03).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementPaieDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absence_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heure_id: Option<Uuid>,
    pub mois: NaiveDate,
    pub nature_code: String,
    pub quantite: f64,
    /// `heure` · `jour` · `demi_jour`.
    pub unite: String,
    /// `prepare` · `envoye` · `regularise`.
    pub etat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regularise_de_id: Option<Uuid>,
}

/// ABP-210 : un arrêt à signaler en DSN dans les cinq jours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DsnSuiviDto {
    pub absence_id: Uuid,
    pub agent_id: Uuid,
    pub echeance_le: NaiveDate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signale_le: Option<NaiveDate>,
    pub en_retard: bool,
}

/// ABP-211 : marquer « signalé en DSN le ».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DsnSignaleBody {
    pub le: NaiveDate,
}

// ─────────────────────────────── Rattrapages (lot A8, §15) ───────────────────────────────

/// Un créneau de rattrapage : proposé par l'agent, confirmé par la direction, assuré (fait, jamais déclaré).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreneauRattrapageDto {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub minutes: i32,
    /// `propose` · `confirme` · `assure` · `refuse` · `annule`.
    pub etat: String,
    /// Séance `ajoutee` du socle 10 qui porte le créneau confirmé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seance_id: Option<Uuid>,
    /// `appel` (appel fait, socle 12) · `attestation`, quand le créneau est assuré.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preuve: Option<String>,
}

/// Un rattrapage dû (ABP-190, 199). **Aucune nature, aucun motif d'absence** : le niveau est « organisation ».
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RattrapageDto {
    pub id: Uuid,
    pub absence_id: Uuid,
    pub agent_id: Uuid,
    pub heures_dues: f64,
    /// Somme des créneaux assurés.
    pub heures_assurees: f64,
    pub heures_restantes: f64,
    pub echeance: NaiveDate,
    /// `du` · `planifie` · `solde` · `prolonge` · `retenue` · `abandonne`.
    pub etat: String,
    /// `cours` (rendu aux mêmes élèves) · `service` (heures de service d'un salarié).
    pub forme: String,
    /// Échéance dépassée et rattrapage non clos.
    pub en_retard: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motif_code: Option<String>,
    pub creneaux: Vec<CreneauRattrapageDto>,
}

/// Une plage proposée par l'agent (instants UTC ; ≤ 12 h).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlageRattrapageBody {
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

/// ABP-192 : l'agent propose un ou plusieurs créneaux.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposerCreneauxBody {
    pub creneaux: Vec<PlageRattrapageBody>,
}

/// ABP-193 : la direction confirme un créneau ; `seance_id` = séance `ajoutee` créée au socle 10 pour ce créneau
/// (absente pour des heures de service d'un salarié).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmerCreneauBody {
    #[serde(default)]
    pub seance_id: Option<Uuid>,
}

/// ABP-195 : prolonger l'échéance (motif codé : `accord_agent` · `absence_prolongee` · `calendrier` · `impossible` ·
/// `decision_direction` · `autre`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProlongerRattrapageBody {
    pub echeance: NaiveDate,
    pub motif_code: String,
}

/// ABP-196, 197 : requalifier en retenue, abandonner. Motif codé obligatoire pour l'abandon.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRattrapageBody {
    #[serde(default)]
    pub motif_code: Option<String>,
}

/// Bilan de la tâche planifiée des rattrapages (création manquante, relances, alertes d'échéance, soldes).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanRattrapagesDto {
    pub crees: u32,
    pub relances: u32,
    pub alertes_echeance: u32,
    pub soldes: u32,
}

/// ABP-198 : une séance d'élèves non assurée, à proposer au socle 10 en rattrapage (séance `ajoutee`). Aucune dette
/// d'un agent, aucun nom d'absent, aucune nature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeuresElevesPerduesDto {
    pub seance_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub minutes: i32,
    pub classe: String,
    pub matiere: String,
}

// ─────────────────────────────── Absences collectives : grève (lot A9, §16) ───────────────────────────────

/// ABP-253 : cocher les grévistes d'une demi-journée, en **une seule liste**. Jamais une pré-déclaration (R-11) : le jour
/// est celui de l'établissement ou antérieur. Sans heures : la journée ; pour le matin, donner les heures du matin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CocherGrevistesBody {
    pub jour: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    pub agents: Vec<Uuid>,
}

/// Un gréviste de la liste du jour. **Nature sensible (opinion, art. 9)** : ce type ne sort que vers la direction et le
/// secrétariat (`personnels.absences.lire_nature`) et vers l'agent pour lui-même ; jamais vers un collègue ni une famille.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrevisteDto {
    pub absence_id: Uuid,
    pub agent_id: Uuid,
    pub agent: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    /// `signalee` (cochée, pas encore confirmée) · `declaree` · `validee` · …
    pub etat: String,
}

/// Résultat du lot : une absence `greve` par agent coché, signalée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CocheGrevistesDto {
    pub jour: NaiveDate,
    pub grevistes: Vec<GrevisteDto>,
    /// Agents déjà absents sur la plage (rien n'est doublé).
    pub deja_absents: Vec<Uuid>,
    /// Agents inconnus de l'établissement, ou dont l'absence n'a pas pu être créée.
    pub refuses: Vec<Uuid>,
}

/// ABP-254 : se déclarer gréviste après coup (le jour même ou avant, jamais d'avance).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarerGreveBody {
    pub jour: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
}

/// ABP-255 : annuler en lot les séances des grévistes d'un jour.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerGreveBody {
    pub jour: NaiveDate,
}

/// Bilan de l'annulation en lot : aucune identité, aucun motif.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulationGreveDto {
    pub absences_confirmees: u32,
    pub absences_validees: u32,
    pub seances_annulees: u32,
    /// Absences ou séances que le lot n'a pas pu traiter (à reprendre à la main).
    pub a_revoir: u32,
}

/// ABP-256 : une heure de la journée dans le tableau de crise. Agrégats seulement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriseCreneauDto {
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub seances: u32,
    /// Séances dont l'intervenant est absent (toutes causes confondues).
    pub touchees: u32,
    pub remplacees: u32,
    /// Annulées ou non assurées : des élèves sans cours.
    pub non_assurees: u32,
    /// En attente d'une réponse (à traiter, proposée, sollicitée).
    pub en_attente: u32,
    /// Part des séances touchées, en pourcentage entier.
    pub taux_impact_pct: u32,
}

/// Une classe sans aucun cours sur une demi-journée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriseClasseDto {
    pub classe: String,
    /// `matin` · `apres_midi` · `journee` (séance sans demi-journée connue).
    pub demi_journee: String,
}

/// ABP-256 : tableau de crise d'un jour. Ni nom, ni nature, ni information de santé : des nombres et des classes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauCriseDto {
    pub jour: NaiveDate,
    pub seances: u32,
    pub touchees: u32,
    pub creneaux: Vec<CriseCreneauDto>,
    pub classes_sans_cours: Vec<CriseClasseDto>,
}

/// Un engagement hors cours d'un agent absent (rencontre avec les familles, rendez-vous, surveillance).
/// Aucune identité d'élève ou de famille, aucun motif.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngagementTouche {
    pub genre: String,
    pub reference_id: Uuid,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub proposition: String,
    pub maintenu: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaintenirEngagementBody {
    pub genre: String,
    pub reference_id: Uuid,
    pub maintenu: bool,
}

/// Message aux familles proposé depuis une absence (jamais de motif), à relire avant envoi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvisFamillesApercu {
    pub titre: String,
    pub corps: String,
    pub a_prevenir: i64,
    pub deja_prevenues: i64,
    /// Rendez-vous confidentiels touchés : la personne qui les reçoit prévient elle-même.
    pub rendez_vous_confidentiels: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvoyerAvisFamillesBody {
    pub titre: String,
    pub corps: String,
}

/// Absence d'un agent de l'État à transmettre (ou transmise) au rectorat : nature codée, jamais de texte libre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionRectoratDto {
    pub absence_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature_code: Option<String>,
    pub nature_libelle: Option<String>,
    pub categorie_nationale: Option<String>,
    pub etat: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub jours_calendaires: i64,
    pub arret_recu_le: Option<NaiveDate>,
}

/// `POST /personnels/rectorat/transmises`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarquerTransmisesBody {
    pub absences: Vec<Uuid>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransmissionsBilanDto {
    pub transmises: u32,
    pub ecartees: u32,
}

/// Plafond annuel d'une nature d'absence (R-AP53).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteurRegleDto {
    pub nature_code: String,
    pub nature_libelle: String,
    pub plafond_jours: f64,
    /// `annee_scolaire` | `annee_civile` | `glissante_12_mois`.
    pub periode: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefinirCompteurBody {
    /// Absent : retirer le plafond.
    #[serde(default)]
    pub plafond_jours: Option<f64>,
    #[serde(default)]
    pub periode: String,
}

/// Compteur de l'agent pour la nature d'une absence, absence comprise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteurAbsenceDto {
    pub plafond_jours: f64,
    pub periode: String,
    pub jours_decomptes: f64,
    pub depasse: bool,
}
