//! Logique d'écran pure des réglages de notes : préparation des saisies et coefficient affiché.

use ent_types::evaluations::{
    ChoixNomDto, CoefLigneDto, CoefMatiereBody, CoefSousMatiereBody, CoefSousMatiereDto,
    CoefficientsDto, ReglesCalculDto,
};
use uuid::Uuid;

/// Cible choisie dans la liste : « n:<id> » (un niveau) ou « c:<id> » (une classe).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cible {
    Niveau(Uuid),
    Classe(Uuid),
}

pub fn lire_cible(valeur: &str) -> Option<Cible> {
    let (genre, id) = valeur.split_once(':')?;
    let id = id.parse().ok()?;
    match genre {
        "n" => Some(Cible::Niveau(id)),
        "c" => Some(Cible::Classe(id)),
        _ => None,
    }
}

pub fn options_cibles(d: &CoefficientsDto) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir…".to_string())];
    v.extend(
        d.niveaux
            .iter()
            .map(|n| (format!("n:{}", n.id), format!("Niveau {}", n.libelle))),
    );
    v.extend(d.classes.iter().map(|c| {
        (
            format!("c:{}", c.id),
            format!("Exception : classe {}", c.code),
        )
    }));
    v
}

/// Matières à proposer : pour une classe, celles qui lui sont enseignées ; sinon toutes.
pub fn matieres_de(d: &CoefficientsDto, cible: Cible) -> Vec<ChoixNomDto> {
    let enseignees = match cible {
        Cible::Classe(c) => d.classes.iter().find(|x| x.id == c).map(|x| &x.matieres),
        Cible::Niveau(_) => None,
    };
    d.matieres
        .iter()
        .filter(|m| enseignees.is_none_or(|e| e.is_empty() || e.contains(&m.id)))
        .cloned()
        .collect()
}

/// Coefficient qui s'applique à la cible : le sien (`propre`), sinon celui hérité, sinon 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Effectif {
    pub coef: f64,
    pub hors_moyenne: bool,
    pub propre: bool,
}

pub fn effectif(d: &CoefficientsDto, cible: Cible, matiere: Uuid) -> Effectif {
    let lignes = || d.lignes.iter().filter(move |l| l.matiere_id == matiere);
    let trouve = |f: &dyn Fn(&CoefLigneDto) -> bool| lignes().find(|l| f(l));
    // Du plus précis au plus général, comme le moteur : classe, formation, niveau, défaut.
    let (propre, herite) = match cible {
        Cible::Niveau(n) => (trouve(&|l| l.niveau_id == Some(n)), None),
        Cible::Classe(c) => {
            let classe = d.classes.iter().find(|x| x.id == c);
            let mef = classe.and_then(|x| x.mef_id);
            let niveau = classe.and_then(|x| x.niveau_id);
            (
                trouve(&|l| l.classe_id == Some(c)),
                trouve(&|l| mef.is_some() && l.mef_id == mef)
                    .or_else(|| trouve(&|l| niveau.is_some() && l.niveau_id == niveau)),
            )
        }
    };
    let defaut = trouve(&|l| l.classe_id.is_none() && l.mef_id.is_none() && l.niveau_id.is_none());
    match propre.or(herite).or(defaut) {
        Some(l) => Effectif {
            coef: l.coef,
            hors_moyenne: l.hors_moyenne_generale,
            propre: propre.is_some(),
        },
        None => Effectif {
            coef: 1.0,
            hors_moyenne: false,
            propre: false,
        },
    }
}

/// Poids des sous-matières : seuls les champs modifiés partent ; un champ vidé retire le coefficient.
pub fn preparer_sous_matieres(
    saisies: &[(CoefSousMatiereDto, String)],
) -> Result<Vec<CoefSousMatiereBody>, String> {
    let mut envois = Vec::new();
    for (lu, texte) in saisies {
        if texte.trim().is_empty() {
            if lu.coef.is_some() {
                envois.push(CoefSousMatiereBody {
                    matiere_id: lu.id,
                    retirer: true,
                    ..Default::default()
                });
            }
            continue;
        }
        let coef = lire_nombre(texte)
            .filter(|c| *c > 0.0 && *c <= 100.0)
            .ok_or_else(|| {
                format!(
                    "{} : le coefficient est un nombre entre 0 et 100 (0 exclu).",
                    lu.libelle
                )
            })?;
        if lu.coef != Some(coef) {
            envois.push(CoefSousMatiereBody {
                matiere_id: lu.id,
                coef,
                retirer: false,
            });
        }
    }
    Ok(envois)
}

/// « 1,5 » ou « 2 ».
pub fn texte_coef(c: f64) -> String {
    format!("{c}").replace('.', ",")
}

fn lire_nombre(texte: &str) -> Option<f64> {
    texte.trim().replace(',', ".").parse::<f64>().ok()
}

pub fn preparer_coefficient(
    cible: Cible,
    matiere: Uuid,
    texte: &str,
    hors_moyenne: bool,
) -> Result<CoefMatiereBody, String> {
    let coef = lire_nombre(texte)
        .filter(|c| *c > 0.0 && *c <= 100.0)
        .ok_or("Le coefficient est un nombre entre 0 et 100 (0 exclu).")?;
    Ok(CoefMatiereBody {
        coef,
        hors_moyenne_generale: Some(hors_moyenne),
        ..base(cible, matiere)
    })
}

pub fn retrait(cible: Cible, matiere: Uuid) -> CoefMatiereBody {
    CoefMatiereBody {
        retirer: true,
        ..base(cible, matiere)
    }
}

fn base(cible: Cible, matiere: Uuid) -> CoefMatiereBody {
    let (classe_id, niveau_id) = match cible {
        Cible::Classe(c) => (Some(c), None),
        Cible::Niveau(n) => (None, Some(n)),
    };
    CoefMatiereBody {
        classe_id,
        niveau_id,
        matiere_id: matiere,
        ..Default::default()
    }
}

/// Une ligne de l'écran telle que saisie.
pub struct SaisieLigne {
    pub matiere: ChoixNomDto,
    pub lu: Effectif,
    pub texte: String,
    pub hors_moyenne: bool,
    pub revenir: bool,
}

/// Les envois des seules lignes modifiées ; rien n'est envoyé si une saisie est refusée.
pub fn preparer_lignes(
    cible: Cible,
    lignes: &[SaisieLigne],
) -> Result<Vec<CoefMatiereBody>, String> {
    let mut envois = Vec::new();
    for l in lignes {
        if l.revenir {
            envois.push(retrait(cible, l.matiere.id));
        } else if l.texte.trim() != texte_coef(l.lu.coef) || l.hors_moyenne != l.lu.hors_moyenne {
            let corps = preparer_coefficient(cible, l.matiere.id, &l.texte, l.hors_moyenne)
                .map_err(|m| format!("{} : {m}", l.matiere.libelle))?;
            envois.push(corps);
        }
    }
    Ok(envois)
}

/// Valeurs du formulaire des règles de calcul.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaisieRegles {
    pub arrondi: String,
    pub non_rendu: String,
    pub bonus: String,
    pub bonus_seuil: String,
    pub generale: String,
    pub annuelle: String,
    pub arret_auto: bool,
}

impl SaisieRegles {
    pub fn depuis(r: &ReglesCalculDto) -> Self {
        let ou = |v: &Option<String>, d: &str| v.clone().unwrap_or_else(|| d.to_string());
        Self {
            arrondi: r.arrondi.clone(),
            non_rendu: ou(&r.non_rendu, "exclu"),
            bonus: ou(&r.bonus, "ignore"),
            bonus_seuil: texte_coef(r.bonus_seuil.unwrap_or(10.0)),
            generale: ou(&r.generale, "ponderee"),
            annuelle: ou(&r.annuelle, "moyenne_periodes"),
            arret_auto: r.arret_auto.unwrap_or(true),
        }
    }
}

pub fn preparer_regles(s: &SaisieRegles) -> Result<ReglesCalculDto, String> {
    let bonus_seuil = if s.bonus == "points_au_dessus" {
        Some(
            lire_nombre(&s.bonus_seuil)
                .filter(|v| *v >= 0.0)
                .ok_or("Indiquez à partir de quelle note les points comptent.")?,
        )
    } else {
        None
    };
    Ok(ReglesCalculDto {
        arrondi: s.arrondi.clone(),
        non_rendu: Some(s.non_rendu.clone()),
        bonus: Some(s.bonus.clone()),
        bonus_seuil,
        generale: Some(s.generale.clone()),
        annuelle: Some(s.annuelle.clone()),
        arret_auto: Some(s.arret_auto),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::evaluations::ChoixClasseDto;

    fn ligne(matiere: Uuid, classe: Option<Uuid>, niveau: Option<Uuid>, coef: f64) -> CoefLigneDto {
        CoefLigneDto {
            matiere_id: matiere,
            classe_id: classe,
            mef_id: None,
            niveau_id: niveau,
            coef,
            hors_moyenne_generale: false,
        }
    }

    #[test]
    fn la_classe_herite_du_niveau_sauf_exception() {
        let (m, n, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let mut d = CoefficientsDto {
            classes: vec![ChoixClasseDto {
                id: c,
                code: "4A".into(),
                mef_id: None,
                niveau_id: Some(n),
                matieres: vec![],
            }],
            ..Default::default()
        };
        let e = effectif(&d, Cible::Classe(c), m);
        assert_eq!((e.coef, e.propre), (1.0, false));
        d.lignes = vec![ligne(m, None, Some(n), 3.0)];
        let e = effectif(&d, Cible::Classe(c), m);
        assert_eq!((e.coef, e.propre), (3.0, false));
        assert!(effectif(&d, Cible::Niveau(n), m).propre);
        d.lignes.push(ligne(m, Some(c), None, 4.0));
        let e = effectif(&d, Cible::Classe(c), m);
        assert_eq!((e.coef, e.propre), (4.0, true));
    }

    #[test]
    fn seules_les_lignes_modifiees_partent() {
        let c = Cible::Niveau(Uuid::from_u128(2));
        let ligne = |texte: &str, revenir| SaisieLigne {
            matiere: ChoixNomDto {
                id: Uuid::from_u128(1),
                libelle: "Maths".into(),
            },
            lu: Effectif {
                coef: 1.5,
                hors_moyenne: false,
                propre: true,
            },
            texte: texte.into(),
            hors_moyenne: false,
            revenir,
        };
        assert!(preparer_lignes(c, &[ligne("1,5", false)])
            .unwrap()
            .is_empty());
        assert_eq!(
            preparer_lignes(c, &[ligne("2", false)]).unwrap()[0].coef,
            2.0
        );
        assert!(preparer_lignes(c, &[ligne("1,5", true)]).unwrap()[0].retirer);
        assert!(preparer_lignes(c, &[ligne("0", false)])
            .unwrap_err()
            .starts_with("Maths"));
    }

    #[test]
    fn les_saisies_sont_controlees() {
        let c = Cible::Niveau(Uuid::from_u128(2));
        let m = Uuid::from_u128(1);
        assert_eq!(preparer_coefficient(c, m, "1,5", false).unwrap().coef, 1.5);
        assert!(preparer_coefficient(c, m, "0", false).is_err());
        assert!(preparer_coefficient(c, m, "abc", false).is_err());
        assert!(retrait(c, m).retirer);
        assert_eq!(lire_cible(&format!("n:{}", Uuid::from_u128(2))), Some(c));
        assert_eq!(lire_cible(""), None);

        let mut s = SaisieRegles::depuis(&ReglesCalculDto {
            arrondi: "dixieme".into(),
            ..Default::default()
        });
        assert_eq!(preparer_regles(&s).unwrap().bonus_seuil, None);
        s.bonus = "points_au_dessus".into();
        assert_eq!(preparer_regles(&s).unwrap().bonus_seuil, Some(10.0));
        s.bonus_seuil = String::new();
        assert!(preparer_regles(&s).is_err());
    }

    #[test]
    fn un_champ_vide_retire_et_un_champ_intact_ne_part_pas() {
        let lu = |coef| CoefSousMatiereDto {
            id: Uuid::from_u128(7),
            libelle: "Oral".into(),
            matiere_libelle: "Anglais".into(),
            coef,
        };
        let saisies = vec![
            (lu(Some(2.0)), "2".to_string()),
            (lu(Some(2.0)), " ".to_string()),
            (lu(None), String::new()),
            (lu(None), "1,5".to_string()),
        ];
        let envois = preparer_sous_matieres(&saisies).expect("saisies");
        assert_eq!(envois.len(), 2);
        assert!(envois[0].retirer);
        assert_eq!(envois[1].coef, 1.5);
        assert!(preparer_sous_matieres(&[(lu(None), "0".to_string())]).is_err());
    }
}
