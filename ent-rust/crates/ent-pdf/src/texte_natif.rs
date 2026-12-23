//! Texte natif d'un PDF **reçu** (factures de fournisseurs) — socle 48, lot CG20.
//!
//! Lecture **tolérante et bornée** : aucune panique, aucun appel externe, aucune exécution. On repère les
//! objets (`n g obj … endobj`), on décompresse les flux `FlateDecode` (plafond cumulé), on regroupe les flux
//! de contenu par page (`/Contents`) et on lit les opérateurs de texte (`Tj`, `TJ`, `'`, `"`, `Td`, `TD`,
//! `T*`, `Tm`). Les polices incorporées à codes de 2 octets sont traduites par leur `ToUnicode` quand elle
//! existe.
//!
//! **Limites assumées** : pas de lecture des PDF chiffrés (refusés plus haut par le désarmement), pas de
//! reconstitution de tableaux, pas d'OCR (une page scannée donne un texte vide : la pièce se saisit alors à la
//! main, Q-CG47). Un PDF dont le texte n'est pas lisible renvoie des pages vides, jamais une erreur.

use crate::inflate;
use std::collections::HashMap;

/// Plafond de texte conservé par page (caractères) : un PDF piégé ne gonfle pas la base.
pub const MAX_CARACTERES_PAGE: usize = 60_000;
/// Nombre maximal de pages lues.
pub const MAX_PAGES: usize = 200;
/// Plafond de décompression cumulé.
const PLAFOND_DECOMPRESSE: usize = 32 * 1024 * 1024;

struct Objet {
    dico: Vec<u8>,
    flux: Option<Vec<u8>>,
}

fn trouver(h: &[u8], a: &[u8], depuis: usize) -> Option<usize> {
    if a.is_empty() || depuis >= h.len() || h.len() < a.len() {
        return None;
    }
    h[depuis..].windows(a.len()).position(|w| w == a).map(|p| p + depuis)
}

fn nombre_avant(h: &[u8], fin: usize) -> Option<(usize, usize)> {
    // « n g » juste avant la position `fin` : renvoie (numéro, début du numéro).
    let mut i = fin;
    while i > 0 && h[i - 1].is_ascii_whitespace() {
        i -= 1;
    }
    let fin_gen = i;
    while i > 0 && h[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i == fin_gen {
        return None;
    }
    while i > 0 && h[i - 1].is_ascii_whitespace() {
        i -= 1;
    }
    let fin_num = i;
    while i > 0 && h[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i == fin_num || fin_num - i > 9 {
        return None;
    }
    let n: usize = std::str::from_utf8(&h[i..fin_num]).ok()?.parse().ok()?;
    Some((n, i))
}

fn lire_objets(pdf: &[u8]) -> (Vec<(usize, Objet)>, usize) {
    let mut objets = Vec::new();
    let mut total = 0usize;
    let mut pos = 0;
    while let Some(p) = trouver(pdf, b"obj", pos) {
        pos = p + 3;
        // « endobj » contient « obj » : on ne veut que « n g obj ».
        if p >= 3 && &pdf[p - 3..p] == b"end" {
            continue;
        }
        let Some((num, _)) = nombre_avant(pdf, p) else { continue };
        let corps_debut = p + 3;
        let fin = trouver(pdf, b"endobj", corps_debut).unwrap_or(pdf.len());
        let corps = &pdf[corps_debut..fin];
        let (dico, flux) = match trouver(corps, b"stream", 0) {
            Some(s) => {
                let dico = corps[..s].to_vec();
                let mut d = s + 6;
                if corps.get(d) == Some(&b'\r') {
                    d += 1;
                }
                if corps.get(d) == Some(&b'\n') {
                    d += 1;
                }
                let f = trouver(corps, b"endstream", d).unwrap_or(corps.len());
                let mut brut = &corps[d.min(f)..f];
                while brut.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
                    brut = &brut[..brut.len() - 1];
                }
                let est_image = trouver(&dico, b"/Image", 0).is_some() || trouver(&dico, b"/FontFile", 0).is_some();
                let decode = if est_image {
                    None
                } else if trouver(&dico, b"/FlateDecode", 0).is_some() || trouver(&dico, b"/Fl", 0).is_some() {
                    inflate::zlib(brut, PLAFOND_DECOMPRESSE.saturating_sub(total)).ok()
                } else if trouver(&dico, b"/Filter", 0).is_some() {
                    None
                } else {
                    Some(brut.to_vec())
                };
                if let Some(v) = &decode {
                    total += v.len();
                }
                (dico, decode)
            }
            None => (corps.to_vec(), None),
        };
        objets.push((num, Objet { dico, flux }));
        pos = fin.max(pos);
        if objets.len() > 200_000 {
            break;
        }
    }
    (objets, total)
}

/// Références `n 0 R` trouvées après `cle` (une seule, ou un tableau).
fn references_apres(dico: &[u8], cle: &[u8]) -> Vec<usize> {
    let Some(p) = trouver(dico, cle, 0) else { return Vec::new() };
    let reste = &dico[p + cle.len()..];
    let t = String::from_utf8_lossy(&reste[..reste.len().min(400)]).into_owned();
    let t = t.trim_start();
    let (zone, tableau) = if let Some(r) = t.strip_prefix('[') {
        (r.split(']').next().unwrap_or("").to_string(), true)
    } else {
        (t.to_string(), false)
    };
    let jetons: Vec<&str> = zone.split_whitespace().collect();
    let mut sortie = Vec::new();
    let mut i = 0;
    while i + 2 < jetons.len() {
        let ok = jetons[i + 2].starts_with('R') && jetons[i + 1].chars().all(|c| c.is_ascii_digit());
        match (ok, jetons[i].parse::<usize>()) {
            (true, Ok(n)) => {
                sortie.push(n);
                i += 3;
                if !tableau {
                    break;
                }
            }
            _ => {
                if !tableau {
                    break;
                }
                i += 1;
            }
        }
    }
    sortie
}

fn lire_to_unicode(flux: &[u8]) -> HashMap<u16, String> {
    let t = String::from_utf8_lossy(flux).into_owned();
    let mut m = HashMap::new();
    let hex = |s: &str| -> Option<u32> { u32::from_str_radix(s.trim(), 16).ok() };
    let utf16 = |s: &str| -> Option<String> {
        let s = s.trim();
        if s.is_empty() || !s.len().is_multiple_of(4) {
            return None;
        }
        let u: Vec<u16> = (0..s.len() / 4).filter_map(|i| u16::from_str_radix(&s[4 * i..4 * i + 4], 16).ok()).collect();
        String::from_utf16(&u).ok()
    };
    let mut mode = 0;
    for l in t.lines() {
        let l = l.trim();
        if l.ends_with("beginbfchar") {
            mode = 1;
        } else if l.ends_with("beginbfrange") {
            mode = 2;
        } else if l.starts_with("endbf") {
            mode = 0;
        } else if mode == 1 {
            let v: Vec<&str> = l.split(['<', '>']).filter(|x| !x.trim().is_empty()).collect();
            if v.len() >= 2 {
                if let (Some(c), Some(u)) = (hex(v[0]), utf16(v[1])) {
                    if let Ok(c) = u16::try_from(c) {
                        m.insert(c, u);
                    }
                }
            }
        } else if mode == 2 {
            let v: Vec<&str> = l.split(['<', '>']).filter(|x| !x.trim().is_empty() && !x.trim().starts_with('[') && x.trim() != "]").collect();
            if v.len() >= 3 && !l.contains('[') {
                if let (Some(a), Some(b), Some(d)) = (hex(v[0]), hex(v[1]), hex(v[2])) {
                    for (k, c) in (a..=b.min(a + 512)).enumerate() {
                        if let (Ok(c16), Some(ch)) = (u16::try_from(c), char::from_u32(d + k as u32)) {
                            m.insert(c16, ch.to_string());
                        }
                    }
                }
            }
        }
    }
    m
}

/// Polices (nom de ressource → table ToUnicode) d'une page.
fn polices_de_page(
    page: &Objet,
    par_num: &HashMap<usize, &Objet>,
) -> HashMap<String, HashMap<u16, String>> {
    let mut res = HashMap::new();
    // Dictionnaire des ressources : en ligne dans la page, ou objet référencé.
    let mut zones: Vec<Vec<u8>> = vec![page.dico.clone()];
    for n in references_apres(&page.dico, b"/Resources") {
        if let Some(o) = par_num.get(&n) {
            zones.push(o.dico.clone());
        }
    }
    for z in zones {
        let Some(p) = trouver(&z, b"/Font", 0) else { continue };
        let reste = &z[p + 5..];
        let t = String::from_utf8_lossy(&reste[..reste.len().min(2000)]).into_owned();
        let t = t.trim_start();
        let dico_police: String = if t.starts_with("<<") {
            t.split(">>").next().unwrap_or("").to_string()
        } else {
            // `/Font n 0 R` : objet indirect.
            let n: Option<usize> = t.split_whitespace().next().and_then(|x| x.parse().ok());
            n.and_then(|n| par_num.get(&n)).map(|o| String::from_utf8_lossy(&o.dico).into_owned()).unwrap_or_default()
        };
        let jetons: Vec<&str> = dico_police.split_whitespace().collect();
        let mut i = 0;
        while i + 3 < jetons.len() {
            if jetons[i].starts_with('/') && jetons.get(i + 3).is_some_and(|r| r.starts_with('R')) {
                let nom = jetons[i].trim_start_matches('/').trim_start_matches("<<").to_string();
                if let Ok(n) = jetons[i + 1].parse::<usize>() {
                    if let Some(f) = par_num.get(&n) {
                        let tu = references_apres(&f.dico, b"/ToUnicode");
                        if let Some(cm) = tu.first().and_then(|n| par_num.get(n)).and_then(|o| o.flux.as_ref()) {
                            res.insert(nom, lire_to_unicode(cm));
                        } else {
                            res.entry(nom).or_insert_with(HashMap::new);
                        }
                    }
                }
                i += 4;
            } else {
                i += 1;
            }
        }
    }
    res
}

fn octet_en_char(b: u8) -> char {
    // WinAnsi ≈ Latin-1 pour les lettres accentuées du français ; quelques cas propres à Windows-1252.
    match b {
        0x80 => '€',
        0x92 => '’',
        0x96 => '–',
        0x97 => '—',
        0x91 => '‘',
        0x93 => '“',
        0x94 => '”',
        0x85 => '…',
        0x20..=0x7E | 0xA0..=0xFF => b as char,
        _ => ' ',
    }
}

fn decoder(octets: &[u8], hexa: bool, police: Option<&HashMap<u16, String>>) -> String {
    match police {
        Some(m) if !m.is_empty() => {
            // Codes de 2 octets (CID `Identity-H`) si la table les reconnaît pour l'essentiel, sinon 1 octet.
            let deux = |c: &[u8]| if c.len() == 2 { u16::from(c[0]) << 8 | u16::from(c[1]) } else { u16::from(c[0]) };
            let codes = octets.len().div_ceil(2).max(1);
            let touches = octets.chunks(2).filter(|c| m.contains_key(&deux(c))).count();
            let mut s = String::new();
            if octets.len().is_multiple_of(2) && touches * 2 >= codes && (hexa || m.keys().any(|k| *k > 255)) {
                for c in octets.chunks(2) {
                    if let Some(t) = m.get(&deux(c)) {
                        s.push_str(t);
                    }
                }
            } else {
                for b in octets {
                    match m.get(&u16::from(*b)) {
                        Some(t) => s.push_str(t),
                        None => s.push(octet_en_char(*b)),
                    }
                }
            }
            s
        }
        _ => octets.iter().map(|b| octet_en_char(*b)).collect(),
    }
}

/// Lit une chaîne littérale `( … )` à partir de `i` (sur la parenthèse ouvrante). Renvoie (octets, position suivante).
fn chaine_litterale(c: &[u8], mut i: usize) -> (Vec<u8>, usize) {
    let mut prof = 0;
    let mut o = Vec::new();
    while i < c.len() {
        let b = c[i];
        match b {
            b'\\' => {
                i += 1;
                if i >= c.len() {
                    break;
                }
                match c[i] {
                    b'n' => o.push(b'\n'),
                    b'r' => o.push(b'\r'),
                    b't' => o.push(b'\t'),
                    b'b' | b'f' => {}
                    d @ b'0'..=b'7' => {
                        let mut v = u32::from(d - b'0');
                        let mut k = 0;
                        while k < 2 && i + 1 < c.len() && (b'0'..=b'7').contains(&c[i + 1]) {
                            v = v * 8 + u32::from(c[i + 1] - b'0');
                            i += 1;
                            k += 1;
                        }
                        o.push((v & 0xFF) as u8);
                    }
                    b'\n' => {}
                    autre => o.push(autre),
                }
            }
            b'(' => {
                if prof > 0 {
                    o.push(b);
                }
                prof += 1;
            }
            b')' => {
                prof -= 1;
                if prof == 0 {
                    return (o, i + 1);
                }
                o.push(b);
            }
            _ => o.push(b),
        }
        i += 1;
    }
    (o, c.len())
}

fn chaine_hex(c: &[u8], i: usize) -> (Vec<u8>, usize) {
    let fin = c[i..].iter().position(|b| *b == b'>').map(|p| p + i).unwrap_or(c.len());
    let h: Vec<u8> = c[i + 1..fin].iter().copied().filter(|b| b.is_ascii_hexdigit()).collect();
    let mut o = Vec::new();
    for p in h.chunks(2) {
        let s = std::str::from_utf8(p).unwrap_or("0");
        let s = if s.len() == 1 { format!("{s}0") } else { s.to_string() };
        o.push(u8::from_str_radix(&s, 16).unwrap_or(0));
    }
    (o, (fin + 1).min(c.len()))
}

/// Texte d'un flux de contenu.
fn texte_du_flux(c: &[u8], polices: &HashMap<String, HashMap<u16, String>>) -> String {
    let mut sortie = String::new();
    let mut police: Option<&HashMap<u16, String>> = None;
    let mut pile: Vec<String> = Vec::new(); // jetons numériques récents (pour Td/Tm)
    let mut tableau: Option<String> = None;
    let mut i = 0;
    let saut = |s: &mut String| {
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
    };
    let espace = |s: &mut String| {
        if !s.is_empty() && !s.ends_with('\n') && !s.ends_with(' ') {
            s.push(' ');
        }
    };
    while i < c.len() {
        let b = c[i];
        match b {
            b'(' | b'<' if b == b'(' || c.get(i + 1) != Some(&b'<') => {
                let (octets, suiv) = if b == b'(' { chaine_litterale(c, i) } else { chaine_hex(c, i) };
                let texte = decoder(&octets, b == b'<', police);
                match tableau.as_mut() {
                    Some(t) => t.push_str(&texte),
                    None => pile.push(format!("\u{1}{texte}")),
                }
                i = suiv;
            }
            b'<' => i += 2, // dictionnaire en ligne
            b'[' => {
                tableau = Some(String::new());
                i += 1;
            }
            b']' => {
                if let Some(t) = tableau.take() {
                    pile.push(format!("\u{1}{t}"));
                }
                i += 1;
            }
            b'%' => {
                while i < c.len() && c[i] != b'\n' && c[i] != b'\r' {
                    i += 1;
                }
            }
            b if b.is_ascii_whitespace() => i += 1,
            _ => {
                let debut = i;
                while i < c.len() && !c[i].is_ascii_whitespace() && !matches!(c[i], b'(' | b'<' | b'[' | b']' | b'/') {
                    i += 1;
                }
                if i == debut {
                    // « /Nom » : on lit le nom jusqu'au prochain séparateur.
                    i += 1;
                    let d = i;
                    while i < c.len() && !c[i].is_ascii_whitespace() && !matches!(c[i], b'(' | b'<' | b'[' | b']' | b'/') {
                        i += 1;
                    }
                    pile.push(format!("/{}", String::from_utf8_lossy(&c[d..i])));
                    continue;
                }
                let op = String::from_utf8_lossy(&c[debut..i]).into_owned();
                // Tableau numérique de kerning : « -250 » dans un TJ n'arrive pas ici (lu dans le tableau).
                match op.as_str() {
                    "Tf" => {
                        let nom = pile.iter().rev().find(|p| p.starts_with('/')).map(|p| p[1..].to_string());
                        police = nom.as_ref().and_then(|n| polices.get(n));
                        pile.clear();
                    }
                    "Tj" | "TJ" => {
                        if let Some(t) = pile.iter().rev().find(|p| p.starts_with('\u{1}')) {
                            sortie.push_str(&t[1..]);
                        }
                        pile.clear();
                    }
                    "'" | "\"" => {
                        saut(&mut sortie);
                        if let Some(t) = pile.iter().rev().find(|p| p.starts_with('\u{1}')) {
                            sortie.push_str(&t[1..]);
                        }
                        pile.clear();
                    }
                    "Td" | "TD" => {
                        let nombres: Vec<f64> = pile.iter().filter_map(|p| p.parse().ok()).collect();
                        if nombres.len() >= 2 && nombres[nombres.len() - 1].abs() > 0.5 {
                            saut(&mut sortie);
                        } else if nombres.len() >= 2 && nombres[nombres.len() - 2].abs() > 0.5 {
                            espace(&mut sortie);
                        }
                        pile.clear();
                    }
                    "T*" | "ET" => {
                        saut(&mut sortie);
                        pile.clear();
                    }
                    "Tm" => {
                        // Nouvelle matrice : on ne compare pas les positions, on sépare par un saut de ligne.
                        saut(&mut sortie);
                        pile.clear();
                    }
                    "BT" => {
                        pile.clear();
                    }
                    _ => {
                        // Opérande numérique : mémorisé ; opérateur inconnu : pile vidée.
                        if op.parse::<f64>().is_ok() {
                            pile.push(op);
                            if pile.len() > 12 {
                                pile.remove(0);
                            }
                        } else {
                            pile.clear();
                        }
                    }
                }
            }
        }
    }
    // Une table ToUnicode peut associer un glyphe à U+0000 ou à un autre caractère de contrôle, que PostgreSQL refuse (0x00) ou qui ne
    // s'affiche pas : retirés ici, les blancs restent.
    let sortie: String = sortie.chars().filter(|c| !c.is_control() || c.is_whitespace()).collect();
    let t: String = sortie.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    t.chars().take(MAX_CARACTERES_PAGE).collect()
}

/// Texte de chaque page du PDF (une chaîne vide pour une page sans texte lisible). Jamais d'erreur ni de panique.
pub fn texte_natif_des_pages(pdf: &[u8]) -> Vec<String> {
    let (objets, _) = lire_objets(pdf);
    let par_num: HashMap<usize, &Objet> = objets.iter().map(|(n, o)| (*n, o)).collect();
    let mut pages = Vec::new();
    for (_, o) in &objets {
        let d = &o.dico;
        let est_page = (trouver(d, b"/Type /Page", 0).is_some() || trouver(d, b"/Type/Page", 0).is_some())
            && trouver(d, b"/Type /Pages", 0).is_none()
            && trouver(d, b"/Type/Pages", 0).is_none();
        if !est_page {
            continue;
        }
        let polices = polices_de_page(o, &par_num);
        let mut t = String::new();
        for n in references_apres(d, b"/Contents") {
            if let Some(f) = par_num.get(&n).and_then(|x| x.flux.as_ref()) {
                if !t.is_empty() {
                    t.push('\n');
                }
                t.push_str(&texte_du_flux(f, &polices));
            }
        }
        pages.push(t);
        if pages.len() >= MAX_PAGES {
            break;
        }
    }
    pages
}

/// Texte natif d'ensemble (pages séparées par un saut de ligne).
pub fn texte_natif(pdf: &[u8]) -> String {
    texte_natif_des_pages(pdf).join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate::fixtures::zlib_stocke;

    fn pdf_a_la_main(contenu: &[u8], compresse: bool) -> Vec<u8> {
        let (dico, flux) = if compresse {
            ("<< /Filter /FlateDecode /Length 0 >>", zlib_stocke(contenu))
        } else {
            ("<< /Length 0 >>", contenu.to_vec())
        };
        let mut p = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".to_vec();
        p.extend_from_slice(b"4 0 obj\n");
        p.extend_from_slice(dico.as_bytes());
        p.extend_from_slice(b"\nstream\n");
        p.extend_from_slice(&flux);
        p.extend_from_slice(b"\nendstream\nendobj\n5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n");
        p
    }

    #[test]
    fn texte_simple_et_compresse() {
        let c = b"BT /F1 12 Tf 50 700 Td (Facture n\\260 FA-2026-0042) Tj 0 -14 Td (Total TTC : 1\\240234,56 EUR) Tj ET";
        for compresse in [false, true] {
            let t = texte_natif(&pdf_a_la_main(c, compresse));
            assert!(t.contains("Facture n° FA-2026-0042"), "{t}");
            assert!(t.contains("Total TTC"), "{t}");
            assert!(t.lines().count() >= 2, "{t}");
        }
    }

    #[test]
    fn tableau_tj_avec_crenage_et_accents() {
        let c = b"BT /F1 10 Tf [(\\311ch) 20 (\\351ance : 30/01/2027)] TJ ET";
        let t = texte_natif(&pdf_a_la_main(c, false));
        assert!(t.contains("Échéance : 30/01/2027"), "{t}");
    }

    #[test]
    fn caracteres_de_controle_de_la_table_tounicode_retires() {
        let cmap = b"1 beginbfchar\n<0001> <0000>\nendbfchar\n1 beginbfrange\n<0002> <0004> <0000>\nendbfrange\n1 beginbfchar\n<0041> <0041>\nendbfchar\n";
        let table = lire_to_unicode(cmap);
        assert_eq!(table.get(&1).map(String::as_str), Some("\0"), "la table porte bien un NUL");
        let polices = HashMap::from([("F1".to_string(), table)]);
        let t = texte_du_flux(b"BT /F1 12 Tf <0041000100410002000300040041> Tj ET", &polices);
        assert_eq!(t, "AAA");
    }

    #[test]
    fn pdf_sans_texte_ou_illisible_ne_panique_pas() {
        assert!(texte_natif(b"").is_empty());
        assert!(texte_natif(b"%PDF-1.4\nn'importe quoi").is_empty());
        let t = texte_natif(&pdf_a_la_main(b"q 1 0 0 1 0 0 cm Q", false));
        assert!(t.is_empty());
        // Flux compressé corrompu : ignoré.
        let mut p = pdf_a_la_main(b"BT (x) Tj ET", true);
        let n = p.len();
        for b in &mut p[n - 80..n - 60] {
            *b = 0xFF;
        }
        let _ = texte_natif(&p);
    }

    #[test]
    fn document_produit_par_la_brique_est_relu() {
        let pdf = crate::rendre_lignes(
            crate::Meta::default(),
            "pied",
            &["Facture FA-2026-0042".to_string(), "Total TTC : 120,00 EUR".to_string()],
        );
        let t = texte_natif(&pdf);
        assert!(t.contains("FA-2026-0042"), "{t}");
        assert!(t.contains("120,00"), "{t}");
    }
}
