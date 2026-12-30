//! Socle 13, lot D10 « vigilance et pilotage » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §13.2, §19.8,
//! §21.4 ; migration 2272). Règles pures : `ent_discipline::vigilance`.
//!
//! Ce que porte ce module :
//! - **règles de vigilance** (DIS-107) : cinq indicateurs, un réglage d'ensemble « sensibilité » à trois positions ou
//!   un réglage par règle, toujours bornés ; inactives tant qu'on ne les a pas activées ;
//! - **évaluation** idempotente (tâche horaire et lancement à la main) : une alerte par élève et par règle, avec **les
//!   faits comptés** (ses raisons) ; un fait déjà compté par une alerte de la même règle ne l'est plus ;
//! - **alertes** (DIS-238) : lues par qui lit les alertes (vie scolaire, direction), jamais par la famille ni l'élève ;
//!   prise en charge, clôture par une suite choisie dans une liste fermée ; **jamais** une sanction (R-DS14) ;
//! - **suivre un élève** (DIS-239) : un adulte qui observe l'élève le suit 90 jours au plus et voit ses nouvelles
//!   punitions et ses nouveaux incidents (comptes et dates, sans texte) ;
//! - **synthèse vie scolaire** pour le conseil de classe (DIS-240) : comptes et sanctions **non effacées**, aucun texte ;
//! - **tableau de bord** (DIS-241) : tuiles du jour et des échéances ;
//! - **pilotage sans nom** (DIS-259, DIS-264, RG-27) : registre anonymisé des sanctions, bilan au conseil
//!   d'administration, indicateurs et bilan des situations de harcèlement, sous **secret statistique** (§21.4) ;
//! - **signalements externes** tracés (DIS-286, RG-17) et rappel « Faits établissement » des incidents graves.
//!
//! Tout accès passe par `TenantTx` ; journal du socle et événements dans la transaction du fait.

use crate::discipline_d0::exiger_profil_direction;
use crate::discipline_d1::{annee_scolaire, journaliser, publier};
use crate::discipline_d5::{aujourdhui, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::evenements as ev;
use ent_discipline::regles::Refus;
use ent_discipline::vigilance::{self as rv, bornes};
use ent_discipline::{
    CategorieSanction, ClotureAlerte, DestinataireExterne, EtatAlerteVigilance,
    IndicateurVigilance, LieuType, NaturePunition, ObjetSignalementExterne, Origine,
    SensibiliteVigilance,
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

/// Les refus propres au lot D10 ; les autres suivent le classement de D5.
fn refus10(r: Refus) -> EntDbError {
    use Refus::*;
    match r {
        VigilanceHorsBornes | SuiviEleveTropLong => {
            EntDbError::Refus(RefusMetier::Invalide, r.message())
        }
        AlerteClose | SuiviEleveDejaEnCours => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        _ => refus(r),
    }
}

fn staff(role: &str) -> bool {
    Role::parse(role).is_some_and(|r| r.is_staff())
}

/// Bornes d'une année scolaire (1er septembre – 31 août) qui commence en `annee`.
fn bornes_annee(annee: i32) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let du =
        NaiveDate::from_ymd_opt(annee, 9, 1).ok_or_else(|| invalide("année scolaire invalide"))?;
    let au = NaiveDate::from_ymd_opt(annee + 1, 8, 31)
        .ok_or_else(|| invalide("année scolaire invalide"))?;
    Ok((du, au))
}

/// Une période de lecture : début avant fin, au plus 400 jours.
fn periode(du: NaiveDate, au: NaiveDate) -> Result<(), EntDbError> {
    if au < du || au - du > Duration::days(400) {
        return Err(invalide(
            "une période va d'une date à une date postérieure, sur 400 jours au plus",
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Vues et commandes
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RegleVigilanceVue {
    pub id: Uuid,
    pub indicateur: String,
    pub seuil: i16,
    pub fenetre_jours: i16,
    pub actif: bool,
    pub sensibilite: Option<String>,
    pub modifie_le: DateTime<Utc>,
    #[sqlx(skip)]
    pub libelle: String,
}

const COLONNES_REGLE: &str = "id, indicateur, seuil, fenetre_jours, actif, sensibilite, modifie_le";

fn libeller_regle(mut r: RegleVigilanceVue) -> RegleVigilanceVue {
    if let Some(i) = IndicateurVigilance::parse(&r.indicateur) {
        r.libelle = rv::libelle_regle(i, r.seuil, r.fenetre_jours);
    }
    r
}

#[derive(Debug, Clone)]
pub struct ReglerVigilance {
    pub indicateur: IndicateurVigilance,
    pub seuil: i16,
    pub fenetre_jours: i16,
    pub actif: bool,
}

/// Une alerte de vigilance avec ses raisons lisibles (« 3 punitions : 3/11, 7/11, 12/11 »).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AlerteVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub indicateur: String,
    pub seuil: i16,
    pub fenetre_jours: i16,
    pub constatee_le: NaiveDate,
    pub valeur: i16,
    pub etat: String,
    pub pris_en_charge_par: Option<Uuid>,
    pub pris_en_charge_le: Option<DateTime<Utc>>,
    pub cloture: Option<String>,
    pub close_le: Option<DateTime<Utc>>,
    #[sqlx(skip)]
    pub regle: String,
    #[sqlx(skip)]
    pub raisons: String,
    /// Nom et classe, seulement pour qui voit l'élève et n'en est pas un responsable (déport).
    #[sqlx(skip)]
    pub eleve_nom: Option<String>,
    #[sqlx(skip)]
    pub eleve_classe: Option<String>,
}

const COLONNES_ALERTE: &str =
    "id, eleve_id, indicateur, seuil, fenetre_jours, constatee_le, valeur, etat, \
                               pris_en_charge_par, pris_en_charge_le, cloture, close_le";

/// Un fait compté par une alerte : sa nature, son identifiant et sa date, jamais son texte.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct FaitAlerteVue {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub fait_le: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlerteDetail {
    pub alerte: AlerteVue,
    pub faits: Vec<FaitAlerteVue>,
}

/// Un élève suivi par un adulte (DIS-239) et ce qui est arrivé depuis le début du suivi.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EleveSuiviVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    #[sqlx(skip)]
    pub punitions: i64,
    #[sqlx(skip)]
    pub incidents: i64,
    #[sqlx(skip)]
    pub dernier_fait_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompteVue {
    pub code: String,
    pub libelle: String,
    pub n: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SanctionSyntheseVue {
    pub categorie: String,
    pub decision_le: NaiveDate,
    pub sursis: Option<String>,
    #[sqlx(skip)]
    pub libelle: String,
}

/// Synthèse vie scolaire pour le conseil de classe (DIS-240) : comptes, sanctions non effacées, aucun texte.
#[derive(Debug, Clone, Serialize)]
pub struct SyntheseConseil {
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub punitions: Vec<CompteVue>,
    pub exclusions_cours: i64,
    pub retenues_faites: i64,
    pub retenues_manquees: i64,
    pub observations_positives: i64,
    pub observations_negatives: i64,
    pub sanctions: Vec<SanctionSyntheseVue>,
    pub mesures_en_cours: i64,
    pub suivi_educatif_en_cours: bool,
}

/// Tableau de bord de la vie scolaire (DIS-241). Les tuiles réservées valent `None` sans le droit.
#[derive(Debug, Clone, Serialize)]
pub struct TableauDeBord {
    pub jour: NaiveDate,
    pub incidents_du_jour: i64,
    pub incidents_a_traiter: i64,
    pub incidents_graves_a_traiter: i64,
    pub exclusions_cours_du_jour: i64,
    pub retenues_du_jour: i64,
    pub eleves_en_retenue_du_jour: i64,
    pub procedures_a_echeance: i64,
    pub suivis_a_bilan: i64,
    pub mesures_a_bilan: i64,
    pub alertes_ouvertes: Option<i64>,
    pub rappels_faits_etablissement: Option<i64>,
}

/// Une ligne du registre anonymisé des sanctions (RG-27, R421-20 3°) : faits par catégories et sanction, sans nom.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneRegistre {
    pub decision_le: NaiveDate,
    pub categorie: String,
    pub duree_jours: Option<i16>,
    pub sursis: Option<String>,
    pub sursis_jours: Option<i16>,
    pub instance: Option<String>,
    pub faits: Option<String>,
    pub recours: bool,
    pub annulee: bool,
    #[sqlx(skip)]
    pub libelle: String,
}

/// Une case d'un tableau sous secret statistique : `n` vaut `None` quand la case est masquée (1 à 4).
#[derive(Debug, Clone, Serialize)]
pub struct Case {
    pub cle: String,
    pub libelle: String,
    pub n: Option<i64>,
}

/// Bilan annuel au conseil d'administration (RG-27).
#[derive(Debug, Clone, Serialize)]
pub struct BilanCa {
    pub annee: i32,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub sanctions: Option<i64>,
    pub sanctions_par_categorie: Vec<Case>,
    pub conseils_tenus: Option<i64>,
    pub demandes_saisine: Option<i64>,
    pub saisines_accordees: Option<i64>,
    pub saisines_refusees: Option<i64>,
    pub saisines_en_attente: Option<i64>,
    pub punitions: Option<i64>,
    pub exclusions_cours: Option<i64>,
    pub mesures_conservatoires: Option<i64>,
}

/// Indicateurs sans nom (DIS-264, §21.4).
#[derive(Debug, Clone, Serialize)]
pub struct Indicateurs {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub incidents_par_mois: Vec<Case>,
    pub incidents_par_lieu: Vec<Case>,
    pub incidents_par_gravite: Vec<Case>,
    pub punitions_par_nature: Vec<Case>,
    pub exclusions_cours_par_mois: Vec<Case>,
    pub sanctions_par_categorie: Vec<Case>,
}

/// Bilan anonyme des situations de harcèlement (DIS-259).
#[derive(Debug, Clone, Serialize)]
pub struct BilanHarcelement {
    pub annee: i32,
    pub signalements: Option<i64>,
    pub signalements_non_fondes: Option<i64>,
    pub situations: Option<i64>,
    pub situations_par_nature: Vec<Case>,
    pub situations_par_issue: Vec<Case>,
    pub situations_en_cours: Option<i64>,
    pub faits_etablis: Option<i64>,
    pub transmissions: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct TracerSignalementExterne {
    pub destinataire: DestinataireExterne,
    pub objet: ObjetSignalementExterne,
    pub objet_id: Option<Uuid>,
    pub signale_le: NaiveDate,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SignalementExterneVue {
    pub id: Uuid,
    pub destinataire: String,
    pub objet_type: String,
    pub objet_id: Option<Uuid>,
    pub signale_le: NaiveDate,
    pub reference: Option<String>,
    pub par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

const COLONNES_SIGNALEMENT: &str =
    "id, destinataire, objet_type, objet_id, signale_le, reference, par_user_id, cree_le";

/// Rappel « Faits établissement » (RG-17) : un incident grave sans trace de signalement, avec les éléments à reporter
/// (date, lieu, catégories), sans nom.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RappelFaitsEtablissement {
    pub incident_id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub lieu_type: String,
    pub categories: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------
// Faits comptés par une règle
// ---------------------------------------------------------------------------------------------------------------

/// Avis aux adultes qui suivent l'élève (DIS-239) : une punition ou un incident de plus. Ni nom ni motif : la liste
/// « élèves suivis » relit les droits au moment de l'ouverture. L'auteur du fait n'est pas prévenu.
pub(crate) async fn avertir_suiveurs(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    eleve: Uuid,
    fait: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let suiveurs: Vec<Uuid> = sqlx::query_scalar(
        "SELECT s.user_id FROM ent_dis_eleve_suivi_adulte s
          WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.arrete_le IS NULL AND s.user_id <> $3
            AND s.fin >= ent_aujourdhui_etab($1, now())
            AND EXISTS (SELECT 1 FROM ent_membership m WHERE m.etablissement_id = $1 AND m.user_id = s.user_id
                         AND m.role NOT IN ('parent', 'eleve') AND m.etat = 'ouvert'
                         AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab($1, now())))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(acteur)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let avis = Avis {
        etablissement_id: etab,
        kind: "discipline.suivi_fait",
        titre: "Du nouveau pour un élève que vous suivez",
        corps: "Ouvrez la liste de vos élèves suivis dans la vie scolaire.",
        eleve_id: None,
        objet_id: fait,
        cle: format!("discipline:suivi:{fait}:{eleve}"),
    };
    notifier_comptes(tx, &avis, &suiveurs).await?;
    Ok(())
}

/// Les faits d'un indicateur dans la fenêtre `[du, au]` (jour de l'établissement), hors faits déjà comptés par une
/// alerte de la même règle : `(eleve_id, objet_type, objet_id, fait_le)`.
async fn faits_indicateur(
    conn: &mut PgConnection,
    etab: Uuid,
    regle: Uuid,
    indicateur: IndicateurVigilance,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Vec<(Uuid, String, Uuid, NaiveDate)>, EntDbError> {
    let (objet, select) = match indicateur {
        IndicateurVigilance::Punitions => ("punition",
            "SELECT p.eleve_id, p.id, ent_aujourdhui_etab($1, p.donnee_le) AS j FROM ent_dis_punition p
              WHERE p.etablissement_id = $1 AND p.etat NOT IN ('annulee', 'levee') AND p.purge_le IS NULL"),
        IndicateurVigilance::ExclusionsCours => ("exclusion_cours",
            "SELECT x.eleve_id, x.punition_id, ent_aujourdhui_etab($1, x.exclu_le) AS j FROM ent_dis_exclusion_cours x
               JOIN ent_dis_punition p ON p.etablissement_id = x.etablissement_id AND p.id = x.punition_id
              WHERE x.etablissement_id = $1 AND p.etat NOT IN ('annulee', 'levee') AND p.purge_le IS NULL"),
        IndicateurVigilance::ObservationsNegatives => ("observation",
            "SELECT o.eleve_id, o.id, ent_aujourdhui_etab($1, o.cree_le) AS j FROM ent_dis_observation o
              WHERE o.etablissement_id = $1 AND o.sens = 'negative' AND o.etat = 'active' AND o.purge_le IS NULL"),
        IndicateurVigilance::RetenuesManquees => ("retenue_affectation",
            "SELECT p.eleve_id, a.id, ent_aujourdhui_etab($1, a.pointe_le) AS j FROM ent_dis_retenue_affectation a
               JOIN ent_dis_punition p ON p.etablissement_id = a.etablissement_id AND p.id = a.punition_id
              WHERE a.etablissement_id = $1 AND a.presence = 'absent' AND a.pointe_le IS NOT NULL
                AND p.etat NOT IN ('annulee', 'levee') AND p.purge_le IS NULL"),
        IndicateurVigilance::Incidents => ("implique",
            "SELECT i.eleve_id, i.id, ent_aujourdhui_etab($1, n.survenu_le) AS j FROM ent_dis_implique i
               JOIN ent_dis_incident n ON n.etablissement_id = i.etablissement_id AND n.id = i.incident_id
              WHERE i.etablissement_id = $1 AND i.role = 'auteur_presume' AND i.eleve_id IS NOT NULL
                AND i.fin_le IS NULL AND n.etat NOT IN ('classe_sans_suite', 'fusionne')"),
    };
    let rows: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(&format!(
        "SELECT f.eleve_id, f.id, f.j FROM ({select}) AS f(eleve_id, id, j)
          WHERE f.j BETWEEN $2 AND $3
            AND NOT EXISTS (SELECT 1 FROM ent_dis_alerte_fait af JOIN ent_dis_alerte a
                                ON a.etablissement_id = af.etablissement_id AND a.id = af.alerte_id
                             WHERE af.etablissement_id = $1 AND a.regle_id = $4 AND af.objet_type = $5
                               AND af.objet_id = f.id)
          ORDER BY f.eleve_id, f.j"
    ))
    .bind(etab)
    .bind(du)
    .bind(au)
    .bind(regle)
    .bind(objet)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(e, id, j)| (e, objet.to_string(), id, j))
        .collect())
}

async fn raisons_alertes(
    conn: &mut PgConnection,
    etab: Uuid,
    alertes: &mut [AlerteVue],
) -> Result<(), EntDbError> {
    if alertes.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = alertes.iter().map(|a| a.id).collect();
    let rows: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT alerte_id, fait_le FROM ent_dis_alerte_fait WHERE etablissement_id = $1 AND alerte_id = ANY($2)
          ORDER BY fait_le",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    for a in alertes.iter_mut() {
        if let Some(i) = IndicateurVigilance::parse(&a.indicateur) {
            let dates: Vec<NaiveDate> = rows
                .iter()
                .filter(|(id, _)| *id == a.id)
                .map(|(_, d)| *d)
                .collect();
            a.regle = rv::libelle_regle(i, a.seuil, a.fenetre_jours);
            a.raisons = rv::raisons(i, &dates);
        }
    }
    Ok(())
}

fn case(cle: String, libelle: String, n: i64, eleves: i64) -> Case {
    // Une case est masquée si le compte ou le nombre d'élèves distincts vaut de 1 à 4 (§21.4).
    let n = rv::secret(n).and(rv::secret(eleves)).map(|_| n);
    Case { cle, libelle, n }
}

/// Secret secondaire (contre-revue D10, M4) : une case masquée seule dans sa série se retrouverait par différence
/// (avec le total, ou avec une autre série de même total) ; on masque alors aussi la plus petite case affichée non
/// nulle de la série, ou le total quand la série n'en a pas d'autre.
fn completer_secret(cases: &mut [Case], total: Option<&mut Option<i64>>) {
    if cases.iter().filter(|c| c.n.is_none()).count() != 1 {
        return;
    }
    let plus_petite = cases
        .iter_mut()
        .filter(|c| c.n.is_some_and(|n| n > 0))
        .min_by_key(|c| c.n.unwrap_or(i64::MAX));
    match plus_petite {
        Some(c) => c.n = None,
        None => {
            if let Some(t) = total {
                *t = None;
            }
        }
    }
}

async fn cases(
    conn: &mut PgConnection,
    sql: &str,
    etab: Uuid,
    du: NaiveDate,
    au: NaiveDate,
    libelle: fn(&str) -> String,
) -> Result<Vec<Case>, EntDbError> {
    let rows: Vec<(String, i64, i64)> = sqlx::query_as(sql)
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    let mut v: Vec<Case> = rows
        .into_iter()
        .map(|(k, n, e)| {
            let l = libelle(&k);
            case(k, l, n, e)
        })
        .collect();
    completer_secret(&mut v, None);
    Ok(v)
}

async fn compte(
    conn: &mut PgConnection,
    sql: &str,
    etab: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(sql)
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Un compte et son nombre d'élèves distincts, sous secret statistique (§21.4 ; contre-revue D10, M4) : un total
/// d'un seul élève est masqué comme une case.
async fn compte_secret(
    conn: &mut PgConnection,
    sql: &str,
    etab: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Option<i64>, EntDbError> {
    let (n, e): (i64, i64) = sqlx::query_as(sql)
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(rv::secret(n).and(rv::secret(e)).map(|_| n))
}

fn sans_libelle(k: &str) -> String {
    k.to_string()
}

fn libelle_lieu(k: &str) -> String {
    LieuType::parse(k)
        .map(|l| l.libelle().to_string())
        .unwrap_or_else(|| k.to_string())
}

fn libelle_nature(k: &str) -> String {
    NaturePunition::parse(k)
        .map(|l| l.libelle().to_string())
        .unwrap_or_else(|| k.to_string())
}

fn libelle_categorie(k: &str) -> String {
    CategorieSanction::parse(k)
        .map(|l| l.libelle().to_string())
        .unwrap_or_else(|| k.to_string())
}

fn libelle_situation(k: &str) -> String {
    ent_discipline::NatureSituation::parse(k)
        .map(|l| l.libelle().to_string())
        .or_else(|| ent_discipline::IssueSituation::parse(k).map(|l| l.libelle().to_string()))
        .unwrap_or_else(|| k.to_string())
}

impl PgEnt {
    async fn d10_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<bool, EntDbError> {
        if !staff(role) {
            return Ok(false);
        }
        self.a_action_etablissement(etab, acteur, role, action)
            .await
    }

    async fn d10_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self.d10_a(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    // ── Règles de vigilance (DIS-107) ──────────────────────────────────────────────────────────────────────

    /// Les règles de l'établissement : qui les règle ou qui lit les alertes.
    pub async fn discipline_vigilance_regles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RegleVigilanceVue>, EntDbError> {
        if !self
            .d10_a(etab, acteur, role, Action::DisciplineParametrer)
            .await?
            && !self
                .d10_a(etab, acteur, role, Action::DisciplineAlertesLire)
                .await?
        {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Vec<RegleVigilanceVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_REGLE} FROM ent_dis_vigilance_regle WHERE etablissement_id = $1 ORDER BY indicateur"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().map(libeller_regle).collect())
    }

    async fn poser_regle(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        acteur: Uuid,
        indicateur: IndicateurVigilance,
        seuil: i16,
        fenetre: i16,
        actif: bool,
        sensibilite: Option<SensibiliteVigilance>,
    ) -> Result<RegleVigilanceVue, EntDbError> {
        let r: RegleVigilanceVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_vigilance_regle (id, etablissement_id, indicateur, seuil, fenetre_jours, actif,
                                                  sensibilite, modifie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (etablissement_id, indicateur) DO UPDATE
                SET seuil = EXCLUDED.seuil, fenetre_jours = EXCLUDED.fenetre_jours, actif = EXCLUDED.actif,
                    sensibilite = EXCLUDED.sensibilite, modifie_par = EXCLUDED.modifie_par, modifie_le = now()
             RETURNING {COLONNES_REGLE}"
        ))
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(indicateur.code())
        .bind(seuil)
        .bind(fenetre)
        .bind(actif)
        .bind(sensibilite.map(|s| s.code()))
        .bind(acteur)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut *tx,
            etab,
            "vigilance_regle",
            r.id,
            if actif { "reglee" } else { "desactivee" },
            Some(acteur),
            Origine::Ecran,
            Some(indicateur.code()),
        )
        .await?;
        Ok(libeller_regle(r))
    }

    /// Réglage d'ensemble (S-1310 à S-1313) : active les cinq règles aux seuils préréglés de la sensibilité choisie.
    pub async fn discipline_vigilance_sensibilite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: SensibiliteVigilance,
    ) -> Result<Vec<RegleVigilanceVue>, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v = Vec::new();
        for p in rv::prereglage(s) {
            v.push(
                Self::poser_regle(
                    &mut tx,
                    etab,
                    acteur,
                    p.indicateur,
                    p.seuil,
                    p.fenetre_jours,
                    true,
                    Some(s),
                )
                .await?,
            );
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Réglage d'une règle à la main (bornes 2 à 20 faits, 7 à 120 jours) ou sa désactivation.
    pub async fn discipline_vigilance_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: ReglerVigilance,
    ) -> Result<RegleVigilanceVue, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        rv::regle_valide(cmd.seuil, cmd.fenetre_jours).map_err(refus10)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = Self::poser_regle(
            &mut tx,
            etab,
            acteur,
            cmd.indicateur,
            cmd.seuil,
            cmd.fenetre_jours,
            cmd.actif,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    // ── Évaluation (idempotente) ───────────────────────────────────────────────────────────────────────────

    /// Évalue les règles actives d'un établissement au jour de l'établissement ; rend le nombre d'alertes créées.
    /// Idempotente : une seule alerte non close par élève et par règle ; un fait déjà compté ne l'est plus.
    pub async fn discipline_vigilance_evaluer_systeme(
        &self,
        etab: Uuid,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let regles: Vec<(Uuid, String, i16, i16)> = sqlx::query_as(
            "SELECT id, indicateur, seuil, fenetre_jours FROM ent_dis_vigilance_regle
              WHERE etablissement_id = $1 AND actif ORDER BY indicateur FOR UPDATE",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut creees = 0;
        for (regle, code, seuil, fenetre) in regles {
            let Some(indicateur) = IndicateurVigilance::parse(&code) else {
                continue;
            };
            let du = rv::debut_fenetre(jour, fenetre);
            let faits = faits_indicateur(&mut tx, etab, regle, indicateur, du, jour).await?;
            let ouvertes: Vec<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM ent_dis_alerte WHERE etablissement_id = $1 AND regle_id = $2 AND etat <> 'close'",
            )
            .bind(etab)
            .bind(regle)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut eleves: Vec<Uuid> = faits.iter().map(|f| f.0).collect();
            eleves.dedup();
            for eleve in eleves {
                if ouvertes.contains(&eleve) {
                    continue;
                }
                let siens: Vec<((String, Uuid), NaiveDate)> = faits
                    .iter()
                    .filter(|f| f.0 == eleve)
                    .map(|f| ((f.1.clone(), f.2), f.3))
                    .collect();
                let Some(retenus) = rv::faits_retenus(&siens, seuil, fenetre, jour) else {
                    continue;
                };
                let id = Uuid::new_v4();
                let valeur = i16::try_from(retenus.len()).unwrap_or(i16::MAX).min(500);
                sqlx::query(
                    "INSERT INTO ent_dis_alerte (id, etablissement_id, eleve_id, regle_id, indicateur, seuil,
                                                 fenetre_jours, constatee_le, valeur)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                )
                .bind(id)
                .bind(etab)
                .bind(eleve)
                .bind(regle)
                .bind(indicateur.code())
                .bind(seuil)
                .bind(fenetre)
                .bind(jour)
                .bind(valeur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                for ((objet_type, objet_id), le) in &retenus {
                    sqlx::query(
                        "INSERT INTO ent_dis_alerte_fait (etablissement_id, alerte_id, objet_type, objet_id, fait_le)
                         VALUES ($1, $2, $3, $4, $5)",
                    )
                    .bind(etab)
                    .bind(id)
                    .bind(objet_type)
                    .bind(objet_id)
                    .bind(le)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
                journaliser(
                    &mut tx,
                    etab,
                    "alerte",
                    id,
                    "constatee",
                    None,
                    Origine::Systeme,
                    Some(indicateur.code()),
                )
                .await?;
                // Avis interne au référent (socle 8) : ni la famille ni l'élève ne le reçoivent (R-DS14).
                tx.publier(ent_events::MetierEventDraft {
                    etablissement_id: etab,
                    type_name: ev::VIGILANCE_ALERTE.to_string(),
                    aggregate: ent_events::AggregateKind::Discipline,
                    aggregate_id: id,
                    eleve_id: Some(eleve),
                    payload: json!({ "alerte_id": id, "indicateur": indicateur.code(), "valeur": valeur,
                                     "famille": false }),
                    actor_user_id: None,
                })
                .await?;
                self.avertir_referents_vigilance(&mut tx, etab, id, eleve)
                    .await?;
                creees += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(creees)
    }

    /// Avis d'une nouvelle alerte (DIS-238) aux CPE référents de la classe de l'élève qui ont le droit de la lire ; à
    /// défaut de référent, aux CPE ; à défaut, à tous ceux qui ont ce droit. Le texte ne nomme pas l'élève.
    async fn avertir_referents_vigilance(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        alerte: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let lecteurs = self
            .porteurs_du_droit_conn(tx, etab, Action::DisciplineAlertesLire)
            .await?;
        let classe: Option<String> = sqlx::query_scalar(
            "SELECT classe FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        let referents: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT pe.user_id
               FROM ent_mission m
               JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'cpe_referent'
               JOIN ent_agent a ON a.etablissement_id = m.etablissement_id AND a.id = m.agent_id
               JOIN ent_personne pe ON pe.etablissement_id = a.etablissement_id AND pe.id = a.personne_id
               JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
               JOIN ent_classe c ON c.etablissement_id = m.etablissement_id
                    AND ((p.nature = 'classe' AND p.cible_id = c.id) OR (p.nature = 'niveau' AND p.cible_id = c.niveau_id))
               JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id
                    AND y.date_debut <= ent_aujourdhui_etab($1, now()) AND y.date_fin >= ent_aujourdhui_etab($1, now())
              WHERE m.etablissement_id = $1 AND pe.user_id IS NOT NULL AND m.annule_le IS NULL
                AND m.du <= ent_aujourdhui_etab($1, now()) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1, now()))
                AND $2 IN (c.code, c.libelle)",
        )
        .bind(etab)
        .bind(&classe)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let mut dest: Vec<Uuid> = lecteurs
            .iter()
            .copied()
            .filter(|u| referents.contains(u))
            .collect();
        if dest.is_empty() {
            let cpe: Vec<Uuid> = sqlx::query_scalar(
                "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'cpe' AND etat = 'ouvert'
                    AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1, now()))",
            )
            .bind(etab)
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
            dest = lecteurs
                .iter()
                .copied()
                .filter(|u| cpe.contains(u))
                .collect();
        }
        if dest.is_empty() {
            dest = lecteurs;
        }
        let corps = match classe.filter(|c| !c.is_empty()) {
            Some(c) => format!("Un élève de {c} atteint une règle de vigilance. Le détail est dans la vie scolaire."),
            None => "Un élève atteint une règle de vigilance. Le détail est dans la vie scolaire.".to_string(),
        };
        let avis = Avis {
            etablissement_id: etab,
            kind: "discipline.vigilance_alerte",
            titre: "Alerte de vigilance à examiner",
            corps: &corps,
            eleve_id: None,
            objet_id: alerte,
            cle: format!("discipline:alerte:{alerte}"),
        };
        notifier_comptes(tx, &avis, &dest).await?;
        Ok(())
    }

    /// Liste nominative des punitions d'une période (DIS-263), en CSV. Droit à part, éteint par défaut ; jamais un
    /// professeur ; ni les punitions annulées, levées ou purgées, ni celles d'un élève dont le lecteur est responsable ;
    /// chaque punition sortie est journalisée. Ni motif ni texte.
    pub async fn discipline_punitions_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<String, EntDbError> {
        if role == "prof" {
            return Err(interdit());
        }
        self.d10_exiger(etab, acteur, role, Action::DisciplineExporter)
            .await?;
        periode(du, au)?;
        if (au - du).num_days() > 400 {
            return Err(invalide("période d'export limitée à 400 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, Uuid, String, NaiveDate, String, String, String, String)> = sqlx::query_as(
            "SELECT p.id, p.eleve_id, p.numero, ent_aujourdhui_etab($1, p.donnee_le), btrim(concat_ws(' ', e.nom, e.prenom)),
                    coalesce(e.classe, ''), t.libelle, p.etat
               FROM ent_dis_punition p
               JOIN ent_dis_punition_type t ON t.etablissement_id = p.etablissement_id AND t.id = p.type_id
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.etat NOT IN ('annulee', 'levee') AND p.purge_le IS NULL
                AND ent_aujourdhui_etab($1, p.donnee_le) BETWEEN $2 AND $3
              ORDER BY 4, 5, p.numero LIMIT 20000",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut parent: std::collections::HashMap<Uuid, bool> = Default::default();
        for l in &lignes {
            if let std::collections::hash_map::Entry::Vacant(place) = parent.entry(l.1) {
                place.insert(self.est_titulaire_autorise(etab, acteur, l.1).await?);
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut csv = String::from("\u{feff}numero;date;eleve;classe;punition;etat\r\n");
        for (id, eleve, numero, jour, nom, classe, libelle, etat) in &lignes {
            if parent.get(eleve) == Some(&true) {
                continue;
            }
            journaliser(
                &mut tx,
                etab,
                "punition",
                *id,
                "export_nominatif",
                Some(acteur),
                Origine::Ecran,
                None,
            )
            .await?;
            let champs = [
                numero.clone(),
                jour.format("%d/%m/%Y").to_string(),
                nom.clone(),
                classe.clone(),
                libelle.clone(),
                etat.replace('_', " "),
            ];
            csv.push_str(
                &champs
                    .iter()
                    .map(|c| crate::assiduite_as9b::cellule_csv(c))
                    .collect::<Vec<_>>()
                    .join(";"),
            );
            csv.push_str("\r\n");
        }
        tx.commit().await.map_err(db)?;
        Ok(csv)
    }

    /// Lancement à la main par qui règle la vigilance.
    pub async fn discipline_vigilance_evaluer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<usize, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        self.discipline_vigilance_evaluer_systeme(etab).await
    }

    /// Tâche système : évalue chaque établissement ; un établissement en erreur n'arrête pas les suivants.
    pub async fn discipline_vigilance_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("discipline_vigilance"),
        )
        .await
        .map_err(db)?
        {
            match self.discipline_vigilance_tache_etablissement(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, "vigilance : {e}"),
            }
        }
        Ok(total)
    }

    /// Passage planifié d'un établissement : rien s'il a coupé l'automatisme (l'évaluation à la main reste possible).
    async fn discipline_vigilance_tache_etablissement(
        &self,
        etab: Uuid,
    ) -> Result<usize, EntDbError> {
        if !self.automatisme_actif(etab, "discipline.vigilance").await? {
            return Ok(0);
        }
        self.discipline_vigilance_evaluer_systeme(etab).await
    }

    // ── Alertes (DIS-238) ──────────────────────────────────────────────────────────────────────────────────

    /// Les alertes (non closes, ou closes), éventuellement d'un élève. Jamais la famille ni l'élève.
    pub async fn discipline_alertes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        closes: bool,
        eleve: Option<Uuid>,
    ) -> Result<Vec<AlerteVue>, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineAlertesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v: Vec<AlerteVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_ALERTE} FROM ent_dis_alerte
              WHERE etablissement_id = $1 AND ((etat = 'close') = $2) AND ($3::uuid IS NULL OR eleve_id = $3)
              ORDER BY constatee_le DESC, id"
        ))
        .bind(etab)
        .bind(closes)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        raisons_alertes(&mut tx, etab, &mut v).await?;
        tx.commit().await.map_err(db)?;
        self.nommer_alertes(etab, acteur, role, &mut v).await?;
        Ok(v)
    }

    /// Ajoute le nom et la classe de chaque élève que le lecteur voit ; un responsable de l'élève n'a pas son nom.
    async fn nommer_alertes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        v: &mut [AlerteVue],
    ) -> Result<(), EntDbError> {
        for a in v.iter_mut() {
            match self
                .exiger_action_eleve(
                    etab,
                    acteur,
                    role,
                    Action::DisciplineAlertesLire,
                    a.eleve_id,
                )
                .await
            {
                Ok(()) => {}
                Err(EntDbError::Forbidden) => continue,
                Err(e) => return Err(e),
            }
            if self
                .est_titulaire_autorise(etab, acteur, a.eleve_id)
                .await?
            {
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let (nom, classe): (String, Option<String>) = sqlx::query_as(
                "SELECT btrim(concat_ws(' ', nom, prenom)), classe FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            a.eleve_nom = Some(nom);
            a.eleve_classe = classe.filter(|c| !c.is_empty());
        }
        Ok(())
    }

    async fn lire_alerte(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        verrou: bool,
    ) -> Result<AlerteVue, EntDbError> {
        let lock = if verrou { " FOR UPDATE" } else { "" };
        sqlx::query_as(&format!(
            "SELECT {COLONNES_ALERTE} FROM ent_dis_alerte WHERE etablissement_id = $1 AND id = $2{lock}"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    /// Le détail d'une alerte et les faits qu'elle compte ; la lecture est journalisée.
    pub async fn discipline_alerte_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<AlerteDetail, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineAlertesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut a = vec![Self::lire_alerte(&mut tx, etab, id, false).await?];
        raisons_alertes(&mut tx, etab, &mut a).await?;
        let faits: Vec<FaitAlerteVue> = sqlx::query_as(
            "SELECT objet_type, objet_id, fait_le FROM ent_dis_alerte_fait WHERE etablissement_id = $1 AND alerte_id = $2
              ORDER BY fait_le, objet_type, objet_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "alerte",
            id,
            "lecture",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.nommer_alertes(etab, acteur, role, &mut a).await?;
        Ok(AlerteDetail {
            alerte: a.remove(0),
            faits,
        })
    }

    pub async fn discipline_alerte_prendre_en_charge_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineAlertesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = Self::lire_alerte(&mut tx, etab, id, true).await?;
        match EtatAlerteVigilance::parse(&a.etat) {
            Some(EtatAlerteVigilance::Close) => return Err(refus10(Refus::AlerteClose)),
            Some(EtatAlerteVigilance::PriseEnCharge) => return Ok(()),
            _ => {}
        }
        sqlx::query(
            "UPDATE ent_dis_alerte SET etat = 'prise_en_charge', pris_en_charge_par = $3, pris_en_charge_le = now(),
                    modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "alerte",
            id,
            "prise_en_charge",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt une alerte par une suite d'une liste fermée. Une alerte close n'est jamais une sanction.
    pub async fn discipline_alerte_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cloture: ClotureAlerte,
    ) -> Result<(), EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineAlertesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = Self::lire_alerte(&mut tx, etab, id, true).await?;
        if a.etat == EtatAlerteVigilance::Close.code() {
            return Err(refus10(Refus::AlerteClose));
        }
        sqlx::query(
            "UPDATE ent_dis_alerte SET etat = 'close', cloture = $3, close_par = $4, close_le = now(), modifie_le = now(),
                    pris_en_charge_par = coalesce(pris_en_charge_par, $4),
                    pris_en_charge_le = coalesce(pris_en_charge_le, now())
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(cloture.code())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "alerte",
            id,
            "close",
            Some(acteur),
            Origine::Ecran,
            Some(cloture.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::VIGILANCE_ALERTE_CLOSE,
            id,
            Some(a.eleve_id),
            json!({ "alerte_id": id, "cloture": cloture.code(), "famille": false }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Suivre un élève (DIS-239) ──────────────────────────────────────────────────────────────────────────

    /// Un adulte qui observe l'élève le suit `jours` (30 par défaut, 90 au plus).
    pub async fn discipline_suivre_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        jours: Option<i64>,
    ) -> Result<EleveSuiviVue, EntDbError> {
        if !staff(role) {
            return Err(interdit());
        }
        self.exiger_action_eleve(etab, acteur, role, Action::DisciplineObserver, eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let fin = rv::fin_suivi(jour, jours).map_err(refus10)?;
        // Un suivi échu s'arrête de lui-même avant d'en ouvrir un autre.
        sqlx::query(
            "UPDATE ent_dis_eleve_suivi_adulte SET arrete_le = now()
              WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND arrete_le IS NULL AND fin < $4",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(acteur)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_eleve_suivi_adulte
              WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND arrete_le IS NULL",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja > 0 {
            return Err(refus10(Refus::SuiviEleveDejaEnCours));
        }
        let id = Uuid::new_v4();
        let v: EleveSuiviVue = sqlx::query_as(
            "INSERT INTO ent_dis_eleve_suivi_adulte (id, etablissement_id, eleve_id, user_id, debut, fin)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, eleve_id, debut, fin",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(acteur)
        .bind(jour)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "eleve_suivi_adulte",
            id,
            "suivi_ouvert",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Arrête son propre suivi.
    pub async fn discipline_arreter_suivi_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if !staff(role) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_dis_eleve_suivi_adulte SET arrete_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND user_id = $3 AND arrete_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            "eleve_suivi_adulte",
            id,
            "suivi_arrete",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les élèves que l'adulte suit, avec ce qui est arrivé depuis le début du suivi (comptes et date du dernier
    /// fait, sans texte). Un élève qu'il n'observe plus disparaît de la liste.
    pub async fn discipline_eleves_suivis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EleveSuiviVue>, EntDbError> {
        if !staff(role) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let mut v: Vec<EleveSuiviVue> = sqlx::query_as(
            "SELECT id, eleve_id, debut, fin FROM ent_dis_eleve_suivi_adulte
              WHERE etablissement_id = $1 AND user_id = $2 AND arrete_le IS NULL AND fin >= $3 ORDER BY fin",
        )
        .bind(etab)
        .bind(acteur)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for s in v.iter_mut() {
            let (p, dp): (i64, Option<NaiveDate>) = sqlx::query_as(
                "SELECT count(*), max(ent_aujourdhui_etab($1, donnee_le)) FROM ent_dis_punition
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND etat NOT IN ('annulee', 'levee')
                    AND ent_aujourdhui_etab($1, donnee_le) >= $3",
            )
            .bind(etab)
            .bind(s.eleve_id)
            .bind(s.debut)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let (i, di): (i64, Option<NaiveDate>) = sqlx::query_as(
                "SELECT count(DISTINCT n.id), max(ent_aujourdhui_etab($1, n.survenu_le)) FROM ent_dis_implique i
                   JOIN ent_dis_incident n ON n.etablissement_id = i.etablissement_id AND n.id = i.incident_id
                  WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.fin_le IS NULL
                    AND n.etat NOT IN ('classe_sans_suite', 'fusionne') AND ent_aujourdhui_etab($1, n.survenu_le) >= $3",
            )
            .bind(etab)
            .bind(s.eleve_id)
            .bind(s.debut)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            s.punitions = p;
            s.incidents = i;
            s.dernier_fait_le = dp.max(di);
        }
        tx.commit().await.map_err(db)?;
        let mut garde = Vec::new();
        for s in v {
            match self
                .exiger_action_eleve(etab, acteur, role, Action::DisciplineObserver, s.eleve_id)
                .await
            {
                Ok(()) => garde.push(s),
                Err(EntDbError::Forbidden) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(garde)
    }

    // ── Synthèse pour le conseil de classe (DIS-240) ───────────────────────────────────────────────────────

    /// Comptes de la période et sanctions **non effacées** (ni annulées) ; aucun texte, aucun motif. Lue par qui voit
    /// la vie scolaire de l'élève ; la lecture est journalisée.
    pub async fn discipline_synthese_conseil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<SyntheseConseil, EntDbError> {
        if !staff(role)
            || !self
                .dossier_sections_for_actor(etab, acteur, role, eleve_id)
                .await?
                .vs
        {
            return Err(interdit());
        }
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let par_nature: Vec<(String, i64)> = sqlx::query_as(
            "SELECT nature, count(*) FROM ent_dis_punition
              WHERE etablissement_id = $1 AND eleve_id = $2 AND etat NOT IN ('annulee', 'levee') AND purge_le IS NULL
                AND ent_aujourdhui_etab($1, donnee_le) BETWEEN $3 AND $4 GROUP BY nature ORDER BY nature",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let punitions = par_nature
            .into_iter()
            .map(|(code, n)| CompteVue {
                libelle: libelle_nature(&code),
                code,
                n,
            })
            .collect();
        let exclusions_cours: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_exclusion_cours x
               JOIN ent_dis_punition p ON p.etablissement_id = x.etablissement_id AND p.id = x.punition_id
              WHERE x.etablissement_id = $1 AND x.eleve_id = $2 AND p.etat NOT IN ('annulee', 'levee')
                AND p.purge_le IS NULL AND ent_aujourdhui_etab($1, x.exclu_le) BETWEEN $3 AND $4",
        )
        .bind(etab).bind(eleve_id).bind(du).bind(au)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let (retenues_faites, retenues_manquees): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE a.presence IN ('present', 'retard')),
                    count(*) FILTER (WHERE a.presence = 'absent')
               FROM ent_dis_retenue_affectation a
               JOIN ent_dis_punition p ON p.etablissement_id = a.etablissement_id AND p.id = a.punition_id
              WHERE a.etablissement_id = $1 AND p.eleve_id = $2 AND p.etat NOT IN ('annulee', 'levee')
                AND p.purge_le IS NULL AND a.pointe_le IS NOT NULL AND ent_aujourdhui_etab($1, a.pointe_le) BETWEEN $3 AND $4",
        )
        .bind(etab).bind(eleve_id).bind(du).bind(au)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let (observations_positives, observations_negatives): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE sens = 'positive'), count(*) FILTER (WHERE sens = 'negative')
               FROM ent_dis_observation
              WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'active' AND purge_le IS NULL
                AND ent_aujourdhui_etab($1, cree_le) BETWEEN $3 AND $4",
        )
        .bind(etab).bind(eleve_id).bind(du).bind(au)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let sanctions: Vec<SanctionSyntheseVue> = sqlx::query_as(
            "SELECT categorie, coalesce(decision_le, ent_aujourdhui_etab($1, prononcee_le)) AS decision_le, sursis
               FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND eleve_id = $2 AND etat IN ('prononcee', 'notifiee') AND efface_le IS NULL
                AND coalesce(decision_le, ent_aujourdhui_etab($1, prononcee_le)) BETWEEN $3 AND $4
              ORDER BY 2",
        )
        .bind(etab).bind(eleve_id).bind(du).bind(au)
        .fetch_all(&mut *tx).await.map_err(db)?;
        let sanctions = sanctions
            .into_iter()
            .map(|mut s| {
                s.libelle = libelle_categorie(&s.categorie);
                s
            })
            .collect();
        let mesures_en_cours: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_mesure WHERE etablissement_id = $1 AND eleve_id = $2
                AND etat IN ('prevue', 'en_cours') AND debut <= $3",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let suivi_educatif_en_cours: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_dis_suivi WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'ouvert')",
        )
        .bind(etab).bind(eleve_id)
        .fetch_one(&mut *tx).await.map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "eleve",
            eleve_id,
            "synthese_conseil",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SyntheseConseil {
            eleve_id,
            du,
            au,
            punitions,
            exclusions_cours,
            retenues_faites,
            retenues_manquees,
            observations_positives,
            observations_negatives,
            sanctions,
            mesures_en_cours,
            suivi_educatif_en_cours,
        })
    }

    // ── Tableau de bord (DIS-241) ──────────────────────────────────────────────────────────────────────────

    pub async fn discipline_tableau_de_bord_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<TableauDeBord, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplineIncidentsTraiter)
            .await?;
        let alertes = self
            .d10_a(etab, acteur, role, Action::DisciplineAlertesLire)
            .await?;
        let pilotage = self
            .d10_a(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let jp = jour + Duration::days(bornes::ECHEANCE_PROCEDURE_JOURS);
        let js = jour + Duration::days(bornes::ECHEANCE_SUIVI_JOURS);
        let (incidents_du_jour, incidents_a_traiter, incidents_graves_a_traiter): (i64, i64, i64) =
            sqlx::query_as(
                "SELECT count(*) FILTER (WHERE ent_aujourdhui_etab($1, survenu_le) = $2),
                    count(*) FILTER (WHERE etat = 'declare'),
                    count(*) FILTER (WHERE etat = 'declare' AND gravite = 'immediate')
               FROM ent_dis_incident WHERE etablissement_id = $1 AND etat <> 'fusionne'",
            )
            .bind(etab)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let exclusions_cours_du_jour: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_exclusion_cours WHERE etablissement_id = $1
                AND ent_aujourdhui_etab($1, exclu_le) = $2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (retenues_du_jour, eleves_en_retenue_du_jour): (i64, i64) = sqlx::query_as(
            "SELECT count(DISTINCT s.id), count(a.id) FROM ent_dis_retenue_seance s
               LEFT JOIN ent_dis_retenue_affectation a ON a.etablissement_id = s.etablissement_id AND a.seance_id = s.id
                    AND a.etat = 'active'
              WHERE s.etablissement_id = $1 AND s.etat <> 'annulee' AND ent_aujourdhui_etab($1, s.debut) = $2",
        )
        .bind(etab).bind(jour)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let procedures_a_echeance: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_procedure WHERE etablissement_id = $1
                AND etat IN ('engagee', 'information_emise', 'conseil_saisi') AND decision_possible_le <= $2",
        )
        .bind(etab).bind(jp)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let suivis_a_bilan: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_suivi WHERE etablissement_id = $1 AND etat = 'ouvert' AND bilan_prevu_le <= $2",
        )
        .bind(etab).bind(js)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let mesures_a_bilan: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_mesure WHERE etablissement_id = $1 AND etat IN ('prevue', 'en_cours')
                AND echeance_bilan IS NOT NULL AND echeance_bilan <= $2",
        )
        .bind(etab).bind(js)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let alertes_ouvertes = if alertes {
            Some(sqlx::query_scalar(
                "SELECT count(*) FROM ent_dis_alerte WHERE etablissement_id = $1 AND etat <> 'close'",
            )
            .bind(etab)
            .fetch_one(&mut *tx).await.map_err(db)?)
        } else {
            None
        };
        let rappels_faits_etablissement = if pilotage {
            Some(rappels(&mut tx, etab, jour).await?.len() as i64)
        } else {
            None
        };
        tx.commit().await.map_err(db)?;
        Ok(TableauDeBord {
            jour,
            incidents_du_jour,
            incidents_a_traiter,
            incidents_graves_a_traiter,
            exclusions_cours_du_jour,
            retenues_du_jour,
            eleves_en_retenue_du_jour,
            procedures_a_echeance,
            suivis_a_bilan,
            mesures_a_bilan,
            alertes_ouvertes,
            rappels_faits_etablissement,
        })
    }

    // ── Pilotage sans nom (RG-27, DIS-259, DIS-264) ────────────────────────────────────────────────────────

    /// Registre anonymisé des sanctions d'une année scolaire (R421-20 3°) : catégories des faits et sanction, sans
    /// nom ni numéro. Les sanctions effacées y restent (il est sans nom) ; une sanction annulée est marquée.
    pub async fn discipline_registre_sanctions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<i32>,
    ) -> Result<Vec<LigneRegistre>, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let (du, au) = bornes_annee(annee.unwrap_or_else(|| annee_scolaire(jour)))?;
        let v: Vec<LigneRegistre> = sqlx::query_as(
            "SELECT coalesce(s.decision_le, ent_aujourdhui_etab($1, s.prononcee_le)) AS decision_le, s.categorie,
                    s.duree_jours, s.sursis, s.sursis_jours, s.prononcee_par_instance AS instance,
                    (SELECT string_agg(DISTINCT c.libelle, ', ' ORDER BY c.libelle)
                       FROM ent_dis_procedure_incident pi
                       JOIN ent_dis_incident_categorie ic ON ic.etablissement_id = pi.etablissement_id
                            AND ic.incident_id = pi.incident_id
                       JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
                      WHERE pi.etablissement_id = s.etablissement_id AND pi.procedure_id = s.procedure_id) AS faits,
                    EXISTS (SELECT 1 FROM ent_dis_recours r WHERE r.etablissement_id = s.etablissement_id
                               AND r.sanction_id = s.id) AS recours,
                    s.etat = 'annulee' AS annulee
               FROM ent_dis_sanction s
              WHERE s.etablissement_id = $1
                AND coalesce(s.decision_le, ent_aujourdhui_etab($1, s.prononcee_le)) BETWEEN $2 AND $3
              ORDER BY 1, 2",
        )
        .bind(etab).bind(du).bind(au)
        .fetch_all(&mut *tx).await.map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "pilotage",
            etab,
            "registre_sanctions",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter()
            .map(|mut l| {
                l.libelle = libelle_categorie(&l.categorie);
                l
            })
            .collect())
    }

    /// Bilan annuel au conseil d'administration (RG-27), sous secret statistique.
    pub async fn discipline_bilan_ca_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<i32>,
    ) -> Result<BilanCa, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let annee = annee.unwrap_or_else(|| annee_scolaire(jour));
        let (du, au) = bornes_annee(annee)?;
        const DECISION: &str =
            "coalesce(decision_le, ent_aujourdhui_etab($1, prononcee_le)) BETWEEN $2 AND $3";
        let mut sanctions = compte_secret(
            &mut tx,
            &format!(
                "SELECT count(*), count(DISTINCT eleve_id) FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND etat <> 'annulee' AND {DECISION}"
            ),
            etab,
            du,
            au,
        )
        .await?;
        let mut sanctions_par_categorie = cases(&mut tx, &format!(
            "SELECT categorie, count(*), count(DISTINCT eleve_id) FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND etat <> 'annulee' AND {DECISION} GROUP BY categorie ORDER BY categorie"),
            etab, du, au, libelle_categorie).await?;
        // Une catégorie masquée seule se lirait par différence avec le total.
        completer_secret(&mut sanctions_par_categorie, Some(&mut sanctions));
        let conseils_tenus = compte(
            &mut tx,
            "SELECT count(*) FROM ent_dis_seance WHERE etablissement_id = $1 AND etat = 'tenue'
                AND ent_aujourdhui_etab($1, debut) BETWEEN $2 AND $3",
            etab,
            du,
            au,
        )
        .await?;
        let (demandes, accordees, refusees, attente): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE reponse = 'saisine'), count(*) FILTER (WHERE reponse = 'refus_motive'),
                    count(*) FILTER (WHERE reponse IS NULL)
               FROM ent_dis_demande_saisine WHERE etablissement_id = $1
                AND ent_aujourdhui_etab($1, demandee_le) BETWEEN $2 AND $3",
        )
        .bind(etab).bind(du).bind(au)
        .fetch_one(&mut *tx).await.map_err(db)?;
        let punitions = compte_secret(
            &mut tx,
            "SELECT count(*), count(DISTINCT eleve_id) FROM ent_dis_punition
              WHERE etablissement_id = $1 AND etat NOT IN ('annulee', 'levee')
                AND ent_aujourdhui_etab($1, donnee_le) BETWEEN $2 AND $3",
            etab,
            du,
            au,
        )
        .await?;
        let exclusions_cours = compte_secret(&mut tx,
            "SELECT count(*), count(DISTINCT eleve_id) FROM ent_dis_exclusion_cours WHERE etablissement_id = $1
                AND ent_aujourdhui_etab($1, exclu_le) BETWEEN $2 AND $3", etab, du, au).await?;
        let mesures_conservatoires = compte_secret(&mut tx,
            "SELECT count(*), count(DISTINCT eleve_id) FROM ent_dis_mesure_conservatoire WHERE etablissement_id = $1
                AND ent_aujourdhui_etab($1, cree_le) BETWEEN $2 AND $3", etab, du, au).await?;
        journaliser(
            &mut tx,
            etab,
            "pilotage",
            etab,
            "bilan_ca",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(BilanCa {
            annee,
            du,
            au,
            sanctions,
            sanctions_par_categorie,
            conseils_tenus: rv::secret(conseils_tenus),
            demandes_saisine: rv::secret(demandes),
            saisines_accordees: rv::secret(accordees),
            saisines_refusees: rv::secret(refusees),
            saisines_en_attente: rv::secret(attente),
            punitions,
            exclusions_cours,
            mesures_conservatoires,
        })
    }

    /// Indicateurs sans nom d'une période (DIS-264), sous secret statistique ; jamais par professeur.
    pub async fn discipline_indicateurs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Indicateurs, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        const INC: &str = "FROM ent_dis_incident n
               LEFT JOIN ent_dis_implique i ON i.etablissement_id = n.etablissement_id AND i.incident_id = n.id
                    AND i.eleve_id IS NOT NULL
              WHERE n.etablissement_id = $1 AND n.etat NOT IN ('fusionne', 'classe_sans_suite')
                AND ent_aujourdhui_etab($1, n.survenu_le) BETWEEN $2 AND $3";
        let incidents_par_mois = cases(
            &mut tx,
            &format!(
            "SELECT to_char(ent_aujourdhui_etab($1, n.survenu_le), 'YYYY-MM'), count(DISTINCT n.id),
                    count(DISTINCT i.eleve_id) {INC} GROUP BY 1 ORDER BY 1"),
            etab,
            du,
            au,
            sans_libelle,
        )
        .await?;
        let incidents_par_lieu = cases(&mut tx, &format!(
            "SELECT n.lieu_type, count(DISTINCT n.id), count(DISTINCT i.eleve_id) {INC} GROUP BY 1 ORDER BY 1"),
            etab, du, au, libelle_lieu).await?;
        let incidents_par_gravite = cases(&mut tx, &format!(
            "SELECT n.gravite, count(DISTINCT n.id), count(DISTINCT i.eleve_id) {INC} GROUP BY 1 ORDER BY 1"),
            etab, du, au, sans_libelle).await?;
        let punitions_par_nature = cases(
            &mut tx,
            "SELECT nature, count(*), count(DISTINCT eleve_id) FROM ent_dis_punition
              WHERE etablissement_id = $1 AND etat NOT IN ('annulee', 'levee')
                AND ent_aujourdhui_etab($1, donnee_le) BETWEEN $2 AND $3 GROUP BY 1 ORDER BY 1",
            etab,
            du,
            au,
            libelle_nature,
        )
        .await?;
        let exclusions_cours_par_mois = cases(&mut tx,
            "SELECT to_char(ent_aujourdhui_etab($1, exclu_le), 'YYYY-MM'), count(*), count(DISTINCT eleve_id)
               FROM ent_dis_exclusion_cours WHERE etablissement_id = $1
                AND ent_aujourdhui_etab($1, exclu_le) BETWEEN $2 AND $3 GROUP BY 1 ORDER BY 1",
            etab, du, au, sans_libelle).await?;
        let sanctions_par_categorie = cases(
            &mut tx,
            "SELECT categorie, count(*), count(DISTINCT eleve_id) FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND etat <> 'annulee'
                AND coalesce(decision_le, ent_aujourdhui_etab($1, prononcee_le)) BETWEEN $2 AND $3
              GROUP BY 1 ORDER BY 1",
            etab,
            du,
            au,
            libelle_categorie,
        )
        .await?;
        journaliser(
            &mut tx,
            etab,
            "pilotage",
            etab,
            "indicateurs",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(Indicateurs {
            du,
            au,
            incidents_par_mois,
            incidents_par_lieu,
            incidents_par_gravite,
            punitions_par_nature,
            exclusions_cours_par_mois,
            sanctions_par_categorie,
        })
    }

    /// Bilan anonyme des situations de harcèlement d'une année scolaire (DIS-259), sous secret statistique.
    pub async fn discipline_bilan_harcelement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<i32>,
    ) -> Result<BilanHarcelement, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let annee = annee.unwrap_or_else(|| annee_scolaire(jour));
        let (du, au) = bornes_annee(annee)?;
        let (signalements, non_fondes): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE etat = 'non_fonde') FROM ent_dis_signalement
              WHERE etablissement_id = $1 AND ent_aujourdhui_etab($1, recu_le) BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (situations, en_cours, faits_etablis): (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE etat <> 'close'), count(*) FILTER (WHERE faits_etablis_le IS NOT NULL)
               FROM ent_dis_situation WHERE etablissement_id = $1 AND ent_aujourdhui_etab($1, cree_le) BETWEEN $2 AND $3",
        )
        .bind(etab).bind(du).bind(au)
        .fetch_one(&mut *tx).await.map_err(db)?;
        // Les élèves cibles distincts d'une case comptent pour le secret (§21.4).
        const SIT: &str = "FROM ent_dis_situation s
               LEFT JOIN ent_dis_situation_personne p ON p.etablissement_id = s.etablissement_id
                    AND p.situation_id = s.id AND p.role = 'cible'
              WHERE s.etablissement_id = $1 AND ent_aujourdhui_etab($1, s.cree_le) BETWEEN $2 AND $3";
        let mut situations_par_nature = cases(&mut tx, &format!(
            "SELECT s.nature, count(DISTINCT s.id), count(DISTINCT p.eleve_id) {SIT} GROUP BY 1 ORDER BY 1"),
            etab, du, au, libelle_situation).await?;
        let situations_par_issue = cases(&mut tx, &format!(
            "SELECT s.issue, count(DISTINCT s.id), count(DISTINCT p.eleve_id) {SIT} AND s.issue IS NOT NULL
              GROUP BY 1 ORDER BY 1"),
            etab, du, au, libelle_situation).await?;
        let mut situations = rv::secret(situations);
        completer_secret(&mut situations_par_nature, Some(&mut situations));
        let transmissions = compte(
            &mut tx,
            "SELECT count(*) FROM ent_dis_situation_transmission WHERE etablissement_id = $1
                AND transmise_le BETWEEN $2 AND $3",
            etab,
            du,
            au,
        )
        .await?;
        journaliser(
            &mut tx,
            etab,
            "pilotage",
            etab,
            "bilan_harcelement",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(BilanHarcelement {
            annee,
            signalements: rv::secret(signalements),
            signalements_non_fondes: rv::secret(non_fondes),
            situations,
            situations_par_nature,
            situations_par_issue,
            situations_en_cours: rv::secret(en_cours),
            faits_etablis: rv::secret(faits_etablis),
            transmissions: rv::secret(transmissions),
        })
    }

    // ── Signalements externes (DIS-286, RG-17) ─────────────────────────────────────────────────────────────

    /// Trace un signalement fait hors de ScolIA (référence et date, sans texte). La direction seule ; ScolIA n'envoie
    /// rien.
    pub async fn discipline_tracer_signalement_externe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: TracerSignalementExterne,
    ) -> Result<SignalementExterneVue, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        exiger_profil_direction(role)?;
        let reference = match cmd.reference.as_deref() {
            Some(r) if !r.trim().is_empty() => Some(rv::reference(r).map_err(refus10)?),
            _ => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        rv::date_signalement(cmd.signale_le, jour).map_err(refus10)?;
        match (cmd.objet, cmd.objet_id) {
            (ObjetSignalementExterne::Aucun, None) => {}
            (ObjetSignalementExterne::Aucun, Some(_)) | (_, None) => {
                return Err(invalide(
                    "un signalement vise un incident ou une situation, ou rien",
                ));
            }
            (o, Some(id)) => {
                let table = if o == ObjetSignalementExterne::Incident {
                    "ent_dis_incident"
                } else {
                    "ent_dis_situation"
                };
                let ok: Option<i32> = sqlx::query_scalar(&format!(
                    "SELECT 1 FROM {table} WHERE etablissement_id = $1 AND id = $2"
                ))
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                ok.ok_or_else(introuvable)?;
            }
        }
        let id = Uuid::new_v4();
        let v: SignalementExterneVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_signalement_externe (id, etablissement_id, destinataire, objet_type, objet_id,
                                                      signale_le, reference, par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {COLONNES_SIGNALEMENT}"
        ))
        .bind(id)
        .bind(etab)
        .bind(cmd.destinataire.code())
        .bind(cmd.objet.code())
        .bind(cmd.objet_id)
        .bind(cmd.signale_le)
        .bind(&reference)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "signalement_externe",
            id,
            "trace",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.destinataire.code()),
        )
        .await?;
        publier(&mut tx, etab, ev::SIGNALEMENT_EXTERNE, id, None,
                json!({ "signalement_id": id, "destinataire": cmd.destinataire.code(), "objet": cmd.objet.code(),
                        "objet_id": cmd.objet_id, "signale_le": cmd.signale_le }), acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn discipline_signalements_externes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        objet_id: Option<Uuid>,
    ) -> Result<Vec<SignalementExterneVue>, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(&format!(
            "SELECT {COLONNES_SIGNALEMENT} FROM ent_dis_signalement_externe
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR objet_id = $2) ORDER BY signale_le DESC, cree_le DESC"
        ))
        .bind(etab)
        .bind(objet_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Rappel « Faits établissement » (RG-17) : incidents graves des trente derniers jours sans trace de signalement
    /// à l'autorité académique, avec les éléments à reporter (date, lieu, catégories), sans nom.
    pub async fn discipline_rappels_faits_etablissement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RappelFaitsEtablissement>, EntDbError> {
        self.d10_exiger(etab, acteur, role, Action::DisciplinePilotageLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let v = rappels(&mut tx, etab, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

async fn rappels(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<RappelFaitsEtablissement>, EntDbError> {
    sqlx::query_as(
        "SELECT n.id AS incident_id, n.numero, n.survenu_le, n.lieu_type,
                (SELECT string_agg(c.libelle, ', ' ORDER BY c.libelle) FROM ent_dis_incident_categorie ic
                   JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
                  WHERE ic.etablissement_id = n.etablissement_id AND ic.incident_id = n.id) AS categories
           FROM ent_dis_incident n
          WHERE n.etablissement_id = $1 AND n.gravite = 'immediate' AND n.etat NOT IN ('classe_sans_suite', 'fusionne')
            AND ent_aujourdhui_etab($1, n.survenu_le) BETWEEN $2 AND $3
            AND NOT EXISTS (SELECT 1 FROM ent_dis_signalement_externe e WHERE e.etablissement_id = n.etablissement_id
                               AND e.objet_type = 'incident' AND e.objet_id = n.id
                               AND e.destinataire = 'faits_etablissement')
          ORDER BY n.survenu_le",
    )
    .bind(etab)
    .bind(jour - Duration::days(bornes::RAPPEL_JOURS))
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(n: Option<i64>) -> Case {
        Case {
            cle: String::new(),
            libelle: String::new(),
            n,
        }
    }

    /// Contre-revue D10 (M4) : une case masquée seule ne se retrouve pas par différence.
    #[test]
    fn secret_secondaire() {
        // Une case masquée seule : la plus petite affichée l'est aussi.
        let mut v = vec![c(None), c(Some(7)), c(Some(12))];
        let mut total = Some(22);
        completer_secret(&mut v, Some(&mut total));
        assert_eq!(
            v.iter().map(|x| x.n).collect::<Vec<_>>(),
            vec![None, None, Some(12)]
        );
        assert_eq!(total, Some(22));
        // Seule case de la série, masquée : le total tombe.
        let mut v = vec![c(None)];
        let mut total = Some(6);
        completer_secret(&mut v, Some(&mut total));
        assert_eq!(total, None);
        // Deux cases masquées, ou aucune : rien ne change.
        let mut v = vec![c(None), c(None), c(Some(9))];
        completer_secret(&mut v, None);
        assert_eq!(v[2].n, Some(9));
        let mut v = vec![c(Some(5)), c(Some(9))];
        completer_secret(&mut v, None);
        assert_eq!(v[0].n, Some(5));
    }
}
