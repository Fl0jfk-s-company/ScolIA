//! Socle 13, lot D3 « procédure du chef d'établissement et sanctions » : dépôt de la brique `discipline`
//! (`13_DISCIPLINE.md` §8.6, §8.7, §15, §16, §19.4, §21, §22, §25, §32 ; migrations 2265 et 2275). Règles pures :
//! `ent_discipline::procedures`.
//!
//! Ce que porte ce module :
//! - **demande** d'engagement par la vie scolaire et **renoncement** motivé de la direction, impossible quand les
//!   faits imposent l'engagement (DIS-160, DIS-162, R-DS11) ; liste des engagements **dus** (tâche bloquante) ;
//! - **engagement** d'une procédure pour **un** élève (DIS-161, R-DS1) : incidents rattachés dont il est auteur
//!   présumé (jonction ; un fait × élève ne fonde qu'une procédure active, R-DS3), faits reprochés contrôlés (aucun
//!   autre élève nommé, R-DS6), obligations calculées **pour cet élève** (R-DS36), cadre et délai **figés** depuis
//!   le profil (R-DS34), destinataires **dus** calculés depuis les liens actifs (élève ; titulaires de l'autorité
//!   parentale s'il est mineur ; parents d'un majeur seulement s'il l'a choisi, R-DS12, R-DS44) ;
//! - **pièces** émises au contenu figé (information préalable avec le droit de se taire, mesure conservatoire,
//!   notification avec voies et délais de recours et date d'effacement, classement, information du parent sans
//!   exercice, réponse à une demande de saisine ; §16) et **exemplaires** remis avec leur preuve : coffre ouvert après
//!   authentification forte, remise contre signature, recommandé (présentation, avis, distribution, non réclamé),
//!   refus avec témoin, bordereau des recommandés ; **date retenue** calculée par le serveur, une date déclarée sans
//!   pièce ne courant qu'à partir de la saisie (R-DS10, R-DS33 à R-DS35) ;
//! - **frise des délais** et liste « avant de pouvoir décider » (DIS-164, §8.7) ; **défense** (orale, écrite,
//!   consultation du dossier, silence, rendez-vous, interprète ; DIS-165, DIS-166, DIS-175, R-DS42) ;
//! - **mesure conservatoire** bornée par le délai de défense, notifiée par remise ou recommandé (DIS-167, RG-15) ;
//! - **sanction structurée** (DIS-168) : échelle fermée, compétence du chef, jours <= 8, sursis, alternative,
//!   motivation contrôlée, date d'effacement ; alertes non bloquantes (même fait déjà puni, sursis en cours, PPS) ;
//!   notification (DIS-171), classement (DIS-169), abandon (DIS-172), suspension (RG-29), annulation (DIS-190) ;
//! - vues : procédures en cours par échéance (DIS-173), procédure détaillée, **vue famille et élève** (DIS-174) avec
//!   « vos droits » (DIS-277) et dépôt d'observations ; personne qui assiste (DIS-176) ; PPS (DIS-309) ; droit de se
//!   taire expliqué (DIS-310) ; choix de l'élève majeur (DIS-311) ; version occultée (DIS-307) ; protection
//!   fonctionnelle (DIS-285) ; demande écrite de saisine (DIS-321) ;
//! - **effacement** R511-13 IV des nouvelles sanctions, en profondeur, dans la tâche quotidienne de D0.
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; journal du socle et événements dans la transaction du
//! fait (R-DS30, R-DS31). Aucun contrôle de rôle codé en dur : les actions D-017, et le lien famille pour les
//! familles.

use crate::discipline_d1::{
    annee_scolaire, journaliser, noms_proteges, prochain_numero, publier, refus as refus_d1,
};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::contenu;
use ent_discipline::evenements as ev;
use ent_discipline::procedures::{
    self as rp, bornes, FaitsRemise, GesteProcedure, Manque, Obligations,
};
use ent_discipline::regles::{self, Refus};
use ent_discipline::{
    CadreProcedure, CategorieSanction, CodeFait, EtatProcedure, EtatRemise, FondementMesure,
    ModeRemise, NatureDefense, NaturePieceProcedure, Origine, QualiteDestinataire, ServiceAnnexe,
    Sursis,
};
use ent_events::{AggregateKind, MetierEventDraft};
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
        DejaPoursuivi
        | DecisionImpossible
        | MesureEnCours
        | PieceNonAdmise
        | DejaRepondu
        | RenoncementImpossible => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        HorsCompetence | ReserveeFamille => EntDbError::Refus(RefusMetier::Interdit, r.message()),
        _ => refus_d1(r),
    }
}

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes et vues
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct EngagerProcedure {
    pub etablissement_id: Uuid,
    pub eleve_id: Uuid,
    pub incident_ids: Vec<Uuid>,
    pub faits_reproches: String,
    /// Demande de la vie scolaire à laquelle l'engagement répond (DIS-160).
    pub demande_id: Option<Uuid>,
    pub origine: Origine,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DestinataireVue {
    pub id: Uuid,
    pub qualite: String,
    pub user_id: Option<Uuid>,
    pub nom: Option<String>,
    pub qualite_libre: Option<String>,
    pub raison: String,
    pub retire_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcedureEngagee {
    pub id: Uuid,
    pub numero: String,
    pub engagement_obligatoire: Option<&'static str>,
    pub saisine_obligatoire: Option<&'static str>,
    pub destinataires: Vec<DestinataireVue>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct ProcRow {
    pub(crate) id: Uuid,
    pub(crate) numero: String,
    pub(crate) eleve_id: Uuid,
    pub(crate) cadre: String,
    pub(crate) instance: String,
    pub(crate) etat: String,
    pub(crate) faits_reproches: String,
    pub(crate) engagement_obligatoire: Option<String>,
    pub(crate) saisine_obligatoire: Option<String>,
    pub(crate) delai_defense_jours: i16,
    pub(crate) jours_mode: String,
    #[allow(dead_code)]
    pub(crate) engagee_par: Uuid,
    pub(crate) engagee_le: DateTime<Utc>,
    pub(crate) information_emise_le: Option<DateTime<Utc>>,
    pub(crate) notification_effective_le: Option<DateTime<Utc>>,
    pub(crate) decision_possible_le: Option<NaiveDate>,
    pub(crate) etat_motif: Option<String>,
    pub(crate) referent_pps_informe_le: Option<DateTime<Utc>>,
    pub(crate) silence_explique_le: Option<DateTime<Utc>>,
}

pub(crate) const COLONNES_PROC: &str = "id, numero, eleve_id, cadre, instance, etat, faits_reproches, engagement_obligatoire, \
    saisine_obligatoire, delai_defense_jours, jours_mode, engagee_par, engagee_le, information_emise_le, \
    notification_effective_le, decision_possible_le, etat_motif, referent_pps_informe_le, silence_explique_le";

impl ProcRow {
    pub(crate) fn etat(&self) -> EtatProcedure {
        EtatProcedure::parse(&self.etat).unwrap_or(EtatProcedure::Engagee)
    }
    pub(crate) fn cadre(&self) -> CadreProcedure {
        CadreProcedure::parse(&self.cadre).unwrap_or(CadreProcedure::Eple)
    }
}

/// Frise des délais (DIS-164), calculée par le serveur.
#[derive(Debug, Clone, Serialize)]
pub struct Frise {
    pub engagee_le: DateTime<Utc>,
    pub information_emise_le: Option<DateTime<Utc>>,
    pub notification_effective_le: Option<DateTime<Utc>>,
    pub fin_delai_defense: Option<NaiveDate>,
    pub decision_possible_le: Option<NaiveDate>,
    pub mesure_debut: Option<NaiveDate>,
    pub mesure_fin: Option<NaiveDate>,
    pub decision_le: Option<NaiveDate>,
    pub notifiee_le: Option<DateTime<Utc>>,
    pub recours_jusqu_au: Option<NaiveDate>,
    pub efface_prevu_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ExemplaireVue {
    pub id: Uuid,
    pub piece_id: Uuid,
    pub nature: String,
    pub destinataire_id: Uuid,
    pub qualite: String,
    pub nom: Option<String>,
    pub mode: String,
    pub etat: String,
    pub numero_envoi: Option<String>,
    pub presentee_le: Option<DateTime<Utc>>,
    pub distribuee_le: Option<DateTime<Utc>>,
    pub date_retenue: Option<DateTime<Utc>>,
    pub date_declaree: bool,
    pub bordereau_id: Option<Uuid>,
    pub protegee: bool,
    pub emise_le: DateTime<Utc>,
}

pub(crate) const SELECT_EXEMPLAIRE: &str = "SELECT x.id, x.piece_id, p.nature, x.destinataire_id, d.qualite,
        coalesce(d.libelle, u.display_name, CASE WHEN d.qualite = 'eleve' THEN e.prenom || ' ' || e.nom END) AS nom,
        x.mode, x.etat, x.numero_envoi, x.presentee_le, x.distribuee_le, x.date_retenue, x.date_declaree,
        x.bordereau_id, x.protegee, x.emise_le
   FROM ent_dis_piece_emise x
   JOIN ent_dis_piece p ON p.etablissement_id = x.etablissement_id AND p.id = x.piece_id
   JOIN ent_dis_procedure_destinataire d ON d.etablissement_id = x.etablissement_id AND d.id = x.destinataire_id
   JOIN ent_dis_procedure r ON r.etablissement_id = x.etablissement_id AND r.id = x.procedure_id
   JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
   LEFT JOIN ent_user u ON u.id = d.user_id";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PieceVue {
    pub id: Uuid,
    pub nature: String,
    pub contenu: String,
    pub emise_le: DateTime<Utc>,
    pub sanction_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DefenseVue {
    pub id: Uuid,
    pub nature: String,
    pub par_la_famille: bool,
    pub texte: Option<String>,
    pub presents: Option<String>,
    pub copie_remise: Option<bool>,
    pub document_id: Option<Uuid>,
    pub tenue_le: DateTime<Utc>,
    pub saisie_declaree: bool,
    pub interprete_libelle: Option<String>,
    pub interprete_langue: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MesureVue {
    pub id: Uuid,
    pub fondement: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub motif: String,
    pub prononcee_le: DateTime<Utc>,
    pub levee_le: Option<DateTime<Utc>>,
    pub levee_motif: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SanctionVue {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub procedure_id: Uuid,
    pub categorie: String,
    pub service: Option<String>,
    pub duree_jours: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub heures_responsabilisation: Option<i16>,
    pub sursis: String,
    pub sursis_jours: Option<i16>,
    pub revocable_jusqu_au: Option<NaiveDate>,
    pub alternative_proposee: bool,
    pub decision_le: NaiveDate,
    pub motivation: Option<String>,
    pub notifiee_le: Option<DateTime<Utc>>,
    pub recours_jusqu_au: Option<NaiveDate>,
    pub etat: String,
    pub efface_regle: String,
    pub efface_prevu_le: Option<NaiveDate>,
}

pub(crate) const COLONNES_SANCTION: &str = "id, numero, eleve_id, procedure_id, categorie, service, duree_jours, debut, fin, \
    heures_responsabilisation, sursis, sursis_jours, revocable_jusqu_au, alternative_proposee, decision_le, motivation, \
    notifiee_le, recours_jusqu_au, etat, efface_regle, efface_prevu_le";

/// Alerte non bloquante montrée au décideur (§8.7).
#[derive(Debug, Clone, Serialize)]
pub struct AlerteDecision {
    pub code: &'static str,
    pub message: &'static str,
    pub objet_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcedureVue {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub cadre: String,
    pub instance: String,
    pub etat: String,
    pub etat_libelle: &'static str,
    pub etat_motif: Option<String>,
    pub faits_reproches: String,
    pub engagement_obligatoire: Option<String>,
    pub saisine_obligatoire: Option<String>,
    pub delai_defense_jours: i16,
    pub jours_mode: String,
    pub incidents: Vec<Uuid>,
    pub destinataires: Vec<DestinataireVue>,
    pub pieces: Vec<PieceVue>,
    pub exemplaires: Vec<ExemplaireVue>,
    pub defense: Vec<DefenseVue>,
    pub mesures: Vec<MesureVue>,
    pub sanction: Option<SanctionVue>,
    pub frise: Frise,
    pub avant_de_decider: Vec<ManqueVue>,
    pub alertes: Vec<AlerteDecision>,
    pub referent_pps_informe_le: Option<DateTime<Utc>>,
    pub silence_explique_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManqueVue {
    pub code: Manque,
    pub message: &'static str,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ProcedureEnCours {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub etat: String,
    pub instance: String,
    pub engagee_le: DateTime<Utc>,
    pub decision_possible_le: Option<NaiveDate>,
    pub mesure_fin: Option<NaiveDate>,
    pub engagement_obligatoire: Option<String>,
    pub saisine_obligatoire: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngagementDu {
    pub incident_id: Uuid,
    pub incident_numero: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub engagement: Option<&'static str>,
    pub saisine: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DemandeProcedure {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub incident_id: Option<Uuid>,
    pub motif: String,
    pub demandee_par: Uuid,
    pub demandee_le: DateTime<Utc>,
    pub reponse: Option<String>,
    pub reponse_motif: Option<String>,
    pub repondue_le: Option<DateTime<Utc>>,
    pub procedure_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct EmettrePiece {
    pub nature: NaturePieceProcedure,
    /// Mode par défaut de chaque exemplaire.
    pub mode: ModeRemise,
    /// Modes propres à certains destinataires.
    pub modes: Vec<(Uuid, ModeRemise)>,
    /// Destinataires qui reçoivent une notification protégée (R-DS40, décision de la direction).
    pub proteges: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PieceEmise {
    pub piece_id: Uuid,
    pub nature: String,
    pub exemplaires: Vec<ExemplaireVue>,
}

#[derive(Debug, Clone)]
pub struct Remise {
    pub etat: EtatRemise,
    /// Instant du fait (présentation, distribution, signature) ; l'heure du serveur à défaut.
    pub le: Option<DateTime<Utc>>,
    pub numero_envoi: Option<String>,
    /// Pièce qui justifie la date (AR scanné, suivi, signature), document du socle 7 (R-DS34).
    pub preuve_document_id: Option<Uuid>,
    /// Témoin nommé d'un refus de signer (DIS-301).
    pub temoin_user_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct Defense {
    pub nature: NatureDefense,
    pub texte: Option<String>,
    pub presents: Option<String>,
    pub copie_remise: Option<bool>,
    pub document_id: Option<Uuid>,
    /// Instant où l'entretien ou la consultation a eu lieu (heure du serveur à défaut).
    pub tenue_le: Option<DateTime<Utc>>,
    pub interprete: Option<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct MesureConservatoire {
    pub fondement: FondementMesure,
    pub fin: NaiveDate,
    pub motif: String,
    pub mode: ModeRemise,
    /// Lot D4 (2276) : établissement (défaut), internat ou demi-pension (Q-DS31 au juriste pour « internat seul »).
    pub portee: ent_discipline::PorteeMesure,
}

#[derive(Debug, Clone)]
pub struct Decision {
    pub categorie: CategorieSanction,
    pub service: Option<ServiceAnnexe>,
    pub duree_jours: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub heures: Option<i16>,
    pub sursis: Sursis,
    pub sursis_jours: Option<i16>,
    pub revocable_jusqu_au: Option<NaiveDate>,
    pub alternative_proposee: bool,
    pub motivation: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SanctionPrononcee {
    pub sanction: SanctionVue,
    pub alertes: Vec<AlerteDecision>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DemandeSaisine {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demandeur_user_id: Uuid,
    pub objet: String,
    pub demandee_le: DateTime<Utc>,
    pub reponse_due_le: NaiveDate,
    pub reponse: Option<String>,
    pub motivation: Option<String>,
    pub repondue_le: Option<DateTime<Utc>>,
    pub procedure_id: Option<Uuid>,
}

/// Une pièce vue par la famille ou l'élève (§15) : celles qui lui sont adressées, avec « vos droits » (DIS-277).
#[derive(Debug, Clone, Serialize)]
pub struct PieceFamille {
    pub exemplaire_id: Uuid,
    pub nature: String,
    pub titre: &'static str,
    pub contenu: String,
    pub vos_droits: &'static str,
    pub emise_le: DateTime<Utc>,
    pub mode: String,
    pub etat: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SanctionFamille {
    pub categorie: String,
    pub libelle: &'static str,
    pub duree_jours: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub sursis: String,
    pub decision_le: NaiveDate,
    pub recours_jusqu_au: Option<NaiveDate>,
    pub efface_prevu_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcedureFamille {
    pub id: Uuid,
    pub numero: String,
    pub etat: &'static str,
    pub qualite: String,
    /// Faits reprochés : lus par l'élève et ses représentants (parties), jamais par le parent seulement informé.
    pub faits_reproches: Option<String>,
    pub notification_effective_le: Option<DateTime<Utc>>,
    pub fin_delai_defense: Option<NaiveDate>,
    pub decision_possible_le: Option<NaiveDate>,
    pub peut_deposer: bool,
    pub pieces: Vec<PieceFamille>,
    pub mes_observations: Vec<DefenseVue>,
    pub sanction: Option<SanctionFamille>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PieceDossier {
    pub incident_piece_id: Uuid,
    pub nature: String,
    /// Seule la version occultée sort du cercle restreint (R-DS37) ; `None` : à occulter avant partage.
    pub document_partageable_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RapportEffacementD3 {
    pub effacees: Vec<Uuid>,
    pub rejouees: Vec<Uuid>,
    pub reportees: usize,
    /// Lot D7 : sanctions échues dont l'effacement est reporté parce qu'un gel tient (CD-48, CD-53).
    pub gelees: usize,
}

// ---------------------------------------------------------------------------------------------------------------
// Aides internes
// ---------------------------------------------------------------------------------------------------------------

pub(crate) async fn lire_procedure(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<ProcRow, EntDbError> {
    let sql = format!(
        "SELECT {COLONNES_PROC} FROM ent_dis_procedure WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, ProcRow>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

pub(crate) async fn changer_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    p: &ProcRow,
    apres: EtatProcedure,
    motif: Option<&str>,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_dis_procedure SET etat = $3, etat_motif = coalesce($4, etat_motif), etat_par = $5, etat_le = now()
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
    Ok(())
}

/// Jour de l'établissement d'un instant (fuseau du paramètre d'établissement).
pub(crate) async fn jour_local(
    conn: &mut PgConnection,
    etab: Uuid,
    t: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar(
        "SELECT ($2::timestamptz AT TIME ZONE coalesce((SELECT fuseau FROM ent_etablissement_parametre
                                                         WHERE etablissement_id = $1), 'Europe/Paris'))::date",
    )
    .bind(etab)
    .bind(t)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Calendrier du délai de défense figé par la procédure : jours ouvrables (lundi–samedi hors fériés) ou ouvrés.
pub(crate) fn calendrier(jours_mode: &str) -> fn(NaiveDate) -> bool {
    if jours_mode == "ouvres" {
        crate::discipline_d2::est_ouvre
    } else {
        crate::discipline_d0::est_ouvrable
    }
}

/// Profil figé à l'engagement : cadre, délai, calendrier (préréglage public tant que le profil n'est pas défini).
pub(crate) async fn profil(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(String, i16, String), EntDbError> {
    let p: Option<(String, i16, String)> = sqlx::query_as(
        "SELECT cadre, delai_defense_jours, jours_mode FROM ent_dis_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match p {
        Some(p) => Ok(p),
        None => Ok((
            crate::discipline_d1::cadre_de_la_fiche(conn, etab).await?,
            2,
            "ouvrables".into(),
        )),
    }
}

/// Catégories ScolIA des faits rattachés (pour les obligations de l'élève, R-DS36).
async fn codes_des_faits(
    conn: &mut PgConnection,
    etab: Uuid,
    incidents: &[Uuid],
) -> Result<Vec<CodeFait>, EntDbError> {
    if incidents.is_empty() {
        return Ok(Vec::new());
    }
    let codes: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT c.code_scolia FROM ent_dis_incident_categorie ic
           JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
          WHERE ic.etablissement_id = $1 AND ic.incident_id = ANY($2)",
    )
    .bind(etab)
    .bind(incidents)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(codes.iter().filter_map(|c| CodeFait::parse(c)).collect())
}

/// Contrôle bloquant d'un texte lu par l'élève et sa famille (faits reprochés, motivation, R-DS6, R-DS29).
pub(crate) async fn controler_texte_famille(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    incidents: &[Uuid],
    texte: &str,
) -> Result<(), EntDbError> {
    let mut noms = Vec::new();
    if incidents.is_empty() {
        noms = noms_proteges(conn, etab, None, Some(eleve), &[]).await?;
    }
    for inc in incidents {
        noms.extend(noms_proteges(conn, etab, Some(*inc), Some(eleve), &[]).await?);
    }
    contenu::exiger_texte_famille(texte, &noms).map_err(refus)
}

pub(crate) async fn incidents_de(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT incident_id FROM ent_dis_procedure_incident WHERE etablissement_id = $1 AND procedure_id = $2 AND active
          ORDER BY cree_le",
    )
    .bind(etab)
    .bind(procedure)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Destinataires **dus** d'un élève au jour donné (R-DS12, R-DS44) : l'élève (avec son compte s'il en a un) ; les
/// titulaires de l'autorité parentale d'un mineur (liens actifs : jamais un lien suspendu) ; ceux d'un majeur
/// seulement s'il a choisi de les informer, en simple information.
pub(crate) async fn destinataires_dus(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Vec<(QualiteDestinataire, Option<Uuid>, &'static str)>, EntDbError> {
    let mut v = Vec::new();
    let compte: Option<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    v.push((QualiteDestinataire::Eleve, compte, "eleve_partie"));
    let majeur = crate::eleve_photo::majeur_ou_emancipe_tx(conn, etab, eleve, jour).await?;
    // Contre-revue D3 (E1) : jamais une personne sous interdiction de communication (R-DS12, socle 4). Le représentant
    // légal d'un mineur est partie à la procédure : il est convoqué même sous une autre interdiction, sauf ordonnance de
    // protection (`ent_eleve_lien_defense`). Le parent d'un majeur n'est qu'informé : règle famille.
    let vue = if majeur {
        "ent_eleve_lien_famille"
    } else {
        "ent_eleve_lien_defense"
    };
    let titulaires: Vec<Uuid> = sqlx::query_scalar(&format!(
        "SELECT DISTINCT user_id FROM {vue}
          WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale AND user_id IS NOT NULL
          ORDER BY user_id",
    ))
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if !majeur {
        v.extend(titulaires.into_iter().map(|u| {
            (
                QualiteDestinataire::RepresentantLegal,
                Some(u),
                "autorite_parentale",
            )
        }));
    } else if choix_informer_parents(conn, etab, eleve).await? {
        v.extend(titulaires.into_iter().map(|u| {
            (
                QualiteDestinataire::ParentInformation,
                Some(u),
                "choix_eleve_majeur",
            )
        }));
    }
    Ok(v)
}

async fn choix_informer_parents(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    let c: Option<bool> = sqlx::query_scalar(
        "SELECT informer FROM ent_dis_choix_parents_majeur WHERE etablissement_id = $1 AND eleve_id = $2
          ORDER BY choisi_le DESC, id DESC LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(c.unwrap_or(false))
}

pub(crate) async fn destinataires(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
) -> Result<Vec<DestinataireVue>, EntDbError> {
    sqlx::query_as(
        "SELECT d.id, d.qualite, d.user_id,
                coalesce(d.libelle, u.display_name, CASE WHEN d.qualite = 'eleve' THEN e.prenom || ' ' || e.nom END) AS nom,
                d.qualite_libre, d.raison, d.retire_le
           FROM ent_dis_procedure_destinataire d
           JOIN ent_dis_procedure r ON r.etablissement_id = d.etablissement_id AND r.id = d.procedure_id
           JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
           LEFT JOIN ent_user u ON u.id = d.user_id
          WHERE d.etablissement_id = $1 AND d.procedure_id = $2
          ORDER BY d.cree_le, d.id",
    )
    .bind(etab)
    .bind(procedure)
    .fetch_all(conn)
    .await
    .map_err(db)
}

pub(crate) async fn inserer_destinataire(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
    qualite: QualiteDestinataire,
    user_id: Option<Uuid>,
    libelle: Option<&str>,
    qualite_libre: Option<&str>,
    raison: &str,
    acteur: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    let r = sqlx::query(
        "INSERT INTO ent_dis_procedure_destinataire (id, etablissement_id, procedure_id, qualite, user_id, libelle,
                                                     qualite_libre, raison, ajoute_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id)
    .bind(etab)
    .bind(procedure)
    .bind(qualite.code())
    .bind(user_id)
    .bind(libelle)
    .bind(qualite_libre)
    .bind(raison)
    .bind(acteur)
    .execute(conn)
    .await;
    match r {
        Ok(_) => Ok(id),
        Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
            Err(conflit("ce destinataire figure déjà dans la procédure"))
        }
        Err(e) => Err(db(e)),
    }
}

/// Destinataires d'une pièce selon sa nature : les parties (élève, représentants légaux) et les parents d'un majeur
/// qu'il a choisi d'informer ; jamais la personne qui assiste ni le parent sans exercice (pièce à part, DIS-304).
fn qualites_de(nature: NaturePieceProcedure) -> &'static [&'static str] {
    match nature {
        NaturePieceProcedure::InformationParent => &["parent_information"],
        NaturePieceProcedure::RefusSaisine => &["demandeur"],
        _ => &["eleve", "representant_legal", "parent_information"],
    }
}

/// Insère une pièce au contenu figé et un exemplaire par destinataire ; les modes sont contrôlés (R-DS33).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn emettre_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    p: &ProcRow,
    nature: NaturePieceProcedure,
    contenu_rendu: &str,
    cible: &[Uuid],
    mode_defaut: ModeRemise,
    modes: &[(Uuid, ModeRemise)],
    proteges: &[Uuid],
    exclusion: bool,
    sanction_id: Option<Uuid>,
    mesure_id: Option<Uuid>,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    emettre_tx_seance(
        tx,
        etab,
        p,
        nature,
        contenu_rendu,
        cible,
        mode_defaut,
        modes,
        proteges,
        exclusion,
        sanction_id,
        mesure_id,
        None,
        acteur,
    )
    .await
}

/// Comme [`emettre_tx`], pour une convocation devant le conseil (lot D5) : la pièce porte sa séance.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn emettre_tx_seance(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    p: &ProcRow,
    nature: NaturePieceProcedure,
    contenu_rendu: &str,
    cible: &[Uuid],
    mode_defaut: ModeRemise,
    modes: &[(Uuid, ModeRemise)],
    proteges: &[Uuid],
    exclusion: bool,
    sanction_id: Option<Uuid>,
    mesure_id: Option<Uuid>,
    seance_id: Option<Uuid>,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    rp::mentions_obligatoires(nature, contenu_rendu).map_err(refus)?;
    if contenu_rendu.chars().count() > bornes::CONTENU_PIECE {
        return Err(refus(Refus::TexteTropLong));
    }
    if cible.is_empty() {
        return Err(refus(Refus::DestinataireManquant));
    }
    for (d, m) in modes {
        if !cible.contains(d) {
            return Err(refus(Refus::DestinataireManquant));
        }
        rp::mode_admis(nature, *m, exclusion).map_err(refus)?;
    }
    rp::mode_admis(nature, mode_defaut, exclusion).map_err(refus)?;
    let piece = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_dis_piece (id, etablissement_id, procedure_id, nature, contenu, sanction_id, mesure_id, emise_par,
                                    seance_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(piece)
    .bind(etab)
    .bind(p.id)
    .bind(nature.code())
    .bind(contenu_rendu)
    .bind(sanction_id)
    .bind(mesure_id)
    .bind(acteur)
    .bind(seance_id)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    for d in cible {
        let mode = modes
            .iter()
            .find(|(x, _)| x == d)
            .map(|(_, m)| *m)
            .unwrap_or(mode_defaut);
        let x = Uuid::new_v4();
        // Courrier simple ou courriel d'une pièce sans délai (information, réponse au demandeur) : remis à l'émission.
        let immediat = rp::notifie_a_l_emission(nature, mode);
        sqlx::query(
            "INSERT INTO ent_dis_piece_emise (id, etablissement_id, piece_id, procedure_id, destinataire_id, mode, etat,
                                              distribuee_le, date_retenue, protegee)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9)",
        )
        .bind(x)
        .bind(etab)
        .bind(piece)
        .bind(p.id)
        .bind(d)
        .bind(mode.code())
        .bind(if immediat { "distribuee" } else { "emise" })
        .bind(immediat.then(Utc::now))
        .bind(proteges.contains(d))
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    journaliser(
        tx,
        etab,
        "piece_procedure",
        piece,
        "piece_emise",
        Some(acteur),
        Origine::Ecran,
        Some(nature.code()),
    )
    .await?;
    publier(
        tx,
        etab,
        ev::PIECE_EMISE,
        p.id,
        Some(p.eleve_id),
        json!({ "procedure_id": p.id, "piece_id": piece, "nature": nature.code() }),
        acteur,
    )
    .await?;
    Ok(piece)
}

/// Dernière date retenue par destinataire pour les pièces d'une nature (meilleure preuve : la plus ancienne).
async fn dates_par_destinataire(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
    nature: NaturePieceProcedure,
    sanction_id: Option<Uuid>,
) -> Result<Vec<Option<DateTime<Utc>>>, EntDbError> {
    let v: Vec<(Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT d.id, min(x.date_retenue)
           FROM ent_dis_procedure_destinataire d
           LEFT JOIN ent_dis_piece_emise x ON x.etablissement_id = d.etablissement_id AND x.destinataire_id = d.id
                AND EXISTS (SELECT 1 FROM ent_dis_piece p WHERE p.etablissement_id = x.etablissement_id
                             AND p.id = x.piece_id AND p.nature = $3 AND ($4::uuid IS NULL OR p.sanction_id = $4))
          WHERE d.etablissement_id = $1 AND d.procedure_id = $2 AND d.retire_le IS NULL
            AND d.qualite IN ('eleve', 'representant_legal')
          GROUP BY d.id",
    )
    .bind(etab)
    .bind(procedure)
    .bind(nature.code())
    .bind(sanction_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(v.into_iter().map(|(_, d)| d).collect())
}

/// Recalcule, après une remise, la notification effective de l'information préalable (délai de défense, R-DS10) et
/// celle de la sanction (recours, entrée au dossier de la famille). Le calendrier est figé dès qu'il est posé (R-DS34).
pub(crate) async fn recalculer(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    procedure: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let p = lire_procedure(tx, etab, procedure, true).await?;
    if p.notification_effective_le.is_none() && p.information_emise_le.is_some() {
        let dates = dates_par_destinataire(
            tx,
            etab,
            p.id,
            NaturePieceProcedure::InformationPrealable,
            None,
        )
        .await?;
        if let Some(eff) = rp::notification_effective(&dates) {
            let jour = jour_local(tx, etab, eff).await?;
            let possible = rp::decision_possible_le(
                jour,
                p.delai_defense_jours as u32,
                calendrier(&p.jours_mode),
            );
            sqlx::query(
                "UPDATE ent_dis_procedure SET notification_effective_le = $3, decision_possible_le = $4
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(p.id)
            .bind(eff)
            .bind(possible)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
            journaliser(
                tx,
                etab,
                "procedure",
                p.id,
                "notification_effective",
                Some(acteur),
                Origine::Systeme,
                None,
            )
            .await?;
            publier(
                tx,
                etab,
                ev::NOTIFICATION_EFFECTIVE,
                p.id,
                Some(p.eleve_id),
                json!({ "procedure_id": p.id, "decision_possible_le": possible.to_string() }),
                acteur,
            )
            .await?;
        }
    }
    let s: Option<(Uuid, Option<DateTime<Utc>>, String)> = sqlx::query_as(
        "SELECT id, notifiee_le, etat FROM ent_dis_sanction WHERE etablissement_id = $1 AND procedure_id = $2
            AND etat <> 'annulee' ORDER BY cree_le DESC LIMIT 1 FOR UPDATE",
    )
    .bind(etab)
    .bind(p.id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    if let Some((sid, None, etat)) = s {
        if etat != "prononcee" {
            return Ok(());
        }
        let dates = dates_par_destinataire(
            tx,
            etab,
            p.id,
            NaturePieceProcedure::NotificationSanction,
            Some(sid),
        )
        .await?;
        if let Some(eff) = rp::notification_effective(&dates) {
            let jour = jour_local(tx, etab, eff).await?;
            // Lot D5 : une décision du conseil s'attaque par l'appel au recteur, dans les huit jours (RG-31).
            let recours = if p.instance == "chef" {
                rp::recours_jusqu_au(p.cadre(), jour)
            } else {
                rp::appel_conseil_jusqu_au(p.cadre(), jour)
            };
            sqlx::query(
                "UPDATE ent_dis_sanction SET notifiee_le = $3, recours_jusqu_au = $4, etat = 'notifiee'
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(sid)
            .bind(eff)
            .bind(recours)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
            let apres = rp::transition(p.etat(), GesteProcedure::Notifier).map_err(refus)?;
            changer_etat(tx, etab, &p, apres, None, acteur).await?;
            journaliser(
                tx,
                etab,
                "sanction",
                sid,
                "sanction_notifiee",
                Some(acteur),
                Origine::Systeme,
                None,
            )
            .await?;
            // Lot D4 : exécution (jours d'exclusion fermes, mesure alternative proposée, états attendus).
            crate::discipline_d4::sanction_notifiee_tx(tx, etab, sid, jour, acteur).await?;
            publier(
                tx,
                etab,
                ev::SANCTION_NOTIFIEE,
                sid,
                Some(p.eleve_id),
                json!({ "sanction_id": sid, "procedure_id": p.id, "famille": true }),
                acteur,
            )
            .await?;
        }
    }
    Ok(())
}

fn frise(p: &ProcRow, mesure: Option<&MesureVue>, s: Option<&SanctionVue>) -> Frise {
    let fin = p
        .notification_effective_le
        .map(|_| ())
        .and(p.decision_possible_le)
        .map(|d| d - Duration::days(1));
    Frise {
        engagee_le: p.engagee_le,
        information_emise_le: p.information_emise_le,
        notification_effective_le: p.notification_effective_le,
        fin_delai_defense: fin,
        decision_possible_le: p.decision_possible_le,
        mesure_debut: mesure.map(|m| m.debut),
        mesure_fin: mesure.map(|m| m.fin),
        decision_le: s.map(|s| s.decision_le),
        notifiee_le: s.and_then(|s| s.notifiee_le),
        recours_jusqu_au: s.and_then(|s| s.recours_jusqu_au),
        efface_prevu_le: s.and_then(|s| s.efface_prevu_le),
    }
}

pub(crate) async fn sanction_de(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
) -> Result<Option<SanctionVue>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_SANCTION} FROM ent_dis_sanction WHERE etablissement_id = $1 AND procedure_id = $2
          ORDER BY (etat = 'annulee'), cree_le DESC LIMIT 1"
    ))
    .bind(etab)
    .bind(procedure)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

async fn mesures_de(
    conn: &mut PgConnection,
    etab: Uuid,
    procedure: Uuid,
) -> Result<Vec<MesureVue>, EntDbError> {
    sqlx::query_as(
        "SELECT id, fondement, debut, fin, motif, prononcee_le, levee_le, levee_motif FROM ent_dis_mesure_conservatoire
          WHERE etablissement_id = $1 AND procedure_id = $2 ORDER BY prononcee_le",
    )
    .bind(etab)
    .bind(procedure)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Alertes non bloquantes au décideur (§8.7) : punition déjà donnée pour les mêmes faits (non bis in idem, R-DS3),
/// sursis en cours, élève avec PPS sans enseignant référent informé (R-DS43), exclusion d'un élève soumis à
/// l'obligation scolaire... seulement celles qui ont une donnée dans l'ENT.
pub(crate) async fn alertes(
    conn: &mut PgConnection,
    etab: Uuid,
    p: &ProcRow,
    incidents: &[Uuid],
    aujourdhui: NaiveDate,
) -> Result<Vec<AlerteDecision>, EntDbError> {
    let mut v = Vec::new();
    let punitions: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_dis_punition WHERE etablissement_id = $1 AND eleve_id = $2 AND incident_id = ANY($3)
            AND etat <> 'annulee'",
    )
    .bind(etab)
    .bind(p.eleve_id)
    .bind(incidents)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for id in punitions {
        v.push(AlerteDecision {
            code: "punition_meme_fait",
            message: "une punition a déjà été donnée pour ces faits : motivez un fait distinct ou une aggravation",
            objet_id: Some(id),
        });
    }
    let sursis: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_dis_sanction WHERE etablissement_id = $1 AND eleve_id = $2 AND sursis <> 'aucun'
            AND etat IN ('prononcee', 'notifiee') AND revocable_jusqu_au >= $3 AND procedure_id <> $4",
    )
    .bind(etab)
    .bind(p.eleve_id)
    .bind(aujourdhui)
    .bind(p.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for id in sursis {
        v.push(AlerteDecision {
            code: "sursis_en_cours",
            message: "un sursis est en cours : sa révocation est une décision distinte (niveau égal ou supérieur)",
            objet_id: Some(id),
        });
    }
    let pps: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_dispositif WHERE etablissement_id = $1 AND eleve_id = $2
                          AND kind = 'pps' AND statut = 'actif')",
    )
    .bind(etab)
    .bind(p.eleve_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if pps && p.referent_pps_informe_le.is_none() {
        v.push(AlerteDecision {
            code: "pps_referent",
            message: "élève avec un PPS : informez l'enseignant référent et proposez une équipe de suivi de la scolarisation avant une exclusion",
            objet_id: None,
        });
    }
    if p.silence_explique_le.is_none() {
        v.push(AlerteDecision {
            code: "silence_explication_orale",
            message: "le droit de se taire n'a pas été expliqué oralement à l'élève (recommandé)",
            objet_id: None,
        });
    }
    Ok(v)
}

/// Accès d'une famille ou d'un élève à une procédure : ses lignes de destinataire (liens actifs pour un parent ;
/// parents d'un majeur seulement s'il l'a choisi, R-DS44).
async fn acces_famille(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    p: &ProcRow,
    jour: NaiveDate,
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    let r = Role::parse(role);
    if !matches!(r, Some(Role::Parent | Role::Eleve)) {
        return Err(interdit());
    }
    let lignes: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, qualite FROM ent_dis_procedure_destinataire
          WHERE etablissement_id = $1 AND procedure_id = $2 AND user_id = $3 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(p.id)
    .bind(acteur)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if lignes.is_empty() {
        return Err(interdit());
    }
    if r == Some(Role::Parent) {
        // Contre-revue D3 (E1) : une interdiction posée après l'engagement ferme aussi l'accès. Le représentant légal,
        // partie à la procédure, garde les droits de la défense (`ent_eleve_lien_defense`) ; un parent seulement informé, non.
        let partie = QualiteDestinataire::RepresentantLegal.code();
        let vue = if lignes.iter().any(|(_, q)| q == partie) {
            "ent_eleve_lien_defense"
        } else {
            "ent_eleve_lien_famille"
        };
        let lien: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM {vue}
                             WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3)",
        ))
        .bind(etab)
        .bind(p.eleve_id)
        .bind(acteur)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !lien {
            return Err(interdit());
        }
        let majeur =
            crate::eleve_photo::majeur_ou_emancipe_tx(conn, etab, p.eleve_id, jour).await?;
        if majeur && !choix_informer_parents(conn, etab, p.eleve_id).await? {
            return Err(interdit());
        }
    }
    Ok(lignes)
}

/// Lot D7 (DIS-316) : la famille ou l'élève qui accède à la procédure (mêmes règles que la vue famille) ; rend l'élève
/// et l'état de la procédure.
pub(crate) async fn acces_famille_procedure(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    procedure_id: Uuid,
    jour: NaiveDate,
) -> Result<(Uuid, String), EntDbError> {
    let p = lire_procedure(conn, etab, procedure_id, false)
        .await
        .map_err(|_| interdit())?;
    acces_famille(conn, etab, acteur, role, &p, jour).await?;
    Ok((p.eleve_id, p.etat))
}

fn titre_piece(n: &str) -> &'static str {
    NaturePieceProcedure::parse(n)
        .map(|n| n.libelle())
        .unwrap_or("Pièce")
}

// ---------------------------------------------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    pub(crate) async fn d3_staff(&self, role: &str) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(|r| r.is_staff()) {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    pub(crate) async fn d3_a(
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

    /// Conduire la procédure : direction (`discipline.procedures.engager`).
    pub(crate) async fn d3_conduire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.d3_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineProceduresEngager)
            .await
    }

    /// Lire la procédure : la direction qui la conduit, la vie scolaire en lecture (DV-13).
    async fn d3_lire(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
            .await?
            || self
                .d3_a(etab, acteur, role, Action::DisciplineProceduresLire)
                .await?
        {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    // ── Demande d'engagement (DIS-160) et renoncement (DIS-162) ─────────────────────────────────────────────

    /// La vie scolaire demande à la direction d'engager une procédure (proposition motivée).
    pub async fn discipline_demander_procedure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        incident_id: Option<Uuid>,
        motif: &str,
    ) -> Result<DemandeProcedure, EntDbError> {
        self.d3_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineIncidentsTraiter)
            .await?;
        self.exiger_eleve_existe(etab, eleve_id).await?;
        let motif = regles::texte(motif, bornes::MOTIF).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(inc) = incident_id {
            exiger_auteur(&mut tx, etab, inc, eleve_id).await?;
        }
        let id = Uuid::new_v4();
        let d: DemandeProcedure = sqlx::query_as(
            "INSERT INTO ent_dis_procedure_demande (id, etablissement_id, eleve_id, incident_id, motif, demandee_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id, eleve_id, incident_id, motif, demandee_par, demandee_le, reponse, reponse_motif, repondue_le,
                       procedure_id",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(incident_id)
        .bind(&motif)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "demande_procedure",
            id,
            "procedure_demandee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::PROCEDURE_DEMANDEE,
            id,
            Some(eleve_id),
            json!({ "demande_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Demandes d'engagement en attente de réponse (direction).
    pub async fn discipline_demandes_procedure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeProcedure>, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, eleve_id, incident_id, motif, demandee_par, demandee_le, reponse, reponse_motif, repondue_le,
                    procedure_id
               FROM ent_dis_procedure_demande WHERE etablissement_id = $1 AND reponse IS NULL ORDER BY demandee_le",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Renoncement motivé à engager (DIS-162) : refusé quand les faits de l'élève imposent l'engagement (R-DS11).
    pub async fn discipline_renoncer_procedure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande_id: Uuid,
        motif: &str,
    ) -> Result<DemandeProcedure, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let motif = regles::texte(motif, bornes::MOTIF).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, incident, reponse): (Uuid, Option<Uuid>, Option<String>) = sqlx::query_as(
            "SELECT eleve_id, incident_id, reponse FROM ent_dis_procedure_demande
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if reponse.is_some() {
            return Err(refus(Refus::DejaRepondu));
        }
        if let Some(inc) = incident {
            let codes = codes_des_faits(&mut tx, etab, &[inc]).await?;
            if !Obligations::de(&codes).renoncement_possible() {
                return Err(refus(Refus::RenoncementImpossible));
            }
        }
        let d: DemandeProcedure = sqlx::query_as(
            "UPDATE ent_dis_procedure_demande SET reponse = 'renoncee', reponse_motif = $3, repondue_par = $4,
                    repondue_le = now()
              WHERE etablissement_id = $1 AND id = $2
              RETURNING id, eleve_id, incident_id, motif, demandee_par, demandee_le, reponse, reponse_motif, repondue_le,
                        procedure_id",
        )
        .bind(etab)
        .bind(demande_id)
        .bind(&motif)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "demande_procedure",
            demande_id,
            "engagement_renonce",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::ENGAGEMENT_RENONCE,
            demande_id,
            Some(eleve),
            json!({ "demande_id": demande_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Engagements **dus** (R-DS11, R-DS36) : élèves auteurs présumés d'un fait dont une catégorie impose
    /// l'engagement ou la saisine, sans procédure active pour ce fait. Tâche bloquante de la direction : aucun
    /// renoncement n'est possible.
    pub async fn discipline_engagements_dus_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EngagementDu>, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, String, Uuid, String, String)> = sqlx::query_as(
            "SELECT n.id, n.numero, i.eleve_id, e.prenom || ' ' || e.nom, c.code_scolia
               FROM ent_dis_implique i
               JOIN ent_dis_incident n ON n.etablissement_id = i.etablissement_id AND n.id = i.incident_id
               JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
               JOIN ent_dis_incident_categorie ic ON ic.etablissement_id = n.etablissement_id AND ic.incident_id = n.id
               JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
              WHERE i.etablissement_id = $1 AND i.role = 'auteur_presume' AND i.fin_le IS NULL AND i.eleve_id IS NOT NULL
                AND n.etat NOT IN ('fusionne', 'classe_sans_suite')
                AND NOT EXISTS (SELECT 1 FROM ent_dis_procedure_incident pi
                                 WHERE pi.etablissement_id = i.etablissement_id AND pi.incident_id = n.id
                                   AND pi.eleve_id = i.eleve_id AND pi.active)
              ORDER BY n.survenu_le, n.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut out: Vec<(Uuid, String, Uuid, String, Vec<CodeFait>)> = Vec::new();
        for (inc, num, eleve, nom, code) in rows {
            let Some(c) = CodeFait::parse(&code) else {
                continue;
            };
            match out.iter_mut().find(|x| x.0 == inc && x.2 == eleve) {
                Some(x) => x.4.push(c),
                None => out.push((inc, num, eleve, nom, vec![c])),
            }
        }
        Ok(out
            .into_iter()
            .filter_map(|(incident_id, incident_numero, eleve_id, eleve, codes)| {
                let o = Obligations::de(&codes);
                (!o.renoncement_possible()).then(|| EngagementDu {
                    incident_id,
                    incident_numero,
                    eleve_id,
                    eleve,
                    engagement: o.engagement.map(|m| m.code()),
                    saisine: o.saisine.map(|m| m.code()),
                })
            })
            .collect())
    }

    // ── Engagement (DIS-161) ────────────────────────────────────────────────────────────────────────────────

    /// Engage une procédure pour **un** élève. Les incidents rattachés sont des faits dont il est auteur présumé et
    /// qu'aucune autre procédure active ne poursuit (R-DS3) ; les faits reprochés sont rédigés pour lui et sa famille
    /// (contrôle bloquant) ; obligations, cadre, délai et destinataires dus sont figés.
    pub async fn discipline_engager_procedure_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: EngagerProcedure,
    ) -> Result<ProcedureEngagee, EntDbError> {
        let etab = cmd.etablissement_id;
        self.d3_conduire(etab, acteur, role).await?;
        self.exiger_eleve_existe(etab, cmd.eleve_id).await?;
        let mut incidents = cmd.incident_ids.clone();
        incidents.sort();
        incidents.dedup();
        if incidents.len() != cmd.incident_ids.len() {
            return Err(refus(Refus::PersonneEnDouble));
        }
        if incidents.len() > bornes::INCIDENTS_PAR_PROCEDURE {
            return Err(refus(Refus::TropDeCategories));
        }
        let faits = regles::texte(&cmd.faits_reproches, bornes::FAITS_REPROCHES).map_err(refus)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for inc in &incidents {
            exiger_auteur(&mut tx, etab, *inc, cmd.eleve_id).await?;
        }
        controler_texte_famille(&mut tx, etab, cmd.eleve_id, &incidents, &faits).await?;
        let o = Obligations::de(&codes_des_faits(&mut tx, etab, &incidents).await?);
        let (cadre, delai, jours_mode) = profil(&mut tx, etab).await?;
        let numero = prochain_numero(&mut tx, etab, annee_scolaire(aujourdhui), "PROC").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_procedure (id, etablissement_id, numero, eleve_id, cadre, faits_reproches,
                                            engagement_obligatoire, saisine_obligatoire, delai_defense_jours, jours_mode,
                                            engagee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(cmd.eleve_id)
        .bind(&cadre)
        .bind(&faits)
        .bind(o.engagement.map(|m| m.code()))
        .bind(o.saisine.map(|m| m.code()))
        .bind(delai)
        .bind(&jours_mode)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for inc in &incidents {
            let r = sqlx::query(
                "INSERT INTO ent_dis_procedure_incident (etablissement_id, procedure_id, incident_id, eleve_id)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(etab)
            .bind(id)
            .bind(inc)
            .bind(cmd.eleve_id)
            .execute(&mut *tx)
            .await;
            match r {
                Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
                    return Err(refus(Refus::DejaPoursuivi))
                }
                r => {
                    r.map_err(db)?;
                }
            }
            // La procédure est la suite donnée à l'élève dans l'incident (file de traitement, D1).
            sqlx::query(
                "INSERT INTO ent_dis_suite (id, etablissement_id, implique_id, nature, objet_id, decidee_par)
                 SELECT gen_random_uuid(), i.etablissement_id, i.id, 'procedure', $4, $5
                   FROM ent_dis_implique i
                  WHERE i.etablissement_id = $1 AND i.incident_id = $2 AND i.eleve_id = $3 AND i.fin_le IS NULL",
            )
            .bind(etab)
            .bind(inc)
            .bind(cmd.eleve_id)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for (qualite, user, raison) in
            destinataires_dus(&mut tx, etab, cmd.eleve_id, aujourdhui).await?
        {
            inserer_destinataire(
                &mut tx,
                etab,
                id,
                qualite,
                user,
                None,
                None,
                raison,
                Some(acteur),
            )
            .await?;
        }
        if let Some(dem) = cmd.demande_id {
            let n = sqlx::query(
                "UPDATE ent_dis_procedure_demande SET reponse = 'engagee', repondue_par = $4, repondue_le = now(),
                        procedure_id = $3
                  WHERE etablissement_id = $1 AND id = $2 AND reponse IS NULL AND eleve_id = $5",
            )
            .bind(etab)
            .bind(dem)
            .bind(id)
            .bind(acteur)
            .bind(cmd.eleve_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(refus(Refus::DejaRepondu));
            }
        }
        journaliser(
            &mut tx,
            etab,
            "procedure",
            id,
            "procedure_engagee",
            Some(acteur),
            cmd.origine,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::PROCEDURE_ENGAGEE,
            id,
            Some(cmd.eleve_id),
            json!({ "procedure_id": id, "instance": "chef", "engagement_obligatoire": o.engagement.map(|m| m.code()),
                    "saisine_obligatoire": o.saisine.map(|m| m.code()), "famille": false }),
            acteur,
        )
        .await?;
        let dest = destinataires(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(ProcedureEngagee {
            id,
            numero,
            engagement_obligatoire: o.engagement.map(|m| m.code()),
            saisine_obligatoire: o.saisine.map(|m| m.code()),
            destinataires: dest,
        })
    }

    // ── Lectures (DIS-164, DIS-173) ─────────────────────────────────────────────────────────────────────────

    /// Procédures en cours de l'établissement, triées par échéance (DIS-173).
    pub async fn discipline_procedures_en_cours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ProcedureEnCours>, EntDbError> {
        self.d3_lire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v: Vec<ProcedureEnCours> = sqlx::query_as(
            "SELECT p.id, p.numero, p.eleve_id, e.prenom || ' ' || e.nom AS eleve, p.etat, p.instance, p.engagee_le,
                    p.decision_possible_le,
                    (SELECT max(m.fin) FROM ent_dis_mesure_conservatoire m
                      WHERE m.etablissement_id = p.etablissement_id AND m.procedure_id = p.id AND m.levee_le IS NULL) AS mesure_fin,
                    p.engagement_obligatoire, p.saisine_obligatoire
               FROM ent_dis_procedure p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1
                AND p.etat IN ('engagee', 'information_emise', 'conseil_saisi', 'decidee', 'suspendue')
              ORDER BY p.decision_possible_le NULLS FIRST, p.engagee_le",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.retirer_eleves_caches(etab, acteur, role, &mut v, |x| x.eleve_id)
            .await?;
        Ok(v)
    }

    /// Procédure détaillée (direction, vie scolaire en lecture) : frise des délais, « avant de pouvoir décider »,
    /// alertes, pièces, exemplaires, défense, mesures, sanction. Lecture journalisée.
    pub async fn discipline_procedure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ProcedureVue, EntDbError> {
        self.d3_lire(etab, acteur, role).await?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, id, false).await?;
        let incidents = incidents_de(&mut tx, etab, id).await?;
        let dest = destinataires(&mut tx, etab, id).await?;
        let pieces: Vec<PieceVue> = sqlx::query_as(
            "SELECT id, nature, contenu, emise_le, sanction_id FROM ent_dis_piece
              WHERE etablissement_id = $1 AND procedure_id = $2 ORDER BY emise_le, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let exemplaires: Vec<ExemplaireVue> =
            sqlx::query_as(&format!("{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND x.procedure_id = $2 ORDER BY x.emise_le, x.id"))
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let defense: Vec<DefenseVue> = sqlx::query_as(
            "SELECT id, nature, par_la_famille, texte, presents, copie_remise, document_id, tenue_le, saisie_declaree,
                    interprete_libelle, interprete_langue, cree_le
               FROM ent_dis_defense WHERE etablissement_id = $1 AND procedure_id = $2 ORDER BY tenue_le, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mesures = mesures_de(&mut tx, etab, id).await?;
        let sanction = sanction_de(&mut tx, etab, id).await?;
        // Contre-revue D3 (M3) : une sanction effacée n'est plus lue que par la direction (R-DS25) ; la vie scolaire
        // qui lit les procédures en cours ne la retrouve plus.
        if sanction.as_ref().is_some_and(|s| s.etat == "effacee")
            && !self
                .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
                .await?
        {
            return Err(interdit());
        }
        let al = alertes(&mut tx, etab, &p, &incidents, aujourdhui).await?;
        journaliser(
            &mut tx,
            etab,
            "procedure",
            id,
            "procedure_lue",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let en_cours = mesures.iter().rev().find(|m| m.levee_le.is_none());
        let manques = if matches!(
            p.etat(),
            EtatProcedure::Engagee | EtatProcedure::InformationEmise | EtatProcedure::Suspendue
        ) {
            rp::avant_de_decider(
                p.etat(),
                p.information_emise_le.is_some(),
                p.decision_possible_le,
                aujourdhui,
                p.saisine_obligatoire.is_some(),
            )
        } else {
            Vec::new()
        };
        Ok(ProcedureVue {
            frise: frise(&p, en_cours, sanction.as_ref()),
            id: p.id,
            numero: p.numero.clone(),
            eleve_id: p.eleve_id,
            cadre: p.cadre.clone(),
            instance: p.instance.clone(),
            etat: p.etat.clone(),
            etat_libelle: p.etat().libelle(),
            etat_motif: p.etat_motif.clone(),
            faits_reproches: p.faits_reproches.clone(),
            engagement_obligatoire: p.engagement_obligatoire.clone(),
            saisine_obligatoire: p.saisine_obligatoire.clone(),
            delai_defense_jours: p.delai_defense_jours,
            jours_mode: p.jours_mode.clone(),
            incidents,
            destinataires: dest,
            pieces,
            exemplaires,
            defense,
            mesures,
            sanction,
            avant_de_decider: manques
                .into_iter()
                .map(|m| ManqueVue {
                    code: m,
                    message: m.message(),
                })
                .collect(),
            alertes: al,
            referent_pps_informe_le: p.referent_pps_informe_le,
            silence_explique_le: p.silence_explique_le,
        })
    }

    // ── Destinataires (DIS-176, DIS-304) ────────────────────────────────────────────────────────────────────

    /// Ajoute la personne qui assiste l'élève (nom, qualité), par la direction ou par la famille partie (DIS-176).
    pub async fn discipline_ajouter_assistant_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        nom: &str,
        qualite: &str,
    ) -> Result<DestinataireVue, EntDbError> {
        let nom = regles::texte(nom, bornes::ASSISTANT_LIBELLE).map_err(refus)?;
        let qualite = regles::texte(qualite, bornes::ASSISTANT_QUALITE).map_err(refus)?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let direction = self
            .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        if !direction {
            let lignes = acces_famille(&mut tx, etab, acteur, role, &p, jour).await?;
            if !lignes
                .iter()
                .any(|(_, q)| q == "eleve" || q == "representant_legal")
            {
                return Err(refus(Refus::ReserveeFamille));
            }
        }
        rp::transition(p.etat(), GesteProcedure::AjouterDestinataire).map_err(refus)?;
        let id = inserer_destinataire(
            &mut tx,
            etab,
            p.id,
            QualiteDestinataire::PersonneAssistante,
            None,
            Some(&nom),
            Some(&qualite),
            if direction {
                "designee_direction"
            } else {
                "designee_famille"
            },
            Some(acteur),
        )
        .await?;
        journaliser(
            &mut tx,
            etab,
            "destinataire",
            id,
            "assistant_ajoute",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::DESTINATAIRE_AJOUTE,
            p.id,
            Some(p.eleve_id),
            json!({ "procedure_id": p.id, "qualite": "personne_assistante" }),
            acteur,
        )
        .await?;
        let v = destinataires(&mut tx, etab, p.id)
            .await?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Information **sur demande** du parent sans exercice de l'autorité parentale (DIS-304, remplace Q-DS7) : la
    /// décision (catégorie, date), sans pièce de défense ni motivation ; tracée.
    pub async fn discipline_informer_parent_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        parent_user_id: Uuid,
        mode: ModeRemise,
    ) -> Result<PieceEmise, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        let lien: Option<bool> = sqlx::query_scalar(
            "SELECT bool_or(autorite_parentale) FROM ent_eleve_lien_famille
              WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .bind(parent_user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Un titulaire de l'autorité parentale est déjà partie ; une personne sans lien actif n'est jamais informée.
        if lien != Some(false) {
            return Err(refus(Refus::DestinataireManquant));
        }
        let s = sanction_de(&mut tx, etab, p.id)
            .await?
            .filter(|s| s.etat == "notifiee")
            .ok_or(refus(Refus::PieceNonAdmise))?;
        let cat = CategorieSanction::parse(&s.categorie).ok_or_else(introuvable)?;
        let dest = match sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM ent_dis_procedure_destinataire WHERE etablissement_id = $1 AND procedure_id = $2
                AND user_id = $3 AND qualite = 'parent_information' AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(p.id)
        .bind(parent_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        {
            Some(d) => d,
            None => {
                inserer_destinataire(&mut tx, etab, p.id, QualiteDestinataire::ParentInformation, Some(parent_user_id),
                                     None, None, "demande_parent_sans_exercice", Some(acteur)).await?
            }
        };
        let texte = rp::texte_information_parent(&p.numero, cat, s.decision_le);
        let piece = emettre_tx(
            &mut tx,
            etab,
            &p,
            NaturePieceProcedure::InformationParent,
            &texte,
            &[dest],
            mode,
            &[],
            &[],
            false,
            Some(s.id),
            None,
            acteur,
        )
        .await?;
        let ex = exemplaires_de_piece(&mut tx, etab, piece).await?;
        tx.commit().await.map_err(db)?;
        Ok(PieceEmise {
            piece_id: piece,
            nature: NaturePieceProcedure::InformationParent.code().into(),
            exemplaires: ex,
        })
    }

    // ── Pièces (DIS-163, DIS-171, DIS-169) ─────────────────────────────────────────────────────────────────

    /// Émet une pièce de la procédure à ses destinataires : l'information préalable (le délai de défense ne court
    /// qu'à sa notification effective), la notification de la sanction prononcée, ou la fin de procédure sans
    /// sanction. Le contenu est rendu ici, avec ses mentions obligatoires, puis figé.
    pub async fn discipline_emettre_piece_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        cmd: EmettrePiece,
    ) -> Result<PieceEmise, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        let cible: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_dis_procedure_destinataire
              WHERE etablissement_id = $1 AND procedure_id = $2 AND retire_le IS NULL AND qualite = ANY($3)
              ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(p.id)
        .bind(qualites_de(cmd.nature).iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if cmd.proteges.iter().any(|d| !cible.contains(d)) {
            return Err(refus(Refus::DestinataireManquant));
        }
        let (texte, exclusion, sanction_id) = match cmd.nature {
            NaturePieceProcedure::InformationPrealable => {
                let apres =
                    rp::transition(p.etat(), GesteProcedure::EmettreInformation).map_err(refus)?;
                // Un délai déjà notifié ne repart pas : une seconde information ne sert qu'à un destinataire ajouté.
                let mineur =
                    !crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, etab, p.eleve_id, jour)
                        .await?;
                let t = rp::texte_information_prealable(
                    &p.numero,
                    &p.faits_reproches,
                    p.delai_defense_jours as u32,
                    &p.jours_mode,
                    mineur,
                );
                if apres != p.etat() {
                    changer_etat(&mut tx, etab, &p, apres, None, acteur).await?;
                }
                sqlx::query(
                    "UPDATE ent_dis_procedure SET information_emise_le = coalesce(information_emise_le, now())
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(p.id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (t, false, None)
            }
            NaturePieceProcedure::NotificationSanction => {
                if p.etat() != EtatProcedure::Decidee {
                    return Err(refus(Refus::PieceNonAdmise));
                }
                let s = sanction_de(&mut tx, etab, p.id)
                    .await?
                    .filter(|s| s.etat == "prononcee")
                    .ok_or(refus(Refus::PieceNonAdmise))?;
                let cat = CategorieSanction::parse(&s.categorie).ok_or_else(introuvable)?;
                // Notification protégée : un texte par protection ; les destinataires protégés reçoivent la version
                // sans dates d'exécution (R-DS40) dans une pièce à part.
                let n = |protegee| rp::Notification {
                    numero: &p.numero,
                    categorie: cat,
                    service: s
                        .service
                        .as_deref()
                        .and_then(ServiceAnnexe::parse)
                        .map(|x| x.libelle()),
                    duree_jours: s.duree_jours,
                    debut: s.debut,
                    fin: s.fin,
                    heures: s.heures_responsabilisation,
                    sursis: Sursis::parse(&s.sursis).unwrap_or(Sursis::Aucun),
                    sursis_jours: s.sursis_jours,
                    revocable_jusqu_au: s.revocable_jusqu_au,
                    alternative_proposee: s.alternative_proposee,
                    motivation: s.motivation.as_deref().unwrap_or(""),
                    decision_le: s.decision_le,
                    efface_le: s.efface_prevu_le,
                    cadre: p.cadre(),
                    conseil: p.instance != "chef" && p.cadre() == CadreProcedure::Eple,
                    apres_avis: None,
                    protegee,
                };
                if !cmd.proteges.is_empty() {
                    let texte_p = rp::texte_notification(&n(true));
                    emettre_tx(
                        &mut tx,
                        etab,
                        &p,
                        cmd.nature,
                        &texte_p,
                        &cmd.proteges,
                        cmd.mode,
                        &filtrer(&cmd.modes, &cmd.proteges, true),
                        &cmd.proteges,
                        cat.exclusion() || p.instance != "chef",
                        Some(s.id),
                        None,
                        acteur,
                    )
                    .await?;
                }
                // Décision du conseil : notifiée par remise ou recommandé, jamais par le coffre seul (D511-42).
                (
                    rp::texte_notification(&n(false)),
                    cat.exclusion() || p.instance != "chef",
                    Some(s.id),
                )
            }
            NaturePieceProcedure::Classement => {
                if p.etat() != EtatProcedure::Classee || p.information_emise_le.is_none() {
                    return Err(refus(Refus::PieceNonAdmise));
                }
                (rp::texte_classement(&p.numero), false, None)
            }
            _ => return Err(refus(Refus::PieceNonAdmise)),
        };
        let reste: Vec<Uuid> = cible
            .iter()
            .copied()
            .filter(|d| !cmd.proteges.contains(d))
            .collect();
        let mut piece_id = None;
        if !reste.is_empty() {
            piece_id = Some(
                emettre_tx(
                    &mut tx,
                    etab,
                    &p,
                    cmd.nature,
                    &texte,
                    &reste,
                    cmd.mode,
                    &filtrer(&cmd.modes, &reste, true),
                    &[],
                    exclusion,
                    sanction_id,
                    None,
                    acteur,
                )
                .await?,
            );
        }
        if cmd.nature == NaturePieceProcedure::InformationPrealable {
            journaliser(
                &mut tx,
                etab,
                "procedure",
                p.id,
                "information_emise",
                Some(acteur),
                Origine::Ecran,
                None,
            )
            .await?;
            publier(
                &mut tx,
                etab,
                ev::INFORMATION_EMISE,
                p.id,
                Some(p.eleve_id),
                json!({ "procedure_id": p.id, "famille": true }),
                acteur,
            )
            .await?;
        }
        let ex: Vec<ExemplaireVue> = sqlx::query_as(&format!(
            "{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND x.procedure_id = $2 AND p.nature = $3
               AND x.emise_le = (SELECT max(emise_le) FROM ent_dis_piece_emise y WHERE y.etablissement_id = $1
                                   AND y.procedure_id = $2)
             ORDER BY x.id"
        ))
        .bind(etab)
        .bind(p.id)
        .bind(cmd.nature.code())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        recalculer(&mut tx, etab, p.id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(PieceEmise {
            piece_id: piece_id.unwrap_or(Uuid::nil()),
            nature: cmd.nature.code().into(),
            exemplaires: ex,
        })
    }

    /// Enregistre un état de remise d'un exemplaire (R-DS35) : présentation, avis, distribution d'un recommandé, AR
    /// joint, remise contre signature, refus avec un témoin. La date retenue est calculée par le serveur.
    pub async fn discipline_enregistrer_remise_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        exemplaire_id: Uuid,
        cmd: Remise,
    ) -> Result<ExemplaireVue, EntDbError> {
        self.d3_staff(role).await?;
        if !(self
            .d3_a(etab, acteur, role, Action::DisciplinePiecesRemettre)
            .await?
            || self
                .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
                .await?)
        {
            return Err(interdit());
        }
        let numero = match cmd.numero_envoi.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(n) if n.chars().count() <= bornes::NUMERO_ENVOI => Some(n.to_string()),
            Some(_) => return Err(refus(Refus::TexteTropLong)),
        };
        let maintenant = Utc::now();
        let le = cmd.le.unwrap_or(maintenant);
        if le > maintenant + Duration::minutes(regles::AVANCE_MAX_MINUTES) {
            return Err(refus(Refus::DateFuture));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let (procedure, mode, etat, presentee, emise_le): (
            Uuid,
            String,
            String,
            Option<DateTime<Utc>>,
            DateTime<Utc>,
        ) = sqlx::query_as(
            "SELECT procedure_id, mode, etat, presentee_le, emise_le FROM ent_dis_piece_emise
                  WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(exemplaire_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if le < emise_le {
            return Err(refus(Refus::DateTropAncienne));
        }
        let mode = ModeRemise::parse(&mode).ok_or_else(introuvable)?;
        if mode == ModeRemise::Coffre {
            // L'ouverture du coffre est constatée par l'ENT lui-même, jamais saisie (R-DS33).
            return Err(refus(Refus::ModeNonAdmis));
        }
        let avant = EtatRemise::parse(&etat).ok_or_else(introuvable)?;
        rp::transition_remise(mode, avant, cmd.etat).map_err(refus)?;
        if cmd.etat == EtatRemise::Refusee {
            let t = cmd
                .temoin_user_id
                .ok_or(refus(Refus::DescriptionObligatoire))?;
            if t == acteur {
                return Err(refus(Refus::DescriptionObligatoire));
            }
            // Le témoin d'un refus est un membre du personnel de cet établissement.
            crate::examens_ex4::personnel(&mut tx, etab, t).await?;
        } else if cmd.temoin_user_id.is_some() {
            return Err(refus(Refus::TransitionInterdite));
        }
        let presentee_le = match cmd.etat {
            EtatRemise::Presentee | EtatRemise::Avisee if presentee.is_none() => Some(le),
            _ => presentee,
        };
        let distribuee_le = (cmd.etat == EtatRemise::Distribuee).then_some(le);
        let declaree = rp::date_declaree(le, maintenant);
        let preuve =
            cmd.preuve_document_id.is_some() || (mode == ModeRemise::RemiseMainPropre && !declaree);
        let retenue = rp::date_retenue(FaitsRemise {
            mode,
            etat: cmd.etat,
            presentee_le,
            distribuee_le,
            preuve,
            saisie_le: Some(maintenant),
            authentification_forte: false,
        });
        sqlx::query(
            "UPDATE ent_dis_piece_emise
                SET etat = $3, numero_envoi = coalesce($4, numero_envoi), presentee_le = $5, distribuee_le = $6,
                    avisee_le = CASE WHEN $3 = 'avisee' THEN $7 ELSE avisee_le END,
                    ar_document_id = coalesce($8, ar_document_id), date_declaree = date_declaree OR $9,
                    saisie_le = now(), saisie_par = $10, date_retenue = coalesce(date_retenue, $11),
                    refus_temoin_user_id = $12
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exemplaire_id)
        .bind(cmd.etat.code())
        .bind(&numero)
        .bind(presentee_le)
        .bind(distribuee_le)
        .bind(le)
        .bind(cmd.preuve_document_id)
        .bind(declaree)
        .bind(acteur)
        .bind(retenue)
        .bind(cmd.temoin_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "exemplaire",
            exemplaire_id,
            "remise_enregistree",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.etat.code()),
        )
        .await?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_dis_procedure WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(procedure)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        publier(&mut tx, etab, ev::PIECE_REMISE, procedure, Some(eleve),
                json!({ "procedure_id": procedure, "exemplaire_id": exemplaire_id, "etat": cmd.etat.code() }), acteur).await?;
        recalculer(&mut tx, etab, procedure, acteur).await?;
        let v = sqlx::query_as(&format!(
            "{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND x.id = $2"
        ))
        .bind(etab)
        .bind(exemplaire_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Exemplaires à remettre ou à suivre (secrétariat, accueil) : sans les faits ni le contenu des pièces.
    pub async fn discipline_exemplaires_a_suivre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ExemplaireVue>, EntDbError> {
        self.d3_staff(role).await?;
        if !(self
            .d3_a(etab, acteur, role, Action::DisciplinePiecesRemettre)
            .await?
            || self
                .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
                .await?)
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND x.etat IN ('emise', 'presentee', 'avisee')
               AND x.mode IN ('remise_main_propre', 'recommande') ORDER BY x.emise_le, x.id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Bordereau des recommandés déposés (secrétariat) : les exemplaires « recommandé » émis, avec leur numéro.
    pub async fn discipline_deposer_bordereau_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        depose_le: NaiveDate,
        bureau: Option<&str>,
        envois: Vec<(Uuid, String)>,
    ) -> Result<Uuid, EntDbError> {
        self.d3_staff(role).await?;
        if !(self
            .d3_a(etab, acteur, role, Action::DisciplinePiecesRemettre)
            .await?
            || self
                .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
                .await?)
        {
            return Err(interdit());
        }
        if envois.is_empty() || envois.len() > 200 {
            return Err(refus(Refus::DestinataireManquant));
        }
        let bureau = regles::texte_facultatif(bureau, bornes::BUREAU).map_err(refus)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        if depose_le > aujourdhui || depose_le < aujourdhui - Duration::days(30) {
            return Err(refus(Refus::DateTropAncienne));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_dis_bordereau (id, etablissement_id, depose_le, bureau, cree_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(etab)
            .bind(depose_le)
            .bind(&bureau)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (x, numero) in &envois {
            let numero = numero.trim();
            if numero.is_empty() || numero.chars().count() > bornes::NUMERO_ENVOI {
                return Err(refus(Refus::TexteVide));
            }
            let n = sqlx::query(
                "UPDATE ent_dis_piece_emise SET bordereau_id = $3, numero_envoi = $4
                  WHERE etablissement_id = $1 AND id = $2 AND mode = 'recommande' AND etat = 'emise' AND bordereau_id IS NULL",
            )
            .bind(etab)
            .bind(x)
            .bind(id)
            .bind(numero)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(conflit(
                    "exemplaire absent, déjà déposé ou qui n'est pas un recommandé",
                ));
            }
        }
        journaliser(
            &mut tx,
            etab,
            "bordereau",
            id,
            "bordereau_depose",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: ev::BORDEREAU_DEPOSE.into(),
            aggregate: AggregateKind::Discipline,
            aggregate_id: id,
            eleve_id: None,
            payload: json!({ "bordereau_id": id, "envois": envois.len() }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    // ── Défense (DIS-165, DIS-166, DIS-175) ─────────────────────────────────────────────────────────────────

    /// Enregistre un élément de la défense (direction ; vie scolaire qui traite les incidents et lit les
    /// procédures) : compte rendu d'entretien, observations écrites reçues, consultation du dossier, usage du droit de
    /// se taire ; une date tenue saisie après coup est « déclarée » (R-DS10).
    pub async fn discipline_enregistrer_defense_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        cmd: Defense,
    ) -> Result<DefenseVue, EntDbError> {
        self.d3_staff(role).await?;
        let ok = self
            .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
            .await?
            || (self
                .d3_a(etab, acteur, role, Action::DisciplineProceduresLire)
                .await?
                && self
                    .d3_a(etab, acteur, role, Action::DisciplineIncidentsTraiter)
                    .await?);
        if !ok {
            return Err(interdit());
        }
        self.d3_defense(etab, acteur, procedure_id, cmd, false, None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn d3_defense(
        &self,
        etab: Uuid,
        acteur: Uuid,
        procedure_id: Uuid,
        cmd: Defense,
        famille: bool,
        acces: Option<(&str, NaiveDate)>,
    ) -> Result<DefenseVue, EntDbError> {
        let texte_max = match cmd.nature {
            NatureDefense::Ecrite => bornes::DEFENSE_ECRITE,
            NatureDefense::RendezVousDemande => 300,
            _ => bornes::COMPTE_RENDU,
        };
        let texte = regles::texte_facultatif(cmd.texte.as_deref(), texte_max).map_err(refus)?;
        let presents =
            regles::texte_facultatif(cmd.presents.as_deref(), bornes::PRESENTS).map_err(refus)?;
        if matches!(cmd.nature, NatureDefense::Orale | NatureDefense::Ecrite)
            && texte.is_none()
            && cmd.document_id.is_none()
        {
            return Err(refus(Refus::TexteVide));
        }
        if (cmd.nature == NatureDefense::ConsultationDossier) != cmd.copie_remise.is_some() {
            return Err(refus(Refus::DescriptionObligatoire));
        }
        let interprete = match &cmd.interprete {
            None => None,
            Some((l, g)) => Some((
                regles::texte(l, bornes::INTERPRETE).map_err(refus)?,
                regles::texte(g, bornes::LANGUE).map_err(refus)?,
            )),
        };
        let maintenant = Utc::now();
        let tenue = if famille {
            maintenant
        } else {
            cmd.tenue_le.unwrap_or(maintenant)
        };
        regles::date_du_fait(tenue, maintenant).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        if let Some((role, jour)) = acces {
            let lignes = acces_famille(&mut tx, etab, acteur, role, &p, jour).await?;
            if !lignes
                .iter()
                .any(|(_, q)| q == "eleve" || q == "representant_legal")
            {
                return Err(refus(Refus::ReserveeFamille));
            }
        }
        // Le rendez-vous se demande dès l'engagement connu ; les observations, une fois l'information émise.
        if cmd.nature != NatureDefense::RendezVousDemande {
            rp::transition(p.etat(), GesteProcedure::RecevoirDefense).map_err(refus)?;
        } else if !matches!(
            p.etat(),
            EtatProcedure::InformationEmise | EtatProcedure::ConseilSaisi
        ) {
            return Err(refus(Refus::TransitionInterdite));
        }
        if tenue < p.engagee_le {
            return Err(refus(Refus::DateTropAncienne));
        }
        let id = Uuid::new_v4();
        let v: DefenseVue = sqlx::query_as(
            "INSERT INTO ent_dis_defense (id, etablissement_id, procedure_id, nature, auteur_user_id, par_la_famille, texte,
                                          presents, copie_remise, document_id, tenue_le, saisie_declaree,
                                          interprete_libelle, interprete_langue)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
             RETURNING id, nature, par_la_famille, texte, presents, copie_remise, document_id, tenue_le, saisie_declaree,
                       interprete_libelle, interprete_langue, cree_le",
        )
        .bind(id)
        .bind(etab)
        .bind(p.id)
        .bind(cmd.nature.code())
        .bind(acteur)
        .bind(famille)
        .bind(&texte)
        .bind(&presents)
        .bind(cmd.copie_remise)
        .bind(cmd.document_id)
        .bind(tenue)
        .bind(rp::date_declaree(tenue, maintenant))
        .bind(interprete.as_ref().map(|(l, _)| l.clone()))
        .bind(interprete.as_ref().map(|(_, g)| g.clone()))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "defense",
            id,
            "defense_recue",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.nature.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::DEFENSE_RECUE,
            p.id,
            Some(p.eleve_id),
            json!({ "procedure_id": p.id, "nature": cmd.nature.code(), "par_la_famille": famille }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Dépôt d'observations écrites ou demande de rendez-vous par l'élève ou un représentant légal (DIS-165,
    /// DIS-175), daté au serveur. Contenu non fiable : cité tel quel, jamais résumé (R-DS50).
    pub async fn discipline_deposer_observations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        nature: NatureDefense,
        texte: &str,
    ) -> Result<DefenseVue, EntDbError> {
        if !matches!(
            nature,
            NatureDefense::Ecrite | NatureDefense::RendezVousDemande
        ) {
            return Err(refus(Refus::ReserveeFamille));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let cmd = Defense {
            nature,
            texte: Some(texte.to_string()),
            presents: None,
            copie_remise: None,
            document_id: None,
            tenue_le: None,
            interprete: None,
        };
        self.d3_defense(etab, acteur, procedure_id, cmd, true, Some((role, jour)))
            .await
    }

    /// Trace que le droit de se taire a été expliqué oralement à l'élève (DIS-310, R-DS43).
    pub async fn discipline_silence_explique_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d3_staff(role).await?;
        let ok = self
            .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
            .await?
            || (self
                .d3_a(etab, acteur, role, Action::DisciplineProceduresLire)
                .await?
                && self
                    .d3_a(etab, acteur, role, Action::DisciplineIncidentsTraiter)
                    .await?);
        if !ok {
            return Err(interdit());
        }
        self.d3_tracer(
            etab,
            acteur,
            procedure_id,
            "silence_explique_le",
            "silence_explique_par",
            "silence_explique",
            ev::SILENCE_EXPLIQUE,
        )
        .await
    }

    /// Élève avec PPS : l'enseignant référent est informé et une ESS proposée avant une exclusion (DIS-309, R-DS43).
    pub async fn discipline_referent_pps_informe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        self.d3_tracer(
            etab,
            acteur,
            procedure_id,
            "referent_pps_informe_le",
            "referent_pps_informe_par",
            "referent_pps_informe",
            ev::REFERENT_PPS_INFORME,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn d3_tracer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        procedure_id: Uuid,
        col_le: &str,
        col_par: &str,
        action: &str,
        evenement: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        if p.etat().terminal() {
            return Err(refus(Refus::TransitionInterdite));
        }
        let n = sqlx::query(&format!(
            "UPDATE ent_dis_procedure SET {col_le} = now(), {col_par} = $3 WHERE etablissement_id = $1 AND id = $2
                AND {col_le} IS NULL"
        ))
        .bind(etab)
        .bind(p.id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus(Refus::DejaRepondu));
        }
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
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
            p.id,
            Some(p.eleve_id),
            json!({ "procedure_id": p.id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Propose la protection fonctionnelle et l'inscription au registre santé et sécurité à un personnel victime d'un
    /// fait rattaché (DIS-285) : tâche transmise au socle 6, sans le contenu.
    pub async fn discipline_proposer_protection_fonctionnelle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        personne_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, false).await?;
        let inc: Option<Uuid> = sqlx::query_scalar(
            "SELECT i.incident_id FROM ent_dis_implique i
               JOIN ent_dis_procedure_incident pi ON pi.etablissement_id = i.etablissement_id
                    AND pi.incident_id = i.incident_id AND pi.procedure_id = $2 AND pi.active
              WHERE i.etablissement_id = $1 AND i.personne_id = $3 AND i.role = 'victime' AND i.fin_le IS NULL LIMIT 1",
        )
        .bind(etab)
        .bind(p.id)
        .bind(personne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let inc = inc.ok_or(refus(Refus::EleveNonImplique))?;
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            "protection_fonctionnelle",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: ev::PROTECTION_FONCTIONNELLE_PROPOSEE.into(),
            aggregate: AggregateKind::Discipline,
            aggregate_id: inc,
            eleve_id: None,
            payload: json!({ "incident_id": inc, "personne_id": personne_id }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Version occultée d'une pièce d'un incident rattaché (DIS-307, R-DS37) : seule elle sort du cercle restreint.
    pub async fn discipline_occulter_piece_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_piece_id: Uuid,
        document_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d3_staff(role).await?;
        if !(self
            .d3_a(etab, acteur, role, Action::DisciplineProceduresEngager)
            .await?
            || self
                .d3_a(etab, acteur, role, Action::DisciplineIncidentsTraiter)
                .await?)
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (inc, original): (Uuid, Uuid) = sqlx::query_as(
            "SELECT incident_id, document_id FROM ent_dis_incident_piece WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(incident_piece_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if original == document_id {
            return Err(refus(Refus::TransitionInterdite));
        }
        let r = sqlx::query(
            "INSERT INTO ent_dis_piece_occultee (etablissement_id, incident_piece_id, document_id, occultee_par)
             VALUES ($1, $2, $3, $4)",
        )
        .bind(etab)
        .bind(incident_piece_id)
        .bind(document_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        match r {
            Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
                return Err(refus(Refus::DejaRepondu))
            }
            Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23503") => {
                return Err(introuvable())
            }
            r => {
                r.map_err(db)?;
            }
        }
        journaliser(
            &mut tx,
            etab,
            "piece",
            incident_piece_id,
            "piece_occultee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: ev::PIECE_OCCULTEE.into(),
            aggregate: AggregateKind::Discipline,
            aggregate_id: inc,
            eleve_id: None,
            payload: json!({ "incident_id": inc, "incident_piece_id": incident_piece_id }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Pièces du dossier partageables avec l'élève, sa famille et la personne qui l'assiste (consultation, R-DS37) :
    /// pour chaque pièce des incidents rattachés, la seule version occultée, ou rien tant qu'elle n'existe pas.
    pub async fn discipline_dossier_partageable_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
    ) -> Result<Vec<PieceDossier>, EntDbError> {
        self.d3_lire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        lire_procedure(&mut tx, etab, procedure_id, false).await?;
        let v = sqlx::query_as(
            "SELECT ip.id AS incident_piece_id, ip.nature, o.document_id AS document_partageable_id
               FROM ent_dis_procedure_incident pi
               JOIN ent_dis_incident_piece ip ON ip.etablissement_id = pi.etablissement_id AND ip.incident_id = pi.incident_id
               LEFT JOIN ent_dis_piece_occultee o ON o.etablissement_id = ip.etablissement_id AND o.incident_piece_id = ip.id
              WHERE pi.etablissement_id = $1 AND pi.procedure_id = $2 AND pi.active
              ORDER BY ip.cree_le, ip.id",
        )
        .bind(etab)
        .bind(procedure_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Mesure conservatoire (DIS-167) ──────────────────────────────────────────────────────────────────────

    /// Prononce une mesure conservatoire (interdiction d'accès) dans une procédure engagée, avant la décision :
    /// nécessité motivée, au plus jusqu'à la fin du délai de défense ; notifiée par remise ou recommandé aux
    /// destinataires dus (R-DS33). Ce n'est pas une sanction.
    pub async fn discipline_prononcer_mesure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        cmd: MesureConservatoire,
    ) -> Result<MesureVue, EntDbError> {
        self.d3_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineMesuresConservatoires)
            .await?;
        let motif = regles::texte(&cmd.motif, bornes::MOTIF).map_err(refus)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        rp::transition(p.etat(), GesteProcedure::PrononcerMesure).map_err(refus)?;
        if p.cadre() == CadreProcedure::Eple && cmd.fondement != FondementMesure::DelaiDefense {
            return Err(refus(Refus::TransitionInterdite));
        }
        // Borne : la fin du délai de défense (connue à la notification ; sinon calculée depuis aujourd'hui).
        let cal = calendrier(&p.jours_mode);
        let borne = match p.decision_possible_le {
            Some(d) => d - Duration::days(1),
            None => rp::fin_delai_defense(aujourdhui, p.delai_defense_jours as u32, cal),
        };
        if cmd.fin < aujourdhui || cmd.fin > borne {
            return Err(refus(Refus::MesureHorsDelai));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_dis_mesure_conservatoire (id, etablissement_id, procedure_id, eleve_id, fondement, debut, fin,
                                                      motif, prononcee_par, portee)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(p.id)
        .bind(p.eleve_id)
        .bind(cmd.fondement.code())
        .bind(aujourdhui)
        .bind(cmd.fin)
        .bind(&motif)
        .bind(acteur)
        .bind(cmd.portee.code())
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.code().as_deref() == Some("23505") {
                return Err(refus(Refus::MesureEnCours));
            }
        }
        r.map_err(db)?;
        let cible: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_dis_procedure_destinataire WHERE etablissement_id = $1 AND procedure_id = $2
                AND retire_le IS NULL AND qualite IN ('eleve', 'representant_legal', 'parent_information') ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(p.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let texte = rp::texte_mesure_conservatoire(&p.numero, aujourdhui, cmd.fin, &motif);
        emettre_tx(
            &mut tx,
            etab,
            &p,
            NaturePieceProcedure::MesureConservatoire,
            &texte,
            &cible,
            cmd.mode,
            &[],
            &[],
            true,
            None,
            Some(id),
            acteur,
        )
        .await?;
        journaliser(
            &mut tx,
            etab,
            "mesure_conservatoire",
            id,
            "mesure_prononcee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(&mut tx, etab, ev::MESURE_CONSERVATOIRE, p.id, Some(p.eleve_id),
                json!({ "procedure_id": p.id, "mesure_id": id, "debut": aujourdhui.to_string(), "fin": cmd.fin.to_string(),
                        "famille": true }), acteur).await?;
        // Lot D4 : la mesure est publiée aux autres socles (appel, accueil, cantine, internat), sans motif.
        crate::discipline_d4::reconcilier_tx(&mut tx, etab, p.eleve_id, acteur).await?;
        let v = mesures_de(&mut tx, etab, p.id)
            .await?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Lève une mesure conservatoire, motivé ; la levée est notifiée (tout mode).
    pub async fn discipline_lever_mesure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mesure_id: Uuid,
        motif: &str,
        mode: ModeRemise,
    ) -> Result<MesureVue, EntDbError> {
        self.d3_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineMesuresConservatoires)
            .await?;
        let motif = regles::texte(motif, bornes::MOTIF).map_err(refus)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let procedure: Uuid = sqlx::query_scalar(
            "UPDATE ent_dis_mesure_conservatoire SET levee_le = now(), levee_par = $3, levee_motif = $4
              WHERE etablissement_id = $1 AND id = $2 AND levee_le IS NULL RETURNING procedure_id",
        )
        .bind(etab)
        .bind(mesure_id)
        .bind(acteur)
        .bind(&motif)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(refus(Refus::TransitionInterdite))?;
        let p = lire_procedure(&mut tx, etab, procedure, false).await?;
        let cible: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_dis_procedure_destinataire WHERE etablissement_id = $1 AND procedure_id = $2
                AND retire_le IS NULL AND qualite IN ('eleve', 'representant_legal', 'parent_information') ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(p.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        emettre_tx(
            &mut tx,
            etab,
            &p,
            NaturePieceProcedure::LeveeMesure,
            &rp::texte_levee_mesure(&p.numero, aujourdhui),
            &cible,
            mode,
            &[],
            &[],
            false,
            None,
            Some(mesure_id),
            acteur,
        )
        .await?;
        journaliser(
            &mut tx,
            etab,
            "mesure_conservatoire",
            mesure_id,
            "mesure_levee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::MESURE_CONSERVATOIRE_LEVEE,
            p.id,
            Some(p.eleve_id),
            json!({ "procedure_id": p.id, "mesure_id": mesure_id }),
            acteur,
        )
        .await?;
        crate::discipline_d4::reconcilier_tx(&mut tx, etab, p.eleve_id, acteur).await?;
        let v = mesures_de(&mut tx, etab, p.id)
            .await?
            .into_iter()
            .find(|m| m.id == mesure_id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Décision (DIS-168, DIS-169, DIS-172) ────────────────────────────────────────────────────────────────

    /// Décide une sanction de l'échelle **dans la compétence du chef** (DIS-168) : la liste « avant de pouvoir
    /// décider » est complète (information notifiée, délai écoulé, aucune saisine imposée) ; échelle, durée, sursis,
    /// alternative contrôlés ; motivation contrôlée comme un texte lu par la famille ; date d'effacement calculée.
    /// Direction seule (`sanctions.prononcer` et profil direction, R511-14).
    pub async fn discipline_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        cmd: Decision,
    ) -> Result<SanctionPrononcee, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::SanctionsPrononcer)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let motivation = rp::motivation(&cmd.motivation).map_err(refus)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        rp::controler_sanction(
            &rp::DecisionSanction {
                categorie: cmd.categorie,
                service: cmd.service.is_some(),
                duree_jours: cmd.duree_jours,
                debut: cmd.debut,
                heures: cmd.heures,
                sursis: cmd.sursis,
                sursis_jours: cmd.sursis_jours,
                alternative_proposee: cmd.alternative_proposee,
            },
            aujourdhui,
        )
        .map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        if p.instance != "chef" {
            return Err(refus(Refus::HorsCompetence));
        }
        let manques = rp::avant_de_decider(
            p.etat(),
            p.information_emise_le.is_some(),
            p.decision_possible_le,
            aujourdhui,
            p.saisine_obligatoire.is_some(),
        );
        if !manques.is_empty() {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                manques[0].message(),
            ));
        }
        let apres = rp::transition(p.etat(), GesteProcedure::Decider).map_err(refus)?;
        let incidents = incidents_de(&mut tx, etab, p.id).await?;
        controler_texte_famille(&mut tx, etab, p.eleve_id, &incidents, &motivation).await?;
        let efface = rp::echeance_effacement(cmd.categorie, aujourdhui);
        let revocable = if cmd.sursis == Sursis::Aucun {
            None
        } else {
            Some(
                rp::revocable_jusqu_au(cmd.revocable_jusqu_au, aujourdhui, efface)
                    .map_err(refus)?,
            )
        };
        let fin = match (cmd.debut, cmd.duree_jours) {
            (Some(d), Some(n)) => Some(rp::fin_exclusion(d, n, crate::discipline_d2::est_ouvre)),
            _ => None,
        };
        let numero = prochain_numero(&mut tx, etab, annee_scolaire(aujourdhui), "SAN").await?;
        let id = Uuid::new_v4();
        let s: SanctionVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_sanction (id, etablissement_id, numero, eleve_id, procedure_id, categorie, service,
                                           duree_jours, debut, fin, heures_responsabilisation, sursis, sursis_jours,
                                           revocable_jusqu_au, alternative_proposee, prononcee_par_instance, prononcee_par,
                                           decision_le, motivation, efface_regle, efface_prevu_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, 'chef', $16, $17, $18, $19, $20)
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
        .bind(acteur)
        .bind(aujourdhui)
        .bind(&motivation)
        .bind(if efface.is_some() { "date" } else { "fin_scolarite" })
        .bind(efface)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        changer_etat(&mut tx, etab, &p, apres, None, acteur).await?;
        let al = alertes(&mut tx, etab, &p, &incidents, aujourdhui).await?;
        journaliser(
            &mut tx,
            etab,
            "sanction",
            id,
            "sanction_prononcee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(&mut tx, etab, ev::SANCTION_PRONONCEE, id, Some(p.eleve_id),
                json!({ "sanction_id": id, "procedure_id": p.id, "categorie": cmd.categorie.code(),
                        "debut": cmd.debut.map(|d| d.to_string()), "fin": fin.map(|d| d.to_string()), "famille": false }),
                acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(SanctionPrononcee {
            sanction: s,
            alertes: al,
        })
    }

    /// Termine une procédure sans sanction : classement motivé (DIS-169), abandon (DIS-172 : élève parti, erreur ;
    /// les faits sont libérés), ou suspension (poursuites pénales, RG-29) et reprise.
    pub async fn discipline_terminer_procedure_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        geste: GesteProcedure,
        motif: Option<&str>,
    ) -> Result<String, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let motif = regles::texte_facultatif(motif, bornes::MOTIF).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, true).await?;
        let (apres, evenement, action) = match geste {
            GesteProcedure::Classer => (
                rp::transition(p.etat(), geste).map_err(refus)?,
                ev::PROCEDURE_CLASSEE,
                "procedure_classee",
            ),
            GesteProcedure::Abandonner => (
                rp::transition(p.etat(), geste).map_err(refus)?,
                ev::PROCEDURE_ABANDONNEE,
                "procedure_abandonnee",
            ),
            GesteProcedure::Suspendre => (
                rp::transition(p.etat(), geste).map_err(refus)?,
                ev::PROCEDURE_SUSPENDUE,
                "procedure_suspendue",
            ),
            GesteProcedure::SaisirConseil => return Err(refus(Refus::TransitionInterdite)),
            _ if p.etat() == EtatProcedure::Suspendue => (
                rp::reprise(p.information_emise_le.is_some()),
                ev::PROCEDURE_REPRISE,
                "procedure_reprise",
            ),
            _ => return Err(refus(Refus::TransitionInterdite)),
        };
        let reprise = action == "procedure_reprise";
        if !reprise && motif.is_none() {
            return Err(refus(Refus::MotifObligatoire));
        }
        if apres == EtatProcedure::Classee && p.saisine_obligatoire.is_some() {
            // Les faits imposent la saisine du conseil : ni classement ni décision du chef seul (RG-12).
            return Err(refus(Refus::RenoncementImpossible));
        }
        changer_etat(&mut tx, etab, &p, apres, motif.as_deref(), acteur).await?;
        if apres == EtatProcedure::Abandonnee {
            sqlx::query("UPDATE ent_dis_procedure_incident SET active = false WHERE etablissement_id = $1 AND procedure_id = $2")
                .bind(etab)
                .bind(p.id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if matches!(apres, EtatProcedure::Classee | EtatProcedure::Abandonnee) {
            sqlx::query(
                "UPDATE ent_dis_mesure_conservatoire SET levee_le = now(), levee_par = $3, levee_motif = 'Fin de la procédure.'
                  WHERE etablissement_id = $1 AND procedure_id = $2 AND levee_le IS NULL",
            )
            .bind(etab)
            .bind(p.id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if matches!(apres, EtatProcedure::Classee | EtatProcedure::Abandonnee) {
            crate::discipline_d4::reconcilier_tx(&mut tx, etab, p.eleve_id, acteur).await?;
        }
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            action,
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(&mut tx, etab, evenement, p.id, Some(p.eleve_id),
                json!({ "procedure_id": p.id, "famille": apres == EtatProcedure::Classee && p.information_emise_le.is_some() }),
                acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(apres.code().into())
    }

    /// Annule une sanction (erreur matérielle, décision du juge ; DIS-190) : distincte de l'effacement, elle cesse
    /// ses effets et n'est plus servie à la famille (R-DS26). Direction seule.
    pub async fn discipline_annuler_sanction_d3_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
        motif: &str,
    ) -> Result<SanctionVue, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        self.exiger_action_etab(etab, acteur, role, Action::SanctionsPrononcer)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)?;
        let motif = regles::texte(motif, bornes::MOTIF).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: SanctionVue = sqlx::query_as(&format!(
            "UPDATE ent_dis_sanction SET etat = 'annulee', annulee_motif = $3, annulee_par = $4, annulee_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('prononcee', 'notifiee')
              RETURNING {COLONNES_SANCTION}"
        ))
        .bind(etab)
        .bind(sanction_id)
        .bind(&motif)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(refus(Refus::TransitionInterdite))?;
        journaliser(
            &mut tx,
            etab,
            "sanction",
            s.id,
            "sanction_annulee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        // Lot D4 : les effets cessent (jours non exécutés, mesure de responsabilisation, états attendus ; R-DS26).
        crate::discipline_d4::sanction_annulee_tx(&mut tx, etab, s.id, s.eleve_id, acteur).await?;
        publier(
            &mut tx,
            etab,
            ev::SANCTION_ANNULEE,
            s.id,
            Some(s.eleve_id),
            json!({ "sanction_id": s.id, "procedure_id": s.procedure_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    // ── Élève majeur (DIS-311, R-DS44) ──────────────────────────────────────────────────────────────────────

    /// L'élève majeur choisit d'informer (ou non) ses parents de ses procédures ; révocable, tracé.
    pub async fn discipline_choix_parents_majeur_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        informer: bool,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(interdit());
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(interdit)?;
        if !crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, etab, eleve, jour).await? {
            return Err(refus(Refus::ReserveeFamille));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_choix_parents_majeur (id, etablissement_id, eleve_id, informer, choisi_par) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(informer)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "eleve",
            eleve,
            "choix_parents_majeur",
            Some(acteur),
            Origine::Ecran,
            Some(if informer {
                "informer"
            } else {
                "ne_pas_informer"
            }),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::CHOIX_PARENTS_MAJEUR,
            eleve,
            Some(eleve),
            json!({ "informer": informer }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Demande écrite de saisine (DIS-321, D511-30) ────────────────────────────────────────────────────────

    /// Un membre du personnel demande par écrit la saisine du conseil de discipline pour un élève.
    pub async fn discipline_demander_saisine_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        objet: &str,
    ) -> Result<DemandeSaisine, EntDbError> {
        self.d3_staff(role).await?;
        self.exiger_eleve_existe(etab, eleve_id).await?;
        let objet = regles::texte(objet, bornes::DEMANDE_SAISINE).map_err(refus)?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let d: DemandeSaisine = sqlx::query_as(
            "INSERT INTO ent_dis_demande_saisine (id, etablissement_id, eleve_id, demandeur_user_id, objet, reponse_due_le)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id, eleve_id, demandeur_user_id, objet, demandee_le, reponse_due_le, reponse, motivation,
                       repondue_le, procedure_id",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(acteur)
        .bind(&objet)
        .bind(aujourdhui + Duration::days(rp::REPONSE_SAISINE_JOURS))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "demande_saisine",
            id,
            "saisine_demandee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SAISINE_DEMANDEE,
            id,
            Some(eleve_id),
            json!({ "demande_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Demandes écrites de saisine en attente (direction), par échéance.
    pub async fn discipline_demandes_saisine_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeSaisine>, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, eleve_id, demandeur_user_id, objet, demandee_le, reponse_due_le, reponse, motivation, repondue_le,
                    procedure_id
               FROM ent_dis_demande_saisine WHERE etablissement_id = $1 AND reponse IS NULL ORDER BY reponse_due_le",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Répond par un **refus motivé** à une demande écrite de saisine (D511-30, RG-16) : décision notifiée au demandeur.
    /// La saisine elle-même relève du conseil (lot D5) : une procédure doit exister pour l'élève, elle passe au
    /// conseil et sa décision par le chef seul est alors refusée.
    pub async fn discipline_repondre_saisine_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande_id: Uuid,
        saisir: Option<Uuid>,
        motivation: Option<&str>,
    ) -> Result<DemandeSaisine, EntDbError> {
        self.d3_conduire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, demandeur, reponse): (Uuid, Uuid, Option<String>) = sqlx::query_as(
            "SELECT eleve_id, demandeur_user_id, reponse FROM ent_dis_demande_saisine
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if reponse.is_some() {
            return Err(refus(Refus::DejaRepondu));
        }
        let d: DemandeSaisine = match saisir {
            Some(proc_id) => {
                let p = lire_procedure(&mut tx, etab, proc_id, true).await?;
                if p.eleve_id != eleve {
                    return Err(refus(Refus::EleveNonImplique));
                }
                let apres =
                    rp::transition(p.etat(), GesteProcedure::SaisirConseil).map_err(refus)?;
                sqlx::query("UPDATE ent_dis_procedure SET instance = 'conseil' WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(p.id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                changer_etat(&mut tx, etab, &p, apres, None, acteur).await?;
                sqlx::query_as(
                    "UPDATE ent_dis_demande_saisine SET reponse = 'saisine', repondue_par = $3, repondue_le = now(),
                            procedure_id = $4
                      WHERE etablissement_id = $1 AND id = $2
                      RETURNING id, eleve_id, demandeur_user_id, objet, demandee_le, reponse_due_le, reponse, motivation,
                                repondue_le, procedure_id",
                )
                .bind(etab)
                .bind(demande_id)
                .bind(acteur)
                .bind(p.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?
            }
            None => {
                let m = rp::motivation(motivation.unwrap_or("")).map_err(refus)?;
                // La décision motivée est une pièce de procédure, adressée au seul demandeur (un personnel) : elle est
                // rattachée à la dernière procédure de l'élève. Sans procédure, le refus attend l'engagement (limite
                // connue du lot D3, reprise avec le conseil au lot D5).
                let p: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM ent_dis_procedure WHERE etablissement_id = $1 AND eleve_id = $2
                      ORDER BY engagee_le DESC LIMIT 1",
                )
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let p = p.ok_or(refus(Refus::PieceNonAdmise))?;
                let p = lire_procedure(&mut tx, etab, p, true).await?;
                let dest = inserer_destinataire(
                    &mut tx,
                    etab,
                    p.id,
                    QualiteDestinataire::Demandeur,
                    Some(demandeur),
                    None,
                    None,
                    "demande_ecrite_saisine",
                    Some(acteur),
                )
                .await?;
                let piece = emettre_tx(
                    &mut tx,
                    etab,
                    &p,
                    NaturePieceProcedure::RefusSaisine,
                    &rp::texte_refus_saisine(&m),
                    &[dest],
                    ModeRemise::Courriel,
                    &[],
                    &[],
                    false,
                    None,
                    None,
                    acteur,
                )
                .await?;
                sqlx::query_as(
                    "UPDATE ent_dis_demande_saisine SET reponse = 'refus_motive', motivation = $3, repondue_par = $4,
                            repondue_le = now(), piece_id = $5
                      WHERE etablissement_id = $1 AND id = $2
                      RETURNING id, eleve_id, demandeur_user_id, objet, demandee_le, reponse_due_le, reponse, motivation,
                                repondue_le, procedure_id",
                )
                .bind(etab)
                .bind(demande_id)
                .bind(&m)
                .bind(acteur)
                .bind(piece)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?
            }
        };
        journaliser(
            &mut tx,
            etab,
            "demande_saisine",
            demande_id,
            "saisine_repondue",
            Some(acteur),
            Origine::Ecran,
            d.reponse.as_deref(),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SAISINE_REPONDUE,
            demande_id,
            Some(eleve),
            json!({ "demande_id": demande_id, "reponse": d.reponse }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Famille et élève (DIS-174, DIS-277) ─────────────────────────────────────────────────────────────────

    /// Élèves dont une procédure m'est adressée comme représentant légal (non retiré) : mêmes filtres que la liste des
    /// procédures ci-dessous (une pièce émise, sanction non effacée).
    pub(crate) async fn eleves_en_procedure(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar(
            "SELECT DISTINCT p.eleve_id FROM ent_dis_procedure p
               JOIN ent_dis_procedure_destinataire d ON d.etablissement_id = p.etablissement_id AND d.procedure_id = p.id
               JOIN ent_dis_piece_emise x ON x.etablissement_id = d.etablissement_id AND x.destinataire_id = d.id
              WHERE p.etablissement_id = $1 AND d.user_id = $2 AND d.qualite = $3 AND d.retire_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_dis_sanction s WHERE s.etablissement_id = p.etablissement_id
                                 AND s.procedure_id = p.id AND s.etat = 'effacee')",
        )
        .bind(etab)
        .bind(user)
        .bind(QualiteDestinataire::RepresentantLegal.code())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Procédures de l'élève vues par sa famille ou par lui-même : seulement celles dont il est destinataire et qui
    /// lui ont adressé une pièce ; une procédure dont la sanction est effacée disparaît (R-DS25).
    pub async fn discipline_procedures_famille_d3_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<ProcedureFamille>, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(interdit());
        }
        let ids: Vec<Uuid> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let v = sqlx::query_as::<_, (Uuid, DateTime<Utc>)>(
                "SELECT DISTINCT p.id, p.engagee_le FROM ent_dis_procedure p
                   JOIN ent_dis_procedure_destinataire d ON d.etablissement_id = p.etablissement_id AND d.procedure_id = p.id
                   JOIN ent_dis_piece_emise x ON x.etablissement_id = d.etablissement_id AND x.destinataire_id = d.id
                  WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND d.user_id = $3 AND d.retire_le IS NULL
                    AND NOT EXISTS (SELECT 1 FROM ent_dis_sanction s WHERE s.etablissement_id = p.etablissement_id
                                     AND s.procedure_id = p.id AND s.etat = 'effacee')
                  ORDER BY p.engagee_le DESC",
            )
            .bind(etab)
            .bind(eleve_id)
            .bind(acteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .map(|(id, _)| id)
            .collect();
            tx.commit().await.map_err(db)?;
            v
        };
        let mut out = Vec::new();
        for id in ids {
            match self
                .discipline_procedure_famille_for_actor(etab, acteur, role, id)
                .await
            {
                Ok(p) => out.push(p),
                Err(EntDbError::Forbidden) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    /// Une procédure vue par la famille ou l'élève : faits reprochés (parties seulement), délais, pièces qui lui sont
    /// adressées avec « vos droits », ses propres observations, la sanction notifiée non effacée ni annulée. Ouvrir la
    /// procédure après une authentification forte vaut notification des exemplaires du coffre (R-DS33).
    pub async fn discipline_procedure_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
    ) -> Result<ProcedureFamille, EntDbError> {
        self.d3_famille(etab, acteur, role, procedure_id, false)
            .await
    }

    /// Ouverture des pièces par le titulaire après authentification forte (passkey, D-009) : les exemplaires du coffre
    /// qui lui sont adressés sont distribués à cet instant (R-DS33, CD-61).
    pub async fn discipline_ouvrir_pieces_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        authentification_forte: bool,
    ) -> Result<ProcedureFamille, EntDbError> {
        self.d3_famille(etab, acteur, role, procedure_id, authentification_forte)
            .await
    }

    async fn d3_famille(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        ouvrir: bool,
    ) -> Result<ProcedureFamille, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, ouvrir).await?;
        let lignes = acces_famille(&mut tx, etab, acteur, role, &p, jour).await?;
        let ids: Vec<Uuid> = lignes.iter().map(|(id, _)| *id).collect();
        let sanction = sanction_de(&mut tx, etab, p.id).await?;
        if sanction.as_ref().is_some_and(|s| s.etat == "effacee") {
            return Err(interdit());
        }
        if ouvrir {
            let n = sqlx::query(
                "UPDATE ent_dis_piece_emise SET etat = 'distribuee', distribuee_le = now(), authentification_forte = true,
                        date_retenue = now()
                  WHERE etablissement_id = $1 AND procedure_id = $2 AND destinataire_id = ANY($3) AND mode = 'coffre'
                    AND etat = 'emise'",
            )
            .bind(etab)
            .bind(p.id)
            .bind(&ids)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n > 0 {
                journaliser(
                    &mut tx,
                    etab,
                    "procedure",
                    p.id,
                    "pieces_ouvertes",
                    Some(acteur),
                    Origine::Ecran,
                    None,
                )
                .await?;
                publier(
                    &mut tx,
                    etab,
                    ev::PIECE_REMISE,
                    p.id,
                    Some(p.eleve_id),
                    json!({ "procedure_id": p.id, "etat": "distribuee", "coffre": true }),
                    acteur,
                )
                .await?;
                recalculer(&mut tx, etab, p.id, acteur).await?;
            }
        }
        #[allow(clippy::type_complexity)]
        let pieces: Vec<(Uuid, String, String, DateTime<Utc>, String, String)> = sqlx::query_as(
            "SELECT x.id, pc.nature, pc.contenu, pc.emise_le, x.mode, x.etat
               FROM ent_dis_piece_emise x
               JOIN ent_dis_piece pc ON pc.etablissement_id = x.etablissement_id AND pc.id = x.piece_id
              WHERE x.etablissement_id = $1 AND x.procedure_id = $2 AND x.destinataire_id = ANY($3)
                -- Contre-revue D3 (M4) : la notification d'une sanction annulée n'est plus servie (R-DS26).
                AND NOT EXISTS (SELECT 1 FROM ent_dis_sanction s WHERE s.etablissement_id = pc.etablissement_id
                                 AND s.id = pc.sanction_id AND s.etat = 'annulee')
              ORDER BY pc.emise_le, x.id",
        )
        .bind(etab)
        .bind(p.id)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if pieces.is_empty() {
            return Err(interdit());
        }
        // Contre-revue D3 (E2) : un destinataire qui a reçu la notification **protégée** (R-DS40) ne lit pas non plus
        // les dates d'exécution dans la vue de la sanction.
        let protege: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_dis_piece_emise WHERE etablissement_id = $1 AND procedure_id = $2
                             AND destinataire_id = ANY($3) AND protegee)",
        )
        .bind(etab)
        .bind(p.id)
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mes: Vec<DefenseVue> = sqlx::query_as(
            "SELECT id, nature, par_la_famille, texte, presents, copie_remise, document_id, tenue_le, saisie_declaree,
                    interprete_libelle, interprete_langue, cree_le
               FROM ent_dis_defense WHERE etablissement_id = $1 AND procedure_id = $2 AND auteur_user_id = $3
                AND par_la_famille ORDER BY tenue_le",
        )
        .bind(etab)
        .bind(p.id)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let p = lire_procedure(&mut tx, etab, procedure_id, false).await?;
        journaliser(
            &mut tx,
            etab,
            "procedure",
            p.id,
            "procedure_lue_famille",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let partie = lignes
            .iter()
            .any(|(_, q)| q == "eleve" || q == "representant_legal");
        let qualite = lignes
            .iter()
            .map(|(_, q)| q.clone())
            .find(|q| q == "eleve" || q == "representant_legal")
            .unwrap_or_else(|| lignes[0].1.clone());
        let cadre = p.cadre();
        let etat = if sanction.as_ref().is_some_and(|s| s.etat == "annulee") {
            "Décision annulée"
        } else {
            p.etat().mot_famille()
        };
        Ok(ProcedureFamille {
            id: p.id,
            numero: p.numero.clone(),
            etat,
            qualite,
            faits_reproches: partie.then(|| p.faits_reproches.clone()),
            notification_effective_le: p.notification_effective_le,
            fin_delai_defense: p.decision_possible_le.map(|d| d - Duration::days(1)),
            decision_possible_le: p.decision_possible_le,
            peut_deposer: partie
                && matches!(
                    p.etat(),
                    EtatProcedure::InformationEmise | EtatProcedure::ConseilSaisi
                ),
            pieces: pieces
                .into_iter()
                .map(
                    |(exemplaire_id, nature, contenu, emise_le, mode, etat)| PieceFamille {
                        exemplaire_id,
                        titre: titre_piece(&nature),
                        vos_droits: NaturePieceProcedure::parse(&nature)
                            .map(|n| rp::vos_droits(n, cadre))
                            .unwrap_or(""),
                        nature,
                        contenu,
                        emise_le,
                        mode,
                        etat,
                    },
                )
                .collect(),
            mes_observations: mes,
            sanction: sanction
                .filter(|s| s.etat == "notifiee")
                .map(|s| SanctionFamille {
                    libelle: CategorieSanction::parse(&s.categorie)
                        .map(|c| c.libelle())
                        .unwrap_or(""),
                    categorie: s.categorie,
                    duree_jours: s.duree_jours,
                    debut: if protege { None } else { s.debut },
                    fin: if protege { None } else { s.fin },
                    sursis: s.sursis,
                    decision_le: s.decision_le,
                    recours_jusqu_au: s.recours_jusqu_au,
                    efface_prevu_le: s.efface_prevu_le,
                }),
        })
    }

    // ── Effacement R511-13 IV des sanctions de la brique (tâche quotidienne de D0) ──────────────────────────

    /// Efface en profondeur les sanctions de la brique échues au `au_jour`, par paquets, puis rejoue le registre :
    /// sanction marquée effacée et motivation vidée, faits reprochés, pièces et défense de la procédure vidés ; une
    /// ligne sans texte au registre des effacements (D0). Les incidents (faits) suivent leur propre durée (RG-06).
    pub async fn discipline_effacer_echues_d3(
        &self,
        etab: Uuid,
        au_jour: NaiveDate,
        acteur: Option<Uuid>,
    ) -> Result<RapportEffacementD3, EntDbError> {
        let mut rapport = RapportEffacementD3::default();
        let dues: Vec<(Uuid, NaiveDate, bool)> = sqlx::query_as(
            "SELECT id, efface_prevu_le, public.ent_dis_eleve_gele(etablissement_id, eleve_id) FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND etat IN ('prononcee', 'notifiee', 'annulee') AND efface_prevu_le <= $2
                AND efface_le IS NULL
              ORDER BY efface_prevu_le, id",
        )
        .bind(etab)
        .bind(au_jour)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        for (id, due, gele) in dues {
            // Lot D7 : un gel (recours, contentieux, réquisition) reporte l'effacement jusqu'à sa levée.
            if gele {
                rapport.gelees += 1;
                continue;
            }
            if (rapport.effacees.len() as i64) >= crate::discipline_d0::EFFACEMENTS_PAR_PASSAGE {
                rapport.reportees += 1;
                continue;
            }
            if self
                .d3_effacer(etab, id, due, "delai_reglementaire", acteur)
                .await?
            {
                rapport.effacees.push(id);
            }
        }
        let a_rejouer: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT r.sanction_id, r.echeance FROM ent_dis_effacement r
               JOIN ent_dis_sanction s ON s.etablissement_id = r.etablissement_id AND s.id = r.sanction_id
              WHERE r.etablissement_id = $1 AND s.efface_le IS NULL ORDER BY r.created_at LIMIT $2",
        )
        .bind(etab)
        .bind(crate::discipline_d0::EFFACEMENTS_PAR_PASSAGE)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        for (id, due) in a_rejouer {
            if self.d3_effacer(etab, id, due, "rejeu", acteur).await? {
                rapport.rejouees.push(id);
            }
        }
        Ok(rapport)
    }

    /// Efface une sanction de la brique en profondeur (une transaction) : textes **archivés chiffrés** (lot D7) puis
    /// remplacés, registre, journal, événement. Rend `false` si elle l'était déjà.
    pub(crate) async fn d3_effacer(
        &self,
        etab: Uuid,
        sanction_id: Uuid,
        echeance: NaiveDate,
        motif: &str,
        acteur: Option<Uuid>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Lot D7 : les textes retirés sont d'abord déplacés dans l'archive chiffrée (§25), avant toute réécriture.
        crate::discipline_d7::archiver_textes_tx(
            &mut tx,
            self.infirmerie_repo().champs(),
            etab,
            sanction_id,
        )
        .await?;
        let ligne: Option<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_dis_sanction SET etat = 'effacee', efface_le = now(),
                    motivation = CASE WHEN motivation IS NULL THEN NULL ELSE public.ent_dis_texte_efface() END,
                    annulee_motif = CASE WHEN annulee_motif IS NULL THEN NULL ELSE public.ent_dis_texte_efface() END
              WHERE etablissement_id = $1 AND id = $2 AND efface_le IS NULL
              RETURNING eleve_id, procedure_id",
        )
        .bind(etab)
        .bind(sanction_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve, procedure)) = ligne else {
            return Ok(false);
        };
        sqlx::query(
            "UPDATE ent_dis_procedure SET faits_reproches = public.ent_dis_texte_efface(), efface_le = now(),
                    etat_motif = CASE WHEN etat_motif IS NULL THEN NULL ELSE public.ent_dis_texte_efface() END
              WHERE etablissement_id = $1 AND id = $2 AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(procedure)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_dis_piece SET contenu = public.ent_dis_texte_efface(), efface_le = now()
              WHERE etablissement_id = $1 AND procedure_id = $2 AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(procedure)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_dis_defense SET texte = CASE WHEN texte IS NULL THEN NULL ELSE public.ent_dis_texte_efface() END,
                    presents = NULL, efface_le = now()
              WHERE etablissement_id = $1 AND procedure_id = $2 AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(procedure)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Contre-revue D3 (M2) : le motif d'une mesure conservatoire et celui de sa levée sont des textes de la
        // procédure (R-DS25) : vidés aussi (garde recréée en 2276).
        sqlx::query(
            "UPDATE ent_dis_mesure_conservatoire SET motif = public.ent_dis_texte_efface(),
                    levee_motif = CASE WHEN levee_motif IS NULL THEN NULL ELSE public.ent_dis_texte_efface() END
              WHERE etablissement_id = $1 AND procedure_id = $2 AND motif <> public.ent_dis_texte_efface()",
        )
        .bind(etab)
        .bind(procedure)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Lot D4 : textes de l'exécution (révocation, responsabilisation, alternative) vidés aussi (R-DS25).
        crate::discipline_d4::effacer_tx(&mut tx, etab, sanction_id).await?;
        // Lot D5 : résumés d'audition devant le conseil (archivés par D7 juste avant), vidés avec la procédure.
        sqlx::query(
            "UPDATE ent_dis_audition SET resume = CASE WHEN resume IS NULL THEN NULL ELSE public.ent_dis_texte_efface() END,
                    efface_le = now()
              WHERE etablissement_id = $1 AND procedure_id = $2 AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(procedure)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Lot D7 : contestations des faits jointes à la procédure (DIS-316), vidées avec elle.
        sqlx::query(
            "UPDATE ent_dis_contestation_faits SET texte = public.ent_dis_texte_efface(), efface_le = now()
              WHERE etablissement_id = $1 AND procedure_id = $2 AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(procedure)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_dis_effacement (id, etablissement_id, sanction_id, echeance, motif, efface_par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, sanction_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(sanction_id)
        .bind(echeance)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "sanction",
            sanction_id,
            "sanction_effacee",
            acteur,
            Origine::Systeme,
            Some(motif),
        )
        .await?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: ev::SANCTION_EFFACEE.into(),
            aggregate: AggregateKind::Discipline,
            aggregate_id: sanction_id,
            eleve_id: Some(eleve),
            payload: json!({ "sanction_id": sanction_id, "procedure_id": procedure, "motif": motif }),
            actor_user_id: acteur.map(|a| a.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(true)
    }
}

/// L'élève est auteur présumé (rôle actif) de l'incident.
async fn exiger_auteur(
    conn: &mut PgConnection,
    etab: Uuid,
    incident: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_dis_implique WHERE etablissement_id = $1 AND incident_id = $2 AND eleve_id = $3
                         AND role = 'auteur_presume' AND fin_le IS NULL)",
    )
    .bind(etab)
    .bind(incident)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(refus(Refus::EleveNonImplique))
    }
}

async fn exemplaires_de_piece(
    conn: &mut PgConnection,
    etab: Uuid,
    piece: Uuid,
) -> Result<Vec<ExemplaireVue>, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_EXEMPLAIRE} WHERE x.etablissement_id = $1 AND x.piece_id = $2 ORDER BY x.id"
    ))
    .bind(etab)
    .bind(piece)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Modes propres restreints à un ensemble de destinataires.
fn filtrer(modes: &[(Uuid, ModeRemise)], garder: &[Uuid], _: bool) -> Vec<(Uuid, ModeRemise)> {
    modes
        .iter()
        .copied()
        .filter(|(d, _)| garder.contains(d))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meme_mention_du_droit_de_se_taire_que_d0() {
        assert_eq!(
            rp::MENTION_DROIT_DE_SE_TAIRE,
            crate::discipline_d0::MENTION_DROIT_DE_SE_TAIRE
        );
    }

    #[test]
    fn refus_classes() {
        assert!(matches!(
            refus(Refus::DejaPoursuivi),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
        assert!(matches!(
            refus(Refus::HorsCompetence),
            EntDbError::Refus(RefusMetier::Interdit, _)
        ));
        assert!(matches!(
            refus(Refus::DureeExclusion),
            EntDbError::Refus(RefusMetier::Invalide, _)
        ));
    }

    #[test]
    fn calendriers() {
        let samedi = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        assert!(calendrier("ouvrables")(samedi));
        assert!(!calendrier("ouvres")(samedi));
    }
}
