//! CSV de la banque avec **profil d'import** (colonnes, séparateur, format de date, séparateur décimal).
//!
//! Chaque ligne de données doit avoir **toutes** les colonnes utilisées par le profil : une ligne coupée (fichier tronqué)
//! fait refuser le fichier en entier, avec son numéro de ligne. Le sens se lit dans une colonne de montant signé, ou dans
//! deux colonnes débit / crédit. Les guillemets (`"a;b"`, `""`) sont gérés.

use super::{parse_montant, ErreurReleve, FormatReleve, LigneReleve, ReleveLu, LIGNES_MAX, TAILLE_MAX};
use chrono::NaiveDate;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatDate {
    /// `31/12/2026`, `31-12-2026`, `31.12.2026`
    JourMoisAnnee,
    /// `2026-12-31`
    AnneeMoisJour,
    /// `31/12/26`
    JourMoisAnneeCourte,
}

impl FormatDate {
    pub fn code(self) -> &'static str {
        match self {
            Self::JourMoisAnnee => "jj/mm/aaaa",
            Self::AnneeMoisJour => "aaaa-mm-jj",
            Self::JourMoisAnneeCourte => "jj/mm/aa",
        }
    }
    pub fn parse_code(s: &str) -> Option<Self> {
        match s {
            "jj/mm/aaaa" => Some(Self::JourMoisAnnee),
            "aaaa-mm-jj" => Some(Self::AnneeMoisJour),
            "jj/mm/aa" => Some(Self::JourMoisAnneeCourte),
            _ => None,
        }
    }
    fn lire(self, s: &str) -> Option<NaiveDate> {
        let s = s.trim();
        match self {
            Self::AnneeMoisJour => NaiveDate::parse_from_str(s, "%Y-%m-%d").ok(),
            Self::JourMoisAnnee | Self::JourMoisAnneeCourte => {
                let p: Vec<&str> = s.split(['/', '-', '.']).collect();
                if p.len() != 3 {
                    return None;
                }
                let (j, m, a): (u32, u32, i32) = (p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?);
                let a = if self == Self::JourMoisAnneeCourte {
                    if p[2].len() != 2 {
                        return None;
                    }
                    2000 + a
                } else {
                    if p[2].len() != 4 {
                        return None;
                    }
                    a
                };
                NaiveDate::from_ymd_opt(a, m, j)
            }
        }
    }
}

/// Profil d'import : numéros de colonnes **à partir de 0**.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfilCsv {
    pub separateur: char,
    pub entete: bool,
    pub format_date: FormatDate,
    /// Séparateur décimal des montants : `,` ou `.`.
    pub decimal: char,
    pub col_date: usize,
    pub col_valeur: Option<usize>,
    pub col_libelle: usize,
    /// Montant signé… ou bien, à défaut, colonnes débit et crédit.
    pub col_montant: Option<usize>,
    pub col_debit: Option<usize>,
    pub col_credit: Option<usize>,
    pub col_reference: Option<usize>,
    pub col_e2e: Option<usize>,
    pub col_contrepartie: Option<usize>,
}

impl ProfilCsv {
    pub fn valider(&self) -> Result<(), ErreurReleve> {
        if !matches!(self.separateur, ';' | ',' | '\t' | '|') {
            return Err(ErreurReleve::Profil("séparateur : ; , tabulation ou |"));
        }
        if !matches!(self.decimal, ',' | '.') {
            return Err(ErreurReleve::Profil("séparateur décimal : , ou ."));
        }
        if self.separateur == self.decimal {
            return Err(ErreurReleve::Profil("séparateur de colonnes et séparateur décimal identiques"));
        }
        if self.col_montant.is_none() && (self.col_debit.is_none() || self.col_credit.is_none()) {
            return Err(ErreurReleve::Profil("un montant signé, ou une colonne débit et une colonne crédit"));
        }
        if self.col_montant.is_some() && (self.col_debit.is_some() || self.col_credit.is_some()) {
            return Err(ErreurReleve::Profil("montant signé et débit / crédit sont exclusifs"));
        }
        let cols = self.colonnes_utilisees();
        if cols.iter().any(|c| *c > 60) {
            return Err(ErreurReleve::Profil("numéro de colonne trop grand"));
        }
        Ok(())
    }

    fn colonnes_utilisees(&self) -> Vec<usize> {
        let mut v = vec![self.col_date, self.col_libelle];
        v.extend([self.col_valeur, self.col_montant, self.col_debit, self.col_credit, self.col_reference, self.col_e2e, self.col_contrepartie].into_iter().flatten());
        v
    }
}

/// Découpe une ligne CSV (guillemets doublés acceptés). `None` si un guillemet reste ouvert.
fn decouper(ligne: &str, sep: char) -> Option<Vec<String>> {
    let mut champs = Vec::new();
    let mut cur = String::new();
    let mut dans = false;
    let mut it = ligne.chars().peekable();
    while let Some(c) = it.next() {
        if dans {
            if c == '"' {
                if it.peek() == Some(&'"') {
                    cur.push('"');
                    it.next();
                } else {
                    dans = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' && cur.is_empty() {
            dans = true;
        } else if c == sep {
            champs.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    if dans {
        return None;
    }
    champs.push(cur);
    Some(champs)
}

fn texte(c: &str, max: usize) -> String {
    c.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

pub fn lire(contenu: &str, p: &ProfilCsv) -> Result<ReleveLu, ErreurReleve> {
    p.valider()?;
    if contenu.len() > TAILLE_MAX {
        return Err(ErreurReleve::Taille);
    }
    let contenu = contenu.strip_prefix('\u{feff}').unwrap_or(contenu);
    let besoin = p.colonnes_utilisees().into_iter().max().unwrap_or(0) + 1;
    let mut lignes: Vec<LigneReleve> = Vec::new();
    let mut rang = 0i32;
    let mut entete_vue = !p.entete;
    for (i, brute) in contenu.lines().enumerate() {
        let n = i + 1;
        if brute.trim().is_empty() {
            continue;
        }
        if !entete_vue {
            entete_vue = true;
            continue;
        }
        let c = decouper(brute, p.separateur).ok_or(ErreurReleve::Ligne(n, "guillemet non fermé"))?;
        if c.len() < besoin {
            return Err(ErreurReleve::Ligne(n, "colonnes manquantes (fichier tronqué ?)"));
        }
        let jour = p.format_date.lire(&c[p.col_date]).ok_or(ErreurReleve::Ligne(n, "date illisible"))?;
        let valeur = match p.col_valeur {
            Some(k) if !c[k].trim().is_empty() => Some(p.format_date.lire(&c[k]).ok_or(ErreurReleve::Ligne(n, "date de valeur illisible"))?),
            _ => None,
        };
        let montant = if let Some(k) = p.col_montant {
            parse_montant(&c[k], p.decimal).ok_or(ErreurReleve::Ligne(n, "montant illisible"))?
        } else {
            let d = p.col_debit.expect("profil validé");
            let cr = p.col_credit.expect("profil validé");
            let debit = if c[d].trim().is_empty() { 0 } else { parse_montant(&c[d], p.decimal).ok_or(ErreurReleve::Ligne(n, "débit illisible"))?.abs() };
            let credit = if c[cr].trim().is_empty() { 0 } else { parse_montant(&c[cr], p.decimal).ok_or(ErreurReleve::Ligne(n, "crédit illisible"))?.abs() };
            if debit != 0 && credit != 0 {
                return Err(ErreurReleve::Ligne(n, "débit et crédit renseignés à la fois"));
            }
            credit - debit
        };
        if montant == 0 {
            return Err(ErreurReleve::Ligne(n, "montant nul"));
        }
        rang += 1;
        let opt = |k: Option<usize>, max: usize| k.map(|k| texte(&c[k], max)).filter(|t| !t.is_empty());
        lignes.push(LigneReleve {
            rang,
            date_operation: jour,
            date_valeur: valeur,
            montant_centimes: montant,
            libelle: texte(&c[p.col_libelle], 500),
            reference: opt(p.col_reference, 140),
            end_to_end_id: opt(p.col_e2e, 35).filter(|t| !t.eq_ignore_ascii_case("NOTPROVIDED")),
            contrepartie_nom: opt(p.col_contrepartie, 140),
            code_banque: None,
            retour: false,
            motif_retour: None,
        });
        if lignes.len() > LIGNES_MAX {
            return Err(ErreurReleve::Format("trop de lignes"));
        }
    }
    if lignes.is_empty() {
        return Err(ErreurReleve::Vide);
    }
    let du = lignes.iter().map(|l| l.date_operation).min().expect("au moins une ligne");
    let au = lignes.iter().map(|l| l.date_operation).max().expect("au moins une ligne");
    Ok(ReleveLu {
        format: FormatReleve::Csv,
        numero: None,
        compte_iban: None,
        du,
        au,
        solde_ouverture_centimes: None,
        solde_cloture_centimes: None,
        lignes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profil() -> ProfilCsv {
        ProfilCsv {
            separateur: ';',
            entete: true,
            format_date: FormatDate::JourMoisAnnee,
            decimal: ',',
            col_date: 0,
            col_valeur: Some(1),
            col_libelle: 2,
            col_montant: Some(3),
            col_debit: None,
            col_credit: None,
            col_reference: None,
            col_e2e: Some(4),
            col_contrepartie: None,
        }
    }

    #[test]
    fn montants_a_virgule_et_sens_signe() {
        let csv = "Date;Valeur;Libelle;Montant;E2E\n05/09/2026;05/09/2026;PRLV SCOLARITE;80,00;SDD-1\n30/09/2026;30/09/2026;\"FRAIS; TENUE\";-17,50;\n";
        let r = lire(csv, &profil()).unwrap();
        assert_eq!(r.lignes.len(), 2);
        assert_eq!(r.lignes[0].montant_centimes, 8000, "« 80,00 » est accepté");
        assert_eq!(r.lignes[0].end_to_end_id.as_deref(), Some("SDD-1"));
        assert_eq!(r.lignes[1].montant_centimes, -1750);
        assert_eq!(r.lignes[1].libelle, "FRAIS; TENUE");
        assert_eq!(r.du.to_string(), "2026-09-05");
    }

    #[test]
    fn debit_et_credit_en_deux_colonnes() {
        let mut p = profil();
        p.col_montant = None;
        p.col_debit = Some(3);
        p.col_credit = Some(4);
        p.col_e2e = None;
        let csv = "D;V;L;Debit;Credit\n01/10/2026;;X;;12,00\n02/10/2026;;Y;5,00;\n";
        let r = lire(csv, &p).unwrap();
        assert_eq!((r.lignes[0].montant_centimes, r.lignes[1].montant_centimes), (1200, -500));
        let double = "D;V;L;Debit;Credit\n01/10/2026;;X;1,00;2,00\n";
        assert!(lire(double, &p).is_err());
    }

    #[test]
    fn fichier_tronque_refuse_en_entier() {
        let csv = "Date;Valeur;Libelle;Montant;E2E\n05/09/2026;05/09/2026;A;80,00;SDD-1\n06/09/2026;06/09/2026;B";
        assert!(matches!(lire(csv, &profil()), Err(ErreurReleve::Ligne(3, _))));
        assert!(lire("Date;Valeur;Libelle;Montant;E2E\n", &profil()).is_err());
        assert!(lire("e\n32/13/2026;;A;1,00;\n", &profil()).is_err());
    }

    #[test]
    fn profil_incoherent_refuse() {
        let mut p = profil();
        p.decimal = ';';
        assert!(p.valider().is_err());
        let mut p = profil();
        p.col_montant = None;
        assert!(p.valider().is_err());
    }
}
