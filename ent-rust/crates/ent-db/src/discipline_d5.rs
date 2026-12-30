//! Socle 13, lot D5 « conseil de discipline (EPLE) » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §5.2
//! RG-18 à RG-31, §8.10, §12, §19.6 DIS-187 à DIS-210 ; migration 2267). Règles pures : `ent_discipline::conseil`.
//!
//! Ce que porte ce module :
//! - **saisine** du conseil pour une procédure engagée (DIS-200) ; la décision du chef seul est alors refusée ;
//! - **membres** du conseil (titulaires, suppléants, mandats datés ; R511-20) ;
//! - **séances** (date, lieu, délocalisation, conseil départemental ; DIS-200, DIS-205), procédures inscrites ;
//! - **composition** arrêtée par séance : quatorze sièges, suppléants, **déports** proposés par le serveur
//!   (parent de l'élève, élève sous procédure ou exclu, auteur de la demande, victime ou témoin ; D511-34) ou déclarés ;
//! - **convocations** (pièces de D3 portant leur séance) : parties par recommandé ou remise contre signature, membres
//!   et témoins par tout moyen ; délai de cinq jours contrôlé sur la date retenue à l'ouverture (D511-31) ;
//! - **séance** : présences et quorum, report sous cinq à dix jours faute de quorum (seconde réunion sans quorum),
//!   report à la demande de la famille, annulation (D511-35, DIS-210) ; auditions ; **votes à bulletin secret**
//!   (comptes seulement, voix prépondérante ; D511-41, R-DS24) ; **décision** (sanction de toute l'échelle, ou aucune)
//!   **notifiée le jour même par recommandé** (D511-42) ; clôture, **procès-verbal** signé du président et du
//!   secrétaire, **copie au recteur** sous cinq jours ;
//! - **accès des membres** au dossier, en lecture, jusqu'à deux jours après la séance, tracé (DIS-204) ;
//! - **recours** (appel au recteur sous huit jours, non suspensif ; gracieux ou hiérarchique contre le chef) : gel
//!   automatique du dossier (D7), issue (confirmée, réformée, annulée, irrecevable, désistement) et ses effets,
//!   **dossier d'appel** exporté (DIS-187 à DIS-189) ; exclusion définitive : autorité informée (DIS-191).
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; journal du socle et événements dans la transaction du
//! fait. Aucun contrôle de rôle codé en dur hors du profil direction exigé pour décider (comme D0 à D7).

use crate::discipline_d1::{annee_scolaire, journaliser, prochain_numero, publier};
use crate::discipline_d3::{
    self as d3, changer_etat, controler_texte_famille, emettre_tx, emettre_tx_seance, incidents_de,
    inserer_destinataire, jour_local, lire_procedure, AlerteDecision, Decision, ExemplaireVue,
    PieceVue, ProcRow, SanctionVue, COLONNES_SANCTION, SELECT_EXEMPLAIRE,
};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::conseil::{self as rc, bornes, Comptes, SiegeVacant};
use ent_discipline::evenements as ev;
use ent_discipline::procedures::{self as rp, GesteProcedure};
use ent_discipline::regles::{self, Refus};
use ent_discipline::{
    AuteurRecours, CadreProcedure, CategorieSanction, EtatProcedure, EtatSeance, FormationConseil,
    InstanceSeance, IssueRecours, ModeRemise, MotifDeport, NaturePieceProcedure, NatureRecours,
    Origine, QualiteAudition, QualiteDestinataire, QualiteMembre, ServiceAnnexe, Sursis,
};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

// ---------------------------------------------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------------------------------------------

pub(crate) fn refus(r: Refus) -> EntDbError {
    use Refus::*;
    match r {
        SeanceFigee
        | SeanceNonOuverte
        | ProcedureHorsSeance
        | ProcedureNonSaisie
        | CompositionIncomplete
        | ConvocationTardive
        | QuorumNonAtteint
        | PropositionNonAdoptee
        | PvSigne
        | PvNonSigne
        | RecoursTranche
        | ConseilConsultatif
        | MembreEnDouble
        | SeanceAVenir
        | SiegesDepasses
        | ProceduresEnAttente
        | InstancePublique
        | AvisManquant
        | AvisDejaRendu
        | ConseilDecisionnel => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        NonMembre | AccesMembreClos => EntDbError::Refus(RefusMetier::Interdit, r.message()),
        _ => d3::refus(r),
    }
}

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

pub(crate) async fn aujourdhui(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Profil de l'établissement pour le conseil (préréglage public : cinq jours calendaires, EPLE).
#[derive(Debug, Clone)]
pub(crate) struct ProfilConseil {
    pub(crate) cadre: CadreProcedure,
    pub(crate) delai: i64,
    pub(crate) jours_mode: String,
    pub(crate) recours_interne: bool,
}

impl ProfilConseil {
    /// Privé (lot D6) : conseil consultatif du règlement intérieur, la décision est un acte distinct du chef.
    pub(crate) fn prive(&self) -> bool {
        matches!(
            self.cadre,
            CadreProcedure::PriveSousContrat | CadreProcedure::PriveHorsContrat
        )
    }
    /// Calendrier du délai de convocation : calendaire dans le public (D511-31), celui du règlement dans le privé
    /// (jours ouvrables ou ouvrés, S-1302).
    pub(crate) fn compte(&self) -> fn(NaiveDate) -> bool {
        if self.prive() {
            d3::calendrier(&self.jours_mode)
        } else {
            rc::tous_les_jours
        }
    }
}

pub(crate) async fn profil_conseil(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ProfilConseil, EntDbError> {
    let p: Option<(String, i16, String, bool)> = sqlx::query_as(
        "SELECT cadre, delai_convocation_jours, jours_mode, recours_interne FROM ent_dis_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let cadre_fiche = crate::discipline_d1::cadre_de_la_fiche(conn, etab).await?;
    Ok(match p {
        Some((c, d, j, r)) => ProfilConseil {
            cadre: CadreProcedure::parse(&c).unwrap_or(CadreProcedure::Eple),
            delai: (d as i64).max(rc::CONVOCATION_JOURS),
            jours_mode: j,
            recours_interne: r,
        },
        None => ProfilConseil {
            cadre: CadreProcedure::parse(&cadre_fiche).unwrap_or(CadreProcedure::Eple),
            delai: rc::CONVOCATION_JOURS,
            jours_mode: "ouvrables".into(),
            recours_interne: false,
        },
    })
}

/// Un conseil existe dans le public (décisionnaire) et dans le privé (consultatif, lot D6) ; jamais au premier degré.
fn exiger_conseil(pc: &ProfilConseil) -> Result<(), EntDbError> {
    if pc.cadre == CadreProcedure::PremierDegre {
        Err(refus(Refus::HorsCompetence))
    } else {
        Ok(())
    }
}

/// Composition complète d'une séance : la grille du code dans le public (quatorze sièges), celle du règlement
/// intérieur dans le privé (au moins un président et deux autres membres qui siègent).
pub(crate) fn composition_complete(pc: &ProfilConseil, s: &SeanceVue, sg: &[SiegeVue]) -> bool {
    let siegeant: Vec<&SiegeVue> = sg.iter().filter(|x| x.deport_motif.is_none()).collect();
    if pc.prive() {
        rc::composition_privee_complete(
            siegeant.len(),
            siegeant
                .iter()
                .any(|x| x.qualite == QualiteMembre::President.code()),
        )
    } else {
        !sg.is_empty() && rc::sieges_vacants(s.formation(), &pourvus(sg)).is_empty()
    }
}

/// Quorum d'une séance : la majorité des quatorze membres (public), des membres appelés qui siègent (privé).
pub(crate) fn quorum_seance(pc: &ProfilConseil, s: &SeanceVue, sg: &[SiegeVue]) -> u8 {
    if pc.prive() {
        rc::quorum_prive(sg.iter().filter(|x| x.deport_motif.is_none()).count())
    } else {
        rc::quorum(s.formation())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Vues et commandes
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MembreVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub qualite: String,
    pub titulaire: bool,
    pub suppleant_de: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

const SELECT_MEMBRE: &str =
    "SELECT m.id, m.user_id, u.display_name AS nom, m.qualite, m.titulaire, m.suppleant_de, \
    m.debut, m.fin FROM ent_dis_instance_membre m LEFT JOIN ent_user u ON u.id = m.user_id";

#[derive(Debug, Clone)]
pub struct AjouterMembre {
    pub user_id: Uuid,
    pub qualite: QualiteMembre,
    pub suppleant_de: Option<Uuid>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SeanceVue {
    pub id: Uuid,
    pub numero: String,
    pub instance: String,
    pub formation: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub delocalisee: bool,
    pub delocalisation_motif: Option<String>,
    pub president_user_id: Uuid,
    pub secretaire_user_id: Option<Uuid>,
    pub seconde_reunion: bool,
    pub report_de: Option<Uuid>,
    pub urgence_motif: Option<String>,
    pub etat: String,
    pub etat_motif: Option<String>,
    pub presents: Option<i16>,
    pub quorum_atteint: Option<bool>,
    pub ouverte_le: Option<DateTime<Utc>>,
    pub tenue_le: Option<DateTime<Utc>>,
    pub pv_texte: Option<String>,
    pub pv_president_le: Option<DateTime<Utc>>,
    pub pv_secretaire_le: Option<DateTime<Utc>>,
    pub copie_recteur_due_le: Option<NaiveDate>,
    pub copie_recteur_le: Option<DateTime<Utc>>,
}

const COLONNES_SEANCE: &str = "id, numero, instance, formation, debut, lieu, delocalisee, delocalisation_motif, \
    president_user_id, secretaire_user_id, seconde_reunion, report_de, urgence_motif, etat, etat_motif, presents, \
    quorum_atteint, ouverte_le, tenue_le, pv_texte, pv_president_le, pv_secretaire_le, copie_recteur_due_le, \
    copie_recteur_le";

impl SeanceVue {
    pub(crate) fn etat(&self) -> EtatSeance {
        EtatSeance::parse(&self.etat).unwrap_or(EtatSeance::Annulee)
    }
    fn formation(&self) -> FormationConseil {
        FormationConseil::parse(&self.formation).unwrap_or(FormationConseil::College)
    }
    fn departemental(&self) -> bool {
        self.instance == InstanceSeance::ConseilDepartemental.code()
    }
}

#[derive(Debug, Clone)]
pub struct PlanifierSeance {
    pub instance: InstanceSeance,
    pub formation: FormationConseil,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    /// Séance tenue hors de l'établissement (autre établissement, DSDEN ; RG-19) : motif obligatoire.
    pub delocalisation_motif: Option<String>,
    pub procedures: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct InscriptionVue {
    pub procedure_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub ordre: i16,
    pub issue: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SiegeVue {
    pub id: Uuid,
    pub membre_id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub qualite: String,
    pub remplace_membre_id: Option<Uuid>,
    pub deport_motif: Option<String>,
    pub deport_detail: Option<String>,
    pub deport_propose: bool,
    pub present: Option<bool>,
}

/// Un membre à appeler pour la composition d'une séance : déport déclaré facultatif (les incompatibilités du code
/// sont, elles, proposées par le serveur et appliquées).
#[derive(Debug, Clone)]
pub struct SiegeEntree {
    pub membre_id: Uuid,
    pub deport: Option<MotifDeport>,
    pub deport_detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AuditionVue {
    pub id: Uuid,
    pub procedure_id: Uuid,
    pub qualite: String,
    pub user_id: Option<Uuid>,
    pub nom: Option<String>,
    pub resume: Option<String>,
    pub silence: bool,
    pub saisie_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct VoteVue {
    pub id: Uuid,
    pub procedure_id: Uuid,
    pub tour: i16,
    pub categorie: String,
    pub duree_jours: Option<i16>,
    pub avec_sursis: bool,
    pub proposition: String,
    pub pour: i16,
    pub contre: i16,
    pub blancs_nuls: i16,
    pub preponderante: bool,
    pub adoptee: bool,
}

pub(crate) const COLONNES_VOTE: &str =
    "id, procedure_id, tour, categorie, duree_jours, avec_sursis, proposition, pour, contre, blancs_nuls, preponderante, adoptee";

/// Détail d'une séance pour la direction et le secrétaire de séance.
#[derive(Debug, Clone, Serialize)]
pub struct SeanceDetail {
    pub seance: SeanceVue,
    pub quorum: u8,
    /// Privé (lot D6) : le conseil rend un avis.
    pub consultatif: bool,
    /// Composition complète : grille du code (public) ou du règlement intérieur (privé).
    pub composition_complete: bool,
    pub procedures: Vec<InscriptionVue>,
    pub sieges: Vec<SiegeVue>,
    pub sieges_vacants: Vec<SiegeVacant>,
    pub convocations: Vec<ExemplaireVue>,
    /// Destinataires (parties) dont la convocation n'a pas de date retenue à temps pour la séance.
    pub convocations_a_temps_manquantes: Vec<Uuid>,
    pub auditions: Vec<AuditionVue>,
    pub votes: Vec<VoteVue>,
}

#[derive(Debug, Clone)]
pub struct Convoquer {
    pub procedure_id: Uuid,
    /// Parties (élève, représentants légaux, personne qui assiste) : recommandé ou remise contre signature.
    pub mode_parties: ModeRemise,
    /// Membres et témoins : tout moyen.
    pub mode_membres: ModeRemise,
    /// Comptes des témoins à convoquer.
    pub temoins: Vec<Uuid>,
}

#[derive(Debug, Clone)]
pub struct OuvrirSeance {
    pub secretaire_user_id: Uuid,
    /// Sièges présents (les autres sièges non déportés sont absents).
    pub presents: Vec<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotifReport {
    /// Quorum non atteint (D511-35) : nouvelle réunion sous cinq à dix jours, qui délibère sans quorum.
    Quorum,
    /// Demande de la famille ou autre motif : nouvelle séance, nouvelles convocations.
    Autre,
}

#[derive(Debug, Clone)]
pub struct ReporterSeance {
    pub motif: MotifReport,
    pub detail: String,
    pub debut: DateTime<Utc>,
    pub lieu: Option<String>,
    /// Sièges présents constatés (report pour quorum).
    pub presents: Vec<Uuid>,
    /// Urgence motivée : la nouvelle réunion peut se tenir moins de cinq jours après (D511-35).
    pub urgence_motif: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Auditionner {
    pub procedure_id: Uuid,
    pub qualite: QualiteAudition,
    pub user_id: Option<Uuid>,
    pub libelle: Option<String>,
    pub resume: Option<String>,
    pub silence: bool,
}

#[derive(Debug, Clone)]
pub struct Voter {
    pub procedure_id: Uuid,
    pub categorie: CategorieSanction,
    pub duree_jours: Option<i16>,
    pub avec_sursis: bool,
    pub pour: i16,
    pub contre: i16,
    pub blancs_nuls: i16,
    /// Partage des voix : sens de la voix prépondérante du président (R511-27).
    pub preponderante_pour: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct DecisionConseil {
    pub procedure_id: Uuid,
    /// Vote adopté qui fonde la sanction ; `None` : le conseil ne prononce aucune sanction (motif obligatoire).
    pub vote_id: Option<Uuid>,
    pub sanction: Option<Decision>,
    pub motif_sans_sanction: Option<String>,
    /// La décision est aussi remise en main propre en séance (en plus du recommandé du jour même).
    pub remise_en_seance: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DecisionConseilVue {
    pub procedure_id: Uuid,
    pub sanction: Option<SanctionVue>,
    pub alertes: Vec<AlerteDecision>,
    pub exemplaires: Vec<ExemplaireVue>,
    pub autorite_a_informer: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierMembre {
    pub procedure_id: Uuid,
    pub numero: String,
    pub faits_reproches: String,
    pub pieces: Vec<PieceVue>,
    pub defenses_ecrites: Vec<String>,
    /// Antécédents non effacés et non annulés (R-DS25 : rien d'effacé n'entre au dossier).
    pub antecedents: Vec<AntecedentVue>,
    pub accessible_jusqu_au: NaiveDate,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AntecedentVue {
    pub categorie: String,
    pub decision_le: NaiveDate,
    pub sursis: String,
}

#[derive(Debug, Clone)]
pub struct FormerRecours {
    pub sanction_id: Uuid,
    pub nature: NatureRecours,
    pub auteur: AuteurRecours,
    pub forme_le: NaiveDate,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RecoursVue {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub nature: String,
    pub auteur: String,
    pub forme_le: NaiveDate,
    pub au_plus_tard: Option<NaiveDate>,
    pub dans_le_delai: bool,
    pub decision_due_le: Option<NaiveDate>,
    pub gel_id: Option<Uuid>,
    pub issue: Option<String>,
    pub issue_le: Option<NaiveDate>,
    pub issue_motif: Option<String>,
    pub sanction_nouvelle_id: Option<Uuid>,
}

const COLONNES_RECOURS: &str =
    "id, sanction_id, eleve_id, nature, auteur, forme_le, au_plus_tard, dans_le_delai, \
    decision_due_le, gel_id, issue, issue_le, issue_motif, sanction_nouvelle_id";

#[derive(Debug, Clone)]
pub struct TrancherRecours {
    pub issue: IssueRecours,
    pub issue_le: NaiveDate,
    pub motif: String,
    /// Réforme : la décision de l'autorité de recours qui remplace la sanction.
    pub reforme: Option<Decision>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierAppel {
    pub sanction: SanctionVue,
    pub procedure: crate::discipline_d3::ProcedureVue,
    pub seances: Vec<SeanceVue>,
    pub votes: Vec<VoteVue>,
    pub auditions: Vec<AuditionVue>,
    pub recours: Vec<RecoursVue>,
}

/// Dossier qu'un membre peut lire pour sa séance (numéro seulement : jamais le nom de l'élève dans une liste).
#[derive(Debug, Clone, Serialize)]
pub struct DossierDeSeance {
    pub procedure_id: Uuid,
    pub numero: String,
}

/// Séance où la personne connectée siège : la porte d'entrée des membres (parents et élèves élus compris).
#[derive(Debug, Clone, Serialize)]
pub struct MaSeanceConseil {
    pub id: Uuid,
    pub numero: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub etat: String,
    /// Secrétaire de séance : il tient la séance ouverte et signe le procès-verbal.
    pub secretaire: bool,
    pub accessible_jusqu_au: NaiveDate,
    /// Vide une fois l'accès des membres clos.
    pub dossiers: Vec<DossierDeSeance>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TachesConseil {
    pub seances_a_venir: Vec<SeanceVue>,
    pub copies_recteur_dues: Vec<SeanceVue>,
    pub recours_a_trancher: Vec<RecoursVue>,
}

// ---------------------------------------------------------------------------------------------------------------
// Lectures internes
// ---------------------------------------------------------------------------------------------------------------

pub(crate) async fn lire_seance(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<SeanceVue, EntDbError> {
    sqlx::query_as::<_, SeanceVue>(&format!(
        "SELECT {COLONNES_SEANCE} FROM ent_dis_seance WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn inscriptions(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<Vec<InscriptionVue>, EntDbError> {
    sqlx::query_as(
        "SELECT i.procedure_id, p.numero, p.eleve_id, i.ordre, i.issue
           FROM ent_dis_seance_procedure i
           JOIN ent_dis_procedure p ON p.etablissement_id = i.etablissement_id AND p.id = i.procedure_id
          WHERE i.etablissement_id = $1 AND i.seance_id = $2 ORDER BY i.ordre",
    )
    .bind(etab)
    .bind(seance)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn sieges(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<Vec<SiegeVue>, EntDbError> {
    sqlx::query_as(
        "SELECT s.id, s.membre_id, s.user_id, u.display_name AS nom, s.qualite, s.remplace_membre_id, s.deport_motif,
                s.deport_detail, s.deport_propose, s.present
           FROM ent_dis_seance_siege s LEFT JOIN ent_user u ON u.id = s.user_id
          WHERE s.etablissement_id = $1 AND s.seance_id = $2 ORDER BY s.qualite, s.cree_le, s.id",
    )
    .bind(etab)
    .bind(seance)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn pourvus(sieges: &[SiegeVue]) -> Vec<(QualiteMembre, u8)> {
    let mut v: Vec<(QualiteMembre, u8)> = Vec::new();
    for s in sieges.iter().filter(|s| s.deport_motif.is_none()) {
        if let Some(q) = QualiteMembre::parse(&s.qualite) {
            match v.iter_mut().find(|(x, _)| *x == q) {
                Some((_, n)) => *n += 1,
                None => v.push((q, 1)),
            }
        }
    }
    v
}

/// Procédure inscrite et en attente devant cette séance.
pub(crate) async fn exiger_inscrite(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    procedure: Uuid,
) -> Result<(), EntDbError> {
    let attente: Option<Option<String>> = sqlx::query_scalar(
        "SELECT issue FROM ent_dis_seance_procedure WHERE etablissement_id = $1 AND seance_id = $2 AND procedure_id = $3",
    )
    .bind(etab)
    .bind(seance)
    .bind(procedure)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match attente {
        Some(None) => Ok(()),
        _ => Err(refus(Refus::ProcedureHorsSeance)),
    }
}

async fn poser_issue(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    procedure: Uuid,
    issue: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_dis_seance_procedure SET issue = $4, issue_le = now()
          WHERE etablissement_id = $1 AND seance_id = $2 AND procedure_id = $3 AND issue IS NULL",
    )
    .bind(etab)
    .bind(seance)
    .bind(procedure)
    .bind(issue)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn inscrire(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    procedure: Uuid,
    ordre: i16,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let r = sqlx::query(
        "INSERT INTO ent_dis_seance_procedure (etablissement_id, seance_id, procedure_id, ordre, ajoute_par)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(etab)
    .bind(seance)
    .bind(procedure)
    .bind(ordre)
    .bind(acteur)
    .execute(conn)
    .await;
    match r {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
            Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "cette procédure attend déjà une autre séance du conseil",
            ))
        }
        Err(e) => Err(db(e)),
    }
}

/// Motif d'incompatibilité d'un membre pour les procédures d'une séance (D511-34, CD-25), dans l'ordre du code.
async fn incompatibilite(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    user_id: Uuid,
    rentree: NaiveDate,
) -> Result<Option<MotifDeport>, EntDbError> {
    let (parent, sous_procedure, exclu, demandeur, victime_temoin): (bool, bool, bool, bool, bool) = sqlx::query_as(
        "WITH proc AS (SELECT p.id, p.eleve_id FROM ent_dis_seance_procedure i
                         JOIN ent_dis_procedure p ON p.etablissement_id = i.etablissement_id AND p.id = i.procedure_id
                        WHERE i.etablissement_id = $1 AND i.seance_id = $2 AND i.issue IS NULL),
              moi AS (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $3)
         SELECT
           EXISTS (SELECT 1 FROM ent_eleve_lien_actif l JOIN proc ON proc.eleve_id = l.eleve_id
                    WHERE l.etablissement_id = $1 AND l.user_id = $3),
           EXISTS (SELECT 1 FROM ent_dis_procedure p JOIN moi ON moi.eleve_id = p.eleve_id
                    WHERE p.etablissement_id = $1 AND p.etat IN ('engagee', 'information_emise', 'conseil_saisi',
                          'decidee', 'suspendue')),
           EXISTS (SELECT 1 FROM ent_dis_sanction s JOIN moi ON moi.eleve_id = s.eleve_id
                    WHERE s.etablissement_id = $1 AND s.etat IN ('prononcee', 'notifiee') AND s.decision_le >= $4
                      AND s.categorie IN ('exclusion_classe', 'exclusion_etablissement', 'exclusion_service')),
           EXISTS (SELECT 1 FROM ent_dis_demande_saisine d JOIN proc ON proc.id = d.procedure_id
                    WHERE d.etablissement_id = $1 AND d.demandeur_user_id = $3),
           EXISTS (SELECT 1 FROM ent_dis_procedure_incident pi JOIN proc ON proc.id = pi.procedure_id
                     JOIN ent_dis_implique im ON im.etablissement_id = pi.etablissement_id AND im.incident_id = pi.incident_id
                    WHERE pi.etablissement_id = $1 AND pi.active AND im.fin_le IS NULL
                      AND im.role IN ('victime', 'temoin')
                      AND (im.eleve_id IN (SELECT eleve_id FROM moi)
                           OR im.personne_id IN (SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $3)))",
    )
    .bind(etab)
    .bind(seance)
    .bind(user_id)
    .bind(rentree)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(if parent {
        Some(MotifDeport::ParentEleveConcerne)
    } else if sous_procedure {
        Some(MotifDeport::EleveSousProcedure)
    } else if exclu {
        Some(MotifDeport::EleveExclu)
    } else if demandeur {
        Some(MotifDeport::Demandeur)
    } else if victime_temoin {
        Some(MotifDeport::VictimeTemoin)
    } else {
        None
    })
}

/// 1ᵉʳ septembre de l'année scolaire d'un jour.
fn rentree_de(jour: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(annee_scolaire(jour), 9, 1).expect("1er septembre")
}

async fn exemplaires_convocation(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<Vec<ExemplaireVue>, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND p.nature = 'convocation_conseil' AND p.seance_id = $2
          ORDER BY x.procedure_id, d.qualite, x.id"
    ))
    .bind(etab)
    .bind(seance)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Parties (élève, représentants légaux, personne qui assiste) dont la convocation à cette séance n'a pas de date
/// retenue au moins `delai` jours avant la séance (D511-31) : la séance ne s'ouvre pas.
async fn convocations_manquantes(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: &SeanceVue,
    pc: &ProfilConseil,
) -> Result<Vec<Uuid>, EntDbError> {
    let jour = jour_local(conn, etab, seance.debut).await?;
    let v: Vec<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT d.id, min(x.date_retenue)
           FROM ent_dis_seance_procedure i
           JOIN ent_dis_procedure_destinataire d ON d.etablissement_id = i.etablissement_id AND d.procedure_id = i.procedure_id
           LEFT JOIN ent_dis_piece_emise x ON x.etablissement_id = d.etablissement_id AND x.destinataire_id = d.id
                AND EXISTS (SELECT 1 FROM ent_dis_piece p WHERE p.etablissement_id = x.etablissement_id AND p.id = x.piece_id
                             AND p.nature = 'convocation_conseil' AND p.seance_id = i.seance_id)
          WHERE i.etablissement_id = $1 AND i.seance_id = $2 AND i.issue IS NULL AND d.retire_le IS NULL
            AND d.qualite IN ('eleve', 'representant_legal', 'personne_assistante')
          GROUP BY d.id ORDER BY d.id",
    )
    .bind(etab)
    .bind(seance.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut manquantes = Vec::new();
    for (d, date) in v {
        let ok = match date {
            Some(t) => rc::convocation_a_temps(
                jour_local(conn, etab, t).await?,
                jour,
                pc.delai,
                pc.compte(),
            ),
            None => false,
        };
        if !ok {
            manquantes.push(d);
        }
    }
    Ok(manquantes)
}

/// Destinataire de la procédure pour un compte et une qualité (créé s'il manque).
async fn destinataire_pour(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
    qualite: QualiteDestinataire,
    user_id: Uuid,
    raison: &str,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_dis_procedure_destinataire
          WHERE etablissement_id = $1 AND procedure_id = $2 AND user_id = $3 AND qualite = $4 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(procedure)
    .bind(user_id)
    .bind(qualite.code())
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match existant {
        Some(id) => Ok(id),
        None => {
            inserer_destinataire(
                conn,
                etab,
                procedure,
                qualite,
                Some(user_id),
                None,
                None,
                raison,
                Some(acteur),
            )
            .await
        }
    }
}

async fn auditions_de(
    conn: &mut PgConnection,
    etab: Uuid,
    filtre: &str,
    id: Uuid,
) -> Result<Vec<AuditionVue>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT a.id, a.procedure_id, a.qualite, a.user_id, coalesce(a.libelle, u.display_name) AS nom, a.resume,
                a.silence, a.saisie_le
           FROM ent_dis_audition a LEFT JOIN ent_user u ON u.id = a.user_id
          WHERE a.etablissement_id = $1 AND a.{filtre} = $2 ORDER BY a.saisie_le, a.id"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn votes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    filtre: &str,
    id: Uuid,
) -> Result<Vec<VoteVue>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_VOTE} FROM ent_dis_conseil_vote WHERE etablissement_id = $1 AND {filtre} = $2
          ORDER BY procedure_id, tour"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Libellé de l'avis rendu par le conseil consultatif du privé sur une procédure (lot D6).
pub(crate) async fn avis_de(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    procedure: Uuid,
) -> Result<String, EntDbError> {
    let (proposition, motif): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT v.proposition, i.avis_motif
           FROM ent_dis_seance_procedure i
           LEFT JOIN ent_dis_conseil_vote v ON v.etablissement_id = i.etablissement_id AND v.id = i.avis_vote_id
          WHERE i.etablissement_id = $1 AND i.seance_id = $2 AND i.procedure_id = $3",
    )
    .bind(etab)
    .bind(seance)
    .bind(procedure)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(match (proposition, motif) {
        (Some(p), _) => format!("{p} (avis ; la décision appartient au chef d'établissement)"),
        (None, Some(m)) => format!("aucune sanction proposée : {m} (avis ; la décision appartient au chef d'établissement)"),
        (None, None) => "avis rendu".to_string(),
    })
}

/// Sanction en vigueur (non annulée) d'une procédure, verrouillée.
async fn lire_sanction(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<SanctionVue, EntDbError> {
    sqlx::query_as::<_, SanctionVue>(&format!(
        "SELECT {COLONNES_SANCTION} FROM ent_dis_sanction WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Insère une sanction structurée contrôlée (décision du conseil, ou réforme sur recours) ; rend son identifiant.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn inserer_sanction(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    p: &ProcRow,
    cmd: &Decision,
    motivation: &str,
    instance: &str,
    decision_le: NaiveDate,
    notifiee: Option<(DateTime<Utc>, NaiveDate)>,
    avis: Option<(Uuid, bool)>,
    acteur: Uuid,
) -> Result<SanctionVue, EntDbError> {
    let efface = rp::echeance_effacement(cmd.categorie, decision_le);
    let revocable = if cmd.sursis == Sursis::Aucun {
        None
    } else {
        // Exclusion définitive avec sursis : révocable au plus jusqu'à la fin de la deuxième année suivante (RG-02).
        let borne = efface.or(Some(
            rp::revocable_exclusion_definitive_max(decision_le) + Duration::days(1),
        ));
        Some(rp::revocable_jusqu_au(cmd.revocable_jusqu_au, decision_le, borne).map_err(refus)?)
    };
    let fin = match (cmd.debut, cmd.duree_jours) {
        (Some(d), Some(n)) => Some(rp::fin_exclusion(d, n, crate::discipline_d2::est_ouvre)),
        _ => None,
    };
    let numero = prochain_numero(tx, etab, annee_scolaire(decision_le), "SAN").await?;
    let id = Uuid::new_v4();
    let s: SanctionVue = sqlx::query_as(&format!(
        "INSERT INTO ent_dis_sanction (id, etablissement_id, numero, eleve_id, procedure_id, categorie, service,
                                       duree_jours, debut, fin, heures_responsabilisation, sursis, sursis_jours,
                                       revocable_jusqu_au, alternative_proposee, prononcee_par_instance, prononcee_par,
                                       decision_le, motivation, efface_regle, efface_prevu_le, notifiee_le,
                                       recours_jusqu_au, etat, avis_seance_id, ecart_avis)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22,
                 $23, $24, $25, $26)
         RETURNING {COLONNES_SANCTION}"
    ))
    .bind(id)
    .bind(etab)
    .bind(&numero)
    .bind(p.eleve_id)
    .bind(p.id)
    .bind(cmd.categorie.code())
    .bind(cmd.service.map(|s| s.code()))
    .bind(cmd.duree_jours)
    .bind(cmd.debut)
    .bind(fin)
    .bind(cmd.heures)
    .bind(cmd.sursis.code())
    .bind(cmd.sursis_jours)
    .bind(revocable)
    .bind(cmd.alternative_proposee)
    .bind(instance)
    .bind(acteur)
    .bind(decision_le)
    .bind(motivation)
    .bind(if efface.is_some() { "date" } else { "fin_scolarite" })
    .bind(efface)
    .bind(notifiee.map(|(t, _)| t))
    .bind(notifiee.and_then(|(_, j)| j.checked_add_months(chrono::Months::new(2))))
    .bind(if notifiee.is_some() { "notifiee" } else { "prononcee" })
    .bind(avis.map(|(a, _)| a))
    .bind(avis.map(|(_, e)| e))
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    Ok(s)
}

/// Comment une sanction est prononcée au terme d'une procédure portée devant le conseil.
pub(crate) struct Prononce<'a> {
    /// `conseil`, `conseil_departemental` (public) ou `chef_apres_avis` (privé, lot D6).
    pub(crate) instance: &'a str,
    /// Privé : séance où l'avis a été rendu, et écart entre la décision et l'avis.
    pub(crate) avis: Option<(Uuid, NaiveDate, bool)>,
    /// Décision du conseil (public) : la notification nomme le conseil et donne l'appel au recteur.
    pub(crate) conseil: bool,
    /// En plus du recommandé, une remise en main propre (en séance ou au bureau).
    pub(crate) remise_main_propre: bool,
}

/// Prononce une sanction contrôlée et motivée (contrôle de la catégorie fait par l'appelant) : sanction, procédure
/// décidée, journal, événement, notification par recommandé (et en main propre sur demande), alertes, et pour une
/// exclusion définitive l'événement vers l'autorité ou la famille ; rend aussi « autorité à informer ».
#[allow(clippy::too_many_arguments)]
pub(crate) async fn prononcer_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    p: &ProcRow,
    dec: &Decision,
    motivation: &str,
    o: Prononce<'_>,
    parties: &[Uuid],
    jour: NaiveDate,
    acteur: Uuid,
) -> Result<(SanctionVue, Vec<AlerteDecision>, bool), EntDbError> {
    let apres = rp::transition(p.etat(), GesteProcedure::DeciderConseil).map_err(refus)?;
    let incidents = incidents_de(tx, etab, p.id).await?;
    controler_texte_famille(tx, etab, p.eleve_id, &incidents, motivation).await?;
    let sanction = inserer_sanction(
        tx,
        etab,
        p,
        dec,
        motivation,
        o.instance,
        jour,
        None,
        o.avis.map(|(seance, _, ecart)| (seance, ecart)),
        acteur,
    )
    .await?;
    changer_etat(tx, etab, p, apres, None, acteur).await?;
    journaliser(
        tx,
        etab,
        "sanction",
        sanction.id,
        "sanction_prononcee",
        Some(acteur),
        Origine::Ecran,
        Some(if o.avis.is_some() {
            "apres_avis"
        } else {
            "conseil"
        }),
    )
    .await?;
    publier(tx, etab, ev::SANCTION_PRONONCEE, sanction.id, Some(p.eleve_id),
            json!({ "sanction_id": sanction.id, "procedure_id": p.id, "categorie": dec.categorie.code(),
                    "instance": o.instance, "ecart_avis": o.avis.map(|(_, _, e)| e), "famille": false }), acteur).await?;
    // Notification aussitôt (D511-42 dans le public : confirmée par recommandé le jour même) ; la pièce part dans la
    // transaction de la décision.
    let p2 = lire_procedure(tx, etab, p.id, true).await?;
    let n = rp::Notification {
        numero: &p2.numero,
        categorie: dec.categorie,
        service: sanction
            .service
            .as_deref()
            .and_then(ServiceAnnexe::parse)
            .map(|x| x.libelle()),
        duree_jours: sanction.duree_jours,
        debut: sanction.debut,
        fin: sanction.fin,
        heures: sanction.heures_responsabilisation,
        sursis: dec.sursis,
        sursis_jours: sanction.sursis_jours,
        revocable_jusqu_au: sanction.revocable_jusqu_au,
        alternative_proposee: sanction.alternative_proposee,
        motivation,
        decision_le: jour,
        efface_le: sanction.efface_prevu_le,
        cadre: p2.cadre(),
        conseil: o.conseil,
        apres_avis: o.avis.map(|(_, j, _)| j),
        protegee: false,
    };
    let texte = rp::texte_notification(&n);
    emettre_tx(
        tx,
        etab,
        &p2,
        NaturePieceProcedure::NotificationSanction,
        &texte,
        parties,
        ModeRemise::Recommande,
        &[],
        &[],
        true,
        Some(sanction.id),
        None,
        acteur,
    )
    .await?;
    if o.remise_main_propre {
        emettre_tx(
            tx,
            etab,
            &p2,
            NaturePieceProcedure::NotificationSanction,
            &texte,
            parties,
            ModeRemise::RemiseMainPropre,
            &[],
            &[],
            true,
            Some(sanction.id),
            None,
            acteur,
        )
        .await?;
    }
    let al = d3::alertes(tx, etab, &p2, &incidents, jour).await?;
    let autorite = if matches!(
        dec.categorie,
        CategorieSanction::ExclusionDefinitive | CategorieSanction::ExclusionDefinitiveService
    ) {
        let naissance: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        let obligation = rc::obligation_scolaire(naissance, jour);
        // Public : l'autorité réaffecte (RG-28) ; privé : la famille est informée de l'obligation et accompagnée, la
        // tutelle n'est pas informée d'office (F-DS7, soumis).
        publier(tx, etab, ev::EXCLUSION_DEFINITIVE_PRONONCEE, sanction.id, Some(p.eleve_id),
                json!({ "sanction_id": sanction.id, "obligation_scolaire": obligation, "service": sanction.service,
                        "prive": p2.cadre() != CadreProcedure::Eple }), acteur).await?;
        obligation && p2.cadre() == CadreProcedure::Eple
    } else {
        false
    };
    Ok((sanction, al, autorite))
}

/// Aucune sanction au terme d'une procédure portée devant le conseil (motif) : procédure classée, mesures
/// conservatoires levées, famille informée par une pièce de classement.
pub(crate) async fn classer_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    p: &ProcRow,
    motif: &str,
    parties: &[Uuid],
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let apres = rp::transition(p.etat(), GesteProcedure::ClasserConseil).map_err(refus)?;
    changer_etat(tx, etab, p, apres, Some(motif), acteur).await?;
    sqlx::query(
        "UPDATE ent_dis_mesure_conservatoire SET levee_le = now(), levee_par = $3,
                levee_motif = 'Fin de la procédure.'
          WHERE etablissement_id = $1 AND procedure_id = $2 AND levee_le IS NULL",
    )
    .bind(etab)
    .bind(p.id)
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    crate::discipline_d4::reconcilier_tx(tx, etab, p.eleve_id, acteur).await?;
    let p2 = lire_procedure(tx, etab, p.id, true).await?;
    emettre_tx(
        tx,
        etab,
        &p2,
        NaturePieceProcedure::Classement,
        &rp::texte_classement(&p2.numero),
        parties,
        ModeRemise::Recommande,
        &[],
        &[],
        false,
        None,
        None,
        acteur,
    )
    .await?;
    publier(
        tx,
        etab,
        ev::PROCEDURE_CLASSEE,
        p.id,
        Some(p.eleve_id),
        json!({ "procedure_id": p.id, "famille": true, "conseil": true }),
        acteur,
    )
    .await
}

/// Destinataires d'une décision : l'élève, ses représentants légaux, le parent informé sur sa demande.
pub(crate) async fn parties_decision(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT id FROM ent_dis_procedure_destinataire
          WHERE etablissement_id = $1 AND procedure_id = $2 AND retire_le IS NULL
            AND qualite IN ('eleve', 'representant_legal', 'parent_information')
          ORDER BY cree_le, id",
    )
    .bind(etab)
    .bind(procedure)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Exemplaires de la décision (notification ou classement) d'une procédure.
pub(crate) async fn exemplaires_decision(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
) -> Result<Vec<ExemplaireVue>, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND x.procedure_id = $2
           AND p.nature IN ('notification_sanction', 'classement') ORDER BY x.emise_le, x.id"
    ))
    .bind(etab)
    .bind(procedure)
    .fetch_all(conn)
    .await
    .map_err(db)
}

pub(crate) fn controle(
    cmd: &Decision,
    aujourdhui: NaiveDate,
    conseil: bool,
) -> Result<(), EntDbError> {
    let d = rp::DecisionSanction {
        categorie: cmd.categorie,
        service: cmd.service.is_some(),
        duree_jours: cmd.duree_jours,
        debut: cmd.debut,
        heures: cmd.heures,
        sursis: cmd.sursis,
        sursis_jours: cmd.sursis_jours,
        alternative_proposee: cmd.alternative_proposee,
    };
    if conseil {
        rp::controler_sanction_conseil(&d, aujourdhui).map_err(refus)
    } else {
        rp::controler_sanction(&d, aujourdhui).map_err(refus)
    }
}

/// Refus : une sanction effacée ne s'exporte plus (R511-13 IV).
fn sanction_effacee() -> EntDbError {
    EntDbError::Refus(
        RefusMetier::Conflit,
        "cette sanction est effacée (R511-13 IV) : il n'en est plus fait état",
    )
}

/// Aucune proposition n'a été adoptée au vote pour cette procédure dans cette séance (sinon le conseil a statué : ni
/// « aucune sanction » ni avis « sans sanction »).
pub(crate) async fn exiger_aucune_adoptee(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    procedure: Uuid,
) -> Result<(), EntDbError> {
    let adoptee: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_dis_conseil_vote WHERE etablissement_id = $1 AND seance_id = $2
                          AND procedure_id = $3 AND adoptee)",
    )
    .bind(etab)
    .bind(seance)
    .bind(procedure)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if adoptee {
        Err(EntDbError::Refus(
            RefusMetier::Conflit,
            "une proposition de sanction a été adoptée au vote : le conseil a statué",
        ))
    } else {
        Ok(())
    }
}

/// Annule une sanction (recours) : ses effets cessent (D4), elle n'est plus servie à la famille.
async fn annuler_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    s: &SanctionVue,
    motif: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let n = sqlx::query(
        "UPDATE ent_dis_sanction SET etat = 'annulee', annulee_motif = $3, annulee_par = $4, annulee_le = now()
          WHERE etablissement_id = $1 AND id = $2 AND etat IN ('prononcee', 'notifiee')",
    )
    .bind(etab)
    .bind(s.id)
    .bind(motif)
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?
    .rows_affected();
    if n == 0 {
        return Err(refus(Refus::TransitionInterdite));
    }
    journaliser(
        tx,
        etab,
        "sanction",
        s.id,
        "sanction_annulee",
        Some(acteur),
        Origine::Ecran,
        Some("recours"),
    )
    .await?;
    crate::discipline_d4::sanction_annulee_tx(tx, etab, s.id, s.eleve_id, acteur).await?;
    publier(
        tx,
        etab,
        ev::SANCTION_ANNULEE,
        s.id,
        Some(s.eleve_id),
        json!({ "sanction_id": s.id, "procedure_id": s.procedure_id, "recours": true }),
        acteur,
    )
    .await
}

// ---------------------------------------------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    pub(crate) async fn d5_gerer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.d3_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineConseilGerer)
            .await
    }

    async fn d5_recours(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        self.d3_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineRecoursGerer)
            .await
    }

    /// Tenue de séance : la direction qui gère le conseil, ou le secrétaire de séance désigné.
    pub(crate) async fn d5_tenir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: &SeanceVue,
    ) -> Result<(), EntDbError> {
        // Contre-revue M4 : le secrétaire (souvent un membre élu, parent ou élève) tient la séance ouverte et relit le
        // PV qu'il doit signer ; une fois sa signature posée, il n'a plus accès (secret des délibérations, RG-25).
        let en_cours = s.etat() == EtatSeance::Ouverte
            || (s.etat() == EtatSeance::Tenue && s.pv_secretaire_le.is_none());
        if en_cours
            && s.secretaire_user_id == Some(acteur)
            && Role::parse(role)
                .is_some_and(|r| r.is_staff() || r == Role::Parent || r == Role::Eleve)
        {
            return Ok(());
        }
        self.d5_gerer(etab, acteur, role).await
    }

    // ── Saisine (DIS-200) ───────────────────────────────────────────────────────────────────────────────────

    /// Porte une procédure engagée devant le conseil de discipline : la décision du chef seul est alors refusée.
    pub async fn discipline_saisir_conseil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
    ) -> Result<String, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineConseilGerer)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let pc = profil_conseil(&mut tx, etab).await?;
        exiger_conseil(&pc)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        let apres = rp::transition(p.etat(), GesteProcedure::SaisirConseil).map_err(refus)?;
        sqlx::query("UPDATE ent_dis_procedure SET instance = 'conseil' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(p.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        changer_etat(&mut tx, etab, &p, apres, None, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            "conseil_saisi",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::CONSEIL_SAISI,
            p.id,
            Some(p.eleve_id),
            json!({ "procedure_id": p.id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(apres.code().into())
    }

    // ── Membres (R511-20 à R511-22) ─────────────────────────────────────────────────────────────────────────

    /// Ajoute un membre du conseil (titulaire, ou suppléant d'un titulaire de la même qualité).
    pub async fn discipline_ajouter_membre_conseil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: AjouterMembre,
    ) -> Result<MembreVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let debut = cmd.debut.unwrap_or(jour);
        if cmd.fin.is_some_and(|f| f < debut) {
            return Err(refus(Refus::DateTropAncienne));
        }
        // Le compte appartient à l'établissement, dans un profil cohérent avec la qualité (un parent siège au titre des
        // parents, un élève au titre des élèves, un personnel au titre des personnels).
        let roles: Vec<String> = sqlx::query_scalar(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'",
        )
        .bind(etab)
        .bind(cmd.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let coherent = roles.iter().any(|r| match cmd.qualite {
            QualiteMembre::Parent => r == "parent",
            QualiteMembre::Eleve => r == "eleve",
            _ => r != "parent" && r != "eleve",
        });
        if !coherent {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "ce compte ne peut pas siéger à ce titre",
            ));
        }
        if let Some(t) = cmd.suppleant_de {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_dis_instance_membre WHERE etablissement_id = $1 AND id = $2
                                  AND titulaire AND qualite = $3 AND (fin IS NULL OR fin >= $4))",
            )
            .bind(etab)
            .bind(t)
            .bind(cmd.qualite.code())
            .bind(debut)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(refus(Refus::SuppleantInvalide));
            }
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_dis_instance_membre (id, etablissement_id, user_id, qualite, titulaire, suppleant_de, debut,
                                                  fin, ajoute_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.user_id)
        .bind(cmd.qualite.code())
        .bind(cmd.suppleant_de.is_none())
        .bind(cmd.suppleant_de)
        .bind(debut)
        .bind(cmd.fin)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        match r {
            Ok(_) => {}
            Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
                return Err(refus(Refus::MembreEnDouble));
            }
            Err(e) => return Err(db(e)),
        }
        journaliser(
            &mut tx,
            etab,
            "instance_membre",
            id,
            "membre_ajoute",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.qualite.code()),
        )
        .await?;
        let v = sqlx::query_as(&format!(
            "{SELECT_MEMBRE} WHERE m.etablissement_id = $1 AND m.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Termine un mandat (fin datée, motif).
    pub async fn discipline_terminer_membre_conseil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre_id: Uuid,
        fin: NaiveDate,
        motif: &str,
    ) -> Result<MembreVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let motif = regles::texte(motif, bornes::MOTIF).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_dis_instance_membre SET fin = $3, fin_motif = $4, termine_par = $5
              WHERE etablissement_id = $1 AND id = $2 AND termine_par IS NULL AND debut <= $3",
        )
        .bind(etab)
        .bind(membre_id)
        .bind(fin)
        .bind(&motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus(Refus::TransitionInterdite));
        }
        journaliser(
            &mut tx,
            etab,
            "instance_membre",
            membre_id,
            "membre_termine",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let v = sqlx::query_as(&format!(
            "{SELECT_MEMBRE} WHERE m.etablissement_id = $1 AND m.id = $2"
        ))
        .bind(etab)
        .bind(membre_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Membres en mandat à une date (aujourd'hui par défaut).
    pub async fn discipline_membres_conseil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        le: Option<NaiveDate>,
    ) -> Result<Vec<MembreVue>, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = match le {
            Some(j) => j,
            None => aujourdhui(&mut tx, etab).await?,
        };
        let v = sqlx::query_as(&format!(
            "{SELECT_MEMBRE} WHERE m.etablissement_id = $1 AND m.debut <= $2 AND (m.fin IS NULL OR m.fin >= $2)
              ORDER BY m.qualite, m.titulaire DESC, m.cree_le"
        ))
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Séances (DIS-200, DIS-205) ──────────────────────────────────────────────────────────────────────────

    /// Planifie une séance pour une à dix procédures portées devant le conseil.
    pub async fn discipline_planifier_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: PlanifierSeance,
    ) -> Result<SeanceVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let lieu = regles::texte(&cmd.lieu, bornes::LIEU).map_err(refus)?;
        let deloc = regles::texte_facultatif(cmd.delocalisation_motif.as_deref(), bornes::MOTIF)
            .map_err(refus)?;
        if cmd.procedures.is_empty() || cmd.procedures.len() > bornes::PROCEDURES_PAR_SEANCE {
            return Err(refus(Refus::ProcedureNonSaisie));
        }
        let mut uniques = cmd.procedures.clone();
        uniques.sort();
        uniques.dedup();
        if uniques.len() != cmd.procedures.len() {
            return Err(refus(Refus::PersonneEnDouble));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let pc = profil_conseil(&mut tx, etab).await?;
        exiger_conseil(&pc)?;
        // Le conseil départemental (R511-44) est une instance du public.
        if pc.prive() && cmd.instance == InstanceSeance::ConseilDepartemental {
            return Err(refus(Refus::InstancePublique));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        let jour_seance = jour_local(&mut tx, etab, cmd.debut).await?;
        rc::date_seance(jour, jour_seance, pc.delai, pc.compte()).map_err(refus)?;
        let numero = prochain_numero(&mut tx, etab, annee_scolaire(jour), "CD").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_seance (id, etablissement_id, numero, instance, formation, debut, lieu, delocalisee,
                                         delocalisation_motif, president_user_id, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(cmd.instance.code())
        .bind(cmd.formation.code())
        .bind(cmd.debut)
        .bind(&lieu)
        .bind(deloc.is_some())
        .bind(&deloc)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, pid) in cmd.procedures.iter().enumerate() {
            let p = lire_procedure(&mut tx, etab, *pid, true).await?;
            if p.etat() != EtatProcedure::ConseilSaisi {
                return Err(refus(Refus::ProcedureNonSaisie));
            }
            // Conseil départemental (R511-44) : la procédure y est portée, la décision sera la sienne.
            let instance = if cmd.instance == InstanceSeance::ConseilDepartemental {
                "conseil_departemental"
            } else {
                "conseil"
            };
            if p.instance != instance {
                sqlx::query("UPDATE ent_dis_procedure SET instance = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(p.id)
                    .bind(instance)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            inscrire(&mut tx, etab, id, p.id, (i + 1) as i16, acteur).await?;
        }
        journaliser(
            &mut tx,
            etab,
            "seance",
            id,
            "seance_planifiee",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.instance.code()),
        )
        .await?;
        publier(&mut tx, etab, ev::CONSEIL_PLANIFIE, id, None,
                json!({ "seance_id": id, "instance": cmd.instance.code(), "procedures": cmd.procedures.len() }), acteur)
            .await?;
        if deloc.is_some() || cmd.instance == InstanceSeance::ConseilDepartemental {
            publier(
                &mut tx,
                etab,
                ev::CONSEIL_DELOCALISE,
                id,
                None,
                json!({ "seance_id": id, "instance": cmd.instance.code() }),
                acteur,
            )
            .await?;
        }
        let v = lire_seance(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Détail d'une séance : composition, sièges vacants, convocations, auditions, votes.
    pub async fn discipline_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, false).await?;
        self.d5_tenir(etab, acteur, role, &s).await?;
        let pc = profil_conseil(&mut tx, etab).await?;
        let procedures = inscriptions(&mut tx, etab, s.id).await?;
        let sg = sieges(&mut tx, etab, s.id).await?;
        let vacants = if pc.prive() {
            Vec::new()
        } else {
            rc::sieges_vacants(s.formation(), &pourvus(&sg))
        };
        let complete = composition_complete(&pc, &s, &sg);
        let quorum = quorum_seance(&pc, &s, &sg);
        let convocations = exemplaires_convocation(&mut tx, etab, s.id).await?;
        let manquantes = if s.etat() == EtatSeance::Planifiee {
            convocations_manquantes(&mut tx, etab, &s, &pc).await?
        } else {
            Vec::new()
        };
        let auditions = auditions_de(&mut tx, etab, "seance_id", s.id).await?;
        let votes = votes_de(&mut tx, etab, "seance_id", s.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(SeanceDetail {
            quorum,
            consultatif: pc.prive(),
            composition_complete: complete,
            seance: s,
            procedures,
            sieges: sg,
            sieges_vacants: vacants,
            convocations,
            convocations_a_temps_manquantes: manquantes,
            auditions,
            votes,
        })
    }

    // ── Composition et déports (DIS-201, D511-34) ───────────────────────────────────────────────────────────

    /// Arrête (ou complète) la composition d'une séance planifiée : un siège par membre appelé ; les incompatibilités
    /// du code sont proposées par le serveur et appliquées ; un déport déclaré (lien personnel, autre) s'ajoute.
    pub async fn discipline_arreter_composition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        entrees: Vec<SiegeEntree>,
    ) -> Result<SeanceDetail, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let s = lire_seance(&mut tx, etab, seance_id, true).await?;
            if s.etat() != EtatSeance::Planifiee {
                return Err(refus(Refus::SeanceFigee));
            }
            let jour = jour_local(&mut tx, etab, s.debut).await?;
            let rentree = rentree_de(jour);
            for e in &entrees {
                let detail = regles::texte_facultatif(e.deport_detail.as_deref(), bornes::MOTIF)
                    .map_err(refus)?;
                let m: Option<(Uuid, String, bool, Option<Uuid>)> = sqlx::query_as(
                    "SELECT user_id, qualite, titulaire, suppleant_de FROM ent_dis_instance_membre
                      WHERE etablissement_id = $1 AND id = $2 AND debut <= $3 AND (fin IS NULL OR fin >= $3)",
                )
                .bind(etab)
                .bind(e.membre_id)
                .bind(jour)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (user_id, qualite, _titulaire, suppleant_de) =
                    m.ok_or(refus(Refus::NonMembre))?;
                let propose = incompatibilite(&mut tx, etab, s.id, user_id, rentree).await?;
                let (motif, auto) = match (propose, e.deport) {
                    (Some(m), _) => (Some(m), true),
                    (None, Some(m)) => (Some(m), false),
                    (None, None) => (None, false),
                };
                if motif == Some(MotifDeport::Autre) && detail.is_none() {
                    return Err(refus(Refus::MotifObligatoire));
                }
                sqlx::query(
                    "INSERT INTO ent_dis_seance_siege (id, etablissement_id, seance_id, membre_id, user_id, qualite,
                                                       remplace_membre_id, deport_motif, deport_detail, deport_propose,
                                                       arrete_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
                     ON CONFLICT (etablissement_id, seance_id, membre_id)
                     DO UPDATE SET deport_motif = EXCLUDED.deport_motif, deport_detail = EXCLUDED.deport_detail,
                                   deport_propose = EXCLUDED.deport_propose",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(s.id)
                .bind(e.membre_id)
                .bind(user_id)
                .bind(&qualite)
                .bind(suppleant_de)
                .bind(motif.map(|m| m.code()))
                .bind(&detail)
                .bind(auto)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            let sg = sieges(&mut tx, etab, s.id).await?;
            let pc = profil_conseil(&mut tx, etab).await?;
            if !pc.prive() && rc::sieges_depasses(s.formation(), &pourvus(&sg)) {
                return Err(refus(Refus::SiegesDepasses));
            }
            journaliser(
                &mut tx,
                etab,
                "seance",
                s.id,
                "composition_arretee",
                Some(acteur),
                Origine::Ecran,
                None,
            )
            .await?;
            publier(&mut tx, etab, ev::COMPOSITION_ARRETEE, s.id, None,
                    json!({ "seance_id": s.id, "sieges": sg.iter().filter(|x| x.deport_motif.is_none()).count(),
                            "deports": sg.iter().filter(|x| x.deport_motif.is_some()).count() }), acteur).await?;
            tx.commit().await.map_err(db)?;
        }
        self.discipline_seance_for_actor(etab, acteur, role, seance_id)
            .await
    }

    // ── Convocations (DIS-202, D511-31) ─────────────────────────────────────────────────────────────────────

    /// Émet les convocations d'une procédure inscrite : parties, membres siégeant, témoins.
    pub async fn discipline_convoquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: Convoquer,
    ) -> Result<Vec<ExemplaireVue>, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        if cmd.temoins.len() > bornes::TEMOINS_PAR_PROCEDURE {
            return Err(refus(Refus::TropDePersonnes));
        }
        rc::mode_convocation(QualiteDestinataire::Eleve, cmd.mode_parties).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat() != EtatSeance::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        exiger_inscrite(&mut tx, etab, s.id, cmd.procedure_id).await?;
        let sg = sieges(&mut tx, etab, s.id).await?;
        let pc = profil_conseil(&mut tx, etab).await?;
        if !composition_complete(&pc, &s, &sg) {
            return Err(refus(Refus::CompositionIncomplete));
        }
        let p = lire_procedure(&mut tx, etab, cmd.procedure_id, true).await?;
        if p.etat() != EtatProcedure::ConseilSaisi {
            return Err(refus(Refus::ProcedureNonSaisie));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        let jour_seance = jour_local(&mut tx, etab, s.debut).await?;
        let heure: String = sqlx::query_scalar(
            "SELECT to_char($2::timestamptz AT TIME ZONE coalesce((SELECT fuseau FROM ent_etablissement_parametre
                                                                   WHERE etablissement_id = $1), 'Europe/Paris'),
                            'HH24 \"h\" MI')",
        )
        .bind(etab)
        .bind(s.debut)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mineur =
            !crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, etab, p.eleve_id, jour).await?;
        let c = rc::Convocation {
            numero: &p.numero,
            faits: &p.faits_reproches,
            date: jour_seance,
            heure: &heure,
            lieu: &s.lieu,
            departemental: s.departemental(),
            mineur,
            consultatif: pc.prive(),
        };
        // Parties : les destinataires dus de la procédure (élève, représentants légaux) et la personne qui assiste.
        let parties: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_dis_procedure_destinataire
              WHERE etablissement_id = $1 AND procedure_id = $2 AND retire_le IS NULL
                AND qualite IN ('eleve', 'representant_legal', 'personne_assistante')
              ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(p.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let texte_parties = rc::texte_convocation_partie(&c);
        // RG-08 : la mention du droit de se taire est bloquante sur la convocation des parties.
        if !texte_parties.contains(rp::MENTION_DROIT_DE_SE_TAIRE) {
            return Err(refus(Refus::MentionManquante));
        }
        emettre_tx_seance(
            &mut tx,
            etab,
            &p,
            NaturePieceProcedure::ConvocationConseil,
            &texte_parties,
            &parties,
            cmd.mode_parties,
            &[],
            &[],
            false,
            None,
            None,
            Some(s.id),
            acteur,
        )
        .await?;
        let mut membres = Vec::new();
        for x in sg.iter().filter(|x| x.deport_motif.is_none()) {
            membres.push(
                destinataire_pour(
                    &mut tx,
                    etab,
                    p.id,
                    QualiteDestinataire::Membre,
                    x.user_id,
                    "siege_conseil",
                    acteur,
                )
                .await?,
            );
        }
        emettre_tx_seance(
            &mut tx,
            etab,
            &p,
            NaturePieceProcedure::ConvocationConseil,
            &rc::texte_convocation_membre(&c, false),
            &membres,
            cmd.mode_membres,
            &[],
            &[],
            false,
            None,
            None,
            Some(s.id),
            acteur,
        )
        .await?;
        if !cmd.temoins.is_empty() {
            let mut temoins = Vec::new();
            for u in &cmd.temoins {
                let dans_etab: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert')",
                )
                .bind(etab)
                .bind(u)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !dans_etab {
                    return Err(refus(Refus::DestinataireManquant));
                }
                temoins.push(
                    destinataire_pour(
                        &mut tx,
                        etab,
                        p.id,
                        QualiteDestinataire::Temoin,
                        *u,
                        "temoin_conseil",
                        acteur,
                    )
                    .await?,
                );
            }
            emettre_tx_seance(
                &mut tx,
                etab,
                &p,
                NaturePieceProcedure::ConvocationConseil,
                &rc::texte_convocation_membre(&c, true),
                &temoins,
                cmd.mode_membres,
                &[],
                &[],
                false,
                None,
                None,
                Some(s.id),
                acteur,
            )
            .await?;
        }
        journaliser(
            &mut tx,
            etab,
            "seance",
            s.id,
            "convocations_emises",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::CONVOCATION_EMISE,
            p.id,
            Some(p.eleve_id),
            json!({ "seance_id": s.id, "procedure_id": p.id, "famille": true }),
            acteur,
        )
        .await?;
        let v: Vec<ExemplaireVue> = sqlx::query_as(&format!(
            "{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND x.procedure_id = $2 AND p.nature = 'convocation_conseil'
               AND p.seance_id = $3 ORDER BY d.qualite, x.id"
        ))
        .bind(etab)
        .bind(p.id)
        .bind(s.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Séance : ouverture, report, annulation (DIS-206, DIS-210, D511-35) ──────────────────────────────────

    /// Ouvre la séance à sa date : composition complète, convocations des parties à temps, présences et quorum (sauf
    /// seconde réunion), secrétaire désigné parmi les membres présents.
    pub async fn discipline_ouvrir_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: OuvrirSeance,
    ) -> Result<SeanceVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat() != EtatSeance::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        if jour < jour_local(&mut tx, etab, s.debut).await? {
            return Err(refus(Refus::SeanceAVenir));
        }
        let sg = sieges(&mut tx, etab, s.id).await?;
        let pc = profil_conseil(&mut tx, etab).await?;
        if !composition_complete(&pc, &s, &sg) {
            return Err(refus(Refus::CompositionIncomplete));
        }
        if !convocations_manquantes(&mut tx, etab, &s, &pc)
            .await?
            .is_empty()
        {
            return Err(refus(Refus::ConvocationTardive));
        }
        let siegeant: Vec<&SiegeVue> = sg.iter().filter(|x| x.deport_motif.is_none()).collect();
        if cmd
            .presents
            .iter()
            .any(|p| !siegeant.iter().any(|x| x.id == *p))
        {
            return Err(refus(Refus::NonMembre));
        }
        if !siegeant
            .iter()
            .any(|x| x.user_id == cmd.secretaire_user_id && cmd.presents.contains(&x.id))
        {
            return Err(refus(Refus::NonMembre));
        }
        let presents = siegeant
            .iter()
            .filter(|x| cmd.presents.contains(&x.id))
            .count() as u8;
        let quorum = presents >= quorum_seance(&pc, &s, &sg);
        if !(quorum || s.seconde_reunion) {
            return Err(refus(Refus::QuorumNonAtteint));
        }
        for x in &siegeant {
            sqlx::query("UPDATE ent_dis_seance_siege SET present = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(x.id)
                .bind(cmd.presents.contains(&x.id))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_dis_seance SET etat = 'ouverte', ouverte_le = now(), ouverte_par = $3, secretaire_user_id = $4,
                    presents = $5, quorum_atteint = $6
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(acteur)
        .bind(cmd.secretaire_user_id)
        .bind(presents as i16)
        .bind(quorum)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "seance",
            s.id,
            "seance_ouverte",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SEANCE_OUVERTE,
            s.id,
            None,
            json!({ "seance_id": s.id, "presents": presents, "quorum_atteint": quorum }),
            acteur,
        )
        .await?;
        let v = lire_seance(&mut tx, etab, s.id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Reporte une séance : faute de quorum (constaté sur les présents, nouvelle réunion sous cinq à dix jours qui
    /// délibère sans quorum), ou à la demande de la famille (nouvelle séance). Les procédures en attente passent à la
    /// nouvelle séance ; les sièges sont repris ; de nouvelles convocations sont à émettre.
    pub async fn discipline_reporter_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: ReporterSeance,
    ) -> Result<SeanceVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let detail = regles::texte(&cmd.detail, bornes::MOTIF).map_err(refus)?;
        let urgence =
            regles::texte_facultatif(cmd.urgence_motif.as_deref(), bornes::MOTIF).map_err(refus)?;
        let lieu = match cmd.lieu.as_deref() {
            Some(l) => Some(regles::texte(l, bornes::LIEU).map_err(refus)?),
            None => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat() != EtatSeance::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        let pc = profil_conseil(&mut tx, etab).await?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let premiere = jour_local(&mut tx, etab, s.debut).await?;
        let nouvelle = jour_local(&mut tx, etab, cmd.debut).await?;
        let sg = sieges(&mut tx, etab, s.id).await?;
        let seconde = cmd.motif == MotifReport::Quorum;
        if seconde {
            // Le défaut de quorum se constate à la date de la séance, sur les présents.
            if jour < premiere {
                return Err(refus(Refus::SeanceAVenir));
            }
            let siegeant: Vec<&SiegeVue> = sg.iter().filter(|x| x.deport_motif.is_none()).collect();
            if cmd
                .presents
                .iter()
                .any(|p| !siegeant.iter().any(|x| x.id == *p))
            {
                return Err(refus(Refus::NonMembre));
            }
            let presents = siegeant
                .iter()
                .filter(|x| cmd.presents.contains(&x.id))
                .count() as u8;
            if presents >= quorum_seance(&pc, &s, &sg) {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "le quorum est atteint : la séance peut s'ouvrir",
                ));
            }
            if s.seconde_reunion {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "une seconde réunion délibère sans quorum",
                ));
            }
            rc::date_report_quorum(premiere, nouvelle, urgence.is_some()).map_err(refus)?;
            for x in &siegeant {
                sqlx::query("UPDATE ent_dis_seance_siege SET present = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(x.id)
                    .bind(cmd.presents.contains(&x.id))
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            sqlx::query("UPDATE ent_dis_seance SET presents = $3, quorum_atteint = false WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(s.id)
                .bind(presents as i16)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            rc::date_seance(jour, nouvelle, pc.delai, pc.compte()).map_err(refus)?;
        }
        let numero = prochain_numero(&mut tx, etab, annee_scolaire(jour), "CD").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_seance (id, etablissement_id, numero, instance, formation, debut, lieu, delocalisee,
                                         delocalisation_motif, president_user_id, seconde_reunion, report_de,
                                         urgence_motif, cree_par)
             SELECT $3, etablissement_id, $4, instance, formation, $5, coalesce($6, lieu), delocalisee,
                    delocalisation_motif, president_user_id, $7, id, $8, $9
               FROM ent_dis_seance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(id)
        .bind(&numero)
        .bind(cmd.debut)
        .bind(&lieu)
        .bind(seconde)
        .bind(&urgence)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let attente: Vec<(Uuid, i16)> = sqlx::query_as(
            "SELECT procedure_id, ordre FROM ent_dis_seance_procedure
              WHERE etablissement_id = $1 AND seance_id = $2 AND issue IS NULL ORDER BY ordre",
        )
        .bind(etab)
        .bind(s.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (pid, ordre) in &attente {
            poser_issue(&mut tx, etab, s.id, *pid, "reportee").await?;
            inscrire(&mut tx, etab, id, *pid, *ordre, acteur).await?;
        }
        sqlx::query(
            "INSERT INTO ent_dis_seance_siege (id, etablissement_id, seance_id, membre_id, user_id, qualite,
                                               remplace_membre_id, deport_motif, deport_detail, deport_propose, arrete_par)
             SELECT gen_random_uuid(), etablissement_id, $3, membre_id, user_id, qualite, remplace_membre_id,
                    deport_motif, deport_detail, deport_propose, $4
               FROM ent_dis_seance_siege WHERE etablissement_id = $1 AND seance_id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_dis_seance SET etat = 'reportee', etat_motif = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(s.id)
            .bind(&detail)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "seance",
            s.id,
            "seance_reportee",
            Some(acteur),
            Origine::Ecran,
            Some(if seconde { "quorum" } else { "autre" }),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SEANCE_REPORTEE,
            s.id,
            None,
            json!({ "seance_id": s.id, "vers": id, "quorum": seconde }),
            acteur,
        )
        .await?;
        let v = lire_seance(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Annule une séance planifiée (motif) : ses procédures restent devant le conseil, à inscrire à une autre séance.
    pub async fn discipline_annuler_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        motif: &str,
    ) -> Result<SeanceVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let motif = regles::texte(motif, bornes::MOTIF).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat() != EtatSeance::Planifiee {
            return Err(refus(Refus::SeanceFigee));
        }
        let attente: Vec<Uuid> = sqlx::query_scalar(
            "SELECT procedure_id FROM ent_dis_seance_procedure WHERE etablissement_id = $1 AND seance_id = $2 AND issue IS NULL",
        )
        .bind(etab)
        .bind(s.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for pid in attente {
            poser_issue(&mut tx, etab, s.id, pid, "retiree").await?;
        }
        sqlx::query("UPDATE ent_dis_seance SET etat = 'annulee', etat_motif = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(s.id)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "seance",
            s.id,
            "seance_annulee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SEANCE_ANNULEE,
            s.id,
            None,
            json!({ "seance_id": s.id }),
            acteur,
        )
        .await?;
        let v = lire_seance(&mut tx, etab, s.id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Auditions, votes, décision (DIS-206 à DIS-209) ──────────────────────────────────────────────────────

    /// Enregistre une audition (résumé, ou silence de l'élève).
    pub async fn discipline_auditionner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: Auditionner,
    ) -> Result<AuditionVue, EntDbError> {
        let resume = regles::texte_facultatif(cmd.resume.as_deref(), bornes::RESUME_AUDITION)
            .map_err(refus)?;
        let libelle =
            regles::texte_facultatif(cmd.libelle.as_deref(), bornes::LIBELLE).map_err(refus)?;
        if cmd.silence && (cmd.qualite != QualiteAudition::Eleve || resume.is_some()) {
            return Err(refus(Refus::TexteVide));
        }
        if !cmd.silence && resume.is_none() {
            return Err(refus(Refus::TexteVide));
        }
        if cmd.user_id.is_some() && libelle.is_some() {
            return Err(refus(Refus::ImpliqueMalForme));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        self.d5_tenir(etab, acteur, role, &s).await?;
        if s.etat() != EtatSeance::Ouverte {
            return Err(refus(Refus::SeanceNonOuverte));
        }
        exiger_inscrite(&mut tx, etab, s.id, cmd.procedure_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_audition (id, etablissement_id, seance_id, procedure_id, qualite, user_id, libelle,
                                           resume, silence, saisie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(cmd.procedure_id)
        .bind(cmd.qualite.code())
        .bind(cmd.user_id)
        .bind(&libelle)
        .bind(&resume)
        .bind(cmd.silence)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "audition",
            id,
            "audition_saisie",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.qualite.code()),
        )
        .await?;
        let v = auditions_de(&mut tx, etab, "id", id)
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre les comptes d'un tour de vote à bulletin secret sur une proposition de sanction.
    pub async fn discipline_voter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: Voter,
    ) -> Result<VoteVue, EntDbError> {
        if cmd.categorie.exclusion_temporaire() != cmd.duree_jours.is_some()
            || cmd
                .duree_jours
                .is_some_and(|d| !(1..=rp::bornes::DUREE_EXCLUSION_MAX).contains(&d))
        {
            return Err(refus(Refus::DureeExclusion));
        }
        if cmd.avec_sursis && !cmd.categorie.sursis_admis() {
            return Err(refus(Refus::SursisNonAdmis));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        self.d5_tenir(etab, acteur, role, &s).await?;
        if s.etat() != EtatSeance::Ouverte {
            return Err(refus(Refus::SeanceNonOuverte));
        }
        exiger_inscrite(&mut tx, etab, s.id, cmd.procedure_id).await?;
        let (tours, adoptee): (i16, bool) = sqlx::query_as(
            "SELECT coalesce(max(tour), 0)::smallint, coalesce(bool_or(adoptee), false) FROM ent_dis_conseil_vote
              WHERE etablissement_id = $1 AND seance_id = $2 AND procedure_id = $3",
        )
        .bind(etab)
        .bind(s.id)
        .bind(cmd.procedure_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if adoptee || tours >= bornes::TOURS_MAX {
            return Err(refus(Refus::TransitionInterdite));
        }
        let votants = s.presents.unwrap_or(0);
        let comptes = Comptes {
            pour: cmd.pour,
            contre: cmd.contre,
            blancs_nuls: cmd.blancs_nuls,
        };
        let ok = rc::resultat_vote(comptes, votants, cmd.preponderante_pour).map_err(refus)?;
        let proposition = rc::libelle_proposition(cmd.categorie, cmd.duree_jours, cmd.avec_sursis);
        let id = Uuid::new_v4();
        let v: VoteVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_conseil_vote (id, etablissement_id, seance_id, procedure_id, tour, categorie, duree_jours,
                                               avec_sursis, proposition, pour, contre, blancs_nuls, preponderante,
                                               adoptee, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) RETURNING {COLONNES_VOTE}"
        ))
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(cmd.procedure_id)
        .bind(tours + 1)
        .bind(cmd.categorie.code())
        .bind(cmd.duree_jours)
        .bind(cmd.avec_sursis)
        .bind(&proposition)
        .bind(cmd.pour)
        .bind(cmd.contre)
        .bind(cmd.blancs_nuls)
        .bind(cmd.preponderante_pour.is_some())
        .bind(ok)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "vote",
            id,
            "vote_enregistre",
            Some(acteur),
            Origine::Ecran,
            Some(if ok { "adoptee" } else { "rejetee" }),
        )
        .await?;
        publier(&mut tx, etab, ev::CONSEIL_VOTE, s.id, None,
                json!({ "seance_id": s.id, "procedure_id": cmd.procedure_id, "tour": tours + 1, "adoptee": ok }), acteur)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Décision du conseil pour une procédure : la sanction adoptée au vote (contrôlée, motivée), notifiée le jour même
    /// par recommandé (et, sur demande, remise en séance), ou aucune sanction (motif).
    pub async fn discipline_conseil_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        cmd: DecisionConseil,
    ) -> Result<DecisionConseilVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::SanctionsPrononcer)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat() != EtatSeance::Ouverte {
            return Err(refus(Refus::SeanceNonOuverte));
        }
        exiger_inscrite(&mut tx, etab, s.id, cmd.procedure_id).await?;
        let p = lire_procedure(&mut tx, etab, cmd.procedure_id, true).await?;
        // Privé : le conseil rend un avis, la décision est un acte distinct du chef (lot D6, DIS-211).
        if p.cadre() != CadreProcedure::Eple {
            return Err(refus(Refus::ConseilConsultatif));
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        let parties = parties_decision(&mut tx, etab, p.id).await?;
        let (vue, autorite) = match (cmd.vote_id, cmd.sanction.as_ref()) {
            (Some(vote_id), Some(dec)) => {
                let v: VoteVue = sqlx::query_as(&format!(
                    "SELECT {COLONNES_VOTE} FROM ent_dis_conseil_vote
                      WHERE etablissement_id = $1 AND id = $2 AND seance_id = $3 AND procedure_id = $4"
                ))
                .bind(etab)
                .bind(vote_id)
                .bind(s.id)
                .bind(p.id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or(refus(Refus::PropositionNonAdoptee))?;
                if !v.adoptee
                    || v.categorie != dec.categorie.code()
                    || v.duree_jours != dec.duree_jours
                    || v.avec_sursis != (dec.sursis != Sursis::Aucun)
                {
                    return Err(refus(Refus::PropositionNonAdoptee));
                }
                controle(dec, jour, true)?;
                let motivation = rp::motivation(&dec.motivation).map_err(refus)?;
                let (sanction, al, autorite) = prononcer_tx(
                    &mut tx,
                    etab,
                    &p,
                    dec,
                    &motivation,
                    Prononce {
                        instance: &p.instance,
                        avis: None,
                        conseil: true,
                        remise_main_propre: cmd.remise_en_seance,
                    },
                    &parties,
                    jour,
                    acteur,
                )
                .await?;
                poser_issue(&mut tx, etab, s.id, p.id, "sanction").await?;
                (
                    DecisionConseilVue {
                        procedure_id: p.id,
                        sanction: Some(sanction),
                        alertes: al,
                        exemplaires: Vec::new(),
                        autorite_a_informer: autorite,
                    },
                    autorite,
                )
            }
            (None, None) => {
                let motif = regles::texte(
                    cmd.motif_sans_sanction.as_deref().unwrap_or(""),
                    bornes::MOTIF,
                )
                .map_err(refus)?;
                // Contre-revue M1 : une proposition adoptée au vote est la décision du conseil ; « aucune sanction »
                // n'est possible que si aucune ne l'a été.
                exiger_aucune_adoptee(&mut tx, etab, s.id, p.id).await?;
                // Le conseil saisi peut ne prononcer aucune sanction (art. R. 511-13).
                classer_tx(&mut tx, etab, &p, &motif, &parties, acteur).await?;
                poser_issue(&mut tx, etab, s.id, p.id, "sans_sanction").await?;
                (
                    DecisionConseilVue {
                        procedure_id: p.id,
                        sanction: None,
                        alertes: Vec::new(),
                        exemplaires: Vec::new(),
                        autorite_a_informer: false,
                    },
                    false,
                )
            }
            _ => return Err(refus(Refus::PropositionNonAdoptee)),
        };
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            "conseil_decide",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(&mut tx, etab, ev::CONSEIL_DECIDE, s.id, Some(p.eleve_id),
                json!({ "seance_id": s.id, "procedure_id": p.id,
                        "sanction_id": vue.sanction.as_ref().map(|x| x.id), "autorite_a_informer": autorite }), acteur)
            .await?;
        let exemplaires = exemplaires_decision(&mut tx, etab, p.id).await?;
        tx.commit().await.map_err(db)?;
        Ok(DecisionConseilVue { exemplaires, ..vue })
    }

    /// Clôt la séance : toutes ses procédures sont tranchées ; le procès-verbal est rédigé (présents, griefs,
    /// auditions, votes, décisions) et attend les signatures ; la copie au recteur est due sous cinq jours.
    pub async fn discipline_clore_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        self.d5_gerer(etab, acteur, role).await?;
        if s.etat() != EtatSeance::Ouverte {
            return Err(refus(Refus::SeanceNonOuverte));
        }
        let ins = inscriptions(&mut tx, etab, s.id).await?;
        if ins.iter().any(|i| i.issue.is_none()) {
            return Err(refus(Refus::ProceduresEnAttente));
        }
        let sg = sieges(&mut tx, etab, s.id).await?;
        let auditions = auditions_de(&mut tx, etab, "seance_id", s.id).await?;
        let votes = votes_de(&mut tx, etab, "seance_id", s.id).await?;
        let noms: Vec<(Uuid, Option<String>)> =
            sqlx::query_as("SELECT id, display_name FROM ent_user WHERE id = ANY($1)")
                .bind(vec![
                    s.president_user_id,
                    s.secretaire_user_id.unwrap_or(s.president_user_id),
                ])
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let nom = |u: Uuid| {
            noms.iter()
                .find(|(i, _)| *i == u)
                .and_then(|(_, n)| n.clone())
                .unwrap_or_else(|| "—".into())
        };
        let mut faits: Vec<(Uuid, String, String)> = Vec::new();
        for i in &ins {
            let (f, cat): (String, Option<String>) = sqlx::query_as(
                "SELECT p.faits_reproches,
                        (SELECT s.categorie FROM ent_dis_sanction s WHERE s.etablissement_id = p.etablissement_id
                            AND s.procedure_id = p.id AND s.etat <> 'annulee' ORDER BY s.cree_le DESC LIMIT 1)
                   FROM ent_dis_procedure p WHERE p.etablissement_id = $1 AND p.id = $2",
            )
            .bind(etab)
            .bind(i.procedure_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let decision = match (
                i.issue.as_deref(),
                cat.as_deref().and_then(CategorieSanction::parse),
            ) {
                (Some("avis"), _) => avis_de(&mut tx, etab, s.id, i.procedure_id).await?,
                (Some("sanction"), Some(c)) => c.libelle().to_string(),
                (Some("reportee"), _) => "examen reporté".to_string(),
                (Some("retiree"), _) => "procédure retirée de la séance".to_string(),
                _ => "aucune sanction".to_string(),
            };
            faits.push((i.procedure_id, f, decision));
        }
        let jour = jour_local(&mut tx, etab, s.debut).await?;
        let pc = profil_conseil(&mut tx, etab).await?;
        let pv = rc::Pv {
            date: jour,
            lieu: &s.lieu,
            departemental: s.departemental(),
            consultatif: pc.prive(),
            seconde_reunion: s.seconde_reunion,
            presents: sg
                .iter()
                .filter(|x| x.present == Some(true))
                .filter_map(|x| {
                    QualiteMembre::parse(&x.qualite).map(|q| (q, x.nom.as_deref().unwrap_or("—")))
                })
                .collect(),
            excuses: sg.iter().filter(|x| x.present != Some(true)).count(),
            president: &nom(s.president_user_id),
            secretaire: &nom(s.secretaire_user_id.unwrap_or(s.president_user_id)),
            procedures: ins
                .iter()
                .zip(faits.iter())
                .map(|(i, (_, f, d))| rc::ProcedurePv {
                    numero: &i.numero,
                    faits: f,
                    auditions: auditions
                        .iter()
                        .filter(|a| a.procedure_id == i.procedure_id)
                        .map(|a| rc::AuditionPv {
                            qualite: QualiteAudition::parse(&a.qualite)
                                .unwrap_or(QualiteAudition::Autre),
                            nom: a.nom.as_deref().unwrap_or(if a.qualite == "eleve" {
                                "L'élève"
                            } else {
                                "—"
                            }),
                            resume: a.resume.as_deref(),
                            silence: a.silence,
                        })
                        .collect(),
                    votes: votes
                        .iter()
                        .filter(|v| v.procedure_id == i.procedure_id)
                        .map(|v| rc::VotePv {
                            tour: v.tour,
                            proposition: &v.proposition,
                            comptes: Comptes {
                                pour: v.pour,
                                contre: v.contre,
                                blancs_nuls: v.blancs_nuls,
                            },
                            preponderante: v.preponderante,
                            adoptee: v.adoptee,
                        })
                        .collect(),
                    decision: d,
                })
                .collect(),
        };
        let texte = rc::texte_pv(&pv);
        sqlx::query(
            "UPDATE ent_dis_seance SET etat = 'tenue', tenue_le = now(), pv_texte = $3, copie_recteur_due_le = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(&texte)
        // Privé : aucune transmission au recteur (§5.4).
        .bind(if pc.prive() { None } else { Some(rc::copie_recteur_due(jour)) })
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "seance",
            s.id,
            "seance_tenue",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SEANCE_TENUE,
            s.id,
            None,
            json!({ "seance_id": s.id }),
            acteur,
        )
        .await?;
        let v = lire_seance(&mut tx, etab, s.id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Signature du procès-verbal par le président ou par le secrétaire de séance (chacun la sienne, une fois).
    pub async fn discipline_signer_pv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceVue, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff() || r == Role::Parent || r == Role::Eleve)
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if s.etat() != EtatSeance::Tenue || s.pv_texte.is_none() {
            return Err(refus(Refus::SeanceNonOuverte));
        }
        let colonne = if acteur == s.president_user_id && s.pv_president_le.is_none() {
            "pv_president_le"
        } else if Some(acteur) == s.secretaire_user_id && s.pv_secretaire_le.is_none() {
            "pv_secretaire_le"
        } else if acteur == s.president_user_id || Some(acteur) == s.secretaire_user_id {
            return Err(refus(Refus::PvSigne));
        } else {
            return Err(refus(Refus::NonMembre));
        };
        sqlx::query(&format!(
            "UPDATE ent_dis_seance SET {colonne} = now() WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(s.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "seance",
            s.id,
            "pv_signe",
            Some(acteur),
            Origine::Ecran,
            Some(colonne),
        )
        .await?;
        let v = lire_seance(&mut tx, etab, s.id, false).await?;
        if v.pv_president_le.is_some() && v.pv_secretaire_le.is_some() {
            publier(
                &mut tx,
                etab,
                ev::PV_SIGNE,
                s.id,
                None,
                json!({ "seance_id": s.id }),
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Copie du procès-verbal signé adressée au recteur (D511-42).
    pub async fn discipline_copie_recteur_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceVue, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, true).await?;
        if profil_conseil(&mut tx, etab).await?.prive() {
            return Err(refus(Refus::InstancePublique));
        }
        if s.pv_president_le.is_none() || s.pv_secretaire_le.is_none() {
            return Err(refus(Refus::PvNonSigne));
        }
        if s.copie_recteur_le.is_some() {
            return Err(refus(Refus::DejaRepondu));
        }
        sqlx::query(
            "UPDATE ent_dis_seance SET copie_recteur_le = now(), copie_recteur_par = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "seance",
            s.id,
            "copie_recteur",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::COPIE_RECTEUR,
            s.id,
            None,
            json!({ "seance_id": s.id }),
            acteur,
        )
        .await?;
        let v = lire_seance(&mut tx, etab, s.id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Accès des membres au dossier (DIS-204) ──────────────────────────────────────────────────────────────

    /// Dossier d'une procédure pour un membre qui siège : faits, pièces de la procédure, défense écrite, antécédents
    /// non effacés ; jusqu'à deux jours après la séance ; chaque lecture est tracée.
    pub async fn discipline_dossier_membre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance_id: Uuid,
        procedure_id: Uuid,
    ) -> Result<DossierMembre, EntDbError> {
        if Role::parse(role).is_none() {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = lire_seance(&mut tx, etab, seance_id, false)
            .await
            .map_err(|_| interdit())?;
        let siege: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_dis_seance_siege WHERE etablissement_id = $1 AND seance_id = $2
                              AND user_id = $3 AND deport_motif IS NULL)",
        )
        .bind(etab)
        .bind(s.id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let inscrite: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_dis_seance_procedure WHERE etablissement_id = $1 AND seance_id = $2
                              AND procedure_id = $3)",
        )
        .bind(etab)
        .bind(s.id)
        .bind(procedure_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !siege || !inscrite || matches!(s.etat(), EtatSeance::Annulee | EtatSeance::Reportee) {
            return Err(interdit());
        }
        let jour = aujourdhui(&mut tx, etab).await?;
        let jusqu = rc::acces_membres_jusqu_au(jour_local(&mut tx, etab, s.debut).await?);
        if jour > jusqu {
            return Err(refus(Refus::AccesMembreClos));
        }
        let p = lire_procedure(&mut tx, etab, procedure_id, false).await?;
        let pieces: Vec<PieceVue> = sqlx::query_as(
            "SELECT id, nature, contenu, emise_le, sanction_id FROM ent_dis_piece
              WHERE etablissement_id = $1 AND procedure_id = $2 AND efface_le IS NULL
                AND nature IN ('information_prealable', 'mesure_conservatoire', 'levee_mesure')
              ORDER BY emise_le",
        )
        .bind(etab)
        .bind(p.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let defenses: Vec<String> = sqlx::query_scalar(
            "SELECT texte FROM ent_dis_defense WHERE etablissement_id = $1 AND procedure_id = $2 AND nature = 'ecrite'
                AND texte IS NOT NULL AND efface_le IS NULL ORDER BY tenue_le",
        )
        .bind(etab)
        .bind(p.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let antecedents: Vec<AntecedentVue> = sqlx::query_as(
            "SELECT categorie, decision_le, sursis FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND eleve_id = $2 AND procedure_id <> $3 AND etat IN ('prononcee', 'notifiee')
              ORDER BY decision_le",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .bind(p.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            "dossier_consulte_membre",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::DOSSIER_MEMBRE_CONSULTE,
            p.id,
            Some(p.eleve_id),
            json!({ "seance_id": s.id, "procedure_id": p.id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DossierMembre {
            procedure_id: p.id,
            numero: p.numero.clone(),
            faits_reproches: p.faits_reproches.clone(),
            pieces,
            defenses_ecrites: defenses,
            antecedents,
            accessible_jusqu_au: jusqu,
        })
    }

    // ── Recours (DIS-187 à DIS-189) ─────────────────────────────────────────────────────────────────────────

    /// Enregistre un recours reçu contre une sanction : délai vérifié (sans refuser un recours tardif, que l'autorité
    /// déclarera irrecevable), échéance de la décision, **gel** du dossier tant qu'il court (D7).
    pub async fn discipline_former_recours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: FormerRecours,
    ) -> Result<RecoursVue, EntDbError> {
        self.d5_recours(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let s = lire_sanction(&mut tx, etab, cmd.sanction_id).await?;
        if !matches!(s.etat.as_str(), "prononcee" | "notifiee") {
            return Err(refus(Refus::TransitionInterdite));
        }
        let instance: String = sqlx::query_scalar(
            "SELECT prononcee_par_instance FROM ent_dis_sanction WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let conseil = matches!(instance.as_str(), "conseil" | "conseil_departemental");
        let p = lire_procedure(&mut tx, etab, s.procedure_id, false).await?;
        let pc = profil_conseil(&mut tx, etab).await?;
        rc::recours_admis(
            cmd.nature,
            conseil,
            cmd.auteur,
            p.cadre(),
            pc.recours_interne,
        )
        .map_err(refus)?;
        let majeur =
            crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, etab, s.eleve_id, jour).await?;
        match (cmd.auteur, majeur) {
            (AuteurRecours::EleveMajeur, false) | (AuteurRecours::Representant, true) => {
                return Err(refus(Refus::DemandeurNonQualifie));
            }
            _ => {}
        }
        if cmd.forme_le > jour {
            return Err(refus(Refus::DateFuture));
        }
        if cmd.forme_le < s.decision_le {
            return Err(refus(Refus::DateTropAncienne));
        }
        let au_plus_tard = match s.notifiee_le {
            Some(t) => {
                rc::recours_forme_au_plus_tard(cmd.nature, jour_local(&mut tx, etab, t).await?)
            }
            None => None,
        };
        let dans_le_delai = au_plus_tard.is_none_or(|d| cmd.forme_le <= d);
        let due = rc::decision_recours_due(cmd.nature, cmd.forme_le);
        // Gel du dossier (07 D53) : ni effacement ni élimination tant que le recours court.
        let revue = ent_discipline::effacement::revue_gel(due.filter(|d| *d > jour), jour, jour)
            .or_else(|_| ent_discipline::effacement::revue_gel(None, jour, jour))
            .map_err(refus)?;
        let gel = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_gel (id, etablissement_id, eleve_id, motif_code, reference, motivation, debut, revue_le,
                                      pose_par)
             VALUES ($1, $2, $3, 'recours', $4, $5, $6, $7, $8)",
        )
        .bind(gel)
        .bind(etab)
        .bind(s.eleve_id)
        .bind(format!("{} du {}", cmd.nature.libelle(), cmd.forme_le.format("%d/%m/%Y")))
        .bind(format!("Recours enregistré contre la sanction {} : le dossier est gelé tant qu'il court.", s.numero))
        .bind(jour)
        .bind(revue)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query_as::<_, RecoursVue>(&format!(
            "INSERT INTO ent_dis_recours (id, etablissement_id, sanction_id, eleve_id, nature, auteur, forme_le,
                                          au_plus_tard, dans_le_delai, decision_due_le, gel_id, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING {COLONNES_RECOURS}"
        ))
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(s.eleve_id)
        .bind(cmd.nature.code())
        .bind(cmd.auteur.code())
        .bind(cmd.forme_le)
        .bind(au_plus_tard)
        .bind(dans_le_delai)
        .bind(due)
        .bind(gel)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await;
        let v = match r {
            Ok(v) => v,
            Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "un recours est déjà ouvert contre cette sanction",
                ));
            }
            Err(e) => return Err(db(e)),
        };
        journaliser(
            &mut tx,
            etab,
            "gel",
            gel,
            "gel_pose",
            Some(acteur),
            Origine::Systeme,
            Some("recours"),
        )
        .await?;
        journaliser(
            &mut tx,
            etab,
            "recours",
            id,
            "recours_forme",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.nature.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::GEL_POSE,
            gel,
            Some(s.eleve_id),
            json!({ "gel_id": gel, "motif": "recours" }),
            acteur,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::RECOURS_FORME,
            id,
            Some(s.eleve_id),
            json!({ "recours_id": id, "sanction_id": s.id, "nature": cmd.nature.code(),
                        "dans_le_delai": dans_le_delai }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre l'issue d'un recours et ses effets : annulation (effets cessés), réforme (la sanction est annulée et
    /// remplacée par la décision de l'autorité, notifiée à sa date), confirmation, irrecevabilité ou désistement ;
    /// le gel posé par le recours est levé.
    pub async fn discipline_trancher_recours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        recours_id: Uuid,
        cmd: TrancherRecours,
    ) -> Result<RecoursVue, EntDbError> {
        self.d5_recours(etab, acteur, role).await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let motif = regles::texte(&cmd.motif, bornes::MOTIF).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let r: RecoursVue = sqlx::query_as(&format!(
            "SELECT {COLONNES_RECOURS} FROM ent_dis_recours WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(recours_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if r.issue.is_some() {
            return Err(refus(Refus::RecoursTranche));
        }
        if cmd.issue_le > jour {
            return Err(refus(Refus::DateFuture));
        }
        if cmd.issue_le < r.forme_le {
            return Err(refus(Refus::DateTropAncienne));
        }
        let s = lire_sanction(&mut tx, etab, r.sanction_id).await?;
        let nature = NatureRecours::parse(&r.nature).unwrap_or(NatureRecours::Gracieux);
        let mut nouvelle = None;
        match (cmd.issue, cmd.reforme.as_ref()) {
            (IssueRecours::Reformee, Some(dec)) => {
                let par_autorite = nature == NatureRecours::AppelRecteur
                    || nature == NatureRecours::Hierarchique
                    || nature == NatureRecours::ContentieuxAdministratif;
                controle(dec, cmd.issue_le, par_autorite)?;
                let motivation = rp::motivation(&dec.motivation).map_err(refus)?;
                let p = lire_procedure(&mut tx, etab, s.procedure_id, true).await?;
                annuler_tx(
                    &mut tx,
                    etab,
                    &s,
                    &format!("Réformée sur recours : {motif}"),
                    acteur,
                )
                .await?;
                let instance = if par_autorite { "recteur" } else { "chef" };
                let notifiee = Utc::now();
                let n = inserer_sanction(
                    &mut tx,
                    etab,
                    &p,
                    dec,
                    &motivation,
                    instance,
                    cmd.issue_le,
                    Some((notifiee, cmd.issue_le)),
                    None,
                    acteur,
                )
                .await?;
                journaliser(
                    &mut tx,
                    etab,
                    "sanction",
                    n.id,
                    "sanction_reformee",
                    Some(acteur),
                    Origine::Ecran,
                    Some(nature.code()),
                )
                .await?;
                crate::discipline_d4::sanction_notifiee_tx(&mut tx, etab, n.id, jour, acteur)
                    .await?;
                publier(
                    &mut tx,
                    etab,
                    ev::SANCTION_REFORMEE,
                    n.id,
                    Some(n.eleve_id),
                    json!({ "sanction_id": n.id, "ancienne_sanction_id": s.id, "recours_id": r.id,
                                "categorie": dec.categorie.code(), "famille": true }),
                    acteur,
                )
                .await?;
                nouvelle = Some(n.id);
            }
            (IssueRecours::Reformee, None) | (_, Some(_)) => {
                return Err(refus(Refus::PropositionNonAdoptee))
            }
            (IssueRecours::Annulee, None) => {
                annuler_tx(
                    &mut tx,
                    etab,
                    &s,
                    &format!("Annulée sur recours : {motif}"),
                    acteur,
                )
                .await?;
            }
            (
                IssueRecours::Confirmee | IssueRecours::Irrecevable | IssueRecours::Desistement,
                None,
            ) => {}
        }
        let v: RecoursVue = sqlx::query_as(&format!(
            "UPDATE ent_dis_recours SET issue = $3, issue_le = $4, issue_motif = $5, sanction_nouvelle_id = $6,
                    tranche_par = $7
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES_RECOURS}"
        ))
        .bind(etab)
        .bind(r.id)
        .bind(cmd.issue.code())
        .bind(cmd.issue_le)
        .bind(&motif)
        .bind(nouvelle)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(g) = r.gel_id {
            let leve = sqlx::query(
                "UPDATE ent_dis_gel SET leve_le = now(), leve_par = $3, levee_motif = $4
                  WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL",
            )
            .bind(etab)
            .bind(g)
            .bind(acteur)
            .bind(format!(
                "Recours tranché : {}.",
                cmd.issue.libelle().to_lowercase()
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if leve > 0 {
                journaliser(
                    &mut tx,
                    etab,
                    "gel",
                    g,
                    "gel_leve",
                    Some(acteur),
                    Origine::Systeme,
                    Some("recours"),
                )
                .await?;
                publier(
                    &mut tx,
                    etab,
                    ev::GEL_LEVE,
                    g,
                    Some(r.eleve_id),
                    json!({ "gel_id": g }),
                    acteur,
                )
                .await?;
            }
        }
        journaliser(
            &mut tx,
            etab,
            "recours",
            r.id,
            "recours_tranche",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.issue.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::RECOURS_TRANCHE,
            r.id,
            Some(r.eleve_id),
            json!({ "recours_id": r.id, "issue": cmd.issue.code(), "sanction_nouvelle_id": nouvelle,
                        "famille": true }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Recours d'une sanction.
    pub async fn discipline_recours_sanction_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
    ) -> Result<Vec<RecoursVue>, EntDbError> {
        self.d5_recours(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "SELECT {COLONNES_RECOURS} FROM ent_dis_recours WHERE etablissement_id = $1 AND sanction_id = $2 ORDER BY cree_le"
        ))
        .bind(etab)
        .bind(sanction_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Dossier d'appel (DIS-188) : la procédure (pièces, preuves de remise, défense), les séances (procès-verbal), les
    /// votes, les auditions et les recours. Export tracé.
    pub async fn discipline_dossier_appel_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
    ) -> Result<DossierAppel, EntDbError> {
        self.d5_recours(etab, acteur, role).await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let (sanction, procedure_id) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let s = lire_sanction(&mut tx, etab, sanction_id).await?;
            tx.commit().await.map_err(db)?;
            // Contre-revue M2 : une sanction effacée (R511-13 IV) n'est plus exportée ; ses textes sont à l'archive,
            // ouverte sur motif tracé (lot D7). Le procès-verbal et les votes ne ressortent pas par ce chemin.
            if s.etat == "effacee" {
                return Err(sanction_effacee());
            }
            let pid = s.procedure_id;
            (s, pid)
        };
        let procedure = self
            .discipline_procedure_for_actor(etab, acteur, role, procedure_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seances: Vec<SeanceVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_SEANCE} FROM ent_dis_seance s WHERE s.etablissement_id = $1
                AND EXISTS (SELECT 1 FROM ent_dis_seance_procedure i WHERE i.etablissement_id = s.etablissement_id
                              AND i.seance_id = s.id AND i.procedure_id = $2)
              ORDER BY s.debut"
        ))
        .bind(etab)
        .bind(procedure_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let votes = votes_de(&mut tx, etab, "procedure_id", procedure_id).await?;
        let auditions = auditions_de(&mut tx, etab, "procedure_id", procedure_id).await?;
        let recours: Vec<RecoursVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_RECOURS} FROM ent_dis_recours WHERE etablissement_id = $1 AND sanction_id = $2 ORDER BY cree_le"
        ))
        .bind(etab)
        .bind(sanction_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "sanction",
            sanction_id,
            "dossier_appel_exporte",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::DOSSIER_APPEL_EXPORTE,
            sanction_id,
            Some(sanction.eleve_id),
            json!({ "sanction_id": sanction_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DossierAppel {
            sanction,
            procedure,
            seances,
            votes,
            auditions,
            recours,
        })
    }

    /// Séances où l'acteur siège sans déport, tant que son accès au dossier est ouvert ou que sa signature de
    /// secrétaire est attendue. Aucun droit d'action : le siège fait foi, comme pour le dossier (DIS-204).
    pub async fn discipline_mes_seances_conseil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MaSeanceConseil>, EntDbError> {
        if Role::parse(role).is_none() {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let seances: Vec<SeanceVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_SEANCE} FROM ent_dis_seance s
              WHERE s.etablissement_id = $1 AND s.etat IN ('planifiee', 'ouverte', 'tenue')
                AND EXISTS (SELECT 1 FROM ent_dis_seance_siege x
                             WHERE x.etablissement_id = s.etablissement_id AND x.seance_id = s.id AND x.user_id = $2
                               AND x.deport_motif IS NULL)
                AND (s.debut >= now() - interval '30 days'
                     OR (s.secretaire_user_id = $2 AND s.pv_secretaire_le IS NULL))
              ORDER BY s.debut, s.id"
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for s in seances {
            let jusqu = rc::acces_membres_jusqu_au(jour_local(&mut tx, etab, s.debut).await?);
            let secretaire = s.secretaire_user_id == Some(acteur) && s.pv_secretaire_le.is_none();
            let ouvert = jour <= jusqu;
            if !(ouvert || secretaire) {
                continue;
            }
            let dossiers = if ouvert {
                inscriptions(&mut tx, etab, s.id)
                    .await?
                    .into_iter()
                    .map(|i| DossierDeSeance {
                        procedure_id: i.procedure_id,
                        numero: i.numero,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            v.push(MaSeanceConseil {
                id: s.id,
                numero: s.numero,
                debut: s.debut,
                lieu: s.lieu,
                etat: s.etat,
                secretaire,
                accessible_jusqu_au: jusqu,
                dossiers,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Tâches du conseil : séances à venir, copies du procès-verbal au recteur dues, recours à trancher.
    pub async fn discipline_taches_conseil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<TachesConseil, EntDbError> {
        self.d5_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let seances_a_venir = sqlx::query_as(&format!(
            "SELECT {COLONNES_SEANCE} FROM ent_dis_seance WHERE etablissement_id = $1 AND etat IN ('planifiee', 'ouverte')
              ORDER BY debut"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let copies = sqlx::query_as(&format!(
            "SELECT {COLONNES_SEANCE} FROM ent_dis_seance WHERE etablissement_id = $1 AND etat = 'tenue'
                AND copie_recteur_due_le IS NOT NULL AND copie_recteur_le IS NULL ORDER BY copie_recteur_due_le"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let recours = sqlx::query_as(&format!(
            "SELECT {COLONNES_RECOURS} FROM ent_dis_recours WHERE etablissement_id = $1 AND issue IS NULL
              ORDER BY decision_due_le NULLS LAST, forme_le"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(TachesConseil {
            seances_a_venir,
            copies_recteur_dues: copies,
            recours_a_trancher: recours,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refus_classes() {
        assert!(matches!(
            refus(Refus::QuorumNonAtteint),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
        assert!(matches!(
            refus(Refus::AccesMembreClos),
            EntDbError::Refus(RefusMetier::Interdit, _)
        ));
        assert!(matches!(
            refus(Refus::VoteIncoherent),
            EntDbError::Refus(RefusMetier::Invalide, _)
        ));
    }

    #[test]
    fn rentree() {
        let d = |y, m, j| NaiveDate::from_ymd_opt(y, m, j).unwrap();
        assert_eq!(rentree_de(d(2027, 3, 1)), d(2026, 9, 1));
        assert_eq!(rentree_de(d(2026, 9, 1)), d(2026, 9, 1));
    }
}
