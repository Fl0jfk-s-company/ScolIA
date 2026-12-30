//! Socle 39 (stages), lot ST8 (`39_STAGES.md` §9, §14, §16.3, STG-245, 246, 289, 312, 313, 350).
//!
//! * **Paquet 3e** (et seconde) : suivi de qui a trouvé sur une période, dossiers ouverts en lot, relances aux
//!   familles, rapport de stage déposé par l'élève et avis de l'établissement, oral planifié. Deux stages d'un même
//!   élève sur une même période forment **une** séquence (deux lieux, deux conventions, STG-350).
//! * **Conventions signées ailleurs** : le PDF est importé, un élève est *proposé* d'après le nom du fichier (aucune
//!   lecture du document), un humain confirme et constate chaque signature ; il en manque une : rien n'est signé
//!   (R-SG18).
//! * **Immersion** d'un élève extérieur : données minimales, convention déposée et contrôlée, présence.
//!
//! Droits : écriture avec `stages.preparer` ; le professeur principal suit et relance **ses** classes ; le référent
//! donne l'avis, planifie l'oral et pointe la présence des immersions qui lui sont confiées.

use std::collections::{HashMap, HashSet};

use base64::Engine;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc, Weekday};
use ent_auth::Action;
use ent_types::stages_college::*;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents::CONVENTION_STAGE;
use crate::documents_natures::{titulaires_destinataires, vue_titulaires};
use crate::documents_signature::sha256_hex;
use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::{journaliser, verifier_references};
use crate::stages_suivi::{texte, ETATS_SUIVI};

type R<T> = Result<T, EntDbError>;

const PDF_MAX_OCTETS: usize = 10 * 1024 * 1024;
const LOT_FICHIERS_MAX: usize = 30;
const LOT_BASE64_MAX: usize = 30 * 1024 * 1024;
const RELANCE_ECART_JOURS: i32 = 3;
const DISPOSITIFS_RAPPORT: [&str; 2] = ["observation_college", "seconde_gt"];

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn invalide(message: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, message)
}

/// Décode, vérifie et désarme un PDF entrant. Rend `(octets à conserver, empreinte du fichier reçu)`.
fn pdf_entrant(fichier_base64: &str) -> R<(Vec<u8>, String)> {
    if fichier_base64.len() > PDF_MAX_OCTETS / 3 * 4 + 1024 {
        return Err(invalide("fichier trop volumineux (10 Mio au plus)"));
    }
    let octets = base64::engine::general_purpose::STANDARD
        .decode(fichier_base64.trim())
        .map_err(|_| invalide("fichier illisible"))?;
    if octets.is_empty() || octets.len() > PDF_MAX_OCTETS {
        return Err(invalide("fichier vide ou trop volumineux (10 Mio au plus)"));
    }
    if !octets.starts_with(b"%PDF-") {
        return Err(invalide("un fichier PDF est attendu"));
    }
    let empreinte = sha256_hex(&octets);
    let pdf = ent_pdf::piece::desarmer_pdf(&octets)
        .map_err(|_| invalide("PDF refusé : enregistrez-le sans mot de passe"))?
        .octets;
    Ok((pdf, empreinte))
}

fn nom_fichier(n: &str) -> R<String> {
    let n = n.rsplit(['/', '\\']).next().unwrap_or("").trim();
    if n.is_empty() || n.chars().count() > 200 {
        return Err(invalide("nom de fichier vide ou trop long"));
    }
    Ok(n.to_string())
}

/// Mots d'un nom, sans accents ni ponctuation, pour le rapprochement proposé.
fn mots(s: &str) -> Vec<String> {
    let plat: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'ÿ' => 'y',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    plat.split_whitespace().map(str::to_string).collect()
}

/// Le seul élève dont tous les mots du nom et du prénom figurent dans le nom du fichier ; sinon rien.
fn proposer(fichier: &str, eleves: &[(Uuid, String, String)]) -> Option<(Uuid, String)> {
    let base = fichier.rsplit_once('.').map_or(fichier, |(b, _)| b);
    let f: HashSet<String> = mots(base).into_iter().collect();
    let mut trouves = eleves.iter().filter(|(_, nom, prenom)| {
        let (n, p) = (mots(nom), mots(prenom));
        !n.is_empty() && !p.is_empty() && n.iter().chain(p.iter()).all(|m| f.contains(m))
    });
    let premier = trouves.next()?;
    if trouves.next().is_some() {
        return None;
    }
    Some((premier.0, format!("{} {}", premier.2, premier.1)))
}

/// Jours du lundi au vendredi entre deux dates incluses.
fn jours_ouvrables(du: NaiveDate, au: NaiveDate) -> Vec<NaiveDate> {
    du.iter_days()
        .take_while(|d| *d <= au)
        .take(400)
        .filter(|d| !matches!(d.weekday(), Weekday::Sat | Weekday::Sun))
        .collect()
}

/// Majeur au premier jour du stage. Date de naissance inconnue : mineur (les responsables signent).
fn majeur_au(naissance: Option<NaiveDate>, jour: NaiveDate) -> bool {
    naissance
        .and_then(|n| n.checked_add_months(Months::new(216)))
        .is_some_and(|m| m <= jour)
}

/// Signatures exigées selon le dispositif (§13.1) et la majorité.
pub(crate) fn signatures_exigees(dispositif: &str, majeur: bool) -> Vec<&'static str> {
    let mut v = vec!["etablissement", "organisme"];
    v.push(if majeur { "eleve" } else { "responsables" });
    if !DISPOSITIFS_RAPPORT.contains(&dispositif) {
        v.push("tuteur");
        v.push("referent");
    }
    v
}

struct Periode {
    libelle: String,
    du: NaiveDate,
    au: NaiveDate,
    dispositif: String,
    etat: String,
}

async fn periode(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> R<Periode> {
    let r: Option<(String, NaiveDate, NaiveDate, String, String)> = sqlx::query_as(
        "SELECT libelle, du, au, dispositif_code, etat FROM ent_stage_periode
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    let (libelle, du, au, dispositif, etat) = r.ok_or_else(introuvable)?;
    Ok(Periode {
        libelle,
        du,
        au,
        dispositif,
        etat,
    })
}

struct ElevePeriode {
    id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
}

/// Les élèves visés par les publics d'une période (élève, classe ou groupe à ces dates).
async fn eleves_de_la_periode(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> R<Vec<ElevePeriode>> {
    let l: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom, e.classe FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
            AND (e.date_sortie IS NULL OR e.date_sortie > $3) AND EXISTS (
                SELECT 1 FROM ent_stage_periode_public x
                 WHERE x.etablissement_id = $1 AND x.periode_id = $2 AND (
                       x.eleve_id = e.id
                    OR x.classe_id IN (SELECT a.classe_id FROM ent_affectation a
                                        WHERE a.etablissement_id = $1 AND a.eleve_id = e.id
                                          AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $3))
                    OR x.groupe_id IN (SELECT a.groupe_id FROM ent_affectation a
                                        WHERE a.etablissement_id = $1 AND a.eleve_id = e.id
                                          AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $3))
                    OR (x.classe_id = e.classe_id AND NOT EXISTS (SELECT 1 FROM ent_affectation a
                                        WHERE a.etablissement_id = $1 AND a.eleve_id = e.id))))
          ORDER BY e.classe NULLS LAST, e.nom, e.prenom, e.id
          LIMIT 1000",
    )
    .bind(etab)
    .bind(id)
    .bind(du)
    .bind(au)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.into_iter()
        .map(|(id, nom, prenom, classe)| ElevePeriode {
            id,
            nom,
            prenom,
            classe,
        })
        .collect())
}

/// Les élèves des classes dont ce compte est professeur principal aujourd'hui.
async fn eleves_du_pp(conn: &mut PgConnection, etab: Uuid, compte: Uuid) -> R<HashSet<Uuid>> {
    let l: Vec<(Uuid,)> = sqlx::query_as(
        "WITH classes AS (
             SELECT p.cible_id AS classe_id
               FROM ent_mission m
               JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
               JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                    AND p.nature = 'classe'
               JOIN ent_agent ag ON ag.etablissement_id = m.etablissement_id AND ag.id = m.agent_id
               JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id
              WHERE m.etablissement_id = $1 AND pe.user_id = $2 AND m.annule_le IS NULL
                AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1)))
         SELECT a.eleve_id FROM ent_affectation a
           JOIN classes c ON c.classe_id = a.classe_id
          WHERE a.etablissement_id = $1 AND a.date_debut <= ent_aujourdhui_etab($1)
            AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
         UNION
         SELECT e.id FROM ent_eleve e JOIN classes c ON c.classe_id = e.classe_id
          WHERE e.etablissement_id = $1",
    )
    .bind(etab)
    .bind(compte)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.into_iter().map(|(i,)| i).collect())
}

/// Situation d'un élève d'après les stages `(etat, du, au)` de la période.
fn situation(
    stages: &[(String, Option<NaiveDate>, Option<NaiveDate>)],
    attendus: &[NaiveDate],
) -> (&'static str, u32) {
    if stages.is_empty() {
        return ("sans_dossier", 0);
    }
    let trouves: Vec<(&str, NaiveDate, NaiveDate)> = stages
        .iter()
        .filter(|(e, _, _)| !matches!(e.as_str(), "recherche" | "rompu" | "annule"))
        .filter_map(|(e, du, au)| Some((e.as_str(), (*du)?, (*au)?)))
        .collect();
    if trouves.is_empty() {
        return ("sans_lieu", 0);
    }
    let couverts = attendus
        .iter()
        .filter(|j| trouves.iter().any(|(_, du, au)| *du <= **j && **j <= *au))
        .count();
    let etat = if couverts < attendus.len() {
        "incomplet"
    } else if trouves.iter().all(|(e, _, _)| ETATS_SUIVI.contains(e)) {
        "signe"
    } else {
        "trouve"
    };
    (etat, couverts as u32)
}

fn a_relancer(situation: &str) -> bool {
    matches!(situation, "sans_dossier" | "sans_lieu" | "incomplet")
}

struct ImportLigne {
    id: Uuid,
    nom_fichier: String,
    source: String,
    etat: String,
    periode_id: Option<Uuid>,
    eleve_propose_id: Option<Uuid>,
    eleve_propose: Option<String>,
    eleve_id: Option<Uuid>,
    eleve: Option<String>,
    naissance: Option<NaiveDate>,
    stage_id: Option<Uuid>,
    stage_du: Option<NaiveDate>,
    dispositif: Option<String>,
    signatures: [bool; 6],
    cree_le: DateTime<Utc>,
}

/// Ordre des colonnes `sig_*`, aligné sur [`PARTIES_CONVENTION`].
fn drapeaux(codes: &[String]) -> R<[bool; 6]> {
    let mut v = [false; 6];
    for c in codes {
        let i = PARTIES_CONVENTION
            .iter()
            .position(|(code, _)| code == c)
            .ok_or_else(|| invalide("signature inconnue"))?;
        v[i] = true;
    }
    Ok(v)
}

fn dto_import(l: ImportLigne) -> ImportConventionDto {
    let signatures: Vec<String> = PARTIES_CONVENTION
        .iter()
        .zip(l.signatures)
        .filter(|(_, ok)| *ok)
        .map(|((c, _), _)| c.to_string())
        .collect();
    let manquantes = match (l.eleve_id, l.dispositif.as_deref()) {
        (Some(_), Some(d)) if l.etat == "a_verifier" => {
            let jour = l.stage_du.unwrap_or_else(|| l.cree_le.date_naive());
            signatures_exigees(d, majeur_au(l.naissance, jour))
                .into_iter()
                .filter(|c| !signatures.iter().any(|s| s == c))
                .map(str::to_string)
                .collect()
        }
        _ => Vec::new(),
    };
    ImportConventionDto {
        id: l.id,
        nom_fichier: l.nom_fichier,
        source: l.source,
        etat: l.etat,
        periode_id: l.periode_id,
        eleve_propose_id: l.eleve_propose_id,
        eleve_propose: l.eleve_propose,
        eleve_id: l.eleve_id,
        eleve: l.eleve,
        stage_id: l.stage_id,
        signatures,
        manquantes,
        cree_le: l.cree_le,
    }
}

async fn lire_imports(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> R<Vec<ImportLigne>> {
    let l = sqlx::query(
        "SELECT i.id, i.nom_fichier, i.source, i.etat, i.periode_id, i.eleve_propose_id,
                trim(concat_ws(' ', p.prenom, p.nom)) AS eleve_propose, i.eleve_id,
                trim(concat_ws(' ', e.prenom, e.nom)) AS eleve, e.date_naissance, i.stage_id, s.du AS stage_du,
                COALESCE(s.dispositif_code, pe.dispositif_code) AS dispositif,
                i.sig_etablissement, i.sig_organisme, i.sig_responsables, i.sig_eleve, i.sig_tuteur, i.sig_referent,
                i.cree_le
           FROM ent_stage_import i
           LEFT JOIN ent_eleve p ON p.etablissement_id = i.etablissement_id AND p.id = i.eleve_propose_id
           LEFT JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
           LEFT JOIN ent_stage s ON s.etablissement_id = i.etablissement_id AND s.id = i.stage_id
           LEFT JOIN ent_stage_periode pe ON pe.etablissement_id = i.etablissement_id AND pe.id = i.periode_id
          WHERE i.etablissement_id = $1 AND ($2::uuid IS NULL OR i.id = $2)
          ORDER BY (i.etat = 'a_verifier') DESC, i.cree_le DESC, i.id
          LIMIT 500",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.into_iter()
        .map(|r| ImportLigne {
            id: r.get("id"),
            nom_fichier: r.get("nom_fichier"),
            source: r.get("source"),
            etat: r.get("etat"),
            periode_id: r.get("periode_id"),
            eleve_propose_id: r.get("eleve_propose_id"),
            eleve_propose: r
                .get::<Option<String>, _>("eleve_propose")
                .filter(|s| !s.is_empty()),
            eleve_id: r.get("eleve_id"),
            eleve: r
                .get::<Option<String>, _>("eleve")
                .filter(|s| !s.is_empty()),
            naissance: r.get("date_naissance"),
            stage_id: r.get("stage_id"),
            stage_du: r.get("stage_du"),
            dispositif: r.get("dispositif"),
            signatures: [
                r.get("sig_etablissement"),
                r.get("sig_organisme"),
                r.get("sig_responsables"),
                r.get("sig_eleve"),
                r.get("sig_tuteur"),
                r.get("sig_referent"),
            ],
            cree_le: r.get("cree_le"),
        })
        .collect())
}

async fn lire_immersions(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
    referent: Option<Uuid>,
) -> R<Vec<ImmersionDto>> {
    let l = sqlx::query(
        "SELECT id, nom, prenom, majeur, etablissement_origine, contact_origine, accueil, referent_personne_id,
                du, au, cle_objet IS NOT NULL AS deposee, signe_origine, signe_accueil, signe_responsables,
                annulee_le IS NOT NULL AS annulee
           FROM ent_stage_immersion
          WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR id = $2)
            AND ($3::uuid IS NULL OR referent_personne_id = $3)
          ORDER BY du DESC, nom, prenom, id
          LIMIT 300",
    )
    .bind(etab)
    .bind(id)
    .bind(referent)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let ids: Vec<Uuid> = l.iter().map(|r| r.get("id")).collect();
    let presences: Vec<(Uuid, NaiveDate, bool)> = sqlx::query_as(
        "SELECT immersion_id, jour, present FROM ent_stage_immersion_presence
          WHERE etablissement_id = $1 AND immersion_id = ANY($2) ORDER BY jour",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.into_iter()
        .map(|r| {
            let id: Uuid = r.get("id");
            let majeur: bool = r.get("majeur");
            let deposee: bool = r.get("deposee");
            let (o, a, resp): (bool, bool, bool) = (
                r.get("signe_origine"),
                r.get("signe_accueil"),
                r.get("signe_responsables"),
            );
            let etat = if r.get::<bool, _>("annulee") {
                "annulee"
            } else if deposee && o && a && (majeur || resp) {
                "convention_signee"
            } else {
                "attendue"
            };
            ImmersionDto {
                id,
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                majeur,
                etablissement_origine: r.get("etablissement_origine"),
                contact_origine: r.get("contact_origine"),
                accueil: r.get("accueil"),
                referent_personne_id: r.get("referent_personne_id"),
                du: r.get("du"),
                au: r.get("au"),
                etat: etat.to_string(),
                convention_deposee: deposee,
                signe_origine: o,
                signe_accueil: a,
                signe_responsables: resp,
                presences: presences
                    .iter()
                    .filter(|p| p.0 == id)
                    .map(|p| PresenceImmersionDto {
                        jour: p.1,
                        present: p.2,
                    })
                    .collect(),
            }
        })
        .collect())
}

async fn rapport_oral(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<RapportOralDto> {
    let (prenom, nom, organisme): (String, String, Option<String>) = sqlx::query_as(
        "SELECT e.prenom, e.nom, o.raison_sociale FROM ent_stage s
           JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
           LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_one(&mut *conn)
    .await
    .map_err(ecriture)?;
    let rapport: Option<(
        String,
        DateTime<Utc>,
        Option<String>,
        Option<String>,
        Option<DateTime<Utc>>,
    )> = sqlx::query_as(
        "SELECT nom_fichier, depose_le, avis, appreciation, avis_le FROM ent_stage_rapport
              WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let oral: Option<(NaiveDate, i16, String, String)> = sqlx::query_as(
        "SELECT le, heure_min, lieu, jury FROM ent_stage_oral WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    Ok(RapportOralDto {
        stage_id: stage,
        eleve: format!("{prenom} {nom}"),
        organisme,
        peut_deposer: false,
        rapport: rapport.map(|(nom_fichier, depose_le, avis, appreciation, avis_le)| {
            RapportStageDto {
                nom_fichier,
                depose_le,
                avis,
                appreciation,
                avis_le,
            }
        }),
        oral: oral.map(|(le, h, lieu, jury)| OralStageDto {
            le,
            heure_min: h.max(0) as u16,
            lieu,
            jury,
        }),
    })
}

impl PgEnt {
    // ───────────────────────── Paquet 3e et seconde (STG-313, STG-350) ─────────────────────────

    /// Vue d'ensemble d'une période. Lecture des stages à l'établissement, ou `stages.preparer` ; sinon le
    /// professeur principal n'y voit que ses classes.
    pub async fn paquet_stage_for_actor(&self, a: &Acteur<'_>, periode_id: Uuid) -> R<PaquetDto> {
        let etab = a.etablissement_id;
        let preparer = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let tous = preparer
            || self
                .peut_lire_stages_etablissement(etab, a.user_id, a.role)
                .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let pp = if tous {
            HashSet::new()
        } else {
            eleves_du_pp(&mut tx, etab, a.user_id).await?
        };
        if !tous && pp.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        let p = periode(&mut tx, etab, periode_id).await?;
        let eleves = eleves_de_la_periode(&mut tx, etab, periode_id, p.du, p.au).await?;
        #[allow(clippy::type_complexity)]
        let stages: Vec<(Uuid, Uuid, String, Option<NaiveDate>, Option<NaiveDate>, Option<String>, Option<NaiveDate>)> =
            sqlx::query_as(
                "SELECT s.id, s.eleve_id, s.etat, s.du, s.au,
                        CASE WHEN r.id IS NULL THEN NULL ELSE COALESCE(r.avis, 'depose') END, o.le
                   FROM ent_stage s
                   LEFT JOIN ent_stage_rapport r ON r.etablissement_id = s.etablissement_id AND r.stage_id = s.id
                   LEFT JOIN ent_stage_oral o ON o.etablissement_id = s.etablissement_id AND o.stage_id = s.id
                  WHERE s.etablissement_id = $1 AND s.periode_id = $2 AND s.etat <> 'annule'
                  ORDER BY s.du NULLS LAST, s.id",
            )
            .bind(etab)
            .bind(periode_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?;
        let relances: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, (max(cree_le) AT TIME ZONE 'Europe/Paris')::date FROM ent_stage_relance
              WHERE etablissement_id = $1 AND periode_id = $2 GROUP BY eleve_id",
        )
        .bind(etab)
        .bind(periode_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let relances: HashMap<Uuid, NaiveDate> = relances.into_iter().collect();
        let attendus = jours_ouvrables(p.du, p.au);
        let mut lignes: Vec<LignePaquetDto> = eleves
            .into_iter()
            .filter(|e| tous || pp.contains(&e.id))
            .map(|e| {
                let siens: Vec<_> = stages.iter().filter(|s| s.1 == e.id).collect();
                let etats: Vec<_> = siens.iter().map(|s| (s.2.clone(), s.3, s.4)).collect();
                let (sit, couverts) = situation(&etats, &attendus);
                LignePaquetDto {
                    eleve_id: e.id,
                    eleve_nom: e.nom,
                    eleve_prenom: e.prenom,
                    classe: e.classe,
                    situation: sit.to_string(),
                    jours_couverts: couverts,
                    jours_attendus: attendus.len() as u32,
                    stages: siens.iter().map(|s| s.0).collect(),
                    rapport: siens.iter().find_map(|s| s.5.clone()),
                    oral_le: siens.iter().find_map(|s| s.6),
                    derniere_relance: relances.get(&e.id).copied(),
                }
            })
            .collect();
        self.retirer_eleves_caches(etab, a.user_id, a.role, &mut lignes, |l| l.eleve_id)
            .await?;
        Ok(PaquetDto {
            periode_id,
            libelle: p.libelle,
            du: p.du,
            au: p.au,
            dispositif_code: p.dispositif,
            peut_ouvrir: preparer,
            lignes,
        })
    }

    /// Ouvre un dossier `recherche` pour chaque élève visé par la période publiée qui n'en a pas.
    pub async fn ouvrir_paquet_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        periode_id: Uuid,
    ) -> R<OuvertureLotDto> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        // Deux ouvertures en même temps ne doivent pas créer deux dossiers par élève.
        sqlx::query(
            "SELECT id FROM ent_stage_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let p = periode(&mut tx, etab, periode_id).await?;
        if p.etat != "publiee" {
            return Err(refus(RefusMetier::Conflit, "publiez d'abord la période"));
        }
        let actif: Option<(bool,)> = sqlx::query_as(
            "SELECT actif FROM ent_stage_dispositif_etab WHERE etablissement_id = $1 AND dispositif_code = $2",
        )
        .bind(etab)
        .bind(&p.dispositif)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        if actif != Some((true,)) {
            return Err(refus(
                RefusMetier::Conflit,
                "le dispositif de la période n'est pas activé",
            ));
        }
        let eleves = eleves_de_la_periode(&mut tx, etab, periode_id, p.du, p.au).await?;
        let deja: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT eleve_id FROM ent_stage
              WHERE etablissement_id = $1 AND periode_id = $2 AND etat <> 'annule'",
        )
        .bind(etab)
        .bind(periode_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let deja: HashSet<Uuid> = deja.into_iter().map(|(i,)| i).collect();
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        let mut r = OuvertureLotDto::default();
        for e in eleves {
            if deja.contains(&e.id) {
                r.deja_ouverts += 1;
                continue;
            }
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_stage (id, etablissement_id, eleve_id, periode_id, dispositif_code, cree_par_personne_id)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(id)
            .bind(etab)
            .bind(e.id)
            .bind(periode_id)
            .bind(&p.dispositif)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            journaliser(
                &mut tx,
                etab,
                id,
                "cree",
                None,
                Some("recherche"),
                None,
                personne,
            )
            .await?;
            evenement(
                &mut tx,
                etab,
                "stages.stage_cree",
                id,
                a.user_id,
                json!({ "stage_id": id, "eleve_id": e.id, "dispositif": p.dispositif, "etat": "recherche" }),
            )
            .await?;
            r.ouverts += 1;
        }
        fin(tx).await?;
        Ok(r)
    }

    /// Relances automatiques des familles (réglages « relance d'ouverture » et « sans lieu ») : une information à
    /// l'ouverture de la période, puis un rappel à ceux qui n'ont pas de lieu à l'approche du départ. Une ligne de
    /// relance par envoi : jamais deux fois le même message.
    pub async fn relancer_periodes_stage_tache(&self) -> R<u64> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("stages_relances"),
            "SELECT DISTINCT etablissement_id FROM ent_stage_periode WHERE etat = 'publiee' AND type = 'collective'",
        )
        .await
        .map_err(ecriture)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            // La tâche passe toutes les heures : pas de courriel aux familles la nuit.
            let mut tx = tenant(self.pool(), etab).await?;
            let (de_jour,): (bool,) = sqlx::query_as(
                "SELECT ent_cdt_heure_locale($1, now()) >= TIME '08:00' AND ent_cdt_heure_locale($1, now()) < TIME '20:00'",
            )
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
            if !de_jour {
                continue;
            }
            match self.relancer_periodes_stage_etab(etab).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, "relances de stage : {e}"),
            }
        }
        Ok(total)
    }

    pub(crate) async fn relancer_periodes_stage_etab(&self, etab: Uuid) -> R<u64> {
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        // (période, élève, libellé, départ, rappel « sans lieu » ou simple information)
        let a_faire: Vec<(Uuid, Uuid, String, NaiveDate, String, bool)> = sqlx::query_as(
            "WITH regle AS (
                SELECT COALESCE(max(relance_ouverture_j), 60)::int AS ouverture,
                       COALESCE(max(relance_sans_lieu_j), 30)::int AS sans_lieu,
                       COALESCE(bool_and(relance_auto), true) AS actif
                  FROM ent_stage_parametre WHERE etablissement_id = $1
             ),
             vises AS (
                SELECT DISTINCT p.id AS periode_id, e.id AS eleve_id, p.libelle, p.du,
                       concat_ws(' ', e.prenom, e.nom) AS eleve, p.du - $2::date <= r.sans_lieu AS urgent, r.sans_lieu
                  FROM regle r, ent_stage_periode p
                  JOIN ent_stage_periode_public pb ON pb.etablissement_id = p.etablissement_id AND pb.periode_id = p.id
                  JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.fusionne_dans IS NULL
                   AND (e.date_sortie IS NULL OR e.date_sortie > p.du)
                   AND (e.id = pb.eleve_id OR EXISTS (SELECT 1 FROM ent_affectation af
                         WHERE af.etablissement_id = p.etablissement_id AND af.eleve_id = e.id
                           AND (af.classe_id = pb.classe_id OR af.groupe_id = pb.groupe_id)
                           AND af.date_debut <= p.du AND (af.date_fin IS NULL OR af.date_fin >= p.du)))
                 WHERE r.actif AND p.etablissement_id = $1 AND p.etat = 'publiee' AND p.type = 'collective' AND p.du > $2
                   AND p.du - $2::date <= greatest(r.ouverture, r.sans_lieu)
             )
             SELECT v.periode_id, v.eleve_id, v.libelle, v.du, v.eleve, v.urgent
               FROM vises v
              WHERE NOT EXISTS (SELECT 1 FROM ent_stage s WHERE s.etablissement_id = $1 AND s.eleve_id = v.eleve_id
                                   AND s.etat NOT IN ('recherche', 'annule') AND s.du <= v.du AND s.au >= v.du)
                AND NOT EXISTS (SELECT 1 FROM ent_stage_relance x WHERE x.etablissement_id = $1
                                   AND x.periode_id = v.periode_id AND x.eleve_id = v.eleve_id
                                   AND (NOT v.urgent OR x.cree_le::date >= v.du - v.sans_lieu))
              ORDER BY v.du, v.eleve_id LIMIT 500",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        if a_faire.is_empty() {
            return Ok(0);
        }
        let ecole = self.nom_etablissement_document(etab).await?;
        let mut total = 0;
        for (periode, eleve, libelle, du, nom, urgent) in a_faire {
            let mut tx = tenant(self.pool(), etab).await?;
            let personnes: Vec<Uuid> = titulaires_destinataires(
                &mut tx,
                etab,
                eleve,
                jour,
                vue_titulaires(CONVENTION_STAGE.code, None),
            )
            .await?
            .iter()
            .filter_map(|x| x.personne_id)
            .collect();
            let adresses: Vec<(String,)> = sqlx::query_as(
                "SELECT DISTINCT COALESCE(NULLIF(p.email, ''), u.email) FROM ent_personne p
                   LEFT JOIN ent_user u ON u.id = p.user_id
                  WHERE p.etablissement_id = $1 AND p.id = ANY($2) AND COALESCE(NULLIF(p.email, ''), u.email) LIKE '%@%'",
            )
            .bind(etab)
            .bind(&personnes)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
            let (objet, phrase) = if urgent {
                (
                    format!("Stage de {nom} : lieu de stage à trouver"),
                    format!("Le stage de {nom} n'a pas encore de lieu."),
                )
            } else {
                (
                    format!("Stage de {nom} : la période est ouverte"),
                    format!("La recherche d'un lieu de stage pour {nom} est ouverte. Des offres sont consultables dans l'ENT."),
                )
            };
            let corps = format!(
                "Bonjour,\n\n{phrase}\nPériode « {libelle} », à partir du {}.\n\n{ecole}\n",
                du.format("%d/%m/%Y"),
            );
            if adresses.is_empty() {
                continue;
            }
            // La ligne d'abord : si elle ne s'écrit pas, rien ne part (la tâche repasse toutes les heures).
            let id = Uuid::new_v4();
            let mut tx = tenant(self.pool(), etab).await?;
            sqlx::query(
                "INSERT INTO ent_stage_relance (id, etablissement_id, periode_id, eleve_id) VALUES ($1, $2, $3, $4)",
            )
            .bind(id)
            .bind(etab)
            .bind(periode)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
            let mut parti = false;
            for (adresse,) in adresses {
                parti |= self
                    .courriel(&adresse, &objet, corps.clone(), Vec::new())
                    .await;
            }
            if !parti {
                // Rien n'est parti : la relance reste à faire.
                let mut tx = tenant(self.pool(), etab).await?;
                sqlx::query(
                    "DELETE FROM ent_stage_relance WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
                fin(tx).await?;
                continue;
            }
            total += 1;
        }
        Ok(total)
    }

    /// Relance par courriel les responsables des élèves sans stage complet (déclenché par un humain). Une famille
    /// n'est pas relancée deux fois en moins de trois jours.
    pub async fn relancer_paquet_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        periode_id: Uuid,
    ) -> R<RelancesPaquetDto> {
        let etab = a.etablissement_id;
        // La vue applique les droits et le périmètre (professeur principal : ses classes).
        let paquet = self.paquet_stage_for_actor(a, periode_id).await?;
        let peut = paquet.peut_ouvrir || {
            let mut tx = tenant(self.pool(), etab).await?;
            let pp = eleves_du_pp(&mut tx, etab, a.user_id).await?;
            !paquet.lignes.is_empty() && paquet.lignes.iter().all(|l| pp.contains(&l.eleve_id))
        };
        if !peut {
            return Err(EntDbError::Forbidden);
        }
        let ecole = self.nom_etablissement_document(etab).await?;
        let mut r = RelancesPaquetDto::default();
        for l in paquet.lignes.iter().filter(|l| a_relancer(&l.situation)) {
            let nom = format!("{} {}", l.eleve_prenom, l.eleve_nom);
            let mut tx = tenant(self.pool(), etab).await?;
            let recente: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_stage_relance
                  WHERE etablissement_id = $1 AND periode_id = $2 AND eleve_id = $3
                    AND cree_le > now() - make_interval(days => $4) LIMIT 1",
            )
            .bind(etab)
            .bind(periode_id)
            .bind(l.eleve_id)
            .bind(RELANCE_ECART_JOURS)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?;
            if recente.is_some() {
                r.deja_relancees += 1;
                continue;
            }
            let jour = jour_etab(&mut tx, etab).await?;
            let t = titulaires_destinataires(
                &mut tx,
                etab,
                l.eleve_id,
                jour,
                vue_titulaires(CONVENTION_STAGE.code, None),
            )
            .await?;
            let personnes: Vec<Uuid> = t.iter().filter_map(|x| x.personne_id).collect();
            let adresses: Vec<(Option<String>,)> = sqlx::query_as(
                "SELECT COALESCE(NULLIF(p.email, ''), u.email) FROM ent_personne p
                   LEFT JOIN ent_user u ON u.id = p.user_id
                  WHERE p.etablissement_id = $1 AND p.id = ANY($2)",
            )
            .bind(etab)
            .bind(&personnes)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
            let mut adresses: Vec<String> = adresses
                .into_iter()
                .filter_map(|(e,)| e)
                .filter(|e| e.contains('@'))
                .collect();
            adresses.sort();
            adresses.dedup();
            let objet = format!("Stage de {nom} : lieu de stage à trouver");
            let corps = format!(
                "Bonjour,\n\nPour la période « {} » (du {} au {}), le stage de {nom} n'est pas encore complet.\n\
                 Merci de prendre contact avec l'établissement ou de compléter le dossier dans l'ENT.\n\n{ecole}\n",
                paquet.libelle,
                paquet.du.format("%d/%m/%Y"),
                paquet.au.format("%d/%m/%Y"),
            );
            let mut parti = false;
            for adresse in adresses {
                parti |= self
                    .courriel(&adresse, &objet, corps.clone(), Vec::new())
                    .await;
            }
            if !parti {
                r.sans_adresse.push(nom);
                continue;
            }
            let mut tx = tenant(self.pool(), etab).await?;
            let personne = personne_de(&mut tx, etab, a.user_id).await?;
            sqlx::query(
                "INSERT INTO ent_stage_relance (id, etablissement_id, periode_id, eleve_id, cree_par_personne_id)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(periode_id)
            .bind(l.eleve_id)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
            r.relancees += 1;
        }
        Ok(r)
    }

    // ───────────────────────── Rapport et oral (STG-289) ─────────────────────────

    /// Les stages d'observation de l'élève connecté (ou de ses enfants) : rapport, avis et oral.
    pub async fn mes_rapports_stage_for_actor(&self, a: &Acteur<'_>) -> R<Vec<RapportOralDto>> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT s.id FROM ent_stage s
              WHERE s.etablissement_id = $1 AND s.etat = ANY($3) AND s.dispositif_code = ANY($4)
                AND (s.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)
                  OR s.eleve_id IN (SELECT l.eleve_id FROM ent_eleve_lien_famille l
                                      JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                                     WHERE l.etablissement_id = $1 AND p.user_id = $2))
              ORDER BY s.du DESC NULLS LAST LIMIT 20",
        )
        .bind(etab)
        .bind(a.user_id)
        .bind(ETATS_SUIVI.to_vec())
        .bind(DISPOSITIFS_RAPPORT.to_vec())
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut sortie = Vec::new();
        for (stage,) in l {
            // Droit du jour relu dossier par dossier (lien suspendu, interdiction).
            let Ok((_, est_eleve)) = self.mon_stage(a, stage).await else {
                continue;
            };
            let mut tx = tenant(self.pool(), etab).await?;
            let mut d = rapport_oral(&mut tx, etab, stage).await?;
            fin(tx).await?;
            d.peut_deposer = est_eleve
                && d.rapport
                    .as_ref()
                    .is_none_or(|r| r.avis.as_deref() != Some("satisfaisant"));
            sortie.push(d);
        }
        Ok(sortie)
    }

    /// L'élève dépose (ou remplace, tant que l'avis n'est pas « satisfaisant ») son rapport en PDF.
    pub async fn deposer_rapport_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: DeposerRapportBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let (d, est_eleve) = self.mon_stage(a, stage).await?;
        if !est_eleve {
            return Err(EntDbError::Forbidden);
        }
        if !ETATS_SUIVI.contains(&d.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "le rapport se dépose une fois la convention signée",
            ));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let (dispositif,): (String,) = sqlx::query_as(
            "SELECT dispositif_code FROM ent_stage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(stage)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if !DISPOSITIFS_RAPPORT.contains(&dispositif.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "ce stage n'attend pas de rapport",
            ));
        }
        let ancien: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT cle_objet, avis FROM ent_stage_rapport WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        if ancien
            .as_ref()
            .is_some_and(|(_, v)| v.as_deref() == Some("satisfaisant"))
        {
            return Err(refus(
                RefusMetier::Conflit,
                "le rapport a déjà reçu son avis",
            ));
        }
        let nom = nom_fichier(&b.nom_fichier)?;
        let (pdf, _) = pdf_entrant(&b.fichier_base64)?;
        let cle = ent_object::ObjectStore::key_for(etab, "stages", Uuid::new_v4(), "pdf");
        let info = self.objet_put(&cle, &pdf).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        sqlx::query(
            "INSERT INTO ent_stage_rapport (id, etablissement_id, stage_id, cle_objet, nom_fichier, depose_par_personne_id)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET
                cle_objet = EXCLUDED.cle_objet, nom_fichier = EXCLUDED.nom_fichier, depose_le = now(),
                depose_par_personne_id = EXCLUDED.depose_par_personne_id,
                avis = NULL, appreciation = NULL, avis_le = NULL, avis_par_personne_id = NULL",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(&cle)
        .bind(&nom)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "rapport_depose",
            None,
            None,
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.rapport_depose",
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await?;
        // La version remplacée n'est plus lisible par personne : elle est effacée.
        if let Some((ancienne, _)) = ancien {
            if let Err(e) = self.objet_supprimer(&ancienne).await {
                tracing::warn!("stages : ancien rapport non effacé : {e}");
            }
        }
        Ok(())
    }

    /// Rapport et oral d'un dossier, côté équipe (référent ou lecture des stages).
    pub async fn rapport_oral_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
    ) -> R<RapportOralDto> {
        let etab = a.etablissement_id;
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.lire {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, d.eleve_id)
            .await?;
        let r = rapport_oral(&mut tx, etab, stage).await?;
        fin(tx).await?;
        Ok(r)
    }

    /// Le PDF du rapport : l'élève, ses responsables, le référent ou la lecture des stages.
    pub async fn pdf_rapport_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<Vec<u8>> {
        let etab = a.etablissement_id;
        if self.mon_stage(a, stage).await.is_err() {
            self.rapport_oral_stage_for_actor(a, stage).await?;
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let (cle,): (String,) = sqlx::query_as(
            "SELECT cle_objet FROM ent_stage_rapport WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        fin(tx).await?;
        self.objet_get(&cle).await
    }

    /// Avis de l'établissement sur le rapport (référent ou `stages.preparer`).
    pub async fn avis_rapport_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: AvisRapportBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre {
            return Err(EntDbError::Forbidden);
        }
        if !matches!(b.avis.as_str(), "satisfaisant" | "a_reprendre") {
            return Err(invalide("avis inconnu"));
        }
        let appreciation = texte(b.appreciation.as_deref(), 1000, "appréciation trop longue")?;
        if b.avis == "a_reprendre" && appreciation.is_none() {
            return Err(invalide("dites à l'élève ce qu'il faut reprendre"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        let n = sqlx::query(
            "UPDATE ent_stage_rapport SET avis = $3, appreciation = $4, avis_le = now(), avis_par_personne_id = $5
              WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(stage)
        .bind(&b.avis)
        .bind(appreciation.as_deref())
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(refus(RefusMetier::Conflit, "aucun rapport n'a été déposé"));
        }
        journaliser(
            &mut tx,
            etab,
            stage,
            "rapport_avis",
            None,
            None,
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.rapport_avis",
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    /// Planifie (ou déplace) l'oral de stage. Aucun lien avec l'agenda des rendez-vous.
    pub async fn planifier_oral_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: OralStageDto,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre {
            return Err(EntDbError::Forbidden);
        }
        let lieu = texte(Some(&b.lieu), 120, "lieu trop long")?
            .ok_or_else(|| invalide("indiquez le lieu"))?;
        let jury = texte(Some(&b.jury), 300, "jury trop long")?.unwrap_or_default();
        if b.heure_min > 1439 {
            return Err(invalide("heure invalide"));
        }
        if d.du.is_some_and(|du| b.le < du) {
            return Err(invalide("l'oral se tient après le début du stage"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        sqlx::query(
            "INSERT INTO ent_stage_oral (id, etablissement_id, stage_id, le, heure_min, lieu, jury, modifie_par_personne_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET
                le = EXCLUDED.le, heure_min = EXCLUDED.heure_min, lieu = EXCLUDED.lieu, jury = EXCLUDED.jury,
                modifie_le = now(), modifie_par_personne_id = EXCLUDED.modifie_par_personne_id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(b.le)
        .bind(b.heure_min as i16)
        .bind(&lieu)
        .bind(&jury)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "oral_planifie",
            None,
            None,
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.oral_planifie",
            stage,
            a.user_id,
            json!({ "stage_id": stage, "le": b.le.to_string() }),
        )
        .await?;
        fin(tx).await
    }

    // ───────────────────────── Conventions signées ailleurs (STG-245, STG-246) ─────────────────────────

    /// Importe un ou plusieurs PDF. Un fichier refusé n'empêche pas les autres.
    pub async fn importer_conventions_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        b: ImporterConventionsBody,
    ) -> R<Vec<ResultatImportDto>> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        if !SOURCES_IMPORT.iter().any(|(c, _)| *c == b.source) {
            return Err(invalide("origine inconnue"));
        }
        if b.fichiers.is_empty() || b.fichiers.len() > LOT_FICHIERS_MAX {
            return Err(invalide("choisissez de 1 à 30 fichiers"));
        }
        if b.fichiers
            .iter()
            .map(|f| f.fichier_base64.len())
            .sum::<usize>()
            > LOT_BASE64_MAX
        {
            return Err(invalide("lot trop volumineux : importez en plusieurs fois"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let mut candidats: Vec<(Uuid, String, String)> = match b.periode_id {
            Some(p) => {
                let p_ = periode(&mut tx, etab, p).await?;
                eleves_de_la_periode(&mut tx, etab, p, p_.du, p_.au)
                    .await?
                    .into_iter()
                    .map(|e| (e.id, e.nom, e.prenom))
                    .collect()
            }
            None => sqlx::query_as(
                "SELECT id, nom, prenom FROM ent_eleve
                  WHERE etablissement_id = $1 AND fusionne_dans IS NULL ORDER BY nom, prenom LIMIT 10000",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(ecriture)?,
        };
        fin(tx).await?;
        // Un élève protégé n'est jamais proposé à qui ne doit pas le voir.
        self.retirer_eleves_caches(etab, a.user_id, a.role, &mut candidats, |c| c.0)
            .await?;
        let mut sortie = Vec::new();
        for f in &b.fichiers {
            let lu = nom_fichier(&f.nom_fichier)
                .and_then(|n| pdf_entrant(&f.fichier_base64).map(|p| (n, p)));
            let (nom, (pdf, empreinte)) = match lu {
                Ok(v) => v,
                Err(EntDbError::Refus(_, m)) => {
                    sortie.push(ResultatImportDto {
                        nom_fichier: f.nom_fichier.chars().take(200).collect(),
                        id: None,
                        refus: Some(m.to_string()),
                        eleve_propose: None,
                    });
                    continue;
                }
                Err(e) => return Err(e),
            };
            let mut tx = tenant(self.pool(), etab).await?;
            let deja: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_stage_import
                  WHERE etablissement_id = $1 AND empreinte = $2 AND etat <> 'rejetee'",
            )
            .bind(etab)
            .bind(&empreinte)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?;
            if deja.is_some() {
                sortie.push(ResultatImportDto {
                    nom_fichier: nom,
                    id: None,
                    refus: Some("ce fichier a déjà été importé".to_string()),
                    eleve_propose: None,
                });
                continue;
            }
            let propose = proposer(&nom, &candidats);
            let cle = ent_object::ObjectStore::key_for(etab, "stages", Uuid::new_v4(), "pdf");
            let info = self.objet_put(&cle, &pdf).await?;
            crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf"))
                .await?;
            let personne = personne_de(&mut tx, etab, a.user_id).await?;
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_stage_import (id, etablissement_id, source, nom_fichier, cle_objet, empreinte,
                                               periode_id, eleve_propose_id, cree_par_personne_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(id)
            .bind(etab)
            .bind(&b.source)
            .bind(&nom)
            .bind(&cle)
            .bind(&empreinte)
            .bind(b.periode_id)
            .bind(propose.as_ref().map(|p| p.0))
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
            sortie.push(ResultatImportDto {
                nom_fichier: nom,
                id: Some(id),
                refus: None,
                eleve_propose: propose.map(|p| p.1),
            });
        }
        Ok(sortie)
    }

    /// Les imports, ceux à vérifier d'abord (`stages.preparer`).
    pub async fn imports_stage_for_actor(&self, a: &Acteur<'_>) -> R<Vec<ImportConventionDto>> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let mut l = lire_imports(&mut tx, etab, None).await?;
        fin(tx).await?;
        self.retirer_eleves_caches(etab, a.user_id, a.role, &mut l, |i| {
            i.eleve_id.or(i.eleve_propose_id).unwrap_or_else(Uuid::nil)
        })
        .await?;
        Ok(l.into_iter().map(dto_import).collect())
    }

    /// Le PDF importé, à lire avant de confirmer.
    pub async fn pdf_import_stage_for_actor(&self, a: &Acteur<'_>, id: Uuid) -> R<Vec<u8>> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let (cle, eleve): (String, Option<Uuid>) = sqlx::query_as(
            "SELECT cle_objet, COALESCE(eleve_id, eleve_propose_id) FROM ent_stage_import
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        if let Some(e) = eleve {
            self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, e)
                .await?;
        }
        fin(tx).await?;
        self.objet_get(&cle).await
    }

    /// Un humain rattache le document à l'élève et coche les signatures qu'il y voit. Toutes les signatures
    /// exigées : le stage est `signe`. Sinon l'import reste à vérifier, avec la liste des manquantes (R-SG18).
    pub async fn confirmer_import_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: ConfirmerImportBody,
    ) -> R<ImportConventionDto> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let coches = drapeaux(&b.signatures)?;
        if b.au < b.du {
            return Err(invalide("la date de fin précède la date de début"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let r: Option<(String, String)> = sqlx::query_as(
            "SELECT etat, source FROM ent_stage_import WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (etat, source) = r.ok_or_else(introuvable)?;
        if etat != "a_verifier" {
            return Err(refus(RefusMetier::Conflit, "ce document a déjà été traité"));
        }
        let eleve: Option<(Option<NaiveDate>,)> = sqlx::query_as(
            "SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (naissance,) = eleve.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, b.eleve_id)
            .await?;
        let dispositif = match b.periode_id {
            Some(p) => periode(&mut tx, etab, p).await?.dispositif,
            None => b
                .dispositif_code
                .clone()
                .ok_or_else(|| invalide("choisissez la période ou le dispositif"))?,
        };
        let actif: Option<(bool,)> = sqlx::query_as(
            "SELECT actif FROM ent_stage_dispositif_etab WHERE etablissement_id = $1 AND dispositif_code = $2",
        )
        .bind(etab)
        .bind(&dispositif)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        if actif != Some((true,)) {
            return Err(refus(
                RefusMetier::Conflit,
                "ce dispositif n'est pas activé",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_import SET eleve_id = $3, periode_id = $4, sig_etablissement = $5, sig_organisme = $6,
                    sig_responsables = $7, sig_eleve = $8, sig_tuteur = $9, sig_referent = $10
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.eleve_id)
        .bind(b.periode_id)
        .bind(coches[0])
        .bind(coches[1])
        .bind(coches[2])
        .bind(coches[3])
        .bind(coches[4])
        .bind(coches[5])
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let manquantes: Vec<String> = signatures_exigees(&dispositif, majeur_au(naissance, b.du))
            .into_iter()
            .filter(|c| !b.signatures.iter().any(|s| s == c))
            .map(str::to_string)
            .collect();
        if manquantes.is_empty() {
            verifier_references(
                &mut tx,
                etab,
                &dispositif,
                b.periode_id,
                Some(b.entreprise_id),
                None,
                [None, None],
                None,
                Some(b.du),
                Some(b.au),
                None,
            )
            .await?;
            let personne = personne_de(&mut tx, etab, a.user_id).await?;
            // Seul un dossier encore « en recherche » est repris ; un second lieu ouvre un second dossier.
            let ouvert: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_stage
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND dispositif_code = $3
                    AND periode_id IS NOT DISTINCT FROM $4 AND etat = 'recherche'
                  ORDER BY cree_le, id LIMIT 1 FOR UPDATE",
            )
            .bind(etab)
            .bind(b.eleve_id)
            .bind(&dispositif)
            .bind(b.periode_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?;
            let stage = match ouvert {
                Some((s,)) => s,
                None => {
                    let s = Uuid::new_v4();
                    sqlx::query(
                        "INSERT INTO ent_stage (id, etablissement_id, eleve_id, periode_id, dispositif_code, cree_par_personne_id)
                         VALUES ($1, $2, $3, $4, $5, $6)",
                    )
                    .bind(s)
                    .bind(etab)
                    .bind(b.eleve_id)
                    .bind(b.periode_id)
                    .bind(&dispositif)
                    .bind(personne)
                    .execute(&mut *tx)
                    .await
                    .map_err(ecriture)?;
                    s
                }
            };
            let source_stage = if source == "papier" {
                "papier"
            } else {
                "import_plateforme"
            };
            sqlx::query(
                "UPDATE ent_stage SET entreprise_id = $3, du = $4, au = $5, etat = 'signe', source = $6,
                        version = version + 1, modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(stage)
            .bind(b.entreprise_id)
            .bind(b.du)
            .bind(b.au)
            .bind(source_stage)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            sqlx::query(
                "UPDATE ent_stage_import SET etat = 'confirmee', stage_id = $3, decide_le = now(),
                        decide_par_personne_id = $4 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(stage)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            journaliser(
                &mut tx,
                etab,
                stage,
                "convention_importee",
                None,
                Some("signe"),
                None,
                personne,
            )
            .await?;
            evenement(
                &mut tx,
                etab,
                "stages.convention_importee",
                stage,
                a.user_id,
                json!({ "stage_id": stage, "eleve_id": b.eleve_id, "du": b.du.to_string(), "au": b.au.to_string() }),
            )
            .await?;
        }
        let ligne = lire_imports(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        fin(tx).await?;
        let mut dto = dto_import(ligne);
        if dto.etat == "a_verifier" {
            dto.manquantes = manquantes;
        }
        Ok(dto)
    }

    /// Écarte un document importé (mauvais fichier, doublon, illisible).
    pub async fn rejeter_import_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: RejeterImportBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let motif = texte(Some(&b.motif), 300, "motif trop long")?
            .ok_or_else(|| invalide("indiquez le motif"))?;
        let mut tx = tenant(self.pool(), etab).await?;
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        let n = sqlx::query(
            "UPDATE ent_stage_import SET etat = 'rejetee', motif_rejet = $3, decide_le = now(), decide_par_personne_id = $4
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'a_verifier'",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "ce document n'est plus à vérifier",
            ));
        }
        fin(tx).await
    }

    // ───────────────────────── Immersion d'élèves extérieurs (STG-312) ─────────────────────────

    /// `(stages.preparer ou lecture à l'établissement, personne de l'appelant)`.
    async fn portee_immersion(&self, a: &Acteur<'_>) -> R<(bool, Option<Uuid>)> {
        let etab = a.etablissement_id;
        let tous = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?
            || self
                .peut_lire_stages_etablissement(etab, a.user_id, a.role)
                .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        fin(tx).await?;
        Ok((tous, moi))
    }

    /// Les immersions : toutes pour l'équipe des stages, sinon celles dont on est le référent.
    pub async fn immersions_stage_for_actor(&self, a: &Acteur<'_>) -> R<Vec<ImmersionDto>> {
        let etab = a.etablissement_id;
        let (tous, moi) = self.portee_immersion(a).await?;
        let referent = if tous {
            None
        } else {
            Some(moi.ok_or(EntDbError::Forbidden)?)
        };
        let mut tx = tenant(self.pool(), etab).await?;
        let l = lire_immersions(&mut tx, etab, None, referent).await?;
        fin(tx).await?;
        if !tous && l.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        Ok(l)
    }

    pub async fn creer_immersion_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        b: CreerImmersionBody,
    ) -> R<ImmersionDto> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let requis = |v: &str, max: usize, manque: &'static str| -> R<String> {
            texte(Some(v), max, "texte trop long")?.ok_or_else(|| invalide(manque))
        };
        let nom = requis(&b.nom, 80, "indiquez le nom")?;
        let prenom = requis(&b.prenom, 80, "indiquez le prénom")?;
        let origine = requis(
            &b.etablissement_origine,
            160,
            "indiquez l'établissement d'origine",
        )?;
        let accueil = requis(
            &b.accueil,
            160,
            "indiquez la formation ou l'atelier d'accueil",
        )?;
        let contact = texte(b.contact_origine.as_deref(), 160, "contact trop long")?;
        if b.au < b.du
            || (b.au - b.du).num_days() > 14
            || !(1..=5).contains(&jours_ouvrables(b.du, b.au).len())
        {
            return Err(invalide("une immersion dure de un à cinq jours ouvrables"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        if let Some(r) = b.referent_personne_id {
            let ok: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(r)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?;
            if ok.is_none() {
                return Err(invalide("référent inconnu"));
            }
        }
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_immersion (id, etablissement_id, nom, prenom, majeur, etablissement_origine,
                    contact_origine, accueil, referent_personne_id, du, au, cree_par_personne_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(&nom)
        .bind(&prenom)
        .bind(b.majeur)
        .bind(&origine)
        .bind(contact.as_deref())
        .bind(&accueil)
        .bind(b.referent_personne_id)
        .bind(b.du)
        .bind(b.au)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        // Ni nom ni établissement d'origine dans l'événement.
        evenement(
            &mut tx,
            etab,
            "stages.immersion",
            id,
            a.user_id,
            json!({ "immersion_id": id, "du": b.du.to_string(), "au": b.au.to_string() }),
        )
        .await?;
        let dto = lire_immersions(&mut tx, etab, Some(id), None)
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        fin(tx).await?;
        Ok(dto)
    }

    /// Dépose la convention entre établissements et constate ses signatures une à une.
    pub async fn convention_immersion_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: ConventionImmersionBody,
    ) -> R<ImmersionDto> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let r: Option<(Option<String>, bool)> = sqlx::query_as(
            "SELECT cle_objet, annulee_le IS NOT NULL FROM ent_stage_immersion
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (ancienne, annulee) = r.ok_or_else(introuvable)?;
        if annulee {
            return Err(refus(RefusMetier::Conflit, "cette immersion est annulée"));
        }
        let nouvelle = match b.fichier_base64.as_deref() {
            Some(f) => {
                let (pdf, _) = pdf_entrant(f)?;
                let cle = ent_object::ObjectStore::key_for(etab, "stages", Uuid::new_v4(), "pdf");
                let info = self.objet_put(&cle, &pdf).await?;
                crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf"))
                    .await?;
                Some(cle)
            }
            None => None,
        };
        if nouvelle.is_none() && ancienne.is_none() {
            return Err(invalide("déposez la convention en PDF"));
        }
        sqlx::query(
            "UPDATE ent_stage_immersion SET cle_objet = COALESCE($3, cle_objet), signe_origine = $4,
                    signe_accueil = $5, signe_responsables = $6 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(nouvelle.as_deref())
        .bind(b.signe_origine)
        .bind(b.signe_accueil)
        .bind(b.signe_responsables)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let dto = lire_immersions(&mut tx, etab, Some(id), None)
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        fin(tx).await?;
        if let (Some(_), Some(a)) = (nouvelle, ancienne) {
            if let Err(e) = self.objet_supprimer(&a).await {
                tracing::warn!("stages : ancienne convention d'immersion non effacée : {e}");
            }
        }
        Ok(dto)
    }

    /// La convention d'immersion déposée.
    pub async fn pdf_immersion_stage_for_actor(&self, a: &Acteur<'_>, id: Uuid) -> R<Vec<u8>> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let cle: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT cle_objet FROM ent_stage_immersion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let cle = cle.and_then(|c| c.0).ok_or_else(introuvable)?;
        self.objet_get(&cle).await
    }

    /// Présence constatée un jour de l'immersion (référent ou `stages.preparer`), convention signée exigée.
    pub async fn presence_immersion_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: PresenceImmersionBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let preparer = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        let i = lire_immersions(&mut tx, etab, Some(id), None).await?.pop();
        let referent = moi.is_some() && i.as_ref().is_some_and(|i| i.referent_personne_id == moi);
        if !preparer && !referent {
            return Err(EntDbError::Forbidden);
        }
        let i = i.ok_or_else(introuvable)?;
        if i.etat != "convention_signee" {
            return Err(refus(
                RefusMetier::Conflit,
                "la convention n'est pas signée par tous : l'élève n'est pas accueilli",
            ));
        }
        if b.jour < i.du || b.jour > i.au || b.jour > jour_etab(&mut tx, etab).await? {
            return Err(invalide("ce jour n'est pas un jour passé de l'immersion"));
        }
        sqlx::query(
            "INSERT INTO ent_stage_immersion_presence (id, etablissement_id, immersion_id, jour, present, modifie_par_personne_id)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, immersion_id, jour) DO UPDATE SET
                present = EXCLUDED.present, modifie_le = now(), modifie_par_personne_id = EXCLUDED.modifie_par_personne_id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(b.jour)
        .bind(b.present)
        .bind(moi)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await
    }

    pub async fn annuler_immersion_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: AnnulerImmersionBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let motif = texte(Some(&b.motif), 300, "motif trop long")?
            .ok_or_else(|| invalide("indiquez le motif"))?;
        let mut tx = tenant(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_stage_immersion SET annulee_le = now(), annulation_motif = $3
              WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "cette immersion n'existe pas ou est déjà annulée",
            ));
        }
        fin(tx).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn deux_lieux_couvrent_la_sequence_un_seul_ne_suffit_pas() {
        let attendus = jours_ouvrables(j(6, 15), j(6, 26));
        assert_eq!(attendus.len(), 10);
        let s1 = ("signe".to_string(), Some(j(6, 15)), Some(j(6, 19)));
        let s2 = ("trouve".to_string(), Some(j(6, 22)), Some(j(6, 26)));
        assert_eq!(
            situation(std::slice::from_ref(&s1), &attendus),
            ("incomplet", 5)
        );
        assert_eq!(situation(&[s1.clone(), s2], &attendus), ("trouve", 10));
        assert_eq!(situation(&[], &attendus).0, "sans_dossier");
    }

    #[test]
    fn signatures_selon_majorite_et_dispositif() {
        assert_eq!(
            signatures_exigees("seconde_gt", false),
            ["etablissement", "organisme", "responsables"]
        );
        assert!(signatures_exigees("pfmp", true).contains(&"eleve"));
        assert!(signatures_exigees("pfmp", true).contains(&"referent"));
        assert!(!majeur_au(None, j(6, 1)));
        assert!(majeur_au(NaiveDate::from_ymd_opt(2008, 6, 1), j(6, 1)));
    }

    #[test]
    fn rapprochement_seulement_sans_ambiguite() {
        let a = (Uuid::from_u128(1), "Le Goff".to_string(), "Zoé".to_string());
        let b = (Uuid::from_u128(2), "Martin".to_string(), "Zoé".to_string());
        let l = [a, b];
        assert_eq!(
            proposer("convention_LE-GOFF_zoe.pdf", &l).map(|p| p.0),
            Some(Uuid::from_u128(1))
        );
        assert_eq!(proposer("zoe.pdf", &l), None);
        assert_eq!(proposer("martin_zoe_le_goff.pdf", &l), None);
    }
}
