//! Relevés bancaires (socle 25, lot P5a, `25_PAIEMENTS.md` §9) : import **camt.053 / camt.054** et **CSV avec profil
//! d'import**, sans dépendance, sans réseau, sans base. Ce module ne fait que **lire et valider** ; l'idempotence, le
//! stockage et le rapprochement sont dans `ent-db`.
//!
//! Garanties : un fichier **tronqué ou incohérent est refusé en entier** (XML non fermé, ligne CSV incomplète, soldes
//! d'ouverture + mouvements ≠ solde de clôture) ; les montants sont des **centimes signés** (crédit positif, débit
//! négatif) ; « 80,00 », « 1 234,56 » et « 1.234,56 » sont acceptés ; seule la devise EUR l'est ; aucun IBAN n'est
//! conservé ici au-delà du compte porteur du relevé (le dépôt le réduit à une empreinte et un masque).

pub mod camt;
pub mod csv;
pub mod pain002;
pub mod regles;
pub mod xml;

use chrono::NaiveDate;
use thiserror::Error;

/// Limite d'un fichier (octets) ; au-delà, refus avant lecture.
pub const TAILLE_MAX: usize = 12 * 1024 * 1024;
/// Limite de lignes par relevé.
pub const LIGNES_MAX: usize = 100_000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ErreurReleve {
    #[error("fichier trop volumineux")]
    Taille,
    #[error("XML invalide : {0}")]
    Xml(&'static str),
    #[error("format non reconnu : {0}")]
    Format(&'static str),
    #[error("relevé incohérent : {0}")]
    Incoherent(&'static str),
    #[error("ligne {0} : {1}")]
    Ligne(usize, &'static str),
    #[error("profil d'import invalide : {0}")]
    Profil(&'static str),
    #[error("relevé vide")]
    Vide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatReleve {
    Camt053,
    Camt054,
    Csv,
}

impl FormatReleve {
    pub fn code(self) -> &'static str {
        match self {
            Self::Camt053 => "camt053",
            Self::Camt054 => "camt054",
            Self::Csv => "csv",
        }
    }
}

/// Une ligne de relevé : un mouvement du compte de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneReleve {
    /// Rang dans le relevé, à partir de 1 (ordre du fichier).
    pub rang: i32,
    pub date_operation: NaiveDate,
    pub date_valeur: Option<NaiveDate>,
    /// Centimes **signés** : crédit > 0, débit < 0. Jamais zéro.
    pub montant_centimes: i64,
    pub libelle: String,
    /// Référence de paiement lisible (référence créancier structurée, référence de la banque).
    pub reference: Option<String>,
    /// Identifiant de bout en bout SEPA (absent si `NOTPROVIDED`).
    pub end_to_end_id: Option<String>,
    pub contrepartie_nom: Option<String>,
    /// Code de transaction bancaire normalisé `DOMAINE-FAMILLE-SOUSFAMILLE` (camt) ou vide (CSV).
    pub code_banque: Option<String>,
    /// Mouvement annulé ou retourné par la banque (`RvslInd`, retour) : le prélèvement d'origine est rejeté ou retourné.
    pub retour: bool,
    /// Motif ISO du retour ou du rejet (`AC04`, `MD01`…).
    pub motif_retour: Option<String>,
}

/// Un relevé lu (un fichier camt.053 peut en porter plusieurs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleveLu {
    pub format: FormatReleve,
    /// Numéro du relevé (séquence électronique ou identifiant) ; absent pour un CSV sans numéro.
    pub numero: Option<String>,
    /// IBAN du compte porteur, normalisé, **à ne jamais stocker en clair**.
    pub compte_iban: Option<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub solde_ouverture_centimes: Option<i64>,
    pub solde_cloture_centimes: Option<i64>,
    pub lignes: Vec<LigneReleve>,
}

impl ReleveLu {
    pub fn total_credits(&self) -> i64 {
        self.lignes.iter().map(|l| l.montant_centimes).filter(|m| *m > 0).sum()
    }
    pub fn total_debits(&self) -> i64 {
        self.lignes.iter().map(|l| -l.montant_centimes).filter(|m| *m > 0).sum()
    }

    /// Contenu canonique (indépendant de la mise en forme du fichier) : sert à l'empreinte d'idempotence.
    pub fn contenu_canonique(&self) -> String {
        let mut s = format!(
            "{}|{}|{}|{}|{}\n",
            self.format.code(),
            self.numero.as_deref().unwrap_or(""),
            self.compte_iban.as_deref().unwrap_or(""),
            self.du,
            self.au
        );
        for l in &self.lignes {
            s.push_str(&format!(
                "{}|{}|{}|{}|{}|{}|{}\n",
                l.date_operation,
                l.date_valeur.map(|d| d.to_string()).unwrap_or_default(),
                l.montant_centimes,
                l.end_to_end_id.as_deref().unwrap_or(""),
                l.reference.as_deref().unwrap_or(""),
                l.libelle,
                l.retour
            ));
        }
        s
    }
}

/// Montant décimal → centimes (valeur absolue puis signe séparé). `decimal` est le séparateur décimal attendu pour un CSV
/// (`,` ou `.`) ; pour camt (`80.00`), toujours `.`. Les espaces (y compris insécables) sont des séparateurs de milliers ;
/// l'autre ponctuation est un séparateur de milliers si elle est suivie d'exactement trois chiffres.
pub fn parse_montant(brut: &str, decimal: char) -> Option<i64> {
    let mut t: String = brut.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}').collect();
    if t.is_empty() {
        return None;
    }
    let mut neg = false;
    if let Some(r) = t.strip_prefix('-') {
        neg = true;
        t = r.to_string();
    } else if let Some(r) = t.strip_prefix('+') {
        t = r.to_string();
    }
    if t.ends_with('-') {
        neg = !neg;
        t.pop();
    }
    let autre = if decimal == ',' { '.' } else { ',' };
    let (entier, frac) = match t.rfind(decimal) {
        Some(i) => (t[..i].to_string(), t[i + 1..].to_string()),
        None => (t.clone(), String::new()),
    };
    // Séparateurs de milliers dans la partie entière : groupes de trois chiffres exactement.
    let entier = if entier.contains(autre) {
        let groupes: Vec<&str> = entier.split(autre).collect();
        if groupes.iter().skip(1).any(|g| g.len() != 3) || groupes[0].is_empty() {
            return None;
        }
        groupes.concat()
    } else {
        entier
    };
    if entier.is_empty() && frac.is_empty() {
        return None;
    }
    if !entier.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if frac.len() > 2 && frac[2..].chars().any(|c| c != '0') {
        return None;
    }
    let f2: String = format!("{frac:0<2}").chars().take(2).collect();
    let e: i64 = if entier.is_empty() { 0 } else { entier.parse().ok()? };
    let c = e.checked_mul(100)?.checked_add(f2.parse::<i64>().ok()?)?;
    if c > 100_000_000_000 {
        return None;
    }
    Some(if neg { -c } else { c })
}

/// Normalise un IBAN (majuscules, sans espaces) sans le contrôler : le contrôle modulo 97 est celui de `domain_eleve`.
pub fn iban_normalise(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase()
}

/// Lit un fichier camt ou, si `profil` est fourni, un CSV. Détection du format camt par la racine du document.
pub fn lire_camt(contenu: &str) -> Result<Vec<ReleveLu>, ErreurReleve> {
    if contenu.len() > TAILLE_MAX {
        return Err(ErreurReleve::Taille);
    }
    camt::lire(contenu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_francais_et_internationaux() {
        assert_eq!(parse_montant("80,00", ','), Some(8000));
        assert_eq!(parse_montant("80", ','), Some(8000));
        assert_eq!(parse_montant("80,5", ','), Some(8050));
        assert_eq!(parse_montant("-1 234,56", ','), Some(-123_456));
        assert_eq!(parse_montant("1.234,56", ','), Some(123_456));
        assert_eq!(parse_montant("1,234.56", '.'), Some(123_456));
        assert_eq!(parse_montant("+0,01", ','), Some(1));
        assert_eq!(parse_montant("12,00-", ','), Some(-1200));
        assert_eq!(parse_montant("80.00", '.'), Some(8000));
        assert_eq!(parse_montant("80,001", ','), None);
        assert_eq!(parse_montant("80,000", ','), Some(8000));
        assert_eq!(parse_montant("abc", ','), None);
        assert_eq!(parse_montant("", ','), None);
        assert_eq!(parse_montant("1.23.456,00", ','), None);
    }
}
