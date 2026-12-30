//! Socle 50, lot E50-4 : export ONDE (tableur versionné, en attendant la spécification d'import réservée aux
//! éditeurs [H]) — rendu CSV et contrôles de cohérence, sans base.

use crate::ine::normalize_ine;

pub const VERSION_FORMAT: &str = "scolia-onde-2";
pub const ENTETE: &str =
    "ine;nom;prenom;date_naissance;sexe;classe;niveaux;cycle;niveau_eleve;niveau_precedent";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneOndeEcole {
    pub ine: Option<String>,
    pub nom: String,
    pub prenom: String,
    /// `AAAA-MM-JJ` ou absente.
    pub date_naissance: Option<String>,
    pub sexe: Option<String>,
    pub classe: String,
    /// Codes de niveau de la classe (CE1, CE2…).
    pub niveaux: Vec<String>,
    pub cycle: Option<u8>,
    /// Niveau de l'élève : saisi, ou celui de la classe quand elle n'en a qu'un.
    pub niveau_eleve: Option<String>,
    /// Niveau de l'année précédente (passage de niveau), quand il est connu.
    pub niveau_precedent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anomalie {
    /// Rang de la ligne (à partir de 1).
    pub ligne: usize,
    pub code: &'static str,
}

/// Contrôles de cohérence avant export : un élève sans INE valide, sans date de naissance, sans sexe, ou dans une
/// classe sans niveau posé, est signalé (jamais exclu du fichier : la direction corrige à la source).
pub fn controler(lignes: &[LigneOndeEcole]) -> Vec<Anomalie> {
    let mut v = Vec::new();
    for (i, l) in lignes.iter().enumerate() {
        let n = i + 1;
        match l.ine.as_deref() {
            None | Some("") => v.push(Anomalie {
                ligne: n,
                code: "ine_absent",
            }),
            Some(x) if normalize_ine(x).is_err() => v.push(Anomalie {
                ligne: n,
                code: "ine_invalide",
            }),
            _ => {}
        }
        if l.date_naissance.is_none() {
            v.push(Anomalie {
                ligne: n,
                code: "date_naissance_absente",
            });
        }
        if l.sexe.is_none() {
            v.push(Anomalie {
                ligne: n,
                code: "sexe_absent",
            });
        }
        if l.niveaux.is_empty() {
            v.push(Anomalie {
                ligne: n,
                code: "niveau_absent",
            });
        } else if l.niveau_eleve.is_none() {
            v.push(Anomalie {
                ligne: n,
                code: "niveau_eleve_absent",
            });
        }
    }
    v
}

/// Échappement CSV (séparateur `;`) et neutralisation de l'injection de formule des tableurs.
pub fn champ(s: &str) -> String {
    let mut t = s.to_string();
    if matches!(t.chars().next(), Some('=' | '+' | '-' | '@' | '\t' | '\r')) {
        t.insert(0, '\'');
    }
    if t.contains(';') || t.contains('"') || t.contains('\n') || t.contains('\r') {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t
    }
}

pub fn rendre_csv(lignes: &[LigneOndeEcole]) -> String {
    let mut out = String::from(ENTETE);
    out.push('\n');
    for l in lignes {
        let cycle = l.cycle.map(|c| c.to_string()).unwrap_or_default();
        let cols = [
            champ(l.ine.as_deref().unwrap_or("")),
            champ(&l.nom),
            champ(&l.prenom),
            champ(l.date_naissance.as_deref().unwrap_or("")),
            champ(l.sexe.as_deref().unwrap_or("")),
            champ(&l.classe),
            champ(&l.niveaux.join("+")),
            cycle,
            champ(l.niveau_eleve.as_deref().unwrap_or("")),
            champ(l.niveau_precedent.as_deref().unwrap_or("")),
        ];
        out.push_str(&cols.join(";"));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(ine: Option<&str>) -> LigneOndeEcole {
        LigneOndeEcole {
            ine: ine.map(str::to_string),
            nom: "Durand".into(),
            prenom: "Léa".into(),
            date_naissance: Some("2018-04-02".into()),
            sexe: Some("F".into()),
            classe: "CE1-CE2".into(),
            niveaux: vec!["CE1".into(), "CE2".into()],
            cycle: Some(2),
            niveau_eleve: Some("CE2".into()),
            niveau_precedent: Some("CE1".into()),
        }
    }

    #[test]
    fn rendu_et_entete() {
        let csv = rendre_csv(&[l(Some("123456789AB"))]);
        assert_eq!(csv.lines().next().unwrap(), ENTETE);
        assert_eq!(
            csv.lines().nth(1).unwrap(),
            "123456789AB;Durand;Léa;2018-04-02;F;CE1-CE2;CE1+CE2;2;CE2;CE1"
        );
        assert_eq!(rendre_csv(&[]), format!("{ENTETE}\n"));
    }

    #[test]
    fn injection_et_echappement() {
        assert_eq!(champ("=1+1"), "'=1+1");
        assert_eq!(champ("a;b"), "\"a;b\"");
        assert_eq!(champ("dit \"x\""), "\"dit \"\"x\"\"\"");
        assert_eq!(champ("@cmd"), "'@cmd");
    }

    #[test]
    fn controles() {
        assert!(controler(&[l(Some("123456789AB"))]).is_empty());
        let mut sans = l(None);
        sans.date_naissance = None;
        sans.niveaux.clear();
        let codes: Vec<&str> = controler(&[l(Some("12")), sans])
            .iter()
            .map(|a| a.code)
            .collect();
        assert_eq!(
            codes,
            [
                "ine_invalide",
                "ine_absent",
                "date_naissance_absente",
                "niveau_absent"
            ]
        );
    }
}
