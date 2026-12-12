//! Socle 13, lot D8 « suivi éducatif et commission éducative » : dépôt de la brique `discipline`
//! (`13_DISCIPLINE.md` §10, §11, §13.1, §19.8 DIS-230 à DIS-237 ; migration 2270 ; DV-10 complet). Règles pures :
//! `ent_discipline::educatif`.
//!
//! Ce que porte ce module :
//! - **catalogue des mesures** éducatives de l'établissement (prévention, accompagnement, réparation ; DIS-103) ;
//! - **suivi éducatif** d'un élève (motif codé, objectifs, référent, échéance de bilan, équipe ; DIS-230), un seul
//!   ouvert à la fois ; **entrées** datées (entretien, observation, point d'étape, engagement) dont la **visibilité**
//!   dit qui les lit : `cpe` (l'auteur et les CPE ; la direction sur motif tracé), `equipe` (l'équipe du suivi),
//!   `famille` (rédigée pour elle, contrôlée ; DIS-231) ; **engagement** signé par l'élève et un représentant
//!   (DIS-232) ; **clôture** avec bilan (DIS-233) ; **pastille** pour un professeur de l'élève (en cours, référent),
//!   jamais le contenu ;
//! - **mesures éducatives** rattachées à leur origine (incident, procédure, cas de commission, suivi) du même élève,
//!   avec responsable, échéance de bilan, réalisation ou abandon (DIS-237) ;
//! - **commission éducative** : membres datés, cas proposés puis saisis par la direction (DIS-235), séances avec un
//!   **horaire par famille** (elles ne se croisent pas), invitation, examen un par un (présents, propositions,
//!   compte rendu, mesures), clôture (DIS-236) ; elle ne prononce **aucune sanction** (R-DS17). L'ancienne commission
//!   « vie scolaire » et sa requalification sont retirées (lot D14).
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; journal du socle et événements dans la transaction du
//! fait. Les droits sont ceux du catalogue D-017 (`discipline.suivi.gerer`, `discipline.commission.gerer`,
//! `discipline.parametrer`) ; l'équipe d'un suivi y écrit par son appartenance, sans droit propre.

use crate::discipline_d1::{annee_scolaire, journaliser, publier};
use crate::discipline_d3::controler_texte_famille;
use crate::discipline_d5::{aujourdhui, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::educatif::{self as re, bornes, GesteCas, GesteMesure, Lecteur};
use ent_discipline::evenements as ev;
use ent_discipline::regles::{self, Refus};
use ent_discipline::{
    EtatCasCommission, EtatMesure, EtatSeanceCommission, MotifCommission,
    MotifLectureConfidentielle, MotifSuivi, NatureEntreeSuivi, NatureMesure, Origine,
    OrigineMesure, QualiteCommission, SignataireEngagement, VisibiliteSuivi,
};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

/// Les refus propres au lot D8 : conflits d'état ; les autres suivent le classement de D5.
fn refus8(r: Refus) -> EntDbError {
    use Refus::*;
    match r {
        SuiviDejaOuvert | SuiviClos | EngagementDejaSigne | HorairesRapproches
        | CommissionIncomplete | CasEnAttente | DejaRequalifie | TypeMesureInactif => {
            EntDbError::Refus(RefusMetier::Conflit, r.message())
        }
        NonMembreSuivi => EntDbError::Refus(RefusMetier::Interdit, r.message()),
        _ => refus(r),
    }
}

fn texte(v: &str, max: usize) -> Result<String, EntDbError> {
    regles::texte(v, max).map_err(refus8)
}

fn texte_opt(v: Option<&str>, max: usize) -> Result<Option<String>, EntDbError> {
    regles::texte_facultatif(v, max).map_err(refus8)
}

/// Profils ouverts d'un compte dans l'établissement.
async fn roles_de(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar("SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'")
        .bind(etab)
        .bind(user)
        .fetch_all(conn)
        .await
        .map_err(db)
}

/// Un compte est-il un personnel de l'établissement ?
async fn exiger_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<(), EntDbError> {
    let roles = roles_de(conn, etab, user).await?;
    if roles
        .iter()
        .any(|r| Role::parse(r).is_some_and(|x| x.is_staff()))
    {
        Ok(())
    } else {
        Err(refus8(Refus::ReferentNonPersonnel))
    }
}

async fn exiger_eleve(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<(), EntDbError> {
    let ok: Option<i32> =
        sqlx::query_scalar("SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    ok.map(|_| ()).ok_or_else(introuvable)
}

// ---------------------------------------------------------------------------------------------------------------
// Vues et commandes
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MesureTypeVue {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub actif: bool,
    pub ordre: i16,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SuiviVue {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub motif: String,
    pub objectifs: String,
    pub referent_user_id: Uuid,
    pub referent_nom: Option<String>,
    pub bilan_prevu_le: NaiveDate,
    pub etat: String,
    pub clos_le: Option<DateTime<Utc>>,
    pub bilan: Option<String>,
    pub cree_le: DateTime<Utc>,
}

const SELECT_SUIVI: &str =
    "SELECT s.id, s.numero, s.eleve_id, s.motif, s.objectifs, s.referent_user_id, \
    u.display_name AS referent_nom, s.bilan_prevu_le, s.etat, s.clos_le, s.bilan, s.cree_le \
    FROM ent_dis_suivi s LEFT JOIN ent_user u ON u.id = s.referent_user_id";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MembreSuiviVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EntreeVue {
    pub id: Uuid,
    pub nature: String,
    pub tenue_le: NaiveDate,
    pub auteur_user_id: Uuid,
    pub visibilite: String,
    pub texte: String,
    pub presents: Option<String>,
    pub signe_eleve_le: Option<NaiveDate>,
    pub signe_representant_le: Option<NaiveDate>,
    pub retire_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

const COLONNES_ENTREE: &str =
    "id, nature, tenue_le, auteur_user_id, visibilite, texte, presents, signe_eleve_le, \
    signe_representant_le, retire_le, cree_le";

#[derive(Debug, Clone, Serialize)]
pub struct SuiviDetail {
    pub suivi: SuiviVue,
    pub equipe: Vec<MembreSuiviVue>,
    /// Entrées que le lecteur peut lire (les retirées en sont exclues).
    pub entrees: Vec<EntreeVue>,
    /// Nombre d'entrées qu'il ne lit pas (confidentielles) : il sait qu'elles existent, pas ce qu'elles disent.
    pub entrees_non_lues: usize,
    pub mesures: Vec<MesureVue>,
}

/// Pastille pour un professeur de l'élève (§13.1) : jamais le contenu du suivi.
#[derive(Debug, Clone, Serialize)]
pub struct PastilleSuivi {
    pub en_cours: bool,
    pub referent_nom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntreeFamille {
    pub nature: String,
    pub tenue_le: NaiveDate,
    pub texte: String,
    pub signe_eleve_le: Option<NaiveDate>,
    pub signe_representant_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviFamille {
    pub numero: String,
    pub motif: String,
    pub ouvert_le: DateTime<Utc>,
    pub en_cours: bool,
    pub referent_nom: Option<String>,
    pub entrees: Vec<EntreeFamille>,
}

#[derive(Debug, Clone)]
pub struct OuvrirSuivi {
    pub eleve_id: Uuid,
    pub motif: MotifSuivi,
    pub objectifs: String,
    pub referent_user_id: Uuid,
    pub bilan_prevu_le: NaiveDate,
    pub equipe: Vec<Uuid>,
}

#[derive(Debug, Clone)]
pub struct AjouterEntree {
    pub nature: NatureEntreeSuivi,
    pub tenue_le: NaiveDate,
    pub visibilite: VisibiliteSuivi,
    pub texte: String,
    pub presents: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MesureVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub nature: String,
    pub origine_type: String,
    pub origine_id: Uuid,
    pub precision_texte: Option<String>,
    pub responsable_user_id: Uuid,
    pub debut: NaiveDate,
    pub echeance_bilan: NaiveDate,
    pub etat: String,
    pub fin: Option<NaiveDate>,
    pub bilan: Option<String>,
}

const SELECT_MESURE: &str = "SELECT m.id, m.eleve_id, m.type_id, t.libelle AS type_libelle, t.nature, m.origine_type, \
    m.origine_id, m.precision_texte, m.responsable_user_id, m.debut, m.echeance_bilan, m.etat, m.fin, m.bilan \
    FROM ent_dis_mesure m JOIN ent_dis_mesure_type t ON t.etablissement_id = m.etablissement_id AND t.id = m.type_id";

#[derive(Debug, Clone)]
pub struct PrevoirMesure {
    pub eleve_id: Uuid,
    pub type_id: Uuid,
    pub origine: OrigineMesure,
    pub origine_id: Uuid,
    pub precision: Option<String>,
    pub responsable_user_id: Uuid,
    pub debut: NaiveDate,
    pub echeance_bilan: NaiveDate,
}

#[derive(Debug, Clone)]
pub enum GesteMesureCmd {
    Demarrer,
    Realiser { bilan: String },
    Abandonner { motif: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct EcheancesEducatives {
    /// Suivis ouverts dont le bilan est dû sous sept jours (ou dépassé).
    pub bilans_suivis: Vec<SuiviVue>,
    /// Mesures en cours ou prévues dont le bilan est dû sous sept jours (ou dépassé).
    pub bilans_mesures: Vec<MesureVue>,
    /// Cas proposés qui attendent la saisine de la direction.
    pub cas_a_saisir: Vec<CasVue>,
    /// Cas saisis qui attendent une séance.
    pub cas_a_inscrire: Vec<CasVue>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MembreCommissionVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub qualite: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SeanceCommissionVue {
    pub id: Uuid,
    pub numero: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub president_user_id: Uuid,
    pub etat: String,
    pub etat_motif: Option<String>,
    pub reprise: bool,
}

const COLONNES_SEANCE_CE: &str =
    "id, numero, debut, lieu, president_user_id, etat, etat_motif, reprise";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CasVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub motif: String,
    pub expose: String,
    pub propose_par: Uuid,
    pub etat: String,
    pub saisi_le: Option<DateTime<Utc>>,
    pub seance_id: Option<Uuid>,
    pub horaire: Option<DateTime<Utc>>,
    pub invitation_le: Option<DateTime<Utc>>,
    pub presents: Option<String>,
    pub propositions: Option<String>,
    pub compte_rendu: Option<String>,
    pub examine_le: Option<DateTime<Utc>>,
    pub etat_motif: Option<String>,
}

const COLONNES_CAS: &str =
    "id, eleve_id, motif, expose, propose_par, etat, saisi_le, seance_id, horaire, \
    invitation_le, presents, propositions, compte_rendu, examine_le, etat_motif";

#[derive(Debug, Clone, Serialize)]
pub struct SeanceCommissionDetail {
    pub seance: SeanceCommissionVue,
    pub cas: Vec<CasVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Inscription {
    pub cas: CasVue,
    /// Texte de l'invitation adressée à la famille (convocation simple ; envoi par le socle 8).
    pub invitation: String,
}

#[derive(Debug, Clone)]
pub struct MesureProposee {
    pub type_id: Uuid,
    pub responsable_user_id: Uuid,
    pub debut: NaiveDate,
    pub echeance_bilan: NaiveDate,
    pub precision: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExaminerCas {
    pub presents: Option<String>,
    pub propositions: Option<String>,
    pub compte_rendu: String,
    pub mesures: Vec<MesureProposee>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CasExamine {
    pub cas: CasVue,
    pub mesures: Vec<MesureVue>,
}

/// Prochain numéro lisible d'un suivi (`SUI`) ou d'un cas de commission (`CE`), sans trou, sous verrou de ligne. Compteur
/// distinct de `ent_dis_compteur` (voir la migration 2270).
async fn prochain_numero_educatif(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: i32,
    serie: &str,
) -> Result<String, EntDbError> {
    let n: i32 = sqlx::query_scalar(
        "INSERT INTO ent_dis_compteur_educatif (etablissement_id, annee, serie, dernier) VALUES ($1, $2, $3, 1)
         ON CONFLICT (etablissement_id, annee, serie)
         DO UPDATE SET dernier = ent_dis_compteur_educatif.dernier + 1, modifie_le = now()
         RETURNING dernier",
    )
    .bind(etab)
    .bind(annee as i16)
    .bind(serie)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(format!("{serie}-{annee}-{n:04}"))
}

// ---------------------------------------------------------------------------------------------------------------
// Lectures internes
// ---------------------------------------------------------------------------------------------------------------

async fn lire_suivi(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<SuiviVue, EntDbError> {
    if verrou {
        sqlx::query(
            "SELECT 1 FROM ent_dis_suivi WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    sqlx::query_as(&format!(
        "{SELECT_SUIVI} WHERE s.etablissement_id = $1 AND s.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn equipe_de(
    conn: &mut PgConnection,
    etab: Uuid,
    suivi: Uuid,
) -> Result<Vec<MembreSuiviVue>, EntDbError> {
    sqlx::query_as(
        "SELECT m.id, m.user_id, u.display_name AS nom, m.debut, m.fin FROM ent_dis_suivi_membre m
           LEFT JOIN ent_user u ON u.id = m.user_id
          WHERE m.etablissement_id = $1 AND m.suivi_id = $2 ORDER BY m.debut, m.id",
    )
    .bind(etab)
    .bind(suivi)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Le référent ou un membre actif de l'équipe.
async fn dans_equipe(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SuiviVue,
    user: Uuid,
) -> Result<bool, EntDbError> {
    if s.referent_user_id == user {
        return Ok(true);
    }
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_dis_suivi_membre WHERE etablissement_id = $1 AND suivi_id = $2 AND user_id = $3
            AND fin IS NULL",
    )
    .bind(etab)
    .bind(s.id)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

async fn mesures_de(
    conn: &mut PgConnection,
    etab: Uuid,
    filtre: &str,
    id: Uuid,
) -> Result<Vec<MesureVue>, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_MESURE} WHERE m.etablissement_id = $1 AND {filtre} = $2 ORDER BY m.debut, m.id"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn lire_mesure(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<MesureVue, EntDbError> {
    mesures_de(conn, etab, "m.id", id)
        .await?
        .into_iter()
        .next()
        .ok_or_else(introuvable)
}

async fn lire_cas(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<CasVue, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_CAS} FROM ent_dis_commission_cas WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn lire_seance_ce(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<SeanceCommissionVue, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_SEANCE_CE} FROM ent_dis_commission_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn cas_de_seance(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<Vec<CasVue>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_CAS} FROM ent_dis_commission_cas WHERE etablissement_id = $1 AND seance_id = $2
          ORDER BY horaire, id"
    ))
    .bind(etab)
    .bind(seance)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn etat_cas(c: &CasVue) -> EtatCasCommission {
    EtatCasCommission::parse(&c.etat).unwrap_or(EtatCasCommission::Retire)
}

fn etat_seance_ce(s: &SeanceCommissionVue) -> EtatSeanceCommission {
    EtatSeanceCommission::parse(&s.etat).unwrap_or(EtatSeanceCommission::Annulee)
}

async fn changer_cas(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    c: &CasVue,
    geste: GesteCas,
    motif: Option<&str>,
    acteur: Uuid,
) -> Result<EtatCasCommission, EntDbError> {
    let apres = re::transition_cas(etat_cas(c), geste).map_err(refus8)?;
    let (seance, horaire): (Option<Uuid>, Option<DateTime<Utc>>) = match apres {
        EtatCasCommission::Inscrit | EtatCasCommission::Examine => (c.seance_id, c.horaire),
        _ => (None, None),
    };
    sqlx::query(
        "UPDATE ent_dis_commission_cas SET etat = $3, etat_motif = coalesce($4, etat_motif), seance_id = $5, horaire = $6,
                invitation_le = CASE WHEN $5::uuid IS NULL THEN NULL ELSE invitation_le END, modifie_le = now()
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(c.id)
    .bind(apres.code())
    .bind(motif)
    .bind(seance)
    .bind(horaire)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    journaliser(
        tx,
        etab,
        "commission_cas",
        c.id,
        apres.code(),
        Some(acteur),
        Origine::Ecran,
        None,
    )
    .await?;
    Ok(apres)
}

/// L'origine d'une mesure concerne-t-elle bien cet élève ?
async fn origine_de_l_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    origine: OrigineMesure,
    id: Uuid,
) -> Result<(), EntDbError> {
    let sql = match origine {
        OrigineMesure::Incident => {
            "SELECT count(*) FROM ent_dis_implique WHERE etablissement_id = $1 AND incident_id = $2 AND eleve_id = $3"
        }
        OrigineMesure::Procedure => "SELECT count(*) FROM ent_dis_procedure WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3",
        OrigineMesure::Commission => {
            "SELECT count(*) FROM ent_dis_commission_cas WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3"
        }
        OrigineMesure::Suivi => "SELECT count(*) FROM ent_dis_suivi WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3",
    };
    let n: i64 = sqlx::query_scalar(sql)
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    if n > 0 {
        Ok(())
    } else {
        Err(refus8(Refus::OrigineMesureInconnue))
    }
}

/// Insère une mesure contrôlée (type actif, responsable personnel, dates) ; rend sa vue.
async fn inserer_mesure(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    cmd: &PrevoirMesure,
    jour: NaiveDate,
    acteur: Uuid,
) -> Result<MesureVue, EntDbError> {
    let actif: Option<bool> = sqlx::query_scalar(
        "SELECT actif FROM ent_dis_mesure_type WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(cmd.type_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    if actif != Some(true) {
        return Err(refus8(Refus::TypeMesureInactif));
    }
    exiger_personnel(tx, etab, cmd.responsable_user_id).await?;
    origine_de_l_eleve(tx, etab, cmd.eleve_id, cmd.origine, cmd.origine_id).await?;
    if cmd.debut < jour - Duration::days(bornes::ENTREE_RETRO_JOURS)
        || cmd.echeance_bilan < cmd.debut
        || cmd.echeance_bilan > cmd.debut + Duration::days(bornes::BILAN_MAX_JOURS)
    {
        return Err(refus8(Refus::BilanHorsDelai));
    }
    let precision = texte_opt(cmd.precision.as_deref(), bornes::MOTIF)?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_dis_mesure (id, etablissement_id, eleve_id, type_id, origine_type, origine_id, precision_texte,
                                     responsable_user_id, debut, echeance_bilan, cree_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(etab)
    .bind(cmd.eleve_id)
    .bind(cmd.type_id)
    .bind(cmd.origine.code())
    .bind(cmd.origine_id)
    .bind(precision.as_deref())
    .bind(cmd.responsable_user_id)
    .bind(cmd.debut)
    .bind(cmd.echeance_bilan)
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    journaliser(
        tx,
        etab,
        "mesure",
        id,
        "mesure_prevue",
        Some(acteur),
        Origine::Ecran,
        Some(cmd.origine.code()),
    )
    .await?;
    publier(
        tx,
        etab,
        ev::MESURE_PREVUE,
        id,
        Some(cmd.eleve_id),
        json!({ "mesure_id": id, "origine": cmd.origine.code(), "famille": false }),
        acteur,
    )
    .await?;
    lire_mesure(tx, etab, id).await
}

// ---------------------------------------------------------------------------------------------------------------
// Services
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    async fn d8_a(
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

    async fn d8_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self.d8_a(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// Gérer le suivi, ou en faire partie (référent, membre actif).
    async fn d8_suivi_acces(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        conn: &mut PgConnection,
        s: &SuiviVue,
    ) -> Result<bool, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        if self
            .d8_a(etab, acteur, role, Action::DisciplineSuiviGerer)
            .await?
        {
            return Ok(true);
        }
        if dans_equipe(conn, etab, s, acteur).await? {
            return Ok(false);
        }
        Err(interdit())
    }

    // ── Catalogue des mesures (DIS-103) ─────────────────────────────────────────────────────────────────────

    pub async fn discipline_creer_mesure_type_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: NatureMesure,
        libelle: &str,
        ordre: i16,
    ) -> Result<MesureTypeVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        let libelle = texte(libelle, bornes::LIBELLE)?;
        if !(0..=999).contains(&ordre) {
            return Err(invalide("ordre entre 0 et 999"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let doublon: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_mesure_type WHERE etablissement_id = $1 AND lower(btrim(libelle)) = lower($2)",
        )
        .bind(etab)
        .bind(&libelle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if doublon > 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "ce type de mesure existe déjà",
            ));
        }
        let id = Uuid::new_v4();
        let v: MesureTypeVue = sqlx::query_as(
            "INSERT INTO ent_dis_mesure_type (id, etablissement_id, nature, libelle, ordre, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, nature, libelle, actif, ordre",
        )
        .bind(id)
        .bind(etab)
        .bind(nature.code())
        .bind(&libelle)
        .bind(ordre)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "mesure_type",
            id,
            "cree",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_activer_mesure_type_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        actif: bool,
    ) -> Result<MesureTypeVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: MesureTypeVue = sqlx::query_as(
            "UPDATE ent_dis_mesure_type SET actif = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2
             RETURNING id, nature, libelle, actif, ordre",
        )
        .bind(etab)
        .bind(id)
        .bind(actif)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        journaliser(
            &mut tx,
            etab,
            "mesure_type",
            id,
            if actif { "active" } else { "desactive" },
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_mesure_types_for_actor(
        &self,
        etab: Uuid,
        _acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MesureTypeVue>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, nature, libelle, actif, ordre FROM ent_dis_mesure_type WHERE etablissement_id = $1
              ORDER BY actif DESC, ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Suivi éducatif (DIS-230 à DIS-233) ──────────────────────────────────────────────────────────────────

    /// Ouvre un suivi éducatif : un seul ouvert par élève ; référent et équipe parmi les personnels.
    pub async fn discipline_ouvrir_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: OuvrirSuivi,
    ) -> Result<SuiviDetail, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineSuiviGerer)
            .await?;
        let objectifs = texte(&cmd.objectifs, bornes::OBJECTIFS)?;
        if cmd.equipe.len() > 12 {
            return Err(invalide("douze membres au plus dans l'équipe d'un suivi"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve(&mut tx, etab, cmd.eleve_id).await?;
        let jour = aujourdhui(&mut tx, etab).await?;
        re::bilan_prevu(jour, cmd.bilan_prevu_le).map_err(refus8)?;
        exiger_personnel(&mut tx, etab, cmd.referent_user_id).await?;
        for u in &cmd.equipe {
            exiger_personnel(&mut tx, etab, *u).await?;
        }
        let ouvert: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_suivi WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'ouvert'",
        )
        .bind(etab)
        .bind(cmd.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvert > 0 {
            return Err(refus8(Refus::SuiviDejaOuvert));
        }
        let numero = prochain_numero_educatif(&mut tx, etab, annee_scolaire(jour), "SUI").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_suivi (id, etablissement_id, numero, eleve_id, motif, objectifs, referent_user_id,
                                        bilan_prevu_le, ouvert_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(cmd.eleve_id)
        .bind(cmd.motif.code())
        .bind(&objectifs)
        .bind(cmd.referent_user_id)
        .bind(cmd.bilan_prevu_le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut vus = vec![cmd.referent_user_id];
        for u in cmd.equipe.iter().filter(|u| **u != cmd.referent_user_id) {
            if vus.contains(u) {
                continue;
            }
            vus.push(*u);
            sqlx::query(
                "INSERT INTO ent_dis_suivi_membre (id, etablissement_id, suivi_id, user_id, ajoute_par)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(u)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            "suivi",
            id,
            "suivi_ouvert",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.motif.code()),
        )
        .await?;
        publier(&mut tx, etab, ev::SUIVI_OUVERT, id, Some(cmd.eleve_id),
                json!({ "suivi_id": id, "motif": cmd.motif.code(), "referent_id": cmd.referent_user_id, "famille": false }),
                acteur).await?;
        let suivi = lire_suivi(&mut tx, etab, id, false).await?;
        let equipe = equipe_de(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(SuiviDetail {
            suivi,
            equipe,
            entrees: Vec::new(),
            entrees_non_lues: 0,
            mesures: Vec::new(),
        })
    }

    /// Ajoute un personnel à l'équipe d'un suivi ouvert (gestionnaire ou référent).
    pub async fn discipline_suivi_ajouter_membre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<MembreSuiviVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_suivi(&mut tx, etab, suivi_id, true).await?;
        let gere = self.d8_suivi_acces(etab, acteur, role, &mut tx, &s).await?;
        if !gere && s.referent_user_id != acteur {
            return Err(interdit());
        }
        if s.etat != "ouvert" {
            return Err(refus8(Refus::SuiviClos));
        }
        exiger_personnel(&mut tx, etab, user_id).await?;
        if dans_equipe(&mut tx, etab, &s, user_id).await? {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "cette personne fait déjà partie de l'équipe",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_suivi_membre (id, etablissement_id, suivi_id, user_id, ajoute_par) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(user_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "suivi_membre",
            id,
            "ajoute",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let v = equipe_de(&mut tx, etab, s.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retire un membre de l'équipe (son accès cesse ; ses entrées restent).
    pub async fn discipline_suivi_retirer_membre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<MembreSuiviVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_suivi(&mut tx, etab, suivi_id, true).await?;
        let gere = self.d8_suivi_acces(etab, acteur, role, &mut tx, &s).await?;
        if !gere && s.referent_user_id != acteur {
            return Err(interdit());
        }
        let r = sqlx::query(
            "UPDATE ent_dis_suivi_membre SET fin = now(), retire_par = $4
              WHERE etablissement_id = $1 AND suivi_id = $2 AND user_id = $3 AND fin IS NULL",
        )
        .bind(etab)
        .bind(s.id)
        .bind(user_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            "suivi",
            s.id,
            "membre_retire",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let v = equipe_de(&mut tx, etab, s.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ajoute une entrée (entretien, observation, point d'étape, engagement) avec sa visibilité ; une entrée « famille »
    /// est contrôlée comme tout texte destiné à la famille (aucun nom d'un autre élève). Le bilan se pose à la clôture.
    pub async fn discipline_suivi_ajouter_entree_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi_id: Uuid,
        cmd: AjouterEntree,
    ) -> Result<EntreeVue, EntDbError> {
        if cmd.nature == NatureEntreeSuivi::Bilan {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "le bilan se pose à la clôture du suivi",
            ));
        }
        if cmd.nature == NatureEntreeSuivi::Engagement && cmd.visibilite != VisibiliteSuivi::Famille
        {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "un engagement se signe avec la famille : visibilité « famille »",
            ));
        }
        let corps = texte(&cmd.texte, bornes::TEXTE_ENTREE)?;
        let presents = texte_opt(cmd.presents.as_deref(), bornes::PRESENTS)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_suivi(&mut tx, etab, suivi_id, true).await?;
        self.d8_suivi_acces(etab, acteur, role, &mut tx, &s).await?;
        if s.etat != "ouvert" {
            return Err(refus8(Refus::SuiviClos));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        re::date_entree(jour, cmd.tenue_le).map_err(refus8)?;
        // Le texte « CPE » est celui de la vie scolaire : un autre profil écrit pour l'équipe ou la famille.
        if cmd.visibilite == VisibiliteSuivi::Cpe && !matches!(Role::parse(role), Some(Role::Cpe)) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "la visibilité « CPE » est réservée aux CPE",
            ));
        }
        let corps = if cmd.nature == NatureEntreeSuivi::Engagement {
            re::texte_engagement(&s.numero, &corps)
        } else {
            corps
        };
        if cmd.visibilite == VisibiliteSuivi::Famille {
            controler_texte_famille(&mut tx, etab, s.eleve_id, &[], &corps).await?;
            if let Some(p) = &presents {
                controler_texte_famille(&mut tx, etab, s.eleve_id, &[], p).await?;
            }
        }
        let id = Uuid::new_v4();
        let v: EntreeVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_suivi_entree (id, etablissement_id, suivi_id, nature, tenue_le, auteur_user_id,
                                               visibilite, texte, presents)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {COLONNES_ENTREE}"
        ))
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(cmd.nature.code())
        .bind(cmd.tenue_le)
        .bind(acteur)
        .bind(cmd.visibilite.code())
        .bind(&corps)
        .bind(presents.as_deref())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "suivi_entree",
            id,
            "entree_ajoutee",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.nature.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SUIVI_ENTREE,
            s.id,
            Some(s.eleve_id),
            json!({ "suivi_id": s.id, "entree_id": id, "nature": cmd.nature.code(),
                        "famille": cmd.visibilite == VisibiliteSuivi::Famille }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retire une entrée (motif) : son auteur, ou qui gère les suivis. Elle reste, illisible pour tous.
    pub async fn discipline_suivi_retirer_entree_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        entree_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let motif = texte(motif, bornes::MOTIF)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (suivi_id, auteur, retire): (Uuid, Uuid, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT suivi_id, auteur_user_id, retire_le FROM ent_dis_suivi_entree WHERE etablissement_id = $1 AND id = $2
                FOR UPDATE",
        )
        .bind(etab)
        .bind(entree_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let s = lire_suivi(&mut tx, etab, suivi_id, true).await?;
        let gere = self.d8_suivi_acces(etab, acteur, role, &mut tx, &s).await?;
        if !gere && auteur != acteur {
            return Err(interdit());
        }
        if retire.is_some() {
            return Err(refus8(Refus::TransitionInterdite));
        }
        sqlx::query(
            "UPDATE ent_dis_suivi_entree SET retire_le = now(), retrait_motif = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(entree_id)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "suivi_entree",
            entree_id,
            "entree_retiree",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Signature d'un engagement par l'élève ou un représentant légal (DIS-232), datée, une fois chacune.
    pub async fn discipline_signer_engagement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        entree_id: Uuid,
        signataire: SignataireEngagement,
        le: NaiveDate,
    ) -> Result<EntreeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (suivi_id,): (Uuid,) =
            sqlx::query_as("SELECT suivi_id FROM ent_dis_suivi_entree WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(entree_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        let s = lire_suivi(&mut tx, etab, suivi_id, true).await?;
        self.d8_suivi_acces(etab, acteur, role, &mut tx, &s).await?;
        let e: EntreeVue = sqlx::query_as(&format!(
            "SELECT {COLONNES_ENTREE} FROM ent_dis_suivi_entree WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(entree_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if e.nature != NatureEntreeSuivi::Engagement.code() || e.retire_le.is_some() {
            return Err(refus8(Refus::PasUnEngagement));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        if le > jour || le < e.tenue_le {
            return Err(refus8(Refus::DateFuture));
        }
        let deja = match signataire {
            SignataireEngagement::Eleve => e.signe_eleve_le.is_some(),
            SignataireEngagement::Representant => e.signe_representant_le.is_some(),
        };
        if deja {
            return Err(refus8(Refus::EngagementDejaSigne));
        }
        let col = match signataire {
            SignataireEngagement::Eleve => "signe_eleve_le",
            SignataireEngagement::Representant => "signe_representant_le",
        };
        let v: EntreeVue = sqlx::query_as(&format!(
            "UPDATE ent_dis_suivi_entree SET {col} = $3 WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES_ENTREE}"
        ))
        .bind(etab)
        .bind(entree_id)
        .bind(le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "suivi_entree",
            entree_id,
            "engagement_signe",
            Some(acteur),
            Origine::Ecran,
            Some(signataire.code()),
        )
        .await?;
        publier(&mut tx, etab, ev::ENGAGEMENT_SIGNE, s.id, Some(s.eleve_id),
                json!({ "suivi_id": s.id, "entree_id": entree_id, "signataire": signataire.code(), "famille": false }),
                acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Clôt un suivi avec son bilan (DIS-233) : le référent ou qui gère les suivis.
    pub async fn discipline_clore_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi_id: Uuid,
        bilan: &str,
    ) -> Result<SuiviVue, EntDbError> {
        let bilan = texte(bilan, bornes::BILAN)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_suivi(&mut tx, etab, suivi_id, true).await?;
        let gere = self.d8_suivi_acces(etab, acteur, role, &mut tx, &s).await?;
        if !gere && s.referent_user_id != acteur {
            return Err(interdit());
        }
        if s.etat != "ouvert" {
            return Err(refus8(Refus::SuiviClos));
        }
        sqlx::query(
            "UPDATE ent_dis_suivi SET etat = 'clos', clos_le = now(), clos_par = $3, bilan = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(acteur)
        .bind(&bilan)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_dis_suivi_membre SET fin = now(), retire_par = $3 WHERE etablissement_id = $1 AND suivi_id = $2 AND fin IS NULL")
            .bind(etab)
            .bind(s.id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "suivi",
            s.id,
            "suivi_clos",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SUIVI_CLOS,
            s.id,
            Some(s.eleve_id),
            json!({ "suivi_id": s.id, "famille": false }),
            acteur,
        )
        .await?;
        let v = lire_suivi(&mut tx, etab, s.id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Lit un suivi : chaque entrée selon sa visibilité et le lecteur ; la direction lit le texte « CPE » sur un motif
    /// tracé (journal et événement d'accès). L'équipe d'un suivi clos ne le lit plus (seule la gestion le peut).
    pub async fn discipline_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi_id: Uuid,
        motif_lecture: Option<MotifLectureConfidentielle>,
    ) -> Result<SuiviDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_suivi(&mut tx, etab, suivi_id, false).await?;
        let gere = self.d8_suivi_acces(etab, acteur, role, &mut tx, &s).await?;
        let r = Role::parse(role);
        // Contre-revue D8 (M3) : le texte confidentiel de la CPE ne se lit que par la **direction**, sur motif tracé
        // (§13.1, R-DS22) ; l'administrateur qui gère les suivis lit comme l'équipe.
        let direction = matches!(r, Some(Role::Direction));
        if motif_lecture.is_some() && !direction {
            return Err(interdit());
        }
        let toutes: Vec<EntreeVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_ENTREE} FROM ent_dis_suivi_entree WHERE etablissement_id = $1 AND suivi_id = $2
               AND retire_le IS NULL ORDER BY tenue_le, cree_le, id"
        ))
        .bind(etab)
        .bind(s.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lecteur_de = |e: &EntreeVue| {
            if e.auteur_user_id == acteur {
                Lecteur::Auteur
            } else if matches!(r, Some(Role::Cpe)) {
                Lecteur::Cpe
            } else if direction {
                Lecteur::Direction {
                    motif: motif_lecture.is_some(),
                }
            } else {
                Lecteur::Equipe
            }
        };
        let (mut entrees, mut non_lues, mut confidentielles_lues) = (Vec::new(), 0usize, 0usize);
        for e in toutes {
            let v = VisibiliteSuivi::parse(&e.visibilite).unwrap_or(VisibiliteSuivi::Cpe);
            let l = lecteur_de(&e);
            if re::peut_lire(v, l) {
                if v == VisibiliteSuivi::Cpe && matches!(l, Lecteur::Direction { .. }) {
                    confidentielles_lues += 1;
                }
                entrees.push(e);
            } else {
                non_lues += 1;
            }
        }
        if let (Some(m), true) = (motif_lecture, confidentielles_lues > 0) {
            journaliser(
                &mut tx,
                etab,
                "suivi",
                s.id,
                "lecture_confidentielle",
                Some(acteur),
                Origine::Ecran,
                Some(m.code()),
            )
            .await?;
        }
        let _ = gere;
        let equipe = equipe_de(&mut tx, etab, s.id).await?;
        let mesures = mesures_de(&mut tx, etab, "m.eleve_id", s.eleve_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(SuiviDetail {
            suivi: s,
            equipe,
            entrees,
            entrees_non_lues: non_lues,
            mesures,
        })
    }

    /// Suivis d'un élève (gestion) ou ceux dont on fait partie (équipe).
    pub async fn discipline_suivis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
    ) -> Result<Vec<SuiviVue>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let gere = self
            .d8_a(etab, acteur, role, Action::DisciplineSuiviGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Vec<SuiviVue> = sqlx::query_as(&format!(
            "{SELECT_SUIVI} WHERE s.etablissement_id = $1 AND ($2::uuid IS NULL OR s.eleve_id = $2)
               AND ($3 OR (s.etat = 'ouvert' AND (s.referent_user_id = $4 OR EXISTS (SELECT 1 FROM ent_dis_suivi_membre m
                    WHERE m.etablissement_id = s.etablissement_id AND m.suivi_id = s.id AND m.user_id = $4 AND m.fin IS NULL))))
             ORDER BY s.etat DESC, s.bilan_prevu_le LIMIT 500"
        ))
        .bind(etab)
        .bind(eleve_id)
        .bind(gere)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Pastille pour un personnel qui suit l'élève (professeur, §13.1) : en cours et référent, jamais le contenu.
    pub async fn discipline_suivi_pastille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<PastilleSuivi, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        self.exiger_action_eleve(etab, acteur, role, Action::DisciplineObserver, eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<Option<String>> = sqlx::query_scalar(
            "SELECT u.display_name FROM ent_dis_suivi s LEFT JOIN ent_user u ON u.id = s.referent_user_id
              WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.etat = 'ouvert'",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(PastilleSuivi {
            en_cours: r.is_some(),
            referent_nom: r.flatten(),
        })
    }

    /// Suivis de son enfant, pour un parent lié qui a la vie scolaire : seulement les entrées rédigées pour la famille
    /// et les engagements ; ni les objectifs internes, ni l'équipe, ni les entrées « CPE » ou « équipe ».
    pub async fn discipline_suivis_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<SuiviFamille>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(interdit());
        }
        if !self
            .dossier_sections_for_actor(etab, acteur, role, eleve_id)
            .await?
            .vs
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let suivis: Vec<SuiviVue> = sqlx::query_as(&format!(
            "{SELECT_SUIVI} WHERE s.etablissement_id = $1 AND s.eleve_id = $2 ORDER BY s.cree_le DESC"
        ))
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for s in suivis {
            let entrees: Vec<EntreeVue> = sqlx::query_as(&format!(
                "SELECT {COLONNES_ENTREE} FROM ent_dis_suivi_entree WHERE etablissement_id = $1 AND suivi_id = $2
                   AND visibilite = 'famille' AND retire_le IS NULL ORDER BY tenue_le, cree_le"
            ))
            .bind(etab)
            .bind(s.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(SuiviFamille {
                numero: s.numero,
                motif: MotifSuivi::parse(&s.motif)
                    .map(|m| m.libelle())
                    .unwrap_or("Suivi")
                    .to_string(),
                ouvert_le: s.cree_le,
                en_cours: s.etat == "ouvert",
                referent_nom: s.referent_nom,
                entrees: entrees
                    .into_iter()
                    .map(|e| EntreeFamille {
                        nature: NatureEntreeSuivi::parse(&e.nature)
                            .map(|n| n.libelle())
                            .unwrap_or("")
                            .to_string(),
                        tenue_le: e.tenue_le,
                        texte: e.texte,
                        signe_eleve_le: e.signe_eleve_le,
                        signe_representant_le: e.signe_representant_le,
                    })
                    .collect(),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── Mesures éducatives (§10, DIS-237) ───────────────────────────────────────────────────────────────────

    /// Prévoit une mesure éducative rattachée à son origine (du même élève).
    pub async fn discipline_prevoir_mesure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: PrevoirMesure,
    ) -> Result<MesureVue, EntDbError> {
        let action = if cmd.origine == OrigineMesure::Commission {
            Action::DisciplineCommissionGerer
        } else {
            Action::DisciplineSuiviGerer
        };
        self.d8_exiger(etab, acteur, role, action).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve(&mut tx, etab, cmd.eleve_id).await?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let v = inserer_mesure(&mut tx, etab, &cmd, jour, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Démarre, réalise (bilan) ou abandonne (motif) une mesure : son responsable, ou qui gère suivis ou commission.
    pub async fn discipline_mesure_geste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mesure_id: Uuid,
        geste: GesteMesureCmd,
    ) -> Result<MesureVue, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "SELECT 1 FROM ent_dis_mesure WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(mesure_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let m = lire_mesure(&mut tx, etab, mesure_id).await?;
        if m.responsable_user_id != acteur
            && !self
                .d8_a(etab, acteur, role, Action::DisciplineSuiviGerer)
                .await?
            && !self
                .d8_a(etab, acteur, role, Action::DisciplineCommissionGerer)
                .await?
        {
            return Err(interdit());
        }
        let etat = EtatMesure::parse(&m.etat).unwrap_or(EtatMesure::Abandonnee);
        let (g, bilan) = match &geste {
            GesteMesureCmd::Demarrer => (GesteMesure::Demarrer, None),
            GesteMesureCmd::Realiser { bilan } => (
                GesteMesure::Realiser,
                Some(texte(bilan, bornes::PROPOSITIONS)?),
            ),
            GesteMesureCmd::Abandonner { motif } => (
                GesteMesure::Abandonner,
                Some(texte(motif, bornes::PROPOSITIONS)?),
            ),
        };
        let apres = re::transition_mesure(etat, g).map_err(refus8)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let fin = bilan.as_ref().map(|_| jour.max(m.debut));
        sqlx::query(
            "UPDATE ent_dis_mesure SET etat = $3, fin = $4, bilan = $5, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(m.id)
        .bind(apres.code())
        .bind(fin)
        .bind(bilan.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "mesure",
            m.id,
            apres.code(),
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        if fin.is_some() {
            publier(
                &mut tx,
                etab,
                ev::MESURE_TERMINEE,
                m.id,
                Some(m.eleve_id),
                json!({ "mesure_id": m.id, "etat": apres.code(), "famille": false }),
                acteur,
            )
            .await?;
        }
        let v = lire_mesure(&mut tx, etab, m.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_mesures_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<MesureVue>, EntDbError> {
        if !self
            .d8_a(etab, acteur, role, Action::DisciplineSuiviGerer)
            .await?
            && !self
                .d8_a(etab, acteur, role, Action::DisciplineCommissionGerer)
                .await?
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve(&mut tx, etab, eleve_id).await?;
        let v = mesures_de(&mut tx, etab, "m.eleve_id", eleve_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Échéances éducatives : bilans de suivi et de mesure dus sous sept jours, cas de commission en attente.
    pub async fn discipline_echeances_educatives_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EcheancesEducatives, EntDbError> {
        let suivi = self
            .d8_a(etab, acteur, role, Action::DisciplineSuiviGerer)
            .await?;
        let commission = self
            .d8_a(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        if !suivi && !commission {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let horizon = aujourdhui(&mut tx, etab).await? + Duration::days(7);
        let bilans_suivis = if suivi {
            sqlx::query_as(&format!(
                "{SELECT_SUIVI} WHERE s.etablissement_id = $1 AND s.etat = 'ouvert' AND s.bilan_prevu_le <= $2
                 ORDER BY s.bilan_prevu_le"
            ))
            .bind(etab)
            .bind(horizon)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        let bilans_mesures = sqlx::query_as(&format!(
            "{SELECT_MESURE} WHERE m.etablissement_id = $1 AND m.etat IN ('prevue', 'en_cours') AND m.echeance_bilan <= $2
               AND ($3 OR m.origine_type = 'commission') ORDER BY m.echeance_bilan"
        ))
        .bind(etab)
        .bind(horizon)
        .bind(suivi)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let cas = |etat: &'static str| {
            format!("SELECT {COLONNES_CAS} FROM ent_dis_commission_cas WHERE etablissement_id = $1 AND etat = '{etat}' ORDER BY cree_le")
        };
        let (cas_a_saisir, cas_a_inscrire) = if commission {
            (
                sqlx::query_as(&cas("propose"))
                    .bind(etab)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?,
                sqlx::query_as(&cas("saisi"))
                    .bind(etab)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?,
            )
        } else {
            (Vec::new(), Vec::new())
        };
        tx.commit().await.map_err(db)?;
        Ok(EcheancesEducatives {
            bilans_suivis,
            bilans_mesures,
            cas_a_saisir,
            cas_a_inscrire,
        })
    }

    // ── Commission éducative (§11, DIS-235 à DIS-237) ───────────────────────────────────────────────────────

    /// Ajoute un membre à la commission : un parent au titre des parents, un personnel au titre des autres qualités.
    pub async fn discipline_ajouter_membre_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        user_id: Uuid,
        qualite: QualiteCommission,
        debut: Option<NaiveDate>,
    ) -> Result<MembreCommissionVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let debut = debut.unwrap_or(jour);
        if debut < jour - Duration::days(bornes::ENTREE_RETRO_JOURS) {
            return Err(refus8(Refus::EntreeTropAncienne));
        }
        let roles = roles_de(&mut tx, etab, user_id).await?;
        let coherent = roles.iter().any(|r| match qualite {
            QualiteCommission::Parent => r == "parent",
            QualiteCommission::Autre => r != "eleve",
            _ => Role::parse(r).is_some_and(|x| x.is_staff()),
        });
        if !coherent {
            return Err(invalide("ce compte ne peut pas siéger à ce titre"));
        }
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_commission_membre WHERE etablissement_id = $1 AND user_id = $2 AND qualite = $3
                AND fin IS NULL",
        )
        .bind(etab)
        .bind(user_id)
        .bind(qualite.code())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja > 0 {
            return Err(refus(Refus::MembreEnDouble));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_commission_membre (id, etablissement_id, user_id, qualite, debut, ajoute_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(user_id)
        .bind(qualite.code())
        .bind(debut)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "commission_membre",
            id,
            "ajoute",
            Some(acteur),
            Origine::Ecran,
            Some(qualite.code()),
        )
        .await?;
        let v = self
            .membres_commission_tx(&mut tx, etab, None)
            .await?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    async fn membres_commission_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        le: Option<NaiveDate>,
    ) -> Result<Vec<MembreCommissionVue>, EntDbError> {
        sqlx::query_as(
            "SELECT m.id, m.user_id, u.display_name AS nom, m.qualite, m.debut, m.fin FROM ent_dis_commission_membre m
               LEFT JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND ($2::date IS NULL OR (m.debut <= $2 AND (m.fin IS NULL OR m.fin >= $2)))
              ORDER BY m.qualite, m.debut, m.id",
        )
        .bind(etab)
        .bind(le)
        .fetch_all(conn)
        .await
        .map_err(db)
    }

    pub async fn discipline_terminer_membre_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre_id: Uuid,
        fin: NaiveDate,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let motif = texte(motif, 300)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_dis_commission_membre SET fin = $3, fin_motif = $4
              WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL AND debut <= $3",
        )
        .bind(etab)
        .bind(membre_id)
        .bind(fin)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus8(Refus::TransitionInterdite));
        }
        journaliser(
            &mut tx,
            etab,
            "commission_membre",
            membre_id,
            "termine",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    pub async fn discipline_membres_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        le: Option<NaiveDate>,
    ) -> Result<Vec<MembreCommissionVue>, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = self.membres_commission_tx(&mut tx, etab, le).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Propose un cas à la commission (CPE, direction ; un professeur passe par la CPE) : motif et exposé internes.
    pub async fn discipline_proposer_cas_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        motif: MotifCommission,
        expose: &str,
    ) -> Result<CasVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let expose = texte(expose, bornes::PROPOSITIONS)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve(&mut tx, etab, eleve_id).await?;
        let en_cours: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_commission_cas WHERE etablissement_id = $1 AND eleve_id = $2
                AND etat IN ('propose', 'saisi', 'inscrit')",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_cours > 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "un cas de commission est déjà en cours pour cet élève",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_commission_cas (id, etablissement_id, eleve_id, motif, expose, propose_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(motif.code())
        .bind(&expose)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "commission_cas",
            id,
            "propose",
            Some(acteur),
            Origine::Ecran,
            Some(motif.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::COMMISSION_PROPOSEE,
            id,
            Some(eleve_id),
            json!({ "cas_id": id, "motif": motif.code(), "famille": false }),
            acteur,
        )
        .await?;
        let v = lire_cas(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Saisine de la commission par la direction (DIS-235), ou refus motivé de la proposition.
    pub async fn discipline_saisir_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cas_id: Uuid,
        accepter: bool,
        motif: Option<&str>,
    ) -> Result<CasVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let motif = if accepter {
            texte_opt(motif, bornes::MOTIF)?
        } else {
            Some(texte(motif.unwrap_or(""), bornes::MOTIF)?)
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_cas(&mut tx, etab, cas_id).await?;
        let apres = re::transition_cas(
            etat_cas(&c),
            if accepter {
                GesteCas::Saisir
            } else {
                GesteCas::Refuser
            },
        )
        .map_err(refus8)?;
        sqlx::query(
            "UPDATE ent_dis_commission_cas SET etat = $3, saisi_par = CASE WHEN $4 THEN $5::uuid END,
                    saisi_le = CASE WHEN $4 THEN now() END, etat_motif = $6, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.id)
        .bind(apres.code())
        .bind(accepter)
        .bind(acteur)
        .bind(motif.as_deref())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "commission_cas",
            c.id,
            apres.code(),
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        if accepter {
            publier(
                &mut tx,
                etab,
                ev::COMMISSION_SAISIE,
                c.id,
                Some(c.eleve_id),
                json!({ "cas_id": c.id, "motif": c.motif, "famille": false }),
                acteur,
            )
            .await?;
        }
        let v = lire_cas(&mut tx, etab, c.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retire un cas non examiné (motif).
    pub async fn discipline_retirer_cas_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cas_id: Uuid,
        motif: &str,
    ) -> Result<CasVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let motif = texte(motif, bornes::MOTIF)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_cas(&mut tx, etab, cas_id).await?;
        changer_cas(&mut tx, etab, &c, GesteCas::Retirer, Some(&motif), acteur).await?;
        let v = lire_cas(&mut tx, etab, c.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Planifie une séance : la commission en vigueur est complète (président, un personnel, un parent) ; le
    /// président de séance est un de ses membres « président ».
    pub async fn discipline_planifier_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        debut: DateTime<Utc>,
        lieu: &str,
        president_user_id: Uuid,
    ) -> Result<SeanceCommissionVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let lieu = texte(lieu, 200)?;
        re::date_seance(Utc::now(), debut).map_err(refus8)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = crate::discipline_d3::jour_local(&mut tx, etab, debut).await?;
        let membres = self
            .membres_commission_tx(&mut tx, etab, Some(jour))
            .await?;
        let qualites: Vec<QualiteCommission> = membres
            .iter()
            .filter_map(|m| QualiteCommission::parse(&m.qualite))
            .collect();
        if !re::commission_complete(&qualites) {
            return Err(refus8(Refus::CommissionIncomplete));
        }
        if !membres.iter().any(|m| {
            m.user_id == president_user_id && m.qualite == QualiteCommission::President.code()
        }) {
            return Err(refus(Refus::NonMembre));
        }
        let numero = prochain_numero_educatif(&mut tx, etab, annee_scolaire(jour), "CE").await?;
        let id = Uuid::new_v4();
        let v: SeanceCommissionVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_commission_seance (id, etablissement_id, numero, debut, lieu, president_user_id, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COLONNES_SEANCE_CE}"
        ))
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(debut)
        .bind(&lieu)
        .bind(president_user_id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "commission_seance",
            id,
            "planifiee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::COMMISSION_PLANIFIEE,
            id,
            None,
            json!({ "seance_id": id, "famille": false }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Inscrit un cas saisi à une séance planifiée, à son horaire (les familles ne se croisent pas) ; l'invitation de
    /// la famille part aussitôt (événement vers le socle 8) et son texte est rendu.
    pub async fn discipline_inscrire_cas_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cas_id: Uuid,
        horaire: DateTime<Utc>,
    ) -> Result<Inscription, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance_ce(&mut tx, etab, seance_id).await?;
        if etat_seance_ce(&s) != EtatSeanceCommission::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        let c = lire_cas(&mut tx, etab, cas_id).await?;
        let deja = cas_de_seance(&mut tx, etab, s.id).await?;
        if deja.len() >= bornes::CAS_PAR_SEANCE {
            return Err(invalide("douze cas au plus par séance"));
        }
        let autres: Vec<DateTime<Utc>> = deja.iter().filter_map(|x| x.horaire).collect();
        re::horaire_cas(s.debut, horaire, &autres).map_err(refus8)?;
        let apres = re::transition_cas(etat_cas(&c), GesteCas::Inscrire).map_err(refus8)?;
        sqlx::query(
            "UPDATE ent_dis_commission_cas SET etat = $3, seance_id = $4, horaire = $5, invitation_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.id)
        .bind(apres.code())
        .bind(s.id)
        .bind(horaire)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "commission_cas",
            c.id,
            "inscrit",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let horaire_local: String = sqlx::query_scalar(
            "SELECT to_char($2::timestamptz AT TIME ZONE coalesce((SELECT fuseau FROM ent_etablissement_parametre
                                                                  WHERE etablissement_id = $1), 'Europe/Paris'),
                            'DD/MM/YYYY \"à\" HH24\"h\"MI')",
        )
        .bind(etab)
        .bind(horaire)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let invitation = re::texte_invitation(&s.numero, &horaire_local, &s.lieu);
        publier(
            &mut tx,
            etab,
            ev::COMMISSION_INVITATION,
            c.id,
            Some(c.eleve_id),
            json!({ "cas_id": c.id, "seance_id": s.id, "horaire": horaire, "famille": true }),
            acteur,
        )
        .await?;
        let cas = lire_cas(&mut tx, etab, c.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(Inscription { cas, invitation })
    }

    /// Désinscrit un cas d'une séance planifiée : il revient « saisi », à inscrire ailleurs.
    pub async fn discipline_desinscrire_cas_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cas_id: Uuid,
    ) -> Result<CasVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_cas(&mut tx, etab, cas_id).await?;
        if let Some(sid) = c.seance_id {
            if etat_seance_ce(&lire_seance_ce(&mut tx, etab, sid).await?)
                != EtatSeanceCommission::Planifiee
            {
                return Err(refus(Refus::SeanceFigee));
            }
        }
        changer_cas(&mut tx, etab, &c, GesteCas::Desinscrire, None, acteur).await?;
        let v = lire_cas(&mut tx, etab, c.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Examine un cas en séance (pas avant son ouverture) : présents, propositions, compte rendu, mesures éducatives
    /// prévues (origine « commission »). Jamais une sanction.
    pub async fn discipline_examiner_cas_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cas_id: Uuid,
        cmd: ExaminerCas,
    ) -> Result<CasExamine, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let compte_rendu = texte(&cmd.compte_rendu, bornes::COMPTE_RENDU)?;
        let presents = texte_opt(cmd.presents.as_deref(), bornes::PRESENTS)?;
        let propositions = texte_opt(cmd.propositions.as_deref(), bornes::PROPOSITIONS)?;
        if cmd.mesures.len() > 6 {
            return Err(invalide("six mesures au plus par cas"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_cas(&mut tx, etab, cas_id).await?;
        let sid = c.seance_id.ok_or(refus8(Refus::TransitionInterdite))?;
        let s = lire_seance_ce(&mut tx, etab, sid).await?;
        if etat_seance_ce(&s) != EtatSeanceCommission::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        if Utc::now() < s.debut {
            return Err(refus(Refus::SeanceAVenir));
        }
        re::transition_cas(etat_cas(&c), GesteCas::Examiner).map_err(refus8)?;
        sqlx::query(
            "UPDATE ent_dis_commission_cas SET etat = 'examine', examine_le = now(), presents = $3, propositions = $4,
                    compte_rendu = $5, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.id)
        .bind(presents.as_deref())
        .bind(propositions.as_deref())
        .bind(&compte_rendu)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let mut mesures = Vec::new();
        for m in &cmd.mesures {
            mesures.push(
                inserer_mesure(
                    &mut tx,
                    etab,
                    &PrevoirMesure {
                        eleve_id: c.eleve_id,
                        type_id: m.type_id,
                        origine: OrigineMesure::Commission,
                        origine_id: c.id,
                        precision: m.precision.clone(),
                        responsable_user_id: m.responsable_user_id,
                        debut: m.debut,
                        echeance_bilan: m.echeance_bilan,
                    },
                    jour,
                    acteur,
                )
                .await?,
            );
        }
        journaliser(
            &mut tx,
            etab,
            "commission_cas",
            c.id,
            "examine",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(&mut tx, etab, ev::COMMISSION_CAS_EXAMINE, c.id, Some(c.eleve_id),
                json!({ "cas_id": c.id, "seance_id": s.id, "mesures": mesures.len(), "famille": false }), acteur).await?;
        let cas = lire_cas(&mut tx, etab, c.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(CasExamine { cas, mesures })
    }

    /// Clôt la séance : tous ses cas sont examinés (un cas non examiné se désinscrit d'abord).
    pub async fn discipline_clore_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceCommissionDetail, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance_ce(&mut tx, etab, seance_id).await?;
        if etat_seance_ce(&s) != EtatSeanceCommission::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        let cas = cas_de_seance(&mut tx, etab, s.id).await?;
        if cas.is_empty()
            || cas
                .iter()
                .any(|c| etat_cas(c) != EtatCasCommission::Examine)
        {
            return Err(refus8(Refus::CasEnAttente));
        }
        sqlx::query("UPDATE ent_dis_commission_seance SET etat = 'tenue', etat_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(s.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "commission_seance",
            s.id,
            "tenue",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::COMMISSION_TENUE,
            s.id,
            None,
            json!({ "seance_id": s.id, "cas": cas.len(), "famille": false }),
            acteur,
        )
        .await?;
        let seance = lire_seance_ce(&mut tx, etab, s.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(SeanceCommissionDetail { seance, cas })
    }

    /// Annule une séance planifiée (motif) : ses cas reviennent « saisis », à inscrire ailleurs.
    pub async fn discipline_annuler_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        motif: &str,
    ) -> Result<SeanceCommissionVue, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let motif = texte(motif, bornes::MOTIF)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance_ce(&mut tx, etab, seance_id).await?;
        if etat_seance_ce(&s) != EtatSeanceCommission::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        for c in cas_de_seance(&mut tx, etab, s.id).await? {
            if etat_cas(&c) == EtatCasCommission::Examine {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "un cas est déjà examiné : la séance se clôt",
                ));
            }
            changer_cas(&mut tx, etab, &c, GesteCas::Desinscrire, None, acteur).await?;
        }
        sqlx::query(
            "UPDATE ent_dis_commission_seance SET etat = 'annulee', etat_le = now(), etat_motif = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "commission_seance",
            s.id,
            "annulee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let v = lire_seance_ce(&mut tx, etab, s.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_seance_commission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceCommissionDetail, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seance = lire_seance_ce(&mut tx, etab, seance_id).await?;
        let cas = cas_de_seance(&mut tx, etab, seance.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(SeanceCommissionDetail { seance, cas })
    }

    pub async fn discipline_cas_commission_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<CasVue>, EntDbError> {
        self.d8_exiger(etab, acteur, role, Action::DisciplineCommissionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "SELECT {COLONNES_CAS} FROM ent_dis_commission_cas WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY cree_le"
        ))
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refus_classes() {
        assert!(matches!(
            refus8(Refus::SuiviDejaOuvert),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
        assert!(matches!(
            refus8(Refus::NonMembreSuivi),
            EntDbError::Refus(RefusMetier::Interdit, _)
        ));
        assert!(matches!(
            refus8(Refus::BilanHorsDelai),
            EntDbError::Refus(RefusMetier::Invalide, _)
        ));
    }
}
