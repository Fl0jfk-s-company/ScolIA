//! Socle 45 (CDI), lot BIB5 : import d'un export UNIMARC (ISO 2709), format d'échange des SIGB scolaires (CDI-248).
//! La lecture ne fait confiance à rien : chaque longueur et chaque adresse est vérifiée, une notice illisible est
//! écartée et dite. L'écriture passe par le même tronc que l'import CSV (aperçu, erreurs, doublons jamais forcés).

use std::collections::HashMap;

use base64::Engine as _;
use ent_auth::Action;
use ent_types::cdi_stock::*;
use sqlx::Row;
use uuid::Uuid;

use crate::cdi::NoticeSaisie;
use crate::cdi_stock::{FicheImport, LotImport, VusImport, LIGNES_IMPORT_MAX};
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const FIN_NOTICE: u8 = 0x1D;
const FIN_ZONE: u8 = 0x1E;
const SOUS_ZONE: u8 = 0x1F;

const OCTETS_MAX: usize = 5 * 1024 * 1024;
/// Longueur maximale d'une notice ISO 2709 (cinq chiffres).
const NOTICE_MAX: usize = 99_999;
const ZONES_MAX: usize = 1000;
const AUTEURS_MAX: usize = 30;
const EXEMPLAIRES_MAX: usize = 200;

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

/// Une notice telle que lue, avant tout contrôle métier.
#[derive(Debug, Default, PartialEq)]
struct NoticeLue {
    nature: &'static str,
    titre: String,
    sous_titre: Option<String>,
    isbn: Option<String>,
    issn: Option<String>,
    editeur: Option<String>,
    collection: Option<String>,
    annee: Option<i32>,
    langue: Option<String>,
    pages: Option<i32>,
    resume: Option<String>,
    cote: Option<String>,
    auteurs: Vec<(String, Option<String>, &'static str)>,
    /// Zones 995 : code-barres et cote de chaque exemplaire.
    exemplaires: Vec<(Option<String>, Option<String>)>,
}

/// Zone de données : étiquette et sous-zones (code, octets bruts).
struct Zone<'a> {
    etiquette: &'a [u8],
    sous_zones: Vec<(u8, &'a [u8])>,
}

fn nombre(o: &[u8]) -> Option<usize> {
    if o.is_empty() || !o.iter().all(u8::is_ascii_digit) {
        return None;
    }
    o.iter().try_fold(0_usize, |n, c| n.checked_mul(10)?.checked_add(usize::from(c - b'0')))
}

/// Découpe une notice (terminateur compris) en zones de données.
fn zones(n: &[u8]) -> Result<Vec<Zone<'_>>, &'static str> {
    if n.len() > NOTICE_MAX {
        return Err("notice trop longue");
    }
    if n.len() < 26 || n.last() != Some(&FIN_NOTICE) {
        return Err("notice tronquée");
    }
    let base = n.get(12..17).and_then(nombre).ok_or("guide illisible")?;
    if base < 25 || base >= n.len() || n.get(base - 1) != Some(&FIN_ZONE) {
        return Err("adresse des données incohérente");
    }
    let repertoire = n.get(24..base - 1).ok_or("répertoire illisible")?;
    if !repertoire.len().is_multiple_of(12) || repertoire.len() / 12 > ZONES_MAX {
        return Err("répertoire incohérent");
    }
    let donnees = n.get(base..n.len() - 1).ok_or("données absentes")?;
    let mut total = 0_usize;
    let mut v = Vec::new();
    for e in repertoire.as_chunks::<12>().0 {
        let longueur = nombre(&e[3..7]).ok_or("répertoire illisible")?;
        let debut = nombre(&e[7..12]).ok_or("répertoire illisible")?;
        let fin = debut.checked_add(longueur).ok_or("répertoire illisible")?;
        let zone = donnees.get(debut..fin).ok_or("une zone sort de la notice")?;
        // Des zones qui se recouvrent à l'infini gonfleraient la mémoire.
        total = total.saturating_add(longueur);
        if total > n.len() * 2 {
            return Err("répertoire incohérent");
        }
        let Some((&FIN_ZONE, corps)) = zone.split_last() else {
            return Err("zone sans terminateur");
        };
        let etiquette = &e[0..3];
        if etiquette.starts_with(b"00") {
            continue;
        }
        let sous_zones = corps
            .split(|&c| c == SOUS_ZONE)
            .skip(1)
            .filter_map(|s| s.split_first().map(|(&code, valeur)| (code, valeur)))
            .collect();
        v.push(Zone { etiquette, sous_zones });
    }
    Ok(v)
}

/// Lettre accentuée ISO 5426 : le signe précède la lettre.
fn composer(signe: u8, lettre: u8) -> Option<char> {
    let (lettres, accentuees) = match signe {
        0xC1 => ("aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        0xC2 => ("aeiouycnszAEIOUYCNSZ", "áéíóúýćńśźÁÉÍÓÚÝĆŃŚŹ"),
        0xC3 => ("aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        0xC4 => ("anoANO", "ãñõÃÑÕ"),
        0xC5 => ("aeiouAEIOU", "āēīōūĀĒĪŌŪ"),
        0xC6 => ("agAG", "ăğĂĞ"),
        0xC7 => ("zeZE", "żėŻĖ"),
        0xC8 | 0xC9 => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        0xCA => ("auAU", "åůÅŮ"),
        0xCD => ("ouOU", "őűŐŰ"),
        0xCF => ("cdenrstzCDENRSTZ", "čďěňřšťžČĎĚŇŘŠŤŽ"),
        0xD0 => ("cstCST", "çşţÇŞŢ"),
        _ => return None,
    };
    let rang = lettres.chars().position(|c| c == char::from(lettre))?;
    accentuees.chars().nth(rang)
}

fn iso5426(o: &[u8]) -> Option<String> {
    let mut s = String::with_capacity(o.len());
    let mut it = o.iter().copied();
    while let Some(c) = it.next() {
        s.push(match c {
            0x00..=0x7F => char::from(c),
            // Marques de début et de fin des caractères ignorés au tri.
            0x88 | 0x89 => continue,
            0xAB => '«',
            0xBB => '»',
            0xA9 => '‘',
            0xB9 => '’',
            0xE1 => 'Æ',
            0xF1 => 'æ',
            0xEA => 'Œ',
            0xFA => 'œ',
            0xE9 => 'Ø',
            0xF9 => 'ø',
            0xFB => 'ß',
            0xC0..=0xDF => composer(c, it.next()?)?,
            _ => return None,
        });
    }
    Some(s)
}

/// UTF-8, ou ISO 5426 si la notice le déclare ; jamais de caractères remplacés en silence.
fn decoder(o: &[u8], declare_iso: bool) -> Result<String, &'static str> {
    let brut = match std::str::from_utf8(o) {
        Ok(s) => s.to_string(),
        Err(_) if declare_iso => iso5426(o).ok_or("caractères ISO 5426 non reconnus : exportez en UTF-8")?,
        Err(_) => return Err("encodage non reconnu : exportez en UTF-8"),
    };
    let propre: String = brut
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    Ok(propre.split(' ').filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" "))
}

fn annee_de(s: &str) -> Option<i32> {
    s.split(|c: char| !c.is_ascii_digit()).filter(|m| m.len() == 4).filter_map(|m| m.parse().ok()).find(|a| (1400..=2200).contains(a))
}

/// « 1 vol. (245 p.) » → 245.
fn pages_de(s: &str) -> Option<i32> {
    let mut reste = s;
    while let Some(debut) = reste.find(|c: char| c.is_ascii_digit()) {
        let apres = &reste[debut..];
        let fin = apres.find(|c: char| !c.is_ascii_digit()).unwrap_or(apres.len());
        if apres[fin..].trim_start().starts_with('p') {
            return apres[..fin].parse().ok().filter(|p| (1..=100_000).contains(p));
        }
        reste = &apres[fin..];
    }
    None
}

fn langue_de(s: &str) -> Option<String> {
    let s = s.to_ascii_lowercase();
    Some(match s.as_str() {
        "fre" | "fra" => "fr".into(),
        "eng" => "en".into(),
        "ger" | "deu" => "de".into(),
        "spa" => "es".into(),
        "ita" => "it".into(),
        "por" => "pt".into(),
        "lat" => "la".into(),
        x if (2..=3).contains(&x.len()) && x.chars().all(|c| c.is_ascii_lowercase()) => s.clone(),
        _ => return None,
    })
}

fn role_de(code: &str) -> &'static str {
    match code {
        "440" => "illustrateur",
        "730" => "traducteur",
        "690" => "scenariste",
        "080" => "preface",
        "340" => "directeur",
        "590" => "interprete",
        _ => "auteur",
    }
}

fn nature_de(type_document: u8, niveau: u8) -> &'static str {
    match (type_document, niveau) {
        (_, b's') => "periodique",
        (_, b'a') => "article",
        (b'g', _) => "dvd",
        (b'i', _) => "livre_audio",
        (b'j', _) => "cd",
        (b'l', _) => "ressource_numerique",
        (b'm', _) => "kit",
        (b'r', _) => "jeu",
        _ => "livre",
    }
}

/// Ponctuation de catalogage MARC21 en fin de sous-zone (« Titre / », « Nom, Prénom, »).
fn epurer(s: &str) -> String {
    s.trim_end_matches([' ', '/', ':', ';', ',', '=']).trim().to_string()
}

/// Notice MARC21 (zone 245). UTF-8 ; le MARC-8 n'est admis que s'il se limite à l'ASCII.
fn lire_marc21(n: &[u8], z: &[Zone<'_>]) -> Result<NoticeLue, &'static str> {
    if n.get(9) != Some(&b'a') && !n.is_ascii() {
        return Err("encodage MARC-8 non pris en charge : exportez en UTF-8");
    }
    let premiere = |zone: &Zone<'_>, code: u8| -> Result<Option<String>, &'static str> {
        match zone.sous_zones.iter().find(|(c, _)| *c == code) {
            None => Ok(None),
            Some((_, v)) => Ok(Some(epurer(&decoder(v, false)?)).filter(|s| !s.is_empty())),
        }
    };
    let champ = |etiquette: &[u8], code: u8| -> Result<Option<String>, &'static str> {
        for zone in z.iter().filter(|z| z.etiquette == etiquette) {
            if let Some(v) = premiere(zone, code)? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    };
    let titre = champ(b"245", b'a')?.ok_or("titre absent (zone 245)")?;
    let mut auteurs = Vec::new();
    for etiquette in [b"100", b"110", b"700", b"710"] {
        for zone in z.iter().filter(|z| z.etiquette == etiquette) {
            if auteurs.len() >= AUTEURS_MAX {
                break;
            }
            let Some(entier) = premiere(zone, b'a')? else { continue };
            // « Nom, Prénom » pour une personne ; une collectivité (x10) garde son nom entier.
            let (nom, prenom) = match entier.split_once(',') {
                Some((n, p)) if etiquette.ends_with(b"00") => (epurer(n), Some(epurer(p)).filter(|p| !p.is_empty())),
                _ => (entier, None),
            };
            let role = match premiere(zone, b'4')?.as_deref() {
                Some("ill") => "illustrateur",
                Some("trl") => "traducteur",
                _ => "auteur",
            };
            auteurs.push((nom, prenom, role));
        }
    }
    let mut exemplaires = Vec::new();
    for zone in z.iter().filter(|z| z.etiquette == b"852") {
        if exemplaires.len() >= EXEMPLAIRES_MAX {
            return Err("plus de 200 exemplaires pour une notice");
        }
        exemplaires.push((premiere(zone, b'p')?, premiere(zone, b'h')?));
    }
    let premier_mot = |v: Option<String>| v.and_then(|v| v.split_whitespace().next().map(str::to_string));
    Ok(NoticeLue {
        nature: nature_de(n[6], n[7]),
        titre,
        sous_titre: champ(b"245", b'b')?,
        isbn: premier_mot(champ(b"020", b'a')?),
        issn: premier_mot(champ(b"022", b'a')?),
        editeur: champ(b"264", b'b')?.or(champ(b"260", b'b')?),
        collection: champ(b"490", b'a')?,
        annee: champ(b"264", b'c')?.or(champ(b"260", b'c')?).as_deref().and_then(annee_de),
        langue: champ(b"041", b'a')?.as_deref().and_then(langue_de),
        pages: champ(b"300", b'a')?.as_deref().and_then(pages_de),
        resume: champ(b"520", b'a')?.map(|r| r.chars().take(4000).collect()),
        cote: champ(b"082", b'a')?,
        auteurs,
        exemplaires,
    })
}

fn lire_notice(n: &[u8]) -> Result<NoticeLue, &'static str> {
    let z = zones(n)?;
    let a = |e: &[u8]| z.iter().any(|z| z.etiquette == e);
    if !a(b"200") && a(b"245") {
        return lire_marc21(n, &z);
    }
    // Zone 100 $a, positions 26-27 : jeu de caractères (01 ISO 646, 03 ISO 5426, 50 UTF-8).
    let declare_iso = z
        .iter()
        .filter(|z| z.etiquette == b"100")
        .flat_map(|z| z.sous_zones.iter())
        .find(|(c, _)| *c == b'a')
        .and_then(|(_, v)| v.get(26..28))
        .is_some_and(|j| j == b"01" || j == b"03");
    let premiere = |zone: &Zone<'_>, code: u8| -> Result<Option<String>, &'static str> {
        match zone.sous_zones.iter().find(|(c, _)| *c == code) {
            None => Ok(None),
            Some((_, v)) => Ok(Some(decoder(v, declare_iso)?).filter(|s| !s.is_empty())),
        }
    };
    let champ = |etiquette: &[u8], code: u8| -> Result<Option<String>, &'static str> {
        for zone in z.iter().filter(|z| z.etiquette == etiquette) {
            if let Some(v) = premiere(zone, code)? {
                return Ok(Some(v));
            }
        }
        Ok(None)
    };
    let mut titre = champ(b"200", b'a')?.ok_or("titre absent (zone 200)")?;
    // Le numéro et le titre du tome distinguent les volumes d'une même série : sans eux, ils passeraient pour des doublons.
    if let Some(h) = champ(b"200", b'h')? {
        titre = format!("{titre}, {h}");
    }
    if let Some(i) = champ(b"200", b'i')? {
        titre = format!("{titre} : {i}");
    }
    let mut auteurs = Vec::new();
    for etiquette in [b"700", b"701", b"710", b"711", b"702", b"712"] {
        for zone in z.iter().filter(|z| z.etiquette == etiquette) {
            if auteurs.len() >= AUTEURS_MAX {
                break;
            }
            let Some(nom) = premiere(zone, b'a')? else { continue };
            // Une collectivité (71X) n'a pas de prénom : son $b est une subdivision.
            let prenom = if etiquette.starts_with(b"70") { premiere(zone, b'b')? } else { None };
            let role = role_de(premiere(zone, b'4')?.as_deref().unwrap_or(""));
            auteurs.push((nom, prenom, role));
        }
    }
    let mut exemplaires = Vec::new();
    for zone in z.iter().filter(|z| z.etiquette == b"995") {
        if exemplaires.len() >= EXEMPLAIRES_MAX {
            return Err("plus de 200 exemplaires pour une notice");
        }
        exemplaires.push((premiere(zone, b'f')?, premiere(zone, b'k')?));
    }
    Ok(NoticeLue {
        nature: nature_de(n[6], n[7]),
        titre,
        sous_titre: champ(b"200", b'e')?,
        isbn: champ(b"010", b'a')?,
        issn: champ(b"011", b'a')?,
        editeur: champ(b"214", b'c')?.or(champ(b"210", b'c')?),
        collection: champ(b"225", b'a')?,
        annee: champ(b"214", b'd')?.or(champ(b"210", b'd')?).as_deref().and_then(annee_de),
        langue: champ(b"101", b'a')?.as_deref().and_then(langue_de),
        pages: champ(b"215", b'a')?.as_deref().and_then(pages_de),
        resume: champ(b"330", b'a')?.map(|r| r.chars().take(4000).collect()),
        cote: champ(b"676", b'a')?,
        auteurs,
        exemplaires,
    })
}

/// Découpe le fichier en notices ; chacune est lue ou écartée avec sa raison.
fn lire_unimarc(octets: &[u8]) -> Result<Vec<Result<NoticeLue, &'static str>>, &'static str> {
    let octets = octets.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(octets);
    if !octets.contains(&FIN_NOTICE) {
        return Err("ce fichier n'est pas un export UNIMARC au format ISO 2709");
    }
    let mut v = Vec::new();
    for morceau in octets.split_inclusive(|&c| c == FIN_NOTICE) {
        // Certains outils ajoutent un saut de ligne ou une marque de fin de fichier entre les notices.
        let debut = morceau.iter().position(|c| !matches!(c, b'\r' | b'\n' | b' ' | 0x00 | 0x1A));
        let Some(debut) = debut else { continue };
        if v.len() >= LIGNES_IMPORT_MAX {
            return Err("plus de 2000 notices : découpez le fichier");
        }
        v.push(lire_notice(&morceau[debut..]));
    }
    if v.is_empty() {
        return Err("le fichier ne contient aucune notice");
    }
    Ok(v)
}

fn fiche(n: NoticeLue) -> FicheImport {
    let lots = n
        .exemplaires
        .into_iter()
        .map(|(code_barres, cote)| LotImport { nombre: 1, code_barres, cote })
        .collect();
    FicheImport {
        saisie: NoticeSaisie {
            nature: n.nature.into(),
            titre: n.titre,
            sous_titre: n.sous_titre,
            serie_id: None,
            rang_serie: None,
            editeur: n.editeur,
            collection: n.collection,
            annee: n.annee,
            isbn: n.isbn,
            issn: n.issn,
            langue: n.langue,
            pages: n.pages,
            niveau: None,
            genre_code: None,
            resume: n.resume,
            cote: n.cote,
            adaptation: None,
            avertissement: None,
            lien_ressource: None,
            origine: Some("import_sigb".into()),
            date_parution: None,
            auteurs: vec![],
            sujets: vec![],
            confirmer_doublon: false,
            version: None,
        },
        auteurs: n.auteurs,
        lots,
    }
}

/// Une notice ISO 2709 en UTF-8. Les valeurs vides sont omises ; les caractères de contrôle ne passent jamais.
fn ecrire_notice(type_document: u8, niveau: u8, zones: &[(&str, Vec<(u8, String)>)]) -> Vec<u8> {
    let mut repertoire = String::new();
    let mut donnees: Vec<u8> = Vec::new();
    for (etiquette, sous) in zones {
        let mut zone = b"  ".to_vec();
        for (code, valeur) in sous {
            let propre: String = valeur
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .take(2000)
                .collect();
            if propre.trim().is_empty() {
                continue;
            }
            zone.push(SOUS_ZONE);
            zone.push(*code);
            zone.extend_from_slice(propre.trim().as_bytes());
        }
        if zone.len() == 2 {
            continue;
        }
        zone.push(FIN_ZONE);
        // Au-delà, la notice ne tient plus dans ses cinq chiffres : on garde ce qui précède.
        if zone.len() > 9999 || 24 + repertoire.len() + donnees.len() + zone.len() + 14 > NOTICE_MAX
        {
            continue;
        }
        repertoire.push_str(&format!("{etiquette}{:04}{:05}", zone.len(), donnees.len()));
        donnees.extend_from_slice(&zone);
    }
    let base = 24 + repertoire.len() + 1;
    let total = base + donnees.len() + 1;
    let mut n = format!(
        "{total:05}n{}{}  22{base:05}   450 ",
        char::from(type_document),
        char::from(niveau)
    )
    .into_bytes();
    n.extend_from_slice(repertoire.as_bytes());
    n.push(FIN_ZONE);
    n.extend_from_slice(&donnees);
    n.push(FIN_NOTICE);
    n
}

fn guide_de(nature: &str) -> (u8, u8) {
    match nature {
        "periodique" => (b'a', b's'),
        "article" => (b'a', b'a'),
        "dvd" => (b'g', b'm'),
        "livre_audio" => (b'i', b'm'),
        "cd" => (b'j', b'm'),
        "ressource_numerique" => (b'l', b'm'),
        "kit" => (b'm', b'm'),
        "jeu" => (b'r', b'm'),
        _ => (b'a', b'm'),
    }
}

fn code_de_role(role: &str) -> &'static str {
    match role {
        "illustrateur" | "dessinateur" => "440",
        "traducteur" => "730",
        "scenariste" => "690",
        "preface" => "080",
        "directeur" => "340",
        "interprete" => "590",
        _ => "070",
    }
}

impl PgEnt {
    /// CDI-130 : le catalogue actif et ses exemplaires en inventaire, sans aucun prêt ni lecteur. Fichier en base64.
    pub async fn cdi_exporter_unimarc_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<String, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let notices = sqlx::query(
            "SELECT id, nature_code, titre, sous_titre, isbn13, issn, langue, editeur, annee, pages, collection, resume, cote
               FROM ent_cdi_notice WHERE etablissement_id = $1 AND etat = 'active' ORDER BY titre_normalise, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut auteurs: HashMap<Uuid, Vec<(String, Option<String>, String)>> = HashMap::new();
        for r in sqlx::query(
            "SELECT a.notice_id, au.nom, au.prenom, a.role_code FROM ent_cdi_notice_auteur a
               JOIN ent_cdi_autorite au ON au.etablissement_id = a.etablissement_id AND au.id = a.autorite_id
              WHERE a.etablissement_id = $1 ORDER BY a.ordre, au.nom",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            auteurs.entry(r.get(0)).or_default().push((r.get(1), r.get(2), r.get(3)));
        }
        let mut exemplaires: HashMap<Uuid, Vec<(String, Option<String>)>> = HashMap::new();
        for r in sqlx::query(
            "SELECT notice_id, code_barres, cote FROM ent_exemplaire
              WHERE etablissement_id = $1 AND notice_id IS NOT NULL AND statut <> 'retire' ORDER BY code_barres",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            exemplaires.entry(r.get(0)).or_default().push((r.get(1), r.get(2)));
        }
        tx.commit().await.map_err(db)?;
        let mut fichier = Vec::new();
        for n in &notices {
            let id: Uuid = n.get("id");
            let t = |c: &str| n.get::<Option<String>, _>(c).unwrap_or_default();
            let nombre = |c: &str| {
                n.get::<Option<i32>, _>(c)
                    .map(|x| x.to_string())
                    .unwrap_or_default()
            };
            let pages = nombre("pages");
            let mut z: Vec<(&str, Vec<(u8, String)>)> = vec![
                ("010", vec![(b'a', t("isbn13"))]),
                ("011", vec![(b'a', t("issn"))]),
                (
                    "100",
                    vec![(
                        b'a',
                        format!(
                            "{}d{:4}    m  y0frey50      ba",
                            domain_eleve::horloge::jour_paris().format("%Y%m%d"),
                            nombre("annee")
                        ),
                    )],
                ),
                ("101", vec![(b'a', t("langue"))]),
                ("200", vec![(b'a', t("titre")), (b'e', t("sous_titre"))]),
                ("214", vec![(b'c', t("editeur")), (b'd', nombre("annee"))]),
                (
                    "215",
                    vec![(
                        b'a',
                        if pages.is_empty() {
                            pages
                        } else {
                            format!("{pages} p.")
                        },
                    )],
                ),
                ("225", vec![(b'a', t("collection"))]),
                ("330", vec![(b'a', t("resume"))]),
                ("676", vec![(b'a', t("cote"))]),
            ];
            for (i, (nom, prenom, role_auteur)) in auteurs
                .get(&id)
                .into_iter()
                .flatten()
                .take(AUTEURS_MAX)
                .enumerate()
            {
                let etiquette = if i == 0 { "700" } else { "701" };
                z.push((
                    etiquette,
                    vec![
                        (b'a', nom.clone()),
                        (b'b', prenom.clone().unwrap_or_default()),
                        (b'4', code_de_role(role_auteur).into()),
                    ],
                ));
            }
            for (code, cote) in exemplaires
                .get(&id)
                .into_iter()
                .flatten()
                .take(EXEMPLAIRES_MAX)
            {
                z.push((
                    "995",
                    vec![
                        (b'f', code.clone()),
                        (b'k', cote.clone().unwrap_or_default()),
                    ],
                ));
            }
            let (type_document, niveau) = guide_de(&n.get::<String, _>("nature_code"));
            fichier.extend(ecrire_notice(type_document, niveau, &z));
        }
        Ok(base64::engine::general_purpose::STANDARD.encode(fichier))
    }

    /// Import d'un export UNIMARC : notices et exemplaires (zones 995), jamais de prêts ni de lecteurs (R-CDI18).
    pub async fn cdi_importer_unimarc_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        i: ImportUnimarcCdi,
    ) -> Result<ResultatImportCdi, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires).await?;
        let octets = base64::engine::general_purpose::STANDARD
            .decode(i.fichier_base64.as_bytes())
            .map_err(|_| conflit("fichier illisible"))?;
        if octets.len() > OCTETS_MAX {
            return Err(conflit("fichier de plus de 5 Mo : découpez-le"));
        }
        let notices = lire_unimarc(&octets).map_err(conflit)?;
        let mut r = ResultatImportCdi { notices: 0, exemplaires: 0, erreurs: Vec::new(), lot_id: None };
        let mut vus = VusImport::default();
        if !i.apercu {
            vus.lot = Some(self.cdi_lot_ouvrir(etab, acteur, "marc").await?);
        }
        for (n, lue) in notices.into_iter().enumerate() {
            let ou = format!("notice {}", n + 1);
            match lue {
                Ok(l) => {
                    self.cdi_importer_fiche(etab, acteur, role, i.localisation_id, i.apercu, &ou, fiche(l), &mut vus, &mut r)
                        .await?
                }
                Err(m) => r.erreurs.push(format!("{ou} : {m}")),
            }
        }
        r.lot_id = vus.lot;
        Ok(r)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Construit une notice ISO 2709 : (étiquette, [(code, valeur)]).
    pub(crate) fn notice(zones: &[(&str, &[(u8, &[u8])])]) -> Vec<u8> {
        let mut repertoire = String::new();
        let mut donnees = Vec::new();
        for (etiquette, sous) in zones {
            let debut = donnees.len();
            donnees.extend_from_slice(b"  ");
            for (code, valeur) in sous.iter() {
                donnees.push(SOUS_ZONE);
                donnees.push(*code);
                donnees.extend_from_slice(valeur);
            }
            donnees.push(FIN_ZONE);
            repertoire.push_str(&format!("{etiquette}{:04}{debut:05}", donnees.len() - debut));
        }
        let base = 24 + repertoire.len() + 1;
        let total = base + donnees.len() + 1;
        let mut n = format!("{total:05}nam  22{base:05}   450 ").into_bytes();
        n.extend_from_slice(repertoire.as_bytes());
        n.push(FIN_ZONE);
        n.extend_from_slice(&donnees);
        n.push(FIN_NOTICE);
        n
    }

    fn exemple() -> Vec<u8> {
        notice(&[
            ("010", &[(b'a', b"978-2-07-061275-8")]),
            ("101", &[(b'a', b"fre")]),
            ("200", &[(b'a', "\u{98}Le \u{9c}Petit Prince".as_bytes()), (b'e', b"conte")]),
            ("210", &[(b'c', b"Gallimard"), (b'd', b"DL 2007")]),
            ("215", &[(b'a', b"1 vol. (97 p.)")]),
            ("700", &[(b'a', b"Saint-Exup\xc3\xa9ry"), (b'b', b"Antoine de"), (b'4', b"070")]),
            ("995", &[(b'f', b"0001234"), (b'k', b"R SAI")]),
        ])
    }

    #[test]
    fn l_export_se_relit_tel_quel() {
        let n = ecrire_notice(
            b'g',
            b'm',
            &[
                (
                    "100",
                    vec![(b'a', "20261230d2007    m  y0frey50      ba".into())],
                ),
                (
                    "200",
                    vec![(b'a', "Élève\u{1f}x".into()), (b'e', String::new())],
                ),
                (
                    "700",
                    vec![
                        (b'a', "Saint-Exupéry".into()),
                        (b'b', "Antoine de".into()),
                        (b'4', "440".into()),
                    ],
                ),
                (
                    "995",
                    vec![(b'f', "0001234".into()), (b'k', "R SAI".into())],
                ),
            ],
        );
        let lue = lire_unimarc(&n).unwrap().remove(0).unwrap();
        assert_eq!((lue.titre.as_str(), lue.nature), ("Élève x", "dvd"));
        assert_eq!(
            lue.auteurs,
            [(
                "Saint-Exupéry".to_string(),
                Some("Antoine de".to_string()),
                "illustrateur"
            )]
        );
        assert_eq!(
            lue.exemplaires,
            [(Some("0001234".to_string()), Some("R SAI".to_string()))]
        );
    }

    #[test]
    fn une_notice_complete_est_lue() {
        let mut fichier = exemple();
        fichier.extend_from_slice(b"\r\n");
        fichier.extend(exemple());
        let l = lire_unimarc(&fichier).unwrap();
        assert_eq!(l.len(), 2);
        let n = l[0].as_ref().unwrap();
        assert_eq!((n.titre.as_str(), n.nature, n.annee, n.pages), ("Le Petit Prince", "livre", Some(2007), Some(97)));
        assert_eq!(n.langue.as_deref(), Some("fr"));
        assert_eq!(n.auteurs, [("Saint-Exupéry".to_string(), Some("Antoine de".to_string()), "auteur")]);
        assert_eq!(n.exemplaires, [(Some("0001234".to_string()), Some("R SAI".to_string()))]);
    }

    #[test]
    fn une_notice_marc21_est_lue() {
        let n = notice(&[
            ("020", &[(b'a', b"9782070360024 (br)")]),
            ("100", &[(b'a', b"Camus, Albert,")]),
            ("245", &[(b'a', b"L'etranger /"), (b'b', b"roman")]),
            ("260", &[(b'b', b"Gallimard,"), (b'c', b"1972.")]),
            ("852", &[(b'p', b"CDI-9"), (b'h', b"R CAM")]),
        ]);
        let l = lire_notice(&n).expect("lue");
        assert_eq!((l.titre.as_str(), l.sous_titre.as_deref()), ("L'etranger", Some("roman")));
        assert_eq!(l.isbn.as_deref(), Some("9782070360024"));
        assert_eq!(l.auteurs, vec![("Camus".to_string(), Some("Albert".to_string()), "auteur")]);
        assert_eq!((l.editeur.as_deref(), l.annee), (Some("Gallimard"), Some(1972)));
        assert_eq!(l.exemplaires, vec![(Some("CDI-9".to_string()), Some("R CAM".to_string()))]);
    }

    #[test]
    fn l_iso_5426_declare_est_converti_et_un_encodage_inconnu_refuse() {
        let jeu = b"20260101d2026    m  y0frey03      ba";
        let n = notice(&[("100", &[(b'a', jeu)]), ("200", &[(b'a', b"\xc2El\xc1eve et le gar\xd0con")])]);
        assert_eq!(lire_notice(&n).unwrap().titre, "Élève et le garçon");
        let sans = notice(&[("200", &[(b'a', b"\xc2El")])]);
        assert!(lire_notice(&sans).is_err());
    }

    #[test]
    fn les_fichiers_hostiles_sont_refuses_sans_panique() {
        assert!(lire_unimarc(b"").is_err());
        assert!(lire_unimarc(b"titre;auteur").is_err());
        assert!(lire_unimarc(&[FIN_NOTICE; 10]).unwrap().iter().all(Result::is_err));
        assert!(lire_unimarc(&vec![FIN_NOTICE; LIGNES_IMPORT_MAX + 1]).is_err());
        // Adresse des données hors de la notice, zone hors de la notice, chiffres démesurés.
        let mut n = exemple();
        n[12..17].copy_from_slice(b"99999");
        assert!(lire_notice(&n).is_err());
        let mut n = exemple();
        n[31..36].copy_from_slice(b"99999");
        assert!(lire_notice(&n).is_err());
        // Des zones qui se recouvrent : refusées avant de gonfler la mémoire.
        let mut bombe = b"00000nam  2200000   450 ".to_vec();
        for _ in 0..50 {
            bombe.extend_from_slice(b"300010100000");
        }
        bombe.push(FIN_ZONE);
        let base = format!("{:05}", bombe.len());
        bombe[12..17].copy_from_slice(base.as_bytes());
        bombe.extend_from_slice(&[b'x'; 100]);
        bombe.extend_from_slice(&[FIN_ZONE, FIN_NOTICE]);
        assert!(lire_notice(&bombe).is_err());
        // Troncatures et octets altérés au hasard (suite reproductible).
        let bon = exemple();
        for coupe in 0..bon.len() {
            let _ = lire_unimarc(&[&bon[..coupe], &[FIN_NOTICE]].concat());
        }
        let mut graine: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..5000 {
            let mut m = bon.clone();
            for _ in 0..4 {
                graine ^= graine << 13;
                graine ^= graine >> 7;
                graine ^= graine << 17;
                let place = (graine as usize) % m.len();
                m[place] = (graine >> 32) as u8;
            }
            let _ = lire_unimarc(&m);
        }
    }
}
