//! Import d'élèves en lot avec prévisualisation et rejets ligne à ligne
//! (socle 2, lot S2-3 ; IOP-01 au format documenté, IOP-04 ; A18).
//!
//! Les formats nationaux (AAF pour le public, exports BEE) ne sont pas encore
//! disponibles (`INTEROPERABILITE_NATIONALE.md` : spécifications sur demande) :
//! ce moteur lit le format **`scolia_eleves_v1`** documenté dans
//! `docs/SOCLE2_DOMAINES.md` §6.3 ; un lecteur AAF/BEE n'aura qu'à produire les
//! mêmes lignes.
//!
//! Règles : prévisualiser n'écrit aucun élève ; appliquer crée seulement les
//! lignes « à créer » ; rapprochement par INE puis par identité (nom, prénom,
//! date de naissance) ; un élève déjà présent n'est **jamais modifié** (ligne
//! « existant ») ; chaque rejet porte ses motifs et se traite à part (ignorer
//! ou corriger puis créer).

// Lignes SQL lues en tuples (requêtes ponctuelles) : types longs assumés.
#![allow(clippy::type_complexity)]

use crate::classes_rentree::Issue;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_types::echanges_ecrans::AnnulationImportDto;
use ent_types::inscriptions::{
    ChangementClasseImportDto, FoyerParentsImportDto, ImportBody, LigneImportDto, LotImportDto,
    TraiterLigneBody,
};
use serde_json::{json, Map, Value};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};
use unicode_normalization::UnicodeNormalization as _;
use uuid::Uuid;

use crate::dossier_personnes;
use crate::eleve_ports;
use crate::outbox::Publier;
use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const FORMAT_ELEVES_V1: &str = "scolia_eleves_v1";
/// Colonnes reconnues (en-tête obligatoire, ordre libre, `;` comme séparateur).
pub const COLONNES: [&str; 19] = [
    "nom",
    "prenom",
    "date_naissance",
    "sexe",
    "ine",
    "classe",
    "regime",
    "resp1_nom",
    "resp1_prenom",
    "resp1_email",
    "resp1_telephone",
    "resp1_lien",
    "resp2_nom",
    "resp2_prenom",
    "resp2_email",
    "resp2_telephone",
    "resp2_lien",
    "resp1_legal",
    "resp2_legal",
];
pub const LIGNES_MAX: usize = 5000;
/// Longueur maximale d'une valeur de colonne (contrainte `ent_import_ligne_valeurs_chk`, D-036).
pub const VALEUR_MAX: usize = 4000;

/// Ne nomme ni la personne ni la mesure : la direction seule vérifie.
const ALERTE_RESPONSABLE_PROTEGE: &str =
    "à vérifier avec la direction avant de valider : un responsable \
de cette ligne existe peut-être déjà ; il serait créé en double, sans les précautions de sa fiche";

/// SQL d'écriture d'une ligne dans les colonnes typées de `ent_import_ligne` (D-036) : la ligne
/// (clés = [`COLONNES`], valeurs textuelles) transite en JSON de paramètre et est éclatée par
/// `jsonb_to_record` ; rien n'est stocké en JSON.
fn definition_colonnes() -> String {
    COLONNES
        .iter()
        .map(|c| format!("{c} text"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn sql_insertion_ligne() -> String {
    format!(
        "INSERT INTO ent_import_ligne (id, etablissement_id, lot_id, numero, {cols}, statut, motifs, eleve_id)
         SELECT $1,$2,$3,$4, {dcols}, $6,$7,$8 FROM jsonb_to_record($5::jsonb) AS d({def})",
        cols = COLONNES.join(", "),
        dcols = COLONNES.iter().map(|c| format!("d.{c}")).collect::<Vec<_>>().join(", "),
        def = definition_colonnes()
    )
}

fn sql_maj_ligne() -> String {
    format!(
        "UPDATE ent_import_ligne AS l SET statut = $2, motifs = $3, eleve_id = $4, {sets},
                traite_par = $6, traite_le = now()
           FROM jsonb_to_record($5::jsonb) AS d({def}) WHERE l.id = $1 AND l.etablissement_id = $7",
        sets = COLONNES
            .iter()
            .map(|c| format!("{c} = d.{c}"))
            .collect::<Vec<_>>()
            .join(", "),
        def = definition_colonnes()
    )
}
pub const TAILLE_MAX: usize = 2 * 1024 * 1024;

fn db(err: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("imports", err))
}

/// Une seule écriture d'import à la fois par établissement : deux lots validés en même temps ne
/// voient pas les élèves l'un de l'autre et les créeraient deux fois.
async fn verrouiller_imports_tx(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent-import:' || $1::text, 0))")
        .bind(etab)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(msg)
}

/// Découpe le fichier en enregistrements (`;`) : (ligne de début, champs). Un guillemet n'ouvre
/// un champ cité qu'en tête de champ (`""` y vaut un guillemet) ; ailleurs c'est un caractère.
/// Un retour à la ligne dans un champ cité devient une espace.
fn enregistrements(s: &str) -> Result<Vec<(i32, Vec<String>)>, EntDbError> {
    let mut out = Vec::new();
    let mut champs: Vec<String> = Vec::new();
    let mut cur = String::new();
    let (mut cite, mut ligne, mut debut) = (false, 1_i32, 1_i32);
    let mut cite_multiligne = false;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if cite && it.peek() == Some(&'"') => {
                cur.push('"');
                it.next();
            }
            '"' if cite => {
                // Deux guillemets parasites absorberaient des lignes entières, sans rejet.
                if cite_multiligne && cur.contains(';') {
                    return Err(invalide(
                        "guillemet ouvert sur une ligne et refermé sur une autre : à corriger dans le fichier",
                    ));
                }
                cite = false;
                cite_multiligne = false;
            }
            '"' if cur.trim().is_empty() => {
                cur.clear();
                cite = true;
            }
            ';' if !cite => champs.push(std::mem::take(&mut cur).trim().to_string()),
            '\r' | '\n' => {
                if c == '\r' && it.peek() == Some(&'\n') {
                    it.next();
                }
                ligne = ligne.saturating_add(1);
                if cite {
                    cite_multiligne = true;
                    cur.push(' ');
                    continue;
                }
                champs.push(std::mem::take(&mut cur).trim().to_string());
                out.push((debut, std::mem::take(&mut champs)));
                debut = ligne;
            }
            _ => cur.push(c),
        }
    }
    if cite {
        return Err(invalide("guillemet ouvert et jamais refermé"));
    }
    if !cur.is_empty() || !champs.is_empty() {
        champs.push(cur.trim().to_string());
        out.push((debut, champs));
    }
    Ok(out)
}

/// Découpe une ligne CSV (`;`), guillemets doubles et `""` gérés.
pub fn decouper_ligne(l: &str) -> Vec<String> {
    enregistrements(l)
        .ok()
        .and_then(|e| e.into_iter().next())
        .map(|(_, c)| c)
        .unwrap_or_default()
}

/// Lignes brutes : (numéro de ligne du fichier, colonnes → valeurs non vides).
pub fn lire_csv(contenu: &str) -> Result<Vec<(i32, BTreeMap<String, String>)>, EntDbError> {
    if contenu.len() > TAILLE_MAX {
        return Err(invalide("fichier trop volumineux (2 Mo au plus)"));
    }
    let contenu = contenu.trim_start_matches('\u{feff}');
    // Les lignes entièrement vides (`;;;;` en fin de fichier tableur) ne comptent pas.
    let mut lignes = enregistrements(contenu)?
        .into_iter()
        .filter(|(_, c)| c.iter().any(|v| !v.is_empty()));
    let Some((_, entete)) = lignes.next() else {
        return Err(invalide("fichier vide"));
    };
    let entete: Vec<String> = entete.into_iter().map(|c| c.to_lowercase()).collect();
    for (i, c) in entete.iter().enumerate() {
        // Colonne sans titre (`;` final) : ignorée.
        if c.is_empty() {
            continue;
        }
        if !COLONNES.contains(&c.as_str()) {
            return Err(invalide(
                "colonne inconnue dans l'en-tête (colonnes séparées par des points-virgules ; voir le format scolia_eleves_v1)",
            ));
        }
        if entete[..i].contains(c) {
            return Err(invalide("colonne présente deux fois dans l'en-tête"));
        }
    }
    for obligatoire in ["nom", "prenom", "date_naissance"] {
        if !entete.iter().any(|c| c == obligatoire) {
            return Err(invalide(
                "en-tête incomplet : nom, prenom et date_naissance sont obligatoires",
            ));
        }
    }
    let mut out = Vec::new();
    for (numero, valeurs) in lignes {
        if out.len() >= LIGNES_MAX {
            return Err(invalide("trop de lignes (5000 au plus)"));
        }
        if valeurs.iter().skip(entete.len()).any(|v| !v.is_empty()) {
            return Err(invalide(
                "une ligne a plus de valeurs que l'en-tête n'a de colonnes (point-virgule en trop ?)",
            ));
        }
        let mut m = BTreeMap::new();
        for (c, v) in entete.iter().zip(valeurs) {
            if v.chars().count() > VALEUR_MAX {
                return Err(invalide("valeur trop longue (4000 caractères au plus)"));
            }
            if !v.is_empty() && !c.is_empty() {
                // Accents composés : un fichier venu d'un Mac ne doit pas créer de doublon.
                m.insert(c.clone(), v.nfc().collect::<String>());
            }
        }
        // PA-10 : colonne « responsable légal » présente mais vide pour un responsable nommé :
        // le doute ne donne aucun droit.
        for n in ["resp1", "resp2"] {
            let cle = format!("{n}_legal");
            if entete.contains(&cle) && m.contains_key(&format!("{n}_nom")) {
                m.entry(cle).or_insert_with(|| "non".into());
            }
        }
        out.push((numero, m));
    }
    Ok(out)
}

/// Clé de comparaison d'un nom : sans accents, casse ni ponctuation (comme la recherche élève).
fn cle_nom(s: &str) -> String {
    domain_eleve::cle_nom_doublon(&s.nfc().collect::<String>())
}

/// Date `JJ/MM/AAAA` ou `AAAA-MM-JJ`.
pub fn lire_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%d/%m/%Y")
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d"))
        .ok()
        // « 01/04/14 » (fichier repassé par un tableur) n'est pas un élève né en l'an 14.
        .filter(|d| d.year() >= 1900)
}

/// Ligne validée (sans base) : motifs de rejet propres à la ligne.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LigneValide {
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub sexe: Option<String>,
    pub ine: Option<String>,
    pub classe: Option<String>,
    pub regime: Option<String>,
    pub responsables: Vec<Resp>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resp {
    pub nom: String,
    pub prenom: Option<String>,
    pub email: Option<String>,
    pub telephone: Option<String>,
    pub lien: String,
    /// Responsable légal : autorité parentale et droits. Toute valeur de `respN_legal` autre que
    /// « oui », absence comprise, vaut non (PA-10) ; l'aperçu écrit le choix de l'importateur.
    pub legal: bool,
}

pub fn valider_ligne(m: &BTreeMap<String, String>) -> (LigneValide, Vec<String>) {
    let mut motifs = Vec::new();
    let g = |k: &str| m.get(k).cloned();
    let nom = g("nom").unwrap_or_default();
    let prenom = g("prenom").unwrap_or_default();
    if nom.is_empty() || nom.chars().count() > 120 {
        motifs.push("nom manquant ou trop long".to_string());
    }
    if prenom.is_empty() || prenom.chars().count() > 120 {
        motifs.push("prénom manquant ou trop long".to_string());
    }
    let date_naissance = match g("date_naissance") {
        None => {
            motifs.push("date de naissance manquante".to_string());
            None
        }
        Some(d) => {
            let v = lire_date(&d);
            if v.is_none() {
                motifs.push("date de naissance illisible (JJ/MM/AAAA)".to_string());
            }
            v
        }
    };
    let sexe = match g("sexe").map(|s| s.to_uppercase()) {
        None => None,
        Some(s) if s == "F" || s == "M" => Some(s),
        Some(_) => {
            motifs.push("sexe : F ou M".to_string());
            None
        }
    };
    let ine = match g("ine") {
        None => None,
        Some(i) => match domain_eleve::normalize_ine(&i) {
            Ok(i) => Some(i),
            Err(_) => {
                motifs.push("INE invalide".to_string());
                None
            }
        },
    };
    let regime = match g("regime").map(|r| r.to_lowercase()) {
        None => None,
        Some(r) if ["externe", "demi_pension", "interne"].contains(&r.as_str()) => Some(r),
        Some(_) => {
            motifs.push("régime inconnu (externe, demi_pension, interne)".to_string());
            None
        }
    };
    let mut responsables = Vec::new();
    for n in ["resp1", "resp2"] {
        let Some(rnom) = g(&format!("{n}_nom")) else {
            if [
                format!("{n}_email"),
                format!("{n}_prenom"),
                format!("{n}_telephone"),
            ]
            .iter()
            .any(|k| m.contains_key(k))
            {
                motifs.push(format!("{n} : nom manquant"));
            }
            continue;
        };
        if rnom.chars().count() > 120
            || g(&format!("{n}_prenom")).is_some_and(|p| p.chars().count() > 120)
        {
            motifs.push(format!("{n} : nom ou prénom trop long"));
        }
        if g(&format!("{n}_telephone")).is_some_and(|t| t.len() > 40) {
            motifs.push(format!("{n} : téléphone trop long (40 au plus)"));
        }
        let email = g(&format!("{n}_email")).map(|e| e.to_lowercase());
        if let Some(e) = &email {
            if crate::inscriptions::normaliser_email(e).is_err() {
                motifs.push(format!("{n} : e-mail mal formé"));
            }
        }
        let lien = g(&format!("{n}_lien"))
            .map(|l| l.to_lowercase())
            .unwrap_or_else(|| "autre".into());
        if !["mere", "pere", "tuteur", "autre"].contains(&lien.as_str()) {
            motifs.push(format!("{n} : lien inconnu (mere, pere, tuteur, autre)"));
        }
        let legal = match g(&format!("{n}_legal")).map(|v| v.to_lowercase()) {
            Some(v) if v == "oui" => true,
            None => false,
            Some(v) if v == "non" => false,
            Some(_) => {
                motifs.push(format!("{n} : responsable légal « oui » ou « non »"));
                false
            }
        };
        responsables.push(Resp {
            nom: rnom,
            prenom: g(&format!("{n}_prenom")),
            email,
            telephone: g(&format!("{n}_telephone")),
            lien,
            legal,
        });
    }
    if let [a, b] = responsables.as_slice() {
        if a.email == b.email
            && a.lien == b.lien
            && cle_nom(&a.nom) == cle_nom(&b.nom)
            && a.prenom.as_deref().map(cle_nom) == b.prenom.as_deref().map(cle_nom)
        {
            motifs.push("resp2 : même personne que resp1".to_string());
        }
    }
    (
        LigneValide {
            nom,
            prenom,
            date_naissance,
            sexe,
            ine,
            classe: g("classe"),
            regime,
            responsables,
        },
        motifs,
    )
}

fn cle_identite(l: &LigneValide) -> String {
    format!(
        "{}|{}|{}",
        cle_nom(&l.nom),
        cle_nom(&l.prenom),
        l.date_naissance.map(|d| d.to_string()).unwrap_or_default()
    )
}

#[derive(sqlx::FromRow)]
struct LigneRow {
    id: Uuid,
    numero: i32,
    donnees: Value,
    statut: String,
    motifs: Vec<String>,
    eleve_id: Option<Uuid>,
    #[sqlx(default)]
    classe_avant: Option<String>,
    #[sqlx(default)]
    classe_apres: Option<String>,
    #[sqlx(default)]
    classe_origine: Option<String>,
    #[sqlx(default)]
    classe_decision: Option<String>,
    #[sqlx(default)]
    resp_separes: bool,
}

/// Les deux responsables légaux d'une ligne (ceux qui partageraient un foyer), et la clé du couple.
fn couple_legal(m: &BTreeMap<String, String>) -> Option<(String, String)> {
    let (l, _) = valider_ligne(m);
    let legaux: Vec<&Resp> = l.responsables.iter().filter(|r| r.legal).collect();
    let [a, b] = legaux.as_slice() else {
        return None;
    };
    let nom = |r: &Resp| match &r.prenom {
        Some(p) => format!("{p} {}", r.nom),
        None => r.nom.clone(),
    };
    let cle = |r: &Resp| {
        format!(
            "{}|{}|{}",
            cle_nom(&r.nom),
            r.prenom.as_deref().map(cle_nom).unwrap_or_default(),
            r.email.as_deref().unwrap_or_default().to_lowercase()
        )
    };
    let mut cles = [cle(a), cle(b)];
    cles.sort();
    Some((format!("{} et {}", nom(a), nom(b)), cles.join("/")))
}

/// Lignes d'un lot avec les codes des classes du changement prévu.
const SQL_LIGNES: &str = "SELECT l.id, l.numero, ent_import_ligne_donnees(l) AS donnees, l.statut, l.motifs,
        l.eleve_id, l.classe_origine, l.classe_decision, l.resp_separes, av.code AS classe_avant, ap.code AS classe_apres
   FROM ent_import_ligne l
   LEFT JOIN ent_classe av ON av.etablissement_id = l.etablissement_id AND av.id = l.classe_avant_id
   LEFT JOIN ent_classe ap ON ap.etablissement_id = l.etablissement_id AND ap.id = l.classe_cible_id
  WHERE l.etablissement_id = $1";

fn ligne_dto(l: LigneRow) -> LigneImportDto {
    let m = donnees_map(&l.donnees);
    let changement_classe = match (l.classe_apres, l.classe_decision) {
        (Some(apres), Some(decision)) => Some(ChangementClasseImportDto {
            avant: l.classe_avant,
            apres,
            a_la_main: matches!(l.classe_origine.as_deref(), Some("saisie" | "sync_classe")),
            decision,
        }),
        _ => None,
    };
    // Le foyer ne se décide que pour un élève à créer (ou créé par ce lot).
    let foyer_parents = couple_legal(&m)
        .filter(|_| matches!(l.statut.as_str(), "a_creer" | "creee"))
        .map(|(parents, _)| FoyerParentsImportDto {
            parents,
            separes: l.resp_separes,
        });
    LigneImportDto {
        foyer_parents,
        id: l.id,
        numero: l.numero,
        statut: l.statut,
        motifs: l.motifs,
        eleve_nom: m.get("nom").cloned().unwrap_or_default(),
        eleve_prenom: m.get("prenom").cloned().unwrap_or_default(),
        eleve_id: l.eleve_id,
        changement_classe,
    }
}

pub(crate) fn donnees_map(v: &Value) -> BTreeMap<String, String> {
    v.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

impl PgEnt {
    /// Classes de l'année courante (code → id).
    async fn classes_courantes(&self, etab: Uuid) -> Result<HashMap<String, Uuid>, EntDbError> {
        let rows: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT lower(c.code), c.id FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND a.courante AND c.archivee_le IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().collect())
    }

    /// Statut d'une ligne contre la base : rejet, existant ou à créer.
    ///
    /// Lit **dans la transaction de l'appelant** (`conn`) : lors de l'application, une ligne
    /// créée plus haut dans le même lot est ainsi vue par les lignes suivantes (socle 9, X0 :
    /// le reclassement hors transaction pouvait créer deux fois le même élève).
    async fn classer_ligne(
        conn: &mut PgConnection,
        etab: Uuid,
        l: &LigneValide,
        mut motifs: Vec<String>,
        classes: &HashMap<String, Uuid>,
    ) -> Result<(String, Vec<String>, Option<Uuid>), EntDbError> {
        if let Some(c) = &l.classe {
            if !classes.contains_key(&c.to_lowercase()) {
                motifs.push("classe inconnue dans l'année courante".to_string());
            }
        }
        if !motifs.is_empty() {
            return Ok(("rejet".into(), motifs, None));
        }
        if let Some(ine) = &l.ine {
            let r: Option<(Uuid, String, String, Option<NaiveDate>)> = sqlx::query_as(
                "SELECT id, nom, prenom, date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND ine = $2",
            )
            .bind(etab)
            .bind(ine)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            if let Some((id, nom, prenom, naissance)) = r {
                let meme = cle_nom(&nom) == cle_nom(&l.nom)
                    && cle_nom(&prenom) == cle_nom(&l.prenom)
                    && (naissance.is_none() || naissance == l.date_naissance);
                return Ok(if meme {
                    ("existant".into(), Vec::new(), Some(id))
                } else {
                    (
                        "rejet".into(),
                        vec!["INE déjà attribué à un autre élève de l'établissement".to_string()],
                        None,
                    )
                });
            }
        }
        let (confirme, distincts) = crate::echanges_moteur::memoire_ligne_tx(conn, etab, l).await?;
        if let Some(id) = confirme {
            return Ok(("existant".into(), Vec::new(), Some(id)));
        }
        let r: Option<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT id, ine FROM ent_eleve
              WHERE etablissement_id = $1 AND date_naissance IS NOT DISTINCT FROM $4 AND NOT (id = ANY($5))
                AND ent_cle_recherche(nom) = ent_cle_recherche($2)
                AND ent_cle_recherche(prenom) = ent_cle_recherche($3)
                AND NOT EXISTS (SELECT 1 FROM ent_journal_modif j WHERE j.etablissement_id = $1
                                   AND j.eleve_id = ent_eleve.id AND j.action = 'creation_annulee')
              ORDER BY (ine IS NULL) DESC LIMIT 1",
        )
        .bind(etab)
        .bind(&l.nom)
        .bind(&l.prenom)
        .bind(l.date_naissance)
        .bind(&distincts)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(match r {
            // L'INE de la ligne n'est à personne et l'homonyme en porte un autre : deux élèves.
            Some((_, Some(_))) if l.ine.is_some() => (
                "rejet".into(),
                vec!["même nom, prénom et date de naissance qu'un élève portant un autre INE : à vérifier".to_string()],
                None,
            ),
            Some((id, _)) => ("existant".into(), Vec::new(), Some(id)),
            None => {
                if Self::responsable_protege_non_repris(conn, etab, l).await? {
                    motifs.push(ALERTE_RESPONSABLE_PROTEGE.to_string());
                }
                ("a_creer".into(), motifs, None)
            }
        })
    }

    /// Vrai si un responsable de la ligne correspond (e-mail ou nom) à une fiche protégée que
    /// l'import ne reprendra pas : il serait recréé sans ses précautions.
    async fn responsable_protege_non_repris(
        conn: &mut PgConnection,
        etab: Uuid,
        l: &LigneValide,
    ) -> Result<bool, EntDbError> {
        for r in &l.responsables {
            let (protege,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (
                    SELECT 1 FROM ent_personne p
                     WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL AND p.eleve_id IS NULL
                       AND (($2::text IS NOT NULL AND lower(p.email) = lower($2))
                            OR (ent_cle_recherche(p.nom) = ent_cle_recherche($3)
                                AND ent_cle_recherche(p.prenom) = ent_cle_recherche($4)))
                       -- Une fiche que l'import reprend ne crée pas de double.
                       AND NOT coalesce(p.user_id IS NULL AND p.source = 'reprise' AND lower(p.email) = lower($2)
                                AND ent_cle_recherche(p.nom) = ent_cle_recherche($3)
                                AND ent_cle_recherche(coalesce(p.prenom, '')) = ent_cle_recherche(coalesce($4, '')), false)
                       AND (EXISTS (SELECT 1 FROM ent_personne_reserve n
                                     WHERE n.etablissement_id = p.etablissement_id AND n.personne_id = p.id
                                       AND n.ne_pas_solliciter)
                            OR EXISTS (SELECT 1 FROM ent_adresse_protegee a
                                        WHERE a.etablissement_id = p.etablissement_id AND a.personne_id = p.id)
                            OR EXISTS (SELECT 1 FROM ent_eleve_lien k
                                        WHERE k.etablissement_id = p.etablissement_id AND k.personne_id = p.id
                                          AND ent_eleve_confidentiel(k.etablissement_id, k.eleve_id))))",
            )
            .bind(etab)
            .bind(r.email.as_deref())
            .bind(&r.nom)
            .bind(r.prenom.as_deref())
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if protege {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Contexte des garde-fous d'un import SIECLE (R-X5, R-X6) : UAI des sites et millésime de
    /// l'année courante. Exige le même droit que l'import lui-même.
    pub async fn contexte_import_siecle_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(Vec<String>, Option<i32>), EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        self.contexte_uai_annee(etab).await
    }

    /// UAI des sites actifs et millésime de l'année courante (garde-fous des imports nationaux).
    pub(crate) async fn contexte_uai_annee(
        &self,
        etab: Uuid,
    ) -> Result<(Vec<String>, Option<i32>), EntDbError> {
        use chrono::Datelike;
        let uai: Vec<(String,)> = sqlx::query_as(
            // L'UAI saisie à la création de l'établissement vaut aussi : sans site renseigné,
            // le fichier d'un autre établissement passait.
            "SELECT uai FROM ent_site WHERE etablissement_id = $1 AND actif AND uai IS NOT NULL AND btrim(uai) <> ''
             UNION
             SELECT uai FROM ent_etablissement_profil WHERE etablissement_id = $1 AND uai IS NOT NULL AND btrim(uai) <> ''",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let annee = self
            .referentiel_annee_courante(etab)
            .await?
            .map(|a| a.date_debut.year());
        Ok((uai.into_iter().map(|(u,)| u).collect(), annee))
    }

    /// IOP-01 : prévisualiser un fichier (aucun élève écrit).
    pub async fn previsualiser_import_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ImportBody,
    ) -> Result<LotImportDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let nom = b.nom_fichier.trim();
        if nom.is_empty() || nom.chars().count() > 200 {
            return Err(invalide(
                "nom de fichier obligatoire (200 caractères au plus)",
            ));
        }
        self.analyser_echange(nom, b.contenu.as_bytes())?;
        let lignes = lire_csv(&b.contenu)?;
        let classes = self.classes_courantes(etab).await?;
        // PA-10 : un responsable nommé sans colonne « responsable légal » prend le choix de la
        // personne qui importe (défaut : aucun droit). Le choix est conservé sur le lot.
        let mut lignes = lignes;
        let mut sans_colonne = std::collections::HashSet::new();
        for (numero, m) in &mut lignes {
            for n in ["resp1", "resp2"] {
                let cle = format!("{n}_legal");
                if m.contains_key(&format!("{n}_nom")) && !m.contains_key(&cle) {
                    let valeur = if b.tous_responsables_legaux {
                        "oui"
                    } else {
                        "non"
                    };
                    m.insert(cle, valeur.into());
                    sans_colonne.insert(*numero);
                }
            }
        }
        let choix = match (sans_colonne.is_empty(), b.tous_responsables_legaux) {
            (true, _) => "fichier",
            (false, true) => "tous_legaux",
            (false, false) => "aucun_droit",
        };
        let lot_id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_import_lot (id, etablissement_id, format, nom_fichier, cree_par, responsables_legaux)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(lot_id)
        .bind(etab)
        .bind(FORMAT_ELEVES_V1)
        .bind(nom)
        .bind(actor)
        .bind(choix)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut vus_ine: HashMap<String, i32> = HashMap::new();
        let mut vus: HashMap<String, (i32, Option<String>)> = HashMap::new();
        for (numero, m) in lignes {
            let (l, mut motifs) = valider_ligne(&m);
            if motifs.is_empty() {
                let identite = cle_identite(&l);
                if let Some(n) = l.ine.as_ref().and_then(|i| vus_ine.get(i)) {
                    motifs.push(format!("doublon dans le fichier (ligne {n})"));
                } else if let Some((n, ine)) = vus.get(&identite) {
                    motifs.push(if ine.is_some() && l.ine.is_some() {
                        format!("mêmes nom, prénom et date de naissance qu'à la ligne {n}, avec un autre INE : à vérifier")
                    } else {
                        format!("doublon dans le fichier (ligne {n})")
                    });
                } else {
                    if let Some(i) = &l.ine {
                        vus_ine.insert(i.clone(), numero);
                    }
                    vus.insert(identite, (numero, l.ine.clone()));
                }
            }
            let (statut, mut motifs, eleve_id) =
                Self::classer_ligne(&mut tx, etab, &l, motifs, &classes).await?;
            if statut == "a_creer" && choix == "aucun_droit" && sans_colonne.contains(&numero) {
                motifs.push("à vérifier : responsable sans aucun droit (colonne absente)".into());
            }
            let donnees: Map<String, Value> =
                m.into_iter().map(|(k, v)| (k, Value::String(v))).collect();
            let ligne_id = Uuid::new_v4();
            sqlx::query(&sql_insertion_ligne())
                .bind(ligne_id)
                .bind(etab)
                .bind(lot_id)
                .bind(numero)
                .bind(Value::Object(donnees))
                .bind(&statut)
                .bind(&motifs)
                .bind(eleve_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            if statut == "existant" {
                Self::evaluer_classe_ligne(
                    &mut tx,
                    etab,
                    ligne_id,
                    eleve_id,
                    l.classe.as_deref(),
                    &classes,
                )
                .await?;
            }
        }
        let (nb, rejets): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE statut = 'rejet') FROM ent_import_ligne WHERE etablissement_id = $1 AND lot_id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        crate::echanges_moteur::recevoir_tx(
            &mut tx,
            etab,
            actor,
            lot_id,
            nom,
            b.contenu.as_bytes(),
            i32::try_from(nb).unwrap_or(i32::MAX),
            i32::try_from(rejets).unwrap_or(i32::MAX),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.lot_import(etab, lot_id).await
    }

    /// Enregistre sur la ligne ce que le fichier changerait à la classe d'un élève présent.
    async fn evaluer_classe_ligne(
        conn: &mut PgConnection,
        etab: Uuid,
        ligne_id: Uuid,
        eleve_id: Option<Uuid>,
        classe: Option<&str>,
        classes: &HashMap<String, Uuid>,
    ) -> Result<(), EntDbError> {
        let cible = classe.and_then(|c| classes.get(&c.to_lowercase()).copied());
        let evaluation = match (eleve_id, cible) {
            (Some(e), Some(c)) => crate::classes_rentree::evaluer_tx(conn, etab, e, c).await?,
            _ => None,
        };
        let (avant, cible, origine, decision) = match evaluation {
            Some(v) => (v.avant, Some(v.cible), v.origine, Some(v.decision)),
            None => (None, None, None, None),
        };
        sqlx::query(
            "UPDATE ent_import_ligne
                SET classe_avant_id = $3, classe_cible_id = $4, classe_origine = $5, classe_decision = $6
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ligne_id)
        .bind(avant)
        .bind(cible)
        .bind(origine)
        .bind(decision)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    pub(crate) async fn exiger_import(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, Action::ImportsAppliquer)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn lot_import(&self, etab: Uuid, lot_id: Uuid) -> Result<LotImportDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lot: Option<(String, String, String, String)> = sqlx::query_as(
            "SELECT format, nom_fichier, statut, responsables_legaux FROM ent_import_lot WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (format, nom_fichier, statut, responsables_legaux) =
            lot.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let lignes = sqlx::query_as::<_, LigneRow>(&format!(
            "{SQL_LIGNES} AND l.lot_id = $2 ORDER BY l.numero"
        ))
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let compte = |s: &str| {
            i32::try_from(lignes.iter().filter(|l| l.statut == s).count()).unwrap_or(i32::MAX)
        };
        let mut avertissements = match responsables_legaux.as_str() {
            "aucun_droit" => vec![
                "Colonne « responsable légal » absente : les responsables sont \
                repris sans aucun droit, à vérifier. Pour les considérer tous légaux, relancez \
                l'aperçu en le choisissant."
                    .to_string(),
            ],
            "tous_legaux" => vec![
                "Colonne « responsable légal » absente : vous avez choisi de \
                considérer tous les responsables comme légaux (autorité parentale et droits)."
                    .to_string(),
            ],
            _ => Vec::new(),
        };
        if let Some(le) = crate::echanges_moteur::deja_recu_tx(&mut tx, etab, lot_id).await? {
            avertissements.push(format!(
                "Ce même fichier a déjà été déposé le {}. Vérifiez qu'il s'agit bien du plus récent.",
                le.format("%d/%m/%Y")
            ));
        }
        let reunis = lignes
            .iter()
            .filter(|l| {
                matches!(l.statut.as_str(), "a_creer" | "creee")
                    && !l.resp_separes
                    && couple_legal(&donnees_map(&l.donnees)).is_some()
            })
            .count();
        if reunis > 0 {
            avertissements.push(format!(
                "{reunis} élève(s) avec deux responsables légaux placés dans le même foyer, \
                 même s'ils sont séparés : le fichier ne le dit pas. Séparez les couples \
                 concernés avant de valider."
            ));
        }
        // Un export SIECLE liste tous les élèves présents : ceux qui n'y sont pas sont
        // peut-être partis. Rien n'est changé d'office, la sortie se saisit sur leur fiche.
        if nom_fichier.to_ascii_lowercase().ends_with(".xml") {
            let presents: Vec<Uuid> = lignes.iter().filter_map(|l| l.eleve_id).collect();
            let absents: Vec<(String, i64)> = sqlx::query_as(
                "SELECT btrim(nom || ' ' || prenom), count(*) OVER () FROM ent_eleve
                  WHERE etablissement_id = $1 AND status = 'actif' AND NOT (id = ANY($2))
                  ORDER BY nom, prenom LIMIT 5",
            )
            .bind(etab)
            .bind(&presents)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if let Some((_, total)) = absents.first() {
                let noms: Vec<&str> = absents.iter().map(|a| a.0.as_str()).collect();
                avertissements.push(format!(
                    "{total} élève(s) actif(s) ne figurent pas dans ce fichier ({}{}). S'ils sont \
                     partis, enregistrez leur sortie sur leur fiche : ils gardent sinon leur \
                     ancienne classe.",
                    noms.join(", "),
                    if *total > 5 { ", …" } else { "" }
                ));
            }
        }
        Ok(LotImportDto {
            responsables_legaux,
            avertissements,
            id: lot_id,
            format,
            nom_fichier,
            statut,
            nb_lignes: i32::try_from(lignes.len()).unwrap_or(i32::MAX),
            nb_a_creer: compte("a_creer"),
            nb_existantes: compte("existant"),
            nb_rejets: compte("rejet"),
            nb_creees: compte("creee"),
            nb_changements_classe: i32::try_from(
                lignes
                    .iter()
                    .filter(|l| {
                        matches!(l.classe_decision.as_deref(), Some("appliquer" | "changee"))
                    })
                    .count(),
            )
            .unwrap_or(i32::MAX),
            lignes: lignes.into_iter().map(ligne_dto).collect(),
        })
    }

    pub async fn lot_import_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<LotImportDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        self.lot_import(etab, lot_id).await
    }

    /// Crée l'élève d'une ligne valide (personnes, foyer, liens, affectation) **par les commandes
    /// des autres socles** : `eleve_ports::creer_eleve_tx` (socle 2), `integrer_declaration_tx`
    /// (socle 4) et l'affectation du référentiel. Ce module n'écrit lui-même dans aucune de leurs
    /// tables (test de garde `tests_garde_inscriptions`).
    ///
    /// Rapprochement : une fiche déjà créée **par un import** pour le même e-mail, et qui n'a pas
    /// de compte, est reprise (fratrie dans un même fichier) avec son foyer ; toute autre
    /// correspondance (compte existant, fiche saisie ailleurs, même nom seulement) donne une
    /// **nouvelle** fiche — jamais un lien implicite vers une personne existante (§2.2 n° 1).
    async fn creer_depuis_ligne(
        conn: &mut PgConnection,
        etab: Uuid,
        l: &LigneValide,
        classe_id: Option<Uuid>,
        lot_id: Uuid,
        actor: Uuid,
        parents_separes: bool,
    ) -> Result<Uuid, EntDbError> {
        let eleve_id = eleve_ports::creer_eleve_tx(
            conn,
            etab,
            &eleve_ports::NouvelEleve {
                nom: &l.nom,
                prenom: &l.prenom,
                ine: l.ine.as_deref(),
                sexe: l.sexe.as_deref(),
                date_naissance: l.date_naissance,
                naissance_commune: None,
                regime: l.regime.as_deref(),
                statut: eleve_ports::StatutInitial::Actif,
            },
            eleve_ports::OrigineFait {
                source: eleve_ports::SourceEleve::Import,
                source_ref: Some(lot_id),
            },
            actor,
        )
        .await?;
        if let Some(c) = classe_id {
            eleve_ports::affecter_arrivee_en_cours_d_annee_tx(conn, etab, eleve_id, c, "lot")
                .await?;
        }
        let mut declarations = Vec::new();
        let mut resolutions = Vec::new();
        // PA-10 : seul un responsable légal reçoit des droits, paie et partage le foyer.
        let payeur = l.responsables.iter().position(|r| r.legal);
        let premier_legal = l.responsables.first().is_some_and(|r| r.legal);
        for (i, r) in l.responsables.iter().enumerate() {
            let cle = Uuid::new_v4();
            let d = dossier_personnes::DeclarationResponsable {
                cle,
                rang: (i + 1) as i16,
                nom: r.nom.clone(),
                prenom: r.prenom.clone(),
                civilite: None,
                email: r.email.clone(),
                telephone: r.telephone.clone().filter(|t| t.len() <= 40),
                adresse: None,
                lien: r.lien.clone(),
                // Foyer du premier responsable partagé entre responsables légaux seulement.
                meme_foyer: r.legal && premier_legal && !(parents_separes && i > 0),
                autorite_parentale: r.legal,
                droits: dossier_personnes::DroitsDeclares {
                    notes: r.legal,
                    vs: r.legal,
                    justifier: r.legal,
                    sorties: false,
                },
                payeur: payeur == Some(i),
                part_paiement: (payeur == Some(i)).then_some(100),
                reserve: Default::default(),
            };
            let mut reprise: Option<(Uuid, Option<Uuid>)> = None;
            for c in dossier_personnes::correspondances_tx(conn, etab, &d).await? {
                // Même e-mail sans le même nom (grand-parent, conjoint) : deux personnes, pour
                // qu'aucune ne reçoive les droits de l'autre (PA-10).
                let meme_nom = cle_nom(&c.nom) == cle_nom(&r.nom)
                    && c.prenom.as_deref().map(cle_nom) == r.prenom.as_deref().map(cle_nom);
                // Une fiche déjà prise par l'autre responsable de la ligne n'est pas reprise deux fois.
                let deja_prise = resolutions.iter().any(|x: &dossier_personnes::Resolution| {
                    matches!(&x.personne, Some(dossier_personnes::ResolutionPersonne::MemePersonne(p)) if *p == c.personne_id)
                });
                if c.raison != "email" || c.a_un_compte || !meme_nom || deja_prise {
                    continue;
                }
                let (de_import,): (bool,) = sqlx::query_as(
                    "SELECT source = 'reprise' FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(c.personne_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                if de_import {
                    // Famille recomposée : on ne mêle pas les responsables de cette ligne à un
                    // foyer qui en compte un autre. Sans deux responsables légaux, seul un foyer
                    // unique est repris.
                    let mut foyer = None;
                    if l.responsables.iter().filter(|x| x.legal).count() > 1 {
                        let mut meilleur = 0;
                        for candidat in &c.foyers {
                            let membres: Vec<(String, Option<String>)> = sqlx::query_as(
                                "SELECT DISTINCT p.nom, p.prenom FROM ent_eleve_lien l
                                   JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
                                  WHERE l.etablissement_id = $1 AND l.foyer_id = $2 AND l.autorite_parentale",
                            )
                            .bind(etab)
                            .bind(candidat.foyer_id)
                            .fetch_all(&mut *conn)
                            .await
                            .map_err(db)?;
                            let tous_sur_la_ligne = membres.iter().all(|(n, p)| {
                                l.responsables.iter().enumerate().any(|(j, x)| {
                                    x.legal
                                        // Séparés : un foyer qui compte l'autre n'est pas repris.
                                        && (!parents_separes || j == i)
                                        && cle_nom(&x.nom) == cle_nom(n)
                                        && x.prenom.as_deref().map(cle_nom)
                                            == p.as_deref().map(cle_nom)
                                })
                            });
                            if tous_sur_la_ligne && membres.len() > meilleur {
                                meilleur = membres.len();
                                foyer = Some(candidat.foyer_id);
                            }
                        }
                    } else if let [f] = c.foyers.as_slice() {
                        foyer = Some(f.foyer_id);
                    }
                    reprise = Some((c.personne_id, foyer));
                    break;
                }
            }
            resolutions.push(match reprise {
                Some((p, Some(f))) => dossier_personnes::Resolution {
                    cle,
                    personne: Some(dossier_personnes::ResolutionPersonne::MemePersonne(p)),
                    foyer: Some(dossier_personnes::ResolutionFoyer::MemeFoyer(f)),
                },
                Some((p, None)) => dossier_personnes::Resolution {
                    cle,
                    personne: Some(dossier_personnes::ResolutionPersonne::MemePersonne(p)),
                    // Fiche reprise sans foyer unique : un nouveau foyer, explicite.
                    foyer: Some(dossier_personnes::ResolutionFoyer::NouveauFoyer),
                },
                None => dossier_personnes::Resolution {
                    cle,
                    personne: Some(dossier_personnes::ResolutionPersonne::NouvellePersonne),
                    foyer: None,
                },
            });
            declarations.push(d);
        }
        if !declarations.is_empty() {
            let integres = dossier_personnes::integrer_declaration_tx(
                conn,
                etab,
                eleve_id,
                &declarations,
                &resolutions,
                dossier_personnes::SourceLien::Import,
                actor,
            )
            .await?;
            // PA-10 : « sans aucun droit » vaut pour toutes les rubriques, pas seulement les notes
            // et la vie scolaire. La direction peut en ouvrir ensuite, personne par personne.
            for r in &integres.responsables {
                let legal = declarations
                    .iter()
                    .any(|d| d.cle == r.cle && d.autorite_parentale);
                if let (false, Some(lien)) = (legal, r.lien_id) {
                    dossier_personnes::fermer_rubriques_tx(
                        conn,
                        etab,
                        lien,
                        dossier_personnes::MOTIF_DROITS_FERMES_IMPORT,
                        actor,
                    )
                    .await?;
                }
            }
        }
        Ok(eleve_id)
    }

    /// Appliquer un lot prévisualisé : crée les lignes « à créer » (revérifiées),
    /// dans une seule transaction ; les rejets restent à traiter.
    pub async fn appliquer_import_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<LotImportDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let classes = self.classes_courantes(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller_imports_tx(&mut tx, etab).await?;
        let lot: Option<(String, String)> = sqlx::query_as(
            "SELECT statut, responsables_legaux FROM ent_import_lot
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let choix = match lot {
            None => return Err(EntDbError::Domain(DomainError::NotFound)),
            Some((s, _)) if s != "previsualise" => {
                return Err(EntDbError::ConflitDossier("lot déjà appliqué ou annulé"))
            }
            Some((_, c)) => c,
        };
        let complet: bool = sqlx::query_scalar("SELECT lower(nom_fichier) LIKE '%.xml' FROM ent_import_lot WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lot_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        crate::echanges_moteur::garde_fou_volume_tx(&mut tx, etab, lot_id, complet).await?;
        let lignes = sqlx::query_as::<_, LigneRow>(
            "SELECT id, numero, ent_import_ligne_donnees(l) AS donnees, statut, motifs, eleve_id,
                    resp_separes
               FROM ent_import_ligne l
              WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'a_creer' ORDER BY numero",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut creees = 0_i64;
        for lr in lignes {
            let (l, motifs) = valider_ligne(&donnees_map(&lr.donnees));
            // Revérification au moment d'appliquer (un élève a pu être créé entre-temps).
            let (statut, motifs, existant) =
                Self::classer_ligne(&mut tx, etab, &l, motifs, &classes).await?;
            if statut != "a_creer" {
                sqlx::query("UPDATE ent_import_ligne SET statut = $2, motifs = $3, eleve_id = $4 WHERE id = $1 AND etablissement_id = $5")
                    .bind(lr.id)
                    .bind(&statut)
                    .bind(&motifs)
                    .bind(existant)
                    .bind(etab)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                continue;
            }
            let classe = l
                .classe
                .as_ref()
                .and_then(|c| classes.get(&c.to_lowercase()).copied());
            let eleve_id =
                Self::creer_depuis_ligne(&mut tx, etab, &l, classe, lot_id, actor, lr.resp_separes)
                    .await?;
            sqlx::query(
                "UPDATE ent_import_ligne SET statut = 'creee', eleve_id = $2, traite_par = $3, traite_le = now()
                  WHERE id = $1 AND etablissement_id = $4",
            )
            .bind(lr.id)
            .bind(eleve_id)
            .bind(actor)
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            creees += 1;
        }
        let changees = self
            .appliquer_classes_du_lot(&mut tx, etab, actor, role, lot_id)
            .await?;
        // Élèves déjà connus sans régime : celui du fichier leur est donné.
        let connus: Vec<(Uuid, Value)> = sqlx::query_as(
            "SELECT eleve_id, ent_import_ligne_donnees(l) FROM ent_import_ligne l
              WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'existant'
                AND eleve_id IS NOT NULL ORDER BY eleve_id",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (eleve, donnees) in connus {
            if let Some(regime) = valider_ligne(&donnees_map(&donnees)).0.regime {
                eleve_ports::completer_regime_tx(&mut tx, etab, eleve, &regime).await?;
            }
        }
        crate::echanges_moteur::clore_tx(&mut tx, etab, actor, lot_id, "applique").await?;
        crate::echanges_memoire::memoriser_lot_tx(&mut tx, etab, lot_id).await?;
        sqlx::query(
            "UPDATE ent_import_lot SET statut = 'applique', applique_par = $3, applique_le = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .bind(actor)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: types::IMPORT_LOT_APPLIQUE.into(),
            aggregate: AggregateKind::Import,
            aggregate_id: lot_id,
            eleve_id: None,
            payload: json!({ "lot_id": lot_id, "format": FORMAT_ELEVES_V1, "creees": creees,
                "classes_changees": changees, "responsables_legaux": choix }),
            actor_user_id: Some(actor.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        self.lot_import(etab, lot_id).await
    }

    /// Fait les changements de classe acceptés à l'aperçu. Changer la classe d'un élève
    /// présent demande aussi le droit de gérer la scolarité.
    async fn appliquer_classes_du_lot(
        &self,
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<i64, EntDbError> {
        let prevus: Vec<(Uuid, Uuid, Option<Uuid>, Uuid)> = sqlx::query_as(
            "SELECT id, eleve_id, classe_avant_id, classe_cible_id FROM ent_import_ligne
              WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'existant'
                AND classe_decision = 'appliquer' AND eleve_id IS NOT NULL
              ORDER BY eleve_id",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        if !prevus.is_empty()
            && !self
                .a_action_etablissement(etab, actor, role, Action::ElevesScolariteGerer)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut changees = 0_i64;
        for (ligne_id, eleve, avant, cible) in prevus {
            let (decision, motif) = match self
                .appliquer_classe_rentree_tx(tx, etab, eleve, avant, cible, actor)
                .await?
            {
                Issue::Changee => {
                    changees += 1;
                    ("changee", None)
                }
                Issue::Deja => ("changee", None),
                Issue::Refusee(m) => ("impossible", Some(m)),
            };
            sqlx::query(
                "UPDATE ent_import_ligne
                    SET classe_decision = $3, traite_par = $4, traite_le = now(),
                        motifs = CASE WHEN $5::text IS NULL THEN motifs ELSE array_append(motifs, $5) END
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(ligne_id)
            .bind(decision)
            .bind(actor)
            .bind(motif)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
        }
        Ok(changees)
    }

    /// Une ligne corrigée (frère ou sœur d'abord rejeté) reprend la séparation déjà décidée pour
    /// son couple sur les autres lignes du lot, pour ne pas réunir des parents séparés.
    async fn reprendre_separation(
        conn: &mut PgConnection,
        etab: Uuid,
        lot_id: Uuid,
        ligne_id: Uuid,
        donnees: &BTreeMap<String, String>,
    ) -> Result<bool, EntDbError> {
        let Some((_, couple)) = couple_legal(donnees) else {
            return Ok(false);
        };
        let autres: Vec<Value> = sqlx::query_scalar(
            "SELECT ent_import_ligne_donnees(l) FROM ent_import_ligne l
              WHERE etablissement_id = $1 AND lot_id = $2 AND id <> $3 AND resp_separes",
        )
        .bind(etab)
        .bind(lot_id)
        .bind(ligne_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let separes = autres
            .iter()
            .any(|d| couple_legal(&donnees_map(d)).is_some_and(|(_, c)| c == couple));
        sqlx::query(
            "UPDATE ent_import_ligne SET resp_separes = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ligne_id)
        .bind(separes)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(separes)
    }

    /// Sépare (ou réunit) un couple : toutes les lignes du lot qui le citent suivent, pour que
    /// les frères et sœurs soient traités de la même façon.
    async fn decider_foyer_couple(
        conn: &mut PgConnection,
        etab: Uuid,
        lot_id: Uuid,
        donnees: &Value,
        action: &str,
    ) -> Result<(), EntDbError> {
        let Some((_, couple)) = couple_legal(&donnees_map(donnees)) else {
            return Err(invalide("cette ligne n'a pas deux responsables légaux"));
        };
        let lignes: Vec<(Uuid, Value)> = sqlx::query_as(
            "SELECT id, ent_import_ligne_donnees(l) FROM ent_import_ligne l
              WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'a_creer'",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes
            .into_iter()
            .filter(|(_, d)| couple_legal(&donnees_map(d)).is_some_and(|(_, c)| c == couple))
            .map(|(id, _)| id)
            .collect();
        sqlx::query(
            "UPDATE ent_import_ligne SET resp_separes = $3
              WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .bind(action == "parents_separer")
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Correction à la main d'un changement de classe, avant validation : le garder ou le faire,
    /// éventuellement vers une autre classe que celle du fichier (`corrections.classe`).
    #[allow(clippy::too_many_arguments)]
    async fn decider_classe_ligne(
        conn: &mut PgConnection,
        etab: Uuid,
        ligne_id: Uuid,
        b: &TraiterLigneBody,
        classes: &HashMap<String, Uuid>,
    ) -> Result<(), EntDbError> {
        let (eleve_id, donnees, decision): (Option<Uuid>, Value, Option<String>) = sqlx::query_as(
            "SELECT l.eleve_id, ent_import_ligne_donnees(l), l.classe_decision FROM ent_import_ligne l
              WHERE l.etablissement_id = $1 AND l.id = $2",
        )
        .bind(etab)
        .bind(ligne_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if let Some(code) = b.corrections.get("classe") {
            if !classes.contains_key(&code.trim().to_lowercase()) {
                return Err(invalide("classe inconnue dans l'année courante"));
            }
            Self::evaluer_classe_ligne(conn, etab, ligne_id, eleve_id, Some(code.trim()), classes)
                .await?;
        } else if decision.is_none() {
            // Ni changement prévu, ni autre classe demandée : on repart de celle du fichier.
            let m = donnees_map(&donnees);
            Self::evaluer_classe_ligne(
                conn,
                etab,
                ligne_id,
                eleve_id,
                m.get("classe").map(String::as_str),
                classes,
            )
            .await?;
        }
        let voulu = if b.action == "classe_garder" {
            "garder"
        } else {
            "appliquer"
        };
        sqlx::query(
            "UPDATE ent_import_ligne SET classe_decision = $3
              WHERE etablissement_id = $1 AND id = $2 AND classe_decision IN ('appliquer', 'garder')",
        )
        .bind(etab)
        .bind(ligne_id)
        .bind(voulu)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// MSE-D02 (socle 28, MS0) : annule un lot **prévisualisé** (jamais appliqué). Les lignes
    /// restantes passent à « ignorée » et ne pourront plus être appliquées. Un lot déjà
    /// **appliqué** est refusé : ses élèves existent dans plusieurs socles (dossier, scolarité,
    /// liens) et ne se retirent pas par ce moteur ; la correction passe par les commandes du
    /// socle 2 (fusion annulable, archivage).
    pub async fn annuler_import_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<LotImportDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let statut: Option<(String,)> = sqlx::query_as(
            "SELECT statut FROM ent_import_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match statut {
            None => return Err(EntDbError::Domain(DomainError::NotFound)),
            Some((s,)) if s == "applique" => {
                return Err(EntDbError::ConflitDossier(
                    "lot déjà appliqué : l'annulation d'un lot appliqué n'est pas prise en charge",
                ))
            }
            Some((s,)) if s == "annule" => {
                return Err(EntDbError::ConflitDossier("lot déjà annulé"))
            }
            _ => {}
        }
        sqlx::query(
            "UPDATE ent_import_ligne SET statut = 'ignoree', traite_par = $3, traite_le = $4
              WHERE etablissement_id = $1 AND lot_id = $2 AND statut IN ('a_creer', 'existant', 'rejet')",
        )
        .bind(etab)
        .bind(lot_id)
        .bind(actor)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_import_lot SET statut = 'annule', annule_par = $3, annule_le = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .bind(actor)
        .bind(Utc::now())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        crate::echanges_moteur::clore_tx(&mut tx, etab, actor, lot_id, "abandonne").await?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: types::IMPORT_LOT_ANNULE.into(),
            aggregate: AggregateKind::Import,
            aggregate_id: lot_id,
            eleve_id: None,
            payload: json!({ "lot_id": lot_id, "format": FORMAT_ELEVES_V1 }),
            actor_user_id: Some(actor.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        self.lot_import(etab, lot_id).await
    }

    /// X2c : annule un lot **appliqué** par compensation. Seuls les élèves créés par le lot et restés tels quels (aucune
    /// donnée ajoutée ni modification depuis) sont archivés ; les autres sont gardés et nommés. Les changements de classe
    /// d'élèves déjà présents ne sont pas défaits. Rien n'est effacé.
    pub async fn annuler_import_applique_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<AnnulationImportDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller_imports_tx(&mut tx, etab).await?;
        let lot: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT statut, applique_le FROM ent_import_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let applique_le = match lot {
            None => return Err(EntDbError::Domain(DomainError::NotFound)),
            Some((s, Some(le))) if s == "applique" => le,
            Some(_) => {
                return Err(EntDbError::ConflitDossier(
                    "seul un lot appliqué se défait ainsi",
                ))
            }
        };
        let crees: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom FROM ent_import_ligne l JOIN ent_eleve e \
                ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id \
              WHERE l.etablissement_id = $1 AND l.lot_id = $2 AND l.statut = 'creee' ORDER BY l.numero FOR UPDATE OF e",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = crees.iter().map(|c| c.0).collect();
        let gardes = eleve_ports::eleves_avec_donnees_depuis_import_tx(
            &mut tx,
            etab,
            &ids,
            lot_id,
            applique_le,
        )
        .await?;
        let mut bilan = AnnulationImportDto {
            annules: 0,
            gardes: Vec::new(),
        };
        for (id, nom, prenom) in crees {
            if gardes.contains(&id) {
                bilan.gardes.push(format!("{nom} {prenom}"));
                continue;
            }
            eleve_ports::annuler_creation_import_tx(&mut tx, etab, id, lot_id, actor).await?;
            sqlx::query(
                "UPDATE ent_import_ligne SET statut = 'ignoree', traite_par = $4, traite_le = now() \
                  WHERE etablissement_id = $1 AND lot_id = $2 AND eleve_id = $3",
            )
            .bind(etab)
            .bind(lot_id)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            bilan.annules += 1;
        }
        // Le lot n'est « annulé » que s'il ne reste aucun élève créé par lui : sinon on pourra recommencer.
        if bilan.gardes.is_empty() {
            sqlx::query(
                "UPDATE ent_import_lot SET statut = 'annule', annule_par = $3, annule_le = now() \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(lot_id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            crate::echanges_moteur::clore_tx(&mut tx, etab, actor, lot_id, "annule").await?;
        }
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: types::IMPORT_LOT_ANNULE.into(),
            aggregate: AggregateKind::Import,
            aggregate_id: lot_id,
            eleve_id: None,
            payload: json!({ "lot_id": lot_id, "format": FORMAT_ELEVES_V1, "eleves_annules": bilan.annules,
                "eleves_gardes": bilan.gardes.len() }),
            actor_user_id: Some(actor.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// IOP-04 : traiter un rejet. `ignorer` : la ligne est écartée ; `corriger` :
    /// les valeurs données remplacent celles du fichier, la ligne est revalidée
    /// et, si le lot est déjà appliqué, l'élève est créé aussitôt.
    pub async fn traiter_ligne_import_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne_id: Uuid,
        b: &TraiterLigneBody,
    ) -> Result<LigneImportDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        if b.corrections
            .values()
            .any(|v| v.chars().count() > VALEUR_MAX)
        {
            return Err(invalide("valeur trop longue (4000 caractères au plus)"));
        }
        for k in b.corrections.keys() {
            if !COLONNES.contains(&k.as_str()) {
                return Err(invalide("colonne inconnue dans les corrections"));
            }
        }
        let classes = self.classes_courantes(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller_imports_tx(&mut tx, etab).await?;
        // Le lot d'abord : une ligne ne se traite pas pendant qu'il s'applique ou s'annule.
        sqlx::query(
            "SELECT 1 FROM ent_import_lot WHERE etablissement_id = $1
                AND id = (SELECT lot_id FROM ent_import_ligne WHERE etablissement_id = $1 AND id = $2)
                FOR UPDATE",
        )
        .bind(etab)
        .bind(ligne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let r: Option<(Uuid, Value, String, String)> = sqlx::query_as(
            "SELECT l.lot_id, ent_import_ligne_donnees(l), l.statut, t.statut FROM ent_import_ligne l
               JOIN ent_import_lot t ON t.id = l.lot_id AND t.etablissement_id = l.etablissement_id
              WHERE l.etablissement_id = $1 AND l.id = $2 FOR UPDATE OF l",
        )
        .bind(etab)
        .bind(ligne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (lot_id, donnees, statut, statut_lot) =
            r.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if matches!(b.action.as_str(), "parents_separer" | "parents_reunir") {
            if statut != "a_creer" || statut_lot != "previsualise" {
                return Err(EntDbError::ConflitDossier(
                    "le foyer se choisit sur un élève à créer, avant validation",
                ));
            }
            Self::decider_foyer_couple(&mut tx, etab, lot_id, &donnees, &b.action).await?;
            let ligne: LigneRow = sqlx::query_as(&format!("{SQL_LIGNES} AND l.id = $2"))
                .bind(etab)
                .bind(ligne_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            return Ok(ligne_dto(ligne));
        }
        if matches!(b.action.as_str(), "classe_appliquer" | "classe_garder") {
            if statut != "existant" || statut_lot != "previsualise" {
                return Err(EntDbError::ConflitDossier(
                    "la classe se choisit sur un élève déjà présent, avant validation",
                ));
            }
            Self::decider_classe_ligne(&mut tx, etab, ligne_id, b, &classes).await?;
            let ligne: LigneRow = sqlx::query_as(&format!("{SQL_LIGNES} AND l.id = $2"))
                .bind(etab)
                .bind(ligne_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            return Ok(ligne_dto(ligne));
        }
        if statut != "rejet" {
            return Err(EntDbError::ConflitDossier(
                "seule une ligne rejetée se traite",
            ));
        }
        let (nouveau, motifs, eleve_id, m) = match b.action.as_str() {
            "ignorer" => (
                "ignoree".to_string(),
                Vec::new(),
                None,
                donnees_map(&donnees),
            ),
            "corriger" => {
                let mut m = donnees_map(&donnees);
                for (k, v) in &b.corrections {
                    let v = v.trim();
                    if v.is_empty() && k.ends_with("_legal") {
                        // Effacer la valeur ne doit pas rendre des droits (PA-10).
                        m.insert(k.clone(), "non".into());
                    } else if v.is_empty() {
                        m.remove(k);
                    } else {
                        m.insert(k.clone(), v.to_string());
                    }
                }
                let (l, motifs) = valider_ligne(&m);
                let (statut, motifs, existant) =
                    Self::classer_ligne(&mut tx, etab, &l, motifs, &classes).await?;
                let separes = statut == "a_creer"
                    && Self::reprendre_separation(&mut tx, etab, lot_id, ligne_id, &m).await?;
                if statut == "a_creer" && statut_lot == "applique" {
                    let classe = l
                        .classe
                        .as_ref()
                        .and_then(|c| classes.get(&c.to_lowercase()).copied());
                    let e =
                        Self::creer_depuis_ligne(&mut tx, etab, &l, classe, lot_id, actor, separes)
                            .await?;
                    ("creee".to_string(), motifs, Some(e), m)
                } else {
                    (statut, motifs, existant, m)
                }
            }
            _ => {
                return Err(invalide(
                    "action : ignorer, corriger, classe_appliquer, classe_garder, parents_separer ou parents_reunir",
                ))
            }
        };
        let donnees: Map<String, Value> =
            m.into_iter().map(|(k, v)| (k, Value::String(v))).collect();
        sqlx::query(&sql_maj_ligne())
            .bind(ligne_id)
            .bind(&nouveau)
            .bind(&motifs)
            .bind(eleve_id)
            .bind(Value::Object(donnees.clone()))
            .bind(actor)
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if nouveau == "existant" && statut_lot == "previsualise" {
            let classe = donnees
                .get("classe")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            Self::evaluer_classe_ligne(
                &mut tx,
                etab,
                ligne_id,
                eleve_id,
                classe.as_deref(),
                &classes,
            )
            .await?;
        }
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: types::IMPORT_REJET_TRAITE.into(),
            aggregate: AggregateKind::Import,
            aggregate_id: lot_id,
            eleve_id,
            payload: json!({ "lot_id": lot_id, "ligne_id": ligne_id, "action": b.action, "statut": nouveau }),
            actor_user_id: Some(actor.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: LigneRow = sqlx::query_as(&format!("{SQL_LIGNES} AND l.id = $2"))
            .bind(etab)
            .bind(ligne_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        Ok(ligne_dto(ligne))
    }
}

#[cfg(test)]
mod tests_unitaires {
    use super::*;

    #[test]
    fn decoupe_guillemets() {
        assert_eq!(
            decouper_ligne(r#"a;"b;c";"d""e""#),
            vec!["a", "b;c", "d\"e"]
        );
        assert_eq!(decouper_ligne(" x ; ;y"), vec!["x", "", "y"]);
    }

    #[test]
    fn entete_et_lignes() {
        let csv = "\u{feff}nom;prenom;date_naissance;classe\nDupont;Léa;03/02/2014;6A\n\nMartin;Tom;2013-05-01;\n";
        let l = lire_csv(csv).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].0, 2);
        assert_eq!(l[1].0, 4);
        assert_eq!(l[0].1.get("classe").map(String::as_str), Some("6A"));
        assert!(!l[1].1.contains_key("classe"));
        assert!(
            lire_csv("nom;prenom\nA;B").is_err(),
            "date_naissance obligatoire"
        );
        assert!(lire_csv("nom;prenom;date_naissance;inconnue\n").is_err());
        assert!(lire_csv("").is_err());
    }

    /// PA-10 : la colonne « responsable légal » ne donne des droits que sur « oui ».
    #[test]
    fn responsable_legal() {
        let lire = |colonne: &str, valeur: &str| {
            let csv =
                format!("nom;prenom;date_naissance;resp1_nom{colonne}\nA;B;01/02/2014;C{valeur}\n");
            let lignes = lire_csv(&csv).unwrap();
            let (l, motifs) = valider_ligne(&lignes[0].1);
            (l.responsables[0].legal, motifs.is_empty())
        };
        // Sans la colonne ni choix de l'importateur : aucun droit.
        assert_eq!(lire("", ""), (false, true));
        assert_eq!(lire(";resp1_legal", ";oui"), (true, true));
        assert_eq!(lire(";resp1_legal", ";OUI"), (true, true));
        assert_eq!(lire(";resp1_legal", ";non"), (false, true));
        // Colonne présente mais vide, ou ligne trop courte : aucun droit.
        assert_eq!(lire(";resp1_legal", ";"), (false, true));
        assert_eq!(lire(";resp1_legal", ""), (false, true));
        // Valeur inconnue : aucun droit, et la ligne est rejetée pour être vérifiée.
        assert_eq!(lire(";resp1_legal", ";peut-etre"), (false, false));
    }

    #[test]
    fn validation_ligne() {
        let mut m = BTreeMap::new();
        m.insert("nom".into(), "Dupont".into());
        m.insert("prenom".into(), "Léa".into());
        m.insert("date_naissance".into(), "31/02/2014".into());
        m.insert("sexe".into(), "x".into());
        m.insert("resp1_email".into(), "a@b.fr".into());
        let (_, motifs) = valider_ligne(&m);
        assert_eq!(motifs.len(), 3, "{motifs:?}");
        m.insert("date_naissance".into(), "28/02/2014".into());
        m.insert("sexe".into(), "f".into());
        m.insert("resp1_nom".into(), "Dupont".into());
        let (l, motifs) = valider_ligne(&m);
        assert!(motifs.is_empty(), "{motifs:?}");
        assert_eq!(l.sexe.as_deref(), Some("F"));
        assert_eq!(l.responsables.len(), 1);
        assert_eq!(l.responsables[0].lien, "autre");
    }
}
