//! Socle 13, lot D4 « exécution » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §8.9, §10, §6.3, §19.1
//! DIS-104, §19.5 DIS-180 à DIS-186, DIS-279, §32.5 DIS-284, DIS-287, DIS-296, DIS-297, DIS-323, §32.7 ;
//! migrations 2266 et 2276). Règles pures : `ent_discipline::execution`.
//!
//! Ce que porte ce module :
//! - **effets d'une sanction notifiée** (DIS-180) : jours d'exclusion fermes programmés en jours de classe (sursis
//!   partiel déduit), états attendus publiés **sans motif** (port `etat_attendu`, §6.3) et répercutés sur l'appel
//!   (situation d'assiduité `exclusion_temporaire` ou `exclusion_inclusion` : jamais absent, R-DS19), le cahier de
//!   textes (continuité « exclusion » pour le travail des professeurs, DIS-182, socle 20) et l'accueil (accès
//!   interdit) ; tout est recalculé depuis les sources (sanction, mesure conservatoire, suspension de l'accès) : une
//!   sanction annulée ou une mesure levée retire ses effets ;
//! - **mesure de responsabilisation** (DIS-183, R511-13 II) : structure partenaire de l'annuaire (DIS-104) et
//!   convention, accord quand elle s'exécute hors temps scolaire, heures <= 20 pointées, attestation, non-réalisation
//!   rendue au décideur (jamais une sanction automatique, R-DS15) ;
//! - **mesure alternative** (DIS-184, R511-13 III) : engagement signé, refus ou non-respect qui fait exécuter
//!   l'exclusion, respect qui avance l'effacement à la fin de l'année scolaire suivante ;
//! - **révocation d'un sursis** (DIS-185, R-DS13) : décision nouvelle après une **autre** procédure dont la défense est
//!   close, faits commis pendant la révocabilité et passibles d'un niveau égal ou supérieur, plafond de huit jours
//!   cumulés ; **échéance** du sursis rappelée au décideur (DIS-186) ;
//! - **suspension conservatoire de l'accès** d'un élève ou d'un parent (DIS-284, R421-12-1), sans effet sur le dossier ;
//! - **accueil des exclus de la classe** sur une séance (DIS-181, DIS-287), **liste du jour** de l'accueil (DIS-279,
//!   DIS-323), **remise contrôlée** d'un élève (DIS-296, R-DS41) et **retour anticipé** d'un séjour (DIS-297).
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; journal du socle et événements dans la transaction du
//! fait (R-DS30, R-DS31). Aucun contrôle de rôle codé en dur : les actions D-017.

use crate::discipline_d1::{journaliser, publier, refus as refus_d1};
use crate::discipline_d2::{est_ouvre, NouvelleSeance};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::evenements as ev;
use ent_discipline::execution::{self as rx, bornes};
use ent_discipline::regles::{self, Refus};
use ent_discipline::{
    CategorieSanction, EtatAttendu, EtatResponsabilisation, IssueAlternative, MotifRemiseEleve,
    MotifSuspension, NatureStructure, Origine, OrigineResponsabilisation, PresenceAccueil,
    QualiteSuspendu, SourceEtatAttendu, Sursis,
};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

// ---------------------------------------------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------------------------------------------

fn refus(r: Refus) -> EntDbError {
    use Refus::*;
    match r {
        SursisDejaRevoque
        | SanctionNonNotifiee
        | AccordManquant
        | ConventionManquante
        | EngagementNonSigne
        | AlternativeAbsente
        | PlafondHuitJours
        | SursisEchu
        | MemeProcedure
        | NiveauInsuffisant
        | SeanceAccueilInvalide
        | SeanceComplete
        | DecisionImpossible => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        RevocationReserveeConseil | HorsCompetence | RemiseRefusee => {
            EntDbError::Refus(RefusMetier::Interdit, r.message())
        }
        _ => refus_d1(r),
    }
}

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

async fn aujourdhui(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes et vues
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct StructureVue {
    pub id: Uuid,
    pub nom: String,
    pub nature: String,
    pub contact_professionnel: Option<String>,
    pub actif: bool,
}

#[derive(Debug, Clone)]
pub struct NouvelleStructure {
    pub nom: String,
    pub nature: NatureStructure,
    pub contact_professionnel: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EtatAttenduVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub source_type: String,
    pub source_id: Uuid,
    pub etat: String,
    pub service: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub situation_id: Option<Uuid>,
    pub continuite_id: Option<Uuid>,
}

/// Ce que lisent les autres socles (port `etat_attendu`) : jamais un motif ni la source.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct EtatDuJour {
    pub eleve_id: Uuid,
    pub etat: EtatAttendu,
    pub service: Option<String>,
    pub acces_interdit: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct JourVue {
    pub jour: NaiveDate,
    pub origine: String,
    pub executee: bool,
    pub annule: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AlternativeVue {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub issue: String,
    pub engagement_signe_le: Option<NaiveDate>,
    pub engagement_signe_par: Option<String>,
    pub issue_le: Option<DateTime<Utc>>,
    pub efface_prevu_le: Option<NaiveDate>,
}

const COLONNES_ALTERNATIVE: &str =
    "id, sanction_id, eleve_id, issue, engagement_signe_le, engagement_signe_par, issue_le, efface_prevu_le";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ResponsabilisationVue {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub origine: String,
    pub structure_id: Option<Uuid>,
    pub structure_nom: Option<String>,
    pub activite: String,
    pub lieu: Option<String>,
    pub referent_user_id: Option<Uuid>,
    pub hors_temps_scolaire: bool,
    pub accord_requis: bool,
    pub accord_recueilli_le: Option<NaiveDate>,
    pub accord_par: Option<String>,
    pub convention_signee_le: Option<NaiveDate>,
    pub heures_prevues: i16,
    pub heures_realisees: i16,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub attestation_recue_le: Option<NaiveDate>,
    pub etat: String,
}

const SELECT_RESPONSABILISATION: &str = "SELECT r.id, r.sanction_id, r.eleve_id, r.origine, r.structure_id, st.nom AS structure_nom,
        r.activite, r.lieu, r.referent_user_id, r.hors_temps_scolaire, r.hors_temps_scolaire AS accord_requis,
        r.accord_recueilli_le, r.accord_par, r.convention_signee_le, r.heures_prevues, r.heures_realisees, r.debut,
        r.fin, r.attestation_recue_le, r.etat
   FROM ent_dis_responsabilisation r
   LEFT JOIN ent_dis_structure st ON st.etablissement_id = r.etablissement_id AND st.id = r.structure_id";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RevocationVue {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub procedure_id: Uuid,
    pub nouvelle_sanction_id: Option<Uuid>,
    pub niveau_nouveaux_faits: String,
    pub faits_le: NaiveDate,
    pub jours_revoques: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub decidee_le: DateTime<Utc>,
}

/// L'exécution d'une sanction, pour la vie scolaire et la direction.
#[derive(Debug, Clone, Serialize)]
pub struct ExecutionVue {
    pub sanction_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub categorie: String,
    pub etat: String,
    pub sursis: String,
    pub revocable_jusqu_au: Option<NaiveDate>,
    pub sursis_echu: bool,
    pub jours_fermes: i16,
    pub jours_avec_sursis: i16,
    pub jours: Vec<JourVue>,
    pub alternative: Option<AlternativeVue>,
    pub responsabilisations: Vec<ResponsabilisationVue>,
    pub revocation: Option<RevocationVue>,
    pub etats_attendus: Vec<EtatAttenduVue>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SursisEnCours {
    pub sanction_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub categorie: String,
    pub revocable_jusqu_au: NaiveDate,
}

/// File « à suivre » de l'exécution (vie scolaire, direction).
#[derive(Debug, Clone, Serialize)]
pub struct ExecutionASuivre {
    pub responsabilisations: Vec<ResponsabilisationVue>,
    pub alternatives: Vec<AlternativeVue>,
    /// Sanctions notifiées à responsabilisation (ou à sursis révoqué) sans mesure planifiée.
    pub responsabilisations_a_prevoir: Vec<Uuid>,
    pub sursis_en_cours: Vec<SursisEnCours>,
}

#[derive(Debug, Clone)]
pub struct PrevoirResponsabilisation {
    pub structure_id: Option<Uuid>,
    pub activite: String,
    pub lieu: Option<String>,
    pub referent_user_id: Option<Uuid>,
    pub hors_temps_scolaire: bool,
    pub heures_prevues: Option<i16>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

/// Geste sur une mesure de responsabilisation.
#[derive(Debug, Clone)]
pub enum GesteResponsabilisation {
    /// Accord de l'élève (et de ses représentants s'il est mineur), daté.
    Accord {
        le: NaiveDate,
    },
    Convention {
        le: NaiveDate,
    },
    Commencer,
    Heures {
        jour: NaiveDate,
        heures: i16,
    },
    Attestation {
        le: NaiveDate,
    },
    Realisee,
    NonRealisee {
        motif: String,
    },
}

#[derive(Debug, Clone)]
pub struct IssueAlternativeCmd {
    pub issue: IssueAlternative,
    pub engagement_signe_le: Option<NaiveDate>,
    pub motif: Option<String>,
    /// Début de l'exécution de l'exclusion (refus ou non-respect) ; défaut : le début décidé, ou aujourd'hui.
    pub debut: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct RevoquerSursis {
    pub procedure_id: Uuid,
    pub nouvelle_sanction_id: Option<Uuid>,
    pub niveau_nouveaux_faits: CategorieSanction,
    pub motivation: String,
    pub debut: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct SuspendreAcces {
    pub qualite: QualiteSuspendu,
    pub eleve_id: Uuid,
    pub personne_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub motif: MotifSuspension,
    pub saisine_dasen_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SuspensionVue {
    pub id: Uuid,
    pub qualite: String,
    pub eleve_id: Uuid,
    pub personne_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub motif_code: String,
    pub saisine_dasen_le: Option<NaiveDate>,
    pub levee_le: Option<DateTime<Utc>>,
}

const COLONNES_SUSPENSION: &str =
    "id, qualite, eleve_id, personne_id, debut, fin, motif_code, saisine_dasen_le, levee_le";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SeanceAccueil {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
    pub accueillis: i64,
    pub etat: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneAccueil {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub travail_prevu: bool,
    pub presence: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeAccueil {
    pub seance: SeanceAccueil,
    pub eleves: Vec<LigneAccueil>,
}

/// Liste du jour de l'accueil (DIS-279, DIS-323) : qui n'entre pas aujourd'hui, **sans motif ni date de fin**.
#[derive(Debug, Clone, Serialize)]
pub struct ListeDuJour {
    pub jour: NaiveDate,
    pub eleves: Vec<PersonneInterdite>,
    pub parents: Vec<PersonneInterdite>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PersonneInterdite {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub classe: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RemettreEleve {
    pub eleve_id: Uuid,
    pub motif: MotifRemiseEleve,
    pub personne_id: Option<Uuid>,
    pub sortie_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RemiseVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub motif: String,
    pub source_type: Option<String>,
    pub source_id: Option<Uuid>,
    pub sortie_id: Option<Uuid>,
    pub remis_a_personne_id: Option<Uuid>,
    pub seul_majeur: bool,
    pub remis_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RapportExecution {
    pub jours_executes: u64,
    pub sursis_echus: Vec<Uuid>,
}

// ---------------------------------------------------------------------------------------------------------------
// Lectures internes
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow)]
struct SanctionRow {
    id: Uuid,
    numero: String,
    eleve_id: Uuid,
    procedure_id: Uuid,
    categorie: String,
    duree_jours: Option<i16>,
    debut: Option<NaiveDate>,
    heures_responsabilisation: Option<i16>,
    sursis: String,
    sursis_jours: Option<i16>,
    revocable_jusqu_au: Option<NaiveDate>,
    alternative_proposee: bool,
    decision_le: NaiveDate,
    etat: String,
    efface_prevu_le: Option<NaiveDate>,
}

impl SanctionRow {
    fn categorie(&self) -> CategorieSanction {
        CategorieSanction::parse(&self.categorie).unwrap_or(CategorieSanction::Avertissement)
    }
    fn sursis(&self) -> Sursis {
        Sursis::parse(&self.sursis).unwrap_or(Sursis::Aucun)
    }
    fn notifiee(&self) -> bool {
        self.etat == "notifiee"
    }
    fn jours_fermes(&self) -> i16 {
        self.duree_jours
            .map(|n| rx::jours_fermes(n, self.sursis(), self.sursis_jours))
            .unwrap_or(0)
    }
    fn jours_avec_sursis(&self) -> i16 {
        self.duree_jours
            .map(|n| rx::jours_avec_sursis(n, self.sursis(), self.sursis_jours))
            .unwrap_or(0)
    }
}

const COLONNES_SANCTION_D4: &str = "id, numero, eleve_id, procedure_id, categorie, service, duree_jours, debut, \
    heures_responsabilisation, sursis, sursis_jours, revocable_jusqu_au, alternative_proposee, decision_le, etat, \
    efface_prevu_le";

async fn lire_sanction(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<SanctionRow, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_SANCTION_D4} FROM ent_dis_sanction WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn alternative_de(
    conn: &mut PgConnection,
    etab: Uuid,
    sanction: Uuid,
    verrou: bool,
) -> Result<Option<AlternativeVue>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_ALTERNATIVE} FROM ent_dis_alternative WHERE etablissement_id = $1 AND sanction_id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(sanction)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

async fn revocation_active(
    conn: &mut PgConnection,
    etab: Uuid,
    sanction: Uuid,
) -> Result<Option<RevocationVue>, EntDbError> {
    sqlx::query_as(
        "SELECT id, sanction_id, procedure_id, nouvelle_sanction_id, niveau_nouveaux_faits, faits_le, jours_revoques,
                debut, decidee_le
           FROM ent_dis_sursis_revocation WHERE etablissement_id = $1 AND sanction_id = $2 AND annulee_le IS NULL",
    )
    .bind(etab)
    .bind(sanction)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

/// Jours actifs (programmés, non annulés) d'une sanction.
async fn jours_actifs(
    conn: &mut PgConnection,
    etab: Uuid,
    sanction: Uuid,
) -> Result<i16, EntDbError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_dis_sanction_jour WHERE etablissement_id = $1 AND sanction_id = $2 AND annule_le IS NULL",
    )
    .bind(etab)
    .bind(sanction)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(n as i16)
}

/// Programme `n` jours de classe d'exécution à partir de `debut`, sans reprendre un jour déjà inscrit pour cette
/// sanction (les jours d'une révocation suivent ceux de la décision).
async fn programmer_jours(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    sanction: Uuid,
    debut: NaiveDate,
    n: i16,
    origine: &str,
    revocation: Option<Uuid>,
) -> Result<Vec<NaiveDate>, EntDbError> {
    if n <= 0 {
        return Ok(Vec::new());
    }
    let deja: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT jour FROM ent_dis_sanction_jour WHERE etablissement_id = $1 AND sanction_id = $2",
    )
    .bind(etab)
    .bind(sanction)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let deja: HashSet<NaiveDate> = deja.into_iter().collect();
    let jours = rx::jours_d_execution(debut, n, |d| est_ouvre(d) && !deja.contains(&d));
    for j in &jours {
        sqlx::query(
            "INSERT INTO ent_dis_sanction_jour (etablissement_id, sanction_id, jour, origine, revocation_id)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(etab)
        .bind(sanction)
        .bind(j)
        .bind(origine)
        .bind(revocation)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    Ok(jours)
}

async fn est_mineur(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    Ok(!crate::eleve_photo::majeur_ou_emancipe_tx(conn, etab, eleve, jour).await?)
}

// ---------------------------------------------------------------------------------------------------------------
// États attendus : calcul depuis les sources et publication (DIS-180, §6.3)
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Voulu {
    source_type: SourceEtatAttendu,
    source_id: Uuid,
    etat: EtatAttendu,
    service: Option<String>,
    debut: NaiveDate,
    fin: NaiveDate,
}

async fn etats_voulus(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<Voulu>, EntDbError> {
    let mut v = Vec::new();
    // Sanctions notifiées : leurs jours d'exécution actifs, en plages (un week-end ne coupe pas une exclusion).
    let jours: Vec<(Uuid, String, Option<String>, NaiveDate)> = sqlx::query_as(
        "SELECT s.id, s.categorie, s.service, j.jour
           FROM ent_dis_sanction s
           JOIN ent_dis_sanction_jour j ON j.etablissement_id = s.etablissement_id AND j.sanction_id = s.id
          WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.etat = 'notifiee' AND j.annule_le IS NULL
          ORDER BY s.id, j.jour",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut par_sanction: BTreeMap<Uuid, (String, Option<String>, Vec<NaiveDate>)> =
        BTreeMap::new();
    for (id, cat, service, jour) in jours {
        par_sanction
            .entry(id)
            .or_insert((cat, service, Vec::new()))
            .2
            .push(jour);
    }
    for (id, (cat, service, js)) in par_sanction {
        let Some(etat) = CategorieSanction::parse(&cat).and_then(rx::etat_attendu) else {
            continue;
        };
        for (debut, fin) in rx::plages(&js, est_ouvre) {
            v.push(Voulu {
                source_type: SourceEtatAttendu::Sanction,
                source_id: id,
                etat,
                service: if etat == EtatAttendu::ExcluService {
                    service.clone()
                } else {
                    None
                },
                debut,
                fin,
            });
        }
    }
    // Mesures conservatoires en cours (non levées) : interdiction d'accès, ou d'un service selon la portée.
    let mesures: Vec<(Uuid, NaiveDate, NaiveDate, String)> = sqlx::query_as(
        "SELECT id, debut, fin, portee FROM ent_dis_mesure_conservatoire
          WHERE etablissement_id = $1 AND eleve_id = $2 AND levee_le IS NULL ORDER BY debut, id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, debut, fin, portee) in mesures {
        let (etat, service) = match portee.as_str() {
            "internat" => (EtatAttendu::ExcluService, Some("internat".to_string())),
            "demi_pension" => (EtatAttendu::ExcluService, Some("demi_pension".to_string())),
            _ => (EtatAttendu::MesureConservatoire, None),
        };
        v.push(Voulu {
            source_type: SourceEtatAttendu::MesureConservatoire,
            source_id: id,
            etat,
            service,
            debut,
            fin,
        });
    }
    // Suspensions de l'accès de l'élève (R421-12-1) ; celle d'un parent ne touche pas la journée de l'élève.
    let susp: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT id, debut, fin FROM ent_dis_suspension_acces
          WHERE etablissement_id = $1 AND eleve_id = $2 AND qualite = 'eleve' AND levee_le IS NULL ORDER BY debut, id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, debut, fin) in susp {
        v.push(Voulu {
            source_type: SourceEtatAttendu::SuspensionAcces,
            source_id: id,
            etat: EtatAttendu::AccesSuspendu,
            service: None,
            debut,
            fin,
        });
    }
    Ok(v)
}

/// Recalcule et publie les états attendus d'un élève (DIS-180), **dans la transaction de l'appelant** : les états qui
/// ne correspondent plus à une source s'annulent (avec leur situation d'appel et leur continuité), les nouveaux se
/// publient. Idempotent. Appelé par chaque fait qui change une source (notification, annulation, mesure, levée,
/// alternative, révocation, suspension).
pub(crate) async fn reconcilier_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    eleve: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let voulus = etats_voulus(tx, etab, eleve).await?;
    let existants: Vec<EtatAttenduVue> = sqlx::query_as(
        "SELECT id, eleve_id, source_type, source_id, etat, service, debut, fin, situation_id, continuite_id
           FROM ent_dis_etat_attendu WHERE etablissement_id = $1 AND eleve_id = $2 AND annule_le IS NULL
          ORDER BY debut, id FOR UPDATE",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let cle = |s: &str, id: Uuid, e: &str, sv: &Option<String>, d: NaiveDate, f: NaiveDate| {
        (s.to_string(), id, e.to_string(), sv.clone(), d, f)
    };
    let voulues: HashSet<_> = voulus
        .iter()
        .map(|v| {
            cle(
                v.source_type.code(),
                v.source_id,
                v.etat.code(),
                &v.service,
                v.debut,
                v.fin,
            )
        })
        .collect();
    let presentes: HashSet<_> = existants
        .iter()
        .map(|e| {
            cle(
                &e.source_type,
                e.source_id,
                &e.etat,
                &e.service,
                e.debut,
                e.fin,
            )
        })
        .collect();
    for e in &existants {
        if voulues.contains(&cle(
            &e.source_type,
            e.source_id,
            &e.etat,
            &e.service,
            e.debut,
            e.fin,
        )) {
            continue;
        }
        sqlx::query("UPDATE ent_dis_etat_attendu SET annule_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(e.id)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
        // Restauration : les repas retirés pour cet état reviennent (annulés, jamais supprimés).
        sqlx::query(
            "UPDATE ent_repas_non_repas SET annule_le = now()
              WHERE etablissement_id = $1 AND source_socle = 'discipline' AND source_id = $2 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(e.id)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        if let Some(sit) = e.situation_id {
            sqlx::query(
                "UPDATE ent_asd_situation SET etat = 'annulee', modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND etat = 'active'",
            )
            .bind(etab)
            .bind(sit)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
        }
        if let Some(c) = e.continuite_id {
            sqlx::query(
                "UPDATE ent_cdt_continuite SET close_par_user_id = $3
                  WHERE etablissement_id = $1 AND id = $2 AND close_par_user_id IS NULL",
            )
            .bind(etab)
            .bind(c)
            .bind(acteur)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            tx,
            etab,
            "etat_attendu",
            e.id,
            "etat_retire",
            Some(acteur),
            Origine::Systeme,
            None,
        )
        .await?;
        publier(tx, etab, ev::EXCLUSION_EFFET, e.id, Some(eleve),
                json!({ "etat_attendu_id": e.id, "action": "retire", "etat": e.etat, "service": e.service,
                        "debut": e.debut.to_string(), "fin": e.fin.to_string() }), acteur).await?;
    }
    for v in &voulus {
        if presentes.contains(&cle(
            v.source_type.code(),
            v.source_id,
            v.etat.code(),
            &v.service,
            v.debut,
            v.fin,
        )) {
            continue;
        }
        let id = Uuid::new_v4();
        // Appel (socle 12) : situation « exclusion » pré-remplie, jamais une absence (R-DS19).
        let situation = if v.etat.hors_des_cours() {
            let sid = Uuid::new_v4();
            let nature = if v.etat == EtatAttendu::ExcluClasse {
                "exclusion_inclusion"
            } else {
                "exclusion_temporaire"
            };
            sqlx::query(
                "INSERT INTO ent_asd_situation (id, etablissement_id, eleve_id, nature, debut_jour, fin_jour, source,
                                                origine_ref_type, origine_ref_id, canal, cree_par)
                 VALUES ($1, $2, $3, $4, $5, $6, 'socle', 'discipline_etat_attendu', $7, 'systeme', $8)",
            )
            .bind(sid)
            .bind(etab)
            .bind(eleve)
            .bind(nature)
            .bind(v.debut)
            .bind(v.fin)
            .bind(id)
            .bind(acteur)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
            Some(sid)
        } else {
            None
        };
        // Cahier de textes (socle 20) : continuité « exclusion » sur les cours de l'élève, pour le travail (DIS-182).
        let continuite = if v.etat.hors_des_cours() {
            ouvrir_continuite(tx, etab, eleve, v.debut, v.fin, acteur).await?
        } else {
            None
        };
        sqlx::query(
            "INSERT INTO ent_dis_etat_attendu (id, etablissement_id, eleve_id, source_type, source_id, etat, service,
                                               debut, fin, situation_id, continuite_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(v.source_type.code())
        .bind(v.source_id)
        .bind(v.etat.code())
        .bind(&v.service)
        .bind(v.debut)
        .bind(v.fin)
        .bind(situation)
        .bind(continuite)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        retirer_repas_de_l_exclu(
            tx,
            etab,
            eleve,
            id,
            v.etat,
            v.service.as_deref(),
            v.debut,
            v.fin,
        )
        .await?;
        journaliser(
            tx,
            etab,
            "etat_attendu",
            id,
            "etat_publie",
            Some(acteur),
            Origine::Systeme,
            None,
        )
        .await?;
        publier(tx, etab, ev::EXCLUSION_EFFET, id, Some(eleve),
                json!({ "etat_attendu_id": id, "action": "publie", "etat": v.etat.code(), "service": v.service,
                        "acces_interdit": v.etat.acces_interdit(), "debut": v.debut.to_string(),
                        "fin": v.fin.to_string() }), acteur).await?;
    }
    Ok(())
}

/// Un élève exclu n'est pas attendu à table : ses repas sont retirés (cause « exclusion ») pour la durée de l'état.
/// Exclusion de l'établissement, conservatoire ou accès suspendu : midi et soir ; demi-pension : midi ; internat : soir.
/// La classe ou un autre service ne touchent pas les repas.
#[allow(clippy::too_many_arguments)]
async fn retirer_repas_de_l_exclu(
    tx: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    etat_id: Uuid,
    etat: EtatAttendu,
    service: Option<&str>,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<(), EntDbError> {
    let services: &[&str] = match (etat.code(), service) {
        ("exclu_etablissement" | "mesure_conservatoire" | "acces_suspendu", _) => &["midi", "soir"],
        ("exclu_service", Some("demi_pension")) => &["midi"],
        ("exclu_service", Some("internat")) => &["soir"],
        _ => return Ok(()),
    };
    sqlx::query(
        "INSERT INTO ent_repas_non_repas (id, etablissement_id, eleve_id, activite_id, jour, cause, source_socle, source_id)
         SELECT gen_random_uuid(), a.etablissement_id, $2, a.id, j::date, 'exclusion', 'discipline', $5
           FROM ent_repas_activite a, generate_series($3::date, LEAST($4::date, $3::date + 366), interval '1 day') j
          WHERE a.etablissement_id = $1 AND a.actif AND a.kind = ANY($6)
         ON CONFLICT DO NOTHING",
    )
    .bind(etab)
    .bind(eleve)
    .bind(debut)
    .bind(fin)
    .bind(etat_id)
    .bind(services)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    Ok(())
}

/// Continuité « exclusion » du cahier de textes (socle 20) sur les cours de l'élève au premier jour, sans motif ;
/// rien si l'élève n'a pas de cours ou si une continuité couvre déjà ces cours (elle suffit au travail).
async fn ouvrir_continuite(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    eleve: Uuid,
    du: NaiveDate,
    au: NaiveDate,
    acteur: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let cours: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT cours_id FROM ent_public_cours_jour($1, $2, NULL, NULL, $3, false) ORDER BY cours_id LIMIT 15",
    )
    .bind(etab)
    .bind(du)
    .bind(eleve)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    if cours.is_empty() {
        return Ok(None);
    }
    let chevauche: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cdt_continuite c JOIN ent_cdt_continuite_cours cc
                          ON cc.etablissement_id = c.etablissement_id AND cc.continuite_id = c.id
                         WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.close_par_user_id IS NULL
                           AND cc.cours_id = ANY($3) AND c.du <= $5 AND COALESCE(c.au, 'infinity'::date) >= $4)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(&cours)
    .bind(du)
    .bind(au)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    if chevauche {
        return Ok(None);
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cdt_continuite (id, etablissement_id, eleve_id, du, au, ouverte_par_user_id, nature)
         VALUES ($1, $2, $3, $4, $5, $6, 'exclusion')",
    )
    .bind(id)
    .bind(etab)
    .bind(eleve)
    .bind(du)
    .bind(au)
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    for c in &cours {
        sqlx::query("INSERT INTO ent_cdt_continuite_cours (etablissement_id, continuite_id, cours_id) VALUES ($1, $2, $3)")
            .bind(etab)
            .bind(id)
            .bind(c)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
    }
    Ok(Some(id))
}

/// Port `etat_attendu` (§6.3) pour les autres socles : états d'un élève un jour donné, sans motif ni source.
pub async fn etats_attendus_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Vec<EtatDuJour>, EntDbError> {
    let rows: Vec<(Uuid, String, Option<String>, bool)> = sqlx::query_as(
        "SELECT eleve_id, etat, service, acces_interdit FROM ent_dis_etats_attendus($1, $2) WHERE eleve_id = $3
          ORDER BY etat, service",
    )
    .bind(etab)
    .bind(jour)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter_map(|(eleve_id, etat, service, acces_interdit)| {
            EtatAttendu::parse(&etat).map(|etat| EtatDuJour {
                eleve_id,
                etat,
                service,
                acces_interdit,
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------------------------------------------
// Branchements appelés par le lot D3
// ---------------------------------------------------------------------------------------------------------------

/// La sanction vient d'être notifiée (D3, notification effective) : jours fermes d'une exclusion programmés à partir
/// du début décidé (jamais avant la notification), mesure alternative ouverte si elle a été proposée (l'exclusion
/// attend alors son issue), états attendus publiés.
pub(crate) async fn sanction_notifiee_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    sanction_id: Uuid,
    jour_notification: NaiveDate,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let s = lire_sanction(tx, etab, sanction_id, true).await?;
    if s.alternative_proposee {
        let id = Uuid::new_v4();
        let cree = sqlx::query(
            "INSERT INTO ent_dis_alternative (id, etablissement_id, sanction_id, eleve_id, cree_par)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (etablissement_id, sanction_id) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(s.eleve_id)
        .bind(acteur)
        .execute(&mut **tx)
        .await
        .map_err(db)?
        .rows_affected();
        if cree > 0 {
            journaliser(
                tx,
                etab,
                "alternative",
                id,
                "alternative_proposee",
                Some(acteur),
                Origine::Systeme,
                None,
            )
            .await?;
        }
    } else if s.categorie().exclusion_temporaire() {
        let debut = s.debut.unwrap_or(jour_notification).max(jour_notification);
        let jours =
            programmer_jours(tx, etab, s.id, debut, s.jours_fermes(), "decision", None).await?;
        if !jours.is_empty() {
            publier(tx, etab, ev::EXECUTION_PROGRAMMEE, s.id, Some(s.eleve_id),
                    json!({ "sanction_id": s.id, "origine": "decision", "jours": jours.len(),
                            "debut": jours.first().map(|d| d.to_string()), "fin": jours.last().map(|d| d.to_string()) }),
                    acteur).await?;
        }
    }
    reconcilier_tx(tx, etab, s.eleve_id, acteur).await
}

/// La sanction est annulée (D3, DIS-190) : ses jours non exécutés s'annulent, sa mesure de responsabilisation aussi,
/// ses états attendus sont retirés (R-DS26).
pub(crate) async fn sanction_annulee_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    sanction_id: Uuid,
    eleve: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_dis_sanction_jour SET annule_le = now()
          WHERE etablissement_id = $1 AND sanction_id = $2 AND annule_le IS NULL AND NOT executee",
    )
    .bind(etab)
    .bind(sanction_id)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE ent_dis_responsabilisation SET etat = 'annulee', etat_motif = 'Sanction annulée.', etat_par = $3,
                etat_le = now()
          WHERE etablissement_id = $1 AND sanction_id = $2 AND etat IN ('prevue', 'en_cours')",
    )
    .bind(etab)
    .bind(sanction_id)
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    reconcilier_tx(tx, etab, eleve, acteur).await
}

/// Effacement R511-13 IV en profondeur (D3, R-DS25) : motivation de la révocation, activité et motifs de la mesure de
/// responsabilisation, motif de l'issue de l'alternative.
pub(crate) async fn effacer_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    sanction_id: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_dis_sursis_revocation SET motivation = public.ent_dis_texte_efface()
          WHERE etablissement_id = $1 AND (sanction_id = $2 OR nouvelle_sanction_id = $2)
            AND motivation <> public.ent_dis_texte_efface()",
    )
    .bind(etab)
    .bind(sanction_id)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE ent_dis_responsabilisation SET activite = public.ent_dis_texte_efface(), lieu = NULL,
                etat_motif = CASE WHEN etat_motif IS NULL THEN NULL ELSE public.ent_dis_texte_efface() END
          WHERE etablissement_id = $1 AND sanction_id = $2 AND activite <> public.ent_dis_texte_efface()",
    )
    .bind(etab)
    .bind(sanction_id)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE ent_dis_alternative SET issue_motif = public.ent_dis_texte_efface()
          WHERE etablissement_id = $1 AND sanction_id = $2 AND issue_motif IS NOT NULL
            AND issue_motif <> public.ent_dis_texte_efface()",
    )
    .bind(etab)
    .bind(sanction_id)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    async fn d4_staff(&self, role: &str) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(|r| r.is_staff()) {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    async fn d4_a(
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

    async fn d4_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        self.d4_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, action).await
    }

    /// Suivre l'exécution : vie scolaire (`discipline.execution.suivre`) ou direction qui conduit les procédures.
    async fn d4_suivre(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .d4_a(etab, acteur, role, Action::DisciplineExecutionSuivre)
            .await?
            || self
                .d4_a(etab, acteur, role, Action::DisciplineProceduresEngager)
                .await?
        {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// Décider (direction, chef ou adjoint par délégation) : révocation, non-respect de l'alternative, suspension.
    async fn d4_decider(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineProceduresEngager)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)
    }

    // ── Annuaire des structures partenaires (DIS-104) ───────────────────────────────────────────────────────

    pub async fn discipline_structures_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<StructureVue>, EntDbError> {
        if !(self
            .d4_a(etab, acteur, role, Action::DisciplineParametrer)
            .await?
            || self
                .d4_a(etab, acteur, role, Action::DisciplineExecutionSuivre)
                .await?)
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, nom, nature, contact_professionnel, actif FROM ent_dis_structure
              WHERE etablissement_id = $1 ORDER BY actif DESC, nom, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ajoute une structure à l'annuaire (coordonnées professionnelles seulement).
    pub async fn discipline_enregistrer_structure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: NouvelleStructure,
    ) -> Result<StructureVue, EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        let nom = regles::texte(&cmd.nom, bornes::STRUCTURE_NOM).map_err(refus)?;
        let contact = regles::texte_facultatif(
            cmd.contact_professionnel.as_deref(),
            bornes::STRUCTURE_CONTACT,
        )
        .map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query_as(
            "INSERT INTO ent_dis_structure (id, etablissement_id, nom, nature, contact_professionnel, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, nom, nature, contact_professionnel, actif",
        )
        .bind(id)
        .bind(etab)
        .bind(&nom)
        .bind(cmd.nature.code())
        .bind(&contact)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await;
        let v: StructureVue = match r {
            Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "une structure active porte déjà ce nom",
                ));
            }
            r => r.map_err(db)?,
        };
        journaliser(
            &mut tx,
            etab,
            "structure",
            id,
            "structure_enregistree",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::STRUCTURE_ENREGISTREE,
            id,
            None,
            json!({ "structure_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retire une structure de l'annuaire (les mesures en cours la gardent).
    pub async fn discipline_retirer_structure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<StructureVue, EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: StructureVue = sqlx::query_as(
            "UPDATE ent_dis_structure SET actif = false WHERE etablissement_id = $1 AND id = $2 AND actif
             RETURNING id, nom, nature, contact_professionnel, actif",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        journaliser(
            &mut tx,
            etab,
            "structure",
            id,
            "structure_retiree",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Lectures de l'exécution ─────────────────────────────────────────────────────────────────────────────

    /// L'exécution d'une sanction : jours, alternative, mesures, révocation, états publiés.
    pub async fn discipline_execution_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
    ) -> Result<ExecutionVue, EntDbError> {
        self.d4_suivre(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = execution_de(&mut tx, etab, sanction_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// File « à suivre » : mesures prévues ou en cours (par échéance), alternatives sans issue, mesures à prévoir,
    /// sursis encore révocables.
    pub async fn discipline_execution_a_suivre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ExecutionASuivre, EntDbError> {
        self.d4_suivre(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let responsabilisations = sqlx::query_as(&format!(
            "{SELECT_RESPONSABILISATION} WHERE r.etablissement_id = $1 AND r.etat IN ('prevue', 'en_cours')
              ORDER BY r.fin, r.id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let alternatives = sqlx::query_as(&format!(
            "SELECT {COLONNES_ALTERNATIVE} FROM ent_dis_alternative a
              WHERE etablissement_id = $1 AND issue IN ('proposee', 'acceptee')
                AND EXISTS (SELECT 1 FROM ent_dis_sanction s WHERE s.etablissement_id = a.etablissement_id
                              AND s.id = a.sanction_id AND s.etat = 'notifiee')
              ORDER BY cree_le, id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let a_prevoir: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_dis_sanction s
              WHERE s.etablissement_id = $1 AND s.etat = 'notifiee' AND s.categorie = 'responsabilisation'
                AND (s.sursis = 'aucun' OR EXISTS (SELECT 1 FROM ent_dis_sursis_revocation v
                       WHERE v.etablissement_id = s.etablissement_id AND v.sanction_id = s.id AND v.annulee_le IS NULL))
                AND NOT EXISTS (SELECT 1 FROM ent_dis_responsabilisation r WHERE r.etablissement_id = s.etablissement_id
                                  AND r.sanction_id = s.id AND r.etat <> 'annulee')
              ORDER BY s.decision_le, s.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let sursis = sqlx::query_as(
            "SELECT s.id AS sanction_id, s.numero, s.eleve_id, s.categorie, s.revocable_jusqu_au
               FROM ent_dis_sanction s
              WHERE s.etablissement_id = $1 AND s.etat = 'notifiee' AND s.sursis <> 'aucun'
                AND s.revocable_jusqu_au >= $2
                AND NOT EXISTS (SELECT 1 FROM ent_dis_sursis_revocation v WHERE v.etablissement_id = s.etablissement_id
                                  AND v.sanction_id = s.id AND v.annulee_le IS NULL)
              ORDER BY s.revocable_jusqu_au, s.id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ExecutionASuivre {
            responsabilisations,
            alternatives,
            responsabilisations_a_prevoir: a_prevoir,
            sursis_en_cours: sursis,
        })
    }

    /// États attendus d'un jour (port `etat_attendu`, vue de la vie scolaire) : sans motif.
    pub async fn discipline_etats_attendus_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<EtatDuJour>, EntDbError> {
        if !(self
            .d4_a(etab, acteur, role, Action::DisciplineExecutionSuivre)
            .await?
            || self
                .d4_a(etab, acteur, role, Action::DisciplineElevesRemettre)
                .await?)
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, String, Option<String>, bool)> = sqlx::query_as(
            "SELECT eleve_id, etat, service, acces_interdit FROM ent_dis_etats_attendus($1, $2) ORDER BY eleve_id, etat",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .filter_map(|(eleve_id, etat, service, acces_interdit)| {
                EtatAttendu::parse(&etat).map(|etat| EtatDuJour {
                    eleve_id,
                    etat,
                    service,
                    acces_interdit,
                })
            })
            .collect())
    }

    // ── Mesure de responsabilisation (DIS-183) ──────────────────────────────────────────────────────────────

    /// Prévoit l'exécution d'une mesure de responsabilisation : pour une sanction 3° notifiée (sans sursis, ou dont le
    /// sursis est révoqué), ou pour une mesure alternative proposée ou acceptée.
    pub async fn discipline_prevoir_responsabilisation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
        cmd: PrevoirResponsabilisation,
    ) -> Result<ResponsabilisationVue, EntDbError> {
        self.d4_suivre(etab, acteur, role).await?;
        let activite = regles::texte(&cmd.activite, bornes::ACTIVITE).map_err(refus)?;
        let lieu = regles::texte_facultatif(cmd.lieu.as_deref(), bornes::LIEU).map_err(refus)?;
        if cmd.fin < cmd.debut {
            return Err(refus(Refus::DatesExecution));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_sanction(&mut tx, etab, sanction_id, true).await?;
        if !s.notifiee() {
            return Err(refus(Refus::SanctionNonNotifiee));
        }
        if cmd.debut < s.decision_le {
            return Err(refus(Refus::DatesExecution));
        }
        let (origine, alternative_id, heures) =
            if s.categorie() == CategorieSanction::Responsabilisation {
                if s.sursis() != Sursis::Aucun
                    && revocation_active(&mut tx, etab, s.id).await?.is_none()
                {
                    // Une mesure avec sursis ne s'exécute qu'après révocation (R-DS13).
                    return Err(refus(Refus::TransitionInterdite));
                }
                let max = s.heures_responsabilisation.unwrap_or(bornes::HEURES_MAX);
                let h = cmd.heures_prevues.unwrap_or(max);
                if h > max {
                    return Err(refus(Refus::HeuresDepassees));
                }
                (OrigineResponsabilisation::Sanction, None, h)
            } else {
                let a = alternative_de(&mut tx, etab, s.id, true)
                    .await?
                    .ok_or(refus(Refus::AlternativeAbsente))?;
                if !matches!(a.issue.as_str(), "proposee" | "acceptee") {
                    return Err(refus(Refus::TransitionInterdite));
                }
                (
                    OrigineResponsabilisation::Alternative,
                    Some(a.id),
                    cmd.heures_prevues.ok_or(refus(Refus::HeuresDepassees))?,
                )
            };
        rx::controler_heures_prevues(heures).map_err(refus)?;
        if let Some(st) = cmd.structure_id {
            let actif: Option<bool> = sqlx::query_scalar(
                "SELECT actif FROM ent_dis_structure WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(st)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if actif != Some(true) {
                return Err(refus(Refus::StructureInconnue));
            }
        }
        if let Some(u) = cmd.referent_user_id {
            crate::examens_ex4::personnel(&mut tx, etab, u).await?;
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_dis_responsabilisation (id, etablissement_id, sanction_id, eleve_id, origine, alternative_id,
                                                     structure_id, activite, lieu, referent_user_id, hors_temps_scolaire,
                                                     heures_prevues, debut, fin, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(s.eleve_id)
        .bind(origine.code())
        .bind(alternative_id)
        .bind(cmd.structure_id)
        .bind(&activite)
        .bind(&lieu)
        .bind(cmd.referent_user_id)
        .bind(cmd.hors_temps_scolaire)
        .bind(heures)
        .bind(cmd.debut)
        .bind(cmd.fin)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.code().as_deref() == Some("23505") {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "une mesure est déjà prévue ou en cours pour cette sanction",
                ));
            }
        }
        r.map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "responsabilisation",
            id,
            "responsabilisation_prevue",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(&mut tx, etab, ev::RESPONSABILISATION_PREVUE, id, Some(s.eleve_id),
                json!({ "responsabilisation_id": id, "sanction_id": s.id, "origine": origine.code(),
                        "heures": heures, "accord_requis": rx::accord_requis(cmd.hors_temps_scolaire),
                        "convention_requise": cmd.structure_id.is_some() }), acteur).await?;
        let v = responsabilisation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Un geste sur une mesure : accord, convention, début (conditions réunies), heures, attestation, fin.
    pub async fn discipline_responsabilisation_geste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        geste: GesteResponsabilisation,
    ) -> Result<ResponsabilisationVue, EntDbError> {
        self.d4_suivre(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let r: (Uuid, Uuid, String, Option<Uuid>, Option<Uuid>, bool, Option<NaiveDate>, Option<NaiveDate>, i16, i16,
                Option<NaiveDate>, String) = sqlx::query_as(
            "SELECT sanction_id, eleve_id, origine, alternative_id, structure_id, hors_temps_scolaire, accord_recueilli_le,
                    convention_signee_le, heures_prevues, heures_realisees, attestation_recue_le, etat
               FROM ent_dis_responsabilisation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (
            _sanction,
            eleve,
            origine,
            alternative_id,
            structure,
            hors_temps,
            accord,
            convention,
            prevues,
            realisees,
            attestation,
            etat,
        ) = r;
        let etat = EtatResponsabilisation::parse(&etat).ok_or_else(introuvable)?;
        let ouverte = matches!(
            etat,
            EtatResponsabilisation::Prevue | EtatResponsabilisation::EnCours
        );
        if !ouverte {
            return Err(refus(Refus::TransitionInterdite));
        }
        let date_ok = |d: NaiveDate| d <= jour;
        let (action, evenement): (&str, &str) = match &geste {
            GesteResponsabilisation::Accord { le } => {
                if accord.is_some() || !date_ok(*le) {
                    return Err(refus(Refus::TransitionInterdite));
                }
                let par = if est_mineur(&mut tx, etab, eleve, jour).await? {
                    "eleve_et_representants"
                } else {
                    "eleve"
                };
                sqlx::query("UPDATE ent_dis_responsabilisation SET accord_recueilli_le = $3, accord_par = $4
                              WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(le).bind(par)
                    .execute(&mut *tx).await.map_err(db)?;
                ("responsabilisation_accord", ev::RESPONSABILISATION_ACCORD)
            }
            GesteResponsabilisation::Convention { le } => {
                if structure.is_none() || convention.is_some() || !date_ok(*le) {
                    return Err(refus(Refus::TransitionInterdite));
                }
                sqlx::query("UPDATE ent_dis_responsabilisation SET convention_signee_le = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(le)
                    .execute(&mut *tx).await.map_err(db)?;
                (
                    "responsabilisation_convention",
                    ev::RESPONSABILISATION_CONVENTION,
                )
            }
            GesteResponsabilisation::Commencer => {
                rx::transition_responsabilisation(etat, EtatResponsabilisation::EnCours)
                    .map_err(refus)?;
                let engagement_signe = match alternative_id {
                    Some(a) => {
                        let issue: String = sqlx::query_scalar(
                            "SELECT issue FROM ent_dis_alternative WHERE etablissement_id = $1 AND id = $2")
                            .bind(etab).bind(a).fetch_one(&mut *tx).await.map_err(db)?;
                        issue == "acceptee"
                    }
                    None => false,
                };
                rx::controler_debut(&rx::DebutMesure {
                    origine: OrigineResponsabilisation::parse(&origine)
                        .unwrap_or(OrigineResponsabilisation::Sanction),
                    hors_temps_scolaire: hors_temps,
                    accord_recueilli: accord.is_some(),
                    dans_une_structure: structure.is_some(),
                    convention_signee: convention.is_some(),
                    engagement_signe,
                })
                .map_err(refus)?;
                sqlx::query("UPDATE ent_dis_responsabilisation SET etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id)
                    .execute(&mut *tx).await.map_err(db)?;
                (
                    "responsabilisation_commencee",
                    ev::RESPONSABILISATION_COMMENCEE,
                )
            }
            GesteResponsabilisation::Heures { jour: le, heures } => {
                if etat != EtatResponsabilisation::EnCours || !date_ok(*le) {
                    return Err(refus(Refus::TransitionInterdite));
                }
                let total = rx::pointer(prevues, realisees, *heures).map_err(refus)?;
                sqlx::query(
                    "INSERT INTO ent_dis_responsabilisation_heure (id, etablissement_id, responsabilisation_id, jour, heures,
                                                                   constate_par)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(le).bind(heures).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?;
                sqlx::query("UPDATE ent_dis_responsabilisation SET heures_realisees = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(total)
                    .execute(&mut *tx).await.map_err(db)?;
                ("responsabilisation_heures", ev::RESPONSABILISATION_HEURES)
            }
            GesteResponsabilisation::Attestation { le } => {
                if structure.is_none() || attestation.is_some() || !date_ok(*le) {
                    return Err(refus(Refus::TransitionInterdite));
                }
                sqlx::query("UPDATE ent_dis_responsabilisation SET attestation_recue_le = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(le)
                    .execute(&mut *tx).await.map_err(db)?;
                (
                    "responsabilisation_attestation",
                    ev::RESPONSABILISATION_HEURES,
                )
            }
            GesteResponsabilisation::Realisee => {
                rx::transition_responsabilisation(etat, EtatResponsabilisation::Realisee)
                    .map_err(refus)?;
                // Toutes les heures faites ; dans une structure, l'attestation de la structure reçue.
                if !rx::realisable(prevues, realisees)
                    || (structure.is_some() && attestation.is_none())
                {
                    return Err(refus(Refus::TransitionInterdite));
                }
                sqlx::query("UPDATE ent_dis_responsabilisation SET etat = 'realisee', etat_par = $3, etat_le = now()
                              WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(acteur)
                    .execute(&mut *tx).await.map_err(db)?;
                (
                    "responsabilisation_realisee",
                    ev::RESPONSABILISATION_REALISEE,
                )
            }
            GesteResponsabilisation::NonRealisee { motif } => {
                rx::transition_responsabilisation(etat, EtatResponsabilisation::NonRealisee)
                    .map_err(refus)?;
                let motif = regles::texte(motif, bornes::MOTIF).map_err(refus)?;
                sqlx::query("UPDATE ent_dis_responsabilisation SET etat = 'non_realisee', etat_motif = $3, etat_par = $4,
                                    etat_le = now()
                              WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(&motif).bind(acteur)
                    .execute(&mut *tx).await.map_err(db)?;
                // Retour au décideur (§8.9) : jamais une sanction automatique (R-DS15).
                (
                    "responsabilisation_non_realisee",
                    ev::RESPONSABILISATION_NON_REALISEE,
                )
            }
        };
        journaliser(
            &mut tx,
            etab,
            "responsabilisation",
            id,
            action,
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            evenement,
            id,
            Some(eleve),
            json!({ "responsabilisation_id": id, "geste": action }),
            acteur,
        )
        .await?;
        let v = responsabilisation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Mesure alternative (DIS-184) ────────────────────────────────────────────────────────────────────────

    /// Issue d'une mesure alternative : acceptée (engagement signé), refusée (l'exclusion s'exécute), respectée
    /// (l'effacement avance à la fin de l'année scolaire suivante), non respectée (décision de la direction :
    /// l'exclusion s'exécute).
    pub async fn discipline_issue_alternative_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
        cmd: IssueAlternativeCmd,
    ) -> Result<ExecutionVue, EntDbError> {
        if cmd.issue == IssueAlternative::NonRespectee {
            self.d4_decider(etab, acteur, role).await?;
        } else {
            self.d4_suivre(etab, acteur, role).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let s = lire_sanction(&mut tx, etab, sanction_id, true).await?;
        if !s.notifiee() {
            return Err(refus(Refus::SanctionNonNotifiee));
        }
        let a = alternative_de(&mut tx, etab, s.id, true)
            .await?
            .ok_or(refus(Refus::AlternativeAbsente))?;
        let avant = IssueAlternative::parse(&a.issue).ok_or_else(introuvable)?;
        rx::transition_alternative(avant, cmd.issue).map_err(refus)?;
        let motif = match cmd.issue {
            IssueAlternative::Refusee | IssueAlternative::NonRespectee => Some(
                regles::texte(cmd.motif.as_deref().unwrap_or(""), bornes::MOTIVATION)
                    .map_err(refus)?,
            ),
            _ => {
                regles::texte_facultatif(cmd.motif.as_deref(), bornes::MOTIVATION).map_err(refus)?
            }
        };
        let (action, evenement) = match cmd.issue {
            IssueAlternative::Acceptee => {
                let le = cmd
                    .engagement_signe_le
                    .ok_or(refus(Refus::EngagementNonSigne))?;
                if le > jour || le < s.decision_le {
                    return Err(refus(Refus::DatesExecution));
                }
                let par = if est_mineur(&mut tx, etab, s.eleve_id, jour).await? {
                    "eleve_et_representants"
                } else {
                    "eleve"
                };
                sqlx::query(
                    "UPDATE ent_dis_alternative SET issue = 'acceptee', engagement_signe_le = $3, engagement_signe_par = $4,
                            issue_par = $5, issue_le = now(), issue_motif = $6
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab).bind(a.id).bind(le).bind(par).bind(acteur).bind(&motif)
                .execute(&mut *tx).await.map_err(db)?;
                ("alternative_acceptee", ev::ALTERNATIVE_ACCEPTEE)
            }
            IssueAlternative::Respectee => {
                let faite: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_dis_responsabilisation WHERE etablissement_id = $1 AND alternative_id = $2
                                      AND etat = 'realisee')",
                )
                .bind(etab).bind(a.id).fetch_one(&mut *tx).await.map_err(db)?;
                if !faite {
                    return Err(EntDbError::Refus(
                        RefusMetier::Conflit,
                        "la mesure de responsabilisation de l'alternative n'est pas réalisée",
                    ));
                }
                let efface = rx::echeance_alternative(s.decision_le);
                sqlx::query(
                    "UPDATE ent_dis_alternative SET issue = 'respectee', issue_par = $3, issue_le = now(), efface_prevu_le = $4,
                            issue_motif = $5
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab).bind(a.id).bind(acteur).bind(efface).bind(&motif)
                .execute(&mut *tx).await.map_err(db)?;
                if s.efface_prevu_le.is_some_and(|e| efface < e) {
                    sqlx::query("UPDATE ent_dis_sanction SET efface_prevu_le = $3 WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab).bind(s.id).bind(efface)
                        .execute(&mut *tx).await.map_err(db)?;
                }
                ("alternative_respectee", ev::ALTERNATIVE_RESPECTEE)
            }
            IssueAlternative::Refusee | IssueAlternative::NonRespectee => {
                let code = cmd.issue.code();
                sqlx::query(
                    "UPDATE ent_dis_alternative SET issue = $3, issue_par = $4, issue_le = now(), issue_motif = $5
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab).bind(a.id).bind(code).bind(acteur).bind(&motif)
                .execute(&mut *tx).await.map_err(db)?;
                // La mesure de l'alternative encore ouverte cesse ; l'exclusion initiale s'exécute (R511-13 III).
                sqlx::query(
                    "UPDATE ent_dis_responsabilisation SET etat = 'annulee', etat_motif = 'Mesure alternative close.',
                            etat_par = $3, etat_le = now()
                      WHERE etablissement_id = $1 AND alternative_id = $2 AND etat IN ('prevue', 'en_cours')",
                )
                .bind(etab).bind(a.id).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?;
                let debut = match cmd.debut {
                    Some(d) => {
                        rx::controler_debut_execution(d, jour).map_err(refus)?;
                        d
                    }
                    None => s.debut.unwrap_or(jour).max(jour),
                };
                let jours = programmer_jours(
                    &mut tx,
                    etab,
                    s.id,
                    debut,
                    s.jours_fermes(),
                    "reprogrammation",
                    None,
                )
                .await?;
                publier(
                    &mut tx,
                    etab,
                    ev::EXECUTION_PROGRAMMEE,
                    s.id,
                    Some(s.eleve_id),
                    json!({ "sanction_id": s.id, "origine": "reprogrammation", "jours": jours.len(),
                                "debut": jours.first().map(|d| d.to_string()),
                                "fin": jours.last().map(|d| d.to_string()) }),
                    acteur,
                )
                .await?;
                if cmd.issue == IssueAlternative::Refusee {
                    ("alternative_refusee", ev::ALTERNATIVE_REFUSEE)
                } else {
                    ("alternative_non_respectee", ev::ALTERNATIVE_NON_RESPECTEE)
                }
            }
            IssueAlternative::Proposee => return Err(refus(Refus::TransitionInterdite)),
        };
        journaliser(
            &mut tx,
            etab,
            "alternative",
            a.id,
            action,
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            evenement,
            a.id,
            Some(s.eleve_id),
            json!({ "alternative_id": a.id, "sanction_id": s.id, "issue": cmd.issue.code(),
                        "famille": cmd.issue == IssueAlternative::Respectee }),
            acteur,
        )
        .await?;
        reconcilier_tx(&mut tx, etab, s.eleve_id, acteur).await?;
        let v = execution_de(&mut tx, etab, s.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Sursis (DIS-185, DIS-186) ───────────────────────────────────────────────────────────────────────────

    /// Révoque le sursis d'une sanction (DIS-185) : décision **nouvelle** du chef d'établissement après une **autre**
    /// procédure contre le même élève, dont la défense est close (R-DS13) ; faits commis pendant la durée de
    /// révocabilité et passibles d'un niveau égal ou supérieur ; plafond de huit jours d'exclusion cumulés.
    pub async fn discipline_revoquer_sursis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
        cmd: RevoquerSursis,
    ) -> Result<ExecutionVue, EntDbError> {
        self.d4_decider(etab, acteur, role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::SanctionsPrononcer)
            .await?;
        let motivation = rx::motivation(&cmd.motivation).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let s = lire_sanction(&mut tx, etab, sanction_id, true).await?;
        // La nouvelle procédure : même élève, défense close (délai écoulé après la notification effective).
        let p: Option<(Uuid, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT eleve_id, instance, etat, decision_possible_le FROM ent_dis_procedure
              WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(cmd.procedure_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (p_eleve, instance, p_etat, possible) = p.ok_or_else(introuvable)?;
        if p_eleve != s.eleve_id {
            return Err(refus(Refus::EleveNonImplique));
        }
        if instance != "chef" {
            return Err(refus(Refus::HorsCompetence));
        }
        if matches!(p_etat.as_str(), "abandonnee" | "classee" | "suspendue")
            || possible.is_none_or(|d| d > jour)
        {
            return Err(refus(Refus::DecisionImpossible));
        }
        // Contre-revue D4 (M1) : jour de l'établissement (son fuseau), jamais un fuseau écrit en dur.
        let faits_le: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max((i.survenu_le AT TIME ZONE coalesce((SELECT fuseau FROM public.ent_etablissement_parametre
                                                              WHERE etablissement_id = $1), 'Europe/Paris'))::date)
               FROM ent_dis_procedure_incident pi
               JOIN ent_dis_incident i ON i.etablissement_id = pi.etablissement_id AND i.id = pi.incident_id
              WHERE pi.etablissement_id = $1 AND pi.procedure_id = $2 AND pi.active",
        )
        .bind(etab)
        .bind(cmd.procedure_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let faits_le = faits_le.ok_or(refus(Refus::DecisionImpossible))?;
        // Contre-revue D4 (M1) : le sursis ne se révoque que pour des faits commis **pendant** la durée de
        // révocabilité (R511-13-1), qui court de la décision : des faits antérieurs à la sanction révoquée, même
        // poursuivis plus tard, ne la révoquent pas.
        if faits_le < s.decision_le {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "les faits de la nouvelle procédure sont antérieurs à la sanction dont le sursis serait révoqué",
            ));
        }
        // Nouvelle sanction (facultative) : de cette procédure, non annulée ; elle fixe le plancher du niveau.
        let mut niveau = cmd.niveau_nouveaux_faits;
        let mut jours_nouvelle = 0i16;
        if let Some(ns) = cmd.nouvelle_sanction_id {
            let n = lire_sanction(&mut tx, etab, ns, false).await?;
            if n.procedure_id != cmd.procedure_id
                || !matches!(n.etat.as_str(), "prononcee" | "notifiee")
            {
                return Err(refus(Refus::TransitionInterdite));
            }
            if n.categorie().rang() > niveau.rang() {
                niveau = n.categorie();
            }
            if n.categorie().exclusion_temporaire() {
                jours_nouvelle = if n.notifiee() && !n.alternative_proposee {
                    jours_actifs(&mut tx, etab, n.id).await?
                } else {
                    n.jours_fermes()
                };
            }
        }
        let deja = revocation_active(&mut tx, etab, s.id).await?.is_some();
        let jours_revoques = if s.categorie().exclusion_temporaire() {
            s.jours_avec_sursis()
        } else {
            0
        };
        let jours_deja = jours_actifs(&mut tx, etab, s.id).await? + jours_nouvelle;
        rx::controler_revocation(&rx::Revocation {
            categorie_revoquee: s.categorie(),
            sursis: s.sursis(),
            notifiee: s.notifiee(),
            deja_revoque: deja,
            revocable_jusqu_au: s.revocable_jusqu_au,
            faits_le,
            niveau_nouveaux_faits: niveau,
            par_le_chef: true,
            meme_procedure: cmd.procedure_id == s.procedure_id,
            jours_deja,
            jours_revoques,
        })
        .map_err(refus)?;
        let debut = if jours_revoques > 0 {
            let d = cmd.debut.ok_or(refus(Refus::DatesExecution))?;
            rx::controler_debut_execution(d, jour).map_err(refus)?;
            Some(d)
        } else {
            None
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_sursis_revocation (id, etablissement_id, sanction_id, eleve_id, procedure_id,
                                                    nouvelle_sanction_id, niveau_nouveaux_faits, faits_le, jours_revoques,
                                                    debut, motivation, decidee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(s.eleve_id)
        .bind(cmd.procedure_id)
        .bind(cmd.nouvelle_sanction_id)
        .bind(niveau.code())
        .bind(faits_le)
        .bind((jours_revoques > 0).then_some(jours_revoques))
        .bind(debut)
        .bind(&motivation)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(d) = debut {
            programmer_jours(
                &mut tx,
                etab,
                s.id,
                d,
                jours_revoques,
                "revocation",
                Some(id),
            )
            .await?;
        }
        journaliser(
            &mut tx,
            etab,
            "revocation",
            id,
            "sursis_revoque",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(&mut tx, etab, ev::SURSIS_REVOQUE, s.id, Some(s.eleve_id),
                json!({ "revocation_id": id, "sanction_id": s.id, "procedure_id": cmd.procedure_id,
                        "jours": jours_revoques, "debut": debut.map(|d| d.to_string()), "famille": true }), acteur).await?;
        reconcilier_tx(&mut tx, etab, s.eleve_id, acteur).await?;
        let v = execution_de(&mut tx, etab, s.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Suspension conservatoire de l'accès (DIS-284, R421-12-1) ────────────────────────────────────────────

    pub async fn discipline_suspendre_acces_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: SuspendreAcces,
    ) -> Result<SuspensionVue, EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineMesuresConservatoires)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        rx::controler_suspension(cmd.debut, cmd.fin, jour).map_err(refus)?;
        if cmd.saisine_dasen_le.is_some_and(|d| d > jour) {
            return Err(refus(Refus::DateFuture));
        }
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(cmd.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let personne = match (cmd.qualite, cmd.personne_id) {
            (QualiteSuspendu::Eleve, None) => None,
            (QualiteSuspendu::Parent, Some(p)) => {
                // Le parent est lié à l'élève (lien actif) : la suspension vise un responsable, jamais un tiers.
                let lie: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND eleve_id = $2
                                      AND personne_id = $3)",
                )
                .bind(etab)
                .bind(cmd.eleve_id)
                .bind(p)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !lie {
                    return Err(introuvable());
                }
                Some(p)
            }
            _ => return Err(refus(Refus::ImpliqueMalForme)),
        };
        let id = Uuid::new_v4();
        let v: SuspensionVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_suspension_acces (id, etablissement_id, qualite, eleve_id, personne_id, debut, fin,
                                                   motif_code, saisine_dasen_le, decidee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING {COLONNES_SUSPENSION}"
        ))
        .bind(id)
        .bind(etab)
        .bind(cmd.qualite.code())
        .bind(cmd.eleve_id)
        .bind(personne)
        .bind(cmd.debut)
        .bind(cmd.fin)
        .bind(cmd.motif.code())
        .bind(cmd.saisine_dasen_le)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "suspension_acces",
            id,
            "suspension_acces",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.motif.code()),
        )
        .await?;
        publier(&mut tx, etab, ev::SUSPENSION_ACCES, id, Some(cmd.eleve_id),
                json!({ "suspension_id": id, "qualite": cmd.qualite.code(), "debut": cmd.debut.to_string(),
                        "fin": cmd.fin.to_string() }), acteur).await?;
        reconcilier_tx(&mut tx, etab, cmd.eleve_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Suspensions encore en cours (non levées, fin non dépassée) : même droit que la suspension elle-même.
    pub async fn discipline_suspensions_en_cours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SuspensionVue>, EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineMesuresConservatoires)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let v = sqlx::query_as(&format!(
            "SELECT {COLONNES_SUSPENSION} FROM ent_dis_suspension_acces
              WHERE etablissement_id = $1 AND levee_le IS NULL AND fin >= $2
              ORDER BY debut, id"
        ))
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Date la saisine du DASEN (une fois) ou lève la suspension.
    pub async fn discipline_suspension_geste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        saisine_dasen_le: Option<NaiveDate>,
        lever: bool,
    ) -> Result<SuspensionVue, EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineMesuresConservatoires)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        if saisine_dasen_le.is_some_and(|d| d > jour) {
            return Err(refus(Refus::DateFuture));
        }
        let v: SuspensionVue = sqlx::query_as(&format!(
            "UPDATE ent_dis_suspension_acces
                SET saisine_dasen_le = COALESCE(saisine_dasen_le, $3),
                    levee_le = CASE WHEN $4 THEN now() ELSE levee_le END,
                    levee_par = CASE WHEN $4 THEN $5 ELSE levee_par END
              WHERE etablissement_id = $1 AND id = $2 AND levee_le IS NULL
              RETURNING {COLONNES_SUSPENSION}"
        ))
        .bind(etab)
        .bind(id)
        .bind(saisine_dasen_le)
        .bind(lever)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(refus(Refus::TransitionInterdite))?;
        journaliser(
            &mut tx,
            etab,
            "suspension_acces",
            id,
            if lever {
                "suspension_levee"
            } else {
                "saisine_dasen"
            },
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        if lever {
            publier(
                &mut tx,
                etab,
                ev::SUSPENSION_ACCES_LEVEE,
                id,
                Some(v.eleve_id),
                json!({ "suspension_id": id }),
                acteur,
            )
            .await?;
        }
        reconcilier_tx(&mut tx, etab, v.eleve_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Accueil des exclus de la classe (DIS-181, DIS-287) ──────────────────────────────────────────────────

    /// Crée une séance d'accueil des exclus de la classe : même objet que la séance de retenue (salle réservée,
    /// surveillant, capacité), d'usage `accueil_exclusion`.
    pub async fn discipline_creer_seance_accueil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: NouvelleSeance,
    ) -> Result<SeanceAccueil, EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let s = self.d2_valider_seance(&s, jour)?;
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
            .d2_inserer_seance_tx(&mut tx, etab, acteur, None, &s, "accueil_exclusion")
            .await?
            .ok_or_else(|| refus(Refus::SalleOccupee))?;
        let v = seance_accueil(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Séances d'accueil d'une période (au plus 31 jours).
    pub async fn discipline_seances_accueil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceAccueil>, EntDbError> {
        let gestion = self
            .d4_a(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?;
        if !gestion {
            self.d4_suivre(etab, acteur, role).await?;
        }
        if au < du || (au - du).num_days() > 31 {
            return Err(refus(Refus::SeanceMalFormee));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "{SELECT_SEANCE_ACCUEIL} AND jour BETWEEN $2 AND $3 ORDER BY debut, id"
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Accueille un élève exclu de la classe sur une séance (DIS-181) : la sanction est une exclusion de la classe dont
    /// l'état attendu couvre le jour de la séance ; capacité respectée.
    pub async fn discipline_affecter_accueil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        sanction_id: Uuid,
        travail_prevu: bool,
    ) -> Result<ListeAccueil, EntDbError> {
        if !(self
            .d4_a(etab, acteur, role, Action::DisciplineRetenuesGerer)
            .await?
            || self
                .d4_a(etab, acteur, role, Action::DisciplineExecutionSuivre)
                .await?)
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT 1 FROM ent_dis_retenue_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(seance_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let seance = seance_accueil(&mut tx, etab, seance_id).await?;
        if seance.etat != "planifiee" || seance.accueillis >= seance.capacite as i64 {
            return Err(refus(Refus::SeanceAccueilInvalide));
        }
        let s = lire_sanction(&mut tx, etab, sanction_id, false).await?;
        let couvre: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_dis_etat_attendu WHERE etablissement_id = $1 AND source_type = 'sanction'
                              AND source_id = $2 AND etat = 'exclu_classe' AND annule_le IS NULL
                              AND debut <= $3 AND fin >= $3)",
        )
        .bind(etab)
        .bind(s.id)
        .bind(seance.jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !couvre {
            return Err(refus(Refus::SeanceAccueilInvalide));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_dis_accueil_exclusion (id, etablissement_id, seance_id, sanction_id, eleve_id, travail_prevu,
                                                    affecte_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(seance.id)
        .bind(s.id)
        .bind(s.eleve_id)
        .bind(travail_prevu)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.code().as_deref() == Some("23505") {
                return Err(refus(Refus::DejaAffectee));
            }
        }
        r.map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "accueil_exclusion",
            id,
            "accueil_planifie",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::ACCUEIL_EXCLUSION_PLANIFIE,
            id,
            Some(s.eleve_id),
            json!({ "accueil_id": id, "seance_id": seance.id, "sanction_id": s.id }),
            acteur,
        )
        .await?;
        let v = liste_accueil(&mut tx, etab, seance.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Liste de la séance d'accueil, pour son surveillant ou la vie scolaire : élèves, classe, travail ; **sans motif**.
    pub async fn discipline_liste_accueil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<ListeAccueil, EntDbError> {
        self.d4_staff(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = liste_accueil(&mut tx, etab, seance_id).await?;
        tx.commit().await.map_err(db)?;
        if v.seance.surveillant_user_id != Some(acteur)
            && !self
                .d4_a(etab, acteur, role, Action::DisciplineRetenuesGerer)
                .await?
            && !self
                .d4_a(etab, acteur, role, Action::DisciplineExecutionSuivre)
                .await?
        {
            return Err(interdit());
        }
        Ok(v)
    }

    /// Pointe la présence d'un élève accueilli (surveillant de la séance ou vie scolaire). L'absence relève de
    /// l'assiduité, jamais d'une nouvelle punition (R-DS15).
    pub async fn discipline_pointer_accueil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        accueil_id: Uuid,
        presence: PresenceAccueil,
    ) -> Result<ListeAccueil, EntDbError> {
        self.d4_staff(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (seance_id, eleve, surveillant): (Uuid, Uuid, Option<Uuid>) = sqlx::query_as(
            "SELECT a.seance_id, a.eleve_id, s.surveillant_user_id FROM ent_dis_accueil_exclusion a
               JOIN ent_dis_retenue_seance s ON s.etablissement_id = a.etablissement_id AND s.id = a.seance_id
              WHERE a.etablissement_id = $1 AND a.id = $2 AND a.annule_le IS NULL",
        )
        .bind(etab)
        .bind(accueil_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if surveillant != Some(acteur)
            && !self
                .d4_a(etab, acteur, role, Action::DisciplineRetenuesGerer)
                .await?
            && !self
                .d4_a(etab, acteur, role, Action::DisciplineExecutionSuivre)
                .await?
        {
            return Err(interdit());
        }
        let n = sqlx::query(
            "UPDATE ent_dis_accueil_exclusion SET presence = $3, pointe_par = $4, pointe_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND pointe_le IS NULL",
        )
        .bind(etab)
        .bind(accueil_id)
        .bind(presence.code())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus(Refus::DejaRendu));
        }
        journaliser(
            &mut tx,
            etab,
            "accueil_exclusion",
            accueil_id,
            "accueil_pointe",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::ACCUEIL_EXCLUSION_POINTE,
            accueil_id,
            Some(eleve),
            json!({ "accueil_id": accueil_id, "presence": presence.code() }),
            acteur,
        )
        .await?;
        let v = liste_accueil(&mut tx, etab, seance_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Accueil de l'établissement : liste du jour, remise (DIS-279, DIS-296, DIS-297, DIS-323) ─────────────

    /// Liste du jour de l'accueil : élèves dont l'accès est interdit aujourd'hui et parents dont l'accès est suspendu,
    /// **sans motif ni date de fin** ; la lecture est journalisée.
    pub async fn discipline_liste_du_jour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ListeDuJour, EntDbError> {
        self.d4_exiger(etab, acteur, role, Action::DisciplineElevesRemettre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let eleves: Vec<PersonneInterdite> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.classe FROM ent_eleve e
              WHERE e.etablissement_id = $1
                AND EXISTS (SELECT 1 FROM ent_dis_etats_attendus($1, $2) x WHERE x.eleve_id = e.id AND x.acces_interdit)
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let parents: Vec<PersonneInterdite> = sqlx::query_as(
            "SELECT DISTINCT p.id, p.nom, p.prenom, NULL::text AS classe FROM ent_dis_suspension_acces s
               JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.personne_id
              WHERE s.etablissement_id = $1 AND s.qualite = 'parent' AND s.levee_le IS NULL
                AND s.debut <= $2 AND s.fin >= $2
              ORDER BY p.nom, p.prenom, p.id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            ev::LISTE_ACCUEIL_LUE,
            etab,
            None,
            json!({ "jour": jour.to_string(), "eleves": eleves.len(), "parents": parents.len() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ListeDuJour {
            jour,
            eleves,
            parents,
        })
    }

    /// Remet un élève (exclu, sous mesure conservatoire ou accès suspendu) à une personne que la règle de remise de
    /// l'ENT autorise aujourd'hui (R-DS41, même point d'entrée que l'internat) ; un élève majeur peut partir seul.
    pub async fn discipline_remettre_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: RemettreEleve,
    ) -> Result<RemiseVue, EntDbError> {
        if cmd.motif == MotifRemiseEleve::RetourAnticipe {
            // Retour anticipé d'un séjour : mesure de sûreté décidée par la direction (DIS-297).
            self.d4_exiger(etab, acteur, role, Action::DisciplineMesuresConservatoires)
                .await?;
        } else {
            self.d4_exiger(etab, acteur, role, Action::DisciplineElevesRemettre)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(cmd.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        // Source : l'état qui fonde la remise aujourd'hui (aucun pour un retour anticipé).
        let (source_type, source_id) = match cmd.motif {
            MotifRemiseEleve::RetourAnticipe => {
                let sortie = cmd.sortie_id.ok_or(refus(Refus::ImpliqueMalForme))?;
                let participe: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2
                                      AND eleve_id = $3)",
                )
                .bind(etab)
                .bind(sortie)
                .bind(cmd.eleve_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !participe {
                    return Err(introuvable());
                }
                (None, None)
            }
            m => {
                if cmd.sortie_id.is_some() {
                    return Err(refus(Refus::ImpliqueMalForme));
                }
                let source = match m {
                    MotifRemiseEleve::MesureConservatoire => "mesure_conservatoire",
                    MotifRemiseEleve::SuspensionAcces => "suspension_acces",
                    _ => "sanction",
                };
                let s: Option<(String, Uuid)> = sqlx::query_as(
                    "SELECT source_type, source_id FROM ent_dis_etat_attendu
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND annule_le IS NULL AND debut <= $3 AND fin >= $3
                        AND source_type = $4
                      ORDER BY debut DESC, id LIMIT 1",
                )
                .bind(etab)
                .bind(cmd.eleve_id)
                .bind(jour)
                .bind(source)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (t, i) = s.ok_or(refus(Refus::PasDExclusion))?;
                (Some(t), Some(i))
            }
        };
        let seul = match cmd.personne_id {
            Some(p) => {
                if !crate::internat_sorties::personne_peut_prendre_l_eleve_tx(
                    &mut tx,
                    etab,
                    cmd.eleve_id,
                    p,
                    jour,
                )
                .await?
                {
                    // Refus tracé (sans contenu) : la tentative compte autant que la remise.
                    journaliser(
                        &mut tx,
                        etab,
                        "remise_eleve",
                        cmd.eleve_id,
                        "remise_refusee",
                        Some(acteur),
                        Origine::Ecran,
                        None,
                    )
                    .await?;
                    tx.commit().await.map_err(db)?;
                    return Err(refus(Refus::RemiseRefusee));
                }
                false
            }
            None => {
                if est_mineur(&mut tx, etab, cmd.eleve_id, jour).await? {
                    return Err(refus(Refus::RemiseRefusee));
                }
                true
            }
        };
        let id = Uuid::new_v4();
        let v: RemiseVue = sqlx::query_as(
            "INSERT INTO ent_dis_remise_eleve (id, etablissement_id, eleve_id, motif, source_type, source_id, sortie_id,
                                               remis_a_personne_id, seul_majeur, remis_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             RETURNING id, eleve_id, motif, source_type, source_id, sortie_id, remis_a_personne_id, seul_majeur, remis_le",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.eleve_id)
        .bind(cmd.motif.code())
        .bind(&source_type)
        .bind(source_id)
        .bind(cmd.sortie_id)
        .bind(cmd.personne_id)
        .bind(seul)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "remise_eleve",
            id,
            "eleve_remis",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.motif.code()),
        )
        .await?;
        let evenement = if cmd.motif == MotifRemiseEleve::RetourAnticipe {
            ev::RETOUR_ANTICIPE
        } else {
            ev::ELEVE_REMIS
        };
        publier(&mut tx, etab, evenement, id, Some(cmd.eleve_id),
                json!({ "remise_id": id, "motif": cmd.motif.code(), "sortie_id": cmd.sortie_id, "seul_majeur": seul }),
                acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Tâche quotidienne (DIS-186) ─────────────────────────────────────────────────────────────────────────

    /// Tâche quotidienne d'un établissement : jours d'exclusion passés marqués exécutés ; sursis arrivés à échéance
    /// rappelés une fois au décideur (DIS-186 ; la sanction reste au dossier selon R511-13 IV). Idempotente.
    pub async fn discipline_execution_quotidienne(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<RapportExecution, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_dis_sanction_jour j SET executee = true
               FROM ent_dis_sanction s
              WHERE j.etablissement_id = $1 AND j.jour < $2 AND NOT j.executee AND j.annule_le IS NULL
                AND s.etablissement_id = j.etablissement_id AND s.id = j.sanction_id AND s.etat = 'notifiee'",
        )
        .bind(etab)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let echus: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT s.id, s.eleve_id FROM ent_dis_sanction s
              WHERE s.etablissement_id = $1 AND s.etat = 'notifiee' AND s.sursis <> 'aucun' AND s.revocable_jusqu_au < $2
                AND NOT EXISTS (SELECT 1 FROM ent_dis_sursis_revocation v WHERE v.etablissement_id = s.etablissement_id
                                  AND v.sanction_id = s.id AND v.annulee_le IS NULL)
                AND NOT EXISTS (SELECT 1 FROM ent_dis_journal j WHERE j.etablissement_id = s.etablissement_id
                                  AND j.objet_type = 'sanction' AND j.objet_id = s.id AND j.action = 'sursis_echu')
              ORDER BY s.id FOR UPDATE OF s",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let systeme = Uuid::nil();
        for (sid, eleve) in &echus {
            journaliser(
                &mut tx,
                etab,
                "sanction",
                *sid,
                "sursis_echu",
                None,
                Origine::Systeme,
                None,
            )
            .await?;
            publier(
                &mut tx,
                etab,
                ev::SURSIS_ECHU,
                *sid,
                Some(*eleve),
                json!({ "sanction_id": sid }),
                systeme,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RapportExecution {
            jours_executes: n,
            sursis_echus: echus.into_iter().map(|e| e.0).collect(),
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Assemblage des vues
// ---------------------------------------------------------------------------------------------------------------

async fn responsabilisation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ResponsabilisationVue, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_RESPONSABILISATION} WHERE r.etablissement_id = $1 AND r.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn execution_de(
    conn: &mut PgConnection,
    etab: Uuid,
    sanction_id: Uuid,
) -> Result<ExecutionVue, EntDbError> {
    let s = lire_sanction(conn, etab, sanction_id, false).await?;
    let jour = aujourdhui(conn, etab).await?;
    let jours = sqlx::query_as(
        "SELECT jour, origine, executee, annule_le IS NOT NULL AS annule FROM ent_dis_sanction_jour
          WHERE etablissement_id = $1 AND sanction_id = $2 ORDER BY jour",
    )
    .bind(etab)
    .bind(s.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let alternative = alternative_de(conn, etab, s.id, false).await?;
    let responsabilisations = sqlx::query_as(&format!(
        "{SELECT_RESPONSABILISATION} WHERE r.etablissement_id = $1 AND r.sanction_id = $2 ORDER BY r.cree_le, r.id"
    ))
    .bind(etab)
    .bind(s.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let revocation = revocation_active(conn, etab, s.id).await?;
    let etats_attendus = sqlx::query_as(
        "SELECT id, eleve_id, source_type, source_id, etat, service, debut, fin, situation_id, continuite_id
           FROM ent_dis_etat_attendu
          WHERE etablissement_id = $1 AND source_type = 'sanction' AND source_id = $2 AND annule_le IS NULL
          ORDER BY debut, id",
    )
    .bind(etab)
    .bind(s.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(ExecutionVue {
        sanction_id: s.id,
        numero: s.numero.clone(),
        eleve_id: s.eleve_id,
        categorie: s.categorie.clone(),
        etat: s.etat.clone(),
        sursis: s.sursis.clone(),
        revocable_jusqu_au: s.revocable_jusqu_au,
        sursis_echu: s
            .revocable_jusqu_au
            .is_some_and(|r| rx::sursis_echu(r, jour))
            && revocation.is_none(),
        jours_fermes: s.jours_fermes(),
        jours_avec_sursis: s.jours_avec_sursis(),
        jours,
        alternative,
        responsabilisations,
        revocation,
        etats_attendus,
    })
}

const SELECT_SEANCE_ACCUEIL: &str = "SELECT * FROM (
    SELECT s.id, s.etablissement_id,
           (s.debut AT TIME ZONE coalesce((SELECT fuseau FROM ent_etablissement_parametre p
                                            WHERE p.etablissement_id = s.etablissement_id), 'Europe/Paris'))::date AS jour,
           s.debut, s.fin, coalesce(sa.libelle, s.lieu_texte) AS lieu, s.surveillant_user_id, s.capacite,
           (SELECT count(*) FROM ent_dis_accueil_exclusion a
             WHERE a.etablissement_id = s.etablissement_id AND a.seance_id = s.id AND a.annule_le IS NULL) AS accueillis,
           s.etat
      FROM ent_dis_retenue_seance s
      LEFT JOIN ent_salle sa ON sa.etablissement_id = s.etablissement_id AND sa.id = s.salle_id
     WHERE s.usage = 'accueil_exclusion') x
  WHERE x.etablissement_id = $1";

async fn seance_accueil(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<SeanceAccueil, EntDbError> {
    sqlx::query_as(&format!("{SELECT_SEANCE_ACCUEIL} AND x.id = $2"))
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn liste_accueil(
    conn: &mut PgConnection,
    etab: Uuid,
    seance_id: Uuid,
) -> Result<ListeAccueil, EntDbError> {
    let seance = seance_accueil(conn, etab, seance_id).await?;
    let eleves = sqlx::query_as(
        "SELECT a.id, a.eleve_id, (e.nom || ' ' || e.prenom) AS eleve_nom, e.classe, a.travail_prevu, a.presence
           FROM ent_dis_accueil_exclusion a
           JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
          WHERE a.etablissement_id = $1 AND a.seance_id = $2 AND a.annule_le IS NULL
          ORDER BY e.nom, e.prenom, a.id",
    )
    .bind(etab)
    .bind(seance_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(ListeAccueil { seance, eleves })
}
