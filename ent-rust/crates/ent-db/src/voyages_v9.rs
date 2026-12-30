//! Socle 42, lot V9 « sorties à l'étranger » (migrations 7415, 7416) : opposition ou interdiction de sortie du territoire
//! (VOY-198), pièces d'identité « vues » (VOY-199), dossier préfecture des élèves de pays tiers (VOY-235) et autorisation de
//! sortie du territoire (AST) pré-remplie (VOY-237). Conception : `42_SORTIES_VOYAGES.md` §5.4, §8.2, §9.3, §16, §21.3.
//!
//! * **OST / IST** : ajout seul, par élève (type, date de la décision reçue, fin éventuelle, levée) ; **aucun détail judiciaire**.
//!   Un participant sous opposition active sur la période d'une sortie à l'étranger est **bloqué**, sans dérogation ; l'état est
//!   recalculé à la saisie et à la levée. L'organisateur voit « bloqué » sans cause ; le journal n'a ni nom ni cause ; la
//!   direction seule lit les oppositions.
//! * **Pièces vues** : un agent note qu'il a vu la pièce (type, date, agent). **Aucune copie par défaut** ; si l'établissement
//!   l'autorise (`voyages.copie_identite_conservee`), la copie vit dans `ent_sortie_piece_depot` et est purgée par la catégorie
//!   `copies_identite` (fin du séjour + 31 jours) : cette purge n'est pas reprogrammée ici.
//! * **Exigences** `piece_identite` (tous) et `autorisation_sortie_territoire` (mineurs) : créées pour une sortie à l'étranger,
//!   « remplies » par les pièces vues, jamais dérogeables.
//! * **AST pré-remplie** : document « préparé » (PDF), à reporter sur le formulaire officiel ; jamais de donnée de santé.
//! * **Dossier préfecture** : élèves de nationalité hors Union européenne, données minimales, export à la demande de la direction,
//!   signalement J-35 (jamais envoyé aux familles), « transmis le » par geste humain.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEvent, MetierEventDraft};
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::{db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_pdf::{rendre, Bloc};
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, journaliser_par, refus, texte, texte_opt, tx, Acces,
    Fait, SortieLigne,
};

pub const PIECE_IDENTITE: &str = "piece_identite";
pub const AST: &str = "autorisation_sortie_territoire";

/// Délai du signalement du dossier préfecture (jours avant le départ).
pub const JOURS_PREFECTURE: i64 = 35;

/// États d'une sortie où ces gestes ont un sens : avant le départ.
const ETATS_AVANT_DEPART: [&str; 9] = [
    "soumise",
    "a_completer",
    "preparation",
    "a_signer",
    "budget_a_valider",
    "vote",
    "a_autoriser",
    "ouverte",
    "prete",
];

/// Participants qui partent encore (hors proposés, liste d'attente, désistés, retirés).
const ETATS_PARTICIPANT_ACTIF: &str = "('inscrit','pret','bloque','parti')";

// ───────────────────────── Règles pures ─────────────────────────

pub fn est_exigence_v9(code: &str) -> bool {
    code == PIECE_IDENTITE || code == AST
}

pub const TYPES_PIECE: [&str; 5] = [
    "cni",
    "passeport",
    "titre_sejour",
    "ast",
    "piece_signataire",
];

pub fn type_piece_valide(t: &str) -> bool {
    TYPES_PIECE.contains(&t)
}

/// Types d'opposition connus.
pub fn type_opposition_valide(t: &str) -> bool {
    matches!(t, "OST" | "IST")
}

/// Nature de titre acceptée pour la liste préfecture.
pub fn nature_titre_valide(t: &str) -> bool {
    matches!(t, "titre_sejour" | "visa" | "recepisse" | "autre")
}

/// Une opposition posée est-elle active sur la période `[debut, fin]` d'une sortie ? Décision reçue au plus tard le dernier jour,
/// fin éventuelle au plus tôt le premier jour, et pas levée.
pub fn opposition_couvre(
    decision_le: NaiveDate,
    fin_le: Option<NaiveDate>,
    levee: bool,
    debut: NaiveDate,
    fin: NaiveDate,
) -> bool {
    !levee && decision_le <= fin && fin_le.is_none_or(|f| f >= debut)
}

/// Une pièce vue couvre-t-elle le retour ? Sans date de validité saisie, une pièce d'identité est présumée valable ; une AST
/// vaut un an au plus après le jour où elle a été vue (C. civ. 371-6 : un an au plus).
fn couvre_retour(
    type_piece: &str,
    vue_le: NaiveDate,
    valable_jusqu_au: Option<NaiveDate>,
    retour: NaiveDate,
) -> bool {
    match valable_jusqu_au {
        Some(d) => d >= retour,
        None if type_piece == "ast" => vue_le + Duration::days(365) >= retour,
        None => true,
    }
}

/// Pièce vue : `(type, vue le, valable jusqu'au)`.
pub type PieceVue = (String, NaiveDate, Option<NaiveDate>);

/// État d'une exigence V9 d'après les pièces vues d'un participant : `remplie`, `a_revoir` (pièce vue mais qui ne couvre pas le
/// retour) ou `attendue`. Jamais `derogee`.
pub fn etat_piece(code: &str, pieces: &[PieceVue], retour: NaiveDate) -> &'static str {
    let couvrantes = |types: &[&str]| -> (bool, bool) {
        let vues: Vec<&PieceVue> = pieces
            .iter()
            .filter(|p| types.contains(&p.0.as_str()))
            .collect();
        let ok = vues.iter().any(|p| couvre_retour(&p.0, p.1, p.2, retour));
        (!vues.is_empty(), ok)
    };
    if code == PIECE_IDENTITE {
        let (vue, ok) = couvrantes(&["cni", "passeport"]);
        return if ok {
            "remplie"
        } else if vue {
            "a_revoir"
        } else {
            "attendue"
        };
    }
    // AST : l'autorisation ET la copie de la pièce du signataire.
    let (ast_vue, ast_ok) = couvrantes(&["ast"]);
    let (signataire_vue, _) = couvrantes(&["piece_signataire"]);
    if ast_ok && signataire_vue {
        "remplie"
    } else if ast_vue && !ast_ok {
        "a_revoir"
    } else {
        "attendue"
    }
}

/// États membres de l'Union européenne : (pays, code ISO, adjectif masculin, adjectif féminin), minuscules sans accents.
const ETATS_UE: [(&str, &str, &str, &str); 27] = [
    ("allemagne", "de", "allemand", "allemande"),
    ("autriche", "at", "autrichien", "autrichienne"),
    ("belgique", "be", "belge", "belge"),
    ("bulgarie", "bg", "bulgare", "bulgare"),
    ("chypre", "cy", "chypriote", "chypriote"),
    ("croatie", "hr", "croate", "croate"),
    ("danemark", "dk", "danois", "danoise"),
    ("espagne", "es", "espagnol", "espagnole"),
    ("estonie", "ee", "estonien", "estonienne"),
    ("finlande", "fi", "finlandais", "finlandaise"),
    ("france", "fr", "francais", "francaise"),
    ("grece", "gr", "grec", "grecque"),
    ("hongrie", "hu", "hongrois", "hongroise"),
    ("irlande", "ie", "irlandais", "irlandaise"),
    ("italie", "it", "italien", "italienne"),
    ("lettonie", "lv", "letton", "lettonne"),
    ("lituanie", "lt", "lituanien", "lituanienne"),
    ("luxembourg", "lu", "luxembourgeois", "luxembourgeoise"),
    ("malte", "mt", "maltais", "maltaise"),
    ("pays-bas", "nl", "neerlandais", "neerlandaise"),
    ("pologne", "pl", "polonais", "polonaise"),
    ("portugal", "pt", "portugais", "portugaise"),
    ("roumanie", "ro", "roumain", "roumaine"),
    ("slovaquie", "sk", "slovaque", "slovaque"),
    ("slovenie", "si", "slovene", "slovene"),
    ("suede", "se", "suedois", "suedoise"),
    ("tchequie", "cz", "tcheque", "tcheque"),
];

fn normaliser(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' => 'e',
            'à' | 'â' | 'ä' | 'À' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect::<String>()
        .to_lowercase()
        .replace(['\'', '’'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Vrai si la nationalité saisie (pays, code ISO ou adjectif) est celle d'un État membre de l'Union européenne.
/// Tout le reste, y compris ce qui n'est pas reconnu, est traité comme **pays tiers** : en cas de doute, on signale.
pub fn ressortissant_ue(nationalite: &str) -> bool {
    let n = normaliser(nationalite);
    let n = n
        .replace("pays bas", "pays-bas")
        .replace("republique tcheque", "tchequie")
        .replace("rep. tcheque", "tchequie");
    ETATS_UE
        .iter()
        .any(|(pays, iso, m, f)| n == *pays || n == *iso || n == *m || n == *f)
        || n == "el"
}

// ───────────────────────── Types ─────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct OppositionSaisie {
    /// `OST` ou `IST`.
    #[serde(rename = "type")]
    pub type_op: String,
    /// Date à laquelle la décision a été reçue (« décision reçue le »). Aucun autre détail n'est conservé.
    pub decision_le: NaiveDate,
    #[serde(default)]
    pub fin_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OppositionLevee {
    pub pose_id: Uuid,
    /// Jour de la levée ; aujourd'hui par défaut.
    #[serde(default)]
    pub levee_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct OppositionVue {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_op: String,
    pub decision_le: NaiveDate,
    pub fin_le: Option<NaiveDate>,
    pub levee_le: Option<NaiveDate>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PieceVueSaisie {
    pub type_piece: String,
    /// Jour où l'agent a vu la pièce ; aujourd'hui par défaut.
    #[serde(default)]
    pub vue_le: Option<NaiveDate>,
    /// Fin de validité de la pièce, si elle est lue : elle doit couvrir le retour.
    #[serde(default)]
    pub valable_jusqu_au: Option<NaiveDate>,
}

/// Copie conservée (seulement si l'établissement l'autorise).
#[derive(Debug, Clone)]
pub struct CopieSaisie {
    pub nom: String,
    pub contenu: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PieceVueLigne {
    pub id: Uuid,
    pub participant_id: Uuid,
    pub type_piece: String,
    pub vue_le: NaiveDate,
    pub valable_jusqu_au: Option<NaiveDate>,
    pub copie_conservee: bool,
    pub agent_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PiecesVuesEtat {
    pub copie_autorisee: bool,
    pub pieces: Vec<PieceVueLigne>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PrefectureSaisie {
    pub nationalite: String,
    #[serde(default)]
    pub titre_nature: Option<String>,
    #[serde(default)]
    pub titre_numero: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LignePrefecture {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub nationalite: String,
    pub titre_nature: Option<String>,
    pub titre_numero: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TransmissionPrefecture {
    pub transmis_le: NaiveDate,
    pub nb_eleves: i32,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierPrefecture {
    pub pays: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub jours_avant: i64,
    /// Seuil du signalement atteint (J-35) : le dossier est à préparer.
    pub a_preparer: bool,
    pub lignes: Vec<LignePrefecture>,
    /// Participants dont la nationalité n'est pas encore saisie : ils ne figurent pas dans la liste.
    pub nationalites_a_renseigner: i64,
    pub transmission: Option<TransmissionPrefecture>,
}

#[derive(FromRow)]
struct LigneBrute {
    participant_id: Uuid,
    nom: String,
    prenom: String,
    date_naissance: Option<NaiveDate>,
    nationalite: Option<String>,
    titre_nature: Option<String>,
    titre_numero: Option<String>,
}

// ───────────────────────── Aides ─────────────────────────

fn est_direction(acces: &Acces) -> bool {
    acces.a(Action::VoyagesValider) || acces.a(Action::VoyagesAutoriser)
}

/// Direction, ou secrétariat qui gère les participants : lecture et saisie du dossier préfecture (nationalité, titre).
fn droit_dossier(acces: &Acces) -> bool {
    est_direction(acces) || acces.a(Action::VoyagesParticipants)
}

async fn aujourdhui(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Dernier jour de la sortie, en date de Paris.
async fn jour_retour(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT (fin AT TIME ZONE 'Europe/Paris')::date FROM ent_sortie WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(sortie)
        .fetch_one(conn)
        .await
        .map_err(db)
}

async fn participant_de(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    participant: Uuid,
) -> Result<(Uuid, String), EntDbError> {
    sqlx::query_as("SELECT eleve_id, etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3")
        .bind(etab)
        .bind(sortie)
        .bind(participant)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

fn exiger_etranger(s: &SortieLigne) -> Result<(), EntDbError> {
    if s.destination == "etranger" {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "Cette démarche ne concerne que les sorties à l'étranger.",
        ))
    }
}

fn exiger_avant_depart(s: &SortieLigne) -> Result<(), EntDbError> {
    if ETATS_AVANT_DEPART.contains(&s.etat.as_str()) {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "Cette démarche se fait avant le départ.",
        ))
    }
}

/// Vrai si une opposition (OST ou IST) non levée de cet élève couvre la période de la sortie. Lu par le moteur d'exigences.
pub(crate) async fn opposition_active(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    sortie: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM ent_eleve_opposition_sortie p, ent_sortie s
             WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.action = 'posee'
               AND s.etablissement_id = $1 AND s.id = $3
               AND p.decision_le <= (s.fin AT TIME ZONE 'Europe/Paris')::date
               AND (p.fin_le IS NULL OR p.fin_le >= (s.debut AT TIME ZONE 'Europe/Paris')::date)
               AND NOT EXISTS (SELECT 1 FROM ent_eleve_opposition_sortie l
                                WHERE l.etablissement_id = p.etablissement_id AND l.pose_id = p.id AND l.action = 'levee'))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(sortie)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Crée les exigences V9 d'une sortie à l'étranger (pièce d'identité pour tous, AST pour les mineurs) et recalcule leur état.
/// Rend vrai si les exigences existent (sinon rien n'a été fait). Une sortie **facultative** sans campagne n'en reçoit pas :
/// un participant « prêt » sans autorisation de participation serait faux ; elles naissent à l'ouverture de la campagne.
pub(crate) async fn synchroniser_etranger(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
) -> Result<bool, EntDbError> {
    if s.destination != "etranger" {
        return Ok(false);
    }
    if s.nature == "facultative" {
        let campagne: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_sortie_campagne WHERE etablissement_id = $1 AND sortie_id = $2)")
            .bind(etab)
            .bind(s.id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        if !campagne {
            return Ok(false);
        }
    }
    sqlx::query(
        "INSERT INTO ent_sortie_exigence (id, etablissement_id, sortie_id, participant_id, code, bloquante)
         SELECT gen_random_uuid(), $1, $2, sp.id, $3, true
           FROM ent_sortie_participant sp
          WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2
            AND sp.etat NOT IN ('propose', 'liste_attente', 'desiste', 'retire', 'exclu_disciplinaire')
         ON CONFLICT (participant_id, code) DO NOTHING",
    )
    .bind(etab)
    .bind(s.id)
    .bind(PIECE_IDENTITE)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_sortie_exigence (id, etablissement_id, sortie_id, participant_id, code, bloquante)
         SELECT gen_random_uuid(), $1, $2, sp.id, $3, true
           FROM ent_sortie_participant sp JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
          WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2
            AND sp.etat NOT IN ('propose', 'liste_attente', 'desiste', 'retire', 'exclu_disciplinaire')
            AND NOT COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)
         ON CONFLICT (participant_id, code) DO NOTHING",
    )
    .bind(etab)
    .bind(s.id)
    .bind(AST)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    evaluer_pieces(conn, etab, s.id).await?;
    Ok(true)
}

/// Recalcule l'état des exigences V9 de la sortie d'après les pièces vues.
async fn evaluer_pieces(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<(), EntDbError> {
    let retour = jour_retour(conn, etab, sortie).await?;
    let vues: Vec<(Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT participant_id, type_piece, vue_le, valable_jusqu_au FROM ent_sortie_piece_vue
          WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY cree_le, id",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let exigences: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT id, participant_id, code, etat FROM ent_sortie_exigence
          WHERE etablissement_id = $1 AND sortie_id = $2 AND code IN ('piece_identite', 'autorisation_sortie_territoire')",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, participant, code, etat) in exigences {
        let pieces: Vec<PieceVue> = vues
            .iter()
            .filter(|v| v.0 == participant)
            .map(|v| (v.1.clone(), v.2, v.3))
            .collect();
        let nouveau = etat_piece(&code, &pieces, retour);
        if nouveau != etat {
            sqlx::query("UPDATE ent_sortie_exigence SET etat = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(nouveau)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
    }
    Ok(())
}

/// Pose l'état d'un participant et son fait d'historique (même écriture que le moteur d'exigences).
async fn poser_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Option<Uuid>,
    participant: Uuid,
    avant: &str,
    apres: &str,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_sortie_participant SET etat = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(participant)
        .bind(apres)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_sortie_participant_fait (id, etablissement_id, participant_id, acteur_user_id, type, etat_avant, etat_apres)
         VALUES ($1,$2,$3,$4,'etat',$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(participant)
    .bind(user)
    .bind(avant)
    .bind(apres)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Recalcule le blocage de cet élève dans toutes ses sorties à l'étranger encore à venir. Journal de sortie sans nom ni cause.
/// Rend le nombre de participants dont l'état a changé.
async fn reappliquer_eleve(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    eleve: Uuid,
) -> Result<usize, EntDbError> {
    let etab = a.etablissement_id;
    let cibles: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT s.id, sp.id FROM ent_sortie s
           JOIN ent_sortie_participant sp ON sp.etablissement_id = s.etablissement_id AND sp.sortie_id = s.id
          WHERE s.etablissement_id = $1 AND s.destination = 'etranger' AND sp.eleve_id = $2
            AND s.etat IN ('soumise','a_completer','preparation','a_signer','budget_a_valider','vote','a_autoriser','ouverte','prete')
            AND sp.etat IN ('inscrit', 'pret', 'bloque')
          ORDER BY s.debut, s.id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut changes = 0;
    for (sortie, participant) in cibles {
        let s: SortieLigne =
            sqlx::query_as("SELECT * FROM ent_sortie WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(sortie)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        synchroniser_etranger(conn, etab, &s).await?;
        let avant: String = sqlx::query_scalar(
            "SELECT etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(participant)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let a_des_exigences: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_sortie_exigence WHERE etablissement_id = $1 AND participant_id = $2)")
                .bind(etab)
                .bind(participant)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        if a_des_exigences {
            crate::voyages_exigences_repo::recalculer(conn, etab, Some(a.user_id), &s, participant)
                .await?;
        } else {
            // Sortie facultative sans campagne : aucune exigence ne dit si l'élève est prêt, on ne touche qu'au blocage.
            let ost = opposition_active(conn, etab, eleve, sortie).await?;
            if ost && avant != "bloque" {
                poser_etat(conn, etab, Some(a.user_id), participant, &avant, "bloque").await?;
            } else if !ost && avant == "bloque" {
                let precedent: Option<String> = sqlx::query_scalar::<_, Option<String>>(
                    "SELECT etat_avant FROM ent_sortie_participant_fait
                      WHERE etablissement_id = $1 AND participant_id = $2 AND type = 'etat' AND etat_apres = 'bloque'
                      ORDER BY a DESC, id DESC LIMIT 1",
                )
                .bind(etab)
                .bind(participant)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?
                .flatten();
                let retour = match precedent.as_deref() {
                    Some("pret") => "pret",
                    _ => "inscrit",
                };
                poser_etat(conn, etab, Some(a.user_id), participant, "bloque", retour).await?;
            }
        }
        let apres: String = sqlx::query_scalar(
            "SELECT etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(participant)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if apres != avant && (apres == "bloque" || avant == "bloque") {
            changes += 1;
            // Ni nom, ni cause : « bloqué » ou « débloqué », rien d'autre.
            journaliser(
                conn,
                a,
                sortie,
                Fait::simple(if apres == "bloque" {
                    "participant_bloque"
                } else {
                    "participant_debloque"
                }),
            )
            .await?;
        }
    }
    Ok(changes)
}

async fn oppositions_de(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<OppositionVue>, EntDbError> {
    sqlx::query_as(
        "SELECT p.id, p.type AS type_op, p.decision_le, p.fin_le, l.levee_le, p.cree_le
           FROM ent_eleve_opposition_sortie p
           LEFT JOIN ent_eleve_opposition_sortie l
             ON l.etablissement_id = p.etablissement_id AND l.pose_id = p.id AND l.action = 'levee'
          WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.action = 'posee'
          ORDER BY p.decision_le DESC, p.cree_le DESC, p.id LIMIT 50",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

// ───────────────────────── OST / IST (VOY-198) ─────────────────────────

impl PgEnt {
    /// Enregistre une OST ou une IST pour l'élève du participant : direction seule. Le blocage des sorties à l'étranger
    /// concernées est recalculé dans la même transaction.
    pub async fn voyage_opposition_poser(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        saisie: OppositionSaisie,
    ) -> Result<Vec<OppositionVue>, EntDbError> {
        if !type_opposition_valide(&saisie.type_op) {
            return Err(invalide());
        }
        if saisie.fin_le.is_some_and(|f| f < saisie.decision_le) {
            return Err(refus(
                RefusMetier::Invalide,
                "La fin de l'opposition ne peut pas précéder la décision.",
            ));
        }
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !est_direction(&acces) {
            return Err(interdit());
        }
        let (eleve, _) = participant_de(&mut t, a.etablissement_id, id, participant).await?;
        if saisie.decision_le > aujourdhui(&mut t, a.etablissement_id).await? {
            return Err(refus(
                RefusMetier::Invalide,
                "La décision n'est pas reçue dans le futur.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_eleve_opposition_sortie (id, etablissement_id, eleve_id, action, type, decision_le, fin_le, cree_par_user_id)
             VALUES ($1,$2,$3,'posee',$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(eleve)
        .bind(&saisie.type_op)
        .bind(saisie.decision_le)
        .bind(saisie.fin_le)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        reappliquer_eleve(&mut t, a, eleve).await?;
        let v = oppositions_de(&mut t, a.etablissement_id, eleve).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Lève une opposition (décision de levée reçue) : le blocage est recalculé.
    pub async fn voyage_opposition_lever(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        levee: OppositionLevee,
    ) -> Result<Vec<OppositionVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !est_direction(&acces) {
            return Err(interdit());
        }
        let (eleve, _) = participant_de(&mut t, a.etablissement_id, id, participant).await?;
        let jour = aujourdhui(&mut t, a.etablissement_id).await?;
        let levee_le = levee.levee_le.unwrap_or(jour);
        if levee_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La levée n'est pas datée dans le futur.",
            ));
        }
        let pose: Option<(NaiveDate,)> = sqlx::query_as(
            "SELECT p.decision_le FROM ent_eleve_opposition_sortie p
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.eleve_id = $3 AND p.action = 'posee'
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_opposition_sortie l
                                 WHERE l.etablissement_id = p.etablissement_id AND l.pose_id = p.id AND l.action = 'levee')",
        )
        .bind(a.etablissement_id)
        .bind(levee.pose_id)
        .bind(eleve)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some((decision_le,)) = pose else {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucune opposition en cours à lever.",
            ));
        };
        if levee_le < decision_le {
            return Err(refus(
                RefusMetier::Invalide,
                "La levée ne peut pas précéder la décision.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_eleve_opposition_sortie (id, etablissement_id, eleve_id, action, pose_id, levee_le, cree_par_user_id)
             VALUES ($1,$2,$3,'levee',$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(eleve)
        .bind(levee.pose_id)
        .bind(levee_le)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        reappliquer_eleve(&mut t, a, eleve).await?;
        let v = oppositions_de(&mut t, a.etablissement_id, eleve).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Oppositions de l'élève du participant : la direction seule lit la cause d'un blocage.
    pub async fn voyage_oppositions(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
    ) -> Result<Vec<OppositionVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !est_direction(&acces) {
            return Err(interdit());
        }
        let (eleve, _) = participant_de(&mut t, a.etablissement_id, id, participant).await?;
        let v = oppositions_de(&mut t, a.etablissement_id, eleve).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }
}

// ───────────────────────── Pièces vues (VOY-199) ─────────────────────────

/// Pièce « technique » qui porte les copies déposées par un agent : retirée de la page des familles dès sa création (jamais
/// demandée à une famille), mais reconnue par la purge `copies_identite`. Une par **type** de pièce : la copie de l'AST ou de la
/// pièce du signataire ne remplace pas celle de la pièce d'identité de l'élève.
async fn piece_technique(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    type_piece: &str,
    user: Uuid,
) -> Result<Uuid, EntDbError> {
    let existante: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_sortie_piece_demandee WHERE etablissement_id = $1 AND sortie_id = $2 AND consigne = 'agent:copie:' || $3 LIMIT 1",
    )
    .bind(etab)
    .bind(sortie)
    .bind(type_piece)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(id) = existante {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_sortie_piece_demandee (id, etablissement_id, sortie_id, libelle, consigne, retiree_le, cree_par_user_id)
         VALUES ($1,$2,$3,'Copie de pièce conservée par un agent','agent:copie:' || $5, now(), $4)",
    )
    .bind(id)
    .bind(etab)
    .bind(sortie)
    .bind(user)
    .bind(type_piece)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(id)
}

impl PgEnt {
    async fn copie_identite_autorisee(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
    ) -> Result<bool, EntDbError> {
        crate::structure_etab::structure::booleen(conn, etab, "voyages.copie_identite_conservee")
            .await
    }

    /// VOY-199 : note qu'une pièce a été **vue** (type, jour, agent). Aucune copie sauf réglage de l'établissement.
    pub async fn voyage_piece_vue_noter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        saisie: PieceVueSaisie,
        copie: Option<CopieSaisie>,
    ) -> Result<PiecesVuesEtat, EntDbError> {
        if !type_piece_valide(&saisie.type_piece) {
            return Err(invalide());
        }
        let etab = a.etablissement_id;
        // Premier temps : droits, état, réglage et fichier, avant d'écrire quoi que ce soit au magasin.
        let valide = match &copie {
            None => None,
            Some(c) => {
                let refuse = || {
                    refus(
                        RefusMetier::Invalide,
                        "Fichier refusé : PDF, JPEG ou PNG, de taille raisonnable.",
                    )
                };
                let v = self
                    .politique_fichiers()
                    .valider(UsageFichier::Document, &c.nom, None, &c.contenu)
                    .map_err(|_| refuse())?;
                if !matches!(v.mime, "application/pdf" | "image/jpeg" | "image/png") {
                    return Err(refuse());
                }
                Some((v.mime, v.extension, v.nom))
            }
        };
        {
            let mut t = tx(self, a).await?;
            let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
            if !acces.gere(Action::VoyagesParticipants) {
                return Err(interdit());
            }
            exiger_etranger(&s)?;
            exiger_avant_depart(&s)?;
            participant_de(&mut t, etab, id, participant).await?;
            if copie.is_some() && !self.copie_identite_autorisee(&mut t, etab).await? {
                return Err(refus(
                    RefusMetier::Conflit,
                    "L'établissement ne conserve pas de copie des pièces d'identité.",
                ));
            }
            t.commit().await.map_err(db)?;
        }
        let objet = match (&copie, &valide) {
            (Some(c), Some((_, ext, _))) => {
                let cle = ObjectStore::key_for(etab, "sortie_piece_agent", Uuid::new_v4(), ext);
                Some((cle.clone(), self.objet_put(&cle, &c.contenu).await?))
            }
            _ => None,
        };
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.gere(Action::VoyagesParticipants) {
            return Err(interdit());
        }
        let (_, etat_participant) = participant_de(&mut t, etab, id, participant).await?;
        if matches!(
            etat_participant.as_str(),
            "propose" | "liste_attente" | "desiste" | "retire" | "exclu_disciplinaire"
        ) {
            return Err(refus(RefusMetier::Conflit, "Ce participant ne part pas."));
        }
        let jour = aujourdhui(&mut t, etab).await?;
        let vue_le = saisie.vue_le.unwrap_or(jour);
        if vue_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La pièce n'est pas vue dans le futur.",
            ));
        }
        if saisie.valable_jusqu_au.is_some_and(|d| d < vue_le) {
            return Err(refus(
                RefusMetier::Invalide,
                "La pièce vue est déjà périmée.",
            ));
        }
        let mut ancien: Option<String> = None;
        if let (Some((cle, info)), Some((mime, _, nom))) = (&objet, &valide) {
            crate::objets::enregistrer_objet(&mut *t, etab, info, Some(*mime)).await?;
            let piece = piece_technique(&mut t, etab, id, &saisie.type_piece, a.user_id).await?;
            ancien = sqlx::query_scalar(
                "SELECT cle_objet FROM ent_sortie_piece_depot WHERE etablissement_id = $1 AND piece_id = $2 AND participant_id = $3 FOR UPDATE",
            )
            .bind(etab)
            .bind(piece)
            .bind(participant)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            let nom_propre: String = nom.chars().filter(|c| !c.is_control()).take(200).collect();
            sqlx::query(
                "INSERT INTO ent_sortie_piece_depot (id, etablissement_id, piece_id, participant_id, cle_objet, nom, mime, taille, sha256, depose_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
                 ON CONFLICT (piece_id, participant_id) DO UPDATE SET cle_objet = $5, nom = $6, mime = $7, taille = $8, sha256 = $9,
                    depose_par_user_id = $10, depose_le = now()",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(piece)
            .bind(participant)
            .bind(cle)
            .bind(if nom_propre.is_empty() { "piece".to_string() } else { nom_propre })
            .bind(*mime)
            .bind(copie.as_ref().map_or(0, |c| c.contenu.len()) as i32)
            .bind(&info.sha256)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "INSERT INTO ent_sortie_piece_vue (id, etablissement_id, sortie_id, participant_id, type_piece, vue_le, valable_jusqu_au, copie_conservee, agent_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(participant)
        .bind(&saisie.type_piece)
        .bind(vue_le)
        .bind(saisie.valable_jusqu_au)
        .bind(objet.is_some())
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        // L'exigence passe à « remplie » dès la saisie ; l'état du participant suit.
        if synchroniser_etranger(&mut t, etab, &s).await? {
            crate::voyages_exigences_repo::recalculer(
                &mut t,
                etab,
                Some(a.user_id),
                &s,
                participant,
            )
            .await?;
        }
        journaliser(&mut t, a, id, Fait::simple("piece_identite_vue")).await?;
        let etat = pieces_vues_tx(self, &mut t, etab, id).await?;
        t.commit().await.map_err(db)?;
        if let Some(ancien) = ancien {
            if self.objet_supprimer(&ancien).await.is_ok() {
                let mut t = tx(self, a).await?;
                crate::objets::marquer_objet_supprime(&mut *t, etab, &ancien).await?;
                t.commit().await.map_err(db)?;
            }
        }
        Ok(etat)
    }

    /// Pièces vues de la sortie (aucun contenu, jamais de copie dans cette réponse).
    pub async fn voyage_pieces_vues(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<PiecesVuesEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.gere(Action::VoyagesParticipants) || est_direction(&acces)) {
            return Err(interdit());
        }
        let v = pieces_vues_tx(self, &mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Relecture de la copie d'une pièce d'identité conservée (réglage de l'établissement) : **direction seulement**, chaque lecture est
    /// tracée au journal de la sortie (auteur et jour, jamais le nom de l'élève ni le contenu). `(nom, mime, octets)`.
    pub async fn voyage_copie_identite_contenu(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        type_piece: &str,
    ) -> Result<(String, String, Vec<u8>), EntDbError> {
        if !type_piece_valide(type_piece) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !est_direction(&acces) {
            return Err(interdit());
        }
        let (cle, nom, mime, sha): (String, String, String, String) = sqlx::query_as(
            "SELECT d.cle_objet, d.nom, d.mime, d.sha256 FROM ent_sortie_piece_depot d
               JOIN ent_sortie_piece_demandee p ON p.etablissement_id = d.etablissement_id AND p.id = d.piece_id
              WHERE d.etablissement_id = $1 AND p.sortie_id = $2 AND p.consigne = 'agent:copie:' || $4 AND d.participant_id = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(participant)
        .bind(type_piece)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        journaliser(&mut t, a, id, Fait::simple("copie_identite_consultee")).await?;
        t.commit().await.map_err(db)?;
        let octets = self
            .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
            .await?;
        Ok((nom, mime, octets))
    }
}

async fn pieces_vues_tx(
    e: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<PiecesVuesEtat, EntDbError> {
    let pieces: Vec<PieceVueLigne> = sqlx::query_as(
        "SELECT id, participant_id, type_piece, vue_le, valable_jusqu_au, copie_conservee, agent_user_id, cree_le
           FROM ent_sortie_piece_vue WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY cree_le DESC, id LIMIT 2000",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let copie_autorisee = e.copie_identite_autorisee(conn, etab).await?;
    Ok(PiecesVuesEtat {
        copie_autorisee,
        pieces,
    })
}

// ───────────────────────── AST pré-remplie (VOY-237) ─────────────────────────

fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

const A_COMPLETER: &str = "……………………………………";

/// Blocs du document « préparé ». Aucune donnée de santé ; tout ce qui manque est laissé à compléter.
#[allow(clippy::too_many_arguments)] // un champ du formulaire par argument : les regrouper n'apporterait rien de lisible
pub fn ast_blocs(
    etablissement: &str,
    sortie_titre: &str,
    destination: &str,
    debut: NaiveDate,
    fin: NaiveDate,
    nom: &str,
    prenom: &str,
    naissance: Option<NaiveDate>,
) -> Vec<Bloc> {
    let ligne = |g: &str, d: String| Bloc::Ligne {
        gauche: g.to_string(),
        droite: d,
        gras: false,
    };
    vec![
        Bloc::Titre("Autorisation de sortie du territoire".into()),
        Bloc::SousTitre("Document préparé".into()),
        Bloc::Paragraphe(
            "Ce document est préparé par l'établissement pour faciliter la démarche. Il ne remplace pas le formulaire officiel \
             d'autorisation de sortie du territoire : les informations ci-dessous sont à reporter sur le formulaire officiel, \
             à compléter et à signer par un titulaire de l'autorité parentale."
                .into(),
        ),
        Bloc::Espace,
        Bloc::SousTitre("Le mineur".into()),
        ligne("Nom", nom.to_string()),
        ligne("Prénom", prenom.to_string()),
        ligne("Date de naissance", naissance.map_or_else(|| A_COMPLETER.to_string(), date_fr)),
        ligne("Lieu de naissance", A_COMPLETER.into()),
        Bloc::Espace,
        Bloc::SousTitre("Le voyage".into()),
        ligne("Établissement", etablissement.to_string()),
        ligne("Sortie", sortie_titre.to_string()),
        ligne("Destination", destination.to_string()),
        ligne("Dates", format!("du {} au {}", date_fr(debut), date_fr(fin))),
        Bloc::Espace,
        Bloc::SousTitre("Le titulaire de l'autorité parentale (à compléter)".into()),
        ligne("Nom et prénom", A_COMPLETER.into()),
        ligne("Qualité (père, mère, tuteur)", A_COMPLETER.into()),
        ligne("Adresse", A_COMPLETER.into()),
        ligne("Téléphone", A_COMPLETER.into()),
        Bloc::Espace,
        Bloc::Paragraphe(
            "À joindre : la copie lisible de la pièce d'identité du signataire (carte d'identité ou passeport, valide ou périmé \
             depuis moins de cinq ans). L'autorisation est valable un an au plus."
                .into(),
        ),
        Bloc::Espace,
        ligne("Fait à, le", A_COMPLETER.into()),
        ligne("Signature du titulaire", A_COMPLETER.into()),
    ]
}

#[derive(FromRow)]
struct EleveAst {
    nom: String,
    prenom: String,
    date_naissance: Option<NaiveDate>,
    majeur: bool,
}

impl PgEnt {
    /// Rend le PDF préparé d'un participant mineur. Aucune écriture hors le journal de la sortie.
    async fn ast_rendre(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        s: &SortieLigne,
        participant: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        exiger_etranger(s)?;
        let e: EleveAst = sqlx::query_as(
            "SELECT e.nom, e.prenom, e.date_naissance,
                    COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false) AS majeur
               FROM ent_sortie_participant sp JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
              WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.id = $3
                AND sp.etat IN ('inscrit', 'pret', 'bloque', 'parti')",
        )
        .bind(etab)
        .bind(s.id)
        .bind(participant)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if e.majeur {
            return Err(refus(
                RefusMetier::Conflit,
                "L'autorisation de sortie du territoire ne concerne que les mineurs.",
            ));
        }
        let etablissement = crate::voyages_prestataires_repo::nom_etablissement(conn, etab).await?;
        let destination = match (&s.destination_libelle, &s.pays) {
            (Some(l), Some(p)) => format!("{l} ({p})"),
            (Some(l), None) => l.clone(),
            (None, Some(p)) => p.clone(),
            (None, None) => A_COMPLETER.to_string(),
        };
        let blocs = ast_blocs(
            &etablissement,
            &s.titre,
            &destination,
            domain_eleve::horloge::date_paris(s.debut),
            domain_eleve::horloge::date_paris(s.fin),
            &e.nom,
            &e.prenom,
            e.date_naissance,
        );
        Ok((
            "autorisation-sortie-territoire.pdf".to_string(),
            rendre(&etablissement, &blocs),
        ))
    }

    /// VOY-237 : AST préparée, côté gestion (porteur, participants, direction).
    pub async fn voyage_ast_preparee(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.gere(Action::VoyagesParticipants) || est_direction(&acces)) {
            return Err(interdit());
        }
        let r = self
            .ast_rendre(&mut t, a.etablissement_id, &s, participant)
            .await?;
        journaliser(&mut t, a, id, Fait::simple("ast_preparee")).await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }

    /// VOY-237 : AST préparée pour la famille, après contrôle des droits sur l'enfant (titulaire avec autorité parentale).
    pub async fn voyage_famille_ast(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        crate::voyages_familles::mon_enfant(&mut t, a, id, participant).await?;
        let s: SortieLigne =
            sqlx::query_as("SELECT * FROM ent_sortie WHERE etablissement_id = $1 AND id = $2")
                .bind(a.etablissement_id)
                .bind(id)
                .fetch_optional(&mut *t)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        let r = self
            .ast_rendre(&mut t, a.etablissement_id, &s, participant)
            .await?;
        // La famille ne laisse pas de nom dans le journal de la sortie lu par l'organisateur.
        journaliser_par(
            &mut t,
            a.etablissement_id,
            None,
            id,
            Fait::simple("ast_preparee"),
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }
}

// ───────────────────────── Dossier préfecture (VOY-235) ─────────────────────────

async fn dossier_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
) -> Result<DossierPrefecture, EntDbError> {
    let brutes: Vec<LigneBrute> = sqlx::query_as(&format!(
        "SELECT sp.id AS participant_id, e.nom, e.prenom, e.date_naissance, l.nationalite, l.titre_nature, l.titre_numero
           FROM ent_sortie_participant sp
           JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
           LEFT JOIN ent_sortie_prefecture_ligne l ON l.etablissement_id = sp.etablissement_id AND l.participant_id = sp.id
          WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat IN {ETATS_PARTICIPANT_ACTIF}
          ORDER BY e.nom, e.prenom, sp.id"
    ))
    .bind(etab)
    .bind(s.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let a_renseigner = brutes.iter().filter(|b| b.nationalite.is_none()).count() as i64;
    let lignes: Vec<LignePrefecture> = brutes
        .into_iter()
        .filter_map(|b| {
            let nat = b.nationalite?;
            (!ressortissant_ue(&nat)).then_some(LignePrefecture {
                participant_id: b.participant_id,
                nom: b.nom,
                prenom: b.prenom,
                date_naissance: b.date_naissance,
                nationalite: nat,
                titre_nature: b.titre_nature,
                titre_numero: b.titre_numero,
            })
        })
        .collect();
    let transmission: Option<TransmissionPrefecture> = sqlx::query_as(
        "SELECT transmis_le, nb_eleves, cree_le FROM ent_sortie_prefecture_transmission
          WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY cree_le DESC, id DESC LIMIT 1",
    )
    .bind(etab)
    .bind(s.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let jour = aujourdhui(conn, etab).await?;
    let depart: NaiveDate = jour_depart(conn, etab, s.id).await?;
    let jours_avant = (depart - jour).num_days();
    Ok(DossierPrefecture {
        pays: s.pays.clone(),
        debut: s.debut,
        fin: s.fin,
        jours_avant,
        a_preparer: (0..=JOURS_PREFECTURE).contains(&jours_avant) && transmission.is_none(),
        lignes,
        nationalites_a_renseigner: a_renseigner,
        transmission,
    })
}

async fn jour_depart(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT (debut AT TIME ZONE 'Europe/Paris')::date FROM ent_sortie WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(sortie)
        .fetch_one(conn)
        .await
        .map_err(db)
}

impl PgEnt {
    /// Saisie du minimum nécessaire à la liste : nationalité (et titre de séjour si connu), pour ce participant et cette sortie.
    pub async fn voyage_prefecture_saisir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        saisie: PrefectureSaisie,
    ) -> Result<DossierPrefecture, EntDbError> {
        let nationalite = texte(&saisie.nationalite, 80)?;
        if nationalite.chars().count() < 2 {
            return Err(invalide());
        }
        let nature = texte_opt(saisie.titre_nature.as_deref(), 20)?;
        let numero = texte_opt(saisie.titre_numero.as_deref(), 40)?;
        if nature.as_deref().is_some_and(|n| !nature_titre_valide(n))
            || nature.is_some() != numero.is_some()
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Le titre se saisit avec sa nature et son numéro, ou pas du tout.",
            ));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !droit_dossier(&acces) {
            return Err(interdit());
        }
        exiger_etranger(&s)?;
        exiger_avant_depart(&s)?;
        let (_, etat) = participant_de(&mut t, a.etablissement_id, id, participant).await?;
        if matches!(
            etat.as_str(),
            "propose" | "liste_attente" | "desiste" | "retire" | "exclu_disciplinaire"
        ) {
            return Err(refus(RefusMetier::Conflit, "Ce participant ne part pas."));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_prefecture_ligne (id, etablissement_id, sortie_id, participant_id, nationalite, titre_nature, titre_numero, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
             ON CONFLICT (participant_id) DO UPDATE SET nationalite = $5, titre_nature = $6, titre_numero = $7,
                modifie_le = now(), modifie_par_user_id = $8",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(participant)
        .bind(&nationalite)
        .bind(&nature)
        .bind(&numero)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        // Ni nationalité ni numéro dans le journal.
        journaliser(&mut t, a, id, Fait::simple("prefecture_donnees_saisies")).await?;
        let d = dossier_tx(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Efface la saisie d'un participant (erreur de saisie, élève retiré de la liste).
    pub async fn voyage_prefecture_effacer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
    ) -> Result<DossierPrefecture, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !droit_dossier(&acces) {
            return Err(interdit());
        }
        exiger_etranger(&s)?;
        let n = sqlx::query("DELETE FROM ent_sortie_prefecture_ligne WHERE etablissement_id = $1 AND sortie_id = $2 AND participant_id = $3")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(participant)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(&mut t, a, id, Fait::simple("prefecture_donnees_effacees")).await?;
        let d = dossier_tx(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le dossier préfecture (JSON) : direction et secrétariat des participants.
    pub async fn voyage_prefecture(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<DossierPrefecture, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !droit_dossier(&acces) {
            return Err(interdit());
        }
        exiger_etranger(&s)?;
        let d = dossier_tx(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le dossier préfecture en PDF simple (liste collective). Export tracé au journal, sans nom. Direction seule : un export
    /// sort la liste nominative des élèves de pays tiers hors de l'application.
    pub async fn voyage_prefecture_pdf(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !est_direction(&acces) {
            return Err(interdit());
        }
        exiger_etranger(&s)?;
        let d = dossier_tx(&mut t, a.etablissement_id, &s).await?;
        let etablissement =
            crate::voyages_prestataires_repo::nom_etablissement(&mut t, a.etablissement_id).await?;
        let mut blocs = vec![
            Bloc::Titre("Liste des élèves ressortissants de pays tiers".into()),
            Bloc::Paragraphe(format!(
                "{etablissement} — voyage « {} » du {} au {}{}.",
                s.titre,
                date_fr(domain_eleve::horloge::date_paris(s.debut)),
                date_fr(domain_eleve::horloge::date_paris(s.fin)),
                s.pays.as_deref().map(|p| format!(", destination : {p}")).unwrap_or_default(),
            )),
            Bloc::Paragraphe(
                "Liste collective préparée à partir des seules données nécessaires. Document de travail à vérifier avant transmission : \
                 la transmission à la préfecture est un geste de la direction."
                    .into(),
            ),
            Bloc::Espace,
        ];
        for (i, l) in d.lignes.iter().enumerate() {
            let titre = match (&l.titre_nature, &l.titre_numero) {
                (Some(n), Some(num)) => format!(" — {} n° {}", libelle_titre(n), num),
                _ => String::new(),
            };
            blocs.push(Bloc::Ligne {
                gauche: format!(
                    "{}. {} {} — né(e) le {}",
                    i + 1,
                    l.nom.to_uppercase(),
                    l.prenom,
                    l.date_naissance
                        .map_or_else(|| "à compléter".to_string(), date_fr)
                ),
                droite: format!("{}{}", l.nationalite, titre),
                gras: false,
            });
        }
        if d.lignes.is_empty() {
            blocs.push(Bloc::Paragraphe(
                "Aucun élève de pays tiers n'est enregistré pour ce voyage.".into(),
            ));
        }
        if d.nationalites_a_renseigner > 0 {
            blocs.push(Bloc::Espace);
            blocs.push(Bloc::Paragraphe(format!(
                "Attention : {} participant(s) n'ont pas de nationalité saisie et ne figurent pas dans cette liste.",
                d.nationalites_a_renseigner
            )));
        }
        let pdf = rendre(&etablissement, &blocs);
        journaliser(&mut t, a, id, Fait::simple("prefecture_exportee")).await?;
        t.commit().await.map_err(db)?;
        Ok(("liste-prefecture.pdf".to_string(), pdf))
    }

    /// « Transmis à la préfecture le » : geste humain de la direction, en ajout seul. Rien n'est jamais envoyé automatiquement.
    pub async fn voyage_prefecture_transmettre(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        transmis_le: Option<NaiveDate>,
    ) -> Result<DossierPrefecture, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !est_direction(&acces) {
            return Err(interdit());
        }
        exiger_etranger(&s)?;
        let jour = aujourdhui(&mut t, a.etablissement_id).await?;
        let transmis_le = transmis_le.unwrap_or(jour);
        if transmis_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La transmission n'est pas datée dans le futur.",
            ));
        }
        let avant = dossier_tx(&mut t, a.etablissement_id, &s).await?;
        sqlx::query(
            "INSERT INTO ent_sortie_prefecture_transmission (id, etablissement_id, sortie_id, transmis_le, nb_eleves, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(transmis_le)
        .bind(avant.lignes.len() as i32)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait::simple("prefecture_transmise")).await?;
        let d = dossier_tx(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(d)
    }
}

fn libelle_titre(n: &str) -> &'static str {
    match n {
        "titre_sejour" => "titre de séjour",
        "visa" => "visa",
        "recepisse" => "récépissé",
        _ => "titre",
    }
}

// ───────────────────────── Purge avec la catégorie « dossier » ─────────────────────────

/// Détruit, avec la catégorie `dossier` (`voyages_conservation.rs`), les données propres à ce lot : nationalité et titre de séjour
/// du dossier préfecture, pièces vues. Les copies conservées ne sont pas ici : elles vivent dans `ent_sortie_piece_depot` et
/// partent avec la catégorie `copies_identite`. La trace « transmis le » (sans donnée d'élève) et les oppositions (par élève, pas
/// par sortie) restent. Rend le nombre de lignes détruites.
pub(crate) async fn purger_dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    jours: i32,
) -> Result<i64, EntDbError> {
    // Requêtes écrites en entier : la garde des écritures financières doit pouvoir lire la table visée.
    const PURGES: [&str; 2] = [
        "DELETE FROM ent_sortie_prefecture_ligne x USING ent_sortie s, ent_annee_scolaire an
          WHERE x.etablissement_id = $1 AND s.etablissement_id = x.etablissement_id AND s.id = x.sortie_id
            AND an.id = s.annee_id AND s.etat IN ('close','refusee','annulee') AND an.date_fin + $2::int < ent_aujourdhui_etab($1)",
        "DELETE FROM ent_sortie_piece_vue x USING ent_sortie s, ent_annee_scolaire an
          WHERE x.etablissement_id = $1 AND s.etablissement_id = x.etablissement_id AND s.id = x.sortie_id
            AND an.id = s.annee_id AND s.etat IN ('close','refusee','annulee') AND an.date_fin + $2::int < ent_aujourdhui_etab($1)",
    ];
    let mut total = 0i64;
    for sql in PURGES {
        let n = sqlx::query(sql)
            .bind(etab)
            .bind(jours)
            .execute(&mut *conn)
            .await
            .map_err(db)?
            .rows_affected();
        total += n as i64;
    }
    Ok(total)
}

// ───────────────────────── Signalement J-35 ─────────────────────────

/// Signale une seule fois par sortie que le dossier préfecture est à préparer : le porteur (rappel de l'organisateur) et la
/// direction (`voyages.autoriser`). Rien aux familles. Appelé par `voyages_rappels_traiter` dans sa transaction.
/// Condition : sortie à l'étranger avant le départ, à J-35 ou moins, pas encore transmise, et au moins un participant de pays
/// tiers ou sans nationalité saisie.
pub(crate) async fn rappels_prefecture(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Vec<MetierEvent>, EntDbError> {
    let sorties: Vec<(Uuid, i32)> = sqlx::query_as(
        "SELECT s.id, ((s.debut AT TIME ZONE 'Europe/Paris')::date - ($2::timestamptz AT TIME ZONE 'Europe/Paris')::date)
           FROM ent_sortie s
          WHERE s.etablissement_id = $1 AND s.destination = 'etranger'
            AND s.etat IN ('soumise','a_completer','preparation','a_signer','budget_a_valider','vote','a_autoriser','ouverte','prete')
            AND (s.debut AT TIME ZONE 'Europe/Paris')::date >= ($2::timestamptz AT TIME ZONE 'Europe/Paris')::date
            AND ((s.debut AT TIME ZONE 'Europe/Paris')::date - ($2::timestamptz AT TIME ZONE 'Europe/Paris')::date) <= $3
            AND NOT EXISTS (SELECT 1 FROM ent_sortie_prefecture_transmission x WHERE x.etablissement_id = s.etablissement_id AND x.sortie_id = s.id)
            AND NOT EXISTS (SELECT 1 FROM ent_sortie_rappel r WHERE r.etablissement_id = s.etablissement_id AND r.sortie_id = s.id AND r.code = 'dossier_prefecture')
          ORDER BY s.debut, s.id",
    )
    .bind(etab)
    .bind(maintenant)
    .bind(JOURS_PREFECTURE as i32)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut events = Vec::new();
    for (sortie, jours) in sorties {
        let nationalites: Vec<Option<String>> = sqlx::query_scalar(&format!(
            "SELECT l.nationalite FROM ent_sortie_participant sp
               LEFT JOIN ent_sortie_prefecture_ligne l ON l.etablissement_id = sp.etablissement_id AND l.participant_id = sp.id
              WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat IN {ETATS_PARTICIPANT_ACTIF}"
        ))
        .bind(etab)
        .bind(sortie)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let a_signaler = nationalites
            .iter()
            .any(|n| n.as_deref().is_none_or(|n| !ressortissant_ue(n)));
        if !a_signaler {
            continue;
        }
        let cree: Option<(Uuid,)> = sqlx::query_as(
            "INSERT INTO ent_sortie_rappel (id, etablissement_id, sortie_id, code, jour, jours_avant)
             VALUES ($1, $2, $3, 'dossier_prefecture', ($4::timestamptz AT TIME ZONE 'Europe/Paris')::date, $5)
             ON CONFLICT (sortie_id, code) DO NOTHING
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(sortie)
        .bind(maintenant)
        .bind(jours)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if cree.is_none() {
            continue;
        }
        for type_name in [
            "voyages.rappel_organisateur",
            "voyages.dossier_prefecture_signale",
        ] {
            let ev = conn
                .publier(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: type_name.to_string(),
                    aggregate: AggregateKind::Voyage,
                    aggregate_id: sortie,
                    eleve_id: None,
                    payload: json!({ "code": "dossier_prefecture", "jours_avant": jours }),
                    actor_user_id: None,
                })
                .await?;
            events.push(ev);
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, m, d).unwrap()
    }

    #[test]
    fn opposition_active_sur_la_periode_et_jamais_si_levee() {
        // Décision reçue avant la fin, sans fin : active.
        assert!(opposition_couvre(j(1, 10), None, false, j(4, 1), j(4, 8)));
        // Décision reçue après le retour : sans effet sur cette sortie.
        assert!(!opposition_couvre(j(4, 20), None, false, j(4, 1), j(4, 8)));
        // Fin avant le départ : terminée.
        assert!(!opposition_couvre(
            j(1, 10),
            Some(j(3, 31)),
            false,
            j(4, 1),
            j(4, 8)
        ));
        // Fin le jour du départ : encore active ce jour-là.
        assert!(opposition_couvre(
            j(1, 10),
            Some(j(4, 1)),
            false,
            j(4, 1),
            j(4, 8)
        ));
        // Levée : plus de blocage.
        assert!(!opposition_couvre(j(1, 10), None, true, j(4, 1), j(4, 8)));
    }

    #[test]
    fn etat_de_la_piece_d_identite() {
        let retour = j(4, 8);
        assert_eq!(etat_piece(PIECE_IDENTITE, &[], retour), "attendue");
        assert_eq!(
            etat_piece(PIECE_IDENTITE, &[("cni".into(), j(2, 1), None)], retour),
            "remplie"
        );
        assert_eq!(
            etat_piece(
                PIECE_IDENTITE,
                &[("passeport".into(), j(2, 1), Some(j(4, 8)))],
                retour
            ),
            "remplie"
        );
        // Périmée avant le retour (CV-23) : vue mais à revoir.
        assert_eq!(
            etat_piece(
                PIECE_IDENTITE,
                &[("cni".into(), j(2, 1), Some(j(4, 7)))],
                retour
            ),
            "a_revoir"
        );
        // Un titre de séjour seul ne tient pas lieu de pièce d'identité.
        assert_eq!(
            etat_piece(
                PIECE_IDENTITE,
                &[("titre_sejour".into(), j(2, 1), None)],
                retour
            ),
            "attendue"
        );
        // Une pièce périmée puis une valable : remplie.
        let deux = [
            ("cni".into(), j(2, 1), Some(j(3, 1))),
            ("passeport".into(), j(2, 5), Some(j(12, 1))),
        ];
        assert_eq!(etat_piece(PIECE_IDENTITE, &deux, retour), "remplie");
    }

    #[test]
    fn l_ast_demande_l_autorisation_et_la_piece_du_signataire() {
        let retour = j(4, 8);
        assert_eq!(etat_piece(AST, &[], retour), "attendue");
        assert_eq!(
            etat_piece(AST, &[("ast".into(), j(2, 1), None)], retour),
            "attendue",
            "il manque la pièce du signataire"
        );
        let les_deux = [
            ("ast".into(), j(2, 1), None),
            ("piece_signataire".into(), j(2, 1), None),
        ];
        assert_eq!(etat_piece(AST, &les_deux, retour), "remplie");
        // Une AST vue il y a plus d'un an, sans date de validité saisie, ne couvre pas le retour.
        let ancienne = [
            (
                "ast".into(),
                NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
                None,
            ),
            ("piece_signataire".into(), j(2, 1), None),
        ];
        assert_eq!(etat_piece(AST, &ancienne, retour), "a_revoir");
    }

    #[test]
    fn nationalite_hors_ue_pays_adjectifs_et_codes() {
        for ue in [
            "France",
            "française",
            "FR",
            "Allemagne",
            "allemand",
            "Pays-Bas",
            "pays bas",
            "Grèce",
            "EL",
            "République tchèque",
            "Tchéquie",
            " Italie ",
            "Slovénie",
        ] {
            assert!(ressortissant_ue(ue), "{ue}");
        }
        for tiers in [
            "Maroc",
            "marocaine",
            "Algérie",
            "Turquie",
            "Royaume-Uni",
            "Suisse",
            "Norvège",
            "États-Unis",
            "Narnia",
            "",
            "ZZ",
        ] {
            assert!(!ressortissant_ue(tiers), "{tiers}");
        }
        assert_eq!(ETATS_UE.len(), 27);
    }

    #[test]
    fn types_de_piece_d_opposition_et_de_titre() {
        for t in TYPES_PIECE {
            assert!(type_piece_valide(t));
        }
        assert!(!type_piece_valide("permis") && !type_piece_valide(""));
        assert!(
            type_opposition_valide("OST")
                && type_opposition_valide("IST")
                && !type_opposition_valide("ost")
        );
        assert!(nature_titre_valide("visa") && !nature_titre_valide("cni"));
        assert!(
            est_exigence_v9(PIECE_IDENTITE)
                && est_exigence_v9(AST)
                && !est_exigence_v9("droit_image")
        );
    }

    #[test]
    fn l_ast_preparee_ne_porte_aucune_donnee_de_sante_et_laisse_a_completer() {
        let blocs = ast_blocs(
            "Collège X",
            "Rome",
            "Rome (Italie)",
            j(4, 1),
            j(4, 8),
            "DUPONT",
            "Léa",
            None,
        );
        let pdf = rendre("Collège X", &blocs);
        let t = ent_pdf::releve::texte(&pdf);
        assert!(
            t.contains("Document préparé") && t.contains("Autorisation de sortie du territoire"),
            "{t}"
        );
        assert!(
            t.contains("DUPONT")
                && t.contains("Rome (Italie)")
                && t.contains("01/04/2027")
                && t.contains("08/04/2027")
        );
        assert!(
            t.contains("Date de naissance") && t.contains("……"),
            "tout ce qui manque reste à compléter"
        );
        for interdit in ["santé", "PAI", "allergie", "médic", "traitement"] {
            assert!(!t.contains(interdit), "{interdit}");
        }
        assert_eq!(pdf, rendre("Collège X", &blocs), "rendu déterministe");
    }
}
