//! Types JSON des routes `/voyages/*` (socle 42, lots V0a et V0b : sorties, voyages, budget).
//!
//! Le JSON est **identique** à celui qu'`ent-api` produit (mêmes noms de champs) ; un test d'`ent-api`
//! désérialise de vraies réponses dans ces types. Les états restent des chaînes (`"brouillon"`,
//! `"soumise"`…) : le code d'état est celui du §8.1 de `docs/socles/42_SORTIES_VOYAGES.md`. Aucune
//! règle ici : le serveur décide (droits, états, préconditions) ; `AccesDto` ne sert qu'à masquer
//! les boutons que le serveur refuserait.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Saisie d'une sortie (création, remplacement des champs du projet à la modification).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SortieSaisieDto {
    pub titre: String,
    #[serde(default)]
    pub objectifs: Option<String>,
    pub nature: String,
    pub forme: String,
    pub destination: String,
    #[serde(default)]
    pub pays: Option<String>,
    #[serde(default)]
    pub destination_libelle: Option<String>,
    #[serde(default)]
    pub programme_libelle: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    #[serde(default)]
    pub classes: Vec<Uuid>,
    #[serde(default)]
    pub groupes: Vec<Uuid>,
    #[serde(default)]
    pub effectif_mode: Option<String>,
    #[serde(default)]
    pub places: Option<i32>,
    #[serde(default)]
    pub effectif_eleves_declare: Option<i32>,
    #[serde(default)]
    pub effectif_adultes_declare: Option<i32>,
    #[serde(default)]
    pub besoin_car: bool,
    #[serde(default)]
    pub car_sur_place: bool,
    #[serde(default)]
    pub point_rendez_vous: Option<String>,
    #[serde(default)]
    pub consignes_transport: Option<String>,
    #[serde(default)]
    pub places_encadrant_a_pourvoir: i32,
    /// Dernier jour d'inscription (au plus tard le jour du départ).
    #[serde(default)]
    pub inscription_limite: Option<chrono::NaiveDate>,
    /// Modalités de paiement annoncées aux familles (texte libre).
    #[serde(default)]
    pub paiement_modalites: Option<String>,
}

/// Modification : la version lue et les champs du projet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SortieModifDto {
    pub version: i32,
    #[serde(flatten)]
    pub saisie: SortieSaisieDto,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerieSaisieDto {
    pub libelle: String,
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: u32,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub modele: SortieSaisieDto,
}

/// Sortie telle que le serveur la renvoie après une écriture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SortieDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub serie_id: Option<Uuid>,
    pub reference: String,
    pub titre: String,
    pub objectifs: Option<String>,
    pub nature: String,
    pub forme: String,
    pub destination: String,
    pub pays: Option<String>,
    pub destination_libelle: Option<String>,
    pub programme_libelle: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub porteur_personne_id: Uuid,
    pub etat: String,
    pub etat_retour: Option<String>,
    pub motif_decision: Option<String>,
    pub effectif_mode: String,
    pub places: Option<i32>,
    pub effectif_eleves_declare: Option<i32>,
    pub effectif_adultes_declare: Option<i32>,
    pub besoin_car: bool,
    pub car_sur_place: bool,
    pub point_rendez_vous: Option<String>,
    pub consignes_transport: Option<String>,
    pub places_encadrant_a_pourvoir: i32,
    #[serde(default)]
    pub inscription_limite: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub paiement_modalites: Option<String>,
    pub contournement_devis_motif: Option<String>,
    pub liste_confirmee_le: Option<DateTime<Utc>>,
    pub version: i32,
    pub cree_le: DateTime<Utc>,
    pub modifie_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SortieResumeDto {
    pub id: Uuid,
    pub reference: String,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub destination: String,
    pub destination_libelle: Option<String>,
    pub nature: String,
    pub forme: String,
    pub etat: String,
    pub serie_id: Option<Uuid>,
    pub porteur_nom: Option<String>,
    pub nb_inscrits: Option<i64>,
    pub acces_detail: bool,
    pub est_porteur: bool,
}

/// Droits de l'appelant sur une sortie (affichage seulement : le serveur revérifie).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccesDto {
    pub porteur: bool,
    pub encadrant: bool,
    pub detail: bool,
    pub modifier: bool,
    pub participants: bool,
    pub encadrement: bool,
    pub valider: bool,
    pub autoriser: bool,
    pub budget_valider: bool,
    pub prestataires: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicDto {
    pub id: Uuid,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeDto {
    pub id: Uuid,
    pub ordre: i16,
    #[serde(rename = "type")]
    pub type_etape: String,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
    pub duree_minutes: Option<i32>,
    pub lieu: Option<String>,
    pub note: Option<String>,
    pub appel_requis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeSaisieDto {
    #[serde(rename = "type")]
    pub type_etape: String,
    pub debut: DateTime<Utc>,
    #[serde(default)]
    pub fin: Option<DateTime<Utc>>,
    #[serde(default)]
    pub duree_minutes: Option<i32>,
    #[serde(default)]
    pub lieu: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub appel_requis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncadrantDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticipantDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    /// Ajouté par le porteur hors des classes validées : la direction doit encore l'accepter.
    #[serde(default)]
    pub en_attente_direction: bool,
}

/// Réponse de `POST /voyages/{id}/participants/accepter` : nombre d'élèves qui attendaient.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticipantsAcceptesDto {
    pub acceptes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointAuditDto {
    pub code: String,
    /// `bloquant`, `avertissement` ou `conseil`.
    pub gravite: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProchaineEtapeDto {
    /// `porteur`, `direction`, `comptabilite`, `secretariat`, `personne`.
    pub qui: String,
    pub libelle: String,
    pub commande: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SortieDetailDto {
    pub sortie: SortieDto,
    pub porteur_nom: String,
    pub publics: Vec<PublicDto>,
    pub etapes: Vec<EtapeDto>,
    pub encadrants: Vec<EncadrantDto>,
    pub nb_inscrits: i64,
    pub nb_desistes: i64,
    pub prochaine_etape: ProchaineEtapeDto,
    pub audit: Vec<PointAuditDto>,
    pub acces: AccesDto,
    pub commandes: Vec<CommandeDto>,
}

/// Commande d'état proposée à l'appelant dans l'état actuel (calcul serveur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandeDto {
    pub code: String,
    pub libelle: String,
    pub motif_requis: bool,
    pub danger: bool,
    /// Étapes possibles pour une réouverture.
    pub vers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalDto {
    pub a: DateTime<Utc>,
    pub action: String,
    pub etat_avant: Option<String>,
    pub etat_apres: Option<String>,
    pub champ: Option<String>,
    pub avant: Option<String>,
    pub apres: Option<String>,
    pub motif: Option<String>,
    pub acteur_nom: Option<String>,
}

/// Paramètres d'une commande d'état.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamsCommandeDto {
    #[serde(default)]
    pub version: Option<i32>,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub vers: Option<String>,
    /// Version de budget lue par la comptabilité (`valider-budget`) : on valide ce qu'on a lu (V0b).
    #[serde(default)]
    pub budget_numero: Option<i32>,
    #[serde(default)]
    pub budget_rev: Option<i32>,
    /// `signer-devis` (V0c) : le devis retenu, sa version lue, l'empreinte lue et la confirmation.
    #[serde(default)]
    pub devis_id: Option<Uuid>,
    #[serde(default)]
    pub devis_rev: Option<i32>,
    #[serde(default)]
    pub empreinte: Option<String>,
    #[serde(default)]
    pub confirme: Option<bool>,
    #[serde(default)]
    pub accepte_perime: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatAjoutDto {
    pub ajoutes: Vec<Uuid>,
    pub deja: Vec<Uuid>,
    pub refuses: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub deja_inscrit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatsClasseDto {
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub libelle: String,
    pub eleves: Vec<CandidatDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableauDirectionDto {
    pub a_valider: i64,
    pub budget_a_valider: i64,
    pub a_autoriser: i64,
    pub en_preparation: i64,
    pub ouvertes: i64,
    pub pretes: i64,
    pub a_venir: i64,
    pub validees_de_l_annee: i64,
    pub a_completer: i64,
    pub bloquees_proches: Vec<SortieResumeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoyageFamilleDto {
    pub sortie_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub destination: String,
    pub destination_libelle: Option<String>,
    pub point_rendez_vous: Option<String>,
    pub etat: String,
    pub enfant_prenom: String,
    pub etat_participant: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CirculaireDto {
    pub titre: String,
    pub reference: String,
    pub corps: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatSeanceDto {
    pub sortie_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub ok: bool,
    pub raison: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateEcarteeDto {
    pub jour: NaiveDate,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatSerieDto {
    pub serie_id: Uuid,
    pub sorties: Vec<SortieResumeDto>,
    pub ecartees: Vec<DateEcarteeDto>,
}

// ───────────────────────── Lot V0b : budget, prix annoncé, documents, rappels ─────────────────────────
//
// Tous les montants sont des **centimes entiers** (R-SV16). Le calcul de la part des familles est
// fait par le serveur ; ces types ne contiennent aucune règle.

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalculBudgetDto {
    pub nb_payants: i64,
    pub depenses_total: i64,
    pub depenses_familles: i64,
    pub encadrement: i64,
    pub surcout_handicap: i64,
    pub recettes_total: i64,
    pub recettes_encadrement: i64,
    pub recettes_reduisant_la_part: i64,
    pub marge_pct: i64,
    pub marge: i64,
    pub cout_reel_par_eleve: Option<i64>,
    pub part_familles: Option<i64>,
    pub total_familles: i64,
    pub deficit: i64,
    pub arrondi_pris_en_charge: i64,
    pub excedent: i64,
    pub equilibre: bool,
    pub causes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetLigneDto {
    pub id: Uuid,
    pub sens: String,
    pub poste: String,
    pub libelle: String,
    pub montant_centimes: i64,
    pub source: String,
    pub motif: Option<String>,
    pub affectation: Option<String>,
    pub rang: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetVersionDto {
    pub numero: i32,
    pub etat: String,
    /// Compteur d'écritures : à renvoyer avec chaque écriture et avec la validation.
    pub rev: i32,
    pub nb_payants: i32,
    pub marge_pct: i32,
    pub marge_motif: Option<String>,
    pub motif_revision: Option<String>,
    pub part_familles_centimes: Option<i64>,
    pub cree_le: DateTime<Utc>,
    pub valide_le: Option<DateTime<Utc>>,
    pub lignes: Vec<BudgetLigneDto>,
    pub calcul: CalculBudgetDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrixFigeDto {
    pub rang: i32,
    pub montant_centimes: i64,
    pub cause: String,
    pub motif: Option<String>,
    pub fige_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionResumeDto {
    pub numero: i32,
    pub etat: String,
    pub valide_le: Option<DateTime<Utc>>,
    pub part_familles_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetDto {
    pub sortie_id: Uuid,
    pub a_budget: bool,
    pub obligatoire: bool,
    pub marge_prereglee: i32,
    pub peut_ecrire: bool,
    pub peut_valider: bool,
    pub peut_decider_hausse: bool,
    pub brouillon: Option<BudgetVersionDto>,
    pub validee: Option<BudgetVersionDto>,
    pub historique: Vec<VersionResumeDto>,
    pub prix_fige: Vec<PrixFigeDto>,
    pub prix_courant_centimes: Option<i64>,
    pub hausse_en_attente: bool,
}

/// Ligne de budget envoyée au serveur : le montant est **un texte** au format français (« 1 350,50 »).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneBudgetSaisieDto {
    pub rev: i32,
    pub sens: String,
    pub poste: String,
    pub libelle: String,
    pub montant: String,
    pub motif: Option<String>,
    pub affectation: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamsBudgetDto {
    pub rev: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nb_payants: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marge_pct: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marge_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentDto {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_: String,
    pub nom: String,
    pub taille: i32,
    pub sha256: String,
    pub emis_le: DateTime<Utc>,
    pub version_budget: Option<i32>,
    pub actuel: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RappelDto {
    pub code: String,
    pub jour: String,
    pub jours_avant: i32,
    pub message: String,
}

// ───────────────────────── Engagement des familles (lot VE-A) ─────────────────────────

/// Aperçu avant l'envoi des invitations d'engagement (rien n'est écrit tant que l'organisateur
/// n'a pas confirmé).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApercuEngagementDto {
    pub participants: i64,
    pub a_emettre: i64,
    pub deja_actives: i64,
    /// Titulaires sans compte : non invités ici, à faire signer au guichet.
    pub sans_compte: i64,
    /// Participants sans titulaire de l'autorité parentale : à régler avant l'ouverture.
    pub sans_titulaire: i64,
    /// Inscriptions closes (date limite dépassée ou clôture anticipée).
    #[serde(default)]
    pub inscriptions_closes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneSuiviEngagementDto {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub invitations: i64,
    pub ouvertes: i64,
    pub acceptees: i64,
    pub refusees: i64,
}

/// Ce qu'un titulaire voit d'une sortie à signer pour son enfant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngagementFamilleDto {
    #[serde(default)]
    pub inscriptions_closes: bool,
    pub sortie_id: Uuid,
    pub participant_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub point_rendez_vous: Option<String>,
    pub enfant_prenom: String,
    /// `accepte`, `refuse` ou absent tant que rien n'est signé.
    pub decision: Option<String>,
    pub signable: bool,
    #[serde(default)]
    pub destination_libelle: Option<String>,
    #[serde(default)]
    pub paiement_modalites: Option<String>,
    /// Dernier prix annoncé aux familles.
    #[serde(default)]
    pub prix_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatEngagementDto {
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevoqueesDto {
    pub revoquees: u64,
}

/// Clôture des inscriptions (lot VE-A4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatInscriptionsDto {
    pub closes: bool,
    pub limite: Option<chrono::NaiveDate>,
    pub anticipee: bool,
}

/// « Tout marquer comme lu » : nombre de messages de séjour marqués.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagesLusDto {
    pub marques: u64,
}

// ───────────────────────── Désaccord et guichet papier (lot VE-A2) ─────────────────────────

/// Désaccord déclaré, en attente de la décision de la direction (lisible par la direction seule).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesaccordAttenteDto {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub declare_par: Option<String>,
    pub declare_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignataireDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

/// Un élève de la sortie et les personnes qui ont qualité pour signer pour lui aujourd'hui.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatairesParticipantDto {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub signataires: Vec<SignataireDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CelluleExigenceDto {
    pub code: String,
    pub etat: String,
    pub bloquante: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneExigencesDto {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub cellules: Vec<CelluleExigenceDto>,
    pub manque: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneDto {
    pub avec_image: bool,
    pub avec_soins: bool,
    pub statut: String,
}

/// « Qui manque quoi » d'une sortie (autorisations, soins, image).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatriceExigencesDto {
    pub campagne: Option<CampagneDto>,
    pub codes: Vec<String>,
    pub lignes: Vec<LigneExigencesDto>,
    pub manquants: i64,
    pub bloques: i64,
    pub prets: i64,
    /// Séjour repris de l'ancien ENT (offre l'attestation de coupons papier en masse).
    #[serde(default)]
    pub reprise: bool,
}

// ───────────────────────── Lots V3a et V6a : jour J (appel de départ, retour, appels d'étape) ─────────────────────────

/// `POST /voyages/{id}/appel-depart` : participants (`participant_id`) présents au départ.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelDepartSaisieDto {
    pub presents: Vec<Uuid>,
    /// Assume le départ sans les trousses de PAI non cochées (tracé au journal).
    #[serde(default)]
    pub trousses_absentes_confirmees: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatDepartDto {
    pub attendus: i32,
    pub partis: i32,
    pub absents: i32,
    /// Présents au car mais pas prêts : laissés tels quels, à décider par le responsable.
    pub non_prets_presents: Vec<Uuid>,
}

/// `POST /voyages/{id}/retour` (liste) : `etat` = `rentre`, `remis` ou `parti_seul_autorise`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseSaisieDto {
    pub participant_id: Uuid,
    pub etat: String,
    #[serde(default)]
    pub personne_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatRetourDto {
    pub constates: i32,
    pub restants: Vec<Uuid>,
    pub terminee: bool,
}

/// Un appel d'étape (lot V6a), avec la clé générée par l'appareil et l'heure du geste.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelEtapeSaisieDto {
    pub cle_client: Uuid,
    pub etape_id: Uuid,
    pub fait_le: DateTime<Utc>,
    pub presents: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelEtapeResultatDto {
    pub cle_client: Uuid,
    pub accepte: bool,
    pub deja: bool,
    pub erreur: Option<String>,
    pub attendus: i32,
    pub presents: i32,
    pub absents: i32,
    pub absents_ids: Vec<Uuid>,
    pub differe: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppelEtapeVueDto {
    pub id: Uuid,
    pub etape_id: Uuid,
    pub fait_appareil_le: DateTime<Utc>,
    pub synchronise_le: DateTime<Utc>,
    pub attendus: i32,
    pub presents: i32,
    pub absents: i32,
    pub absents_ids: Vec<Uuid>,
    pub differe: bool,
}

// ───────────────────────── Lot V5a : pendant la sortie (terrain) ─────────────────────────

/// `POST /voyages/{id}/terrain` : `type` = `point_situation`, `retard_retour`, `incident_transport` ou `incident_grave`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainSaisieDto {
    #[serde(rename = "type")]
    pub type_: String,
    pub texte: String,
    /// Obligatoire (et seulement) pour `retard_retour`.
    #[serde(default)]
    pub nouvelle_heure_retour: Option<DateTime<Utc>>,
    /// Proposer un avis aux familles à la direction (jamais pour un incident grave) ; rien n'est envoyé.
    #[serde(default)]
    pub proposer_avis: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainVueDto {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_: String,
    pub texte: String,
    pub nouvelle_heure_retour: Option<DateTime<Utc>>,
    pub avis_propose: bool,
    pub fait_le: DateTime<Utc>,
    #[serde(default)]
    pub avis_familles_le: Option<DateTime<Utc>>,
}

/// `GET /voyages/{id}/alerte-remise` : des nombres seulement, jamais un nom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlerteRemiseDto {
    pub en_alerte: bool,
    pub retour_prevu: DateTime<Utc>,
    pub alerte_a_partir_de: DateTime<Utc>,
    pub restants: i64,
}

// ───────────────────────── Lot V11a : bilan et clôture ─────────────────────────

/// `POST /voyages/{id}/bilan/pedagogique`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanPedagogiqueSaisieDto {
    pub pedagogique: String,
    #[serde(default)]
    pub incidents: Option<String>,
    /// `true` : bilan pédagogique terminé (condition de la clôture).
    #[serde(default)]
    pub termine: bool,
}

/// `POST /voyages/{id}/bilan/decision` : `type` = `excedent_rembourse`, `excedent_affecte` ou `deficit_etablissement`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanDecisionSaisieDto {
    #[serde(rename = "type")]
    pub type_: String,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanDecisionDto {
    #[serde(rename = "type")]
    pub type_: String,
    pub montant_centimes: i64,
    pub motif: Option<String>,
    pub decide_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanDto {
    pub etat_sortie: String,
    pub pedagogique: Option<String>,
    pub incidents: Option<String>,
    pub pedagogique_termine: bool,
    /// Les chiffres ne sont rendus qu'à la comptabilité et à la direction.
    pub cout_reel_centimes: Option<i64>,
    pub recettes_centimes: Option<i64>,
    pub solde_centimes: Option<i64>,
    pub decision: Option<BilanDecisionDto>,
    pub pret_a_clore: bool,
}

/// Facture fournisseur d'une sortie (`GET /voyages/{id}/factures`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactureSortieDto {
    pub id: Uuid,
    pub numero: String,
    pub fournisseur: String,
    pub reference_fournisseur: String,
    pub date_facture: String,
    /// Toutes taxes comprises ; négatif pour un avoir.
    pub ttc_centimes: i64,
    pub etat: String,
    pub imputee: bool,
    /// L'écriture de reclassement au séjour est créée.
    #[serde(default)]
    pub reclassee: bool,
    /// Écriture validée sans section « séjour » : un reclassement peut être proposé.
    #[serde(default)]
    pub reclassable: bool,
}

/// Reclassement proposé (ou créé, quand `ecriture_id` est renseigné).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReclassementDto {
    pub facture_numero: String,
    pub lignes: Vec<LigneReclassementDto>,
    #[serde(default)]
    pub ecriture_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneReclassementDto {
    pub compte_numero: String,
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NatureDemandeDto {
    #[serde(default)]
    pub nature: Option<String>,
    pub choix: Vec<String>,
    pub peut_choisir: bool,
    pub peut_regler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacturesSortieDto {
    pub rattachees: Vec<FactureSortieDto>,
    pub disponibles: Vec<FactureSortieDto>,
    pub total_centimes: i64,
}

// ───────────────────────── Lot V7a : répercussions du cœur sur la sortie ─────────────────────────

/// `GET /voyages/{id}/repercussions` : ni nom ni motif ; `participant_id` se résout dans la liste des participants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepercussionDto {
    pub id: Uuid,
    pub participant_id: Uuid,
    pub eleve_id: Uuid,
    pub evenement_type: String,
    /// `participant_retire` ou `garder_ou_retirer`.
    pub effet: String,
    /// `auto` ou `tache`.
    pub mode: String,
    /// `appliquee`, `a_traiter`, `traitee` ou `ecartee`.
    pub etat: String,
    pub decision: Option<String>,
    pub cree_le: DateTime<Utc>,
    pub traitee_le: Option<DateTime<Utc>>,
}

/// Projet de la programmation annuelle (V10a) : aucune donnée d'élève.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammationDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub titre: String,
    pub forme: String,
    pub destination: String,
    pub public_vise: Option<String>,
    pub objectifs: Option<String>,
    pub effectif_prevu: Option<i32>,
    pub budget_previsionnel_centimes: i64,
    pub etat: String,
    pub version: i32,
    pub deliberation_le: Option<chrono::NaiveDate>,
    pub reference_decision: Option<String>,
    pub decision_motif: Option<String>,
    pub sortie_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammationListeDto {
    pub projets: Vec<ProgrammationDto>,
    pub budget_valide_centimes: i64,
}

/// `POST /voyages-programmation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammationSaisieDto {
    pub titre: String,
    pub forme: String,
    pub destination: String,
    pub public_vise: Option<String>,
    pub objectifs: Option<String>,
    pub effectif_prevu: Option<i32>,
    pub budget_previsionnel: Option<String>,
}

/// `POST /voyages-programmation/{id}/decision`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammationDecisionDto {
    /// `valider` ou `refuser`.
    pub decision: String,
    pub motif: Option<String>,
    pub deliberation_le: Option<chrono::NaiveDate>,
    pub reference: Option<String>,
    pub version: i32,
}

/// `GET /voyages-indicateurs` : des nombres, jamais un nom.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndicateursDto {
    pub sorties_par_etat: Vec<(String, i64)>,
    pub participants: i64,
    pub partis: i64,
    pub taux_depart_bps: Option<i64>,
    pub cout_moyen_centimes: Option<i64>,
    pub aides_centimes: Option<i64>,
    pub programmation_proposee: i64,
    pub programmation_validee: i64,
    pub programmation_budget_valide_centimes: i64,
}

/// Une délibération du conseil d'administration (V8a) : aucune donnée d'élève.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliberationLigneDto {
    pub id: Uuid,
    /// `favorable` ou `defavorable`.
    pub decision: String,
    pub deliberation_le: chrono::NaiveDate,
    pub reference: Option<String>,
    pub transmise_le: Option<chrono::NaiveDate>,
    pub executoire_le: Option<chrono::NaiveDate>,
    pub cree_le: DateTime<Utc>,
}

/// `GET /voyages/{id}/deliberation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliberationDto {
    pub historique: Vec<DeliberationLigneDto>,
    pub executoire: bool,
    pub circuit_public: bool,
}

/// `POST /voyages/{id}/deliberation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliberationSaisieDto {
    pub decision: String,
    pub deliberation_le: chrono::NaiveDate,
    pub reference: Option<String>,
    pub transmise_le: Option<chrono::NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArianeLigneDto {
    pub id: Uuid,
    /// `declaree` ou `retiree`.
    pub action: String,
    pub declaree_le: Option<chrono::NaiveDate>,
    pub reference: Option<String>,
    pub motif: Option<String>,
    pub cree_le: DateTime<Utc>,
}

/// `GET /voyages/{id}/ariane`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArianeDto {
    pub requise: bool,
    pub declaree: bool,
    pub historique: Vec<ArianeLigneDto>,
}

/// `POST /voyages/{id}/ariane`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArianeSaisieDto {
    pub declaree_le: chrono::NaiveDate,
    pub reference: Option<String>,
}

/// `GET /voyages-conservation` : durée de conservation d'une catégorie de données de voyage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationRegleDto {
    pub categorie: String,
    pub duree_defaut_jours: i32,
    pub duree_jours: i32,
    pub personnalisee: bool,
    pub modifiable: bool,
    pub purge_ici: bool,
}

/// `GET /voyages-conservation/echeances`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationEcheanceDto {
    pub categorie: String,
    pub a_purger: i64,
}

/// `GET /voyages-conservation/purges` : trace d'une purge (jamais un nom).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationPurgeDto {
    pub categorie: String,
    pub nb_lignes: i32,
    pub nb_objets: i32,
    pub fait_le: DateTime<Utc>,
}

/// `POST /voyages-conservation/{categorie}/purge`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationPurgeResultatDto {
    pub categorie: String,
    pub nb_lignes: i64,
    pub objets: Vec<String>,
}

/// Réglages de l'argent des sorties (`GET` / `PUT /voyages/argent/reglages`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesArgentSortieDto {
    pub collecte_organisateur: bool,
    pub cheques_vacances: bool,
    pub alerte_acompte_jours: i32,
}

/// `GET /voyages/{id}/impact-cours` (VOY-285, VOY-206).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SeanceVideeDto {
    pub jour: chrono::NaiveDate,
    pub heure_debut: chrono::NaiveTime,
    pub heure_fin: chrono::NaiveTime,
    pub classe: String,
    pub matiere: String,
    pub partants: i64,
    pub effectif: i64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ImpactCoursDto {
    pub seances: Vec<SeanceVideeDto>,
    pub professeurs: usize,
    pub conflits: Vec<String>,
    /// VOY-282 : élèves des classes concernées qui ne partent pas et restent à accueillir (« Nom Prénom (classe) »).
    #[serde(default)]
    pub non_partants: Vec<String>,
}

/// VOY-272 : une chambre du séjour et ses occupants (élèves participants et adultes encadrants).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChambreDto {
    pub libelle: String,
    #[serde(default)]
    pub accessible: bool,
    pub capacite: i32,
    #[serde(default)]
    pub participants: Vec<uuid::Uuid>,
    #[serde(default)]
    pub encadrants: Vec<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChambresBody {
    pub chambres: Vec<ChambreDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonneChambreDto {
    pub participant_id: Option<uuid::Uuid>,
    pub encadrant_id: Option<uuid::Uuid>,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanChambresDto {
    pub chambres: Vec<ChambreDto>,
    /// Toutes les personnes à loger, réparties ou non.
    pub personnes: Vec<PersonneChambreDto>,
    pub avertissements: Vec<String>,
    pub modifiable: bool,
}
