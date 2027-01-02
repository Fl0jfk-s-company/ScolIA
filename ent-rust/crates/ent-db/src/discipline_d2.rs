//! Socle 13, lot D2 « punitions et retenues » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §8.3 à §8.5,
//! §19.3, §21, §22, §25, §32.3, §32.5 ; migration 2264). Règles pures : `ent_discipline::punitions`.
//!
//! Ce que porte ce module :
//! - **catalogue** des punitions par nature (DIS-102, S-1303), interdits codés (R-DS2) ;
//! - **punitions individualisées** (DIS-140, DIS-141) : une par élève même en saisie multiple, motif rédigé pour la
//!   famille (contrôle bloquant, R-DS6) et motif interne (jamais servi aux familles, R-DS5) ; portée « ses cours »
//!   du professeur et **fait constaté** hors cours (R-DS20, S-1309) ; faite, annulée, levée (DIS-146, DIS-147) ;
//! - **retenues** : gabarits (DIS-106), séances datées avec **salle réservée au socle 10** (DIS-143), affectation avec
//!   conflits (cours, stage, autre retenue), capacité et **préavis** aux familles (DIS-142, S-1305), appel de retenue
//!   (DIS-144), suite d'une retenue manquée **proposée** et jamais automatique (DIS-145, R-DS15), report collectif,
//!   planning de la semaine et liste du surveillant **sans motif** (DIS-152, DIS-154), rappel de la veille (DIS-153) ;
//! - **exclusion ponctuelle de cours** depuis l'appel (DIS-148) : punition, ligne d'appel du socle 12 (« vie
//!   scolaire », jamais absent, R-DS19) et suivi d'arrivée dans **une** transaction ; arrivée (DIS-149) ; rapport du
//!   professeur (DIS-150) ;
//! - **confiscations** (DIS-136, L511-5) et leur remise ;
//! - **contestation** d'une punition par la famille, réponse motivée de la direction (DIS-292) ;
//! - vues : mes punitions données (DIS-151), punitions d'un élève (vie scolaire, professeur, famille §15).
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; journal du socle et événements dans la transaction du
//! fait (R-DS30, R-DS31).

use crate::discipline_d1::{
    annee_scolaire, journaliser, noms_proteges, prochain_numero, publier, refus as refus_d1,
};
use crate::notifications::{notifier_personne_cibles, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::structure_feries::{feries, Territoire};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc, Weekday};
use ent_auth::{Action, Role};
use ent_discipline::contenu;
use ent_discipline::evenements as ev;
use ent_discipline::punitions::{self as regles_d2, bornes, GestePunition};
use ent_discipline::regles::{self, Refus};
use ent_discipline::{
    Accompagnement, EtatPunition, IssueContestation, NaturePunition, ObjetConfisque, Origine,
    PresenceRetenue, RemisePrevue,
};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

// ---------------------------------------------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------------------------------------------

/// Refus d'une règle du lot : 409 pour un état ou une disponibilité incompatible, 422 pour une saisie invalide.
fn refus(r: Refus) -> EntDbError {
    use Refus::*;
    match r {
        PunitionTerminee | SeanceComplete | SeanceIndisponible | EleveIndisponible
        | PreavisInsuffisant | DejaAffectee | DejaRendu | ContestationOuverte | SalleOccupee => {
            EntDbError::Refus(RefusMetier::Conflit, r.message())
        }
        ContestationHorsDelai => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        _ => refus_d1(r),
    }
}

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

/// Jour ouvré (lundi au vendredi, hors jours fériés de métropole) : calendrier du préavis aux familles (S-1305).
pub fn est_ouvre(jour: NaiveDate) -> bool {
    !matches!(jour.weekday(), Weekday::Sat | Weekday::Sun)
        && !feries(jour.year(), Territoire::Metropole, false)
            .iter()
            .any(|f| f.date == jour)
}

/// Fuseau de l'établissement, dans les requêtes (heures murales des séances).
const FZ: &str = "fz AS (SELECT coalesce((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                                    'Europe/Paris') AS z)";

// ---------------------------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TypePunition {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub duree_defaut_minutes: Option<i16>,
    pub actif: bool,
    pub ordre: i16,
}

/// Une punition, vue par le personnel qui a à en connaître. Les champs facultatifs sont retirés selon le lecteur.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PunitionVue {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub nature: String,
    pub incident_id: Option<Uuid>,
    pub motif_famille: Option<String>,
    pub motif_interne: Option<String>,
    pub controle_interne: String,
    pub travail: Option<String>,
    pub echeance: Option<NaiveDate>,
    pub duree_minutes: Option<i16>,
    pub donnee_par: Option<Uuid>,
    pub donnee_le: DateTime<Utc>,
    pub fait_constate: bool,
    pub etat: String,
    pub etat_motif: Option<String>,
    pub seance_id: Option<Uuid>,
    pub seance_debut: Option<DateTime<Utc>>,
    pub seance_fin: Option<DateTime<Utc>>,
    pub seance_lieu: Option<String>,
}

const SELECT_PUNITION: &str = "SELECT p.id, p.numero, p.eleve_id, (e.prenom || ' ' || e.nom) AS eleve_nom, p.type_id,
        t.libelle AS type_libelle, p.nature, p.incident_id, p.motif_famille, p.motif_interne, p.controle_interne,
        p.travail, p.echeance, p.duree_minutes, p.donnee_par, p.donnee_le, p.fait_constate, p.etat, p.etat_motif,
        r.id AS seance_id, r.debut AS seance_debut, r.fin AS seance_fin,
        coalesce(sa.libelle, r.lieu_texte) AS seance_lieu
   FROM ent_dis_punition p
   JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
   JOIN ent_dis_punition_type t ON t.etablissement_id = p.etablissement_id AND t.id = p.type_id
   LEFT JOIN ent_dis_retenue_affectation a
          ON a.etablissement_id = p.etablissement_id AND a.punition_id = p.id AND a.etat = 'active'
   LEFT JOIN ent_dis_retenue_seance r ON r.etablissement_id = a.etablissement_id AND r.id = a.seance_id
   LEFT JOIN ent_salle sa ON sa.etablissement_id = r.etablissement_id AND sa.id = r.salle_id";

/// Une punition vue par la famille (§15) : le libellé du type, le motif rédigé pour elle, l'état en mots simples,
/// la date et le lieu d'une retenue. Jamais le motif interne, le donneur ni les autres élèves (R-DS5).
#[derive(Debug, Clone, Serialize)]
pub struct PunitionFamille {
    pub id: Uuid,
    pub numero: String,
    pub type_libelle: String,
    pub nature: String,
    pub motif: String,
    pub travail: Option<String>,
    pub echeance: Option<NaiveDate>,
    pub donnee_le: DateTime<Utc>,
    pub etat: String,
    pub etat_libelle: &'static str,
    pub retenue_debut: Option<DateTime<Utc>>,
    pub retenue_fin: Option<DateTime<Utc>>,
    pub retenue_lieu: Option<String>,
    /// La famille peut encore contester (DIS-292).
    pub contestable: bool,
    pub contestation_en_cours: bool,
    /// Issue et réponse motivée de la dernière contestation formée par ce parent, une fois qu'il y a été répondu.
    pub contestation_issue: Option<String>,
    pub contestation_reponse: Option<String>,
}

/// Saisie d'une punition pour un ou plusieurs élèves (DIS-140, DIS-141) : une punition **par élève**, chacune avec son
/// motif personnel rédigé pour la famille.
#[derive(Debug, Clone)]
pub struct DonnerPunitions {
    pub etablissement_id: Uuid,
    pub type_id: Uuid,
    pub eleves: Vec<(Uuid, String)>,
    pub motif_interne: Option<String>,
    pub travail: Option<String>,
    pub echeance: Option<NaiveDate>,
    pub duree_minutes: Option<i16>,
    pub incident_id: Option<Uuid>,
    /// Retenue : séance choisie par le donneur (sinon la vie scolaire planifie).
    pub seance_id: Option<Uuid>,
    pub origine: Origine,
}

#[derive(Debug, Clone, Serialize)]
pub struct PunitionDonnee {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub fait_constate: bool,
    pub etat: String,
    /// Avertissements de contenu sur le motif interne (non bloquants, R-DS6).
    pub alertes_motif_interne: Vec<contenu::Alerte>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct GabaritRetenue {
    pub id: Uuid,
    pub libelle: String,
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu_texte: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
    pub actif: bool,
}

#[derive(Debug, Clone)]
pub struct NouveauGabarit {
    pub libelle: String,
    pub jour_semaine: i16,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu_texte: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
}

#[derive(Debug, Clone)]
pub struct NouvelleSeance {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu_texte: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SeanceRetenue {
    pub id: Uuid,
    pub gabarit_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
    pub affectes: i64,
    pub etat: String,
}

pub(crate) fn select_seance(filtre: &str) -> String {
    format!(
        "WITH {FZ}
         SELECT s.id, s.gabarit_id, s.debut, s.fin, (s.debut AT TIME ZONE fz.z)::date AS jour,
                (s.debut AT TIME ZONE fz.z)::time AS heure_debut, (s.fin AT TIME ZONE fz.z)::time AS heure_fin,
                s.salle_id, coalesce(sa.libelle, s.lieu_texte) AS lieu, s.surveillant_user_id, s.capacite,
                (SELECT count(*) FROM ent_dis_retenue_affectation a
                  WHERE a.etablissement_id = s.etablissement_id AND a.seance_id = s.id
                    AND (a.etat = 'active' OR a.fin_motif IN ('effectuee', 'manquee', 'excusee'))) AS affectes,
                s.etat
           FROM ent_dis_retenue_seance s CROSS JOIN fz
           LEFT JOIN ent_salle sa ON sa.etablissement_id = s.etablissement_id AND sa.id = s.salle_id
          WHERE s.etablissement_id = $1 {filtre}"
    )
}

/// Bilan d'une génération de séances depuis les gabarits.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BilanGeneration {
    pub creees: usize,
    pub deja_presentes: usize,
    /// Jours fériés ou salle occupée : (jour, gabarit).
    pub ignorees: Vec<(NaiveDate, Uuid)>,
}

/// Une ligne de la liste du surveillant (DIS-154) : **sans motif** ni donneur.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneListeRetenue {
    pub affectation_id: Uuid,
    pub punition_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub travail: Option<String>,
    pub duree_minutes: Option<i16>,
    pub presence: Option<String>,
    pub travail_rendu: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeRetenue {
    pub seance: SeanceRetenue,
    pub lignes: Vec<LigneListeRetenue>,
}

/// Pointage d'un élève à l'appel de retenue.
#[derive(Debug, Clone)]
pub struct Pointage {
    pub punition_id: Uuid,
    pub presence: PresenceRetenue,
    pub travail_rendu: Option<bool>,
}

/// Résultat d'un report ou d'une annulation de séance (familles prévenues en une fois).
#[derive(Debug, Clone, Default, Serialize)]
pub struct BilanReport {
    pub reportees: Vec<Uuid>,
    /// Punitions revenues « à planifier » (pas de séance de report, ou élève indisponible sur la séance de report).
    pub a_replanifier: Vec<Uuid>,
}

/// Une punition à suivre par la vie scolaire (DIS-145) : retenue manquée ou retenue jamais planifiée.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PunitionASuivre {
    pub punition_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature: String,
    pub etat: String,
    pub donnee_le: DateTime<Utc>,
    pub derniere_presence: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExclureDuCours {
    pub etablissement_id: Uuid,
    pub appel_id: Uuid,
    pub eleve_id: Uuid,
    pub type_id: Option<Uuid>,
    pub motif_famille: String,
    pub motif_interne: Option<String>,
    pub travail: String,
    pub accompagne_par: Accompagnement,
    pub canal: String,
    pub origine: Origine,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ExclusionVue {
    pub punition_id: Uuid,
    pub numero: String,
    pub appel_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub exclu_par: Uuid,
    pub exclu_le: DateTime<Utc>,
    pub accompagne_par: String,
    pub arrivee_le: Option<DateTime<Utc>>,
    pub rapport_rendu: bool,
    pub travail: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Confiscation {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub objet: String,
    pub description: Option<String>,
    pub incident_id: Option<Uuid>,
    pub remise_prevue: String,
    pub confisque_par: Uuid,
    pub confisque_le: DateTime<Utc>,
    pub rendu_a: Option<String>,
    pub rendu_le: Option<DateTime<Utc>>,
}

const SELECT_CONFISCATION: &str = "SELECT c.id, c.eleve_id, (e.prenom || ' ' || e.nom) AS eleve_nom, c.objet,
        c.description, c.incident_id, c.remise_prevue, c.confisque_par, c.confisque_le, c.rendu_a, c.rendu_le
   FROM ent_dis_confiscation c
   JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Contestation {
    pub id: Uuid,
    pub punition_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub texte: String,
    pub recue_le: DateTime<Utc>,
    pub echeance: NaiveDate,
    pub issue: Option<String>,
    pub reponse: Option<String>,
    pub repondu_le: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------------------------------------------
// Aides internes
// ---------------------------------------------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct PunitionRow {
    id: Uuid,
    eleve_id: Uuid,
    nature: String,
    donnee_par: Uuid,
    donnee_le: DateTime<Utc>,
    etat: String,
    duree_minutes: Option<i16>,
}

async fn lire_punition(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<PunitionRow, EntDbError> {
    sqlx::query_as::<_, PunitionRow>(
        "SELECT id, eleve_id, nature, donnee_par, donnee_le, etat, duree_minutes FROM ent_dis_punition
          WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

fn etat_punition(p: &PunitionRow) -> EtatPunition {
    EtatPunition::parse(&p.etat).unwrap_or(EtatPunition::Donnee)
}

fn nature_punition(code: &str) -> NaturePunition {
    NaturePunition::parse(code).unwrap_or(NaturePunition::Autre)
}

/// Applique un geste au cycle de vie, écrit le nouvel état (et sa trace) et renvoie l'état atteint.
async fn changer_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    p: &PunitionRow,
    geste: GestePunition,
    acteur: Uuid,
    motif: Option<&str>,
) -> Result<EtatPunition, EntDbError> {
    let apres = regles_d2::transition(etat_punition(p), geste).map_err(refus)?;
    sqlx::query(
        "UPDATE ent_dis_punition SET etat = $3, etat_motif = coalesce($4, etat_motif), etat_par = $5, etat_le = now()
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(p.id)
    .bind(apres.code())
    .bind(motif)
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(apres)
}

/// Termine l'affectation active d'une punition, s'il y en a une.
async fn terminer_affectation(
    conn: &mut PgConnection,
    etab: Uuid,
    punition_id: Uuid,
    fin_motif: &str,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "UPDATE ent_dis_retenue_affectation SET etat = 'terminee', fin_motif = $3, fin_le = now()
          WHERE etablissement_id = $1 AND punition_id = $2 AND etat = 'active'
          RETURNING seance_id",
    )
    .bind(etab)
    .bind(punition_id)
    .bind(fin_motif)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

#[derive(sqlx::FromRow)]
struct SeanceRow {
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    jour: NaiveDate,
    capacite: i16,
    etat: String,
    surveillant_user_id: Option<Uuid>,
    salle_id: Option<Uuid>,
    reservation_id: Option<Uuid>,
}

async fn lire_seance(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<SeanceRow, EntDbError> {
    let sql = format!(
        "WITH {FZ}
         SELECT s.debut, s.fin, (s.debut AT TIME ZONE fz.z)::date AS jour, s.capacite, s.etat,
                s.surveillant_user_id, s.salle_id, s.reservation_id
           FROM ent_dis_retenue_seance s CROSS JOIN fz
          WHERE s.etablissement_id = $1 AND s.id = $2{}",
        if verrou { " FOR UPDATE OF s" } else { "" }
    );
    sqlx::query_as::<_, SeanceRow>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn occupation_seance(
    conn: &mut PgConnection,
    etab: Uuid,
    seance_id: Uuid,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_dis_retenue_affectation
          WHERE etablissement_id = $1 AND seance_id = $2
            AND (etat = 'active' OR fin_motif IN ('effectuee', 'manquee', 'excusee'))",
    )
    .bind(etab)
    .bind(seance_id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// L'élève est-il pris ailleurs sur `[debut, fin)` ? Cours de l'emploi du temps (séances occupantes du socle 10, son
/// public du jour), stage en cours (convention active), autre retenue active (§8.4 : conflits).
async fn eleve_disponible(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    sauf_punition: Uuid,
) -> Result<bool, EntDbError> {
    let sql = format!(
        "WITH {FZ}
         SELECT EXISTS (
                  SELECT 1 FROM ent_edt_seance s, fz
                   WHERE s.etablissement_id = $1 AND s.etat IN ('prevue', 'modifiee', 'ajoutee')
                     AND s.jour BETWEEN ($3 AT TIME ZONE fz.z)::date - 1 AND ($4 AT TIME ZONE fz.z)::date
                     AND ((s.jour + s.heure_debut) AT TIME ZONE fz.z) < $4
                     AND $3 < ((s.jour + s.heure_fin) AT TIME ZONE fz.z)
                     AND ((s.cours_id IS NOT NULL
                           AND EXISTS (SELECT 1 FROM ent_public_cours_jour(s.etablissement_id, s.jour, s.cours_id, NULL, $2) pc))
                          OR (s.cours_id IS NULL AND s.classe_id IN
                                (SELECT f.classe_id FROM ent_affectation f
                                  WHERE f.etablissement_id = s.etablissement_id AND f.eleve_id = $2
                                    AND f.classe_id IS NOT NULL AND f.date_debut <= s.jour
                                    AND (f.date_fin IS NULL OR f.date_fin >= s.jour)))))
             OR EXISTS (
                  SELECT 1 FROM ent_convention_stage c, fz
                   WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.statut = 'active'
                     AND ($3 AT TIME ZONE fz.z)::date BETWEEN c.debut AND c.fin)
             OR EXISTS (
                  SELECT 1 FROM ent_dis_retenue_affectation a
                    JOIN ent_dis_retenue_seance r ON r.etablissement_id = a.etablissement_id AND r.id = a.seance_id
                    JOIN ent_dis_punition p ON p.etablissement_id = a.etablissement_id AND p.id = a.punition_id
                   WHERE a.etablissement_id = $1 AND a.etat = 'active' AND p.eleve_id = $2 AND p.id <> $5
                     AND r.etat = 'planifiee' AND r.debut < $4 AND $3 < r.fin)"
    );
    let pris: bool = sqlx::query_scalar(&sql)
        .bind(etab)
        .bind(eleve_id)
        .bind(debut)
        .bind(fin)
        .bind(sauf_punition)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(!pris)
}

/// La salle est-elle occupée par un cours de l'emploi du temps sur `[debut, fin)` (socle 10, séances occupantes) ?
async fn salle_occupee_par_un_cours(
    conn: &mut PgConnection,
    etab: Uuid,
    salle_id: Uuid,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let sql = format!(
        "WITH {FZ}
         SELECT EXISTS (
                  SELECT 1 FROM ent_edt_seance s
                    JOIN ent_edt_seance_lieu l ON l.etablissement_id = s.etablissement_id AND l.seance_id = s.id, fz
                   WHERE s.etablissement_id = $1 AND l.lieu_id = $2 AND s.etat IN ('prevue', 'modifiee', 'ajoutee')
                     AND s.jour BETWEEN ($3 AT TIME ZONE fz.z)::date - 1 AND ($4 AT TIME ZONE fz.z)::date
                     AND ((s.jour + s.heure_debut) AT TIME ZONE fz.z) < $4
                     AND $3 < ((s.jour + s.heure_fin) AT TIME ZONE fz.z))"
    );
    sqlx::query_scalar(&sql)
        .bind(etab)
        .bind(salle_id)
        .bind(debut)
        .bind(fin)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Réserve la salle au socle 10 (`ent_agenda_reservation`, confirmée, sans double réservation : contrainte
/// d'exclusion) et trace le fait. Renvoie `None` si la salle est déjà réservée sur la plage.
async fn reserver_salle(
    conn: &mut PgConnection,
    etab: Uuid,
    salle_id: Uuid,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    acteur: Uuid,
    capacite: i16,
) -> Result<Option<Uuid>, EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query("SAVEPOINT dis_reservation")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let r = sqlx::query(
        "INSERT INTO ent_agenda_reservation (id, etablissement_id, salle_id, debut, fin, demandeur_user_id, intitule,
                                             motif_categorie, effectif, statut)
         VALUES ($1, $2, $3, $4, $5, $6, 'Retenue', 'autre', $7, 'confirmee')",
    )
    .bind(id)
    .bind(etab)
    .bind(salle_id)
    .bind(debut)
    .bind(fin)
    .bind(acteur)
    .bind(i32::from(capacite))
    .execute(&mut *conn)
    .await;
    match r {
        Ok(_) => {}
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23P01") => {
            sqlx::query("ROLLBACK TO SAVEPOINT dis_reservation")
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            return Ok(None);
        }
        Err(e) => return Err(db(e)),
    }
    sqlx::query("RELEASE SAVEPOINT dis_reservation")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_agenda_reservation_fait (id, etablissement_id, reservation_id, fait, par_user_id)
         VALUES ($1, $2, $3, 'confirmee', $4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(id)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Some(id))
}

async fn liberer_reservation(
    conn: &mut PgConnection,
    etab: Uuid,
    reservation_id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let r = sqlx::query(
        "UPDATE ent_agenda_reservation SET statut = 'annulee', updated_at = now(), version = version + 1
          WHERE etablissement_id = $1 AND id = $2 AND statut IN ('demandee', 'confirmee')",
    )
    .bind(etab)
    .bind(reservation_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if r.rows_affected() > 0 {
        sqlx::query(
            "INSERT INTO ent_agenda_reservation_fait (id, etablissement_id, reservation_id, fait, par_user_id, motif_public)
             VALUES ($1, $2, $3, 'annulee_demandeur', $4, 'Retenue annulée')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(reservation_id)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Contrôle bloquant du motif rédigé pour la famille (R-DS6) : aucun autre élève de la saisie ou de l'incident, ni
/// d'élève de l'établissement en forme complète, ni santé, ni insulte.
async fn controler_motif_famille(
    conn: &mut PgConnection,
    etab: Uuid,
    incident_id: Option<Uuid>,
    eleve: Uuid,
    autres: &[Uuid],
    motif: &str,
) -> Result<String, EntDbError> {
    let motif = regles::texte(motif, bornes::MOTIF_FAMILLE).map_err(refus)?;
    let noms = noms_proteges(conn, etab, incident_id, Some(eleve), autres).await?;
    contenu::exiger_texte_famille(&motif, &noms).map_err(refus)?;
    Ok(motif)
}

// ---------------------------------------------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    async fn d2_staff(&self, role: &str) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(|r| r.is_staff()) {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    async fn d2_a_etab(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<bool, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(false);
        }
        self.a_action_etablissement(etab, acteur, role, action)
            .await
    }

    /// La vie scolaire au sens du lot : gère les retenues, ou traite les incidents (CPE, direction).
    async fn d2_vie_scolaire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .d2_a_etab(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?
            || self
                .d2_a_etab(etab, acteur, role, Action::DisciplineIncidentsTraiter)
                .await?)
    }

    // ── Catalogue (DIS-102, S-1303) ─────────────────────────────────────────────────────────────────────────

    async fn d2_amorcer_types(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
    ) -> Result<(), EntDbError> {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_punition_type WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if n > 0 {
            return Ok(());
        }
        for (i, (nature, libelle, duree)) in NaturePunition::PREREGLAGE.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_dis_punition_type (id, etablissement_id, nature, libelle, duree_defaut_minutes, ordre)
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, libelle) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(nature.code())
            .bind(*libelle)
            .bind(*duree)
            .bind((i as i16 + 1) * 10)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        Ok(())
    }

    /// Catalogue de l'établissement, amorcé au premier accès (six types préréglés). Tout personnel qui donne des
    /// punitions ou paramètre la discipline le lit.
    pub async fn discipline_types_punition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TypePunition>, EntDbError> {
        self.d2_staff(role).await?;
        if self
            .exiger_action_quelconque(etab, acteur, role, Action::PunitionsDonner)
            .await
            .is_err()
        {
            self.exiger_action_quelconque(etab, acteur, role, Action::DisciplineParametrer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.d2_amorcer_types(&mut tx, etab).await?;
        let v: Vec<TypePunition> = sqlx::query_as(
            "SELECT id, nature, libelle, duree_defaut_minutes, actif, ordre FROM ent_dis_punition_type
              WHERE etablissement_id = $1 ORDER BY ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Crée ou modifie un type du catalogue (`discipline.parametrer`). La nature d'un type existant ne change pas.
    #[allow(clippy::too_many_arguments)]
    pub async fn discipline_enregistrer_type_punition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Option<Uuid>,
        nature: NaturePunition,
        libelle: &str,
        duree_defaut_minutes: Option<i16>,
        actif: bool,
        ordre: i16,
    ) -> Result<TypePunition, EntDbError> {
        self.d2_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        let libelle = regles_d2::libelle_type(libelle).map_err(refus)?;
        let duree = regles_d2::duree(nature, duree_defaut_minutes).map_err(refus)?;
        if !(0..=999).contains(&ordre) {
            return Err(refus(Refus::TexteTropLong));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.d2_amorcer_types(&mut tx, etab).await?;
        let t: Option<TypePunition> = match id {
            None => sqlx::query_as(
                "INSERT INTO ent_dis_punition_type (id, etablissement_id, nature, libelle, duree_defaut_minutes, actif, ordre)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (etablissement_id, libelle) DO NOTHING
                 RETURNING id, nature, libelle, duree_defaut_minutes, actif, ordre",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(nature.code())
            .bind(&libelle)
            .bind(duree)
            .bind(actif)
            .bind(ordre)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?,
            Some(id) => {
                let n: Option<String> = sqlx::query_scalar(
                    "SELECT nature FROM ent_dis_punition_type WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
                )
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let n = n.ok_or_else(introuvable)?;
                if n != nature.code() {
                    return Err(refus(Refus::TransitionInterdite));
                }
                sqlx::query_as(
                    "UPDATE ent_dis_punition_type SET libelle = $3, duree_defaut_minutes = $4, actif = $5, ordre = $6
                      WHERE etablissement_id = $1 AND id = $2
                        AND NOT EXISTS (SELECT 1 FROM ent_dis_punition_type o
                                         WHERE o.etablissement_id = $1 AND o.libelle = $3 AND o.id <> $2)
                      RETURNING id, nature, libelle, duree_defaut_minutes, actif, ordre",
                )
                .bind(etab)
                .bind(id)
                .bind(&libelle)
                .bind(duree)
                .bind(actif)
                .bind(ordre)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
            }
        };
        let t = t.ok_or(EntDbError::Refus(
            RefusMetier::Conflit,
            "un type de punition porte déjà ce libellé",
        ))?;
        journaliser(
            &mut tx,
            etab,
            "punition_type",
            t.id,
            "type_enregistre",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::TYPE_PUNITION_MODIFIE,
            t.id,
            None,
            json!({ "type_id": t.id, "nature": t.nature, "actif": t.actif }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(t)
    }

    // ── Donner une punition (DIS-140, DIS-141) ──────────────────────────────────────────────────────────────

    /// Donne une punition à chaque élève de la saisie (une par élève, motif personnel). Le donneur a
    /// `punitions.donner` sur l'élève (ses cours pour un professeur) ; hors de sa portée, la punition est un **fait
    /// constaté** par lui-même (R-DS20, S-1309), tracé. Une retenue peut être affectée d'emblée à une séance.
    pub async fn discipline_donner_punitions_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: DonnerPunitions,
    ) -> Result<Vec<PunitionDonnee>, EntDbError> {
        let etab = cmd.etablissement_id;
        self.d2_staff(role).await?;
        self.exiger_action_quelconque(etab, acteur, role, Action::PunitionsDonner)
            .await?;
        let mut eleves = cmd.eleves.clone();
        eleves.sort_by_key(|(e, _)| *e);
        eleves.dedup_by_key(|(e, _)| *e);
        if eleves.is_empty() {
            return Err(refus(Refus::AucunEleve));
        }
        if eleves.len() != cmd.eleves.len() {
            return Err(refus(Refus::PersonneEnDouble));
        }
        if eleves.len() > bornes::ELEVES_PAR_SAISIE {
            return Err(refus(Refus::TropDePersonnes));
        }
        let motif_interne =
            regles::texte_facultatif(cmd.motif_interne.as_deref(), bornes::MOTIF_INTERNE)
                .map_err(refus)?;
        let travail =
            regles::texte_facultatif(cmd.travail.as_deref(), bornes::TRAVAIL).map_err(refus)?;
        let mut constates: Vec<bool> = Vec::with_capacity(eleves.len());
        for (e, _) in &eleves {
            self.exiger_eleve_existe(etab, *e).await?;
            let dans_portee = self
                .autoriser_eleve(etab, acteur, role, Action::PunitionsDonner, *e)
                .await?;
            constates.push(!dans_portee);
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        if let Some(ech) = cmd.echeance {
            if ech < aujourdhui || ech > aujourdhui + Duration::days(120) {
                return Err(refus(Refus::DateTropAncienne));
            }
        }
        let gestion = self
            .d2_a_etab(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.d2_amorcer_types(&mut tx, etab).await?;
        let t: Option<(String, bool, Option<i16>)> = sqlx::query_as(
            "SELECT nature, actif, duree_defaut_minutes FROM ent_dis_punition_type WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cmd.type_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nature, duree_defaut) = match t {
            Some((n, true, d)) => (nature_punition(&n), d),
            _ => return Err(refus(Refus::TypePunitionInconnu)),
        };
        regles_d2::saisie(nature, false, travail.as_deref()).map_err(refus)?;
        let duree = regles_d2::duree(
            nature,
            cmd.duree_minutes.or(if nature == NaturePunition::Retenue {
                duree_defaut
            } else {
                None
            }),
        )
        .map_err(refus)?;
        if cmd.seance_id.is_some() && nature != NaturePunition::Retenue {
            return Err(refus(Refus::PasUneRetenue));
        }
        if let Some(inc) = cmd.incident_id {
            let ok: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM ent_dis_incident WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(inc)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if ok.is_none() {
                return Err(introuvable());
            }
        }
        let alertes = match &motif_interne {
            Some(m) => contenu::controler(m, &[])
                .into_iter()
                .filter(|a| *a != contenu::Alerte::NomEleve)
                .collect(),
            None => Vec::new(),
        };
        let controle_interne = if alertes.is_empty() { "ok" } else { "averti" };
        let annee = annee_scolaire(aujourdhui);
        let ids: Vec<Uuid> = eleves.iter().map(|(e, _)| *e).collect();
        let mut out = Vec::with_capacity(eleves.len());
        for ((eleve, motif), constate) in eleves.iter().zip(constates) {
            let autres: Vec<Uuid> = ids.iter().copied().filter(|x| x != eleve).collect();
            let motif =
                controler_motif_famille(&mut tx, etab, cmd.incident_id, *eleve, &autres, motif)
                    .await?;
            let numero = prochain_numero(&mut tx, etab, annee, "PUN").await?;
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_dis_punition (id, etablissement_id, numero, eleve_id, type_id, nature, incident_id,
                                               motif_famille, motif_interne, controle_interne, travail, echeance,
                                               duree_minutes, donnee_par, fait_constate)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
            )
            .bind(id)
            .bind(etab)
            .bind(&numero)
            .bind(eleve)
            .bind(cmd.type_id)
            .bind(nature.code())
            .bind(cmd.incident_id)
            .bind(&motif)
            .bind(&motif_interne)
            .bind(controle_interne)
            .bind(&travail)
            .bind(cmd.echeance)
            .bind(duree)
            .bind(acteur)
            .bind(constate)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser(
                &mut tx,
                etab,
                "punition",
                id,
                "punition_donnee",
                Some(acteur),
                cmd.origine,
                constate.then_some("fait_constate"),
            )
            .await?;
            publier(
                &mut tx,
                etab,
                ev::PUNITION_DONNEE,
                id,
                Some(*eleve),
                json!({ "punition_id": id, "nature": nature.code(), "famille": true,
                        "avis": nature.avis_famille(), "fait_constate": constate }),
                acteur,
            )
            .await?;
            crate::discipline_d10::avertir_suiveurs(&mut tx, etab, *eleve, id, acteur).await?;
            let mut etat = EtatPunition::Donnee;
            if let Some(seance) = cmd.seance_id {
                let p = lire_punition(&mut tx, etab, id).await?;
                etat = self
                    .d2_affecter_tx(
                        &mut tx, etab, acteur, &p, seance, aujourdhui, gestion, false,
                    )
                    .await?;
            }
            out.push(PunitionDonnee {
                id,
                numero,
                eleve_id: *eleve,
                fait_constate: constate,
                etat: etat.code().into(),
                alertes_motif_interne: alertes.clone(),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── Cycle de vie (DIS-146, DIS-147) ─────────────────────────────────────────────────────────────────────

    /// Marque une punition faite (devoir rendu, excuse présentée) : son donneur ou la vie scolaire. Une retenue
    /// planifiée se pointe à l'appel de retenue (DIS-144) ; marquée faite ici, son affectation est close.
    pub async fn discipline_punition_effectuee_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        punition_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d2_staff(role).await?;
        let vs = self.d2_vie_scolaire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_punition(&mut tx, etab, punition_id).await?;
        if !(vs || p.donnee_par == acteur) {
            return Err(interdit());
        }
        changer_etat(&mut tx, etab, &p, GestePunition::Effectuer, acteur, None).await?;
        terminer_affectation(&mut tx, etab, punition_id, "punition_effectuee").await?;
        journaliser(
            &mut tx,
            etab,
            "punition",
            punition_id,
            "punition_effectuee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::PUNITION_EFFECTUEE,
            punition_id,
            Some(p.eleve_id),
            json!({ "punition_id": punition_id, "nature": p.nature, "famille": true }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Annule (erreur : le donneur pendant 24 h, la vie scolaire ensuite) ou lève (vie scolaire) une punition, avec
    /// un motif (R-DS8). L'avis initial est corrigé (événement d'annulation) ; une retenue planifiée libère sa place.
    pub async fn discipline_annuler_ou_lever_punition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        punition_id: Uuid,
        lever: bool,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.d2_staff(role).await?;
        let motif = regles::texte(motif, bornes::MOTIF_ETAT).map_err(refus)?;
        let vs = self.d2_vie_scolaire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_punition(&mut tx, etab, punition_id).await?;
        let autorise = vs
            || (!lever
                && p.donnee_par == acteur
                && regles_d2::annulation_par_donneur_possible(p.donnee_le, Utc::now()));
        if !autorise {
            return Err(interdit());
        }
        self.d2_annuler_ou_lever_tx(&mut tx, etab, acteur, &p, lever, &motif)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn d2_annuler_ou_lever_tx(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        acteur: Uuid,
        p: &PunitionRow,
        lever: bool,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let geste = if lever {
            GestePunition::Lever
        } else {
            GestePunition::Annuler
        };
        changer_etat(tx, etab, p, geste, acteur, Some(motif)).await?;
        terminer_affectation(
            tx,
            etab,
            p.id,
            if lever {
                "punition_levee"
            } else {
                "punition_annulee"
            },
        )
        .await?;
        journaliser(
            tx,
            etab,
            "punition",
            p.id,
            if lever {
                "punition_levee"
            } else {
                "punition_annulee"
            },
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            tx,
            etab,
            if lever {
                ev::PUNITION_LEVEE
            } else {
                ev::PUNITION_ANNULEE
            },
            p.id,
            Some(p.eleve_id),
            json!({ "punition_id": p.id, "nature": p.nature, "famille": true }),
            acteur,
        )
        .await?;
        Ok(())
    }

    // ── Retenues : gabarits et séances (DIS-106, DIS-143) ───────────────────────────────────────────────────

    async fn d2_exiger_retenues(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.d2_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await
    }

    pub(crate) async fn d2_verifier_lieu(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        salle_id: Option<Uuid>,
        lieu_texte: &Option<String>,
        surveillant: Option<Uuid>,
        capacite: i16,
    ) -> Result<(), EntDbError> {
        if salle_id.is_none() && lieu_texte.is_none() {
            return Err(refus(Refus::SeanceMalFormee));
        }
        if !(1..=bornes::CAPACITE_MAX).contains(&capacite) {
            return Err(refus(Refus::SeanceMalFormee));
        }
        if let Some(s) = salle_id {
            let ok: Option<bool> = sqlx::query_scalar(
                "SELECT actif FROM ent_salle WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(s)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            if ok != Some(true) {
                return Err(introuvable());
            }
        }
        if let Some(u) = surveillant {
            let membre: Option<String> = sqlx::query_scalar(
                "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
            )
            .bind(etab)
            .bind(u)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            if !membre
                .as_deref()
                .and_then(Role::parse)
                .is_some_and(|r| r.is_staff())
            {
                return Err(refus(Refus::SeanceMalFormee));
            }
        }
        Ok(())
    }

    /// Crée un gabarit récurrent de séance (« mercredi 13 h – 15 h, B12, 20 places »).
    pub async fn discipline_creer_gabarit_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        g: NouveauGabarit,
    ) -> Result<GabaritRetenue, EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        let libelle = regles::texte(&g.libelle, bornes::LIBELLE_TYPE).map_err(refus)?;
        let lieu =
            regles::texte_facultatif(g.lieu_texte.as_deref(), bornes::LIEU_TEXTE).map_err(refus)?;
        if !(1..=6).contains(&g.jour_semaine)
            || g.heure_fin <= g.heure_debut
            || g.heure_fin - g.heure_debut > Duration::hours(8)
        {
            return Err(refus(Refus::SeanceMalFormee));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.d2_verifier_lieu(
            &mut tx,
            etab,
            g.salle_id,
            &lieu,
            g.surveillant_user_id,
            g.capacite,
        )
        .await?;
        let out: GabaritRetenue = sqlx::query_as(
            "INSERT INTO ent_dis_retenue_gabarit (id, etablissement_id, libelle, jour_semaine, heure_debut, heure_fin,
                                                  salle_id, lieu_texte, surveillant_user_id, capacite, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             RETURNING id, libelle, jour_semaine, heure_debut, heure_fin, salle_id, lieu_texte, surveillant_user_id,
                       capacite, actif",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&libelle)
        .bind(g.jour_semaine)
        .bind(g.heure_debut)
        .bind(g.heure_fin)
        .bind(g.salle_id)
        .bind(&lieu)
        .bind(g.surveillant_user_id)
        .bind(g.capacite)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "retenue_gabarit",
            out.id,
            "gabarit_cree",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Active ou désactive un gabarit.
    pub async fn discipline_activer_gabarit_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        gabarit_id: Uuid,
        actif: bool,
    ) -> Result<(), EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_dis_retenue_gabarit SET actif = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(gabarit_id)
        .bind(actif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            "retenue_gabarit",
            gabarit_id,
            if actif {
                "gabarit_active"
            } else {
                "gabarit_desactive"
            },
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn discipline_gabarits_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<GabaritRetenue>, EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, libelle, jour_semaine, heure_debut, heure_fin, salle_id, lieu_texte, surveillant_user_id,
                    capacite, actif
               FROM ent_dis_retenue_gabarit WHERE etablissement_id = $1 ORDER BY jour_semaine, heure_debut, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Insère une séance datée et réserve sa salle. `Ok(None)` : salle prise (cours du socle 10 ou réservation).
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn d2_inserer_seance_tx(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        acteur: Uuid,
        gabarit_id: Option<Uuid>,
        s: &NouvelleSeance,
        usage: &str,
    ) -> Result<Option<Uuid>, EntDbError> {
        let sql = format!(
            "WITH {FZ} SELECT (($2::date + $3::time) AT TIME ZONE fz.z), (($2::date + $4::time) AT TIME ZONE fz.z) FROM fz"
        );
        let (debut, fin): (DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(&sql)
            .bind(etab)
            .bind(s.jour)
            .bind(s.heure_debut)
            .bind(s.heure_fin)
            .fetch_one(&mut **tx)
            .await
            .map_err(db)?;
        let mut reservation = None;
        if let Some(salle) = s.salle_id {
            if salle_occupee_par_un_cours(tx, etab, salle, debut, fin).await? {
                return Ok(None);
            }
            match reserver_salle(tx, etab, salle, debut, fin, acteur, s.capacite).await? {
                Some(r) => reservation = Some(r),
                None => return Ok(None),
            }
        }
        let id = Uuid::new_v4();
        let cree: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO ent_dis_retenue_seance (id, etablissement_id, gabarit_id, debut, fin, salle_id, lieu_texte,
                                                 reservation_id, surveillant_user_id, capacite, cree_par, usage)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (etablissement_id, gabarit_id, debut) WHERE gabarit_id IS NOT NULL DO NOTHING
             RETURNING id",
        )
        .bind(id)
        .bind(etab)
        .bind(gabarit_id)
        .bind(debut)
        .bind(fin)
        .bind(s.salle_id)
        .bind(&s.lieu_texte)
        .bind(reservation)
        .bind(s.surveillant_user_id)
        .bind(s.capacite)
        .bind(acteur)
        .bind(usage)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
        if cree.is_none() {
            return Ok(Some(Uuid::nil()));
        }
        journaliser(
            tx,
            etab,
            "retenue_seance",
            id,
            "seance_creee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            tx,
            etab,
            ev::SEANCE_RETENUE_CREEE,
            id,
            None,
            json!({ "seance_id": id, "salle_id": s.salle_id }),
            acteur,
        )
        .await?;
        Ok(Some(id))
    }

    pub(crate) fn d2_valider_seance(
        &self,
        s: &NouvelleSeance,
        aujourdhui: NaiveDate,
    ) -> Result<NouvelleSeance, EntDbError> {
        let lieu =
            regles::texte_facultatif(s.lieu_texte.as_deref(), bornes::LIEU_TEXTE).map_err(refus)?;
        if s.heure_fin <= s.heure_debut
            || s.heure_fin - s.heure_debut > Duration::hours(8)
            || s.jour < aujourdhui
            || s.jour > aujourdhui + Duration::days(bornes::HORIZON_SEANCE_JOURS)
            || s.jour.weekday() == Weekday::Sun
        {
            return Err(refus(Refus::SeanceMalFormee));
        }
        Ok(NouvelleSeance {
            lieu_texte: lieu,
            ..s.clone()
        })
    }

    /// Crée une séance de retenue (DIS-143) ; la salle est réservée au socle 10 dans la même transaction (refus si
    /// un cours ou une réservation l'occupe).
    pub async fn discipline_creer_seance_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: NouvelleSeance,
    ) -> Result<SeanceRetenue, EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let s = self.d2_valider_seance(&s, aujourdhui)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.d2_verifier_lieu(
            &mut tx,
            etab,
            s.salle_id,
            &s.lieu_texte,
            s.surveillant_user_id,
            s.capacite,
        )
        .await?;
        let id = self
            .d2_inserer_seance_tx(&mut tx, etab, acteur, None, &s, "retenue")
            .await?
            .ok_or_else(|| refus(Refus::SalleOccupee))?;
        let v: SeanceRetenue = sqlx::query_as(&select_seance("AND s.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Génère les séances des gabarits actifs sur une plage (au plus 62 jours), sauf jours fériés ; idempotent.
    pub async fn discipline_generer_seances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<BilanGeneration, EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        if au < du || au - du > Duration::days(62) {
            return Err(refus(Refus::SeanceMalFormee));
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let gabarits = self
            .discipline_gabarits_retenue_for_actor(etab, acteur, role)
            .await?;
        let mut bilan = BilanGeneration::default();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut jour = du.max(aujourdhui);
        while jour <= au {
            let ferie = feries(jour.year(), Territoire::Metropole, false)
                .iter()
                .any(|f| f.date == jour);
            for g in gabarits.iter().filter(|g| {
                g.actif
                    && i16::try_from(jour.weekday().number_from_monday()).ok()
                        == Some(g.jour_semaine)
            }) {
                // Vacances et fermetures de l'établissement, en plus des jours fériés.
                let (ferme,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM ent_periode_vacances v WHERE v.etablissement_id = $1 AND $2 BETWEEN v.debut AND v.fin)
                         OR EXISTS (SELECT 1 FROM ent_jour_calendrier j WHERE j.etablissement_id = $1 AND j.jour = $2 AND j.site_id IS NULL
                                     AND j.kind IN ('ferme', 'ferie', 'vacances'))",
                )
                .bind(etab)
                .bind(jour)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if ferie || ferme {
                    bilan.ignorees.push((jour, g.id));
                    continue;
                }
                let s = NouvelleSeance {
                    jour,
                    heure_debut: g.heure_debut,
                    heure_fin: g.heure_fin,
                    salle_id: g.salle_id,
                    lieu_texte: g.lieu_texte.clone(),
                    surveillant_user_id: g.surveillant_user_id,
                    capacite: g.capacite,
                };
                // Idempotence : une séance du gabarit à ce début existe déjà → rien (ni réservation).
                let existe: Option<i32> = sqlx::query_scalar(&format!(
                    "WITH {FZ} SELECT 1 FROM ent_dis_retenue_seance s, fz
                      WHERE s.etablissement_id = $1 AND s.gabarit_id = $2
                        AND s.debut = (($3::date + $4::time) AT TIME ZONE fz.z)"
                ))
                .bind(etab)
                .bind(g.id)
                .bind(jour)
                .bind(g.heure_debut)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                if existe.is_some() {
                    bilan.deja_presentes += 1;
                    continue;
                }
                match self
                    .d2_inserer_seance_tx(&mut tx, etab, acteur, Some(g.id), &s, "retenue")
                    .await?
                {
                    Some(id) if !id.is_nil() => bilan.creees += 1,
                    Some(_) => bilan.deja_presentes += 1,
                    None => bilan.ignorees.push((jour, g.id)),
                }
            }
            jour += Duration::days(1);
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Modifie le surveillant ou la capacité d'une séance planifiée (jamais sous le nombre d'élèves affectés).
    pub async fn discipline_modifier_seance_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        surveillant_user_id: Option<Uuid>,
        capacite: i16,
    ) -> Result<SeanceRetenue, EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat != "planifiee" {
            return Err(refus(Refus::SeanceIndisponible));
        }
        self.d2_verifier_lieu(
            &mut tx,
            etab,
            s.salle_id,
            &Some(String::new()),
            surveillant_user_id,
            capacite,
        )
        .await?;
        if occupation_seance(&mut tx, etab, seance_id).await? > i64::from(capacite) {
            return Err(refus(Refus::SeanceComplete));
        }
        sqlx::query(
            "UPDATE ent_dis_retenue_seance SET surveillant_user_id = $3, capacite = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .bind(surveillant_user_id)
        .bind(capacite)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "retenue_seance",
            seance_id,
            "seance_modifiee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SEANCE_RETENUE_MODIFIEE,
            seance_id,
            None,
            json!({ "seance_id": seance_id }),
            acteur,
        )
        .await?;
        let v: SeanceRetenue = sqlx::query_as(&select_seance("AND s.id = $2"))
            .bind(etab)
            .bind(seance_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Annule une séance (fermeture, surveillant absent) avec un motif ; ses élèves sont **reportés** sur
    /// `report_vers` s'il est donné (capacité et disponibilité vérifiées, préavis non exigé pour un report décidé par
    /// la vie scolaire), sinon remis « à planifier ». Les familles sont prévenues en une fois (un événement par
    /// punition). La salle est libérée au socle 10.
    pub async fn discipline_annuler_seance_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        motif: &str,
        report_vers: Option<Uuid>,
    ) -> Result<BilanReport, EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        let motif = regles::texte(motif, bornes::MOTIF_SEANCE).map_err(refus)?;
        if report_vers == Some(seance_id) {
            return Err(refus(Refus::SeanceIndisponible));
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat != "planifiee" {
            return Err(refus(Refus::SeanceIndisponible));
        }
        if let Some(cible) = report_vers {
            let c = lire_seance(&mut tx, etab, cible, true).await?;
            if c.etat != "planifiee" || c.debut <= Utc::now() {
                return Err(refus(Refus::SeanceIndisponible));
            }
        }
        let punitions: Vec<Uuid> = sqlx::query_scalar(
            "SELECT punition_id FROM ent_dis_retenue_affectation
              WHERE etablissement_id = $1 AND seance_id = $2 AND etat = 'active' ORDER BY affectee_le",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_dis_retenue_seance SET etat = 'annulee', etat_motif = $3, etat_par = $4, etat_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .bind(&motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(r) = s.reservation_id {
            liberer_reservation(&mut tx, etab, r, acteur).await?;
        }
        let mut bilan = BilanReport::default();
        for pid in punitions {
            terminer_affectation(
                &mut tx,
                etab,
                pid,
                if report_vers.is_some() {
                    "reportee"
                } else {
                    "seance_annulee"
                },
            )
            .await?;
            let p = lire_punition(&mut tx, etab, pid).await?;
            changer_etat(&mut tx, etab, &p, GestePunition::Deplanifier, acteur, None).await?;
            let mut reportee = false;
            if let Some(cible) = report_vers {
                let p = lire_punition(&mut tx, etab, pid).await?;
                // Savepoint : un élève indisponible sur la séance de report revient « à planifier » sans faire
                // échouer le report des autres.
                sqlx::query("SAVEPOINT dis_report")
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                match self
                    .d2_affecter_tx(&mut tx, etab, acteur, &p, cible, aujourdhui, true, true)
                    .await
                {
                    Ok(_) => {
                        sqlx::query("RELEASE SAVEPOINT dis_report")
                            .execute(&mut *tx)
                            .await
                            .map_err(db)?;
                        reportee = true;
                    }
                    Err(EntDbError::Refus(RefusMetier::Conflit, _)) => {
                        sqlx::query("ROLLBACK TO SAVEPOINT dis_report")
                            .execute(&mut *tx)
                            .await
                            .map_err(db)?;
                    }
                    Err(e) => return Err(e),
                }
            }
            if reportee {
                bilan.reportees.push(pid);
            } else {
                bilan.a_replanifier.push(pid);
                publier(
                    &mut tx,
                    etab,
                    ev::SEANCE_RETENUE_ANNULEE,
                    pid,
                    Some(p.eleve_id),
                    json!({ "punition_id": pid, "seance_id": seance_id, "famille": true, "report": false }),
                    acteur,
                )
                .await?;
            }
        }
        journaliser(
            &mut tx,
            etab,
            "retenue_seance",
            seance_id,
            "seance_annulee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SEANCE_RETENUE_ANNULEE,
            seance_id,
            None,
            json!({ "seance_id": seance_id, "reportees": bilan.reportees.len(), "a_replanifier": bilan.a_replanifier.len() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    // ── Affecter une retenue (DIS-142) ─────────────────────────────────────────────────────────────────────

    /// Affecte une punition de nature retenue à une séance : par son donneur ou par la vie scolaire. Séance planifiée
    /// et à venir ; place disponible ; élève libre (cours, stage, autre retenue) ; préavis d'au moins deux jours
    /// ouvrés aux familles (S-1305), que seule la vie scolaire peut écourter, motif tracé au journal.
    pub async fn discipline_affecter_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        punition_id: Uuid,
        seance_id: Uuid,
        preavis_court: bool,
    ) -> Result<(), EntDbError> {
        self.d2_staff(role).await?;
        let gestion = self
            .d2_a_etab(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?;
        if preavis_court && !gestion {
            return Err(interdit());
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_punition(&mut tx, etab, punition_id).await?;
        if !(gestion || p.donnee_par == acteur) {
            return Err(interdit());
        }
        self.d2_affecter_tx(
            &mut tx,
            etab,
            acteur,
            &p,
            seance_id,
            aujourdhui,
            gestion,
            preavis_court,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn d2_affecter_tx(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        acteur: Uuid,
        p: &PunitionRow,
        seance_id: Uuid,
        aujourdhui: NaiveDate,
        gestion: bool,
        preavis_court: bool,
    ) -> Result<EtatPunition, EntDbError> {
        if nature_punition(&p.nature) != NaturePunition::Retenue {
            return Err(refus(Refus::PasUneRetenue));
        }
        if etat_punition(p) == EtatPunition::Planifiee {
            return Err(refus(Refus::DejaAffectee));
        }
        let s = lire_seance(tx, etab, seance_id, true).await?;
        if s.etat != "planifiee" || s.debut <= Utc::now() {
            return Err(refus(Refus::SeanceIndisponible));
        }
        let preavis = crate::structure_etab::structure::entier(tx, etab, "discipline.preavis_retenue_jours").await? as u32;
        if !regles_d2::preavis_suffisant_de(preavis, aujourdhui, s.jour, est_ouvre)
            && !(gestion && preavis_court)
        {
            return Err(refus(Refus::PreavisInsuffisant));
        }
        regles_d2::place_disponible(s.capacite, occupation_seance(tx, etab, seance_id).await?)
            .map_err(refus)?;
        // Durée de la punition : la séance doit la contenir.
        if let Some(m) = p.duree_minutes {
            if s.fin - s.debut < Duration::minutes(i64::from(m)) {
                return Err(refus(Refus::SeanceMalFormee));
            }
        }
        if !eleve_disponible(tx, etab, p.eleve_id, s.debut, s.fin, p.id).await? {
            return Err(refus(Refus::EleveIndisponible));
        }
        let apres = changer_etat(tx, etab, p, GestePunition::Planifier, acteur, None).await?;
        let aff = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_retenue_affectation (id, etablissement_id, seance_id, punition_id, affectee_par)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(aff)
        .bind(etab)
        .bind(seance_id)
        .bind(p.id)
        .bind(acteur)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        journaliser(
            tx,
            etab,
            "retenue_affectation",
            aff,
            "retenue_planifiee",
            Some(acteur),
            Origine::Ecran,
            preavis_court.then_some("preavis_court"),
        )
        .await?;
        publier(
            tx,
            etab,
            ev::RETENUE_PLANIFIEE,
            p.id,
            Some(p.eleve_id),
            json!({ "punition_id": p.id, "seance_id": seance_id, "famille": true }),
            acteur,
        )
        .await?;
        Ok(apres)
    }

    // ── Appel de retenue (DIS-144) et clôture de la séance ─────────────────────────────────────────────────

    async fn d2_exiger_surveillance(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: &SeanceRow,
    ) -> Result<(), EntDbError> {
        self.d2_staff(role).await?;
        if s.surveillant_user_id == Some(acteur)
            || self
                .d2_a_etab(etab, acteur, role, Action::DisciplineRetenuesGerer)
                .await?
        {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// Liste du surveillant (DIS-154) : élèves affectés, classe, travail à faire, durée ; **sans motif** ni donneur.
    pub async fn discipline_liste_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<ListeRetenue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, false).await?;
        tx.commit().await.map_err(db)?;
        self.d2_exiger_surveillance(etab, acteur, role, &s).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seance: SeanceRetenue = sqlx::query_as(&select_seance("AND s.id = $2"))
            .bind(etab)
            .bind(seance_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let lignes: Vec<LigneListeRetenue> = sqlx::query_as(
            "SELECT a.id AS affectation_id, p.id AS punition_id, p.eleve_id, (e.nom || ' ' || e.prenom) AS eleve_nom,
                    e.classe, p.travail, p.duree_minutes, a.presence, a.travail_rendu
               FROM ent_dis_retenue_affectation a
               JOIN ent_dis_punition p ON p.etablissement_id = a.etablissement_id AND p.id = a.punition_id
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE a.etablissement_id = $1 AND a.seance_id = $2
                AND (a.etat = 'active' OR a.fin_motif IN ('effectuee', 'manquee', 'excusee'))
              ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "retenue_seance",
            seance_id,
            "liste_lue",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ListeRetenue { seance, lignes })
    }

    /// Pointe l'appel de retenue : présent ou en retard → faite ; absent → non faite (suite **proposée** à la vie
    /// scolaire, R-DS15) ; excusé → à replanifier. Le pointage est figé (l'affectation se termine). Le surveillant
    /// de la séance ou la vie scolaire, à partir de 15 minutes avant le début.
    pub async fn discipline_pointer_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        pointages: &[Pointage],
        origine: Origine,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        self.d2_exiger_surveillance(etab, acteur, role, &s).await?;
        if s.etat != "planifiee" || Utc::now() < s.debut - Duration::minutes(15) {
            return Err(refus(Refus::SeanceIndisponible));
        }
        let mut n = 0;
        for pt in pointages {
            let aff: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_dis_retenue_affectation
                  WHERE etablissement_id = $1 AND seance_id = $2 AND punition_id = $3 AND etat = 'active' FOR UPDATE",
            )
            .bind(etab)
            .bind(seance_id)
            .bind(pt.punition_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let aff = aff.ok_or_else(introuvable)?;
            let p = lire_punition(&mut tx, etab, pt.punition_id).await?;
            let geste = regles_d2::effet_presence(pt.presence);
            let fin_motif = match geste {
                GestePunition::Effectuer => "effectuee",
                GestePunition::Manquer => "manquee",
                _ => "excusee",
            };
            sqlx::query(
                "UPDATE ent_dis_retenue_affectation
                    SET presence = $3, travail_rendu = $4, pointe_par = $5, pointe_le = now(),
                        etat = 'terminee', fin_motif = $6, fin_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(aff)
            .bind(pt.presence.code())
            .bind(pt.travail_rendu)
            .bind(acteur)
            .bind(fin_motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            changer_etat(&mut tx, etab, &p, geste, acteur, None).await?;
            journaliser(
                &mut tx,
                etab,
                "retenue_affectation",
                aff,
                "retenue_pointee",
                Some(acteur),
                origine,
                None,
            )
            .await?;
            let (type_ev, famille) = match geste {
                GestePunition::Effectuer => (ev::PUNITION_EFFECTUEE, true),
                GestePunition::Manquer => (ev::RETENUE_MANQUEE, true),
                // Excusé : la famille connaît déjà le motif de l'absence ; elle sera prévenue de la nouvelle date.
                _ => (ev::RETENUE_EXCUSEE, false),
            };
            publier(
                &mut tx,
                etab,
                type_ev,
                p.id,
                Some(p.eleve_id),
                json!({ "punition_id": p.id, "seance_id": seance_id, "presence": pt.presence.code(),
                        "famille": famille }),
                acteur,
            )
            .await?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Clôt la séance une fois tous les élèves pointés.
    pub async fn discipline_clore_seance_retenue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        self.d2_exiger_surveillance(etab, acteur, role, &s).await?;
        if s.etat != "planifiee" || Utc::now() < s.debut {
            return Err(refus(Refus::SeanceIndisponible));
        }
        let restants: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_retenue_affectation WHERE etablissement_id = $1 AND seance_id = $2 AND etat = 'active'",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if restants > 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "tous les élèves de la séance doivent être pointés avant la clôture",
            ));
        }
        sqlx::query(
            "UPDATE ent_dis_retenue_seance SET etat = 'tenue', etat_par = $3, etat_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "retenue_seance",
            seance_id,
            "seance_tenue",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SEANCE_RETENUE_TENUE,
            seance_id,
            None,
            json!({ "seance_id": seance_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Planning des retenues d'une plage (DIS-152, au plus 31 jours) : séances, lieu, capacité, nombre d'élèves.
    pub async fn discipline_planning_retenues_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceRetenue>, EntDbError> {
        self.d2_staff(role).await?;
        // La vie scolaire voit tout le planning ; un surveillant, ses séances ; un donneur de punitions, les séances
        // planifiées pour choisir celle d'une retenue (sans élèves).
        let gestion = self
            .d2_a_etab(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?;
        if !gestion {
            self.exiger_action_quelconque(etab, acteur, role, Action::PunitionsDonner)
                .await?;
        }
        if au < du || au - du > Duration::days(31) {
            return Err(refus(Refus::SeanceMalFormee));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Vec<SeanceRetenue> = sqlx::query_as(&select_seance(
            "AND (s.debut AT TIME ZONE fz.z)::date BETWEEN $2 AND $3 AND s.usage = 'retenue'
             AND ($4 OR s.etat = 'planifiee' OR s.surveillant_user_id = $5)
             ORDER BY s.debut, s.id",
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(gestion)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Punitions à suivre (DIS-145) : retenues manquées et retenues jamais planifiées. La suite est **proposée** par
    /// la vie scolaire (replanifier, lever, entretien, autre punition) : rien n'est créé automatiquement (R-DS15).
    pub async fn discipline_punitions_a_suivre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<PunitionASuivre>, EntDbError> {
        self.d2_exiger_retenues(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v: Vec<PunitionASuivre> = sqlx::query_as(
            "SELECT p.id AS punition_id, p.numero, p.eleve_id, (e.nom || ' ' || e.prenom) AS eleve_nom, p.nature,
                    p.etat, p.donnee_le,
                    (SELECT a.presence FROM ent_dis_retenue_affectation a
                      WHERE a.etablissement_id = p.etablissement_id AND a.punition_id = p.id AND a.presence IS NOT NULL
                      ORDER BY a.pointe_le DESC LIMIT 1) AS derniere_presence
               FROM ent_dis_punition p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.nature = 'retenue' AND p.etat IN ('donnee', 'non_effectuee')
              ORDER BY (p.etat = 'non_effectuee') DESC, p.donnee_le
              LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.retirer_eleves_caches(etab, acteur, role, &mut v, |x| x.eleve_id).await?;
        Ok(v)
    }

    /// Rappel de la veille (DIS-153, S-1318) : un événement `discipline.retenue_rappel` par affectation de la séance
    /// du lendemain, une seule fois (idempotent). Tâche système, au jour de chaque établissement.
    pub async fn discipline_rappels_retenue_systeme(
        &self,
        etab: Uuid,
    ) -> Result<usize, EntDbError> {
        if !self.automatisme_actif(etab, "discipline.rappels_retenue").await? {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, Uuid, Uuid, Uuid, NaiveDate)> = sqlx::query_as(&format!(
            "WITH {FZ}
             UPDATE ent_dis_retenue_affectation a SET rappel_emis_le = now()
               FROM ent_dis_retenue_seance s, ent_dis_punition p, fz
              WHERE a.etablissement_id = $1 AND a.etat = 'active' AND a.rappel_emis_le IS NULL
                AND s.etablissement_id = a.etablissement_id AND s.id = a.seance_id AND s.etat = 'planifiee'
                AND p.etablissement_id = a.etablissement_id AND p.id = a.punition_id
                AND (s.debut AT TIME ZONE fz.z)::date = ent_aujourdhui_etab($1) + 1
              RETURNING a.id, a.punition_id, p.eleve_id, s.id, (s.debut AT TIME ZONE fz.z)::date"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (aff, punition, eleve, seance, jour) in &rows {
            journaliser(
                &mut tx,
                etab,
                "retenue_affectation",
                *aff,
                "rappel_emis",
                None,
                Origine::Systeme,
                None,
            )
            .await?;
            tx.publier(ent_events::MetierEventDraft {
                etablissement_id: etab,
                type_name: ev::RETENUE_RAPPEL.to_string(),
                aggregate: ent_events::AggregateKind::Discipline,
                aggregate_id: *punition,
                eleve_id: Some(*eleve),
                payload: json!({ "punition_id": punition, "seance_id": seance, "jour": jour, "famille": true }),
                actor_user_id: None,
            })
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(rows.len())
    }

    /// EQ072 : les séances des huit prochaines semaines existent toujours pour les créneaux actifs (réglable). Elles sont
    /// créées au nom d'une personne qui gère les retenues ; une séance annulée n'est jamais recréée.
    pub async fn discipline_seances_auto(&self, etab: Uuid) -> Result<u32, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !crate::structure_etab::structure::booleen(&mut tx, etab, "discipline.seances_retenue_auto").await? {
            return Ok(0);
        }
        let actifs: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_dis_retenue_gabarit WHERE etablissement_id = $1 AND actif")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if actifs == 0 {
            return Ok(0);
        }
        let mut comptes = self.porteurs_du_droit_conn(&mut tx, etab, Action::DisciplineRetenuesGerer).await?;
        comptes.sort();
        let mut candidats = Vec::new();
        for c in comptes {
            let roles: Vec<String> = sqlx::query_scalar(
                "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') ORDER BY role",
            )
            .bind(etab)
            .bind(c)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            candidats.extend(roles.into_iter().map(|r| (c, r)));
        }
        tx.commit().await.map_err(db)?;
        let mut auteur = None;
        for (c, role) in candidats {
            if self.a_action_etablissement(etab, c, &role, Action::DisciplineRetenuesGerer).await? {
                auteur = Some((c, role));
                break;
            }
        }
        let Some((acteur, role)) = auteur else {
            return Ok(0);
        };
        let jour = self.aujourdhui_etablissement(etab).await?;
        Ok(self
            .discipline_generer_seances_for_actor(etab, acteur, &role, jour, jour + Duration::days(56))
            .await?
            .creees as u32)
    }

    pub async fn discipline_seances_auto_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("discipline_seances_auto"))
            .await
            .map_err(db)?
        {
            match self.discipline_seances_auto(etab).await {
                Ok(n) => total += n as usize,
                Err(e) => tracing::warn!(%etab, "séances de retenue : {e}"),
            }
        }
        Ok(total)
    }

    /// Tâche système : rappels de la veille dans chaque établissement ; un établissement en erreur n'arrête pas les
    /// suivants.
    pub async fn discipline_rappels_retenue_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("discipline_rappels_retenue"),
        )
        .await
        .map_err(db)?
        {
            match self.discipline_rappels_retenue_systeme(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, "rappels de retenue : {e}"),
            }
        }
        Ok(total)
    }

    // ── Exclusion ponctuelle de cours (DIS-148 à DIS-150) ──────────────────────────────────────────────────

    /// « Appel à la vie scolaire » depuis l'appel (DIS-325) : un élève refuse de sortir, ou le cours ne peut plus
    /// continuer. Prévient les CPE (à défaut la direction), sans nom d'élève sur l'écran verrouillé. Rien n'est
    /// enregistré contre l'élève. Renvoie le nombre de personnes prévenues (zéro : appeler soi-même).
    pub async fn discipline_appel_vie_scolaire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        appel_id: Uuid,
        eleve_id: Option<Uuid>,
        lieu: &str,
    ) -> Result<usize, EntDbError> {
        self.d2_staff(role).await?;
        let lieu = lieu.trim();
        if lieu.is_empty() || lieu.chars().count() > 80 || lieu.chars().any(char::is_control) {
            return Err(EntDbError::SaisieInvalide("indiquez la salle ou le lieu (80 caractères au plus)"));
        }
        let appel = self.repo_appels().get(etab, appel_id).await?.ok_or(EntDbError::AppelInvalide)?;
        self.autoriser_acces_appel_pub(&appel, acteur, role).await?;
        if let Some(e) = eleve_id {
            self.exiger_eleve_existe(etab, e).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut comptes: Vec<Uuid> = Vec::new();
        for r in ["cpe", "direction"] {
            comptes = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = $2 AND user_id <> $3
                    AND etat = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1))",
            )
            .bind(etab)
            .bind(r)
            .bind(acteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if !comptes.is_empty() {
                break;
            }
        }
        let qui: Option<String> = sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(acteur)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let id = Uuid::new_v4();
        let corps = format!("{} demande la vie scolaire : {lieu}.", qui.as_deref().unwrap_or("Un professeur"));
        let cibles = [("push".to_string(), Utc::now(), false), ("email".to_string(), Utc::now(), false)];
        for user in &comptes {
            notifier_personne_cibles(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: *user,
                    kind: "discipline.appel_vie_scolaire",
                    titre: "La vie scolaire est demandée en classe",
                    corps: &corps,
                    eleve_id,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: id,
                    cle_dedup: format!("appel_vs:{id}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                id,
                &cibles,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(comptes.len())
    }

    /// Exclut un élève du cours **depuis l'appel** : le professeur de la séance (ou son délégué), avec un motif rédigé
    /// pour la famille et le travail demandé (RG-34). Dans une transaction : punition `exclusion_cours`, ligne d'appel
    /// « localisé, vie scolaire » (jamais absent, R-DS19), suivi d'arrivée. L'alerte de non-arrivée part du socle 12
    /// au délai du profil (S-1306).
    pub async fn discipline_exclure_du_cours_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: ExclureDuCours,
    ) -> Result<PunitionDonnee, EntDbError> {
        let etab = cmd.etablissement_id;
        self.d2_staff(role).await?;
        let appel = self
            .repo_appels()
            .get(etab, cmd.appel_id)
            .await?
            .ok_or(EntDbError::AppelInvalide)?;
        self.autoriser_acces_appel_pub(&appel, acteur, role).await?;
        self.exiger_eleve_existe(etab, cmd.eleve_id).await?;
        let travail = regles::texte(&cmd.travail, bornes::TRAVAIL).map_err(refus)?;
        regles_d2::saisie(NaturePunition::ExclusionCours, true, Some(&travail)).map_err(refus)?;
        let motif_interne =
            regles::texte_facultatif(cmd.motif_interne.as_deref(), bornes::MOTIF_INTERNE)
                .map_err(refus)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.d2_amorcer_types(&mut tx, etab).await?;
        let type_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_dis_punition_type
              WHERE etablissement_id = $1 AND nature = 'exclusion_cours' AND actif AND ($2::uuid IS NULL OR id = $2)
              ORDER BY ordre, libelle LIMIT 1",
        )
        .bind(etab)
        .bind(cmd.type_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let type_id = type_id.ok_or_else(|| refus(Refus::TypePunitionInconnu))?;
        let deja: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM ent_dis_exclusion_cours WHERE etablissement_id = $1 AND appel_id = $2 AND eleve_id = $3",
        )
        .bind(etab)
        .bind(cmd.appel_id)
        .bind(cmd.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if deja.is_some() {
            return Err(refus(Refus::DejaAffectee));
        }
        let motif =
            controler_motif_famille(&mut tx, etab, None, cmd.eleve_id, &[], &cmd.motif_famille)
                .await?;
        let alertes: Vec<contenu::Alerte> = motif_interne
            .as_deref()
            .map(|m| {
                contenu::controler(m, &[])
                    .into_iter()
                    .filter(|a| *a != contenu::Alerte::NomEleve)
                    .collect()
            })
            .unwrap_or_default();
        let ev_appel = self
            .appel_exclusion_tx(
                &mut tx,
                etab,
                cmd.appel_id,
                cmd.eleve_id,
                acteur,
                &cmd.canal,
            )
            .await?;
        let numero = prochain_numero(&mut tx, etab, annee_scolaire(aujourdhui), "PUN").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_punition (id, etablissement_id, numero, eleve_id, type_id, nature, motif_famille,
                                           motif_interne, controle_interne, travail, donnee_par)
             VALUES ($1, $2, $3, $4, $5, 'exclusion_cours', $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(cmd.eleve_id)
        .bind(type_id)
        .bind(&motif)
        .bind(&motif_interne)
        .bind(if alertes.is_empty() { "ok" } else { "averti" })
        .bind(&travail)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_dis_exclusion_cours (punition_id, etablissement_id, appel_id, eleve_id, accompagne_par)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.appel_id)
        .bind(cmd.eleve_id)
        .bind(cmd.accompagne_par.code())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "exclusion_cours",
            id,
            "exclusion_cours",
            Some(acteur),
            cmd.origine,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::PUNITION_DONNEE,
            id,
            Some(cmd.eleve_id),
            json!({ "punition_id": id, "nature": "exclusion_cours", "famille": true, "avis": true, "fait_constate": false }),
            acteur,
        )
        .await?;
        crate::discipline_d10::avertir_suiveurs(&mut tx, etab, cmd.eleve_id, id, acteur).await?;
        publier(
            &mut tx,
            etab,
            ev::EXCLUSION_COURS,
            id,
            Some(cmd.eleve_id),
            json!({ "punition_id": id, "appel_id": cmd.appel_id, "accompagne_par": cmd.accompagne_par.code() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev_appel]);
        Ok(PunitionDonnee {
            id,
            numero,
            eleve_id: cmd.eleve_id,
            fait_constate: false,
            etat: EtatPunition::Donnee.code().into(),
            alertes_motif_interne: alertes,
        })
    }

    /// Confirme l'arrivée à la vie scolaire d'un élève exclu de cours (DIS-149) : la vie scolaire (retenues ou
    /// localisation). La ligne d'appel du socle 12 est confirmée dans la même transaction.
    pub async fn discipline_confirmer_arrivee_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        punition_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d2_staff(role).await?;
        if !(self
            .d2_a_etab(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?
            || self
                .d2_a_etab(etab, acteur, role, Action::LocalisationPoser)
                .await?)
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let x: Option<(Uuid, Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT appel_id, eleve_id, arrivee_le FROM ent_dis_exclusion_cours
              WHERE etablissement_id = $1 AND punition_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(punition_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (appel, eleve, arrivee) = x.ok_or_else(introuvable)?;
        if arrivee.is_some() {
            return Err(refus(Refus::DejaRendu));
        }
        let ev_appel = self
            .appel_arrivee_tx(&mut tx, etab, appel, eleve, acteur)
            .await?;
        journaliser(
            &mut tx,
            etab,
            "exclusion_cours",
            punition_id,
            "arrivee_confirmee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::EXCLUSION_COURS_ARRIVEE,
            punition_id,
            Some(eleve),
            json!({ "punition_id": punition_id, "appel_id": appel }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev_appel]);
        Ok(())
    }

    /// Rapport écrit du professeur sur une exclusion de cours (DIS-150) : texte **interne**, écrit une fois par le
    /// donneur ; avertissements de contenu non bloquants (R-DS6).
    pub async fn discipline_rapport_exclusion_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        punition_id: Uuid,
        texte: &str,
    ) -> Result<Vec<contenu::Alerte>, EntDbError> {
        self.d2_staff(role).await?;
        let texte = regles::texte(texte, bornes::RAPPORT_EXCLUSION).map_err(refus)?;
        let alertes: Vec<contenu::Alerte> = contenu::controler(&texte, &[])
            .into_iter()
            .filter(|a| *a != contenu::Alerte::NomEleve)
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_punition(&mut tx, etab, punition_id).await?;
        if p.donnee_par != acteur {
            return Err(interdit());
        }
        let r = sqlx::query(
            "UPDATE ent_dis_exclusion_cours SET rapport_texte = $3, rapport_controle = $4, rapport_le = now()
              WHERE etablissement_id = $1 AND punition_id = $2 AND rapport_le IS NULL",
        )
        .bind(etab)
        .bind(punition_id)
        .bind(&texte)
        .bind(if alertes.is_empty() { "ok" } else { "averti" })
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(Refus::DejaRendu));
        }
        journaliser(
            &mut tx,
            etab,
            "exclusion_cours",
            punition_id,
            "rapport_rendu",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::EXCLUSION_COURS_RAPPORT,
            punition_id,
            Some(p.eleve_id),
            json!({ "punition_id": punition_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(alertes)
    }

    /// Exclusions de cours d'un jour (vie scolaire) : en route, arrivées, rapports manquants (rappel de fin de journée).
    /// Le professeur voit les siennes (rapports à rédiger).
    pub async fn discipline_exclusions_du_jour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<ExclusionVue>, EntDbError> {
        self.d2_staff(role).await?;
        let vs = self.d2_vie_scolaire(etab, acteur, role).await?
            || self
                .d2_a_etab(etab, acteur, role, Action::LocalisationPoser)
                .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "WITH {FZ}
             SELECT x.punition_id, p.numero, x.appel_id, x.eleve_id, (e.nom || ' ' || e.prenom) AS eleve_nom, e.classe,
                    p.donnee_par AS exclu_par, x.exclu_le, x.accompagne_par, x.arrivee_le,
                    (x.rapport_le IS NOT NULL) AS rapport_rendu, p.travail
               FROM ent_dis_exclusion_cours x CROSS JOIN fz
               JOIN ent_dis_punition p ON p.etablissement_id = x.etablissement_id AND p.id = x.punition_id
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND (x.exclu_le AT TIME ZONE fz.z)::date = $2
                AND p.etat <> 'annulee' AND ($3 OR p.donnee_par = $4)
              ORDER BY x.exclu_le"
        ))
        .bind(etab)
        .bind(jour)
        .bind(vs)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Confiscations (DIS-136) ────────────────────────────────────────────────────────────────────────────

    /// Confisque un objet (L511-5) : tout personnel qui peut punir l'élève (ou fait constaté). Ce n'est pas une
    /// punition (§32.3) ; la remise est tracée.
    #[allow(clippy::too_many_arguments)]
    pub async fn discipline_confisquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        objet: ObjetConfisque,
        description: Option<&str>,
        remise: RemisePrevue,
        incident_id: Option<Uuid>,
        origine: Origine,
    ) -> Result<Confiscation, EntDbError> {
        self.d2_staff(role).await?;
        self.exiger_action_quelconque(etab, acteur, role, Action::PunitionsDonner)
            .await?;
        self.exiger_eleve_existe(etab, eleve_id).await?;
        let description =
            regles::texte_facultatif(description, bornes::DESCRIPTION_OBJET).map_err(refus)?;
        if matches!(
            objet,
            ObjetConfisque::Autre | ObjetConfisque::ObjetDangereux
        ) && description.is_none()
        {
            return Err(refus(Refus::DescriptionObligatoire));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_confiscation (id, etablissement_id, eleve_id, objet, description, incident_id,
                                               remise_prevue, confisque_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(objet.code())
        .bind(&description)
        .bind(incident_id)
        .bind(remise.code())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "confiscation",
            id,
            "objet_confisque",
            Some(acteur),
            origine,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::OBJET_CONFISQUE,
            id,
            Some(eleve_id),
            json!({ "confiscation_id": id, "objet": objet.code(), "remise": remise.code(),
                    "famille": remise == RemisePrevue::Famille }),
            acteur,
        )
        .await?;
        let c: Confiscation = sqlx::query_as(&format!(
            "{SELECT_CONFISCATION} WHERE c.etablissement_id = $1 AND c.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Trace la remise de l'objet : celui qui l'a confisqué ou la vie scolaire.
    pub async fn discipline_rendre_objet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        confiscation_id: Uuid,
        rendu_a: RemisePrevue,
    ) -> Result<(), EntDbError> {
        self.d2_staff(role).await?;
        let vs = self.d2_vie_scolaire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<(Uuid, Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT eleve_id, confisque_par, rendu_le FROM ent_dis_confiscation
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(confiscation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, par, rendu) = c.ok_or_else(introuvable)?;
        if !(vs || par == acteur) {
            return Err(interdit());
        }
        if rendu.is_some() {
            return Err(refus(Refus::DejaRendu));
        }
        let a = match rendu_a {
            RemisePrevue::EleveFinJournee => "eleve",
            RemisePrevue::Famille => "famille",
        };
        sqlx::query(
            "UPDATE ent_dis_confiscation SET rendu_a = $3, rendu_par = $4, rendu_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(confiscation_id)
        .bind(a)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "confiscation",
            confiscation_id,
            "objet_rendu",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::OBJET_RENDU,
            confiscation_id,
            Some(eleve),
            json!({ "confiscation_id": confiscation_id, "rendu_a": a }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Objets non rendus (CD-14 : rappel en fin de journée) : la vie scolaire voit tout, chacun ses confiscations.
    pub async fn discipline_objets_non_rendus_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Confiscation>, EntDbError> {
        self.d2_staff(role).await?;
        let vs = self.d2_vie_scolaire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "{SELECT_CONFISCATION} WHERE c.etablissement_id = $1 AND c.rendu_le IS NULL AND ($2 OR c.confisque_par = $3)
              ORDER BY c.confisque_le"
        ))
        .bind(etab)
        .bind(vs)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Lectures (DIS-151, §15, §21.2) ─────────────────────────────────────────────────────────────────────

    /// Mes punitions données (DIS-151) et leur exécution : les siennes seulement, y compris après le départ de
    /// l'élève de ses cours (R-DS27).
    pub async fn discipline_mes_punitions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<PunitionVue>, EntDbError> {
        self.d2_staff(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "{SELECT_PUNITION} WHERE p.etablissement_id = $1 AND p.donnee_par = $2 ORDER BY p.donnee_le DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Punitions d'un élève pour le personnel. La vie scolaire et la direction (`discipline.incidents.lire` sur
    /// l'établissement) : toutes, motif interne compris ; un professeur de l'élève : les siennes (R-DS27), et pour les
    /// autres seulement « retenue prévue le … », sans motif ni donneur (§21.2). Lecture journalisée.
    pub async fn discipline_punitions_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<PunitionVue>, EntDbError> {
        self.d2_staff(role).await?;
        let tout = self
            .d2_a_etab(etab, acteur, role, Action::DisciplineIncidentsLire)
            .await?;
        if tout {
            self.exiger_eleve_existe(etab, eleve_id).await?;
        } else {
            self.exiger_action_eleve(etab, acteur, role, Action::PunitionsDonner, eleve_id)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v: Vec<PunitionVue> = sqlx::query_as(&format!(
            "{SELECT_PUNITION} WHERE p.etablissement_id = $1 AND p.eleve_id = $2
               AND ($3 OR p.donnee_par = $4 OR p.etat = 'planifiee')
             ORDER BY p.donnee_le DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(eleve_id)
        .bind(tout)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "punition",
            eleve_id,
            "punitions_lues",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        if !tout {
            for p in v.iter_mut().filter(|p| p.donnee_par != Some(acteur)) {
                p.motif_famille = None;
                p.motif_interne = None;
                p.travail = None;
                p.donnee_par = None;
                p.incident_id = None;
                p.etat_motif = None;
            }
        }
        Ok(v)
    }

    /// L'élève est bien le titulaire de ce compte et l'établissement a coché `discipline.eleve_voit_punitions`.
    async fn exiger_eleve_voit_punitions(&self, etab: Uuid, acteur: Uuid, eleve_id: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sien: Option<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(acteur)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let actif = crate::structure_etab::structure::booleen(&mut tx, etab, "discipline.eleve_voit_punitions").await?;
        tx.commit().await.map_err(db)?;
        if sien == Some(eleve_id) && actif {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// Punitions de son enfant, pour un parent lié qui a la vie scolaire (`peut_voir_vs`, lien communicant), ou, si l'établissement
    /// a coché `discipline.eleve_voit_punitions`, pour l'élève lui-même (les siennes seulement, sans contestation) : jamais
    /// les punitions annulées (elles n'ont pas existé pour la famille), ni le motif interne, ni le donneur.
    pub async fn discipline_punitions_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<PunitionFamille>, EntDbError> {
        let par_l_eleve = match Role::parse(role) {
            Some(Role::Parent) => {
                let s = self
                    .dossier_sections_for_actor(etab, acteur, role, eleve_id)
                    .await?;
                if !s.vs {
                    return Err(interdit());
                }
                false
            }
            // L'élève ne lit ses punitions que si l'établissement a coché le réglage, et seulement les siennes.
            Some(Role::Eleve) => {
                self.exiger_eleve_voit_punitions(etab, acteur, eleve_id).await?;
                true
            }
            _ => return Err(interdit()),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<PunitionVue> = sqlx::query_as(&format!(
            "{SELECT_PUNITION} WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.etat <> 'annulee'
             ORDER BY p.donnee_le DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ouvertes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT c.punition_id FROM ent_dis_punition_contestation c
               JOIN ent_dis_punition p ON p.etablissement_id = c.etablissement_id AND p.id = c.punition_id
              WHERE c.etablissement_id = $1 AND p.eleve_id = $2 AND c.repondu_le IS NULL",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let repondues: Vec<(Uuid, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT ON (c.punition_id) c.punition_id, c.issue, c.reponse
               FROM ent_dis_punition_contestation c
               JOIN ent_dis_punition p ON p.etablissement_id = c.etablissement_id AND p.id = c.punition_id
              WHERE c.etablissement_id = $1 AND p.eleve_id = $2 AND c.formee_par = $3 AND c.repondu_le IS NOT NULL
              ORDER BY c.punition_id, c.repondu_le DESC",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let maintenant = Utc::now();
        Ok(rows
            .into_iter()
            .map(|p| {
                let (contestation_issue, contestation_reponse) = repondues
                    .iter()
                    .find(|r| r.0 == p.id)
                    .map(|r| (r.1.clone(), r.2.clone()))
                    .unwrap_or_default();
                let etat = EtatPunition::parse(&p.etat).unwrap_or(EtatPunition::Donnee);
                let en_cours = ouvertes.contains(&p.id);
                PunitionFamille {
                    id: p.id,
                    numero: p.numero,
                    type_libelle: p.type_libelle,
                    nature: p.nature,
                    motif: p.motif_famille.unwrap_or_default(),
                    travail: p.travail,
                    echeance: p.echeance,
                    donnee_le: p.donnee_le,
                    etat: p.etat,
                    etat_libelle: regles_d2::etat_pour_famille(etat),
                    retenue_debut: p.seance_debut,
                    retenue_fin: p.seance_fin,
                    retenue_lieu: p.seance_lieu,
                    contestable: !par_l_eleve
                        && !en_cours
                        && !matches!(etat, EtatPunition::Annulee | EtatPunition::Levee)
                        && maintenant - p.donnee_le
                            <= Duration::days(regles_d2::CONTESTATION_RECEVABLE_JOURS),
                    contestation_en_cours: en_cours && !par_l_eleve,
                    contestation_issue,
                    contestation_reponse,
                }
            })
            .collect())
    }

    // ── Contestation (DIS-292) ─────────────────────────────────────────────────────────────────────────────

    /// Un parent qui a la vie scolaire conteste une punition de son enfant, par écrit, vers la direction ; réponse
    /// motivée attendue sous [`regles_d2::REPONSE_CONTESTATION_JOURS`] jours.
    pub async fn discipline_contester_punition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        punition_id: Uuid,
        texte: &str,
    ) -> Result<Contestation, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(interdit());
        }
        let texte = regles::texte(texte, bornes::CONTESTATION).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(Uuid, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT eleve_id, donnee_le, etat FROM ent_dis_punition WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(punition_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, donnee_le, etat) = p.ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        let s = self
            .dossier_sections_for_actor(etab, acteur, role, eleve)
            .await?;
        if !s.vs {
            // Même réponse qu'une punition inexistante : pas de fuite sur l'existence.
            return Err(introuvable());
        }
        if matches!(etat.as_str(), "annulee" | "levee") {
            return Err(refus(Refus::PunitionTerminee));
        }
        if Utc::now() - donnee_le > Duration::days(regles_d2::CONTESTATION_RECEVABLE_JOURS) {
            return Err(refus(Refus::ContestationHorsDelai));
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let echeance = aujourdhui + Duration::days(regles_d2::REPONSE_CONTESTATION_JOURS);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_dis_punition_contestation (id, etablissement_id, punition_id, formee_par, texte, echeance)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(punition_id)
        .bind(acteur)
        .bind(&texte)
        .bind(echeance)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(Refus::ContestationOuverte));
        }
        journaliser(
            &mut tx,
            etab,
            "contestation",
            id,
            "punition_contestee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::PUNITION_CONTESTEE,
            punition_id,
            Some(eleve),
            json!({ "contestation_id": id, "punition_id": punition_id }),
            acteur,
        )
        .await?;
        let c = self.d2_lire_contestation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    async fn d2_lire_contestation(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<Contestation, EntDbError> {
        sqlx::query_as(
            "SELECT c.id, c.punition_id, p.numero, p.eleve_id, (e.nom || ' ' || e.prenom) AS eleve_nom, e.classe, c.texte,
                    c.recue_le, c.echeance, c.issue, c.reponse, c.repondu_le
               FROM ent_dis_punition_contestation c
               JOIN ent_dis_punition p ON p.etablissement_id = c.etablissement_id AND p.id = c.punition_id
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    /// Contestations ouvertes (direction, `discipline.gerer`), échéance la plus proche d'abord.
    pub async fn discipline_contestations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Contestation>, EntDbError> {
        self.d2_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT c.id, c.punition_id, p.numero, p.eleve_id, (e.nom || ' ' || e.prenom) AS eleve_nom, e.classe, c.texte,
                    c.recue_le, c.echeance, c.issue, c.reponse, c.repondu_le
               FROM ent_dis_punition_contestation c
               JOIN ent_dis_punition p ON p.etablissement_id = c.etablissement_id AND p.id = c.punition_id
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE c.etablissement_id = $1 AND c.repondu_le IS NULL
              ORDER BY c.echeance, c.recue_le",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Réponse motivée de la direction (`discipline.gerer`) : punition maintenue, annulée ou levée, dans la même
    /// transaction que la réponse.
    pub async fn discipline_repondre_contestation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contestation_id: Uuid,
        issue: IssueContestation,
        reponse: &str,
    ) -> Result<Contestation, EntDbError> {
        self.d2_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineGerer)
            .await?;
        let reponse = regles::texte(reponse, bornes::CONTESTATION).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = self
            .d2_lire_contestation(&mut tx, etab, contestation_id)
            .await?;
        if c.repondu_le.is_some() {
            return Err(refus(Refus::TransitionInterdite));
        }
        match issue {
            IssueContestation::Maintenue => {}
            IssueContestation::Annulee | IssueContestation::Levee => {
                let p = lire_punition(&mut tx, etab, c.punition_id).await?;
                let motif: String = reponse.chars().take(bornes::MOTIF_ETAT).collect();
                self.d2_annuler_ou_lever_tx(
                    &mut tx,
                    etab,
                    acteur,
                    &p,
                    issue == IssueContestation::Levee,
                    &motif,
                )
                .await?;
            }
        }
        let r = sqlx::query(
            "UPDATE ent_dis_punition_contestation SET issue = $3, reponse = $4, repondu_par = $5, repondu_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND repondu_le IS NULL",
        )
        .bind(etab)
        .bind(contestation_id)
        .bind(issue.code())
        .bind(&reponse)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Deux réponses en même temps : la seconde est refusée, avec ce qu'elle avait changé à la punition.
        if r.rows_affected() == 0 {
            return Err(refus(Refus::TransitionInterdite));
        }
        journaliser(
            &mut tx,
            etab,
            "contestation",
            contestation_id,
            "contestation_repondue",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::CONTESTATION_REPONDUE,
            c.punition_id,
            Some(c.eleve_id),
            json!({ "contestation_id": contestation_id, "issue": issue.code(), "famille": true }),
            acteur,
        )
        .await?;
        let c = self
            .d2_lire_contestation(&mut tx, etab, contestation_id)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Contestation lue par la famille qui l'a formée (réponse comprise).
    pub async fn discipline_contestation_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contestation_id: Uuid,
    ) -> Result<Contestation, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let formee_par: Option<Uuid> = sqlx::query_scalar(
            "SELECT formee_par FROM ent_dis_punition_contestation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contestation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if formee_par != Some(acteur) {
            return Err(introuvable());
        }
        let c = self
            .d2_lire_contestation(&mut tx, etab, contestation_id)
            .await?;
        tx.commit().await.map_err(db)?;
        // Contre-revue D1-D2 (M1) : le droit se vérifie à chaque lecture, comme pour toute vue famille (lien
        // communicant et `peut_voir_vs`) ; un parent sous interdiction de communication posée après la
        // contestation ne lit plus la réponse. Même réponse qu'une contestation inexistante (pas d'oracle).
        if !self
            .dossier_sections_for_actor(etab, acteur, role, c.eleve_id)
            .await?
            .vs
        {
            return Err(introuvable());
        }
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jours_ouvres_hors_feries() {
        // 11 novembre 2026 : mercredi férié.
        let ferie = NaiveDate::from_ymd_opt(2026, 11, 11).unwrap();
        assert!(!est_ouvre(ferie));
        assert!(est_ouvre(ferie + Duration::days(1)));
        assert!(
            !est_ouvre(NaiveDate::from_ymd_opt(2026, 11, 14).unwrap()),
            "samedi"
        );
        // Lundi 9 → mercredi 11 (férié) : seul le mardi compte.
        let lundi = NaiveDate::from_ymd_opt(2026, 11, 9).unwrap();
        assert!(!regles_d2::preavis_suffisant(lundi, ferie, est_ouvre));
    }

    #[test]
    fn refus_classes() {
        assert!(matches!(
            refus(Refus::SeanceComplete),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
        assert!(matches!(
            refus(Refus::PunitionInterdite),
            EntDbError::Refus(RefusMetier::Invalide, _)
        ));
        assert!(matches!(
            refus(Refus::PreavisInsuffisant),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
    }
}
