//! Socle 43 (lots P0 et T0) : activités périscolaires et transports
//! (`docs/socles/43_PERISCOLAIRE_TRANSPORTS.md`). Routes `ent-api/src/periscolaire.rs`. Aucune logique métier.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize)]
pub struct CreerActiviteBody {
    pub code: String,
    pub libelle: String,
    /// `club`, `association_sportive`, `etude`, `garderie`, `atelier`, `accompagnement`, `autre`.
    pub nature: String,
    #[serde(default)]
    pub site_id: Option<Uuid>,
    #[serde(default)]
    pub responsable_agent_id: Option<Uuid>,
    /// Absent = places illimitées.
    #[serde(default)]
    pub places: Option<i16>,
    /// Jours ISO (1 = lundi … 7 = dimanche).
    pub jours: Vec<i16>,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub tarif_centimes: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiviteDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub site_id: Option<Uuid>,
    pub responsable_agent_id: Option<Uuid>,
    pub places: Option<i16>,
    pub inscrits: i64,
    pub en_attente: i64,
    /// `None` si les places sont illimitées.
    pub places_restantes: Option<i64>,
    pub jours: Vec<i16>,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub tarif_centimes: Option<i32>,
    /// `brouillon`, `ouverte`, `close`, `annulee`.
    pub etat: String,
}

/// `POST /periscolaire/activites/{id}/etat` : `ouverte`, `close` ou `annulee`.
#[derive(Clone, Debug, Deserialize)]
pub struct ChangerEtatActiviteBody {
    pub etat: String,
}

/// `POST /periscolaire/activites/{id}/inscriptions`.
#[derive(Clone, Debug, Deserialize)]
pub struct InscrireBody {
    pub eleve_id: Uuid,
    /// Date de l'autorisation d'un responsable légal (R-PS3) ; absente = non reçue.
    #[serde(default)]
    pub autorisee_le: Option<NaiveDate>,
    /// `famille`, `secretariat`, `majeur` ou `direction`.
    #[serde(default)]
    pub autorisation_source: Option<String>,
}

/// `POST /periscolaire/inscriptions/{id}/autorisation` : l'autorisation arrive après la demande.
#[derive(Clone, Debug, Deserialize)]
pub struct AutoriserBody {
    pub autorisee_le: NaiveDate,
    pub autorisation_source: String,
}

/// `POST /periscolaire/inscriptions/{id}/retrait`.
#[derive(Clone, Debug, Deserialize)]
pub struct RetirerBody {
    /// `famille`, `eleve`, `etablissement`, `fin_activite`, `exclusion` ou `autre`.
    pub motif: String,
    /// PSC-136 : décision écrite, obligatoire pour une exclusion (10 à 500 caractères), transmise à la famille.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InscriptionDto {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub eleve_id: Uuid,
    /// `inscrit`, `attente`, `attente_autorisation` ou `retire`.
    pub etat: String,
    pub rang_attente: Option<i32>,
    pub autorisee_le: Option<NaiveDate>,
    /// Inscription promue depuis la liste d'attente par ce retrait (à prévenir).
    #[serde(default)]
    pub promue: Vec<Uuid>,
    /// « Prénom Nom » de l'élève (listes ; vide dans la réponse d'une écriture).
    #[serde(default)]
    pub eleve_libelle: String,
}

/// `POST /periscolaire/activites/{id}/seances` : génère les séances des jours d'activité entre deux dates.
#[derive(Clone, Debug, Deserialize)]
pub struct GenererSeancesBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeanceDto {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub jour: NaiveDate,
    /// `prevue`, `tenue`, `annulee`.
    pub etat: String,
    pub annulation_motif: Option<String>,
    /// Agent remplaçant posé pour cette séance (le responsable d'origine reste celui de l'activité).
    #[serde(default)]
    pub suppleant_agent_id: Option<Uuid>,
}

/// Fiche 43, R-PS34 : encadrement d'une séance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EncadrementDto {
    /// Une capacité ou un taux légal s'applique à l'activité.
    pub limite: bool,
    pub attendus: i64,
    /// Responsable (ou suppléant) et renforts.
    pub encadrants: i64,
    /// 0 sans limite.
    pub requis: i64,
    pub suffisant: bool,
    pub renfort_agent_ids: Vec<Uuid>,
    pub derogation_motif: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RenfortBody {
    pub agent_id: Uuid,
    #[serde(default)]
    pub retirer: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DerogationCapaciteBody {
    pub motif: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AnnulerSeanceBody {
    /// `absence_animateur`, `fermeture`, `meteo`, `effectif`, `autre`.
    pub motif: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LignePresenceBody {
    pub eleve_id: Uuid,
    /// `present`, `absent`, `excuse`.
    pub statut: String,
}

/// `POST /periscolaire/seances/{id}/appel` : un statut par inscrit ; les inscrits non cités sont `absent`.
#[derive(Clone, Debug, Deserialize)]
pub struct AppelBody {
    pub presences: Vec<LignePresenceBody>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PresenceDto {
    pub eleve_id: Uuid,
    pub statut: String,
    #[serde(default)]
    pub eleve_libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeanceAppelDto {
    pub seance: SeanceDto,
    pub presences: Vec<PresenceDto>,
}

/// Une ligne à facturer lue par le socle 24 (aucun montant calculé ici).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneAFacturerDto {
    pub id: Uuid,
    pub inscription_id: Uuid,
    pub activite_id: Uuid,
    pub eleve_id: Uuid,
    pub montant_centimes: i32,
    pub consommee: bool,
}

// ---- Transports ----------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
pub struct ArretBody {
    pub ordre: i16,
    pub libelle: String,
    #[serde(default)]
    pub heure_matin: Option<NaiveTime>,
    #[serde(default)]
    pub heure_soir: Option<NaiveTime>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CreerLigneBody {
    pub code: String,
    pub libelle: String,
    /// `region`, `departement`, `commune`, `etablissement`, `autre`.
    pub organisateur: String,
    pub arrets: Vec<ArretBody>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArretDto {
    pub id: Uuid,
    pub ordre: i16,
    pub libelle: String,
    pub heure_matin: Option<NaiveTime>,
    pub heure_soir: Option<NaiveTime>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub organisateur: String,
    pub ferme_le: Option<NaiveDate>,
    pub arrets: Vec<ArretDto>,
    pub abonnes: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AbonnerBody {
    pub eleve_id: Uuid,
    pub arret_montee_id: Uuid,
    pub arret_descente_id: Uuid,
    #[serde(default)]
    pub jours: Option<Vec<i16>>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AbonnementDto {
    pub id: Uuid,
    pub ligne_id: Uuid,
    pub eleve_id: Uuid,
    pub arret_montee_id: Uuid,
    pub arret_descente_id: Uuid,
    pub jours: Vec<i16>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub source: String,
}

/// Une ligne d'import (R-PS10) : l'arrêt se désigne par son rang sur la ligne.
#[derive(Clone, Debug, Deserialize)]
pub struct LigneImportBody {
    pub ligne_code: String,
    pub eleve_id: Uuid,
    pub ordre_montee: i16,
    pub ordre_descente: i16,
    #[serde(default)]
    pub jours: Option<Vec<i16>>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

/// `POST /transports/import` : `apercu` = ne rien écrire.
#[derive(Clone, Debug, Deserialize)]
pub struct ImporterBody {
    pub lignes: Vec<LigneImportBody>,
    #[serde(default)]
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatImportLigneDto {
    /// Rang de la ligne dans le fichier, à partir de 1.
    pub rang: i32,
    pub acceptee: bool,
    /// Motif codé du refus : `eleve_inconnu`, `ligne_inconnue`, `arret_inconnu`, `chevauchement`, `dates`.
    pub refus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatImportDto {
    pub applique: bool,
    pub acceptees: i32,
    pub refusees: i32,
    pub lignes: Vec<ResultatImportLigneDto>,
}

/// Qui monte à un arrêt un jour donné (PSC-203). Identifiants seulement : le nom se résout par les droits de lecture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonteeDto {
    pub eleve_id: Uuid,
    pub abonnement_id: Uuid,
    pub arret_montee_id: Uuid,
    pub arret_descente_id: Uuid,
    #[serde(default)]
    pub eleve_libelle: String,
}

// ---- Lots P1 à P3 et T1 -----------------------------------------------------------------------------------------

/// `GET /famille/periscolaire/activites` : pour chaque enfant sous l'autorité du compte, les activités ouvertes
/// (ou déjà suivies) et l'état de l'inscription.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiviteFamilleDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub activite: ActiviteDto,
    pub inscription_id: Option<Uuid>,
    /// `inscrit`, `attente`, `attente_autorisation` ; absent = pas inscrit.
    pub inscription_etat: Option<String>,
}

/// `POST /famille/periscolaire/activites/{id}/inscription` : la demande du responsable vaut autorisation (R-PS3).
#[derive(Clone, Debug, Deserialize)]
pub struct DemandeInscriptionBody {
    pub eleve_id: Uuid,
}

/// `GET /famille/periscolaire/calendrier` : prochaines séances (30 jours) des activités suivies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeanceFamilleDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub activite_libelle: String,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    /// `prevue` ou `annulee`.
    pub etat: String,
    #[serde(default)]
    pub seance_id: Uuid,
    /// La famille (ou le personnel) a signalé que l'élève ne viendra pas ce jour-là.
    #[serde(default)]
    pub absent_annonce: bool,
    /// Départ anticipé annoncé (`16:30`).
    #[serde(default)]
    pub depart_annonce: Option<NaiveTime>,
}

/// `POST /famille/periscolaire/seances/{id}/depart` : départ anticipé annoncé (heure), ou retrait de l'annonce.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepartAnnonceBody {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub heure: Option<NaiveTime>,
    #[serde(default)]
    pub avec: Option<String>,
    #[serde(default)]
    pub retirer: bool,
}

/// `POST /famille/periscolaire/seances/{id}/absence` : annoncer (ou retirer l'annonce) d'une absence.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AbsenceFamilleBody {
    pub eleve_id: Uuid,
    pub absent: bool,
}

/// `POST /periscolaire/seances/{id}/appel-assiduite` : l'appel est tenu dans le socle 12 (étude, accompagnement).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OuvertureAppelDto {
    pub appel_id: Uuid,
    pub deja_ouvert: bool,
}

/// `POST /periscolaire/facturation` : met en facturation (socle 24) les lignes à facturer en attente.
#[derive(Clone, Debug, Deserialize)]
pub struct FacturerPeriscolaireBody {
    pub article_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefusFacturationDto {
    pub ligne_id: Uuid,
    /// `payeur_manquant`, `eleve_inconnu` ou `refusee`.
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultatFacturationDto {
    pub facturees: i32,
    pub deja_presentes: i32,
    pub refusees: Vec<RefusFacturationDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttestationActiviteDto {
    pub activite_libelle: String,
    pub nature: String,
    pub seances_tenues: i32,
    pub presences: i32,
    pub absences: i32,
    pub excuses: i32,
}

/// `GET /periscolaire/eleves/{id}/attestation?du=&au=` : les données d'un certificat de présence (le document est
/// produit par le socle 7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttestationDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub activites: Vec<AttestationActiviteDto>,
}

/// Un avis du jour, tel que toutes les familles le voient (sans compte d'élèves).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtatTransportDto {
    pub ligne_libelle: String,
    pub nature: String,
    #[serde(default)]
    pub retard_minutes: Option<i16>,
}

/// `POST /transports/abonnements/{id}/non-monte` : l'élève attendu n'est pas monté.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NonMonteBody {
    /// `matin` ou `soir`.
    pub sens: String,
}

/// `POST /transports/lignes/{id}/avis` : prévenir les familles des abonnés. Nature codée, pas de texte libre.
#[derive(Clone, Debug, Deserialize)]
pub struct AvisTransportBody {
    /// `annulee`, `retard`, `greve`, `intemperies`, `deviation`.
    pub nature: String,
    /// Jour concerné ; absent = aujourd'hui.
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    /// Obligatoire (et seulement) pour `retard`.
    #[serde(default)]
    pub retard_minutes: Option<i16>,
    /// Limite l'avis aux abonnés qui montent à cet arrêt.
    #[serde(default)]
    pub arret_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AvisTransportDto {
    pub id: Uuid,
    pub ligne_id: Uuid,
    pub jour: NaiveDate,
    pub nature: String,
    pub retard_minutes: Option<i16>,
    pub familles_prevenues: i32,
}

/// `GET /periscolaire/seances/{id}/remise/{eleve_id}` : qui peut reprendre l'enfant aujourd'hui (socle 4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonneHabiliteeDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub relation: String,
}

/// `POST /periscolaire/seances/{id}/remise` : l'enfant est remis à une personne habilitée.
#[derive(Clone, Debug, Deserialize)]
pub struct RemiseBody {
    pub eleve_id: Uuid,
    pub personne_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemiseDto {
    pub id: Uuid,
    pub seance_id: Uuid,
    pub eleve_id: Uuid,
    pub personne_id: Uuid,
    pub relation: String,
    pub remis_le: chrono::DateTime<chrono::Utc>,
}

/// `POST /periscolaire/seances/{id}/suppleant` : pose (ou retire, `agent_id` absent) l'agent remplaçant.
#[derive(Clone, Debug, Deserialize)]
pub struct PoserSuppleantBody {
    #[serde(default)]
    pub agent_id: Option<Uuid>,
}

/// `GET /transports/perturbations?jour=` : les avis du jour (grève, intempéries, ligne annulée, retard, déviation)
/// avec le nombre d'élèves abonnés ce jour-là : la vie scolaire sait quels élèves seront touchés.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerturbationDto {
    pub avis_id: Uuid,
    pub ligne_id: Uuid,
    pub ligne_libelle: String,
    pub jour: NaiveDate,
    pub nature: String,
    pub retard_minutes: Option<i16>,
    pub eleves_concernes: i64,
}

// ---- Études et garderie (PS2, PS3) -------------------------------------------------------------------------------

/// `GET /periscolaire/seances/{id}/attendus` : la liste proposée à l'appel (grille du jour et exceptions).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttenduDto {
    /// Inscription, ou présence exceptionnelle.
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    /// Toujours `inscrit` (même forme qu'une inscription pour les applis).
    pub etat: String,
    /// Ajouté pour ce soir seulement.
    pub ponctuel: bool,
    /// Absence ou départ annoncé par la famille (information : l'élève reste attendu).
    #[serde(default)]
    pub annonce: Option<String>,
}

/// `GET /periscolaire/activites/{id}/grille` : les jours où chaque inscrit reste.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrilleLigneDto {
    pub inscription_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    /// Jours ISO (1 = lundi … 7 = dimanche).
    pub jours: Vec<i16>,
}

/// `POST /periscolaire/inscriptions/{id}/grille`.
#[derive(Clone, Debug, Deserialize)]
pub struct PoserGrilleBody {
    pub jours: Vec<i16>,
}

/// `POST /periscolaire/seances/{id}/ponctuel` : `present`, `absent`, ou absent du corps pour revenir à la grille.
#[derive(Clone, Debug, Deserialize)]
pub struct PoserPonctuelBody {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub sens: Option<String>,
}

/// Une ligne du tableau « hors cours ce soir ».
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HorsCoursLigneDto {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub seance_id: Uuid,
    pub activite_libelle: String,
    pub nature: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    /// Suppléant, sinon responsable ; absent = personne de désigné.
    pub encadrant: Option<String>,
    pub ponctuel: bool,
    /// Absence ou départ annoncé par la famille (l'élève reste attendu).
    #[serde(default)]
    pub annonce: Option<String>,
    /// `attendu`, `present`, `absent`, `excuse`, `remis`, `ne_reste_pas`, `annulee`.
    pub situation: String,
}

/// `GET /periscolaire/hors-cours?jour=`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HorsCoursDto {
    pub jour: NaiveDate,
    pub lignes: Vec<HorsCoursLigneDto>,
}

/// PSC-151 : départ sans remise à un adulte (`seul`, `car`, `internat`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepartBody {
    pub eleve_id: Uuid,
    pub mode: String,
}

/// Réglage de la fin d'activité.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ReglageFinDto {
    pub delai_non_recuperes_min: i16,
}
