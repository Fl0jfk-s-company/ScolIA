//! Rendez-vous d'inscription et portes ouvertes (socle 3, INS-20 à INS-24) : formulaires publics et écrans
//! de l'équipe. Les jours et heures saisis sont ceux de Paris ; les instants voyagent en UTC.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Réponse sans contenu des actions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccuseDto {
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JetonLienBody {
    pub jeton: String,
}

// ---------------------------------------------------------------- Rendez-vous

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RdvDirectionBody {
    pub code: String,
    pub libelle: String,
    pub actif: bool,
    pub motif: String,
    pub lieu: String,
    pub adresse: String,
    pub telephone: String,
    pub texte_accueil: String,
    pub destinataires: Vec<String>,
    pub horizon_jours: i32,
    pub delai_min_heures: i32,
    pub annulation_min_heures: i32,
    pub reconfirmation_jours: i32,
    pub dossier_obligatoire: bool,
    /// Mois de conservation des rendez-vous passés (1 à 60).
    #[serde(default = "conservation_par_defaut")]
    pub conservation_mois: i32,
}

/// Conservation par défaut des rendez-vous et des visiteurs.
pub fn conservation_par_defaut() -> i32 {
    12
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvDirectionDto {
    pub id: Uuid,
    #[serde(flatten)]
    pub reglages: RdvDirectionBody,
}

/// Ce que le public voit d'une direction : ni destinataires ni réglages internes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvDirectionPubliqueDto {
    pub code: String,
    pub libelle: String,
    pub motif: String,
    pub lieu: String,
    pub adresse: String,
    pub telephone: String,
    pub texte_accueil: String,
    pub dossier_obligatoire: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvCreneauDto {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub places_restantes: i64,
}

/// Grille de créneaux : un jour, de `de` à `a` (heures « HH:MM » de Paris), par pas de `duree_min`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvGenererBody {
    pub jour: NaiveDate,
    pub de: String,
    pub a: String,
    pub duree_min: i32,
    #[serde(default)]
    pub capacite: Option<i32>,
    #[serde(default)]
    pub hote: String,
    /// Nombre de semaines suivantes qui reçoivent la même grille.
    #[serde(default)]
    pub semaines_de_plus: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvCreneauGestionDto {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub capacite: i32,
    pub pris: i64,
    pub hote: String,
    pub ferme: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RdvReserverBody {
    pub direction: String,
    pub creneau_id: Uuid,
    #[serde(default)]
    pub dossier_id: Option<Uuid>,
    #[serde(default)]
    pub responsable_nom: String,
    #[serde(default)]
    pub telephone: String,
    #[serde(default)]
    pub eleve_prenom: String,
    #[serde(default)]
    pub eleve_nom: String,
    #[serde(default)]
    pub eleve_naissance: Option<NaiveDate>,
    #[serde(default)]
    pub niveau: String,
    #[serde(default)]
    pub regime: String,
    #[serde(default)]
    pub etablissement_origine: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvDossierDto {
    pub id: Uuid,
    pub eleve: String,
    pub niveau: String,
}

/// Espace du responsable vérifié : ses dossiers déposés et ses rendez-vous.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvEspaceDto {
    pub email: String,
    pub dossiers: Vec<RdvDossierDto>,
    pub rendez_vous: Vec<RdvFamilleDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvFamilleDto {
    pub direction: String,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub statut: String,
    pub eleve: String,
    pub lieu: String,
    pub adresse: String,
    pub telephone: String,
    pub reconfirme: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvDeplacerLienBody {
    pub jeton: String,
    pub creneau_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RdvGestionDto {
    pub id: Uuid,
    pub direction_id: Uuid,
    pub direction: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub statut: String,
    pub email: String,
    pub responsable_nom: String,
    pub telephone: String,
    pub eleve_prenom: String,
    pub eleve_nom: String,
    pub eleve_naissance: Option<NaiveDate>,
    pub niveau: String,
    pub regime: String,
    pub etablissement_origine: String,
    pub dossier_id: Option<Uuid>,
    /// Enfants de la même adresse déjà scolarisés (préparation de l'entretien).
    pub fratrie: Vec<String>,
    pub note_interne: String,
    pub mot_famille: String,
    pub reconfirme: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RdvActionBody {
    /// `annuler` · `replanifier` · `confirmer` · `renvoyer` · `deplacer` · `honore` · `non_venu` · `note`.
    pub action: String,
    /// Mot à la famille (annulation, autre créneau) ou note interne (`note`).
    #[serde(default)]
    pub message: String,
    /// Déplacement : un créneau…
    #[serde(default)]
    pub creneau_id: Option<Uuid>,
    /// … ou un horaire hors créneaux (« 2027-03-04 » et « 14:30 », heure de Paris).
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    #[serde(default)]
    pub heure: Option<String>,
}

// ---------------------------------------------------------- Portes ouvertes

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PoEditionBody {
    pub titre: String,
    pub jour: NaiveDate,
    pub adresse: String,
    pub plan_url: String,
    pub telephone: String,
    pub texte_accueil: String,
    pub destinataires: Vec<String>,
    pub max_personnes: i32,
    /// Mois de conservation des visiteurs après le jour J (1 à 60).
    #[serde(default = "conservation_par_defaut")]
    pub conservation_mois: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoEditionDto {
    pub id: Uuid,
    pub statut: String,
    #[serde(flatten)]
    pub reglages: PoEditionBody,
    pub inscrits: i64,
    pub venus: i64,
    pub note_moyenne: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoCyclePlaces {
    pub cycle: String,
    pub places: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoGrilleBody {
    pub de: String,
    pub a: String,
    pub duree_min: i32,
    pub cycles: Vec<PoCyclePlaces>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoCreneauPublicDto {
    pub id: Uuid,
    pub cycle: String,
    pub heure: String,
    pub places_restantes: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoPubliqueDto {
    pub titre: String,
    pub jour: NaiveDate,
    pub adresse: String,
    pub plan_url: String,
    pub telephone: String,
    pub texte_accueil: String,
    pub max_personnes: i32,
    pub creneaux: Vec<PoCreneauPublicDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PoInscriptionBody {
    pub creneau_id: Uuid,
    pub nom: String,
    #[serde(default)]
    pub prenom: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub telephone: String,
    #[serde(default)]
    pub nb_personnes: i32,
    #[serde(default)]
    pub niveau_enfant: String,
    /// Piège à robots : champ invisible, doit rester vide.
    #[serde(default)]
    pub site_web: String,
    /// Accueil seulement, à la modification : prévenir le visiteur.
    #[serde(default)]
    pub prevenir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoMaVisiteDto {
    pub titre: String,
    pub jour: NaiveDate,
    pub heure: String,
    pub cycle: String,
    pub adresse: String,
    pub telephone: String,
    pub statut: String,
    pub creneau_id: Uuid,
    /// La visite est passée et aucun avis n'a encore été donné.
    pub avis_attendu: bool,
    pub creneaux: Vec<PoCreneauPublicDto>,
    /// Code à présenter à l'accueil (image SVG tracée par le serveur) ; absent si la visite est annulée.
    #[serde(default)]
    pub qr_svg: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoChangerBody {
    pub jeton: String,
    pub creneau_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoAvisBody {
    pub jeton: String,
    pub note: i16,
    #[serde(default)]
    pub commentaire: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoVisiteurDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub email: String,
    pub telephone: String,
    pub nb_personnes: i32,
    pub niveau_enfant: String,
    pub origine: String,
    pub statut: String,
    pub avis_note: Option<i16>,
    pub avis_commentaire: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoAffectationDto {
    pub id: Uuid,
    pub role: String,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoAffectationBody {
    pub role: String,
    pub nom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoCreneauPlanningDto {
    pub id: Uuid,
    pub cycle: String,
    pub heure: String,
    pub duree_min: i32,
    pub places: i32,
    pub restantes: i64,
    pub visiteurs: Vec<PoVisiteurDto>,
    pub equipe: Vec<PoAffectationDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoPlanningDto {
    pub edition: PoEditionDto,
    pub creneaux: Vec<PoCreneauPlanningDto>,
}

/// Demande d'avis : `venus`, `absents` ou `tous` ; une seule fois par visiteur.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoDemandeAvisBody {
    pub cible: String,
}

/// Nouvelle édition avec les mêmes créneaux.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoReconduireBody {
    pub jour: NaiveDate,
    pub titre: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoStatutBody {
    pub statut: String,
}
