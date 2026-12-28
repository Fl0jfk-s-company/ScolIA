//! Reprise des données d'un ancien logiciel par fichier tableur (socle 28, MS5 et MS11 ; lots de
//! reprise d'historique des socles). Aucun format d'éditeur n'est supposé : l'établissement associe
//! les colonnes de son fichier aux champs attendus, fait un essai à blanc, lit le rapport d'écarts,
//! puis reprend ou abandonne. Une reprise s'annule d'un bloc.
//!
//! Ce qui est repris ici est un **historique** : il se consulte et se compare, mais ne déclenche ni
//! avis aux familles, ni relance, ni facturation, et ne modifie aucune donnée vivante. Les élèves et
//! les personnels passent par leurs imports existants : ce module ne fait que remettre leur fichier
//! au bon format. Droit unique : `imports.appliquer`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{Datelike, NaiveDate, Weekday};
use domain_eleve::{cle_nom_doublon, DomainError};
use ent_types::reprise_fichiers::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::imports::lire_date;
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Taille maximale d'un fichier, en octets.
pub const TAILLE_MAX: usize = 8 * 1024 * 1024;
const LIGNES_MAX: usize = 50_000;
const VALEUR_MAX: usize = 4_000;
const ECARTS_MONTRES: i64 = 500;

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

/// Fichier lu : titres de colonnes et lignes (numéro de ligne du fichier, cellules).
#[derive(Debug, Default)]
pub struct Tableau {
    pub titres: Vec<String>,
    pub lignes: Vec<(i32, Vec<String>)>,
}

/// Lit un fichier séparé par `;`, tabulation ou `,` (le premier trouvé dans la ligne de titres),
/// guillemets doubles et cellules sur plusieurs lignes (appréciations) compris.
pub fn lire_tableau(contenu: &str) -> Result<Tableau, EntDbError> {
    if contenu.len() > TAILLE_MAX {
        return Err(invalide("fichier trop volumineux (8 Mo au plus)"));
    }
    let contenu = contenu.trim_start_matches('\u{feff}');
    let entete = contenu.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let sep = [';', '\t', ',']
        .into_iter()
        .find(|s| entete.contains(*s))
        .unwrap_or(';');
    let mut toutes: Vec<(i32, Vec<String>)> = Vec::new();
    let (mut cellules, mut courant) = (Vec::new(), String::new());
    let (mut cite, mut ligne, mut debut) = (false, 1_i32, 1_i32);
    let mut it = contenu.chars().peekable();
    let finir = |cellules: &mut Vec<String>, courant: &mut String| {
        cellules.push(courant.trim().nfc().collect::<String>());
        courant.clear();
    };
    while let Some(c) = it.next() {
        match c {
            '"' if cite && it.peek() == Some(&'"') => {
                courant.push('"');
                it.next();
            }
            '"' if cite => cite = false,
            '"' if courant.trim().is_empty() => {
                courant.clear();
                cite = true;
            }
            c if c == sep && !cite => finir(&mut cellules, &mut courant),
            '\r' | '\n' => {
                if c == '\r' && it.peek() == Some(&'\n') {
                    it.next();
                }
                ligne = ligne.saturating_add(1);
                if cite {
                    courant.push(' ');
                    continue;
                }
                finir(&mut cellules, &mut courant);
                toutes.push((debut, std::mem::take(&mut cellules)));
                debut = ligne;
            }
            c => courant.push(c),
        }
        if courant.len() > VALEUR_MAX * 4 {
            return Err(invalide(
                "cellule trop longue : un guillemet est peut-être resté ouvert",
            ));
        }
    }
    if cite {
        return Err(invalide("un guillemet est resté ouvert dans le fichier"));
    }
    if !courant.is_empty() || !cellules.is_empty() {
        finir(&mut cellules, &mut courant);
        toutes.push((debut, cellules));
    }
    let mut lignes = toutes
        .into_iter()
        .filter(|(_, c)| c.iter().any(|v| !v.is_empty()));
    let Some((_, titres)) = lignes.next() else {
        return Err(invalide("fichier vide"));
    };
    let lignes: Vec<_> = lignes.collect();
    if lignes.is_empty() {
        return Err(invalide("le fichier n'a aucune ligne sous les titres"));
    }
    if lignes.len() > LIGNES_MAX {
        return Err(invalide(
            "trop de lignes (50 000 au plus) : découpez le fichier, par année par exemple",
        ));
    }
    Ok(Tableau { titres, lignes })
}

/// Titre de colonne comparable : minuscules, sans accents ni ponctuation doublée.
fn cle_titre(s: &str) -> String {
    let t: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '_' | '.' => ' ',
            c => c,
        })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Propose la correspondance d'après les titres.
pub fn proposer_colonnes(d: &Domaine, titres: &[String]) -> Vec<ColonneAssociee> {
    let mut prises = HashSet::new();
    d.champs
        .iter()
        .filter_map(|c| {
            let i = c.synonymes.iter().find_map(|s| {
                let s = cle_titre(s);
                (0..titres.len()).find(|i| !prises.contains(i) && cle_titre(&titres[*i]) == s)
            })?;
            prises.insert(i);
            Some(ColonneAssociee {
                champ: c.code.into(),
                colonne: titres[i].clone(),
            })
        })
        .collect()
}

/// Les valeurs d'une ligne, rangées par champ, traductions appliquées.
fn appliquer_correspondance(
    d: &Domaine,
    titres: &[String],
    cellules: &[String],
    m: &Correspondance,
) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();
    for c in d.champs {
        let Some(col) = m.colonnes.iter().find(|a| a.champ == c.code) else {
            continue;
        };
        let Some(v) = titres
            .iter()
            .position(|t| *t == col.colonne)
            .and_then(|i| cellules.get(i))
        else {
            continue;
        };
        if v.is_empty() {
            continue;
        }
        let v = m
            .valeurs
            .iter()
            .find(|t| t.champ == c.code && cle_titre(&t.valeur_source) == cle_titre(v))
            .map_or_else(|| v.clone(), |t| t.valeur_cible.clone());
        out.insert(c.code, v);
    }
    out
}

/// Vérifie la correspondance avant de lire les lignes : un champ obligatoire sans colonne ferait
/// écarter tout le fichier.
fn verifier_correspondance(
    d: &Domaine,
    titres: &[String],
    m: &Correspondance,
) -> Result<(), EntDbError> {
    let associe = |code: &str| {
        m.colonnes
            .iter()
            .any(|a| a.champ == code && titres.contains(&a.colonne))
    };
    if m.colonnes
        .iter()
        .any(|a| !titres.contains(&a.colonne) || !d.champs.iter().any(|c| c.code == a.champ))
    {
        return Err(invalide(
            "la correspondance cite une colonne ou un champ inconnu : relisez les colonnes",
        ));
    }
    if d.champs.iter().any(|c| c.obligatoire && !associe(c.code)) {
        return Err(invalide("un champ obligatoire n'a pas de colonne"));
    }
    match d.sujet {
        Sujet::Eleve if !(associe("ine") || (associe("nom") && associe("prenom"))) => Err(
            invalide("pour retrouver l'élève : associez l'INE, ou le nom et le prénom"),
        ),
        Sujet::Personnel if !(associe("email") || (associe("nom") && associe("prenom"))) => Err(
            invalide("pour retrouver la personne : associez le courriel, ou le nom et le prénom"),
        ),
        _ => Ok(()),
    }
}

/// Une valeur `12,5` ou `12.5`.
fn lire_nombre(s: &str) -> Option<f64> {
    let n: f64 = s
        .replace([' ', '\u{a0}'], "")
        .replace(',', ".")
        .parse()
        .ok()?;
    (n.is_finite() && n.abs() < 1e9).then(|| (n * 100.0).round() / 100.0)
}

/// Une ligne d'historique prête à ranger.
#[derive(Debug, Default, Clone)]
struct Ligne {
    numero: i32,
    statut: &'static str,
    motif: Option<String>,
    eleve: Option<Uuid>,
    agent: Option<Uuid>,
    personne: String,
    date_debut: Option<NaiveDate>,
    date_fin: Option<NaiveDate>,
    annee: Option<String>,
    periode: Option<String>,
    libelle: Option<String>,
    valeur: Option<String>,
    detail: Option<String>,
    nombre: Option<f64>,
    empreinte: Option<String>,
}

fn tronquer(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Range les valeurs d'une ligne ; le premier défaut trouvé l'écarte.
fn ranger(d: &Domaine, v: &BTreeMap<&'static str, String>) -> Ligne {
    let mut l = Ligne {
        statut: "prete",
        ..Ligne::default()
    };
    let mut defaut: Option<String> = None;
    for c in d.champs {
        let Some(t) = v.get(c.code) else {
            if c.obligatoire {
                defaut.get_or_insert(format!("« {} » est vide", c.libelle));
            }
            continue;
        };
        let mut date = |l_: &mut Option<NaiveDate>| match lire_date(t) {
            Some(j) => *l_ = Some(j),
            None => {
                defaut.get_or_insert(format!("« {} » : date illisible (JJ/MM/AAAA)", c.libelle));
            }
        };
        match c.case {
            Case::Personne => {}
            Case::DateDebut => date(&mut l.date_debut),
            Case::DateFin => date(&mut l.date_fin),
            Case::Annee => l.annee = Some(tronquer(t, 20)),
            Case::Periode => l.periode = Some(tronquer(t, 60)),
            Case::Libelle => l.libelle = Some(tronquer(t, 300)),
            Case::Valeur => l.valeur = Some(tronquer(t, 300)),
            Case::Detail => l.detail = Some(tronquer(t, 2000)),
            Case::Nombre => match lire_nombre(t) {
                Some(n) => l.nombre = Some(n),
                None => {
                    defaut.get_or_insert(format!("« {} » : nombre illisible", c.libelle));
                }
            },
        }
    }
    if let (Some(a), Some(b)) = (l.date_debut, l.date_fin) {
        if b < a {
            defaut.get_or_insert("la date de fin précède la date de début".into());
        }
    }
    if let Some(m) = defaut {
        l.statut = "ecart";
        l.motif = Some(m);
    }
    l
}

fn empreinte(domaine: &str, l: &Ligne) -> String {
    let sujet = l
        .eleve
        .or(l.agent)
        .map(|i| i.to_string())
        .unwrap_or_default();
    let date = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
    let texte = |t: &Option<String>| t.as_deref().map(cle_titre).unwrap_or_default();
    let fait = [
        domaine.to_string(),
        sujet,
        date(l.date_debut),
        date(l.date_fin),
        texte(&l.annee),
        texte(&l.periode),
        texte(&l.libelle),
        texte(&l.valeur),
        l.nombre.map(|n| format!("{n:.2}")).unwrap_or_default(),
    ]
    .join("\u{1f}");
    Sha256::digest(fait.as_bytes())
        .iter()
        .map(|o| format!("{o:02x}"))
        .collect()
}

/// Personnes connues de l'établissement, indexées pour le rapprochement.
#[derive(Default)]
struct Annuaire {
    par_identifiant: HashMap<String, Vec<Uuid>>,
    par_nom_date: HashMap<(String, NaiveDate), Vec<Uuid>>,
    par_nom: HashMap<String, Vec<Uuid>>,
}

fn cle_nom(nom: &str, prenom: &str) -> String {
    format!("{}|{}", cle_nom_doublon(nom), cle_nom_doublon(prenom))
}

fn unique(c: Option<&Vec<Uuid>>, inconnu: &str, plusieurs: &str) -> Result<Uuid, String> {
    match c.map(Vec::as_slice) {
        Some([u]) => Ok(*u),
        Some([_, _, ..]) => Err(plusieurs.to_string()),
        _ => Err(inconnu.to_string()),
    }
}

impl Annuaire {
    fn eleve(&self, v: &BTreeMap<&'static str, String>, nom_seul: bool) -> Result<Uuid, String> {
        let ine = v.get("ine").map(|i| i.replace(' ', "").to_uppercase());
        if let Some(c) = ine.as_ref().and_then(|i| self.par_identifiant.get(i)) {
            return unique(Some(c), "", "plusieurs élèves portent cet INE");
        }
        let (Some(nom), Some(prenom)) = (v.get("nom"), v.get("prenom")) else {
            return Err("élève introuvable (INE inconnu, nom ou prénom vide)".into());
        };
        let cle = cle_nom(nom, prenom);
        match v.get("date_naissance") {
            Some(t) => {
                let jour = lire_date(t).ok_or("date de naissance illisible (JJ/MM/AAAA)")?;
                unique(
                    self.par_nom_date.get(&(cle, jour)),
                    "aucun élève de ce nom né ce jour-là",
                    "plusieurs élèves de ce nom nés ce jour-là",
                )
            }
            None if nom_seul => unique(
                self.par_nom.get(&cle),
                "aucun élève de ce nom",
                "plusieurs élèves de ce nom : date de naissance ou INE nécessaire",
            ),
            None => {
                Err("ni INE reconnu ni date de naissance : élève non identifié à coup sûr".into())
            }
        }
    }

    fn agent(&self, v: &BTreeMap<&'static str, String>) -> Result<Uuid, String> {
        if let Some(c) = v
            .get("email")
            .and_then(|e| self.par_identifiant.get(&e.to_lowercase()))
        {
            return unique(Some(c), "", "plusieurs personnels portent ce courriel");
        }
        match (v.get("nom"), v.get("prenom")) {
            (Some(n), Some(p)) => unique(
                self.par_nom.get(&cle_nom(n, p)),
                "aucun personnel de ce nom",
                "plusieurs personnels de ce nom : courriel nécessaire",
            ),
            _ => Err("personnel introuvable (courriel inconnu, nom ou prénom vide)".into()),
        }
    }
}

async fn annuaire(c: &mut PgConnection, etab: Uuid, sujet: Sujet) -> Result<Annuaire, EntDbError> {
    let mut a = Annuaire::default();
    let sql = match sujet {
        Sujet::Eleve => {
            "SELECT id, nom, prenom, date_naissance, upper(replace(ine, ' ', '')) FROM ent_eleve
              WHERE etablissement_id = $1 AND fusionne_dans IS NULL"
        }
        Sujet::Personnel => {
            "SELECT a.id, p.nom, coalesce(p.prenom, ''), NULL::date, lower(p.email) FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL"
        }
        Sujet::Aucun => return Ok(a),
    };
    let lignes: Vec<(Uuid, String, String, Option<NaiveDate>, Option<String>)> =
        sqlx::query_as(sql)
            .bind(etab)
            .fetch_all(c)
            .await
            .map_err(db)?;
    for (id, nom, prenom, naissance, identifiant) in lignes {
        let cle = cle_nom(&nom, &prenom);
        if let Some(i) = identifiant.filter(|i| !i.is_empty()) {
            a.par_identifiant.entry(i).or_default().push(id);
        }
        if let Some(j) = naissance {
            a.par_nom_date.entry((cle.clone(), j)).or_default().push(id);
        }
        a.par_nom.entry(cle).or_default().push(id);
    }
    Ok(a)
}

/// Faits déjà repris (lots appliqués).
async fn deja_repris(
    c: &mut PgConnection,
    etab: Uuid,
    empreintes: &[String],
) -> Result<HashSet<String>, EntDbError> {
    let v: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT x.empreinte FROM ent_repf_ligne x
           JOIN ent_repf_lot l ON l.etablissement_id = x.etablissement_id AND l.id = x.lot_id
          WHERE x.etablissement_id = $1 AND l.statut = 'applique' AND x.statut = 'prete' AND x.empreinte = ANY($2)",
    )
    .bind(etab)
    .bind(empreintes)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(v.into_iter().map(|(e,)| e).collect())
}

async fn inserer_lignes(
    c: &mut PgConnection,
    etab: Uuid,
    lot: Uuid,
    lignes: &[Ligne],
) -> Result<(), EntDbError> {
    for bloc in lignes.chunks(1000) {
        let mut q = sqlx::QueryBuilder::new(
            "INSERT INTO ent_repf_ligne (id, etablissement_id, lot_id, numero, statut, motif, eleve_id, agent_id,
             personne_source, date_debut, date_fin, annee, periode, libelle, valeur, detail, nombre, empreinte) ",
        );
        q.push_values(bloc, |mut b, l| {
            b.push_bind(Uuid::new_v4())
                .push_bind(etab)
                .push_bind(lot)
                .push_bind(l.numero)
                .push_bind(l.statut)
                .push_bind(&l.motif)
                .push_bind(l.eleve)
                .push_bind(l.agent)
                .push_bind(&l.personne)
                .push_bind(l.date_debut)
                .push_bind(l.date_fin)
                .push_bind(&l.annee)
                .push_bind(&l.periode)
                .push_bind(&l.libelle)
                .push_bind(&l.valeur)
                .push_bind(&l.detail)
                .push_bind(l.nombre)
                .push_unseparated("::float8::numeric(12,2)")
                .push_bind(&l.empreinte);
        });
        q.build().execute(&mut *c).await.map_err(db)?;
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct LotRow {
    id: Uuid,
    domaine: String,
    source: String,
    nom_fichier: String,
    statut: String,
    nb_pretes: i32,
    nb_ecarts: i32,
    nb_doublons: i32,
    cree_le: chrono::DateTime<chrono::Utc>,
}

impl From<LotRow> for LotRepriseDto {
    fn from(l: LotRow) -> Self {
        Self {
            id: l.id,
            domaine: l.domaine,
            source: l.source,
            nom_fichier: l.nom_fichier,
            statut: l.statut,
            pretes: l.nb_pretes,
            ecarts: l.nb_ecarts,
            doublons: l.nb_doublons,
            cree_le: l.cree_le.to_rfc3339(),
        }
    }
}

const SQL_LOT: &str =
    "SELECT id, domaine, source, nom_fichier, statut, nb_pretes, nb_ecarts, nb_doublons, cree_le
   FROM ent_repf_lot WHERE etablissement_id = $1";

async fn rapport(c: &mut PgConnection, etab: Uuid, lot_id: Uuid) -> Result<RapportLot, EntDbError> {
    let lot: LotRow = sqlx::query_as(&format!("{SQL_LOT} AND id = $2"))
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
    let lignes: Vec<(i32, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT numero, statut, motif, personne_source FROM ent_repf_ligne
          WHERE etablissement_id = $1 AND lot_id = $2 AND statut <> 'prete' ORDER BY numero LIMIT $3",
    )
    .bind(etab)
    .bind(lot_id)
    .bind(ECARTS_MONTRES)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let totaux: Vec<(String, i64, i64, Option<f64>)> = sqlx::query_as(
        "SELECT coalesce(to_char(date_debut, 'YYYY-MM'), annee, '') AS mois, count(*),
                count(DISTINCT coalesce(eleve_id, agent_id)), sum(nombre)::float8
           FROM ent_repf_ligne WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'prete'
          GROUP BY 1 ORDER BY 1",
    )
    .bind(etab)
    .bind(lot_id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(RapportLot {
        lot: lot.into(),
        lignes: lignes
            .into_iter()
            .map(|(numero, statut, motif, personne)| LigneEcart {
                numero,
                statut,
                motif: motif.unwrap_or_default(),
                personne: personne.unwrap_or_default(),
            })
            .collect(),
        totaux: totaux
            .into_iter()
            .map(|(mois, lignes, personnes, nombre)| TotalMois {
                mois,
                lignes,
                personnes,
                nombre,
            })
            .collect(),
    })
}

fn domaine_et_source(domaine_code: &str, source: &str) -> Result<&'static Domaine, EntDbError> {
    if !SOURCES.iter().any(|(c, _)| *c == source) {
        return Err(invalide("source inconnue"));
    }
    domaine(domaine_code).ok_or_else(|| invalide("type de reprise inconnu"))
}

async fn correspondance_memorisee(
    c: &mut PgConnection,
    etab: Uuid,
    domaine: &str,
    source: &str,
) -> Result<Option<Correspondance>, EntDbError> {
    let modele: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_repf_modele WHERE etablissement_id = $1 AND domaine = $2 AND source = $3",
    )
    .bind(etab)
    .bind(domaine)
    .bind(source)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((modele,)) = modele else {
        return Ok(None);
    };
    let colonnes: Vec<(String, String)> = sqlx::query_as(
        "SELECT champ, colonne FROM ent_repf_modele_colonne WHERE etablissement_id = $1 AND modele_id = $2 ORDER BY champ",
    )
    .bind(etab)
    .bind(modele)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let valeurs: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT champ, valeur_source, valeur_cible FROM ent_repf_modele_valeur
          WHERE etablissement_id = $1 AND modele_id = $2 ORDER BY champ, valeur_source",
    )
    .bind(etab)
    .bind(modele)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(Some(Correspondance {
        colonnes: colonnes
            .into_iter()
            .map(|(champ, colonne)| ColonneAssociee { champ, colonne })
            .collect(),
        valeurs: valeurs
            .into_iter()
            .map(|(champ, valeur_source, valeur_cible)| ValeurTraduite {
                champ,
                valeur_source,
                valeur_cible,
            })
            .collect(),
    }))
}

async fn memoriser(
    c: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    domaine: &str,
    source: &str,
    m: &Correspondance,
) -> Result<(), EntDbError> {
    if m.colonnes.len() > 60 || m.valeurs.len() > 500 {
        return Err(invalide(
            "correspondance trop longue (500 traductions au plus)",
        ));
    }
    let (modele,): (Uuid,) = sqlx::query_as(
        "INSERT INTO ent_repf_modele (id, etablissement_id, domaine, source, modifie_par)
         VALUES ($1,$2,$3,$4,$5)
         ON CONFLICT (etablissement_id, domaine, source)
         DO UPDATE SET modifie_par = excluded.modifie_par, modifie_le = now()
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(domaine)
    .bind(source)
    .bind(actor)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    for sql in [
        "DELETE FROM ent_repf_modele_colonne WHERE etablissement_id = $1 AND modele_id = $2",
        "DELETE FROM ent_repf_modele_valeur WHERE etablissement_id = $1 AND modele_id = $2",
    ] {
        sqlx::query(sql)
            .bind(etab)
            .bind(modele)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    for a in &m.colonnes {
        sqlx::query(
            "INSERT INTO ent_repf_modele_colonne (id, etablissement_id, modele_id, champ, colonne)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (modele_id, champ) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(modele)
        .bind(&a.champ)
        .bind(tronquer(&a.colonne, 200))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    for v in &m.valeurs {
        if v.valeur_source.trim().is_empty() || v.valeur_cible.trim().is_empty() {
            continue;
        }
        sqlx::query(
            "INSERT INTO ent_repf_modele_valeur (id, etablissement_id, modele_id, champ, valeur_source, valeur_cible)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (modele_id, champ, valeur_source) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(modele)
        .bind(&v.champ)
        .bind(tronquer(v.valeur_source.trim(), 200))
        .bind(tronquer(v.valeur_cible.trim(), 200))
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Cellule d'un fichier `;` : guillemets si nécessaire.
fn cellule_csv(v: &str) -> String {
    if v.contains([';', '"', '\n', '\r', '\t']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

/// Remet un fichier au format d'un import existant (élèves, personnels).
fn convertir_tableau(d: &Domaine, t: &Tableau, m: &Correspondance) -> Converti {
    // Seules les colonnes associées sortent : un champ absent reste absent (et non vide).
    let champs: Vec<&Champ> = d
        .champs
        .iter()
        .filter(|c| m.colonnes.iter().any(|a| a.champ == c.code))
        .collect();
    let mut contenu = champs.iter().map(|c| c.code).collect::<Vec<_>>().join(";");
    contenu.push('\n');
    let (mut lignes, mut ecarts) = (0, Vec::new());
    for (numero, cellules) in &t.lignes {
        let v = appliquer_correspondance(d, &t.titres, cellules, m);
        if let Some(c) = d
            .champs
            .iter()
            .find(|c| c.obligatoire && !v.contains_key(c.code))
        {
            if ecarts.len() < ECARTS_MONTRES as usize {
                ecarts.push(LigneEcart {
                    numero: *numero,
                    statut: "ecart".into(),
                    motif: format!("« {} » est vide", c.libelle),
                    personne: v.get("nom").cloned().unwrap_or_default(),
                });
            }
            continue;
        }
        let ligne = champs
            .iter()
            .map(|c| v.get(c.code).map(|x| cellule_csv(x)).unwrap_or_default())
            .collect::<Vec<_>>()
            .join(";");
        contenu.push_str(&ligne);
        contenu.push('\n');
        lignes += 1;
    }
    Converti {
        contenu,
        lignes,
        ecarts,
    }
}

impl PgEnt {
    /// Titres, exemples et correspondance (mémorisée, sinon proposée). N'écrit rien.
    pub async fn reprise_colonnes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &LireColonnesBody,
    ) -> Result<ColonnesLues, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let d = domaine_et_source(&b.domaine, &b.source)?;
        let t = lire_tableau(&b.contenu)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let memorisee = correspondance_memorisee(&mut tx, etab, d.code, &b.source).await?;
        tx.commit().await.map_err(db)?;
        let proposee = proposer_colonnes(d, &t.titres);
        // La mémoire ne vaut que pour les colonnes encore présentes ; le reste est proposé.
        let correspondance = match memorisee {
            Some(mut m) => {
                m.colonnes.retain(|a| t.titres.contains(&a.colonne));
                for p in proposee {
                    if !m
                        .colonnes
                        .iter()
                        .any(|a| a.champ == p.champ || a.colonne == p.colonne)
                    {
                        m.colonnes.push(p);
                    }
                }
                m
            }
            None => Correspondance {
                colonnes: proposee,
                valeurs: Vec::new(),
            },
        };
        Ok(ColonnesLues {
            exemples: t.lignes.iter().take(3).map(|(_, c)| c.clone()).collect(),
            lignes: u32::try_from(t.lignes.len()).unwrap_or(u32::MAX),
            colonnes: t.titres,
            correspondance,
        })
    }

    /// Élèves et personnels : le fichier remis au format de l'import existant.
    pub async fn reprise_convertir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EssaiBody,
    ) -> Result<Converti, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let d = domaine_et_source(&b.domaine, &b.source)?;
        if !d.conversion {
            return Err(invalide("ce type de reprise passe par un essai à blanc"));
        }
        let t = lire_tableau(&b.contenu)?;
        verifier_correspondance(d, &t.titres, &b.correspondance)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        memoriser(&mut tx, etab, actor, d.code, &b.source, &b.correspondance).await?;
        tx.commit().await.map_err(db)?;
        Ok(convertir_tableau(d, &t, &b.correspondance))
    }

    /// Essai à blanc : lit, rapproche, signale ; rien n'entre dans l'historique.
    pub async fn reprise_essai_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EssaiBody,
    ) -> Result<RapportLot, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let d = domaine_et_source(&b.domaine, &b.source)?;
        if d.conversion {
            return Err(invalide("ce type de reprise passe par l'import existant"));
        }
        let nom = b.nom_fichier.trim();
        if nom.is_empty() || nom.chars().count() > 200 {
            return Err(invalide(
                "nom de fichier obligatoire (200 caractères au plus)",
            ));
        }
        let t = lire_tableau(&b.contenu)?;
        verifier_correspondance(d, &t.titres, &b.correspondance)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        memoriser(&mut tx, etab, actor, d.code, &b.source, &b.correspondance).await?;
        let connus = annuaire(&mut tx, etab, d.sujet).await?;
        let mut lignes = Vec::with_capacity(t.lignes.len());
        for (numero, cellules) in &t.lignes {
            let v = appliquer_correspondance(d, &t.titres, cellules, &b.correspondance);
            let mut l = ranger(d, &v);
            l.numero = *numero;
            l.personne = tronquer(
                &[v.get("nom"), v.get("prenom"), v.get("ine"), v.get("email")]
                    .into_iter()
                    .flatten()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" "),
                300,
            );
            let trouve = match d.sujet {
                Sujet::Eleve => connus
                    .eleve(&v, b.nom_seul_accepte)
                    .map(|i| l.eleve = Some(i)),
                Sujet::Personnel => connus.agent(&v).map(|i| l.agent = Some(i)),
                Sujet::Aucun => Ok(()),
            };
            if let Err(m) = trouve {
                l.statut = "ecart";
                l.motif.get_or_insert(m);
            }
            if l.statut == "prete" {
                l.empreinte = Some(empreinte(d.code, &l));
            }
            lignes.push(l);
        }
        let toutes: Vec<String> = lignes.iter().filter_map(|l| l.empreinte.clone()).collect();
        let anciennes = deja_repris(&mut tx, etab, &toutes).await?;
        let mut vues = HashSet::new();
        for l in &mut lignes {
            let Some(e) = &l.empreinte else { continue };
            if anciennes.contains(e) {
                l.statut = "doublon";
                l.motif = Some("déjà repris".into());
            } else if !vues.insert(e.clone()) {
                l.statut = "doublon";
                l.motif = Some("ligne répétée dans le fichier".into());
            }
        }
        let compte = |s: &str| {
            i32::try_from(lignes.iter().filter(|l| l.statut == s).count()).unwrap_or(i32::MAX)
        };
        let lot = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_repf_lot (id, etablissement_id, domaine, source, nom_fichier, nb_pretes, nb_ecarts,
                                       nb_doublons, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(lot)
        .bind(etab)
        .bind(d.code)
        .bind(&b.source)
        .bind(nom)
        .bind(compte("prete"))
        .bind(compte("ecart"))
        .bind(compte("doublon"))
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        inserer_lignes(&mut tx, etab, lot, &lignes).await?;
        let r = rapport(&mut tx, etab, lot).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Les reprises de l'établissement, la plus récente d'abord.
    pub async fn reprise_lots_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LotRepriseDto>, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lots: Vec<LotRow> =
            sqlx::query_as(&format!("{SQL_LOT} ORDER BY cree_le DESC LIMIT 200"))
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lots.into_iter().map(Into::into).collect())
    }

    pub async fn reprise_rapport_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<RapportLot, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rapport(&mut tx, etab, lot).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Reprend les lignes prêtes. Les doublons sont recontrôlés : une autre reprise a pu passer
    /// depuis l'essai.
    pub async fn reprise_appliquer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<RapportLot, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_repf:' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let statut: Option<(String,)> = sqlx::query_as(
            "SELECT statut FROM ent_repf_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match statut.as_ref().map(|s| s.0.as_str()) {
            None => return Err(EntDbError::Domain(DomainError::NotFound)),
            Some("essai") => {}
            Some(_) => {
                return Err(EntDbError::ConflitDossier(
                    "cette reprise a déjà été appliquée ou annulée",
                ))
            }
        }
        sqlx::query(
            "UPDATE ent_repf_ligne x SET statut = 'doublon', motif = 'déjà repris'
              WHERE x.etablissement_id = $1 AND x.lot_id = $2 AND x.statut = 'prete' AND EXISTS (
                    SELECT 1 FROM ent_repf_ligne y
                      JOIN ent_repf_lot l ON l.etablissement_id = y.etablissement_id AND l.id = y.lot_id
                     WHERE y.etablissement_id = $1 AND y.empreinte = x.empreinte AND y.statut = 'prete'
                       AND l.statut = 'applique')",
        )
        .bind(etab)
        .bind(lot)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_repf_lot SET statut = 'applique', applique_par = $3, applique_le = now(),
                    nb_pretes = (SELECT count(*) FROM ent_repf_ligne WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'prete'),
                    nb_doublons = (SELECT count(*) FROM ent_repf_ligne WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'doublon')
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = rapport(&mut tx, etab, lot).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Annule une reprise (ou abandonne un essai) : ses lignes sont effacées, le lot et ses comptes
    /// restent comme trace.
    pub async fn reprise_annuler_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<RapportLot, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repf_lot SET statut = 'annule', annule_par = $3, annule_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut <> 'annule'",
        )
        .bind(etab)
        .bind(lot)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            // Inconnu, ou déjà annulé.
            rapport(&mut tx, etab, lot).await?;
            return Err(EntDbError::ConflitDossier("cette reprise est déjà annulée"));
        }
        sqlx::query("DELETE FROM ent_repf_ligne WHERE etablissement_id = $1 AND lot_id = $2")
            .bind(etab)
            .bind(lot)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r = rapport(&mut tx, etab, lot).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// L'historique repris d'un élève.
    pub async fn reprise_historique_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<LigneHistorique>, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let lignes: Vec<(
            String,
            String,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<f64>,
        )> = sqlx::query_as(
            "SELECT l.domaine, l.source, x.date_debut, x.date_fin, x.annee, x.periode, x.libelle, x.valeur, x.detail,
                    x.nombre::float8
               FROM ent_repf_ligne x JOIN ent_repf_lot l ON l.etablissement_id = x.etablissement_id AND l.id = x.lot_id
              WHERE x.etablissement_id = $1 AND x.eleve_id = $2 AND x.statut = 'prete' AND l.statut = 'applique'
              ORDER BY l.domaine, x.date_debut DESC NULLS LAST, x.annee DESC, x.periode, x.libelle LIMIT 5000",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(domaine, source, debut, fin, annee, periode, libelle, valeur, detail, nombre)| {
                    LigneHistorique {
                        domaine,
                        source,
                        date_debut: debut.map(|d| d.to_string()),
                        date_fin: fin.map(|d| d.to_string()),
                        annee,
                        periode,
                        libelle,
                        valeur,
                        detail,
                        nombre,
                    }
                },
            )
            .collect())
    }

    /// Les écarts entre les absences d'un lot et l'appel fait dans ScolIA sur la même période
    /// (année de fonctionnement en double). Les retards du fichier sont laissés de côté, les
    /// samedis et dimanches d'une absence de plusieurs jours aussi.
    pub async fn reprise_comparer_absences_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<ComparaisonAbsences, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rapport(&mut tx, etab, lot).await?;
        if r.lot.domaine != "absences" || r.lot.statut == "annule" {
            return Err(invalide(
                "la comparaison porte sur une reprise d'absences en cours ou appliquée",
            ));
        }
        let lignes: Vec<(Uuid, NaiveDate, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT eleve_id, date_debut, date_fin, valeur FROM ent_repf_ligne
              WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'prete'
                AND eleve_id IS NOT NULL AND date_debut IS NOT NULL",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut fichier = BTreeSet::new();
        for (eleve, debut, fin, type_) in lignes {
            if type_.is_some_and(|t| cle_titre(&t).contains("retard")) {
                continue;
            }
            let fin = fin.unwrap_or(debut);
            // Borne : une ligne mal saisie ne doit pas balayer des années.
            for jour in debut.iter_days().take_while(|j| *j <= fin).take(366) {
                if jour == debut || !matches!(jour.weekday(), Weekday::Sat | Weekday::Sun) {
                    fichier.insert((eleve, jour));
                }
            }
        }
        let (Some(du), Some(au)) = (
            fichier.iter().map(|x| x.1).min(),
            fichier.iter().map(|x| x.1).max(),
        ) else {
            tx.commit().await.map_err(db)?;
            return Ok(ComparaisonAbsences::default());
        };
        let scolia: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT DISTINCT eleve_id, jour FROM ent_asd_absence_seance
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let scolia: BTreeSet<(Uuid, NaiveDate)> = scolia.into_iter().collect();
        let differences: Vec<((Uuid, NaiveDate), &str)> = fichier
            .difference(&scolia)
            .map(|x| (*x, "fichier_seul"))
            .chain(scolia.difference(&fichier).map(|x| (*x, "scolia_seul")))
            .take(2000)
            .collect();
        let ids: Vec<Uuid> = differences.iter().map(|d| d.0 .0).collect();
        let noms: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let noms: HashMap<Uuid, String> = noms
            .into_iter()
            .map(|(i, n, p)| (i, format!("{n} {p}")))
            .collect();
        let mut ecarts: Vec<EcartAbsence> = differences
            .into_iter()
            .map(|((eleve_id, jour), cote)| EcartAbsence {
                eleve_id,
                eleve: noms.get(&eleve_id).cloned().unwrap_or_default(),
                jour: jour.to_string(),
                cote: cote.to_string(),
            })
            .collect();
        ecarts.sort_by(|a, b| (&a.jour, &a.eleve).cmp(&(&b.jour, &b.eleve)));
        Ok(ComparaisonAbsences {
            du: Some(du.to_string()),
            au: Some(au.to_string()),
            concordantes: i64::try_from(fichier.intersection(&scolia).count()).unwrap_or(i64::MAX),
            ecarts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_trois_separateurs_et_les_cellules_sur_plusieurs_lignes() {
        let t = lire_tableau(
            "\u{feff}Nom;Appréciation\n\"DUPONT\";\"Bon trimestre.\nÀ poursuivre ; bravo\"\n;\n",
        )
        .unwrap();
        assert_eq!(t.titres, ["Nom", "Appréciation"]);
        assert_eq!(t.lignes.len(), 1);
        assert_eq!(t.lignes[0].1[1], "Bon trimestre. À poursuivre ; bravo");
        assert_eq!(lire_tableau("a\tb\n1\t2").unwrap().lignes[0].1, ["1", "2"]);
        assert_eq!(lire_tableau("a,b\n1,2").unwrap().lignes[0].1, ["1", "2"]);
        assert!(lire_tableau("a;b\n\"1;2").is_err());
        assert!(lire_tableau("a;b\n").is_err());
    }

    #[test]
    fn propose_les_colonnes_sans_reprendre_deux_fois_la_meme() {
        let titres: Vec<String> = ["Nom élève", "Prénom", "Né le", "Jour", "Motif"]
            .map(String::from)
            .into();
        let p = proposer_colonnes(domaine("absences").unwrap(), &titres);
        let de = |c: &str| p.iter().find(|a| a.champ == c).map(|a| a.colonne.as_str());
        assert_eq!(de("nom"), Some("Nom élève"));
        assert_eq!(de("date_naissance"), Some("Né le"));
        assert_eq!(de("date_debut"), Some("Jour"));
        assert_eq!(de("libelle"), Some("Motif"));
        assert_eq!(p.len(), 5);
    }

    #[test]
    fn convertit_au_format_des_eleves_sans_inventer_de_colonne() {
        let d = domaine("eleves").unwrap();
        let t = lire_tableau(
            "NOM,PRENOM,NAISSANCE,CLASSE\nDurand,Zoé,01/09/2012,\"6e;A\"\n,Max,01/01/2012,6B\n",
        )
        .unwrap();
        let m = Correspondance {
            colonnes: proposer_colonnes(d, &t.titres),
            valeurs: vec![],
        };
        let c = convertir_tableau(d, &t, &m);
        assert_eq!(
            c.contenu,
            "nom;prenom;date_naissance;classe\nDurand;Zoé;01/09/2012;\"6e;A\"\n"
        );
        assert_eq!((c.lignes, c.ecarts.len()), (1, 1));
    }

    #[test]
    fn la_conversion_eleves_suit_les_colonnes_de_l_import() {
        let codes: Vec<&str> = domaine("eleves")
            .unwrap()
            .champs
            .iter()
            .map(|c| c.code)
            .collect();
        for c in &codes {
            assert!(crate::imports::COLONNES.contains(c), "{c}");
        }
        assert_eq!(codes.len(), crate::imports::COLONNES.len());
    }

    #[test]
    fn ecarte_une_ligne_au_premier_defaut() {
        let d = domaine("resultats").unwrap();
        let v = BTreeMap::from([
            ("annee", "2025-2026".to_string()),
            ("periode", "T1".into()),
            ("libelle", "Maths".into()),
            ("nombre", "douze".into()),
        ]);
        let l = ranger(d, &v);
        assert_eq!(l.statut, "ecart");
        assert!(l.motif.unwrap().contains("nombre illisible"));
        assert_eq!(lire_nombre("12,455"), Some(12.46));
        assert_eq!(lire_nombre("1e12"), None);
    }
}
