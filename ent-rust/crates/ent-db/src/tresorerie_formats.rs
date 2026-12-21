//! Socle 48, lot CG7b : fonctions **pures** de la trésorerie — lecture des relevés (CAMT.053, OFX, CSV `;`), IBAN (masque, empreinte),
//! empreinte d'un mouvement et appariement automatique du rapprochement. Aucune base, aucune horloge, aucun réseau.
//!
//! La lecture est volontairement tolérante sur la forme (balises repérées par leur nom, sans analyseur XML complet) et stricte sur le fond :
//! un montant ou une date illisible refuse tout le fichier, jamais une ligne seulement.

use chrono::NaiveDate;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Un mouvement lu dans un fichier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MouvementBrut {
    pub date_operation: NaiveDate,
    pub date_valeur: Option<NaiveDate>,
    /// Positif : crédit du compte (encaissement).
    pub montant: i64,
    pub libelle: String,
    pub reference: Option<String>,
    pub contrepartie: Option<String>,
    pub iban_contrepartie: Option<String>,
}

/// Un relevé lu : soldes et période quand le fichier les porte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReleveBrut {
    pub date_debut: Option<NaiveDate>,
    pub date_fin: Option<NaiveDate>,
    pub solde_initial: Option<i64>,
    pub solde_final: Option<i64>,
    pub mouvements: Vec<MouvementBrut>,
}

pub(crate) const MAX_MOUVEMENTS: usize = 20_000;
pub(crate) const MAX_FICHIER: usize = 8 * 1024 * 1024;

pub(crate) fn sha256_hex(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

/// Montant décimal (`1 234,56`, `-12.3`, `+5`) en centimes ; deux décimales au plus.
pub(crate) fn parse_montant(s: &str) -> Option<i64> {
    let t: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}')
        .collect();
    let t = t.replace(',', ".");
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, t.strip_prefix('+').unwrap_or(&t).to_string()),
    };
    let (ent, dec) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if ent.is_empty() && dec.is_empty()
        || dec.len() > 2
        || !ent.chars().all(|c| c.is_ascii_digit())
        || !dec.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let e: i64 = if ent.is_empty() { 0 } else { ent.parse().ok()? };
    let d: i64 = match dec.len() {
        0 => 0,
        1 => dec.parse::<i64>().ok()? * 10,
        _ => dec.parse().ok()?,
    };
    let v = e.checked_mul(100)?.checked_add(d)?;
    if v > 1_000_000_000_000 {
        return None;
    }
    Some(if neg { -v } else { v })
}

/// Date `YYYY-MM-DD`, `DD/MM/YYYY` ou `YYYYMMDD…` (OFX).
pub(crate) fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    if let Some(d) = s
        .get(..10)
        .and_then(|x| NaiveDate::parse_from_str(x, "%Y-%m-%d").ok())
    {
        return Some(d);
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%d/%m/%Y") {
        return Some(d);
    }
    if s.len() >= 8 && s.as_bytes()[..8].iter().all(u8::is_ascii_digit) {
        return NaiveDate::parse_from_str(&s[..8], "%Y%m%d").ok();
    }
    None
}

fn decode(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

/// Blocs `<tag …>…</tag>` successifs.
fn blocs<'a>(s: &'a str, tag: &str) -> Vec<&'a str> {
    let (ouv, fer) = (format!("<{tag}"), format!("</{tag}>"));
    let mut out = Vec::new();
    let mut reste = s;
    while let Some(i) = reste.find(&ouv) {
        let apres = &reste[i + ouv.len()..];
        let Some(c) = apres.chars().next() else { break };
        if !(c == '>' || c.is_whitespace() || c == '/') {
            reste = apres;
            continue;
        }
        let Some(g) = apres.find('>') else { break };
        let corps = &apres[g + 1..];
        let Some(f) = corps.find(&fer) else { break };
        out.push(&corps[..f]);
        reste = &corps[f + fer.len()..];
    }
    out
}

fn premier<'a>(s: &'a str, tag: &str) -> Option<&'a str> {
    blocs(s, tag).into_iter().next()
}

fn texte(s: &str, tag: &str) -> Option<String> {
    premier(s, tag).map(decode).filter(|t| !t.is_empty())
}

/// CAMT.053 : écritures `Ntry`, soldes `OPBD`/`CLBD`.
pub(crate) fn lire_camt053(x: &str) -> Result<ReleveBrut, &'static str> {
    let mut mouvements = Vec::new();
    for n in blocs(x, "Ntry") {
        let montant = parse_montant(&texte(n, "Amt").ok_or("CAMT : montant absent")?)
            .ok_or("CAMT : montant illisible")?;
        if montant <= 0 {
            return Err("CAMT : montant positif attendu avec CdtDbtInd");
        }
        let credit = match texte(n, "CdtDbtInd").as_deref() {
            Some("CRDT") => true,
            Some("DBIT") => false,
            _ => return Err("CAMT : sens CRDT ou DBIT absent"),
        };
        let date = |b: &str| {
            premier(n, b)
                .and_then(|d| texte(d, "Dt").or_else(|| texte(d, "DtTm")))
                .as_deref()
                .and_then(parse_date)
        };
        let date_operation = date("BookgDt")
            .or_else(|| date("ValDt"))
            .ok_or("CAMT : date de comptabilisation absente ou illisible")?;
        let parties = premier(n, "RltdPties").unwrap_or("");
        let contre =
            premier(parties, if credit { "Dbtr" } else { "Cdtr" }).and_then(|p| texte(p, "Nm"));
        let libelle = texte(n, "Ustrd")
            .or_else(|| texte(n, "AddtlNtryInf"))
            .unwrap_or_else(|| "Opération bancaire".into());
        mouvements.push(MouvementBrut {
            date_operation,
            date_valeur: date("ValDt"),
            montant: if credit { montant } else { -montant },
            libelle: libelle.chars().take(200).collect(),
            reference: texte(n, "NtryRef")
                .or_else(|| texte(n, "AcctSvcrRef"))
                .or_else(|| texte(n, "EndToEndId"))
                .map(|r| r.chars().take(100).collect()),
            contrepartie: contre.map(|c| c.chars().take(120).collect()),
            iban_contrepartie: texte(parties, "IBAN"),
        });
    }
    let solde = |code: &str| -> Result<Option<i64>, &'static str> {
        for b in blocs(x, "Bal") {
            if texte(b, "Cd").as_deref() == Some(code) {
                let m = parse_montant(&texte(b, "Amt").ok_or("CAMT : solde sans montant")?)
                    .ok_or("CAMT : solde illisible")?;
                return Ok(Some(if texte(b, "CdtDbtInd").as_deref() == Some("DBIT") {
                    -m
                } else {
                    m
                }));
            }
        }
        Ok(None)
    };
    let (d, f) = match premier(x, "FrToDt") {
        Some(p) => (
            texte(p, "FrDtTm").as_deref().and_then(parse_date),
            texte(p, "ToDtTm").as_deref().and_then(parse_date),
        ),
        None => (None, None),
    };
    Ok(ReleveBrut {
        date_debut: d,
        date_fin: f,
        solde_initial: solde("OPBD")?,
        solde_final: solde("CLBD")?,
        mouvements,
    })
}

fn valeur_ofx(s: &str, tag: &str) -> Option<String> {
    let ouv = format!("<{tag}>");
    let i = s.find(&ouv)? + ouv.len();
    let v: String = s[i..]
        .chars()
        .take_while(|c| *c != '<' && *c != '\n' && *c != '\r')
        .collect();
    Some(decode(&v)).filter(|v| !v.is_empty())
}

/// OFX 1.x (SGML) et 2.x (XML) : `STMTTRN`, `LEDGERBAL`.
pub(crate) fn lire_ofx(x: &str) -> Result<ReleveBrut, &'static str> {
    let mut mouvements = Vec::new();
    for part in x.split("<STMTTRN>").skip(1) {
        let b = part.split("</STMTTRN>").next().unwrap_or(part);
        let montant = parse_montant(&valeur_ofx(b, "TRNAMT").ok_or("OFX : montant absent")?)
            .ok_or("OFX : montant illisible")?;
        let date_operation = valeur_ofx(b, "DTPOSTED")
            .as_deref()
            .and_then(parse_date)
            .ok_or("OFX : date absente ou illisible")?;
        let nom = valeur_ofx(b, "NAME");
        let memo = valeur_ofx(b, "MEMO");
        let libelle = match (&nom, &memo) {
            (Some(n), Some(m)) => format!("{n} {m}"),
            (Some(v), None) | (None, Some(v)) => v.clone(),
            _ => "Opération bancaire".into(),
        };
        mouvements.push(MouvementBrut {
            date_operation,
            date_valeur: valeur_ofx(b, "DTUSER").as_deref().and_then(parse_date),
            montant,
            libelle: libelle.chars().take(200).collect(),
            reference: valeur_ofx(b, "FITID")
                .or_else(|| valeur_ofx(b, "CHECKNUM"))
                .map(|r| r.chars().take(100).collect()),
            contrepartie: nom.map(|n| n.chars().take(120).collect()),
            iban_contrepartie: None,
        });
    }
    let solde_final = match x.find("<LEDGERBAL>") {
        Some(i) => Some(
            parse_montant(&valeur_ofx(&x[i..], "BALAMT").ok_or("OFX : solde sans montant")?)
                .ok_or("OFX : solde illisible")?,
        ),
        None => None,
    };
    Ok(ReleveBrut {
        date_debut: valeur_ofx(x, "DTSTART").as_deref().and_then(parse_date),
        date_fin: valeur_ofx(x, "DTEND").as_deref().and_then(parse_date),
        solde_initial: None,
        solde_final,
        mouvements,
    })
}

/// CSV `;` : `date;libelle;montant[;reference[;contrepartie]]`, en-tête facultatif, lignes `#solde_initial;…` et `#solde_final;…`.
pub(crate) fn lire_csv(x: &str) -> Result<ReleveBrut, &'static str> {
    let mut r = ReleveBrut {
        date_debut: None,
        date_fin: None,
        solde_initial: None,
        solde_final: None,
        mouvements: Vec::new(),
    };
    for l in x.lines() {
        let l = l.trim();
        if l.is_empty() {
            continue;
        }
        let c: Vec<&str> = l.split(';').map(str::trim).collect();
        if let Some(cle) = c[0].strip_prefix('#') {
            let v =
                parse_montant(c.get(1).copied().unwrap_or("")).ok_or("CSV : solde illisible")?;
            match cle {
                "solde_initial" => r.solde_initial = Some(v),
                "solde_final" => r.solde_final = Some(v),
                _ => return Err("CSV : ligne # inconnue"),
            }
            continue;
        }
        if c[0].eq_ignore_ascii_case("date") {
            continue;
        }
        if c.len() < 3 {
            return Err("CSV : colonnes attendues date;libelle;montant");
        }
        let date_operation = parse_date(c[0]).ok_or("CSV : date illisible")?;
        let montant = parse_montant(c[2]).ok_or("CSV : montant illisible")?;
        let opt = |k: usize, max: usize| {
            c.get(k)
                .filter(|v| !v.is_empty())
                .map(|v| v.chars().take(max).collect::<String>())
        };
        if c[1].is_empty() {
            return Err("CSV : libellé vide");
        }
        r.mouvements.push(MouvementBrut {
            date_operation,
            date_valeur: None,
            montant,
            libelle: c[1].chars().take(200).collect(),
            reference: opt(3, 100),
            contrepartie: opt(4, 120),
            iban_contrepartie: None,
        });
    }
    Ok(r)
}

/// Lit un fichier selon son format, avec les contrôles communs (taille, nombre, montants non nuls).
pub(crate) fn lire(format: &str, contenu: &str) -> Result<ReleveBrut, &'static str> {
    if contenu.len() > MAX_FICHIER {
        return Err("fichier trop gros (8 Mo au plus)");
    }
    let r = match format {
        "camt053" => lire_camt053(contenu)?,
        "ofx" => lire_ofx(contenu)?,
        "csv" => lire_csv(contenu)?,
        _ => return Err("format : camt053, ofx ou csv"),
    };
    if r.mouvements.len() > MAX_MOUVEMENTS {
        return Err("20 000 mouvements au plus par fichier");
    }
    if r.mouvements.iter().any(|m| m.montant == 0) {
        return Err("mouvement de montant nul");
    }
    Ok(r)
}

/// Empreintes des mouvements d'un fichier : un mouvement identique (date, montant, libellé, référence) qui se répète prend un rang, pour que
/// deux relevés qui se recouvrent donnent les mêmes empreintes aux mêmes opérations.
pub(crate) fn empreintes_mouvements(compte: Uuid, mvts: &[MouvementBrut]) -> Vec<String> {
    let mut rangs: BTreeMap<String, usize> = BTreeMap::new();
    mvts.iter()
        .map(|m| {
            let cle = format!(
                "{}|{}|{}|{}|{}",
                m.date_operation,
                m.montant,
                m.libelle.to_lowercase(),
                m.reference.as_deref().unwrap_or("").to_lowercase(),
                m.contrepartie.as_deref().unwrap_or("").to_lowercase()
            );
            let rang = rangs
                .entry(cle.clone())
                .and_modify(|r| *r += 1)
                .or_insert(0);
            sha256_hex(&format!("mvt|{compte}|{cle}|{rang}"))
        })
        .collect()
}

/// IBAN normalisé (sans espaces, majuscules) s'il est valide (forme et clé modulo 97).
pub(crate) fn iban_normalise(s: &str) -> Option<String> {
    let n: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    if !(15..=34).contains(&n.len()) || !n.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let b = n.as_bytes();
    if !(b[0].is_ascii_uppercase()
        && b[1].is_ascii_uppercase()
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit())
    {
        return None;
    }
    let mut reste: u32 = 0;
    for c in n[4..].chars().chain(n[..4].chars()) {
        let v = c.to_digit(36)?;
        reste = if v >= 10 {
            (reste * 100 + v) % 97
        } else {
            (reste * 10 + v) % 97
        };
    }
    (reste == 1).then_some(n)
}

/// `FR76*********…1234` : quatre premiers et quatre derniers caractères.
pub(crate) fn iban_masque(n: &str) -> String {
    let c: Vec<char> = n.chars().collect();
    let milieu = "*".repeat(c.len().saturating_sub(8));
    format!(
        "{}{}{}",
        c[..4].iter().collect::<String>(),
        milieu,
        c[c.len() - 4..].iter().collect::<String>()
    )
}

pub(crate) fn iban_empreinte(etab: Uuid, iban: &str) -> String {
    sha256_hex(&format!("iban|{etab}|{iban}"))
}

// ───────────────────────── Appariement ─────────────────────────

pub(crate) const FENETRE_JOURS: i64 = 30;
/// Score minimal d'un rapprochement automatique : même montant et même jour, sans concurrent aussi bon.
pub(crate) const SEUIL_AUTO: i16 = 85;

fn jetons(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 4)
        .map(str::to_lowercase)
        .collect()
}

/// Score 0 à 100 d'une paire de **même montant** : 60 de base, la proximité des dates (jusqu'à 25), une référence commune (15), un mot
/// commun d'au moins quatre lettres (8). `None` au-delà de la fenêtre de 30 jours.
pub(crate) fn score_paire(
    date_mvt: NaiveDate,
    libelle_mvt: &str,
    reference_mvt: Option<&str>,
    date_lig: NaiveDate,
    piece_lig: Option<&str>,
    libelle_lig: &str,
) -> Option<i16> {
    let ecart = (date_mvt - date_lig).num_days().abs();
    if ecart > FENETRE_JOURS {
        return None;
    }
    let mut s: i16 = 60
        + match ecart {
            0 => 25,
            1 => 22,
            2..=3 => 18,
            4..=7 => 10,
            _ => 3,
        };
    let ref_l = reference_mvt
        .map(str::to_lowercase)
        .filter(|r| r.chars().count() >= 4);
    if let Some(r) = ref_l {
        let hay = format!(
            "{} {}",
            piece_lig.unwrap_or("").to_lowercase(),
            libelle_lig.to_lowercase()
        );
        if hay.contains(&r) {
            s += 15;
        }
    }
    let (a, b) = (jetons(libelle_mvt), jetons(libelle_lig));
    if a.iter().any(|t| b.contains(t)) {
        s += 8;
    }
    Some(s.min(100))
}

/// Entrée d'appariement : identifiant, montant signé, et, côté mouvement, les candidats (ligne, score) de même montant.
pub(crate) struct CandidatsMouvement {
    pub mouvement: Uuid,
    pub candidats: Vec<(Uuid, i16)>,
}

/// Appariement automatique : une paire est retenue si son score atteint [`SEUIL_AUTO`], si elle est la seule meilleure du mouvement **et**
/// la seule meilleure de la ligne (pas d'ex æquo, pas de ligne convoitée par deux mouvements). Renvoie (paires, ambigus, sans candidat).
pub(crate) fn apparier(entrees: &[CandidatsMouvement]) -> (Vec<(Uuid, Uuid, i16)>, i32, i32) {
    let mut par_ligne: BTreeMap<Uuid, Vec<(Uuid, i16)>> = BTreeMap::new();
    for e in entrees {
        for (l, s) in &e.candidats {
            par_ligne.entry(*l).or_default().push((e.mouvement, *s));
        }
    }
    let (mut paires, mut ambigus, mut sans) = (Vec::new(), 0, 0);
    for e in entrees {
        if e.candidats.is_empty() {
            sans += 1;
            continue;
        }
        let meilleur = e.candidats.iter().map(|c| c.1).max().unwrap_or(0);
        let tete: Vec<_> = e.candidats.iter().filter(|c| c.1 == meilleur).collect();
        if meilleur < SEUIL_AUTO || tete.len() != 1 {
            ambigus += 1;
            continue;
        }
        let (ligne, score) = *tete[0];
        let rivaux = &par_ligne[&ligne];
        let max_l = rivaux.iter().map(|c| c.1).max().unwrap_or(0);
        if max_l == score && rivaux.iter().filter(|c| c.1 == max_l).count() == 1 {
            paires.push((e.mouvement, ligne, score));
        } else {
            ambigus += 1;
        }
    }
    (paires, ambigus, sans)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    #[test]
    fn montants_et_dates() {
        assert_eq!(parse_montant("1 234,56"), Some(123_456));
        assert_eq!(parse_montant("-12.3"), Some(-1_230));
        assert_eq!(parse_montant("+5"), Some(500));
        assert_eq!(parse_montant("1,234"), None);
        assert_eq!(parse_montant("abc"), None);
        assert_eq!(parse_montant(""), None);
        assert_eq!(parse_date("2026-09-03"), Some(d(2026, 9, 3)));
        assert_eq!(parse_date("03/09/2026"), Some(d(2026, 9, 3)));
        assert_eq!(parse_date("20260903120000"), Some(d(2026, 9, 3)));
        assert_eq!(parse_date("hier"), None);
    }

    #[test]
    fn iban_valide_masque_et_empreinte() {
        let i = iban_normalise("fr14 2004 1010 0505 0001 3M02 606").unwrap();
        assert_eq!(i, "FR1420041010050500013M02606");
        assert_eq!(iban_masque(&i), format!("FR14{}2606", "*".repeat(19)));
        assert!(iban_normalise("FR1420041010050500013M02607").is_none());
        assert!(iban_normalise("1234").is_none());
        let e = Uuid::new_v4();
        assert_ne!(iban_empreinte(e, &i), iban_empreinte(Uuid::new_v4(), &i));
        assert!(!iban_masque(&i).contains("20041010"));
    }

    #[test]
    fn csv_ofx_camt() {
        let r = lire_csv("#solde_initial;1000,00\ndate;libelle;montant;reference\n2026-09-03;VIR famille;120,50;REF123\n04/09/2026;Prélèvement EDF;-80\n#solde_final;1040,50\n").unwrap();
        assert_eq!(
            (r.solde_initial, r.solde_final, r.mouvements.len()),
            (Some(100_000), Some(104_050), 2)
        );
        assert_eq!(r.mouvements[0].reference.as_deref(), Some("REF123"));
        assert_eq!(r.mouvements[1].montant, -8_000);
        assert!(lire_csv("2026-09-03;x").is_err());
        assert!(lire("csv", "2026-09-03;x;0").is_err());
        assert!(lire("pdf", "").is_err());

        let ofx = "<OFX><BANKTRANLIST><DTSTART>20260901<DTEND>20260930<STMTTRN><TRNTYPE>CREDIT<DTPOSTED>20260903120000<TRNAMT>120.50<FITID>A1<NAME>DUPONT<MEMO>cantine</STMTTRN></BANKTRANLIST><LEDGERBAL><BALAMT>1120.50</LEDGERBAL></OFX>";
        let r = lire_ofx(ofx).unwrap();
        assert_eq!(
            (r.date_debut, r.date_fin, r.solde_final),
            (Some(d(2026, 9, 1)), Some(d(2026, 9, 30)), Some(112_050))
        );
        assert_eq!(
            (r.mouvements[0].montant, r.mouvements[0].libelle.as_str()),
            (12_050, "DUPONT cantine")
        );

        let camt = "<Document><BkToCstmrStmt><Stmt><FrToDt><FrDtTm>2026-09-01T00:00:00</FrDtTm><ToDtTm>2026-09-30T23:59:59</ToDtTm></FrToDt>\
            <Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy=\"EUR\">1000.00</Amt><CdtDbtInd>CRDT</CdtDbtInd></Bal>\
            <Bal><Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp><Amt Ccy=\"EUR\">900.00</Amt><CdtDbtInd>CRDT</CdtDbtInd></Bal>\
            <Ntry><NtryRef>N1</NtryRef><Amt Ccy=\"EUR\">100.00</Amt><CdtDbtInd>DBIT</CdtDbtInd><BookgDt><Dt>2026-09-05</Dt></BookgDt><ValDt><Dt>2026-09-06</Dt></ValDt>\
            <NtryDtls><TxDtls><RltdPties><Cdtr><Nm>EDF &amp; Cie</Nm></Cdtr><CdtrAcct><Id><IBAN>FR1420041010050500013M02606</IBAN></Id></CdtrAcct></RltdPties>\
            <RmtInf><Ustrd>Facture septembre</Ustrd></RmtInf></TxDtls></NtryDtls></Ntry></Stmt></BkToCstmrStmt></Document>";
        let r = lire_camt053(camt).unwrap();
        assert_eq!(
            (r.solde_initial, r.solde_final),
            (Some(100_000), Some(90_000))
        );
        let m = &r.mouvements[0];
        assert_eq!(
            (m.montant, m.libelle.as_str(), m.contrepartie.as_deref()),
            (-10_000, "Facture septembre", Some("EDF & Cie"))
        );
        assert_eq!(
            (m.date_valeur, m.reference.as_deref()),
            (Some(d(2026, 9, 6)), Some("N1"))
        );
        assert!(m.iban_contrepartie.is_some());
        assert!(lire_camt053("<Ntry><Amt>1</Amt></Ntry>").is_err());
    }

    #[test]
    fn empreintes_idempotentes_et_rangs() {
        let m = MouvementBrut {
            date_operation: d(2026, 9, 3),
            date_valeur: None,
            montant: 500,
            libelle: "Cantine".into(),
            reference: None,
            contrepartie: None,
            iban_contrepartie: None,
        };
        let c = Uuid::new_v4();
        let un = empreintes_mouvements(c, std::slice::from_ref(&m));
        let deux = empreintes_mouvements(c, &[m.clone(), m.clone()]);
        assert_eq!(un[0], deux[0]);
        assert_ne!(deux[0], deux[1]);
        assert_ne!(un[0], empreintes_mouvements(Uuid::new_v4(), &[m])[0]);
    }

    #[test]
    fn score_et_appariement() {
        let s = score_paire(
            d(2026, 9, 3),
            "VIR DUPONT cantine",
            Some("REF123"),
            d(2026, 9, 3),
            Some("REF123"),
            "Règlement cantine",
        )
        .unwrap();
        assert_eq!(s, 100);
        assert_eq!(
            score_paire(d(2026, 9, 3), "x", None, d(2026, 9, 3), None, "y"),
            Some(85)
        );
        assert_eq!(
            score_paire(d(2026, 9, 3), "x", None, d(2026, 9, 10), None, "y"),
            Some(70)
        );
        assert_eq!(
            score_paire(d(2026, 9, 3), "x", None, d(2026, 11, 10), None, "y"),
            None
        );
        let (m1, m2, l1, l2) = (
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
        );
        // Unique : retenu. Ex æquo : ambigu. Aucun candidat : compté à part.
        let (p, a, sans) = apparier(&[
            CandidatsMouvement {
                mouvement: m1,
                candidats: vec![(l1, 90)],
            },
            CandidatsMouvement {
                mouvement: m2,
                candidats: vec![],
            },
        ]);
        assert_eq!((p, a, sans), (vec![(m1, l1, 90)], 0, 1));
        let (p, a, _) = apparier(&[CandidatsMouvement {
            mouvement: m1,
            candidats: vec![(l1, 90), (l2, 90)],
        }]);
        assert_eq!((p.len(), a), (0, 1));
        // Deux mouvements convoitent la même ligne à score égal : aucun n'est apparié.
        let (p, a, _) = apparier(&[
            CandidatsMouvement {
                mouvement: m1,
                candidats: vec![(l1, 90)],
            },
            CandidatsMouvement {
                mouvement: m2,
                candidats: vec![(l1, 90)],
            },
        ]);
        assert_eq!((p.len(), a), (0, 2));
        // Sous le seuil : à la main.
        let (p, a, _) = apparier(&[CandidatsMouvement {
            mouvement: m1,
            candidats: vec![(l1, 70)],
        }]);
        assert_eq!((p.len(), a), (0, 1));
    }
}
