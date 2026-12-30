//! Socle 50, lot E50-6 : liste remise à la commune, limitée par la convention.

use crate::ecole_onde::champ;

pub const VERSION_FORMAT: &str = "scolia-commune-1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneCommune {
    pub nom: String,
    pub prenom: String,
    pub classe: String,
    pub niveaux: Vec<String>,
    pub date_naissance: Option<String>,
    pub regime: Option<String>,
    /// Jours de cantine de la grille en cours (`lun mar jeu ven`).
    pub cantine: Option<String>,
    /// Activités périscolaires où l'élève est inscrit.
    pub periscolaire: Option<String>,
}

/// Rendu CSV (`;`) : les colonnes optionnelles n'existent que si la convention les prévoit, et alors seulement
/// avec leur valeur (jamais d'autre donnée sur l'enfant).
pub fn rendre_csv(
    lignes: &[LigneCommune],
    avec_naissance: bool,
    avec_regime: bool,
    avec_cantine: bool,
    avec_periscolaire: bool,
) -> String {
    let mut entete = vec!["nom", "prenom", "classe", "niveaux"];
    if avec_naissance {
        entete.push("date_naissance");
    }
    if avec_regime {
        entete.push("regime");
    }
    if avec_cantine {
        entete.push("cantine");
    }
    if avec_periscolaire {
        entete.push("periscolaire");
    }
    let mut out = entete.join(";");
    out.push('\n');
    for l in lignes {
        let mut cols = vec![
            champ(&l.nom),
            champ(&l.prenom),
            champ(&l.classe),
            champ(&l.niveaux.join("+")),
        ];
        if avec_naissance {
            cols.push(champ(l.date_naissance.as_deref().unwrap_or("")));
        }
        if avec_regime {
            cols.push(champ(l.regime.as_deref().unwrap_or("")));
        }
        if avec_cantine {
            cols.push(champ(l.cantine.as_deref().unwrap_or("")));
        }
        if avec_periscolaire {
            cols.push(champ(l.periscolaire.as_deref().unwrap_or("")));
        }
        out.push_str(&cols.join(";"));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> LigneCommune {
        LigneCommune {
            nom: "Durand".into(),
            prenom: "Léa".into(),
            classe: "CE1".into(),
            niveaux: vec!["CE1".into()],
            date_naissance: Some("2018-04-02".into()),
            regime: Some("dp".into()),
            cantine: Some("lun mar".into()),
            periscolaire: Some("Garderie du soir".into()),
        }
    }

    #[test]
    fn colonnes_limitees_par_la_convention() {
        assert_eq!(
            rendre_csv(&[l()], false, false, false, false),
            "nom;prenom;classe;niveaux\nDurand;Léa;CE1;CE1\n"
        );
        assert_eq!(
            rendre_csv(&[l()], true, false, false, false)
                .lines()
                .next()
                .unwrap(),
            "nom;prenom;classe;niveaux;date_naissance"
        );
        let tout = rendre_csv(&[l()], true, true, false, false);
        assert!(tout.ends_with("2018-04-02;dp\n"));
        assert!(!rendre_csv(&[l()], false, false, false, false).contains("2018"));
        assert!(
            rendre_csv(&[l()], false, false, true, true).ends_with("lun mar;Garderie du soir\n")
        );
    }
}
