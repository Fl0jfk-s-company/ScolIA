//! Socle 34 santé, lot S2a : mouvements de l'infirmerie et registre des mouvements et urgences (N-1)
//! (`34_SANTE.md` §10.1, §14.2, §22, §30.1, §30.2, §30.6 ; SAN-120 à 129, 134 à 136, 301, 302, 318 ; R-S9, R-S35,
//! R-S43, R-S50 ; CS-14, CS-17, CS-18, CS-63, CS-65). Migration 6410.
//!
//! Principes :
//! - **N-1 seulement** : en N-0 aucune ligne de santé n'existe (R-S35) ; envoyer, enregistrer une arrivée ou des
//!   premiers secours est refusé, avec la consigne du statut neutre de la vie scolaire.
//! - **Aucun motif, aucun soin, aucun texte libre** : le registre N-1 dit qui, quand, d'où, comment c'est fini, quelles
//!   mesures de premiers secours (codes). Le contenu de soins attend le cabinet hébergé HDS (N-2, lot S5).
//! - **Infirmerie fermée** (CS-14, CS-63) : fermeture déclarée en cours, ou aucun soignant en fonction au cercle. Alors
//!   on n'envoie plus d'élève (consigne d'urgence) ; la vie scolaire saisit des **premiers secours** par codes, que
//!   l'infirmière valide ensuite.
//! - **Faits jamais réécrits** (R-S9) : chaque étape se pose une fois ; une erreur se corrige par une entrée liée
//!   (heure d'arrivée, heure d'issue, annulation), lue par le registre ; défense en base par déclencheurs.
//! - **Appel** (socle 12) : l'arrivée publie une situation « à l'infirmerie » sur la journée (l'appel ne note pas
//!   l'élève absent, la famille n'est pas prévenue, CS-65) ; l'issue la termine. Un **mouvement confidentiel**
//!   (R-S50) publie une situation neutre « autre activité », sans lieu, et n'apparaît dans aucune vue de la vie
//!   scolaire ni de l'envoyeur au-delà de « pris en charge ».
//! - **Traces** : chaque lecture (file, registre, export, vue de la vie scolaire, suivi des envois) est tracée dans le
//!   journal des accès santé **avant** d'être servie (fail-closed, R-S8).
//! - La remise à la famille, à l'internat ou le transport par la famille (issues `domicile`, `transport_famille`,
//!   `internat`) passent par l'écran de remise du lot S2b ; ils sont refusés ici.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Portee, Role};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ntf::catalogue::PASSAGE_INFIRMERIE;
use crate::ntf::contrat::ValeurParam;
use crate::ntf::service::{aviser, DemandeAvis};
use crate::ref_commun::db;
use crate::sante_s2b::{evenement, types};
use crate::sante_s1::{infirmier_du_cercle, introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod bornes {
    /// Saisie différée (SAN-301) : une heure déclarée remonte au plus 48 heures.
    pub const A_POSTERIORI_MAX_H: i64 = 48;
    /// Tolérance d'horloge pour une heure déclarée « dans le futur ».
    pub const AVANCE_MAX_MIN: i64 = 5;
    /// Au-delà, une arrivée est affichée comme saisie a posteriori.
    pub const A_POSTERIORI_SEUIL_MIN: i64 = 15;
    /// Repos à l'infirmerie (SAN-124), en minutes.
    pub const REPOS_MIN: i64 = 5;
    pub const REPOS_MAX: i64 = 120;
    /// Une correction d'heure remonte au plus 30 jours.
    pub const CORRECTION_MAX_JOURS: i64 = 30;
    /// Période d'un registre ou d'un export.
    pub const REGISTRE_MAX_JOURS: i64 = 366;
    pub const REGISTRE_MAX_LIGNES: i64 = 5000;
    /// Une fermeture déclarée dure au plus un an ; elle commence au plus une heure en arrière.
    pub const FERMETURE_MAX_JOURS: i64 = 366;
    /// Premiers secours à valider : fenêtre affichée à l'infirmière.
    pub const A_VALIDER_JOURS: i64 = 30;
}

/// Contexte d'un mouvement (SAN-301).
pub const CONTEXTES: [&str; 3] = ["journee", "nuit_internat", "sortie"];
/// Motifs d'une fermeture de l'infirmerie (aussi en base).
pub const MOTIFS_FERMETURE: [&str; 5] = ["absence", "poste_vacant", "formation", "sortie_scolaire", "autre"];
/// Mesures de premiers secours (codes, aussi en base) : aucun texte libre.
pub const MESURES: [&str; 10] = ["repos_allonge", "froid", "pansement", "lavage_plaie", "surveillance", "position_laterale",
    "sucre", "appel_15", "appel_famille", "appel_infirmiere"];
/// Issues admises par ce lot (S2a).
pub const ISSUES_S2A: [&str; 4] = ["retour_classe", "secours", "parti_sans_autorisation", "non_arrive"];
/// Issues qui passent par la remise contrôlée (lot S2b).
pub const ISSUES_REMISE: [&str; 3] = ["domicile", "transport_famille", "internat"];
/// Numéros d'appel des secours.
pub const NUMEROS_SECOURS: [&str; 4] = ["15", "18", "112", "114"];
/// Champs corrigeables par une entrée liée (R-S9).
pub const CHAMPS_CORRECTION: [&str; 3] = ["arrivee_le", "issue_le", "annulation"];

/// Consigne affichée quand l'infirmerie est fermée (CS-14).
pub const CONSIGNE_FERMEE: &str = "Infirmerie fermée. Urgence vitale : appeler le 15 ou le 112, puis la vie scolaire. \
    Malaise léger ou petite blessure : la vie scolaire prend en charge et saisit les premiers secours.";
const REFUS_N0: &str = "Module santé en N-0 : aucun mouvement de santé n'est enregistré. La vie scolaire pose le statut \
    neutre « sortie autorisée ».";

/// Fuseau de l'établissement (`$1`), Europe/Paris par défaut.
pub(crate) const FUSEAU: &str = "COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1), \
    'Europe/Paris')";

/// Règles pures (testées sans base).
pub mod regles {
    use super::bornes;
    use chrono::{DateTime, Duration, Utc};

    /// Heure déclarée d'une arrivée ou d'une issue : par défaut maintenant ; jamais dans le futur (tolérance d'horloge),
    /// jamais au-delà de 48 heures en arrière, jamais avant l'étape précédente.
    pub fn heure_declaree(maintenant: DateTime<Utc>, declaree: Option<DateTime<Utc>>, plancher: Option<DateTime<Utc>>)
        -> Result<DateTime<Utc>, &'static str> {
        let h = declaree.unwrap_or(maintenant);
        if h > maintenant + Duration::minutes(bornes::AVANCE_MAX_MIN) {
            return Err("Heure dans le futur.");
        }
        if h < maintenant - Duration::hours(bornes::A_POSTERIORI_MAX_H) {
            return Err("Saisie différée au-delà de 48 heures : enregistrez puis corrigez par une entrée liée.");
        }
        if let Some(p) = plancher {
            if h < p - Duration::minutes(bornes::AVANCE_MAX_MIN) {
                return Err("Heure antérieure à l'étape précédente du mouvement.");
            }
        }
        Ok(h)
    }

    /// Mesures de premiers secours : au moins une, toutes du catalogue, sans doublon.
    pub fn mesures(codes: &[String]) -> Result<Vec<&'static str>, &'static str> {
        let mut out: Vec<&'static str> = Vec::new();
        for c in codes {
            let Some(m) = super::MESURES.iter().copied().find(|m| *m == c.as_str()) else {
                return Err("Mesure de premiers secours inconnue (codes seulement, aucun texte libre).");
            };
            if !out.contains(&m) {
                out.push(m);
            }
        }
        if out.is_empty() {
            return Err("Indiquez au moins une mesure de premiers secours.");
        }
        out.sort_unstable();
        Ok(out)
    }

    /// Champ CSV (séparateur « ; ») : guillemets doublés, et neutralisation des formules de tableur.
    pub fn champ_csv(v: &str) -> String {
        let v = v.replace(['\r', '\n'], " ");
        let v = if v.starts_with(['=', '+', '-', '@', '\t', '\u{FF1D}']) { format!("'{v}") } else { v };
        if v.contains([';', '"']) {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v
        }
    }
}

// ── Vues et saisies ─────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct FermetureVue {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin_prevue: Option<DateTime<Utc>>,
    pub motif: String,
    pub declaree_le: DateTime<Utc>,
    pub rouverte_le: Option<DateTime<Utc>>,
}

/// Ce que l'établissement dit de son infirmerie (SAN-105).
/// SAN-110 : les issues qui préviennent la famille (S-181).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, sqlx::FromRow)]
pub struct InfoFamille {
    pub rentre: bool,
    pub secours: bool,
    pub retour_classe: bool,
}

impl Default for InfoFamille {
    fn default() -> Self {
        Self { rentre: true, secours: true, retour_classe: false }
    }
}

impl InfoFamille {
    /// Cette issue prévient-elle la famille ? Parti sans autorisation et jamais arrivé relèvent de la vie scolaire.
    pub fn previent(&self, issue: &str) -> bool {
        match issue {
            "secours" => self.secours,
            "retour_classe" => self.retour_classe,
            _ => self.rentre && ISSUES_REMISE.contains(&issue),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, sqlx::FromRow)]
pub struct DeclarationInfirmerie {
    #[serde(default)]
    pub lieu: Option<String>,
    #[serde(default)]
    pub horaires: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub astreinte: Option<String>,
}

/// État de l'infirmerie (aucune donnée de santé) : ouverte ou fermée, et pourquoi.
#[derive(Debug, Clone, Serialize)]
pub struct EtatInfirmerie {
    pub ouverte: bool,
    /// `fermeture` (déclarée) ou `sans_soignant` (aucun infirmier ni remplaçant en fonction au cercle).
    pub cause: Option<&'static str>,
    pub fermeture: Option<FermetureVue>,
    pub fermetures_a_venir: Vec<FermetureVue>,
    pub consigne: Option<&'static str>,
}

/// Un mouvement tel que l'infirmerie le lit (heures corrigées appliquées). Aucun motif, aucun soin.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct MouvementVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub origine: String,
    pub urgent: bool,
    pub envoye_le: Option<DateTime<Utc>>,
    pub arrivee_le: Option<DateTime<Utc>>,
    pub arrivee_saisie_le: Option<DateTime<Utc>>,
    pub a_posteriori: bool,
    pub contexte: String,
    pub confidentiel: bool,
    pub repos_jusqua: Option<DateTime<Utc>>,
    pub issue: Option<String>,
    pub issue_le: Option<DateTime<Utc>>,
    pub secours_numero: Option<String>,
    pub secours_appel_le: Option<DateTime<Utc>>,
    pub secours_arrivee_le: Option<DateTime<Utc>>,
    pub mesures: Vec<String>,
    pub a_valider: bool,
    pub annule: bool,
    pub corrections: i64,
}

/// File de l'infirmerie (SAN-302) : envoyés en route, présents, premiers secours à valider.
#[derive(Debug, Clone, Serialize)]
pub struct FileInfirmerie {
    pub infirmerie: EtatInfirmerie,
    pub en_route: Vec<MouvementVue>,
    pub presents: Vec<MouvementVue>,
    pub a_valider: Vec<MouvementVue>,
}

/// « Qui est à l'infirmerie » vu de la vie scolaire (SAN-128) : ni motif, ni soin, ni mouvement confidentiel.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EleveSignale {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub depuis: DateTime<Utc>,
    pub en_repos: bool,
    pub urgent: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VueVieScolaire {
    pub infirmerie: EtatInfirmerie,
    pub presents: Vec<EleveSignale>,
    /// Envoyés, pas encore arrivés : depuis l'envoi.
    pub en_route: Vec<EleveSignale>,
    /// Partis sans autorisation aujourd'hui (CS-18) : à rechercher, sans lieu (aussi pour un mouvement confidentiel).
    pub a_rechercher: Vec<EleveSignale>,
}

/// Suivi de ses propres envois (billet de retour, SAN-123) : jamais de motif ; un mouvement confidentiel ou une issue
/// autre que le retour en classe se lit « pris en charge ».
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EnvoiSuivi {
    pub mouvement_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub envoye_le: DateTime<Utc>,
    pub statut: String,
    pub retour_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportRegistre {
    pub nom_fichier: String,
    pub contenu: String,
    pub empreinte_sha256: String,
    pub lignes: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fermer {
    pub debut: Option<DateTime<Utc>>,
    pub fin_prevue: Option<DateTime<Utc>>,
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Envoyer {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub urgent: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Arrivee {
    pub eleve_id: Uuid,
    /// Heure déclarée (saisie différée, SAN-301) ; maintenant par défaut.
    pub arrivee_le: Option<DateTime<Utc>>,
    pub contexte: Option<String>,
    /// R-S50 : aucun lieu publié, aucune vue de la vie scolaire.
    #[serde(default)]
    pub confidentiel: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Issue {
    pub issue: String,
    pub issue_le: Option<DateTime<Utc>>,
    pub secours_numero: Option<String>,
    pub secours_appel_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PremiersSecours {
    pub eleve_id: Uuid,
    pub survenu_le: Option<DateTime<Utc>>,
    pub contexte: Option<String>,
    pub mesures: Vec<String>,
    /// `retour_classe` par défaut ; `secours` avec le numéro appelé ; `parti_sans_autorisation`.
    pub issue: Option<String>,
    pub secours_numero: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Correction {
    pub champ: String,
    pub valeur: Option<DateTime<Utc>>,
    pub motif: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltreRegistre {
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub eleve_id: Option<Uuid>,
}

// ── Lectures internes ───────────────────────────────────────────────────────────────────────────────────────

/// Colonnes d'un mouvement (alias `m`, élève `e`), heures corrigées appliquées (R-S9).
fn colonnes_mouvement() -> String {
    let corrige = |champ: &str, col: &str| {
        format!(
            "COALESCE((SELECT c.valeur FROM ent_san_mouvement_correction c
                        WHERE c.etablissement_id = m.etablissement_id AND c.mouvement_id = m.id AND c.champ = '{champ}'
                        ORDER BY c.le DESC, c.id DESC LIMIT 1), m.{col})"
        )
    };
    format!(
        "m.id, m.eleve_id, btrim(e.nom || ' ' || e.prenom) AS eleve_nom, e.classe, m.origine, m.urgent, m.envoye_le,
         {arr} AS arrivee_le, m.arrivee_saisie_le,
         COALESCE(m.arrivee_saisie_le - m.arrivee_le > make_interval(mins => {seuil}), false) AS a_posteriori,
         m.contexte, m.confidentiel, m.repos_jusqua, m.issue, {iss} AS issue_le, m.secours_numero, m.secours_appel_le,
         m.secours_arrivee_le,
         ARRAY(SELECT x.code FROM ent_san_mouvement_mesure x
                WHERE x.etablissement_id = m.etablissement_id AND x.mouvement_id = m.id ORDER BY x.code) AS mesures,
         (m.origine = 'premiers_secours' AND m.valide_le IS NULL AND m.annule_le IS NULL) AS a_valider,
         m.annule_le IS NOT NULL AS annule,
         (SELECT count(*) FROM ent_san_mouvement_correction c
           WHERE c.etablissement_id = m.etablissement_id AND c.mouvement_id = m.id) AS corrections",
        arr = corrige("arrivee_le", "arrivee_le"),
        iss = corrige("issue_le", "issue_le"),
        seuil = bornes::A_POSTERIORI_SEUIL_MIN,
    )
}

pub(crate) async fn maintenant(conn: &mut PgConnection) -> Result<DateTime<Utc>, EntDbError> {
    sqlx::query_scalar("SELECT now()").fetch_one(conn).await.map_err(db)
}

/// N-1 actif (attestation favorable en vigueur) : sinon refus avec la consigne du statut neutre (R-S35).
pub(crate) async fn exiger_n1(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    let actif: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_san_niveau n
                          JOIN ent_san_attestation a ON a.etablissement_id = n.etablissement_id AND a.id = n.attestation_id
                         WHERE n.etablissement_id = $1 AND n.niveau IN ('n1', 'n2')
                           AND a.avis = 'favorable' AND a.revoquee_le IS NULL)",
    )
    .bind(etab)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if actif {
        Ok(())
    } else {
        Err(refus(RefusMetier::Conflit, REFUS_N0))
    }
}

/// Lecteur du registre : infirmier, remplaçante ou médecin en fonction au cercle.
async fn soignant_lecteur(conn: &mut PgConnection, etab: Uuid, user: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_san_cercle_membre c
                         WHERE c.etablissement_id = $1 AND c.user_id = $2 AND c.retire_le IS NULL
                           AND c.fonction IN ('infirmier', 'remplacant', 'medecin')
                           AND c.du <= ent_aujourdhui_etab($1) AND (c.au IS NULL OR c.au >= ent_aujourdhui_etab($1)))",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn eleve_existe(conn: &mut PgConnection, etab: Uuid, eleve_id: Uuid) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)")
        .bind(etab)
        .bind(eleve_id)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

async fn etat_infirmerie(conn: &mut PgConnection, etab: Uuid) -> Result<EtatInfirmerie, EntDbError> {
    let fermeture: Option<FermetureVue> = sqlx::query_as(
        "SELECT id, debut, fin_prevue, motif, declaree_le, rouverte_le FROM ent_san_fermeture
          WHERE etablissement_id = $1 AND rouverte_le IS NULL AND debut <= now()
            AND (fin_prevue IS NULL OR fin_prevue > now())
          ORDER BY debut DESC, id LIMIT 1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let fermetures_a_venir: Vec<FermetureVue> = sqlx::query_as(
        "SELECT id, debut, fin_prevue, motif, declaree_le, rouverte_le FROM ent_san_fermeture
          WHERE etablissement_id = $1 AND rouverte_le IS NULL AND debut > now()
          ORDER BY debut, id LIMIT 20",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // CS-63 : sans infirmier ni remplaçante en fonction (et toujours membre de l'établissement), l'infirmerie est fermée.
    let soignant: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_san_cercle_membre c
                         WHERE c.etablissement_id = $1 AND c.retire_le IS NULL AND c.fonction IN ('infirmier', 'remplacant')
                           AND c.du <= ent_aujourdhui_etab($1) AND (c.au IS NULL OR c.au >= ent_aujourdhui_etab($1))
                           AND EXISTS (SELECT 1 FROM ent_membership mb
                                        WHERE mb.etablissement_id = c.etablissement_id AND mb.user_id = c.user_id))",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let cause = if fermeture.is_some() {
        Some("fermeture")
    } else if !soignant {
        Some("sans_soignant")
    } else {
        None
    };
    Ok(EtatInfirmerie {
        ouverte: cause.is_none(),
        cause,
        fermeture,
        fermetures_a_venir,
        consigne: cause.map(|_| CONSIGNE_FERMEE),
    })
}

pub(crate) async fn mouvement(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<MouvementVue, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {} FROM ent_san_mouvement m JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
          WHERE m.etablissement_id = $1 AND m.id = $2",
        colonnes_mouvement()
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// État brut d'un mouvement, verrouillé pour une écriture.
#[derive(sqlx::FromRow)]
pub(crate) struct Brut {
    pub(crate) eleve_id: Uuid,
    pub(crate) origine: String,
    pub(crate) envoye_le: Option<DateTime<Utc>>,
    pub(crate) arrivee_le: Option<DateTime<Utc>>,
    pub(crate) issue: Option<String>,
    pub(crate) issue_le: Option<DateTime<Utc>>,
    pub(crate) secours_appel_le: Option<DateTime<Utc>>,
    pub(crate) secours_arrivee_le: Option<DateTime<Utc>>,
    pub(crate) situation_id: Option<Uuid>,
    pub(crate) valide_le: Option<DateTime<Utc>>,
    pub(crate) annule_le: Option<DateTime<Utc>>,
}

pub(crate) async fn brut(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Brut, EntDbError> {
    sqlx::query_as(
        "SELECT eleve_id, origine, envoye_le, arrivee_le, issue, issue_le, secours_appel_le, secours_arrivee_le,
                situation_id, valide_le, annule_le
           FROM ent_san_mouvement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Heure effective (corrections appliquées) d'un champ d'heure.
pub(crate) async fn heure_effective(conn: &mut PgConnection, etab: Uuid, id: Uuid, champ: &str, origine: Option<DateTime<Utc>>)
    -> Result<Option<DateTime<Utc>>, EntDbError> {
    let c: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT valeur FROM ent_san_mouvement_correction
          WHERE etablissement_id = $1 AND mouvement_id = $2 AND champ = $3 ORDER BY le DESC, id DESC LIMIT 1",
    )
    .bind(etab)
    .bind(id)
    .bind(champ)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .flatten();
    Ok(c.or(origine))
}

/// Contre-revue S2a (constat 2) : un envoi d'un jour passé où l'élève n'est jamais arrivé est clos « jamais arrivé »
/// par le système (sans auteur, à l'heure de l'envoi). Sans cela, un envoi oublié bloquerait l'élève, y compris les
/// premiers secours quand l'infirmerie est fermée. Un mouvement **arrivé** n'est jamais clos d'office.
async fn perimer_envois(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query(&format!(
        "UPDATE ent_san_mouvement m SET issue = 'non_arrive', issue_le = m.envoye_le, issue_saisie_le = now()
          WHERE m.etablissement_id = $1 AND m.origine = 'envoye' AND m.arrivee_le IS NULL AND m.issue IS NULL
            AND m.annule_le IS NULL AND (m.envoye_le AT TIME ZONE {FUSEAU})::date < ent_aujourdhui_etab($1)"
    ))
    .bind(etab)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Publie à l'appel la situation de l'élève (socle 12) : « à l'infirmerie », ou neutre (« autre activité ») pour un
/// mouvement confidentiel (R-S50). Seulement le jour même. Les premiers secours n'en publient pas : ils sont clos à la
/// saisie. Pour un mouvement confidentiel, la situation ne porte ni lien vers le mouvement ni auteur (contre-revue S2a,
/// constat 5) : un lecteur de l'appel ne peut pas la relier à l'infirmerie.
async fn publier_situation(conn: &mut PgConnection, etab: Uuid, eleve_id: Uuid, mouvement_id: Uuid, lieu: &str,
                           debut: DateTime<Utc>, acteur: Uuid) -> Result<Option<(Uuid, NaiveDate)>, EntDbError> {
    let id = Uuid::new_v4();
    let jour: Option<NaiveDate> = sqlx::query_scalar(&format!(
        "INSERT INTO ent_asd_situation (id, etablissement_id, eleve_id, nature, debut_jour, debut_heure, fin_jour,
                                        fin_heure, source, origine_ref_type, origine_ref_id, lieu_code, canal, cree_par)
         SELECT $2, $1, $3, 'localisation', l.t::date, l.t::time, l.t::date, NULL, 'socle',
                CASE WHEN $5 = 'autre_activite' THEN NULL ELSE 'ent_san_mouvement' END,
                CASE WHEN $5 = 'autre_activite' THEN NULL ELSE $4 END,
                $5, 'systeme', CASE WHEN $5 = 'autre_activite' THEN NULL ELSE $6 END
           FROM (SELECT $7::timestamptz AT TIME ZONE {FUSEAU} AS t) l
          WHERE l.t::date = ent_aujourdhui_etab($1)
         ON CONFLICT DO NOTHING
         RETURNING debut_jour"
    ))
    .bind(etab)
    .bind(id)
    .bind(eleve_id)
    .bind(mouvement_id)
    .bind(lieu)
    .bind(acteur)
    .bind(debut)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(jour) = jour else { return Ok(None) };
    sqlx::query("UPDATE ent_san_mouvement SET situation_id = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(mouvement_id)
        .bind(id)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(Some((id, jour)))
}

/// Termine (ou annule) la situation publiée à l'appel. Retourne le jour à rafraîchir.
pub(crate) async fn terminer_situation(conn: &mut PgConnection, etab: Uuid, situation_id: Uuid, fin: Option<DateTime<Utc>>)
    -> Result<Option<NaiveDate>, EntDbError> {
    let sql = match fin {
        Some(_) => format!(
            "UPDATE ent_asd_situation s
                SET fin_jour = GREATEST(l.t::date, s.debut_jour),
                    fin_heure = CASE WHEN l.t::date <= s.debut_jour AND s.debut_heure IS NOT NULL
                                          AND l.t::time <= s.debut_heure
                                     THEN s.debut_heure + interval '1 minute' ELSE l.t::time END,
                    modifie_le = now()
               FROM (SELECT $3::timestamptz AT TIME ZONE {FUSEAU} AS t) l
              WHERE s.etablissement_id = $1 AND s.id = $2 AND s.etat = 'active'
          RETURNING s.debut_jour"
        ),
        None => "UPDATE ent_asd_situation s SET etat = 'annulee', modifie_le = now()
                  WHERE s.etablissement_id = $1 AND s.id = $2 AND s.etat = 'active' AND $3::timestamptz IS NULL
              RETURNING s.debut_jour"
            .to_string(),
    };
    sqlx::query_scalar(&sql)
        .bind(etab)
        .bind(situation_id)
        .bind(fin)
        .fetch_optional(conn)
        .await
        .map_err(db)
}

async fn info_famille(conn: &mut PgConnection, etab: Uuid) -> Result<InfoFamille, EntDbError> {
    Ok(sqlx::query_as("SELECT rentre, secours, retour_classe FROM ent_san_info_famille WHERE etablissement_id = $1")
        .bind(etab)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .unwrap_or_default())
}

fn issue_s2a(issue: &str) -> Result<&'static str, EntDbError> {
    if ISSUES_REMISE.contains(&issue) {
        return Err(refus(
            RefusMetier::Conflit,
            "La remise à la famille, à l'internat ou le transport par la famille passent par l'écran de remise.",
        ));
    }
    ISSUES_S2A.iter().copied().find(|i| *i == issue).ok_or_else(|| refus(RefusMetier::Invalide, "Issue inconnue."))
}

fn contexte(c: Option<&str>) -> Result<&'static str, EntDbError> {
    let c = c.unwrap_or("journee");
    CONTEXTES.iter().copied().find(|x| *x == c).ok_or_else(|| refus(RefusMetier::Invalide, "Contexte inconnu."))
}

fn numero(n: Option<&str>) -> Result<&'static str, EntDbError> {
    n.and_then(|n| NUMEROS_SECOURS.iter().copied().find(|x| *x == n))
        .ok_or_else(|| refus(RefusMetier::Invalide, "Numéro des secours requis : 15, 18, 112 ou 114."))
}

impl PgEnt {
    /// Infirmier ou remplaçante du cercle portant `sante.registre.saisir` (référent PAI exclu : en mode sans
    /// infirmière, il n'existe pas de mouvement d'infirmerie, R-S43).
    pub(crate) async fn s2_soignant(&self, conn: &mut PgConnection, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        self.s1_exiger(conn, etab, acteur, role, Action::SanteRegistreSaisir).await?;
        if infirmier_du_cercle(conn, etab, acteur).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// L'acteur porte-t-il au moins une de ces actions (toute portée) ?
    async fn s2_a_une_action(&self, conn: &mut PgConnection, etab: Uuid, acteur: Uuid, role: &str, actions: &[Action])
        -> Result<bool, EntDbError> {
        Ok(self
            .droits_effectifs_conn(conn, etab, acteur, role)
            .await?
            .iter()
            .any(|d| actions.iter().any(|a| crate::droits_ctx::accorde(d.action, *a))))
    }

    pub(crate) async fn s2_rafraichir(&self, etab: Uuid, eleve_id: Uuid, jour: Option<NaiveDate>) -> Result<(), EntDbError> {
        match jour {
            Some(j) => self.rafraichir_appels_ouverts_eleve(etab, eleve_id, j).await,
            None => Ok(()),
        }
    }

    // ── Déclaration de l'infirmerie (SAN-105) ────────────────────────────────────────────────────────────

    /// Lieu, horaires et téléphone pour tous ; l'astreinte est réservée au personnel. Aucune donnée de santé.
    pub async fn sante_infirmerie_declaration_for_actor(&self, etab: Uuid, role: &str)
        -> Result<DeclarationInfirmerie, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut d: DeclarationInfirmerie = sqlx::query_as(
            "SELECT lieu, horaires, telephone, astreinte FROM ent_san_declaration WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .unwrap_or_default();
        tx.commit().await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            d.astreinte = None;
        }
        Ok(d)
    }

    /// SAN-110 : réglage des avis aux familles par issue ; infirmière du cercle ou direction.
    pub async fn sante_info_famille_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, nouveau: Option<InfoFamille>)
        -> Result<InfoFamille, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !self.a_action_etablissement_conn(&mut tx, etab, acteur, role, Action::SanteCercleGerer).await? {
            self.s2_soignant(&mut tx, etab, acteur, role).await?;
        }
        if let Some(n) = nouveau {
            sqlx::query(
                "INSERT INTO ent_san_info_famille (etablissement_id, rentre, secours, retour_classe, maj_par)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (etablissement_id) DO UPDATE SET rentre = $2, secours = $3, retour_classe = $4,
                     maj_par = $5, maj_le = now()",
            )
            .bind(etab)
            .bind(n.rentre)
            .bind(n.secours)
            .bind(n.retour_classe)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = info_famille(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Avis neutre à la famille après une issue, selon le réglage ; jamais pour un passage confidentiel (R-S12). Une fois
    /// par mouvement (même clé que l'avis envoyé à la main). L'issue est déjà enregistrée : un refus est journalisé, sans
    /// la faire passer pour un échec.
    pub(crate) async fn s2_informer_issue(&self, etab: Uuid, mouvement_id: Uuid, issue: &str) {
        if let Err(err) = self.s2_informer_issue_tx(etab, mouvement_id, issue).await {
            tracing::warn!(?err, "santé S2 : avis à la famille après l'issue");
        }
    }

    async fn s2_informer_issue_tx(&self, etab: Uuid, mouvement_id: Uuid, issue: &str) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !info_famille(&mut tx, etab).await?.previent(issue) {
            return Ok(());
        }
        let m: Option<(Uuid, NaiveDate)> = sqlx::query_as(&format!(
            "SELECT eleve_id, (coalesce(arrivee_le, envoye_le) AT TIME ZONE {FUSEAU})::date FROM ent_san_mouvement
              WHERE etablissement_id = $1 AND id = $2 AND NOT confidentiel AND annule_le IS NULL"
        ))
        .bind(etab)
        .bind(mouvement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve, jour)) = m else { return Ok(()) };
        let maintenant = maintenant(&mut tx).await?;
        aviser(
            &mut tx,
            DemandeAvis {
                etablissement_id: etab,
                nature: &PASSAGE_INFIRMERIE,
                eleve_id: Some(eleve),
                cle: format!("san:info:{mouvement_id}"),
                parametres: vec![("jour", ValeurParam::Jour(jour))],
                emetteur_brique: Some("sante"),
                source_type: "sante_mouvement".into(),
                source_id: Some(mouvement_id),
                cause_event_id: None,
                effet_le: maintenant,
                urgence_plus: None,
                delai_min: None,
            },
        )
        .await
        .map_err(|e| {
            tracing::warn!(?e, "santé S2 : avis refusé par le moteur de notifications");
            refus(RefusMetier::Invalide, "Avis refusé.")
        })?;
        tx.commit().await.map_err(db)
    }

    /// Saisie par l'infirmière du cercle ou la direction ; un champ vide efface.
    pub async fn sante_infirmerie_declarer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, d: DeclarationInfirmerie)
        -> Result<DeclarationInfirmerie, EntDbError> {
        fn net(v: Option<String>, max: usize) -> Result<Option<String>, EntDbError> {
            let v = v.map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
            if v.as_ref().is_some_and(|x| x.chars().count() > max) {
                return Err(refus(RefusMetier::Invalide, "Texte trop long."));
            }
            Ok(v)
        }
        let d = DeclarationInfirmerie {
            lieu: net(d.lieu, 200)?,
            horaires: net(d.horaires, 300)?,
            telephone: net(d.telephone, 40)?,
            astreinte: net(d.astreinte, 300)?,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !self.a_action_etablissement_conn(&mut tx, etab, acteur, role, Action::SanteCercleGerer).await? {
            self.s2_soignant(&mut tx, etab, acteur, role).await?;
        }
        sqlx::query(
            "INSERT INTO ent_san_declaration (etablissement_id, lieu, horaires, telephone, astreinte, maj_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id) DO UPDATE SET lieu = $2, horaires = $3, telephone = $4, astreinte = $5,
                 maj_par = $6, maj_le = now()",
        )
        .bind(etab)
        .bind(&d.lieu)
        .bind(&d.horaires)
        .bind(&d.telephone)
        .bind(&d.astreinte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Infirmerie ouverte ou fermée (CS-14, CS-63) ─────────────────────────────────────────────────────────

    /// État de l'infirmerie : tout acteur du parcours (envoyer, registre, premiers secours, vue de la vie scolaire,
    /// cercle). Aucune donnée de santé ; répond aussi en N-0.
    pub async fn sante_infirmerie_etat_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str)
        -> Result<EtatInfirmerie, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let parcours = [Action::SanteEnvoyer, Action::SanteRegistreSaisir, Action::SanteRegistreLire,
                        Action::SantePremiersSecours, Action::SanteMouvementsLire, Action::SanteCercleGerer];
        if !self.s2_a_une_action(&mut tx, etab, acteur, role, &parcours).await? {
            return Err(EntDbError::Forbidden);
        }
        let e = etat_infirmerie(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Déclare une fermeture (absence, poste vacant…) : l'infirmière du cercle ou la direction (`sante.cercle.gerer`).
    pub async fn sante_infirmerie_fermer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, f: Fermer)
        -> Result<FermetureVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let direction = self.a_action_etablissement_conn(&mut tx, etab, acteur, role, Action::SanteCercleGerer).await?;
        if !direction {
            self.s2_soignant(&mut tx, etab, acteur, role).await?;
        }
        let Some(motif) = MOTIFS_FERMETURE.iter().copied().find(|m| *m == f.motif) else {
            return Err(refus(RefusMetier::Invalide, "Motif de fermeture inconnu."));
        };
        let now = maintenant(&mut tx).await?;
        let debut = f.debut.unwrap_or(now);
        if debut < now - Duration::hours(1) {
            return Err(refus(RefusMetier::Invalide, "Une fermeture commence au plus une heure en arrière."));
        }
        if let Some(fin) = f.fin_prevue {
            if fin <= debut || fin > debut + Duration::days(bornes::FERMETURE_MAX_JOURS) {
                return Err(refus(RefusMetier::Invalide, "Fin de fermeture incohérente (après le début, au plus un an)."));
            }
        }
        let chevauche: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_fermeture
                             WHERE etablissement_id = $1 AND rouverte_le IS NULL
                               AND (fin_prevue IS NULL OR fin_prevue > $2)
                               AND ($3::timestamptz IS NULL OR debut < $3))",
        )
        .bind(etab)
        .bind(debut)
        .bind(f.fin_prevue)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(refus(RefusMetier::Conflit, "Une fermeture couvre déjà cette période : rouvrez-la d'abord."));
        }
        let v: FermetureVue = sqlx::query_as(
            "INSERT INTO ent_san_fermeture (id, etablissement_id, debut, fin_prevue, motif, declaree_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id, debut, fin_prevue, motif, declaree_le, rouverte_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(debut)
        .bind(f.fin_prevue)
        .bind(motif)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Rouvre l'infirmerie (une fois) : l'infirmière du cercle ou la direction.
    pub async fn sante_infirmerie_rouvrir_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, fermeture_id: Uuid)
        -> Result<FermetureVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let direction = self.a_action_etablissement_conn(&mut tx, etab, acteur, role, Action::SanteCercleGerer).await?;
        if !direction {
            self.s2_soignant(&mut tx, etab, acteur, role).await?;
        }
        let v: Option<FermetureVue> = sqlx::query_as(
            "UPDATE ent_san_fermeture SET rouverte_le = now(), rouverte_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND rouverte_le IS NULL
             RETURNING id, debut, fin_prevue, motif, declaree_le, rouverte_le",
        )
        .bind(etab)
        .bind(fermeture_id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let v = v.ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Envoi, arrivée, repos, issue (SAN-120 à 124, 127, 136, 301, 302, 318) ───────────────────────────────

    /// Envoie un élève à l'infirmerie (professeur sur ses classes, vie scolaire) : refusé en N-0, quand l'infirmerie est
    /// fermée (consigne d'urgence) ou quand l'élève y est déjà. Aucun motif.
    pub async fn sante_envoyer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, e: Envoyer)
        -> Result<EnvoiSuivi, EntDbError> {
        self.exiger_action_eleve(etab, acteur, role, Action::SanteEnvoyer, e.eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        let etat = etat_infirmerie(&mut tx, etab).await?;
        if !etat.ouverte {
            return Err(refus(RefusMetier::Conflit, CONSIGNE_FERMEE));
        }
        perimer_envois(&mut tx, etab).await?;
        let ouvert: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_mouvement WHERE etablissement_id = $1 AND eleve_id = $2
                              AND issue IS NULL AND annule_le IS NULL)",
        )
        .bind(etab)
        .bind(e.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvert {
            return Err(refus(RefusMetier::Conflit, "Cet élève est déjà envoyé à l'infirmerie ou pris en charge."));
        }
        let id = Uuid::new_v4();
        let v: EnvoiSuivi = sqlx::query_as(
            "WITH m AS (
                INSERT INTO ent_san_mouvement (id, etablissement_id, eleve_id, origine, envoye_par, envoye_le, urgent)
                VALUES ($1, $2, $3, 'envoye', $4, now(), $5)
                RETURNING id, eleve_id, envoye_le)
             SELECT m.id AS mouvement_id, m.eleve_id, btrim(e.nom || ' ' || e.prenom) AS eleve_nom, m.envoye_le,
                    'en_route' AS statut, NULL::timestamptz AS retour_le
               FROM m JOIN ent_eleve e ON e.etablissement_id = $2 AND e.id = m.eleve_id",
        )
        .bind(id)
        .bind(etab)
        .bind(e.eleve_id)
        .bind(acteur)
        .bind(e.urgent)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre l'arrivée (envoyé ou venu seul), à l'heure déclarée (saisie différée tracée) ; publie la situation à
    /// l'appel en journée (neutre si confidentiel, R-S50).
    pub async fn sante_arrivee_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, a: Arrivee)
        -> Result<MouvementVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        exiger_n1(&mut tx, etab).await?;
        eleve_existe(&mut tx, etab, a.eleve_id).await?;
        let ctx = contexte(a.contexte.as_deref())?;
        let now = maintenant(&mut tx).await?;
        let ouvert: Option<(Uuid, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, envoye_le, arrivee_le FROM ent_san_mouvement
              WHERE etablissement_id = $1 AND eleve_id = $2 AND issue IS NULL AND annule_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(a.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (id, envoye_le) = match ouvert {
            Some((_, _, Some(_))) => {
                return Err(refus(RefusMetier::Conflit, "Cet élève est déjà enregistré à l'infirmerie."));
            }
            Some((id, envoye_le, None)) => (Some(id), envoye_le),
            None => (None, None),
        };
        let arrivee = regles::heure_declaree(now, a.arrivee_le, envoye_le).map_err(|m| refus(RefusMetier::Invalide, m))?;
        let id = match id {
            Some(id) => {
                sqlx::query(
                    "UPDATE ent_san_mouvement SET arrivee_le = $3, arrivee_saisie_le = now(), arrivee_par = $4,
                                                  contexte = $5, confidentiel = $6
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(arrivee)
                .bind(acteur)
                .bind(ctx)
                .bind(a.confidentiel)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_san_mouvement (id, etablissement_id, eleve_id, origine, arrivee_le, arrivee_saisie_le,
                                                    arrivee_par, contexte, confidentiel)
                     VALUES ($1, $2, $3, 'venu_seul', $4, now(), $5, $6, $7)",
                )
                .bind(id)
                .bind(etab)
                .bind(a.eleve_id)
                .bind(arrivee)
                .bind(acteur)
                .bind(ctx)
                .bind(a.confidentiel)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        let jour = if ctx == "journee" {
            let lieu = if a.confidentiel { "autre_activite" } else { "infirmerie" };
            publier_situation(&mut tx, etab, a.eleve_id, id, lieu, arrivee, acteur).await?.map(|(_, j)| j)
        } else {
            None
        };
        let v = mouvement(&mut tx, etab, id).await?;
        if !a.confidentiel {
            evenement(&mut tx, etab, types::ARRIVEE, id, a.eleve_id, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        self.s2_rafraichir(etab, a.eleve_id, jour).await?;
        Ok(v)
    }

    /// Met un élève présent au repos (SAN-124) ; renouvelable tant que le mouvement est ouvert.
    pub async fn sante_repos_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, mouvement_id: Uuid, minutes: i64)
        -> Result<MouvementVue, EntDbError> {
        if !(bornes::REPOS_MIN..=bornes::REPOS_MAX).contains(&minutes) {
            return Err(refus(RefusMetier::Invalide, "Durée de repos entre 5 et 120 minutes."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        let b = brut(&mut tx, etab, mouvement_id).await?;
        if b.annule_le.is_some() || b.issue.is_some() || b.arrivee_le.is_none() {
            return Err(refus(RefusMetier::Conflit, "Le repos se pose sur un élève présent à l'infirmerie."));
        }
        sqlx::query(
            "UPDATE ent_san_mouvement SET repos_jusqua = now() + make_interval(mins => $3::int)
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(mouvement_id)
        .bind(minutes as i32)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = mouvement(&mut tx, etab, mouvement_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre l'issue (une fois) : retour en classe (billet), secours appelés (numéro, heure d'appel), parti sans
    /// autorisation (à rechercher par la vie scolaire, CS-18), jamais arrivé. Termine la situation de l'appel.
    pub async fn sante_issue_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, mouvement_id: Uuid, i: Issue)
        -> Result<MouvementVue, EntDbError> {
        let issue = issue_s2a(&i.issue)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        let b = brut(&mut tx, etab, mouvement_id).await?;
        if b.annule_le.is_some() || b.issue.is_some() {
            return Err(refus(RefusMetier::Conflit, "Ce mouvement a déjà une issue (corriger par une entrée liée)."));
        }
        if (issue == "non_arrive") != b.arrivee_le.is_none() {
            return Err(refus(RefusMetier::Conflit, if issue == "non_arrive" {
                "L'élève est arrivé : choisissez une autre issue."
            } else {
                "L'élève n'est pas encore arrivé : enregistrez d'abord son arrivée, ou « jamais arrivé »."
            }));
        }
        let now = maintenant(&mut tx).await?;
        let arrivee = heure_effective(&mut tx, etab, mouvement_id, "arrivee_le", b.arrivee_le).await?;
        let issue_le = regles::heure_declaree(now, i.issue_le, arrivee.or(b.envoye_le))
            .map_err(|m| refus(RefusMetier::Invalide, m))?;
        let issue_le = arrivee.map_or(issue_le, |a| issue_le.max(a));
        let (num, appel) = if issue == "secours" {
            let n = numero(i.secours_numero.as_deref())?;
            let appel = i.secours_appel_le.unwrap_or(issue_le);
            if appel > issue_le || arrivee.is_some_and(|a| appel < a - Duration::minutes(bornes::AVANCE_MAX_MIN)) {
                return Err(refus(RefusMetier::Invalide, "L'appel des secours se situe entre l'arrivée et le départ."));
            }
            (Some(n), Some(appel))
        } else {
            (None, None)
        };
        sqlx::query(
            "UPDATE ent_san_mouvement SET issue = $3, issue_le = $4, issue_saisie_le = now(), issue_par = $5,
                                          secours_numero = $6, secours_appel_le = $7
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(mouvement_id)
        .bind(issue)
        .bind(issue_le)
        .bind(acteur)
        .bind(num)
        .bind(appel)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let jour = match b.situation_id {
            Some(s) => terminer_situation(&mut tx, etab, s, Some(issue_le)).await?,
            None => None,
        };
        let v = mouvement(&mut tx, etab, mouvement_id).await?;
        if !v.confidentiel {
            evenement(&mut tx, etab, types::ISSUE, mouvement_id, b.eleve_id, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        self.s2_informer_issue(etab, mouvement_id, issue).await;
        self.s2_rafraichir(etab, b.eleve_id, jour).await?;
        Ok(v)
    }

    /// Heure d'arrivée des secours (une fois, après l'appel).
    pub async fn sante_secours_arrives_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, mouvement_id: Uuid,
                                                 arrives_le: Option<DateTime<Utc>>) -> Result<MouvementVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        let b = brut(&mut tx, etab, mouvement_id).await?;
        if b.issue.as_deref() != Some("secours") || b.secours_arrivee_le.is_some() || b.annule_le.is_some() {
            return Err(refus(RefusMetier::Conflit, "L'arrivée des secours se note une fois, après leur appel."));
        }
        let now = maintenant(&mut tx).await?;
        let le = regles::heure_declaree(now, arrives_le, b.secours_appel_le).map_err(|m| refus(RefusMetier::Invalide, m))?;
        let le = b.secours_appel_le.map_or(le, |a| le.max(a));
        sqlx::query("UPDATE ent_san_mouvement SET secours_arrivee_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(mouvement_id)
            .bind(le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = mouvement(&mut tx, etab, mouvement_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Premiers secours (SAN-125, 126 ; R-S43) ─────────────────────────────────────────────────────────────

    /// Saisit des premiers secours (vie scolaire) quand l'infirmerie est fermée, la nuit à l'internat ou en sortie :
    /// codes de mesures, aucun texte libre ; transmis à l'infirmière, qui les valide.
    pub async fn sante_premiers_secours_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, p: PremiersSecours)
        -> Result<MouvementVue, EntDbError> {
        let mesures = regles::mesures(&p.mesures).map_err(|m| refus(RefusMetier::Invalide, m))?;
        let ctx = contexte(p.contexte.as_deref())?;
        let issue = issue_s2a(p.issue.as_deref().unwrap_or("retour_classe"))?;
        if issue == "non_arrive" {
            return Err(refus(RefusMetier::Invalide, "Issue inconnue pour des premiers secours."));
        }
        let num = if issue == "secours" { Some(numero(p.secours_numero.as_deref())?) } else { None };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SantePremiersSecours).await?;
        exiger_n1(&mut tx, etab).await?;
        eleve_existe(&mut tx, etab, p.eleve_id).await?;
        if ctx == "journee" && etat_infirmerie(&mut tx, etab).await?.ouverte {
            return Err(refus(RefusMetier::Conflit, "L'infirmerie est ouverte : envoyez-y l'élève."));
        }
        perimer_envois(&mut tx, etab).await?;
        let ouvert: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_mouvement WHERE etablissement_id = $1 AND eleve_id = $2
                              AND issue IS NULL AND annule_le IS NULL)",
        )
        .bind(etab)
        .bind(p.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvert {
            return Err(refus(RefusMetier::Conflit, "Cet élève est déjà envoyé à l'infirmerie ou pris en charge."));
        }
        let now = maintenant(&mut tx).await?;
        let survenu = regles::heure_declaree(now, p.survenu_le, None).map_err(|m| refus(RefusMetier::Invalide, m))?;
        let issue_le = survenu;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_san_mouvement (id, etablissement_id, eleve_id, origine, arrivee_le, arrivee_saisie_le,
                                            arrivee_par, contexte, issue, issue_le, issue_saisie_le, issue_par,
                                            secours_numero, secours_appel_le)
             VALUES ($1, $2, $3, 'premiers_secours', $4, now(), $5, $6, $7, $8, now(), $5, $9,
                     CASE WHEN $9::text IS NULL THEN NULL ELSE $8 END)",
        )
        .bind(id)
        .bind(etab)
        .bind(p.eleve_id)
        .bind(survenu)
        .bind(acteur)
        .bind(ctx)
        .bind(issue)
        .bind(issue_le)
        .bind(num)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for m in &mesures {
            sqlx::query("INSERT INTO ent_san_mouvement_mesure (etablissement_id, mouvement_id, code) VALUES ($1, $2, $3)")
                .bind(etab)
                .bind(id)
                .bind(*m)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let v = mouvement(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// L'infirmière valide des premiers secours (une fois).
    pub async fn sante_valider_premiers_secours_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str,
                                                          mouvement_id: Uuid) -> Result<MouvementVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        let b = brut(&mut tx, etab, mouvement_id).await?;
        if b.origine != "premiers_secours" || b.valide_le.is_some() || b.annule_le.is_some() {
            return Err(refus(RefusMetier::Conflit, "Seuls des premiers secours non validés se valident, une fois."));
        }
        sqlx::query(
            "UPDATE ent_san_mouvement SET valide_le = now(), valide_par = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(mouvement_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = mouvement(&mut tx, etab, mouvement_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Corrections (R-S9) ──────────────────────────────────────────────────────────────────────────────────

    /// Corrige une heure ou annule un mouvement par une entrée liée (motif d'une ligne, 10 caractères au moins) ; le
    /// fait d'origine reste lisible. La situation de l'appel suit.
    pub async fn sante_corriger_mouvement_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, mouvement_id: Uuid,
                                                    c: Correction) -> Result<MouvementVue, EntDbError> {
        let Some(champ) = CHAMPS_CORRECTION.iter().copied().find(|x| *x == c.champ) else {
            return Err(refus(RefusMetier::Invalide, "Champ de correction inconnu."));
        };
        if !texte_ligne(&c.motif, 10, 300) {
            return Err(refus(RefusMetier::Invalide, "Motif de correction : une ligne de 10 à 300 caractères."));
        }
        if (champ == "annulation") != c.valeur.is_none() {
            return Err(refus(RefusMetier::Invalide, "Une correction d'heure porte une heure ; une annulation, aucune."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        let b = brut(&mut tx, etab, mouvement_id).await?;
        if b.annule_le.is_some() {
            return Err(refus(RefusMetier::Conflit, "Ce mouvement est annulé."));
        }
        let now = maintenant(&mut tx).await?;
        let arrivee = heure_effective(&mut tx, etab, mouvement_id, "arrivee_le", b.arrivee_le).await?;
        let issue_le = heure_effective(&mut tx, etab, mouvement_id, "issue_le", b.issue_le).await?;
        if let Some(v) = c.valeur {
            if v > now + Duration::minutes(bornes::AVANCE_MAX_MIN) || v < now - Duration::days(bornes::CORRECTION_MAX_JOURS) {
                return Err(refus(RefusMetier::Invalide, "Heure corrigée hors fenêtre (30 jours, jamais future)."));
            }
            let coherent = match champ {
                "arrivee_le" => arrivee.is_some() && issue_le.is_none_or(|i| v <= i)
                    && b.envoye_le.is_none_or(|e| v >= e - Duration::minutes(bornes::AVANCE_MAX_MIN)),
                _ => issue_le.is_some() && arrivee.is_none_or(|a| v >= a),
            };
            if !coherent {
                return Err(refus(RefusMetier::Conflit, "Heure corrigée incohérente avec les autres étapes du mouvement."));
            }
        }
        sqlx::query(
            "INSERT INTO ent_san_mouvement_correction (id, etablissement_id, mouvement_id, champ, valeur, motif, par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(mouvement_id)
        .bind(champ)
        .bind(c.valeur)
        .bind(c.motif.trim())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut jour = None;
        if champ == "annulation" {
            sqlx::query(
                "UPDATE ent_san_mouvement SET annule_le = now(), annule_par = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(mouvement_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(s) = b.situation_id {
                jour = terminer_situation(&mut tx, etab, s, None).await?;
            }
        } else if let (Some(s), "issue_le", Some(v)) = (b.situation_id, champ, c.valeur) {
            jour = terminer_situation(&mut tx, etab, s, Some(v)).await?;
        } else if let (Some(s), "arrivee_le", Some(v)) = (b.situation_id, champ, c.valeur) {
            // L'appel suit l'heure corrigée, si elle reste avant la fin connue de la situation.
            jour = sqlx::query_scalar(&format!(
                "UPDATE ent_asd_situation s SET debut_jour = l.t::date, debut_heure = l.t::time, modifie_le = now()
                   FROM (SELECT $3::timestamptz AT TIME ZONE {FUSEAU} AS t) l
                  WHERE s.etablissement_id = $1 AND s.id = $2 AND s.etat = 'active'
                    AND l.t::date = s.fin_jour AND (s.fin_heure IS NULL OR l.t::time < s.fin_heure)
              RETURNING s.debut_jour"
            ))
            .bind(etab)
            .bind(s)
            .bind(v)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = mouvement(&mut tx, etab, mouvement_id).await?;
        tx.commit().await.map_err(db)?;
        self.s2_rafraichir(etab, b.eleve_id, jour).await?;
        Ok(v)
    }

    // ── Lectures (SAN-128, 134, 135, 302) ───────────────────────────────────────────────────────────────────

    /// File de l'infirmerie (soignant du cercle) : en route, présents (confidentiels compris), premiers secours à
    /// valider. Lecture tracée.
    pub async fn sante_file_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str)
        -> Result<FileInfirmerie, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s2_soignant(&mut tx, etab, acteur, role).await?;
        let infirmerie = etat_infirmerie(&mut tx, etab).await?;
        let base = format!(
            "SELECT {} FROM ent_san_mouvement m JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id
                                                               AND e.id = m.eleve_id
              WHERE m.etablissement_id = $1 AND m.annule_le IS NULL",
            colonnes_mouvement()
        );
        let lire = |cond: &str, ordre: &str| format!("{base} AND {cond} ORDER BY {ordre}, m.id");
        let en_route: Vec<MouvementVue> =
            sqlx::query_as(&lire("m.issue IS NULL AND m.arrivee_le IS NULL", "m.urgent DESC, m.envoye_le"))
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let presents: Vec<MouvementVue> =
            sqlx::query_as(&lire("m.issue IS NULL AND m.arrivee_le IS NOT NULL", "m.urgent DESC, m.arrivee_le"))
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let a_valider: Vec<MouvementVue> = sqlx::query_as(&lire(
            &format!("m.origine = 'premiers_secours' AND m.valide_le IS NULL
                      AND m.arrivee_le > now() - make_interval(days => {})", bornes::A_VALIDER_JOURS),
            "m.arrivee_le",
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, None, "mouvements").await?;
        Ok(FileInfirmerie { infirmerie, en_route, presents, a_valider })
    }

    async fn s2_registre(&self, etab: Uuid, acteur: Uuid, role: &str, f: &FiltreRegistre)
        -> Result<(NaiveDate, NaiveDate, Vec<MouvementVue>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s1_exiger(&mut tx, etab, acteur, role, Action::SanteRegistreLire).await?;
        if !soignant_lecteur(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(&mut *tx)
            .await.map_err(db)?;
        let du = f.du.unwrap_or(jour);
        let au = f.au.unwrap_or(du);
        if au < du || au - du > Duration::days(bornes::REGISTRE_MAX_JOURS) {
            return Err(refus(RefusMetier::Invalide, "Période du registre incohérente (au plus un an)."));
        }
        let lignes: Vec<MouvementVue> = sqlx::query_as(&format!(
            "SELECT {} FROM ent_san_mouvement m JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id
                                                                AND e.id = m.eleve_id
              WHERE m.etablissement_id = $1 AND ($4::uuid IS NULL OR m.eleve_id = $4)
                AND (COALESCE(m.arrivee_le, m.envoye_le) AT TIME ZONE {FUSEAU})::date BETWEEN $2 AND $3
              ORDER BY COALESCE(m.arrivee_le, m.envoye_le), m.id LIMIT {}",
            colonnes_mouvement(),
            bornes::REGISTRE_MAX_LIGNES + 1
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(f.eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Contre-revue S2a (constat 4) : jamais de registre ni d'export réglementaire tronqué sans le dire.
        if lignes.len() as i64 > bornes::REGISTRE_MAX_LIGNES {
            return Err(refus(RefusMetier::Invalide, "Trop de mouvements sur la période : réduisez-la."));
        }
        Ok((du, au, lignes))
    }

    /// Registre des mouvements et urgences (protocole de 2000), par jour, période ou élève : infirmier, remplaçante ou
    /// médecin du cercle. Annulations et corrections visibles. Lecture tracée.
    pub async fn sante_registre_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, f: FiltreRegistre)
        -> Result<Vec<MouvementVue>, EntDbError> {
        let (_, _, lignes) = self.s2_registre(etab, acteur, role, &f).await?;
        self.tracer_acces_sante(etab, acteur, role, f.eleve_id, "registre").await?;
        Ok(lignes)
    }

    /// Export du registre pour l'inspection (SAN-135) : CSV daté, avec son empreinte ; tracé comme export.
    pub async fn sante_registre_export_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, f: FiltreRegistre)
        -> Result<ExportRegistre, EntDbError> {
        let (du, au, lignes) = self.s2_registre(etab, acteur, role, &f).await?;
        let c = regles::champ_csv;
        let h = |d: Option<DateTime<Utc>>| d.map(|d| d.to_rfc3339()).unwrap_or_default();
        let mut contenu = String::from(
            "eleve;classe;origine;contexte;envoye_le;arrivee_le;saisie_differee;issue;issue_le;secours;appel_secours;\
             arrivee_secours;mesures;valide;annule;corrections\n",
        );
        for l in &lignes {
            let champs = [
                c(&l.eleve_nom),
                c(l.classe.as_deref().unwrap_or("")),
                l.origine.clone(),
                l.contexte.clone(),
                h(l.envoye_le),
                h(l.arrivee_le),
                if l.a_posteriori { "oui".into() } else { String::new() },
                l.issue.clone().unwrap_or_default(),
                h(l.issue_le),
                l.secours_numero.clone().unwrap_or_default(),
                h(l.secours_appel_le),
                h(l.secours_arrivee_le),
                l.mesures.join(","),
                if l.origine == "premiers_secours" && !l.a_valider { "oui".into() } else { String::new() },
                if l.annule { "oui".into() } else { String::new() },
                l.corrections.to_string(),
            ];
            contenu.push_str(&champs.join(";"));
            contenu.push('\n');
        }
        let empreinte_sha256 = format!("{:x}", Sha256::digest(contenu.as_bytes()));
        self.tracer_acces_sante(etab, acteur, role, f.eleve_id, "registre_export").await?;
        Ok(ExportRegistre {
            nom_fichier: format!("registre-infirmerie-{du}-{au}.csv"),
            contenu,
            empreinte_sha256,
            lignes: lignes.len(),
        })
    }

    /// « Qui est à l'infirmerie maintenant » (vie scolaire, direction) : élèves de la portée, sans motif ni soin ;
    /// mouvements confidentiels exclus (R-S50) ; élèves partis sans autorisation aujourd'hui, à rechercher, sans lieu.
    pub async fn sante_vie_scolaire_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str)
        -> Result<VueVieScolaire, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let droits = self.droits_effectifs_conn(&mut tx, etab, acteur, role).await?;
        let lit: Vec<Portee> = droits
            .iter()
            .filter(|d| crate::droits_ctx::accorde(d.action, Action::SanteMouvementsLire))
            .map(|d| d.portee)
            .collect();
        if lit.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        let tout = lit.contains(&Portee::Etablissement);
        let infirmerie = etat_infirmerie(&mut tx, etab).await?;
        let sel = "SELECT m.eleve_id, btrim(e.nom || ' ' || e.prenom) AS eleve_nom, e.classe";
        let joint = "FROM ent_san_mouvement m JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id
                                                              AND e.id = m.eleve_id
                     WHERE m.etablissement_id = $1 AND m.annule_le IS NULL";
        let presents: Vec<EleveSignale> = sqlx::query_as(&format!(
            "{sel}, m.arrivee_le AS depuis, COALESCE(m.repos_jusqua > now(), false) AS en_repos, m.urgent {joint}
               AND m.issue IS NULL AND m.arrivee_le IS NOT NULL AND NOT m.confidentiel
             ORDER BY m.arrivee_le, m.id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let en_route: Vec<EleveSignale> = sqlx::query_as(&format!(
            "{sel}, m.envoye_le AS depuis, false AS en_repos, m.urgent {joint}
               AND m.issue IS NULL AND m.arrivee_le IS NULL
             ORDER BY m.envoye_le, m.id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let a_rechercher: Vec<EleveSignale> = sqlx::query_as(&format!(
            "{sel}, m.issue_le AS depuis, false AS en_repos, false AS urgent {joint}
               AND m.issue = 'parti_sans_autorisation'
               AND (m.issue_le AT TIME ZONE {FUSEAU})::date = ent_aujourdhui_etab($1)
             ORDER BY m.issue_le, m.id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let sante = self.s2_a_une_action(&mut tx, etab, acteur, role, &[Action::SanteLire]).await?;
        tx.commit().await.map_err(db)?;
        let mut vue = VueVieScolaire { infirmerie, presents, en_route, a_rechercher };
        // Élève protégé : retiré des présents d'un tiers sans santé. « À rechercher » reste complet (sécurité).
        if !sante {
            self.retirer_eleves_caches(etab, acteur, role, &mut vue.presents, |x| x.eleve_id).await?;
        }
        if !tout {
            for liste in [&mut vue.presents, &mut vue.en_route, &mut vue.a_rechercher] {
                let mut gardes = Vec::with_capacity(liste.len());
                for l in liste.drain(..) {
                    if self.autoriser_eleve(etab, acteur, role, Action::SanteMouvementsLire, l.eleve_id).await? {
                        gardes.push(l);
                    }
                }
                *liste = gardes;
            }
        }
        self.tracer_acces_sante(etab, acteur, role, None, "mouvements").await?;
        Ok(vue)
    }

    /// Suivi de ses propres envois du jour (billet de retour, SAN-123) : en route, pris en charge, retour en classe
    /// (avec l'heure), jamais arrivé. Jamais de motif ; confidentiel et autres issues : « pris en charge ».
    pub async fn sante_mes_envois_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str)
        -> Result<Vec<EnvoiSuivi>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !self.s2_a_une_action(&mut tx, etab, acteur, role, &[Action::SanteEnvoyer]).await? {
            return Err(EntDbError::Forbidden);
        }
        let v: Vec<EnvoiSuivi> = sqlx::query_as(&format!(
            "SELECT m.id AS mouvement_id, m.eleve_id, btrim(e.nom || ' ' || e.prenom) AS eleve_nom, m.envoye_le,
                    CASE WHEN m.arrivee_le IS NULL AND m.issue IS NULL THEN 'en_route'
                         WHEN m.issue = 'non_arrive' THEN 'non_arrive'
                         WHEN m.confidentiel THEN 'pris_en_charge'
                         WHEN m.issue = 'retour_classe' THEN 'retour_en_classe'
                         ELSE 'pris_en_charge' END AS statut,
                    CASE WHEN m.issue = 'retour_classe' AND NOT m.confidentiel THEN m.issue_le END AS retour_le
               FROM ent_san_mouvement m JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
              WHERE m.etablissement_id = $1 AND m.envoye_par = $2 AND m.annule_le IS NULL
                AND (m.envoye_le AT TIME ZONE {FUSEAU})::date = ent_aujourdhui_etab($1)
              ORDER BY m.envoye_le, m.id"
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if !v.is_empty() {
            self.tracer_acces_sante(etab, acteur, role, None, "mouvements").await?;
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::regles::*;
    use super::*;
    use chrono::TimeZone;

    fn t(h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2027, 3, 4, h, m, 0).unwrap()
    }

    #[test]
    fn heure_declaree_bornee() {
        let now = t(10, 0);
        assert_eq!(heure_declaree(now, None, None), Ok(now));
        assert_eq!(heure_declaree(now, Some(t(10, 4)), None), Ok(t(10, 4)), "tolérance d'horloge");
        assert!(heure_declaree(now, Some(t(10, 6)), None).is_err(), "futur");
        assert!(heure_declaree(now, Some(now - Duration::hours(49)), None).is_err(), "au-delà de 48 heures");
        assert!(heure_declaree(now, Some(now - Duration::hours(47)), None).is_ok(), "saisie différée");
        assert!(heure_declaree(now, Some(t(9, 0)), Some(t(9, 30))).is_err(), "avant l'envoi");
        assert!(heure_declaree(now, Some(t(9, 27)), Some(t(9, 30))).is_ok());
    }

    #[test]
    fn mesures_codes_seulement() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(mesures(&s(&["froid", "repos_allonge", "froid"])), Ok(vec!["froid", "repos_allonge"]));
        assert!(mesures(&s(&[])).is_err());
        assert!(mesures(&s(&["paracétamol"])).is_err(), "aucun texte libre, aucun médicament");
    }

    #[test]
    fn csv_echappe_et_neutralise() {
        assert_eq!(champ_csv("Martin Léa"), "Martin Léa");
        assert_eq!(champ_csv("a;b"), "\"a;b\"");
        assert_eq!(champ_csv("dit \"x\""), "\"dit \"\"x\"\"\"");
        assert_eq!(champ_csv("=SOMME(A1)"), "'=SOMME(A1)");
        assert_eq!(champ_csv("l1\nl2"), "l1 l2");
    }

    #[test]
    fn listes_alignees_sur_la_base() {
        let sql = include_str!("../../../migrations/6410_sante_s2a_mouvements.sql");
        for m in MESURES.iter().chain(MOTIFS_FERMETURE.iter()).chain(NUMEROS_SECOURS.iter())
            .chain(CONTEXTES.iter()).chain(CHAMPS_CORRECTION.iter()).chain(ISSUES_S2A.iter()).chain(ISSUES_REMISE.iter()) {
            assert!(sql.contains(&format!("'{m}'")), "{m} absent de la migration 6410");
        }
        assert!(issue_s2a("domicile").is_err() && issue_s2a("retour_classe").is_ok() && issue_s2a("x").is_err());
        // La contrainte des catégories est reposée par chaque lot : la dernière (7500, lot S9) fait foi.
        let derniere = include_str!("../../../migrations/7500_sante_s9_conservation.sql");
        for c in crate::sante_s1::CATEGORIES_ACCES {
            assert!(derniere.contains(&format!("'{c}'")), "catégorie {c} absente de la contrainte de 7500");
        }
    }
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ce type sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../contrat/mobile/envoi_infirmerie/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}"))).unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    fn envoi(n: u128, statut: &str, retour: bool) -> EnvoiSuivi {
        EnvoiSuivi {
            mouvement_id: Uuid::from_u128(n),
            eleve_id: Uuid::from_u128(n + 100),
            eleve_nom: "MARTIN Léa".into(),
            envoye_le: Utc.with_ymd_and_hms(2027, 3, 8, 9, 5, 0).unwrap(),
            statut: statut.into(),
            retour_le: retour.then(|| Utc.with_ymd_and_hms(2027, 3, 8, 9, 40, 0).unwrap()),
        }
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        verifier(
            "mes_envois",
            "GET /sante/mouvements/envois",
            200,
            serde_json::to_value(vec![envoi(1, "en_route", false), envoi(2, "retour_en_classe", true), envoi(3, "pris_en_charge", false)]).unwrap(),
        );
        verifier("envoyer", "POST /sante/mouvements/envois", 201, serde_json::to_value(envoi(1, "en_route", false)).unwrap());
    }

    /// Les corps envoyés par les applis se lisent avec le type du serveur (aucun motif).
    #[test]
    fn corps_des_applis_lus_par_le_serveur() {
        let e: Envoyer = serde_json::from_str(&format!(r#"{{"eleve_id":"{}","urgent":true}}"#, Uuid::from_u128(7))).unwrap();
        assert!(e.urgent);
        let e: Envoyer = serde_json::from_str(&format!(r#"{{"eleve_id":"{}"}}"#, Uuid::from_u128(7))).unwrap();
        assert!(!e.urgent);
    }
}
