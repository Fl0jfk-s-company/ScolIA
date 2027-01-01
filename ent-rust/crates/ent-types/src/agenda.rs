//! Types JSON des routes `/agenda/*` (socle 19, lot AG1 : événements, vue agenda calculée).
//!
//! Le JSON est celui qu'`ent-db` / `ent-api` produisent (mêmes types, partagés). États en chaînes
//! (`"brouillon"`, `"publie"`, `"annule"`, `"clos"`). Aucune règle ici : le serveur décide (droits,
//! audience sous les droits de l'auteur, minimisation R-AG5). Le frontend ne déduit rien.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un type d'événement proposé à la saisie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeAgenda {
    pub code: String,
    pub libelle: String,
    pub famille: String,
}

/// Types d'événements intégrés : (code, libellé, famille).
pub const TYPES_INTEGRES: &[(&str, &str, &str)] = &[
    ("reunion", "Réunion", "reunion"),
    ("reunion_parents", "Réunion avec les familles", "reunion"),
    ("formation", "Formation", "reunion"),
    ("evenement", "Événement", "evenement"),
    (
        "feuille_semaine",
        "Feuille de semaine de l'établissement",
        "evenement",
    ),
    ("manifestation", "Manifestation", "manifestation"),
    ("journee_banalisee", "Journée banalisée", "journee"),
];

/// Sources de la vue agenda (R-AG1 : l'agenda lit les sources, il ne les recopie pas).
pub const SOURCES: &[&str] = &[
    "evenements",
    "rendez_vous",
    "edt",
    "calendrier",
    "sorties",
    "semaine_etablissement",
    "echeances",
    "partages",
];

/// Type d'événement de la feuille de semaine de l'établissement (calque `semaine_etablissement`).
pub const TYPE_FEUILLE_SEMAINE: &str = "feuille_semaine";

/// Saisie d'un créneau de la feuille de semaine (direction) : toujours publié, visible de tout
/// l'établissement ; les `notes` ne sont lisibles que de leur auteur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauSemaine {
    pub jour: NaiveDate,
    pub titre: String,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub lieu: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Un élément de la vue agenda, **déjà minimisé pour son lecteur** (R-AG5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementAgenda {
    /// Source (`evenements`, `rendez_vous`, `edt`, `calendrier`, `sorties`).
    pub source: String,
    /// Identifiant dans la source (`evenement`, créneau…) : sert à ouvrir le détail.
    pub id: Option<Uuid>,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    /// Jour et heures **dans le fuseau de l'établissement** (calculés par le serveur : l'écran n'a
    /// aucun fuseau à deviner). `heure_*` absentes pour une journée entière.
    pub jour: NaiveDate,
    /// Dernier jour (inclus) d'un élément sur plusieurs jours ; égal à `jour` sinon.
    pub jour_fin: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    pub journee_entiere: bool,
    pub lieu: Option<String>,
    /// `publie`, `brouillon`, `annule`, `clos` (événements) ; `prevue`, `annulee`… (séances).
    pub statut: String,
    /// Type d'événement ou nature de l'élément.
    pub nature: String,
    /// Rôle du lecteur : `organisateur`, `invite`, `famille`, `lecteur`.
    pub role: Option<String>,
    /// Réponse du lecteur à l'invitation (`en_attente`, `oui`, `non`, `peut_etre`).
    pub reponse: Option<String>,
    /// Enfant concerné (vue famille) : jamais pour les personnels.
    pub eleve_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceIndisponible {
    pub source: String,
    pub raison: String,
}

/// Vue agenda d'une plage (≤ 42 jours). Une source absente est **dite** (jamais un silence).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VueAgenda {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub elements: Vec<ElementAgenda>,
    pub sources_indisponibles: Vec<SourceIndisponible>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouveauCoupon {
    pub question: String,
    pub choix: Vec<String>,
}

/// Saisie d'un événement. Heure murale (jour + heures) : le serveur la convertit avec le fuseau de
/// l'établissement. Sans heures : journée entière (de `jour` à `jour_fin` inclus).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelEvenement {
    pub type_code: String,
    pub titre: String,
    #[serde(default)]
    pub description: Option<String>,
    pub jour: NaiveDate,
    #[serde(default)]
    pub jour_fin: Option<NaiveDate>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_texte: Option<String>,
    /// `etablissement`, `participants` (défaut) ou `restreint`.
    #[serde(default)]
    pub confidentialite: Option<String>,
    /// Comptes du personnel invités nominativement.
    #[serde(default)]
    pub invites: Vec<Uuid>,
    #[serde(default)]
    pub coupon: Option<NouveauCoupon>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelleSerie {
    /// Le premier jour de la série est `modele.jour`.
    pub modele: NouvelEvenement,
    /// 1 = lundi … 7 = dimanche.
    pub jours_semaine: Vec<i16>,
    #[serde(default)]
    pub intervalle_semaines: Option<i16>,
    pub au: NaiveDate,
}

/// Modification d'un événement. Les champs absents ne changent pas. `portee` : `occurrence`
/// (défaut), `suivantes` ou `toutes` (séries). `version` : celle lue (conflit → 409).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModifEvenement {
    pub version: i32,
    #[serde(default)]
    pub portee: Option<String>,
    #[serde(default)]
    pub titre: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_texte: Option<String>,
    #[serde(default)]
    pub confidentialite: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudienceDto {
    /// `classe`, `niveau`, `groupe`, `etablissement` (familles) ou `tous_personnels`.
    pub kind: String,
    #[serde(default)]
    pub cible_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApercuPublication {
    pub nb_familles: usize,
    pub nb_responsables: usize,
    pub nb_personnels: usize,
    /// Élèves de l'audience que l'auteur n'a pas le droit d'atteindre (R-AG8) : exclus.
    pub exclus_hors_droits: usize,
    /// Empreinte du calcul : à renvoyer pour confirmer (l'audience peut changer entre-temps).
    pub empreinte: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DemandePublication {
    pub audiences: Vec<AudienceDto>,
    /// Série : `occurrence` (défaut), `suivantes` ou `toutes` (occurrences encore en brouillon).
    #[serde(default)]
    pub portee: Option<String>,
    #[serde(default)]
    pub empreinte: Option<String>,
    /// Vrai pour obtenir seulement l'aperçu (rien n'est écrit).
    #[serde(default)]
    pub apercu_seulement: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticipantDto {
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub role: String,
    pub obligatoire: bool,
    pub reponse: String,
    pub motif_excuse: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CouponDto {
    pub question: String,
    pub choix: Vec<String>,
    /// Décompte (organisateur seulement) : une entrée par choix.
    #[serde(default)]
    pub decompte: Option<Vec<i64>>,
    /// Choix du lecteur (1..3), s'il a répondu.
    #[serde(default)]
    pub mon_choix: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvenementDetail {
    pub id: Uuid,
    pub type_code: String,
    pub titre: String,
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    /// Jour et heures dans le fuseau de l'établissement (calculés par le serveur).
    pub jour: NaiveDate,
    pub jour_fin: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    pub journee_entiere: bool,
    pub lieu: Option<String>,
    pub confidentialite: String,
    pub statut: String,
    pub motif_annulation: Option<String>,
    pub serie_id: Option<Uuid>,
    pub occurrence_detachee: bool,
    pub version: i32,
    pub organisateur_user_id: Uuid,
    pub organisateur_nom: Option<String>,
    /// Le lecteur est l'organisateur (boutons de gestion).
    pub je_suis_organisateur: bool,
    pub ma_reponse: Option<String>,
    /// Liste complète : organisateur seulement. Les invités ne voient que les décomptes.
    #[serde(default)]
    pub participants: Option<Vec<ParticipantDto>>,
    pub nb_oui: i64,
    pub nb_non: i64,
    pub nb_peut_etre: i64,
    pub nb_en_attente: i64,
    #[serde(default)]
    pub coupon: Option<CouponDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReponseInvitation {
    /// `oui`, `non` ou `peut_etre`.
    pub reponse: String,
    #[serde(default)]
    pub motif_excuse: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReponseCoupon {
    /// 1, 2 ou 3.
    pub choix: i16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnnulationEvenement {
    pub motif: String,
    #[serde(default)]
    pub portee: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaitJournal {
    pub action: String,
    pub par_user_id: Option<Uuid>,
    pub le: DateTime<Utc>,
    pub avant: Option<String>,
    pub apres: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvenementCree {
    pub id: Uuid,
    pub serie_id: Option<Uuid>,
    pub nb_occurrences: usize,
}

// ───────────────────────────── Réservation de lieux (AG3) et disponibilités (AG2) ─────────────────────────────

/// Mode de réservation d'une salle (D-058) : réglage **par salle**, salles de classe comprises.
pub const MODES_LIEU: [&str; 3] = ["toujours", "sur_validation", "jamais"];

/// Recherche d'une salle libre sur un créneau (jour et heures murales de l'établissement).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RechercheSalle {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    #[serde(default)]
    pub capacite_min: Option<i32>,
    #[serde(default)]
    pub type_salle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SalleDispo {
    pub salle_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub capacite: Option<i32>,
    pub type_salle: String,
    pub site: Option<String>,
    /// `toujours` ou `sur_validation` (la demande est alors soumise au valideur).
    pub mode: String,
    /// Pourquoi une salle de classe est libre (« cours de 4B supprimé »), jamais le motif d'absence.
    pub raison_libre: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SerieReservation {
    /// 1 = lundi … 7 = dimanche.
    pub jours_semaine: Vec<i16>,
    #[serde(default)]
    pub intervalle_semaines: Option<i16>,
    pub au: NaiveDate,
}

/// AGD-241 : demande d'échange de salle avec un cours. Une demande, jamais une écriture de l'emploi du temps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemandeEchangeSalle {
    pub salle_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelleReservation {
    pub salle_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub intitule: String,
    #[serde(default)]
    pub matiere: Option<String>,
    #[serde(default)]
    pub classe: Option<String>,
    /// `enseignement`, `reunion`, `evenement` ou `autre` (défaut).
    #[serde(default)]
    pub motif_categorie: Option<String>,
    #[serde(default)]
    pub effectif: Option<i32>,
    #[serde(default)]
    pub mise_en_place: Option<String>,
    /// Lisible du demandeur, du bénéficiaire et du gestionnaire seulement.
    #[serde(default)]
    pub commentaire: Option<String>,
    /// Réservation pour un collègue (il est prévenu).
    #[serde(default)]
    pub pour_user_id: Option<Uuid>,
    #[serde(default)]
    pub serie: Option<SerieReservation>,
    /// Série : accepter d'écrire les occurrences libres quand d'autres sont en conflit.
    #[serde(default)]
    pub confirmer_partiel: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OccurrenceReservation {
    pub jour: NaiveDate,
    pub reservation_id: Option<Uuid>,
    /// `confirmee` ou `demandee` quand écrite.
    pub statut: Option<String>,
    /// Pourquoi l'occurrence n'est pas possible (qui occupe, hors horizon…).
    pub conflit: Option<String>,
}

/// Rapport **par occurrence** (ND-02) : rien n'est perdu en silence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RapportReservation {
    /// Faux quand une série en conflit attend la confirmation de l'auteur : rien n'a été écrit.
    pub ecrit: bool,
    pub occurrences: Vec<OccurrenceReservation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReservationVue {
    pub id: Uuid,
    pub salle_id: Uuid,
    pub salle_libelle: String,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub intitule: String,
    pub motif_categorie: String,
    pub demandeur_nom: Option<String>,
    pub pour_nom: Option<String>,
    pub statut: String,
    pub effectif: Option<i32>,
    pub mise_en_place: Option<String>,
    /// Absent pour qui n'est ni demandeur, ni bénéficiaire, ni gestionnaire.
    #[serde(default)]
    pub commentaire: Option<String>,
    pub je_suis_demandeur: bool,
    pub serie_id: Option<Uuid>,
    pub motif_decision: Option<String>,
    #[serde(default)]
    pub matiere: Option<String>,
    #[serde(default)]
    pub classe: Option<String>,
    /// Bénéficiaire (collègue), pour préremplir la modification ; lu des parties et du gestionnaire.
    #[serde(default)]
    pub pour_user_id: Option<Uuid>,
    /// Le lecteur peut déplacer, modifier ou annuler cette réservation.
    #[serde(default)]
    pub modifiable: bool,
    /// Le lecteur est le demandeur ou le bénéficiaire ; sinon (gestionnaire), annuler exige un motif.
    #[serde(default)]
    pub concerne: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoursSalleVue {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    #[serde(default)]
    pub matiere: Option<String>,
    /// Professeur (ou remplaçant) : selon le réglage `salles.planning_montre_professeur`. Jamais de motif.
    #[serde(default)]
    pub professeur: Option<String>,
}

/// Salle indisponible (travaux, examen, fermeture) sur une plage du planning.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IndisponibleVue {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibereeVue {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    /// « cours de 4B supprimé » : jamais le motif d'absence du professeur.
    pub raison: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanningSalle {
    pub salle_id: Uuid,
    pub salle_libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub reservations: Vec<ReservationVue>,
    pub cours: Vec<CoursSalleVue>,
    pub liberees: Vec<LibereeVue>,
    #[serde(default)]
    pub indisponibles: Vec<IndisponibleVue>,
    /// Lignes de la grille : la grille horaire de l'établissement, sinon des heures pleines à partir
    /// du réglage `salles.heure_debut_journee` (8 h 30 par défaut).
    #[serde(default)]
    pub creneaux: Vec<CreneauGrilleSalle>,
    /// `A` ou `B` pour la semaine affichée ; absent sans calendrier d'alternance.
    #[serde(default)]
    pub semaine_ab: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauGrilleSalle {
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
}

/// `GET /agenda/lieux` : une salle du référentiel, avec sa règle de réservation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LieuResume {
    pub salle_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub capacite: Option<i32>,
    pub type_salle: String,
    pub site: Option<String>,
    /// `toujours`, `sur_validation` ou `jamais` (salle « non réservable » comprise).
    pub mode: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonneResume {
    pub user_id: Uuid,
    pub nom: String,
}

/// `GET /agenda/lieux/contexte` : ce que le lecteur peut faire, et les réglages de l'établissement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContexteLieux {
    pub gestionnaire: bool,
    pub peut_parametrer: bool,
    pub peut_reserver_pour_collegue: bool,
    /// Comptes du personnel, pour réserver à leur place ou désigner un valideur.
    pub collegues: Vec<PersonneResume>,
    /// Demandes en attente dont le lecteur est le valideur.
    pub a_valider: Vec<ReservationVue>,
    pub reserver_pour_collegue_ouvert: bool,
    pub confirmation_demandeur: bool,
    pub planning_montre_professeur: bool,
    /// Matières du référentiel, proposées à la saisie (le texte reste libre).
    #[serde(default)]
    pub matieres: Vec<String>,
    /// Classes de l'année courante, proposées à la saisie.
    #[serde(default)]
    pub classes: Vec<String>,
    /// Début de journée de la grille (« HH:MM ») quand aucune grille horaire n'est saisie.
    #[serde(default)]
    pub heure_debut_journee: String,
}

/// `POST /agenda/reservations/{id}/modifier` : déplacer (salle, jour, heures) ou corriger. Un champ
/// absent reste inchangé. Avec `portee = "serie"`, les occurrences à venir changent ensemble (salle,
/// heures, texte ; jamais le jour).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModificationReservation {
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub intitule: Option<String>,
    /// Texte vide : efface.
    #[serde(default)]
    pub matiere: Option<String>,
    #[serde(default)]
    pub classe: Option<String>,
    #[serde(default)]
    pub commentaire: Option<String>,
    /// Nouveau bénéficiaire ; l'identifiant nul (ou celui du demandeur) = plus de bénéficiaire.
    #[serde(default)]
    pub pour_user_id: Option<Uuid>,
    #[serde(default)]
    pub portee: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnnulationReservation {
    /// Obligatoire pour le gestionnaire qui annule la réservation d'un autre.
    #[serde(default)]
    pub motif: Option<String>,
    /// `occurrence` (défaut) ou `serie` (les occurrences à venir).
    #[serde(default)]
    pub portee: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionReservation {
    pub accepter: bool,
    /// Obligatoire pour un refus.
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegleLieu {
    pub mode: String,
    #[serde(default)]
    pub valideur_user_id: Option<Uuid>,
    pub delai_min_heures: i32,
    pub duree_max_minutes: i32,
    pub horizon_jours: i32,
}

impl Default for RegleLieu {
    fn default() -> Self {
        Self {
            mode: "toujours".into(),
            valideur_user_id: None,
            delai_min_heures: 0,
            duree_max_minutes: 600,
            horizon_jours: 56,
        }
    }
}

/// Disponibilité d'une personne sur un créneau (AG2) : libre / occupé, **jamais** le motif (R-AG6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DisponibilitePersonne {
    pub user_id: Uuid,
    pub nom: Option<String>,
    /// `libre`, `occupe` ou `non_communique` (santé, social : occupation protégée, R-AG37).
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlageCommune {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

// ───────────────────────── Rendez-vous individuels (lot AG4) ─────────────────────────

/// Natures de rendez-vous ; les cinq dernières sont **restreintes** (R-AG7 : logistique seule).
pub const NATURES_RDV: &[&str] = &[
    "scolaire",
    "vie_scolaire",
    "direction",
    "orientation",
    "convocation",
    "psychologue",
    "infirmerie",
    "social",
    "disciplinaire",
    "protection",
];

/// Motifs courts d'une demande (liste fermée, texte libre facultatif à côté).
/// Modalités d'un rendez-vous, celles de la base : le serveur refuse toute autre valeur.
pub const MODALITES_RDV: [&str; 3] = ["sur_place", "visio", "telephone"];

pub const MOTIFS_RDV: &[&str] = &[
    "resultats",
    "comportement",
    "assiduite",
    "orientation",
    "organisation",
    "sante_logistique",
    "autre",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauPropose {
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

/// Le personnel propose (AGD-150, 159, 176) : 1 à 5 créneaux, ou un rendez-vous déjà convenu (`deja_convenu`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProposerRdv {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub nature: Option<String>,
    pub motif_categorie: String,
    #[serde(default)]
    pub motif_detail: Option<String>,
    pub creneaux: Vec<CreneauPropose>,
    #[serde(default)]
    pub modalite: Option<String>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_texte: Option<String>,
    /// Inviter l'élève (mineur : jamais seul ; majeur : il décide).
    #[serde(default)]
    pub inviter_eleve: bool,
    /// Convocation obligatoire (AGD-176) : droit `agenda.rdv.convoquer`, titre neutre.
    #[serde(default)]
    pub obligatoire: bool,
    /// Rendez-vous déjà convenu (téléphone, couloir) : confirmé d'office sur le premier créneau.
    #[serde(default)]
    pub deja_convenu: bool,
}

/// La famille ou l'élève majeur demande (AGD-151).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DemanderRdv {
    pub eleve_id: Uuid,
    pub hote_user_id: Uuid,
    pub motif_categorie: String,
    #[serde(default)]
    pub motif_detail: Option<String>,
    #[serde(default)]
    pub modalite: Option<String>,
    #[serde(default)]
    pub accessibilite: bool,
    #[serde(default)]
    pub interprete: bool,
}

/// L'hôte répond à une demande ou propose de nouveaux créneaux (AGD-153, 161, 171).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProposerCreneaux {
    pub creneaux: Vec<CreneauPropose>,
    #[serde(default)]
    pub modalite: Option<String>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_texte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotifRdv {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChoixCreneau {
    pub proposition_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarquerRdv {
    /// `honore` ou `non_venu`.
    pub issue: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SuiteRdv {
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AjouterParticipantRdv {
    pub user_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropositionVue {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParticipantRdvVue {
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub role: String,
    pub informe_seulement: bool,
}

/// Projection d'un rendez-vous selon le lecteur. Une famille ne voit ni la suite, ni l'hôte restreint ;
/// un `informe_seulement` ne voit ni heure ni lieu (R-AG12).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RdvVue {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub eleve_nom: Option<String>,
    pub nature: String,
    pub restreint: bool,
    pub hote_user_id: Uuid,
    pub hote_nom: Option<String>,
    pub statut: String,
    pub initiative: String,
    pub motif_categorie: String,
    pub motif_detail: Option<String>,
    pub modalite: String,
    pub salle_libelle: Option<String>,
    pub lieu_texte: Option<String>,
    pub debut: Option<DateTime<Utc>>,
    pub fin: Option<DateTime<Utc>>,
    pub obligatoire: bool,
    pub propositions: Vec<PropositionVue>,
    pub participants: Vec<ParticipantRdvVue>,
    pub je_suis_hote: bool,
    pub informe_seulement: bool,
    pub motif_dernier_fait: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaitRdvVue {
    pub fait: String,
    pub le: DateTime<Utc>,
    pub par_nom: Option<String>,
    pub motif_public: Option<String>,
}

/// Fiche de l'hôte (AGD-175) : le rendez-vous, l'historique avec lui ou son service, la suite.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FicheRdv {
    pub rdv: RdvVue,
    pub faits: Vec<FaitRdvVue>,
    pub suites: Vec<String>,
    pub precedents: Vec<RdvVue>,
}

// ───────────────────────── Campagnes de rendez-vous (lot AG5, première tranche) ─────────────────────────

/// Natures d'une campagne (jamais une nature restreinte : la logistique d'une soirée n'est pas sensible).
pub const NATURES_CAMPAGNE: &[&str] = &["scolaire", "orientation", "direction"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelleCampagne {
    pub nom: String,
    #[serde(default)]
    pub nature: Option<String>,
    /// Durée d'un créneau en minutes (5 à 60, 10 par défaut).
    #[serde(default)]
    pub duree_min: Option<i16>,
    #[serde(default)]
    pub ouverture_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub fermeture_le: Option<DateTime<Utc>>,
    /// Plafond de rendez-vous par famille (12 par défaut, 1 à 30).
    #[serde(default)]
    pub plafond_par_famille: Option<i16>,
    /// Un seul rendez-vous par hôte et par enfant (vrai par défaut).
    #[serde(default)]
    pub un_par_hote: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AjouterHoteCampagne {
    pub user_id: Uuid,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub modalite: Option<String>,
}

/// Génère les créneaux d'un hôte (ou de tous) sur un jour, heures murales de l'établissement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GenererCreneaux {
    #[serde(default)]
    pub hote_user_id: Option<Uuid>,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    /// Ne pas proposer de créneau pendant les cours ou les rendez-vous de l'hôte (oui par défaut).
    #[serde(default)]
    pub eviter_occupations: Option<bool>,
}

/// Ajouter comme hôtes tous les professeurs d'une classe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AjouterHotesClasse {
    pub classe_id: Uuid,
    /// `sur_place` (défaut), `telephone` ou `visio`.
    #[serde(default)]
    pub modalite: Option<String>,
}

/// Élève dont la famille n'a pris aucun rendez-vous dans une campagne.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EleveSansRdv {
    pub eleve_id: Uuid,
    pub nom: String,
    pub classe: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReserverCreneau {
    pub eleve_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BloquerCreneau {
    pub bloque: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoteCampagneVue {
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub salle_libelle: Option<String>,
    pub modalite: String,
    pub creneaux: i64,
    pub reserves: i64,
}

/// Vue de l'organisateur : états, hôtes et aperçu (ratio, capacité) ; aucun nom de famille.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneVue {
    pub id: Uuid,
    pub nom: String,
    pub nature: String,
    pub statut: String,
    pub duree_min: i16,
    pub ouverture_le: Option<DateTime<Utc>>,
    pub fermeture_le: Option<DateTime<Utc>>,
    pub plafond_par_famille: i16,
    pub un_par_hote: bool,
    pub hotes: Vec<HoteCampagneVue>,
    pub creneaux_total: i64,
    pub creneaux_reserves: i64,
    pub creneaux_bloques: i64,
}

/// Une ligne du planning d'une soirée : un rendez-vous pris, côté personnel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneSoiree {
    pub campagne: String,
    pub hote_nom: Option<String>,
    pub eleve_nom: Option<String>,
    pub salle: Option<String>,
    pub modalite: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DupliquerCampagne {
    pub nom: String,
}

/// Une campagne ouverte, telle qu'une famille la découvre pour son enfant : ni effectifs ni hôtes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneOuverteVue {
    pub id: Uuid,
    pub nom: String,
    pub duree_min: i16,
    pub fermeture_le: Option<DateTime<Utc>>,
}

/// Un créneau tel que la famille le voit : l'hôte, l'heure, le lieu, libre ou non (jamais par qui).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreneauCampagneVue {
    pub id: Uuid,
    pub hote_user_id: Uuid,
    pub hote_nom: Option<String>,
    pub salle_libelle: Option<String>,
    pub modalite: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub libre: bool,
    /// Cet enfant a déjà un rendez-vous avec cet hôte dans la campagne (rendez-vous `rdv_id`).
    pub deja_reserve_rdv_id: Option<Uuid>,
}

/// Un membre du personnel que l'on peut solliciter pour un enfant (AGD-151) : nom et fonction seulement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoteRdvVue {
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub role: String,
}

// ───────────────────────── Liste d'attente des campagnes (lot AG5, tranche 2) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InscrireAttente {
    pub hote_user_id: Uuid,
    pub eleve_id: Uuid,
}

/// Une inscription en liste d'attente ; la place proposée n'est montrée qu'à la personne concernée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttenteVue {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub hote_user_id: Uuid,
    pub hote_nom: Option<String>,
    pub eleve_id: Uuid,
    /// `attente` ou `propose`.
    pub statut: String,
    pub creneau_id: Option<Uuid>,
    pub creneau_debut: Option<DateTime<Utc>>,
    pub creneau_fin: Option<DateTime<Utc>>,
    pub propose_jusqua: Option<DateTime<Utc>>,
}

// ───────────────────────── Lot AG9 : liste du jour à l'accueil ─────────────────────────

/// Une ligne de la liste du jour de l'accueil. **Jamais de motif** ; pour un rendez-vous restreint ou un
/// événement non public, ni titre, ni nature, ni nom d'élève (R-AG5, R-AG7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttenduAccueil {
    /// `rendez_vous` ou `evenement`.
    pub genre: String,
    /// Vide : journée entière.
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub libelle: String,
    pub lieu: Option<String>,
    /// Personne visitée ou organisateur, à prévenir.
    pub hote_nom: Option<String>,
    /// Noms des personnes extérieures attendues (rendez-vous seulement).
    pub attendus: Vec<String>,
    /// Nombre de familles invitées (événement).
    pub nb_familles: i64,
    pub confidentiel: bool,
    pub annule: bool,
    /// Rendez-vous seulement : à passer à l'arrivée.
    #[serde(default)]
    pub rdv_id: Option<Uuid>,
    /// Heure d'arrivée notée à l'accueil.
    #[serde(default)]
    pub arrivee: Option<NaiveTime>,
    /// Interdiction en vigueur visant une personne attendue : la consigne, jamais le motif.
    #[serde(default)]
    pub alerte: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JourAccueil {
    pub jour: NaiveDate,
    pub elements: Vec<AttenduAccueil>,
}

// ───────────────────────── Lot AG10 : abonnement iCal de l'agenda ─────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AbonnementAgenda {
    pub id: Uuid,
    pub expire_le: DateTime<Utc>,
    pub cree_le: DateTime<Utc>,
    pub dernier_acces_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AbonnementAgendaCree {
    pub abonnement: AbonnementAgenda,
    /// Adresse à donner au calendrier ; montrée une seule fois.
    pub chemin: String,
}

/// Plage « occupé » déclarée (AG2) : chaque semaine (`jour_semaine`, 1 = lundi) ou un seul jour. Jamais de motif.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlageOccupee {
    #[serde(default)]
    pub id: Option<Uuid>,
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}
