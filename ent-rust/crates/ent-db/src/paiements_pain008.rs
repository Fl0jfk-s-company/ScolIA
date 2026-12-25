//! Paiements, lot P3b : fichier de prélèvements **pain.008.001.08** (CORE) et calendrier des jours ouvrés TARGET
//! (`25_PAIEMENTS.md` §7.4). Module **pur** : aucune base, aucune horloge, aucun secret.
//!
//! * `generer_pain008` : adresses structurées du créancier, `RCUR` par défaut, `FRST` si demandé, **un bloc par date et par
//!   séquence**, avenants (`AmdmntInd`, `OrgnlDbtrAcct` ou `SMNDA` si la banque change), caractères SEPA seulement.
//! * `valider_pain008` : contrôle **obligatoire avant remise**. Pas de bibliothèque XSD en Rust : ce contrôleur reprend de
//!   `pain.008.001.08.xsd` (ISO 20022, version 2013) l'ordre des éléments, les cardinalités, les longueurs, les motifs et les
//!   totaux (`NbOfTxs`, `CtrlSum`) pour ce que le fichier du produit peut contenir. Les tests le confrontent au **schéma
//!   officiel** (`fixtures/sepa/pain.008.001.08.xsd`, provenance dans `PROVENANCE.md`) avec `xmllint`, dans les deux sens
//!   (fichiers valides acceptés, fichiers altérés refusés par les deux). Dès que la banque de l'OGEC donne son XSD (Q-P2),
//!   il se pose à côté du schéma ISO et les tests le prennent aussi.
//! * Jours ouvrés : calendrier TARGET (samedi, dimanche, 1er janvier, vendredi saint, lundi de Pâques, 1er mai, 25 et
//!   26 décembre). La date d'exécution d'un prélèvement est toujours un jour ouvré.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Weekday};

/// Espace de noms du schéma.
pub const NAMESPACE_PAIN008: &str = "urn:iso:std:iso:20022:tech:xsd:pain.008.001.08";
/// Version consignée avec chaque fichier remis.
pub const VERSION_PAIN008: &str = "pain.008.001.08";

// ── Jours ouvrés (TARGET) ───────────────────────────────────────────────────────────────────────────────────────

/// Dimanche de Pâques (algorithme grégorien anonyme).
pub fn paques(annee: i32) -> NaiveDate {
    let a = annee % 19;
    let b = annee / 100;
    let c = annee % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let mois = (h + l - 7 * m + 114) / 31;
    let jour = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(annee, mois as u32, jour as u32).unwrap_or(NaiveDate::MIN)
}

/// Le jour est-il ouvré pour le système de paiement (TARGET) ?
pub fn est_jour_ouvre(jour: NaiveDate) -> bool {
    if matches!(jour.weekday(), Weekday::Sat | Weekday::Sun) {
        return false;
    }
    let (m, j) = (jour.month(), jour.day());
    if (m, j) == (1, 1) || (m, j) == (5, 1) || (m, j) == (12, 25) || (m, j) == (12, 26) {
        return false;
    }
    let p = paques(jour.year());
    jour != p - Duration::days(2) && jour != p + Duration::days(1)
}

/// Ce jour s'il est ouvré, sinon le premier jour ouvré qui suit.
pub fn jour_ouvre_suivant_ou_egal(mut jour: NaiveDate) -> NaiveDate {
    while !est_jour_ouvre(jour) {
        jour += Duration::days(1);
    }
    jour
}

/// `jour` + `n` jours ouvrés (`n` ≥ 0 ; part du jour ouvré qui suit ou égal à `jour`).
pub fn ajouter_jours_ouvres(jour: NaiveDate, n: u32) -> NaiveDate {
    let mut j = jour;
    let mut reste = n;
    while reste > 0 {
        j += Duration::days(1);
        if est_jour_ouvre(j) {
            reste -= 1;
        }
    }
    j
}

// ── Données du fichier ──────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SequenceFichier {
    Frst,
    Rcur,
}

impl SequenceFichier {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Frst => "FRST",
            Self::Rcur => "RCUR",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AdresseFichier {
    pub rue: String,
    pub numero: Option<String>,
    pub code_postal: String,
    pub ville: String,
    /// Code pays ISO à deux lettres.
    pub pays: String,
}

#[derive(Clone, Debug)]
pub struct CreancierFichier {
    pub nom: String,
    pub ics: String,
    pub iban: String,
    pub bic: Option<String>,
    pub adresse: AdresseFichier,
}

/// Avenant du mandat à transmettre avec ce prélèvement (`AmdmntInd = true`).
#[derive(Clone, Debug)]
pub struct AvenantFichier {
    /// IBAN de la version précédente du mandat.
    pub ancien_iban: String,
    /// La banque du débiteur change : `SMNDA` et séquence `FRST`.
    pub banque_changee: bool,
}

#[derive(Clone, Debug)]
pub struct LigneFichier {
    pub end_to_end_id: String,
    pub montant_centimes: i64,
    pub date_execution: NaiveDate,
    pub sequence: SequenceFichier,
    pub rum: String,
    pub date_signature: NaiveDate,
    pub debiteur_nom: String,
    pub debiteur_iban: String,
    pub debiteur_bic: Option<String>,
    pub avenant: Option<AvenantFichier>,
    /// Libellé vu par le débiteur sur son relevé (140 caractères au plus).
    pub libelle: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErreurFichier {
    Vide,
    MsgId,
    Donnee(String),
}

impl std::fmt::Display for ErreurFichier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Vide => write!(f, "aucune ligne à écrire"),
            Self::MsgId => write!(f, "identifiant de message invalide (35 caractères au plus)"),
            Self::Donnee(m) => write!(f, "{m}"),
        }
    }
}

// ── Jeu de caractères SEPA ──────────────────────────────────────────────────────────────────────────────────────

fn translitterer(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => "a",
        'À' | 'Â' | 'Ä' | 'Á' | 'Ã' | 'Å' => "A",
        'ç' => "c",
        'Ç' => "C",
        'é' | 'è' | 'ê' | 'ë' => "e",
        'É' | 'È' | 'Ê' | 'Ë' => "E",
        'î' | 'ï' | 'í' | 'ì' => "i",
        'Î' | 'Ï' | 'Í' | 'Ì' => "I",
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
        'Ô' | 'Ö' | 'Ó' | 'Ò' | 'Õ' => "O",
        'ù' | 'û' | 'ü' | 'ú' => "u",
        'Ù' | 'Û' | 'Ü' | 'Ú' => "U",
        'ÿ' | 'ý' => "y",
        'ñ' => "n",
        'Ñ' => "N",
        'œ' => "oe",
        'Œ' => "OE",
        'æ' => "ae",
        'Æ' => "AE",
        'ß' => "ss",
        '’' | '‘' => "'",
        '–' | '—' => "-",
        _ => return None,
    })
}

fn caractere_sepa(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '/' | '-' | '?' | ':' | '(' | ')' | '.' | ',' | '\'' | '+' | ' '
        )
}

/// Texte réduit au jeu de caractères SEPA, sans espace en bout, tronqué à `max` caractères. Ne renvoie jamais un texte vide
/// si l'entrée en avait un : repli sur `defaut`.
pub fn nettoyer_sepa(s: &str, max: usize, defaut: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if caractere_sepa(c) {
            out.push(c);
        } else if let Some(t) = translitterer(c) {
            out.push_str(t);
        } else if c.is_whitespace() || c == '_' || c == '&' {
            out.push(' ');
        }
    }
    let mut compact = String::new();
    let mut espace = false;
    for c in out.chars() {
        if c == ' ' {
            if !espace {
                compact.push(' ');
            }
            espace = true;
        } else {
            compact.push(c);
            espace = false;
        }
    }
    let t: String = compact.trim().chars().take(max).collect();
    let t = t.trim().to_string();
    if t.is_empty() {
        defaut.to_string()
    } else {
        t
    }
}

fn echapper(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn montant_xml(centimes: i64) -> String {
    format!("{}.{:02}", centimes / 100, centimes % 100)
}

fn iban_net(iban: &str) -> String {
    iban.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase()
}

fn bic_net(bic: &Option<String>) -> Option<String> {
    bic.as_deref()
        .map(|b| {
            b.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
                .to_ascii_uppercase()
        })
        .filter(|b| !b.is_empty())
}

fn banque_de(iban: &str) -> String {
    iban_net(iban).chars().skip(4).take(5).collect()
}

/// Même identifiant de banque ? (approximation de la comparaison de banque, suffisante pour poser `SMNDA`.)
pub fn banque_differente(ancien_iban: &str, nouvel_iban: &str) -> bool {
    banque_de(ancien_iban) != banque_de(nouvel_iban)
}

fn compte_xml(balise: &str, iban: &str) -> String {
    format!(
        "<{balise}><Id><IBAN>{}</IBAN></Id></{balise}>",
        echapper(&iban_net(iban))
    )
}

fn agent_xml(balise: &str, bic: &Option<String>) -> String {
    match bic_net(bic) {
        Some(b) => format!(
            "<{balise}><FinInstnId><BICFI>{}</BICFI></FinInstnId></{balise}>",
            echapper(&b)
        ),
        None => format!(
            "<{balise}><FinInstnId><Othr><Id>NOTPROVIDED</Id></Othr></FinInstnId></{balise}>"
        ),
    }
}

fn schema_createur(ics: &str) -> String {
    format!(
        "<Id><PrvtId><Othr><Id>{}</Id><SchmeNm><Prtry>SEPA</Prtry></SchmeNm></Othr></PrvtId></Id>",
        echapper(ics)
    )
}

/// Écrit le fichier. `cree_le` est une date-heure **fournie** (jamais l'heure de la machine : le même fichier se régénère à
/// l'identique tant que lots, mandats et créancier n'ont pas changé).
pub fn generer_pain008(
    msg_id: &str,
    cree_le: NaiveDateTime,
    crediteur: &CreancierFichier,
    lignes: &[LigneFichier],
) -> Result<String, ErreurFichier> {
    if lignes.is_empty() {
        return Err(ErreurFichier::Vide);
    }
    if msg_id.is_empty() || msg_id.len() > 35 || !msg_id.chars().all(caractere_sepa) {
        return Err(ErreurFichier::MsgId);
    }
    let nom_cdtr = nettoyer_sepa(&crediteur.nom, 70, "ETABLISSEMENT");
    let nb = lignes.len();
    let total: i64 = lignes.iter().map(|l| l.montant_centimes).sum();
    // Un bloc par (date, séquence) ; ordre : date, FRST avant RCUR, puis ordre d'entrée.
    let mut blocs: Vec<(NaiveDate, SequenceFichier, Vec<&LigneFichier>)> = Vec::new();
    for l in lignes {
        if l.montant_centimes <= 0 {
            return Err(ErreurFichier::Donnee("montant non positif".into()));
        }
        let seq = if l.avenant.as_ref().is_some_and(|a| a.banque_changee) {
            SequenceFichier::Frst
        } else {
            l.sequence.clone()
        };
        match blocs
            .iter_mut()
            .find(|(d, s, _)| *d == l.date_execution && *s == seq)
        {
            Some(b) => b.2.push(l),
            None => blocs.push((l.date_execution, seq, vec![l])),
        }
    }
    blocs.sort_by(|a, b| {
        (a.0, a.1 != SequenceFichier::Frst).cmp(&(b.0, b.1 != SequenceFichier::Frst))
    });
    let mut x = String::with_capacity(2048 + 900 * nb);
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.push_str(&format!(
        "<Document xmlns=\"{NAMESPACE_PAIN008}\"><CstmrDrctDbtInitn>"
    ));
    x.push_str(&format!(
        "<GrpHdr><MsgId>{}</MsgId><CreDtTm>{}</CreDtTm><NbOfTxs>{nb}</NbOfTxs><CtrlSum>{}</CtrlSum><InitgPty><Nm>{}</Nm></InitgPty></GrpHdr>",
        echapper(msg_id),
        cree_le.format("%Y-%m-%dT%H:%M:%S"),
        montant_xml(total),
        echapper(&nom_cdtr)
    ));
    let adr = &crediteur.adresse;
    let adresse_xml = format!(
        "<PstlAdr><StrtNm>{}</StrtNm>{}<PstCd>{}</PstCd><TwnNm>{}</TwnNm><Ctry>{}</Ctry></PstlAdr>",
        echapper(&nettoyer_sepa(&adr.rue, 70, "RUE")),
        adr.numero
            .as_deref()
            .map(|n| nettoyer_sepa(n, 16, ""))
            .filter(|n| !n.is_empty())
            .map(|n| format!("<BldgNb>{}</BldgNb>", echapper(&n)))
            .unwrap_or_default(),
        echapper(&nettoyer_sepa(&adr.code_postal, 16, "0")),
        echapper(&nettoyer_sepa(&adr.ville, 35, "VILLE")),
        echapper(&adr.pays.trim().to_ascii_uppercase()),
    );
    for (i, (date, seq, groupe)) in blocs.iter().enumerate() {
        let somme: i64 = groupe.iter().map(|l| l.montant_centimes).sum();
        x.push_str("<PmtInf>");
        x.push_str(&format!(
            "<PmtInfId>{}</PmtInfId><PmtMtd>DD</PmtMtd><BtchBookg>true</BtchBookg>",
            echapper(&format!("{msg_id}-{:03}", i + 1))
        ));
        x.push_str(&format!(
            "<NbOfTxs>{}</NbOfTxs><CtrlSum>{}</CtrlSum>",
            groupe.len(),
            montant_xml(somme)
        ));
        x.push_str(&format!(
            "<PmtTpInf><SvcLvl><Cd>SEPA</Cd></SvcLvl><LclInstrm><Cd>CORE</Cd></LclInstrm><SeqTp>{}</SeqTp></PmtTpInf>",
            seq.code()
        ));
        x.push_str(&format!("<ReqdColltnDt>{date}</ReqdColltnDt>"));
        x.push_str(&format!(
            "<Cdtr><Nm>{}</Nm>{adresse_xml}</Cdtr>",
            echapper(&nom_cdtr)
        ));
        x.push_str(&compte_xml("CdtrAcct", &crediteur.iban));
        x.push_str(&agent_xml("CdtrAgt", &crediteur.bic));
        x.push_str("<ChrgBr>SLEV</ChrgBr>");
        x.push_str(&format!(
            "<CdtrSchmeId>{}</CdtrSchmeId>",
            schema_createur(&crediteur.ics)
        ));
        for l in groupe {
            x.push_str("<DrctDbtTxInf>");
            x.push_str(&format!(
                "<PmtId><EndToEndId>{}</EndToEndId></PmtId>",
                echapper(&nettoyer_sepa(&l.end_to_end_id, 35, "NOTPROVIDED"))
            ));
            x.push_str(&format!(
                "<InstdAmt Ccy=\"EUR\">{}</InstdAmt>",
                montant_xml(l.montant_centimes)
            ));
            x.push_str("<DrctDbtTx><MndtRltdInf>");
            x.push_str(&format!(
                "<MndtId>{}</MndtId><DtOfSgntr>{}</DtOfSgntr>",
                echapper(&l.rum),
                l.date_signature
            ));
            match &l.avenant {
                None => x.push_str("<AmdmntInd>false</AmdmntInd>"),
                Some(a) => {
                    x.push_str("<AmdmntInd>true</AmdmntInd><AmdmntInfDtls>");
                    if a.banque_changee {
                        x.push_str("<OrgnlDbtrAgt><FinInstnId><Othr><Id>SMNDA</Id></Othr></FinInstnId></OrgnlDbtrAgt>");
                    } else {
                        x.push_str(&compte_xml("OrgnlDbtrAcct", &a.ancien_iban));
                    }
                    x.push_str("</AmdmntInfDtls>");
                }
            }
            x.push_str("</MndtRltdInf></DrctDbtTx>");
            x.push_str(&agent_xml("DbtrAgt", &l.debiteur_bic));
            x.push_str(&format!(
                "<Dbtr><Nm>{}</Nm></Dbtr>",
                echapper(&nettoyer_sepa(&l.debiteur_nom, 70, "DEBITEUR"))
            ));
            x.push_str(&compte_xml("DbtrAcct", &l.debiteur_iban));
            x.push_str(&format!(
                "<RmtInf><Ustrd>{}</Ustrd></RmtInf>",
                echapper(&nettoyer_sepa(&l.libelle, 140, "SCOLARITE"))
            ));
            x.push_str("</DrctDbtTxInf>");
        }
        x.push_str("</PmtInf>");
    }
    x.push_str("</CstmrDrctDbtInitn></Document>\n");
    Ok(x)
}

// ── Contrôle structurel (reprise des règles du XSD) ─────────────────────────────────────────────────────────────

#[derive(Debug)]
struct Noeud {
    nom: String,
    attrs: Vec<(String, String)>,
    texte: String,
    enfants: Vec<Noeud>,
}

/// Analyse minimale d'un document produit par `generer_pain008` (éléments, attributs, texte ; pas de CDATA ni de mixte).
fn analyser(xml: &str) -> Result<Noeud, String> {
    let mut s = xml.trim_start_matches('\u{feff}').trim();
    if let Some(r) = s.strip_prefix("<?xml") {
        let fin = r.find("?>").ok_or("déclaration XML non fermée")?;
        s = r[fin + 2..].trim_start();
    }
    let mut pile: Vec<Noeud> = Vec::new();
    let mut racine: Option<Noeud> = None;
    let octets = s.as_bytes();
    let mut i = 0usize;
    while i < octets.len() {
        if octets[i] == b'<' {
            let fin = s[i..].find('>').ok_or("balise non fermée")? + i;
            let interieur = &s[i + 1..fin];
            if let Some(nom) = interieur.strip_prefix('/') {
                let n = pile.pop().ok_or("balise fermante sans ouvrante")?;
                if n.nom != nom.trim() {
                    return Err(format!("balise {} fermée par {}", n.nom, nom));
                }
                match pile.last_mut() {
                    Some(p) => p.enfants.push(n),
                    None => racine = Some(n),
                }
            } else {
                let auto = interieur.ends_with('/');
                let corps = interieur.trim_end_matches('/');
                let mut morceaux = corps.splitn(2, char::is_whitespace);
                let nom = morceaux.next().unwrap_or("").to_string();
                let mut attrs = Vec::new();
                if let Some(reste) = morceaux.next() {
                    let mut r = reste.trim();
                    while !r.is_empty() {
                        let eq = r.find('=').ok_or("attribut sans valeur")?;
                        let cle = r[..eq].trim().to_string();
                        let apres = r[eq + 1..].trim_start();
                        let q = apres.chars().next().ok_or("attribut vide")?;
                        if q != '"' && q != '\'' {
                            return Err("attribut non guillemeté".into());
                        }
                        let f = apres[1..].find(q).ok_or("guillemet non fermé")? + 1;
                        attrs.push((cle, apres[1..f].to_string()));
                        r = apres[f + 1..].trim_start();
                    }
                }
                let n = Noeud {
                    nom,
                    attrs,
                    texte: String::new(),
                    enfants: Vec::new(),
                };
                if auto {
                    match pile.last_mut() {
                        Some(p) => p.enfants.push(n),
                        None => racine = Some(n),
                    }
                } else {
                    pile.push(n);
                }
            }
            i = fin + 1;
        } else {
            let fin = s[i..].find('<').map(|p| p + i).unwrap_or(octets.len());
            let t = &s[i..fin];
            if !t.trim().is_empty() {
                let courant = pile.last_mut().ok_or("texte hors élément")?;
                courant.texte.push_str(
                    &t.replace("&lt;", "<")
                        .replace("&gt;", ">")
                        .replace("&quot;", "\"")
                        .replace("&apos;", "'")
                        .replace("&amp;", "&"),
                );
            }
            i = fin;
        }
    }
    if !pile.is_empty() {
        return Err("élément non fermé".into());
    }
    racine.ok_or_else(|| "document vide".into())
}

#[derive(Clone, Copy)]
enum Regle {
    Texte(usize),
    Entier(usize),
    Decimal,
    Date,
    DateHeure,
    Code(&'static [&'static str]),
    Iban,
    Bic,
    Pays,
    Montant,
    Booleen,
    Fixe(&'static str),
}

struct Modele {
    nom: &'static str,
    min: usize,
    max: usize,
    contenu: Contenu,
}

enum Contenu {
    Feuille(Regle),
    Seq(&'static [Modele]),
    Choix(&'static [Modele]),
}

const fn f(nom: &'static str, min: usize, max: usize, r: Regle) -> Modele {
    Modele {
        nom,
        min,
        max,
        contenu: Contenu::Feuille(r),
    }
}
const fn s(nom: &'static str, min: usize, max: usize, c: &'static [Modele]) -> Modele {
    Modele {
        nom,
        min,
        max,
        contenu: Contenu::Seq(c),
    }
}
const fn ch(nom: &'static str, min: usize, max: usize, c: &'static [Modele]) -> Modele {
    Modele {
        nom,
        min,
        max,
        contenu: Contenu::Choix(c),
    }
}

const COMPTE: &[Modele] = &[s("Id", 1, 1, &[f("IBAN", 1, 1, Regle::Iban)])];
const AGENT: &[Modele] = &[s(
    "FinInstnId",
    1,
    1,
    &[ch(
        "_",
        1,
        1,
        &[
            f("BICFI", 1, 1, Regle::Bic),
            s("Othr", 1, 1, &[f("Id", 1, 1, Regle::Texte(35))]),
        ],
    )],
)];
const ADRESSE: &[Modele] = &[
    f("StrtNm", 0, 1, Regle::Texte(70)),
    f("BldgNb", 0, 1, Regle::Texte(16)),
    f("PstCd", 0, 1, Regle::Texte(16)),
    f("TwnNm", 0, 1, Regle::Texte(35)),
    f("Ctry", 0, 1, Regle::Pays),
];
const SCHEMA_ID: &[Modele] = &[s(
    "Id",
    1,
    1,
    &[s(
        "PrvtId",
        1,
        1,
        &[s(
            "Othr",
            1,
            1,
            &[
                f("Id", 1, 1, Regle::Texte(35)),
                s("SchmeNm", 0, 1, &[f("Prtry", 1, 1, Regle::Fixe("SEPA"))]),
            ],
        )],
    )],
)];
const MANDAT: &[Modele] = &[
    f("MndtId", 1, 1, Regle::Texte(35)),
    f("DtOfSgntr", 1, 1, Regle::Date),
    f("AmdmntInd", 1, 1, Regle::Booleen),
    s(
        "AmdmntInfDtls",
        0,
        1,
        &[
            s("OrgnlDbtrAcct", 0, 1, COMPTE),
            s("OrgnlDbtrAgt", 0, 1, AGENT),
        ],
    ),
];
const TRANSACTION: &[Modele] = &[
    s("PmtId", 1, 1, &[f("EndToEndId", 1, 1, Regle::Texte(35))]),
    f("InstdAmt", 1, 1, Regle::Montant),
    s("DrctDbtTx", 1, 1, &[s("MndtRltdInf", 1, 1, MANDAT)]),
    s("DbtrAgt", 1, 1, AGENT),
    s("Dbtr", 1, 1, &[f("Nm", 1, 1, Regle::Texte(140))]),
    s("DbtrAcct", 1, 1, COMPTE),
    s("RmtInf", 0, 1, &[f("Ustrd", 0, 1, Regle::Texte(140))]),
];
const BLOC: &[Modele] = &[
    f("PmtInfId", 1, 1, Regle::Texte(35)),
    f("PmtMtd", 1, 1, Regle::Fixe("DD")),
    f("BtchBookg", 0, 1, Regle::Booleen),
    f("NbOfTxs", 1, 1, Regle::Entier(15)),
    f("CtrlSum", 1, 1, Regle::Decimal),
    s(
        "PmtTpInf",
        1,
        1,
        &[
            s("SvcLvl", 1, 1, &[f("Cd", 1, 1, Regle::Fixe("SEPA"))]),
            s("LclInstrm", 1, 1, &[f("Cd", 1, 1, Regle::Fixe("CORE"))]),
            f(
                "SeqTp",
                1,
                1,
                Regle::Code(&["FRST", "RCUR", "OOFF", "FNAL"]),
            ),
        ],
    ),
    f("ReqdColltnDt", 1, 1, Regle::Date),
    s(
        "Cdtr",
        1,
        1,
        &[
            f("Nm", 1, 1, Regle::Texte(140)),
            s("PstlAdr", 0, 1, ADRESSE),
        ],
    ),
    s("CdtrAcct", 1, 1, COMPTE),
    s("CdtrAgt", 1, 1, AGENT),
    f("ChrgBr", 1, 1, Regle::Fixe("SLEV")),
    s("CdtrSchmeId", 1, 1, SCHEMA_ID),
    s("DrctDbtTxInf", 1, usize::MAX, TRANSACTION),
];
const ENTETE: &[Modele] = &[
    f("MsgId", 1, 1, Regle::Texte(35)),
    f("CreDtTm", 1, 1, Regle::DateHeure),
    f("NbOfTxs", 1, 1, Regle::Entier(15)),
    f("CtrlSum", 1, 1, Regle::Decimal),
    s("InitgPty", 1, 1, &[f("Nm", 1, 1, Regle::Texte(140))]),
];
const RACINE: &[Modele] = &[s(
    "CstmrDrctDbtInitn",
    1,
    1,
    &[s("GrpHdr", 1, 1, ENTETE), s("PmtInf", 1, usize::MAX, BLOC)],
)];

fn regle_ok(r: Regle, n: &Noeud, chemin: &str, erreurs: &mut Vec<String>) {
    let t = n.texte.as_str();
    let mut ko = |m: &str| erreurs.push(format!("{chemin} : {m}"));
    match r {
        Regle::Texte(max) => {
            if t.is_empty() || t.chars().count() > max || t != t.trim() {
                ko(&format!("texte de 1 à {max} caractères attendu"))
            }
        }
        Regle::Entier(max) => {
            if t.is_empty() || t.len() > max || !t.chars().all(|c| c.is_ascii_digit()) {
                ko("entier attendu")
            }
        }
        Regle::Decimal | Regle::Montant => {
            let (ent, dec) = t.split_once('.').unwrap_or((t, ""));
            let ok = !ent.is_empty()
                && ent.len() <= 18
                && ent.chars().all(|c| c.is_ascii_digit())
                && dec.len() <= 2
                && dec.chars().all(|c| c.is_ascii_digit());
            if !ok {
                ko("décimal à deux décimales au plus attendu")
            } else if matches!(r, Regle::Montant) {
                let v: f64 = t.parse().unwrap_or(0.0);
                if !(0.01..=999_999_999.99).contains(&v) {
                    ko("montant entre 0,01 et 999 999 999,99")
                }
            }
        }
        Regle::Date => {
            if NaiveDate::parse_from_str(t, "%Y-%m-%d").is_err() || t.len() != 10 {
                ko("date AAAA-MM-JJ attendue")
            }
        }
        Regle::DateHeure => {
            if NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S").is_err() {
                ko("date-heure AAAA-MM-JJThh:mm:ss attendue")
            }
        }
        Regle::Code(c) => {
            if !c.contains(&t) {
                ko("code inconnu")
            }
        }
        Regle::Fixe(v) => {
            if t != v {
                ko(&format!("« {v} » attendu"))
            }
        }
        Regle::Iban => {
            let ok = t.len() >= 15
                && t.len() <= 34
                && t.chars().take(2).all(|c| c.is_ascii_uppercase())
                && t.chars().skip(2).take(2).all(|c| c.is_ascii_digit())
                && t.chars()
                    .skip(4)
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            if !ok {
                ko("IBAN invalide")
            }
        }
        Regle::Bic => {
            let ok = (t.len() == 8 || t.len() == 11)
                && t.chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            if !ok {
                ko("BIC invalide")
            }
        }
        Regle::Pays => {
            if t.len() != 2 || !t.chars().all(|c| c.is_ascii_uppercase()) {
                ko("code pays à deux lettres majuscules attendu")
            }
        }
        Regle::Booleen => {
            if t != "true" && t != "false" {
                ko("true ou false attendu")
            }
        }
    }
    if matches!(r, Regle::Montant) {
        if n.attrs.len() != 1 || n.attrs[0] != ("Ccy".to_string(), "EUR".to_string()) {
            erreurs.push(format!("{chemin} : attribut Ccy=\"EUR\" attendu"));
        }
    } else if !n.attrs.is_empty() {
        erreurs.push(format!("{chemin} : attribut inattendu"));
    }
}

fn valider_enfants(parent: &Noeud, modeles: &[Modele], chemin: &str, erreurs: &mut Vec<String>) {
    let mut pos = 0usize;
    for m in modeles {
        if m.nom == "_" {
            // Choix : exactement un des modèles, à la place courante.
            let suivant = parent.enfants.get(pos);
            match suivant.and_then(|n| match &m.contenu {
                Contenu::Choix(c) => c.iter().find(|x| x.nom == n.nom),
                _ => None,
            }) {
                Some(x) => {
                    valider_noeud(suivant.unwrap_or(parent), x, chemin, erreurs);
                    pos += 1;
                }
                None => erreurs.push(format!("{chemin} : un des éléments attendu")),
            }
            continue;
        }
        let mut n = 0usize;
        while parent.enfants.get(pos).is_some_and(|e| e.nom == m.nom) {
            if n < m.max {
                valider_noeud(
                    &parent.enfants[pos],
                    m,
                    &format!("{chemin}/{}", m.nom),
                    erreurs,
                );
            }
            n += 1;
            pos += 1;
        }
        if n < m.min {
            erreurs.push(format!(
                "{chemin}/{} : élément obligatoire absent ou mal placé",
                m.nom
            ));
        }
        if n > m.max {
            erreurs.push(format!("{chemin}/{} : trop d'occurrences", m.nom));
        }
    }
    if let Some(e) = parent.enfants.get(pos) {
        erreurs.push(format!(
            "{chemin} : élément inattendu ou hors ordre « {} »",
            e.nom
        ));
    }
}

fn valider_noeud(n: &Noeud, m: &Modele, chemin: &str, erreurs: &mut Vec<String>) {
    match &m.contenu {
        Contenu::Feuille(r) => {
            if !n.enfants.is_empty() {
                erreurs.push(format!("{chemin} : contenu inattendu"));
            }
            regle_ok(*r, n, chemin, erreurs);
        }
        Contenu::Seq(c) => {
            if !n.texte.trim().is_empty() || !n.attrs.is_empty() {
                erreurs.push(format!("{chemin} : texte ou attribut inattendu"));
            }
            valider_enfants(n, c, chemin, erreurs);
        }
        Contenu::Choix(_) => erreurs.push(format!("{chemin} : modèle de choix mal placé")),
    }
}

fn texte_de<'a>(n: &'a Noeud, nom: &str) -> Option<&'a str> {
    n.enfants
        .iter()
        .find(|e| e.nom == nom)
        .map(|e| e.texte.as_str())
}

fn centimes_de(t: &str) -> Option<i64> {
    let (ent, dec) = t.split_once('.').unwrap_or((t, ""));
    let e: i64 = ent.parse().ok()?;
    let d: i64 = match dec.len() {
        0 => 0,
        1 => dec.parse::<i64>().ok()? * 10,
        2 => dec.parse().ok()?,
        _ => return None,
    };
    Some(e * 100 + d)
}

/// Rapport d'un contrôle réussi.
#[derive(Debug, PartialEq, Eq)]
pub struct RapportXsd {
    pub nb_transactions: usize,
    pub somme_centimes: i64,
    pub blocs: usize,
}

/// Contrôle d'un fichier pain.008.001.08 : structure, types, totaux. `Err` porte **toutes** les anomalies relevées.
pub fn valider_pain008(xml: &str) -> Result<RapportXsd, Vec<String>> {
    let doc = analyser(xml).map_err(|e| vec![format!("XML mal formé : {e}")])?;
    let mut erreurs = Vec::new();
    if doc.nom != "Document" {
        return Err(vec!["l'élément racine doit être Document".into()]);
    }
    if doc.attrs != [("xmlns".to_string(), NAMESPACE_PAIN008.to_string())] {
        erreurs.push(format!(
            "Document : espace de noms {NAMESPACE_PAIN008} attendu"
        ));
    }
    valider_enfants(&doc, RACINE, "Document", &mut erreurs);
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    // Totaux : l'en-tête et chaque bloc annoncent ce qu'ils contiennent.
    let corps = &doc.enfants[0];
    let entete = &corps.enfants[0];
    let blocs: Vec<&Noeud> = corps.enfants.iter().filter(|e| e.nom == "PmtInf").collect();
    let mut nb = 0usize;
    let mut somme = 0i64;
    for (i, b) in blocs.iter().enumerate() {
        let tx: Vec<&Noeud> = b
            .enfants
            .iter()
            .filter(|e| e.nom == "DrctDbtTxInf")
            .collect();
        let s: i64 = tx
            .iter()
            .filter_map(|t| {
                t.enfants
                    .iter()
                    .find(|e| e.nom == "InstdAmt")
                    .and_then(|a| centimes_de(&a.texte))
            })
            .sum();
        if texte_de(b, "NbOfTxs").and_then(|t| t.parse::<usize>().ok()) != Some(tx.len()) {
            erreurs.push(format!(
                "PmtInf n°{} : NbOfTxs ne correspond pas aux transactions",
                i + 1
            ));
        }
        if texte_de(b, "CtrlSum").and_then(centimes_de) != Some(s) {
            erreurs.push(format!(
                "PmtInf n°{} : CtrlSum ne correspond pas à la somme des montants",
                i + 1
            ));
        }
        nb += tx.len();
        somme += s;
    }
    if texte_de(entete, "NbOfTxs").and_then(|t| t.parse::<usize>().ok()) != Some(nb) {
        erreurs.push("GrpHdr : NbOfTxs ne correspond pas au nombre de transactions".into());
    }
    if texte_de(entete, "CtrlSum").and_then(centimes_de) != Some(somme) {
        erreurs.push("GrpHdr : CtrlSum ne correspond pas à la somme des montants".into());
    }
    if erreurs.is_empty() {
        Ok(RapportXsd {
            nb_transactions: nb,
            somme_centimes: somme,
            blocs: blocs.len(),
        })
    } else {
        Err(erreurs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn paques_connues() {
        assert_eq!(paques(2026), d(2026, 4, 5));
        assert_eq!(paques(2027), d(2027, 3, 28));
        assert_eq!(paques(2028), d(2028, 4, 16));
    }

    #[test]
    fn jours_ouvres_target() {
        assert!(!est_jour_ouvre(d(2026, 4, 3)), "vendredi saint");
        assert!(!est_jour_ouvre(d(2026, 4, 6)), "lundi de Pâques");
        assert!(!est_jour_ouvre(d(2026, 5, 1)));
        assert!(!est_jour_ouvre(d(2026, 12, 25)));
        assert!(!est_jour_ouvre(d(2026, 12, 26)));
        assert!(
            est_jour_ouvre(d(2026, 5, 8)),
            "le 8 mai n'est pas férié TARGET"
        );
        assert_eq!(
            jour_ouvre_suivant_ou_egal(d(2026, 12, 12)),
            d(2026, 12, 14),
            "samedi → lundi"
        );
        assert_eq!(
            ajouter_jours_ouvres(d(2026, 12, 23), 2),
            d(2026, 12, 28),
            "25 et 26 chômés, week-end"
        );
        assert_eq!(ajouter_jours_ouvres(d(2026, 12, 14), 0), d(2026, 12, 14));
    }

    #[test]
    fn nettoyage_sepa() {
        assert_eq!(
            nettoyer_sepa("Œuvres d'Éducation & Cie — Été", 70, "X"),
            "OEuvres d'Education Cie - Ete"
        );
        assert_eq!(nettoyer_sepa("  ", 10, "DEF"), "DEF");
        assert_eq!(nettoyer_sepa("abcdefghij", 4, "X"), "abcd");
    }

    pub(crate) fn exemple() -> (CreancierFichier, Vec<LigneFichier>) {
        let c = CreancierFichier {
            nom: "OGEC Sainte-Marie".into(),
            ics: "FR72ZZZ123456".into(),
            iban: "FR14 2004 1010 0505 0001 3M02 606".into(),
            bic: Some("PSSTFRPPXXX".into()),
            adresse: AdresseFichier {
                rue: "Rue de l'École".into(),
                numero: Some("12".into()),
                code_postal: "76000".into(),
                ville: "Rouen".into(),
                pays: "FR".into(),
            },
        };
        let l = |n: u32,
                 cent: i64,
                 date: NaiveDate,
                 seq: SequenceFichier,
                 av: Option<AvenantFichier>| LigneFichier {
            end_to_end_id: format!("F2026-{n:04}"),
            montant_centimes: cent,
            date_execution: date,
            sequence: seq,
            rum: format!("123456-26-{n:07}"),
            date_signature: d(2026, 9, 1),
            debiteur_nom: "Dupont Élodie".into(),
            debiteur_iban: "DE89 3704 0044 0532 0130 00".into(),
            debiteur_bic: if n.is_multiple_of(2) {
                Some("COBADEFFXXX".into())
            } else {
                None
            },
            avenant: av,
            libelle: "Scolarite octobre 2026".into(),
        };
        let lignes = vec![
            l(1, 12_345, d(2026, 10, 5), SequenceFichier::Rcur, None),
            l(2, 80_00, d(2026, 10, 5), SequenceFichier::Rcur, None),
            l(3, 1, d(2026, 10, 5), SequenceFichier::Frst, None),
            l(
                4,
                9_999_999,
                d(2026, 10, 6),
                SequenceFichier::Rcur,
                Some(AvenantFichier {
                    ancien_iban: "FR7630006000011234567890189".into(),
                    banque_changee: false,
                }),
            ),
            l(
                5,
                45_00,
                d(2026, 10, 6),
                SequenceFichier::Rcur,
                Some(AvenantFichier {
                    ancien_iban: "FR7630006000011234567890189".into(),
                    banque_changee: true,
                }),
            ),
        ];
        (c, lignes)
    }

    #[test]
    fn fichier_genere_valide_et_blocs() {
        let (c, lignes) = exemple();
        let xml = generer_pain008(
            "SDD-000001-20261001",
            d(2026, 10, 1).and_hms_opt(8, 30, 0).unwrap(),
            &c,
            &lignes,
        )
        .unwrap();
        let r = valider_pain008(&xml).unwrap_or_else(|e| panic!("{e:?}\n{xml}"));
        assert_eq!(r.nb_transactions, 5);
        assert_eq!(r.somme_centimes, 12_345 + 8_000 + 1 + 9_999_999 + 4_500);
        // (5/10, FRST), (5/10, RCUR), (6/10, FRST : banque changée), (6/10, RCUR)
        assert_eq!(r.blocs, 4);
        assert!(xml.contains("<AmdmntInd>true</AmdmntInd>"));
        assert!(xml.contains("SMNDA"));
        assert!(xml.contains("<OrgnlDbtrAcct>"));
        assert!(xml.contains("NOTPROVIDED"));
        assert!(
            !xml.contains('É') && !xml.contains("Élodie"),
            "jeu de caractères SEPA"
        );
        // Déterministe : même entrée, même fichier.
        let again = generer_pain008(
            "SDD-000001-20261001",
            d(2026, 10, 1).and_hms_opt(8, 30, 0).unwrap(),
            &c,
            &lignes,
        )
        .unwrap();
        assert_eq!(xml, again);
    }

    #[test]
    fn le_controle_refuse_les_alterations() {
        let (c, lignes) = exemple();
        let xml = generer_pain008(
            "SDD-1",
            d(2026, 10, 1).and_hms_opt(8, 30, 0).unwrap(),
            &c,
            &lignes,
        )
        .unwrap();
        for (de, vers) in [
            ("<CtrlSum>", "<CtrlSumX>"),
            ("<PmtMtd>DD</PmtMtd>", "<PmtMtd>TRF</PmtMtd>"),
            ("<SeqTp>RCUR</SeqTp>", "<SeqTp>XXXX</SeqTp>"),
            ("Ccy=\"EUR\"", "Ccy=\"USD\""),
            ("<ChrgBr>SLEV</ChrgBr>", ""),
            ("<NbOfTxs>5</NbOfTxs>", "<NbOfTxs>6</NbOfTxs>"),
            ("<Ctry>FR</Ctry>", "<Ctry>fr</Ctry>"),
            (
                "<ReqdColltnDt>2026-10-05</ReqdColltnDt>",
                "<ReqdColltnDt>05/10/2026</ReqdColltnDt>",
            ),
            (
                "<AmdmntInd>false</AmdmntInd>",
                "<AmdmntInd>peut-être</AmdmntInd>",
            ),
            ("pain.008.001.08", "pain.008.001.02"),
        ] {
            let faux = xml.replacen(de, vers, 1);
            assert!(
                valider_pain008(&faux).is_err(),
                "altération non vue : {de} → {vers}"
            );
        }
        // Mauvais ordre : le débiteur avant son agent.
        let permute = xml.replacen("<DbtrAgt>", "<Dbtr><Nm>X</Nm></Dbtr><DbtrAgt>", 1);
        assert!(valider_pain008(&permute).is_err());
        assert!(valider_pain008("<Document").is_err());
        assert_eq!(
            generer_pain008(
                "SDD-1",
                d(2026, 10, 1).and_hms_opt(8, 30, 0).unwrap(),
                &c,
                &[]
            ),
            Err(ErreurFichier::Vide)
        );
        assert_eq!(
            generer_pain008(
                &"x".repeat(36),
                d(2026, 10, 1).and_hms_opt(8, 30, 0).unwrap(),
                &c,
                &lignes
            ),
            Err(ErreurFichier::MsgId)
        );
    }

    #[test]
    fn banque_changee_par_identifiant_de_banque() {
        assert!(!banque_differente(
            "FR1420041010050500013M02606",
            "FR14 2004 1010 0505 0001 3M02 606"
        ));
        assert!(banque_differente(
            "FR1420041010050500013M02606",
            "FR7630006000011234567890189"
        ));
    }
}
