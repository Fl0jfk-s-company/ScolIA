//! Socle 13, lot D9 « harcèlement » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §14, §17.4, §19.9, §32 ;
//! migration 2271). Règles pures : `ent_discipline::harcelement`.
//!
//! Ce que porte ce module :
//! - **recueil** des signalements (R470-1, DIS-250, DIS-294) par tout compte de l'établissement, internat et voyages
//!   avec nuitées compris : accusé de réception neutre (3018), débit par compte (DIS-314), anonymat vis-à-vis des
//!   référents ; le signalant ne voit que « reçu », jamais la suite ;
//! - **situations** (DIS-251 à DIS-258) : personnes (cible, auteurs présumés, témoins ; deux rôles possibles, CD-57),
//!   **référents** désignés (jamais moins d'un), étapes préréglées du protocole pHARe, **faits établis** (DIS-306)
//!   qui ouvrent la tâche « engager contre chaque auteur » (R-DS36), liens vers les incidents et procédures (DIS-257),
//!   **mesures de protection** de l'élève cible (DIS-308 ; R-DS38 : accord exigé pour une mesure qui le contraint),
//!   **transmissions** tracées (information préoccupante, procureur ; jamais envoyées par ScolIA), information de la
//!   famille de l'élève cible (DIS-255 ; CD-54 : non-information motivée par la direction), clôture avec point de suivi ;
//! - **éloignements** entre deux élèves (DIS-254, DIS-305) : publiés **sans motif** ; consigne aux professeurs (« ne
//!   pas placer A et B ensemble ») ; portées numériques appliquées par la messagerie (R-DS39, `msg_m2.rs`) ;
//! - **autres situations** d'un auteur pour ses référents (DIS-315) ; vue de la famille de l'élève cible.
//!
//! **Cloisonnement** (R-DS23) : une situation se lit par ses référents et par qui gère les situations
//! (`discipline.harcelement.gerer`, la direction par défaut) ; une situation **sensible** (violence sexiste ou
//! sexuelle, CD-58) par ses référents et le profil direction seulement. Chaque lecture du détail est journalisée.
//! Tout accès passe par `TenantTx` ; journal du socle et événements dans la transaction du fait.

use crate::discipline_d0::exiger_profil_direction;
use crate::discipline_d1::{annee_scolaire, journaliser, publier};
use crate::discipline_d5::{aujourdhui, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::evenements as ev;
use ent_discipline::harcelement::{self as rh, bornes};
use ent_discipline::regles::{self, Refus};
use ent_discipline::{
    CadreSignalement, DestinataireTransmission, EtapeSituation, EtatSituation, IssueSituation,
    LienSituation, NatureSituation, Origine, PorteeEloignement, RoleSituation, SourceSignalement,
    TypeProtection,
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

/// Les refus propres au lot D9 : conflits d'état ; les autres suivent le classement de D5.
fn refus9(r: Refus) -> EntDbError {
    use Refus::*;
    match r {
        SignalementsTropNombreux => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        SignalementDejaTraite
        | SituationClose
        | PersonneDejaDesignee
        | EloignementDejaPose
        | FaitsDejaEtablis
        | EngagementsDus
        | ReferentRequis => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        NonReferent => EntDbError::Refus(RefusMetier::Interdit, r.message()),
        _ => refus(r),
    }
}

fn texte(v: &str, max: usize) -> Result<String, EntDbError> {
    regles::texte(v, max).map_err(refus9)
}

fn texte_opt(v: Option<&str>, max: usize) -> Result<Option<String>, EntDbError> {
    regles::texte_facultatif(v, max).map_err(refus9)
}

fn staff(role: &str) -> bool {
    Role::parse(role).is_some_and(|r| r.is_staff())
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

/// Un compte est-il un personnel de l'établissement ?
async fn exiger_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<(), EntDbError> {
    let roles: Vec<String> =
        sqlx::query_scalar("SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'")
            .bind(etab)
            .bind(user)
            .fetch_all(conn)
            .await
            .map_err(db)?;
    if roles
        .iter()
        .any(|r| Role::parse(r).is_some_and(|x| x.is_staff()))
    {
        Ok(())
    } else {
        Err(refus9(Refus::ReferentNonPersonnel))
    }
}

async fn numero(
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
// Vues et commandes
// ---------------------------------------------------------------------------------------------------------------

/// Signaler (DIS-250, DIS-294). `temoin` : le compte signale ce qu'il a vu, pour un autre élève.
#[derive(Debug, Clone)]
pub struct Signaler {
    pub nature: NatureSituation,
    pub cadre: CadreSignalement,
    pub recit: String,
    pub eleve_id: Option<Uuid>,
    pub anonyme: bool,
    pub temoin: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccuseSignalement {
    pub numero: String,
    pub recu_le: DateTime<Utc>,
    pub texte: String,
}

/// Ce que le signalant revoit de ses signalements : le numéro et « reçu », jamais la suite.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MonSignalement {
    pub numero: String,
    pub nature: String,
    pub recu_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SignalementVue {
    pub id: Uuid,
    pub numero: String,
    pub source: String,
    pub nature: String,
    pub cadre: String,
    pub recit: String,
    pub eleve_id: Option<Uuid>,
    pub anonyme: bool,
    /// Nom du signalant, absent quand il a choisi l'anonymat.
    pub signalant_nom: Option<String>,
    pub recu_le: DateTime<Utc>,
    pub etat: String,
    pub situation_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct OuvrirSituation {
    pub signalement_id: Option<Uuid>,
    pub source: SourceSignalement,
    pub nature: NatureSituation,
    pub protocole_phare: bool,
    pub referents: Vec<Uuid>,
    pub cibles: Vec<Uuid>,
    pub auteurs: Vec<Uuid>,
    pub temoins: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SituationVue {
    pub id: Uuid,
    pub numero: String,
    pub source: String,
    pub nature: String,
    pub protocole: String,
    pub sensible: bool,
    pub etat: String,
    pub faits_etablis_le: Option<NaiveDate>,
    pub famille_non_informee: bool,
    pub issue: Option<String>,
    pub close_le: Option<DateTime<Utc>>,
    pub bilan: Option<String>,
    pub point_suivi_le: Option<NaiveDate>,
    pub point_suivi_fait_le: Option<NaiveDate>,
    pub cree_le: DateTime<Utc>,
}

const COLONNES_SITUATION: &str = "id, numero, source, nature, protocole, sensible, etat, faits_etablis_le,
    famille_non_informee_motif IS NOT NULL AS famille_non_informee, issue, close_le, bilan, point_suivi_le,
    point_suivi_fait_le, cree_le";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PersonneSituationVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub prenom: String,
    pub nom: String,
    pub role: String,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ReferentVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EtapeVue {
    pub id: Uuid,
    pub etape: String,
    pub prevue_le: Option<NaiveDate>,
    pub faite_le: Option<NaiveDate>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ProtectionVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub type_mesure: String,
    pub precision_texte: Option<String>,
    pub responsable_user_id: Uuid,
    pub accord_recueilli_le: Option<NaiveDate>,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EloignementVue {
    pub id: Uuid,
    pub eleve_a_id: Uuid,
    pub eleve_b_id: Uuid,
    pub portee: String,
    pub origine_type: String,
    pub origine_id: Uuid,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub leve_le: Option<DateTime<Utc>>,
}

const COLONNES_ELOIGNEMENT: &str =
    "id, eleve_a_id, eleve_b_id, portee, origine_type, origine_id, debut, fin, leve_le";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LienVue {
    pub id: Uuid,
    pub nature: String,
    pub objet_id: Uuid,
    pub eleve_id: Uuid,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TransmissionVue {
    pub id: Uuid,
    pub destinataire: String,
    pub transmise_le: NaiveDate,
    pub reference: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SituationDetail {
    pub situation: SituationVue,
    /// Le récit du signalement d'origine, sans le nom du signalant s'il a choisi l'anonymat.
    pub signalement: Option<SignalementVue>,
    pub personnes: Vec<PersonneSituationVue>,
    pub referents: Vec<ReferentVue>,
    pub etapes: Vec<EtapeVue>,
    pub protections: Vec<ProtectionVue>,
    pub eloignements: Vec<EloignementVue>,
    pub liens: Vec<LienVue>,
    pub transmissions: Vec<TransmissionVue>,
    /// Auteurs contre qui une suite disciplinaire reste à engager (R-DS36).
    pub suites_dues: Vec<Uuid>,
}

#[derive(Debug, Clone)]
pub struct PoserEloignement {
    pub situation_id: Uuid,
    pub eleve_x: Uuid,
    pub eleve_y: Uuid,
    pub portee: PorteeEloignement,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct PoserProtection {
    pub situation_id: Uuid,
    pub eleve_id: Uuid,
    pub type_mesure: TypeProtection,
    pub precision: Option<String>,
    pub responsable_user_id: Uuid,
    pub accord_recueilli_le: Option<NaiveDate>,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

/// Consigne d'éloignement vue d'un adulte de l'élève : l'autre élève et la portée, jamais le motif (R-DS23).
#[derive(Debug, Clone, Serialize)]
pub struct Consigne {
    pub autre_eleve_id: Uuid,
    pub autre_eleve: String,
    pub portee: String,
    pub depuis: NaiveDate,
    pub jusqu_au: Option<NaiveDate>,
    pub texte: String,
}

/// Autre situation d'un auteur, pour ses référents (DIS-315) : pas de détail.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AutreSituation {
    pub numero: String,
    pub nature: String,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    pub faits_etablis: bool,
}

/// Ce que lit la famille de l'élève cible : la prise en charge et les mesures pour son enfant, rien d'autre.
#[derive(Debug, Clone, Serialize)]
pub struct SituationFamille {
    pub numero: String,
    pub prise_en_charge: bool,
    pub close: bool,
    pub mesures: Vec<MesureFamille>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesureFamille {
    pub libelle: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InformationFamille {
    pub texte: String,
    pub etape_id: Uuid,
}

// ---------------------------------------------------------------------------------------------------------------
// Lectures internes
// ---------------------------------------------------------------------------------------------------------------

async fn lire_situation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<SituationVue, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_SITUATION} FROM ent_dis_situation WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

fn etat_de(s: &SituationVue) -> EtatSituation {
    EtatSituation::parse(&s.etat).unwrap_or(EtatSituation::Signalee)
}

async fn est_referent(
    conn: &mut PgConnection,
    etab: Uuid,
    situation: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_dis_situation_referent WHERE etablissement_id = $1 AND situation_id = $2
            AND user_id = $3 AND fin IS NULL",
    )
    .bind(etab)
    .bind(situation)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

async fn personnes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    situation: Uuid,
) -> Result<Vec<PersonneSituationVue>, EntDbError> {
    sqlx::query_as(
        "SELECT p.id, p.eleve_id, e.prenom, e.nom, p.role, p.debut, p.fin FROM ent_dis_situation_personne p
           JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
          WHERE p.etablissement_id = $1 AND p.situation_id = $2 ORDER BY p.debut, p.id",
    )
    .bind(etab)
    .bind(situation)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Élèves qui tiennent ce rôle, actifs, dans la situation.
async fn eleves_au_role(
    conn: &mut PgConnection,
    etab: Uuid,
    situation: Uuid,
    role: RoleSituation,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT eleve_id FROM ent_dis_situation_personne WHERE etablissement_id = $1 AND situation_id = $2
            AND role = $3 AND fin IS NULL ORDER BY debut, id",
    )
    .bind(etab)
    .bind(situation)
    .bind(role.code())
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn suites_dues_de(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SituationVue,
) -> Result<Vec<Uuid>, EntDbError> {
    let auteurs = eleves_au_role(&mut *conn, etab, s.id, RoleSituation::AuteurPresume).await?;
    let avec: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT eleve_id FROM ent_dis_situation_lien WHERE etablissement_id = $1 AND situation_id = $2",
    )
    .bind(etab)
    .bind(s.id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rh::suites_dues(
        s.faits_etablis_le.is_some(),
        &auteurs,
        &avec,
    ))
}

async fn ajouter_personne(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    situation: Uuid,
    eleve: Uuid,
    role: RoleSituation,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    exiger_eleve(tx, etab, eleve).await?;
    let deja: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_dis_situation_personne WHERE etablissement_id = $1 AND situation_id = $2
            AND eleve_id = $3 AND role = $4 AND fin IS NULL",
    )
    .bind(etab)
    .bind(situation)
    .bind(eleve)
    .bind(role.code())
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    if deja > 0 {
        return Err(refus9(Refus::PersonneDejaDesignee));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_dis_situation_personne (id, etablissement_id, situation_id, eleve_id, role, ajoute_par)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(etab)
    .bind(situation)
    .bind(eleve)
    .bind(role.code())
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    journaliser(
        tx,
        etab,
        "situation_personne",
        id,
        "designe",
        Some(acteur),
        Origine::Ecran,
        Some(role.code()),
    )
    .await?;
    Ok(id)
}

async fn ajouter_referent(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    situation: Uuid,
    user: Uuid,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    exiger_personnel(tx, etab, user).await?;
    if est_referent(tx, etab, situation, user).await? {
        return Err(EntDbError::Refus(
            RefusMetier::Conflit,
            "ce personnel est déjà référent de la situation",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_dis_situation_referent (id, etablissement_id, situation_id, user_id, ajoute_par)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(etab)
    .bind(situation)
    .bind(user)
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    journaliser(
        tx,
        etab,
        "situation_referent",
        id,
        "designe",
        Some(acteur),
        Origine::Ecran,
        None,
    )
    .await?;
    Ok(id)
}

/// Fait une étape (la première non faite de ce type, ou une nouvelle) et avance l'état de la situation.
async fn faire_etape(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    s: &SituationVue,
    etape: EtapeSituation,
    jour: NaiveDate,
    note: Option<&str>,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    let existante: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_dis_situation_etape WHERE etablissement_id = $1 AND situation_id = $2 AND etape = $3
            AND faite_le IS NULL ORDER BY prevue_le NULLS LAST, cree_le LIMIT 1 FOR UPDATE",
    )
    .bind(etab)
    .bind(s.id)
    .bind(etape.code())
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    let id = match existante {
        Some(id) => {
            sqlx::query(
                "UPDATE ent_dis_situation_etape SET faite_le = $3, auteur_user_id = $4, note = $5, modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(jour)
            .bind(acteur)
            .bind(note)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
            id
        }
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_dis_situation_etape (id, etablissement_id, situation_id, etape, faite_le, auteur_user_id,
                                                      note, cree_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $6)",
            )
            .bind(id)
            .bind(etab)
            .bind(s.id)
            .bind(etape.code())
            .bind(jour)
            .bind(acteur)
            .bind(note)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
            id
        }
    };
    let apres = rh::etat_apres_etape(etat_de(s), etape);
    if apres != etat_de(s) {
        sqlx::query("UPDATE ent_dis_situation SET etat = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(s.id)
            .bind(apres.code())
            .execute(&mut **tx)
            .await
            .map_err(db)?;
    }
    journaliser(
        tx,
        etab,
        "situation_etape",
        id,
        "faite",
        Some(acteur),
        Origine::Ecran,
        Some(etape.code()),
    )
    .await?;
    publier(
        tx,
        etab,
        ev::SITUATION_ETAPE,
        s.id,
        None,
        json!({ "situation_id": s.id, "etape": etape.code() }),
        acteur,
    )
    .await?;
    Ok(id)
}

/// L'objet d'une suite concerne-t-il bien cet élève ?
async fn suite_de_l_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    nature: LienSituation,
    objet: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let sql = match nature {
        LienSituation::Incident => {
            // Contre-revue D9 (M2) : la suite due contre un auteur (R-DS36) est un incident où il est **auteur
            // présumé** (rôle en cours), jamais un incident où il n'est que témoin ou victime.
            "SELECT count(*) FROM ent_dis_implique WHERE etablissement_id = $1 AND incident_id = $2 AND eleve_id = $3
                AND role = 'auteur_presume' AND fin_le IS NULL"
        }
        LienSituation::Procedure => {
            "SELECT count(*) FROM ent_dis_procedure WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3"
        }
    };
    let n: i64 = sqlx::query_scalar(sql)
        .bind(etab)
        .bind(objet)
        .bind(eleve)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    if n > 0 {
        Ok(())
    } else {
        Err(refus9(Refus::OrigineMesureInconnue))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Services
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    async fn d9_gere(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<bool, EntDbError> {
        if !staff(role) {
            return Ok(false);
        }
        self.a_action_etablissement(etab, acteur, role, Action::DisciplineHarcelementGerer)
            .await
    }

    async fn d9_exiger_gestion(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self.d9_gere(etab, acteur, role).await? {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// Accès à une situation (R-DS23) : ses référents ; qui gère les situations ; pour une situation sensible, le
    /// profil direction seulement en plus des référents. Rend `true` pour qui gère.
    async fn d9_acces(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        conn: &mut PgConnection,
        s: &SituationVue,
    ) -> Result<bool, EntDbError> {
        if !staff(role) {
            return Err(interdit());
        }
        let gere = self.d9_gere(etab, acteur, role).await?;
        let direction = Role::parse(role) == Some(Role::Direction);
        if gere && (!s.sensible || direction) {
            return Ok(true);
        }
        if est_referent(conn, etab, s.id, acteur).await? {
            return Ok(false);
        }
        Err(refus9(Refus::NonReferent))
    }

    // ── Recueil (DIS-250, DIS-294, DIS-314) ─────────────────────────────────────────────────────────────────

    /// Tout compte de l'établissement signale ; l'accusé de réception ne dit rien de la suite.
    pub async fn discipline_signaler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: Signaler,
    ) -> Result<AccuseSignalement, EntDbError> {
        let r = Role::parse(role).ok_or_else(interdit)?;
        let recit = texte(&cmd.recit, bornes::RECIT)?;
        let source = if cmd.temoin {
            SourceSignalement::Temoin
        } else {
            match r {
                Role::Eleve => SourceSignalement::Eleve,
                Role::Parent => SourceSignalement::Famille,
                _ => SourceSignalement::Personnel,
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if membre == 0 {
            return Err(interdit());
        }
        if let Some(e) = cmd.eleve_id {
            exiger_eleve(&mut tx, etab, e).await?;
        }
        let maintenant: DateTime<Utc> = sqlx::query_scalar("SELECT now()")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let recents: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_signalement WHERE etablissement_id = $1 AND signale_par = $2 AND recu_le > $3",
        )
        .bind(etab)
        .bind(acteur)
        .bind(rh::depuis_debit(maintenant))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        rh::debit_signalement(recents).map_err(refus9)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let numero = numero(&mut tx, etab, annee_scolaire(jour), "SIG").await?;
        let id = Uuid::new_v4();
        let recu_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_dis_signalement (id, etablissement_id, numero, source, nature, cadre, recit, eleve_id,
                                              anonyme, signale_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING recu_le",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(source.code())
        .bind(cmd.nature.code())
        .bind(cmd.cadre.code())
        .bind(&recit)
        .bind(cmd.eleve_id)
        .bind(cmd.anonyme)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "signalement",
            id,
            "recu",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.cadre.code()),
        )
        .await?;
        // Sans nom ni récit : les référents sont avertis qu'un signalement attend (le matin pour l'internat, DIS-294).
        publier(
            &mut tx,
            etab,
            ev::SITUATION_SIGNALEE,
            id,
            None,
            json!({ "signalement_id": id, "cadre": cmd.cadre.code(), "nature": cmd.nature.code() }),
            acteur,
        )
        .await?;
        // DI24 : les référents sont prévenus tout de suite, sans nom ni récit ; jamais l'auteur du signalement.
        let mut referents = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::DisciplineHarcelementGerer)
            .await?;
        referents.retain(|u| *u != acteur);
        let avis = Avis {
            etablissement_id: etab,
            kind: "discipline.signalement_recu",
            titre: "Un signalement attend d'être examiné",
            corps: "Ouvrez les signalements dans ScolIA pour le prendre en charge.",
            eleve_id: None,
            objet_id: id,
            cle: format!("discipline:signalement:{id}"),
        };
        notifier_comptes(&mut tx, &avis, &referents).await?;
        tx.commit().await.map_err(db)?;
        Ok(AccuseSignalement {
            texte: rh::texte_accuse(&numero),
            numero,
            recu_le,
        })
    }

    /// Les signalements du compte : numéro, nature, date ; jamais la suite.
    pub async fn discipline_mes_signalements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        _role: &str,
    ) -> Result<Vec<MonSignalement>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT numero, nature, recu_le FROM ent_dis_signalement WHERE etablissement_id = $1 AND signale_par = $2
              ORDER BY recu_le DESC LIMIT 50",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// File des signalements reçus (qui gère les situations) ; les violences sexistes et sexuelles au profil direction.
    pub async fn discipline_signalements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tous: bool,
    ) -> Result<Vec<SignalementVue>, EntDbError> {
        self.d9_exiger_gestion(etab, acteur, role).await?;
        let direction = Role::parse(role) == Some(Role::Direction);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT s.id, s.numero, s.source, s.nature, s.cadre, s.recit, s.eleve_id, s.anonyme,
                    CASE WHEN s.anonyme THEN NULL ELSE u.display_name END AS signalant_nom, s.recu_le, s.etat,
                    s.situation_id
               FROM ent_dis_signalement s LEFT JOIN ent_user u ON u.id = s.signale_par
              WHERE s.etablissement_id = $1 AND ($2 OR s.etat = 'recu')
                AND ($3 OR s.nature <> 'violence_sexiste_sexuelle')
              ORDER BY s.recu_le",
        )
        .bind(etab)
        .bind(tous)
        .bind(direction)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "signalement",
            etab,
            "lecture_file",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Un signalement non fondé (DIS-314) : aucune sanction automatique contre son auteur.
    pub async fn discipline_signalement_non_fonde_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.d9_exiger_gestion(etab, acteur, role).await?;
        let motif = texte(motif, bornes::MOTIF)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Contre-revue D9 (M1) : un signalement sensible (CD-58), que la file ne montre qu'au profil direction, ne se
        // classe « non fondé » que par lui.
        let nature: Option<String> =
            sqlx::query_scalar("SELECT nature FROM ent_dis_signalement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let nature = nature.ok_or_else(introuvable)?;
        if NatureSituation::parse(&nature).is_none_or(|n| n.sensible()) {
            exiger_profil_direction(role)?;
        }
        let n = sqlx::query(
            "UPDATE ent_dis_signalement SET etat = 'non_fonde', traite_le = now(), traite_par = $3, traite_motif = $4
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'recu'",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus9(Refus::SignalementDejaTraite));
        }
        journaliser(
            &mut tx,
            etab,
            "signalement",
            id,
            "non_fonde",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ── Situations (DIS-251 à DIS-253) ──────────────────────────────────────────────────────────────────────

    pub async fn discipline_ouvrir_situation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: OuvrirSituation,
    ) -> Result<SituationDetail, EntDbError> {
        self.d9_exiger_gestion(etab, acteur, role).await?;
        if cmd.referents.is_empty() {
            return Err(refus9(Refus::ReferentRequis));
        }
        if cmd.referents.len() > bornes::REFERENTS {
            return Err(invalide("six référents au plus"));
        }
        if cmd.cibles.len() + cmd.auteurs.len() + cmd.temoins.len() > bornes::PERSONNES {
            return Err(invalide("trente personnes au plus dans une situation"));
        }
        if cmd.nature.sensible() {
            exiger_profil_direction(role)?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let mut source = cmd.source;
        // Contre-revue D9 (M1) : une situation ouverte depuis un signalement sensible (CD-58) reste sensible, quelle
        // que soit la nature saisie à l'ouverture ; seul le profil direction l'ouvre.
        let mut sensible = cmd.nature.sensible();
        if let Some(sig) = cmd.signalement_id {
            let (etat, src, nature_sig): (String, String, String) = sqlx::query_as(
                "SELECT etat, source, nature FROM ent_dis_signalement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(sig)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
            if etat != "recu" {
                return Err(refus9(Refus::SignalementDejaTraite));
            }
            source = SourceSignalement::parse(&src).unwrap_or(source);
            if NatureSituation::parse(&nature_sig).is_none_or(|n| n.sensible()) {
                exiger_profil_direction(role)?;
                sensible = true;
            }
        }
        let numero = numero(&mut tx, etab, annee_scolaire(jour), "SIT").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_situation (id, etablissement_id, numero, signalement_id, source, nature, protocole,
                                            sensible, ouverte_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(cmd.signalement_id)
        .bind(source.code())
        .bind(cmd.nature.code())
        .bind(if cmd.protocole_phare { "phare" } else { "etablissement" })
        .bind(sensible)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(sig) = cmd.signalement_id {
            sqlx::query(
                "UPDATE ent_dis_signalement SET etat = 'rattache', situation_id = $3, traite_le = now(), traite_par = $4
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(sig)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser(
                &mut tx,
                etab,
                "signalement",
                sig,
                "rattache",
                Some(acteur),
                Origine::Ecran,
                None,
            )
            .await?;
        }
        for u in &cmd.referents {
            ajouter_referent(&mut tx, etab, id, *u, acteur).await?;
        }
        for (liste, r) in [
            (&cmd.cibles, RoleSituation::Cible),
            (&cmd.auteurs, RoleSituation::AuteurPresume),
            (&cmd.temoins, RoleSituation::Temoin),
        ] {
            for e in liste {
                ajouter_personne(&mut tx, etab, id, *e, r, acteur).await?;
            }
        }
        for (etape, le) in rh::etapes_prereglees(jour) {
            sqlx::query(
                "INSERT INTO ent_dis_situation_etape (id, etablissement_id, situation_id, etape, prevue_le, cree_par)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(etape.code())
            .bind(le)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            "situation",
            id,
            "ouverte",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.nature.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SITUATION_OUVERTE,
            id,
            None,
            json!({ "situation_id": id }),
            acteur,
        )
        .await?;
        let d = self.detail_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    async fn detail_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<SituationDetail, EntDbError> {
        let situation = lire_situation(&mut *conn, etab, id, false).await?;
        let signalement: Option<SignalementVue> = sqlx::query_as(
            "SELECT s.id, s.numero, s.source, s.nature, s.cadre, s.recit, s.eleve_id, s.anonyme,
                    CASE WHEN s.anonyme THEN NULL ELSE u.display_name END AS signalant_nom, s.recu_le, s.etat,
                    s.situation_id
               FROM ent_dis_signalement s LEFT JOIN ent_user u ON u.id = s.signale_par
              WHERE s.etablissement_id = $1 AND s.situation_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let personnes = personnes_de(&mut *conn, etab, id).await?;
        let referents = sqlx::query_as(
            "SELECT r.id, r.user_id, u.display_name AS nom, r.debut, r.fin FROM ent_dis_situation_referent r
               LEFT JOIN ent_user u ON u.id = r.user_id
              WHERE r.etablissement_id = $1 AND r.situation_id = $2 ORDER BY r.debut, r.id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let etapes = sqlx::query_as(
            "SELECT id, etape, prevue_le, faite_le, note FROM ent_dis_situation_etape
              WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY coalesce(faite_le, prevue_le), cree_le",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let protections = sqlx::query_as(
            "SELECT id, eleve_id, type, precision_texte, responsable_user_id, accord_recueilli_le, debut, fin
               FROM ent_dis_situation_mesure WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY debut, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let eloignements = sqlx::query_as(&format!(
            "SELECT {COLONNES_ELOIGNEMENT} FROM ent_dis_eloignement WHERE etablissement_id = $1
                AND origine_type = 'situation' AND origine_id = $2 ORDER BY debut, id"
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let liens = sqlx::query_as(
            "SELECT id, nature, objet_id, eleve_id FROM ent_dis_situation_lien
              WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY cree_le",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let transmissions = sqlx::query_as(
            "SELECT id, destinataire, transmise_le, reference, note FROM ent_dis_situation_transmission
              WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY transmise_le, cree_le",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let suites_dues = suites_dues_de(&mut *conn, etab, &situation).await?;
        Ok(SituationDetail {
            situation,
            signalement,
            personnes,
            referents,
            etapes,
            protections,
            eloignements,
            liens,
            transmissions,
            suites_dues,
        })
    }

    /// Détail d'une situation pour ses référents et qui gère ; chaque lecture est journalisée (R-DS23).
    pub async fn discipline_situation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SituationDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, false).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        journaliser(
            &mut tx,
            etab,
            "situation",
            id,
            "lecture",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let d = self.detail_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Situations lisibles par le compte : toutes pour qui gère (les sensibles au profil direction), sinon celles dont
    /// il est référent.
    pub async fn discipline_situations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        closes: bool,
    ) -> Result<Vec<SituationVue>, EntDbError> {
        if !staff(role) {
            return Err(interdit());
        }
        let gere = self.d9_gere(etab, acteur, role).await?;
        let direction = Role::parse(role) == Some(Role::Direction);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "SELECT {COLONNES_SITUATION} FROM ent_dis_situation s
              WHERE s.etablissement_id = $1 AND ($2 OR s.etat <> 'close')
                AND (($3 AND (NOT s.sensible OR $4))
                     OR EXISTS (SELECT 1 FROM ent_dis_situation_referent r WHERE r.etablissement_id = s.etablissement_id
                                   AND r.situation_id = s.id AND r.user_id = $5 AND r.fin IS NULL))
              ORDER BY s.cree_le DESC"
        ))
        .bind(etab)
        .bind(closes)
        .bind(gere)
        .bind(direction)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_situation_designer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve_id: Uuid,
        r: RoleSituation,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        let p = ajouter_personne(&mut tx, etab, id, eleve_id, r, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Un rôle prend fin (personne mise hors de cause, désignation erronée) ; il ne s'efface pas.
    pub async fn discipline_situation_retirer_personne_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        personne_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let situation: Uuid = sqlx::query_scalar(
            "SELECT situation_id FROM ent_dis_situation_personne WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL",
        )
        .bind(etab)
        .bind(personne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let s = lire_situation(&mut tx, etab, situation, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        sqlx::query("UPDATE ent_dis_situation_personne SET fin = now(), retire_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(personne_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation_personne",
            personne_id,
            "retire",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Désigne un référent (qui gère les situations ; R-DS28 : un suppléant pour un référent absent, CD-59).
    pub async fn discipline_situation_ajouter_referent_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        user_id: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.d9_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        if s.sensible {
            exiger_profil_direction(role)?;
        }
        let r = ajouter_referent(&mut tx, etab, id, user_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Retire un référent : jamais le dernier (aucune situation orpheline).
    pub async fn discipline_situation_retirer_referent_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        user_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d9_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        let actifs: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_situation_referent WHERE etablissement_id = $1 AND situation_id = $2 AND fin IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actifs <= 1 && s.etat != "close" {
            return Err(refus9(Refus::ReferentRequis));
        }
        let rid: Uuid = sqlx::query_scalar(
            "UPDATE ent_dis_situation_referent SET fin = now(), retire_par = $4
              WHERE etablissement_id = $1 AND situation_id = $2 AND user_id = $3 AND fin IS NULL RETURNING id",
        )
        .bind(etab)
        .bind(id)
        .bind(user_id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        journaliser(
            &mut tx,
            etab,
            "situation_referent",
            rid,
            "retire",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Fait une étape du protocole (DIS-253).
    pub async fn discipline_situation_faire_etape_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        etape: EtapeSituation,
        note: Option<&str>,
    ) -> Result<SituationDetail, EntDbError> {
        if matches!(
            etape,
            EtapeSituation::Cloture
                | EtapeSituation::Transmission
                | EtapeSituation::InformationFamilleCible
        ) {
            return Err(invalide(
                "cette étape se fait par son geste propre (clôture, transmission, information)",
            ));
        }
        let note = texte_opt(note, bornes::NOTE)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        faire_etape(&mut tx, etab, &s, etape, jour, note.as_deref(), acteur).await?;
        let d = self.detail_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Prévoit une étape (un nouveau point de suivi, un entretien de plus) à une date.
    pub async fn discipline_situation_prevoir_etape_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        etape: EtapeSituation,
        prevue_le: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        rh::echeance_etape(jour, prevue_le).map_err(refus9)?;
        let eid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_situation_etape (id, etablissement_id, situation_id, etape, prevue_le, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(eid)
        .bind(etab)
        .bind(id)
        .bind(etape.code())
        .bind(prevue_le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation_etape",
            eid,
            "prevue",
            Some(acteur),
            Origine::Ecran,
            Some(etape.code()),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(eid)
    }

    /// Faits établis (DIS-306) : la tâche « engager contre chaque auteur » s'ouvre (R-DS36, R421-10 d).
    pub async fn discipline_situation_faits_etablis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        le: NaiveDate,
    ) -> Result<SituationDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        if s.faits_etablis_le.is_some() {
            return Err(refus9(Refus::FaitsDejaEtablis));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        rh::date_faits(jour, le).map_err(refus9)?;
        if eleves_au_role(&mut tx, etab, id, RoleSituation::AuteurPresume)
            .await?
            .is_empty()
        {
            return Err(invalide("des faits établis désignent au moins un auteur"));
        }
        sqlx::query(
            "UPDATE ent_dis_situation SET faits_etablis_le = $3, faits_etablis_par = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation",
            id,
            "faits_etablis",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let d = self.detail_tx(&mut tx, etab, id).await?;
        publier(
            &mut tx,
            etab,
            ev::SITUATION_FAITS_ETABLIS,
            id,
            None,
            json!({ "situation_id": id, "suites_dues": d.suites_dues.len() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Relie une suite disciplinaire (incident, procédure) à un auteur de la situation (DIS-257).
    pub async fn discipline_situation_lier_suite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        nature: LienSituation,
        objet_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<SituationDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        if !eleves_au_role(&mut tx, etab, id, RoleSituation::AuteurPresume)
            .await?
            .contains(&eleve_id)
        {
            return Err(refus9(Refus::PasUnAuteur));
        }
        suite_de_l_eleve(&mut tx, etab, nature, objet_id, eleve_id).await?;
        let lid = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_dis_situation_lien (id, etablissement_id, situation_id, nature, objet_id, eleve_id, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING",
        )
        .bind(lid)
        .bind(etab)
        .bind(id)
        .bind(nature.code())
        .bind(objet_id)
        .bind(eleve_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n > 0 {
            journaliser(
                &mut tx,
                etab,
                "situation_lien",
                lid,
                "lie",
                Some(acteur),
                Origine::Ecran,
                Some(nature.code()),
            )
            .await?;
        }
        let d = self.detail_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Éloignements (DIS-254, DIS-305) ─────────────────────────────────────────────────────────────────────

    pub async fn discipline_poser_eloignement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: PoserEloignement,
    ) -> Result<EloignementVue, EntDbError> {
        let (a, b) = rh::paire(cmd.eleve_x, cmd.eleve_y).map_err(refus9)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, cmd.situation_id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        let presents: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT eleve_id FROM ent_dis_situation_personne WHERE etablissement_id = $1 AND situation_id = $2
                AND fin IS NULL",
        )
        .bind(etab)
        .bind(s.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if !presents.contains(&a) || !presents.contains(&b) {
            return Err(invalide(
                "les deux élèves sont des personnes de la situation",
            ));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        if cmd.debut < jour || cmd.fin.is_some_and(|f| f < cmd.debut) {
            return Err(invalide(
                "un éloignement commence aujourd'hui ou plus tard, et finit après son début",
            ));
        }
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_eloignement WHERE etablissement_id = $1 AND eleve_a_id = $2 AND eleve_b_id = $3
                AND portee = $4 AND leve_le IS NULL",
        )
        .bind(etab)
        .bind(a)
        .bind(b)
        .bind(cmd.portee.code())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja > 0 {
            return Err(refus9(Refus::EloignementDejaPose));
        }
        let id = Uuid::new_v4();
        let v: EloignementVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_eloignement (id, etablissement_id, eleve_a_id, eleve_b_id, portee, origine_type,
                                              origine_id, debut, fin, pose_par)
             VALUES ($1, $2, $3, $4, $5, 'situation', $6, $7, $8, $9) RETURNING {COLONNES_ELOIGNEMENT}"
        ))
        .bind(id)
        .bind(etab)
        .bind(a)
        .bind(b)
        .bind(cmd.portee.code())
        .bind(s.id)
        .bind(cmd.debut)
        .bind(cmd.fin)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "eloignement",
            id,
            "pose",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.portee.code()),
        )
        .await?;
        // Publié sans motif ni situation : les socles consommateurs ne lisent que la paire et la portée.
        publier(
            &mut tx,
            etab,
            ev::ELOIGNEMENT_POSE,
            id,
            None,
            json!({ "eloignement_id": id, "eleves": [a, b], "portee": cmd.portee.code(),
                        "numerique": cmd.portee.numerique(), "debut": cmd.debut, "fin": cmd.fin }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_lever_eloignement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let motif = texte(motif, bornes::MOTIF)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (origine_type, origine, a, b): (String, Uuid, Uuid, Uuid) = sqlx::query_as(
            "SELECT origine_type, origine_id, eleve_a_id, eleve_b_id FROM ent_dis_eloignement
              WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if origine_type == "situation" {
            let s = lire_situation(&mut tx, etab, origine, false).await?;
            self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        } else {
            self.d9_exiger_gestion(etab, acteur, role).await?;
        }
        sqlx::query(
            "UPDATE ent_dis_eloignement SET leve_le = now(), leve_par = $3, levee_motif = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "eloignement",
            id,
            "leve",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::ELOIGNEMENT_LEVE,
            id,
            None,
            json!({ "eloignement_id": id, "eleves": [a, b] }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Consignes d'éloignement d'un élève pour un adulte qui l'observe (professeur de ses cours, vie scolaire) :
    /// l'autre élève et la portée, sans motif ni rôle ; les portées seulement numériques ne sont pas montrées.
    pub async fn discipline_consignes_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<Consigne>, EntDbError> {
        if !staff(role) {
            return Err(interdit());
        }
        self.exiger_action_eleve(etab, acteur, role, Action::DisciplineObserver, eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let rows: Vec<(Uuid, String, String, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT o.id, o.prenom, o.nom, e.portee, e.debut, e.fin FROM ent_dis_eloignement e
               JOIN ent_eleve o ON o.etablissement_id = e.etablissement_id
                AND o.id = CASE WHEN e.eleve_a_id = $2 THEN e.eleve_b_id ELSE e.eleve_a_id END
              WHERE e.etablissement_id = $1 AND (e.eleve_a_id = $2 OR e.eleve_b_id = $2) AND e.leve_le IS NULL
                AND e.portee NOT IN ('messagerie', 'espaces_partages') AND (e.fin IS NULL OR e.fin >= $3)
              ORDER BY e.debut, e.id",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lui: (String, String) = sqlx::query_as(
            "SELECT prenom, nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(id, prenom, nom, portee, debut, fin)| {
                let autre = format!("{prenom} {nom}");
                let lib = PorteeEloignement::parse(&portee)
                    .map(|p| p.libelle())
                    .unwrap_or("")
                    .to_lowercase();
                Consigne {
                    texte: rh::texte_consigne(&format!("{} {}", lui.0, lui.1), &autre, &lib),
                    autre_eleve_id: id,
                    autre_eleve: autre,
                    portee,
                    depuis: debut,
                    jusqu_au: fin,
                }
            })
            .collect())
    }

    /// Port de la messagerie (R-DS39) : un éloignement numérique est-il en cours entre ces deux élèves ?
    pub async fn discipline_eloignement_numerique(
        &self,
        etab: Uuid,
        x: Uuid,
        y: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let b: bool = sqlx::query_scalar("SELECT ent_dis_eloignement_numerique($1, $2, $3, $4)")
            .bind(etab)
            .bind(x)
            .bind(y)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(b)
    }

    // ── Protection de l'élève cible (DIS-308), information de sa famille (DIS-255) ─────────────────────────

    pub async fn discipline_poser_protection_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: PoserProtection,
    ) -> Result<ProtectionVue, EntDbError> {
        let precision = texte_opt(cmd.precision.as_deref(), bornes::MOTIF)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, cmd.situation_id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        if !eleves_au_role(&mut tx, etab, s.id, RoleSituation::Cible)
            .await?
            .contains(&cmd.eleve_id)
        {
            return Err(invalide(
                "une mesure de protection concerne un élève cible de la situation",
            ));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        if cmd.type_mesure.contraint_la_cible() && cmd.accord_recueilli_le.is_none_or(|d| d > jour)
        {
            return Err(refus9(Refus::AccordCibleRequis));
        }
        if cmd.debut < jour || cmd.fin.is_some_and(|f| f < cmd.debut) {
            return Err(invalide(
                "une mesure commence aujourd'hui ou plus tard, et finit après son début",
            ));
        }
        exiger_personnel(&mut tx, etab, cmd.responsable_user_id).await?;
        let id = Uuid::new_v4();
        let v: ProtectionVue = sqlx::query_as(
            "INSERT INTO ent_dis_situation_mesure (id, etablissement_id, situation_id, eleve_id, type, precision_texte,
                                                   responsable_user_id, accord_recueilli_le, debut, fin, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             RETURNING id, eleve_id, type, precision_texte, responsable_user_id, accord_recueilli_le, debut, fin",
        )
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(cmd.eleve_id)
        .bind(cmd.type_mesure.code())
        .bind(precision.as_deref())
        .bind(cmd.responsable_user_id)
        .bind(cmd.accord_recueilli_le)
        .bind(cmd.debut)
        .bind(cmd.fin)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation_mesure",
            id,
            "posee",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.type_mesure.code()),
        )
        .await?;
        faire_etape(
            &mut tx,
            etab,
            &s,
            EtapeSituation::MesureProtection,
            jour,
            None,
            acteur,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::PROTECTION_POSEE,
            id,
            Some(cmd.eleve_id),
            json!({ "mesure_id": id, "type": cmd.type_mesure.code(), "famille": false }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_terminer_protection_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        fin: NaiveDate,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (situation, debut): (Uuid, NaiveDate) = sqlx::query_as(
            "SELECT situation_id, debut FROM ent_dis_situation_mesure WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL
              FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let s = lire_situation(&mut tx, etab, situation, false).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        let jour = aujourdhui(&mut tx, etab).await?;
        if fin < debut || fin < jour {
            return Err(invalide(
                "une mesure finit au plus tôt aujourd'hui, et après son début",
            ));
        }
        sqlx::query("UPDATE ent_dis_situation_mesure SET fin = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation_mesure",
            id,
            "terminee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Informe la famille de l'élève cible des mesures prises **pour lui** (DIS-255) : texte généré sans aucun autre
    /// nom ; l'avis part à la famille par l'événement (`famille: true`). Refusé quand la direction a décidé de ne pas
    /// l'informer (CD-54).
    pub async fn discipline_informer_famille_cible_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve_id: Uuid,
    ) -> Result<InformationFamille, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        if s.famille_non_informee {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "la direction a décidé de ne pas informer la famille",
            ));
        }
        if !eleves_au_role(&mut tx, etab, id, RoleSituation::Cible)
            .await?
            .contains(&eleve_id)
        {
            return Err(invalide(
                "l'information concerne la famille d'un élève cible",
            ));
        }
        let types: Vec<String> = sqlx::query_scalar(
            "SELECT type FROM ent_dis_situation_mesure WHERE etablissement_id = $1 AND situation_id = $2 AND eleve_id = $3
                AND fin IS NULL ORDER BY debut",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut mesures: Vec<String> = types
            .iter()
            .filter_map(|t| TypeProtection::parse(t))
            .map(|t| t.libelle().to_string())
            .collect();
        let eloigne: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_eloignement WHERE etablissement_id = $1 AND origine_type = 'situation'
                AND origine_id = $2 AND leve_le IS NULL AND (eleve_a_id = $3 OR eleve_b_id = $3)",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if eloigne > 0 {
            mesures.push("Mesures d'éloignement dans l'établissement".to_string());
        }
        let texte = rh::texte_information_famille(&s.numero, &mesures);
        let jour = aujourdhui(&mut tx, etab).await?;
        let etape_id = faire_etape(
            &mut tx,
            etab,
            &s,
            EtapeSituation::InformationFamilleCible,
            jour,
            None,
            acteur,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SITUATION_ETAPE,
            id,
            Some(eleve_id),
            json!({ "etape": "information_famille_cible", "famille": true, "texte": texte }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(InformationFamille { texte, etape_id })
    }

    /// CD-54 : l'élève cible demande que ses parents ne soient pas informés ; décision motivée de la direction.
    pub async fn discipline_famille_non_informee_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        exiger_profil_direction(role)?;
        let motif = regles::texte(motif, bornes::MOTIF)
            .map_err(|_| refus9(Refus::NonInformationNonMotivee))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        sqlx::query(
            "UPDATE ent_dis_situation SET famille_non_informee_motif = $3, famille_non_informee_par = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation",
            id,
            "famille_non_informee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ── Transmissions (DIS-256), clôture (DIS-258) ──────────────────────────────────────────────────────────

    /// Trace une transmission faite par la direction (jamais envoyée par ScolIA).
    pub async fn discipline_transmettre_situation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        destinataire: DestinataireTransmission,
        transmise_le: NaiveDate,
        reference: Option<&str>,
        note: Option<&str>,
    ) -> Result<SituationDetail, EntDbError> {
        exiger_profil_direction(role)?;
        let reference = texte_opt(reference, bornes::REFERENCE)?;
        let note = texte_opt(note, bornes::NOTE)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        rh::date_faits(jour, transmise_le).map_err(refus9)?;
        let tid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_situation_transmission (id, etablissement_id, situation_id, destinataire, transmise_le,
                                                         reference, note, par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(tid)
        .bind(etab)
        .bind(id)
        .bind(destinataire.code())
        .bind(transmise_le)
        .bind(reference.as_deref())
        .bind(note.as_deref())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "transmission",
            tid,
            "tracee",
            Some(acteur),
            Origine::Ecran,
            Some(destinataire.code()),
        )
        .await?;
        faire_etape(
            &mut tx,
            etab,
            &s,
            EtapeSituation::Transmission,
            jour,
            None,
            acteur,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SITUATION_TRANSMISE,
            id,
            None,
            json!({ "situation_id": id, "destinataire": destinataire.code() }),
            acteur,
        )
        .await?;
        let d = self.detail_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Clôt une situation avec son bilan et un point de suivi daté (DIS-258).
    pub async fn discipline_clore_situation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        issue: IssueSituation,
        bilan: &str,
        point_suivi_le: NaiveDate,
    ) -> Result<SituationDetail, EntDbError> {
        let bilan = texte(bilan, bornes::BILAN)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        rh::ouverte(etat_de(&s)).map_err(refus9)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        rh::point_suivi(jour, point_suivi_le).map_err(refus9)?;
        let transmissions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_situation_transmission WHERE etablissement_id = $1 AND situation_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let dues = suites_dues_de(&mut tx, etab, &s).await?;
        rh::cloture(
            issue,
            s.faits_etablis_le.is_some(),
            transmissions as usize,
            dues.len(),
        )
        .map_err(refus9)?;
        faire_etape(
            &mut tx,
            etab,
            &s,
            EtapeSituation::Cloture,
            jour,
            None,
            acteur,
        )
        .await?;
        sqlx::query(
            "UPDATE ent_dis_situation SET etat = 'close', issue = $3, bilan = $4, point_suivi_le = $5, close_le = now(),
                    close_par = $6, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(issue.code())
        .bind(&bilan)
        .bind(point_suivi_le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation",
            id,
            "close",
            Some(acteur),
            Origine::Ecran,
            Some(issue.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SITUATION_CLOSE,
            id,
            None,
            json!({ "situation_id": id, "issue": issue.code() }),
            acteur,
        )
        .await?;
        let d = self.detail_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le point de suivi après clôture est tenu (une fois).
    pub async fn discipline_point_suivi_fait_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, true).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        if s.etat != "close" || s.point_suivi_fait_le.is_some() {
            return Err(refus9(Refus::TransitionInterdite));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_dis_situation SET point_suivi_fait_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation",
            id,
            "point_suivi_fait",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Les autres situations où cet élève est auteur présumé (DIS-315), pour les référents de la situation : numéro,
    /// nature, état et date seulement ; les sensibles restent au profil direction.
    pub async fn discipline_autres_situations_auteur_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<AutreSituation>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_situation(&mut tx, etab, id, false).await?;
        self.d9_acces(etab, acteur, role, &mut tx, &s).await?;
        if !eleves_au_role(&mut tx, etab, id, RoleSituation::AuteurPresume)
            .await?
            .contains(&eleve_id)
        {
            return Err(refus9(Refus::PasUnAuteur));
        }
        let direction = Role::parse(role) == Some(Role::Direction);
        let v = sqlx::query_as(
            "SELECT DISTINCT s.numero, s.nature, s.etat, s.cree_le, s.faits_etablis_le IS NOT NULL AS faits_etablis
               FROM ent_dis_situation s JOIN ent_dis_situation_personne p
                 ON p.etablissement_id = s.etablissement_id AND p.situation_id = s.id
              WHERE s.etablissement_id = $1 AND p.eleve_id = $2 AND p.role = 'auteur_presume' AND s.id <> $3
                AND ($4 OR NOT s.sensible)
              ORDER BY s.cree_le DESC",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(id)
        .bind(direction)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "situation",
            id,
            "lecture_auteur",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Vue de la famille de l'élève cible : prise en charge et mesures pour son enfant ; rien pour un enfant auteur
    /// ou témoin ; rien quand la direction a décidé de ne pas informer (CD-54).
    pub async fn discipline_situations_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<SituationFamille>, EntDbError> {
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
        let situations: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT DISTINCT s.id, s.numero, s.etat FROM ent_dis_situation s JOIN ent_dis_situation_personne p
                 ON p.etablissement_id = s.etablissement_id AND p.situation_id = s.id
              WHERE s.etablissement_id = $1 AND p.eleve_id = $2 AND p.role = 'cible' AND p.fin IS NULL
                AND s.famille_non_informee_motif IS NULL
                AND EXISTS (SELECT 1 FROM ent_dis_situation_etape e WHERE e.etablissement_id = s.etablissement_id
                               AND e.situation_id = s.id AND e.etape = 'information_famille_cible' AND e.faite_le IS NOT NULL)",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (sid, numero, etat) in situations {
            let ms: Vec<(String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
                "SELECT type, debut, fin FROM ent_dis_situation_mesure WHERE etablissement_id = $1 AND situation_id = $2
                    AND eleve_id = $3 ORDER BY debut",
            )
            .bind(etab)
            .bind(sid)
            .bind(eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(SituationFamille {
                numero,
                prise_en_charge: etat != "signalee",
                close: etat == "close",
                mesures: ms
                    .into_iter()
                    .map(|(t, debut, fin)| MesureFamille {
                        libelle: TypeProtection::parse(&t)
                            .map(|x| x.libelle())
                            .unwrap_or("Mesure")
                            .to_string(),
                        debut,
                        fin,
                    })
                    .collect(),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refus_classes() {
        assert!(matches!(
            refus9(Refus::SignalementsTropNombreux),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
        assert!(matches!(
            refus9(Refus::NonReferent),
            EntDbError::Refus(RefusMetier::Interdit, _)
        ));
        assert!(matches!(
            refus9(Refus::EngagementsDus),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
    }
}
