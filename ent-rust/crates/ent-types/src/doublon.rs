//! Socle 28, lot MS7 : l'année de doublon. L'établissement dépose un tableau sorti de l'outil officiel ; ScolIA compare et montre ce
//! qui diffère. La lecture du tableau et la comparaison sont ici, sans base : testées à part.

use crate::evaluations_v6::normaliser;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `(code, titre, colonnes attendues)`.
pub const DOMAINES_DOUBLON: [(&str, &str, &str); 4] = [
    ("effectifs", "Effectifs par classe", "classe ; effectif"),
    (
        "absences",
        "Absences par élève",
        "INE (ou nom et prénom) ; demi-journées ; non justifiées",
    ),
    (
        "retards",
        "Retards par élève",
        "INE (ou nom et prénom) ; retards",
    ),
    (
        "moyennes",
        "Moyennes générales",
        "INE (ou nom et prénom) ; moyenne",
    ),
];

pub fn titre_domaine(code: &str) -> &'static str {
    DOMAINES_DOUBLON
        .iter()
        .find(|d| d.0 == code)
        .map_or("Comparaison", |d| d.1)
}

pub const NATURES_ECART: [(&str, &str); 5] = [
    ("scolia_plus", "ScolIA en compte plus"),
    ("officiel_plus", "L'outil officiel en compte plus"),
    ("differentes", "Valeurs différentes"),
    ("absent_scolia", "Absent de ScolIA"),
    ("absent_officiel", "Absent de l'outil officiel"),
];

pub fn libelle_ecart(nature: &str) -> &'static str {
    NATURES_ECART
        .iter()
        .find(|n| n.0 == nature)
        .map_or("Écart", |n| n.1)
}

pub fn libelle_indicateur(code: &str) -> &'static str {
    match code {
        "effectif" => "Effectif",
        "demi_journees" => "Demi-journées d'absence",
        "non_justifiees" => "Demi-journées non justifiées",
        "moyenne" => "Moyenne générale",
        "retards" => "Retards",
        _ => "Ligne non reconnue",
    }
}

/// Taille maximale d'un tableau déposé.
pub const TABLEAU_MAX: usize = 2 * 1024 * 1024;
/// Écarts gardés par dépôt : au-delà, le tableau est à revoir, pas à relire ligne à ligne.
pub const ECARTS_MAX: usize = 2000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeposerDoublon {
    pub domaine: String,
    pub periode_debut: NaiveDate,
    pub periode_fin: NaiveDate,
    /// Période de notes, pour les moyennes.
    #[serde(default)]
    pub periode_id: Option<Uuid>,
    /// Texte du tableau (CSV), lu puis oublié.
    pub tableau: String,
}

/// Un professeur compare ses propres notes : un de ses cours, une période. Rien n'est gardé (MSE-206).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComparerMesNotes {
    pub cours_id: Uuid,
    pub periode_id: Uuid,
    /// Texte du tableau (CSV), lu puis oublié.
    pub tableau: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MesNotesComparees {
    pub elements: i64,
    pub concordants: i64,
    pub ecarts: Vec<EcartMesNotes>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EcartMesNotes {
    pub eleve: String,
    pub valeur_scolia: Option<String>,
    pub valeur_officiel: Option<String>,
    pub nature: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepotVue {
    pub id: Uuid,
    pub domaine: String,
    pub periode_debut: NaiveDate,
    pub periode_fin: NaiveDate,
    pub semaine: NaiveDate,
    pub elements: i32,
    pub concordants: i32,
    pub ecarts_ouverts: i64,
    pub depose_le: DateTime<Utc>,
    pub depose_par: String,
}

impl DepotVue {
    /// Part concordante en pour cent, arrondie vers le bas : 100 % veut dire « aucun écart ».
    pub fn taux(&self) -> i32 {
        if self.elements == 0 {
            0
        } else {
            (i64::from(self.concordants) * 100 / i64::from(self.elements)) as i32
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DoublonVue {
    /// Dépôts, du plus récent au plus ancien.
    pub depots: Vec<DepotVue>,
    pub periodes: Vec<PeriodeDoublon>,
    /// Vrai : ScolIA prévient les familles des absences ; faux : c'est l'outil officiel.
    pub scolia_avise: bool,
    /// Régime du module « Appel et absences ».
    pub regime_absences: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeriodeDoublon {
    pub id: Uuid,
    pub libelle: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EcartVue {
    pub id: Uuid,
    /// Élève, classe, ou ce que le tableau disait.
    pub sujet: String,
    pub eleve_id: Option<Uuid>,
    pub indicateur: String,
    pub valeur_scolia: Option<String>,
    pub valeur_officiel: Option<String>,
    pub nature: String,
    pub etat: String,
    pub explication: Option<String>,
}

/// Traiter un écart : l'expliquer, le signaler à l'équipe ScolIA (sans nom d'élève), ou le rouvrir.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraiterEcart {
    /// `explique`, `signale` ou `ouvert`.
    pub etat: String,
    #[serde(default)]
    pub explication: Option<String>,
}

// ── Lecture du tableau ────────────────────────────────────────────────────────────────────────────────────────────────

/// Une ligne lue : qui, et les valeurs dans l'ordre des indicateurs du domaine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneOfficielle {
    pub ine: Option<String>,
    /// Classe, ou « Nom Prénom ».
    pub libelle: String,
    /// Valeurs entières (les moyennes en centièmes), dans l'ordre de `indicateurs`.
    pub valeurs: Vec<Option<i64>>,
}

pub fn indicateurs(domaine: &str) -> &'static [&'static str] {
    match domaine {
        "effectifs" => &["effectif"],
        "absences" => &["demi_journees", "non_justifiees"],
        "retards" => &["retards"],
        "moyennes" => &["moyenne"],
        _ => &[],
    }
}

/// Comparaison de noms : sans accents, sans casse, sans ponctuation, dans n'importe quel ordre.
pub fn cle_nom(s: &str) -> String {
    let n = normaliser(s);
    let mut mots: Vec<&str> = n.split_whitespace().collect();
    mots.sort_unstable();
    mots.join(" ")
}

fn cellules(ligne: &str, sep: char) -> Vec<String> {
    let mut v = Vec::new();
    let mut champ = String::new();
    let mut dans = false;
    let mut it = ligne.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if dans && it.peek() == Some(&'"') => {
                champ.push('"');
                it.next();
            }
            '"' => dans = !dans,
            c if c == sep && !dans => v.push(std::mem::take(&mut champ).trim().to_string()),
            c => champ.push(c),
        }
    }
    v.push(champ.trim().to_string());
    v
}

/// « 12,5 » en centièmes (1250). Vide, « NN », « Abs » : pas de valeur.
fn centiemes(v: &str) -> Result<Option<i64>, ()> {
    let v = v.replace(',', ".").replace(['\u{a0}', '\u{202f}', ' '], "");
    if v.is_empty() || v == "-" || v.chars().all(|c| c.is_alphabetic() || c == '.') {
        return Ok(None);
    }
    let (e, d) = v.split_once('.').unwrap_or((&v, ""));
    if e.is_empty()
        || e.len() > 6
        || d.len() > 4
        || !(e.bytes().chain(d.bytes())).all(|b| b.is_ascii_digit())
    {
        return Err(());
    }
    let mille = format!("{d:0<3}");
    let milliemes =
        e.parse::<i64>().map_err(|_| ())? * 1000 + mille[..3].parse::<i64>().map_err(|_| ())?;
    Ok(Some((milliemes + 5) / 10))
}

/// Lit le tableau de l'outil officiel. Les colonnes sont reconnues à leur titre, dans n'importe quel ordre ; une colonne en trop est
/// ignorée. L'erreur dit la ligne et ce qui manque, en clair.
pub fn lire_tableau(domaine: &str, texte: &str) -> Result<Vec<LigneOfficielle>, String> {
    if texte.len() > TABLEAU_MAX {
        return Err("Ce tableau est trop gros (2 Mo au plus).".into());
    }
    let texte = texte.strip_prefix('\u{feff}').unwrap_or(texte);
    let mut lignes = texte
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let (_, titre) = lignes.next().ok_or("Le tableau est vide.")?;
    let sep = [';', '\t', ',']
        .into_iter()
        .max_by_key(|s| titre.matches(*s).count())
        .unwrap_or(';');
    let titres: Vec<String> = cellules(titre, sep)
        .iter()
        .map(|t| normaliser(t).trim().to_string())
        .collect();
    let trouver = |noms: &[&str]| titres.iter().position(|t| noms.contains(&t.as_str()));
    let ine = trouver(&[
        "ine",
        "ine eleve",
        "numero national",
        "identifiant national",
        "n national",
    ]);
    let nom = trouver(&["nom", "nom de famille", "nom eleve", "nom de l eleve"]);
    let prenom = trouver(&["prenom", "prenoms", "prenom eleve", "prenom de l eleve"]);
    let eleve = trouver(&["eleve", "nom prenom", "nom et prenom", "nom prenom eleve"]);
    let classe = trouver(&["classe", "division", "libelle classe", "code classe"]);
    let valeurs: Vec<Option<usize>> = match domaine {
        "effectifs" => vec![trouver(&[
            "effectif",
            "effectifs",
            "nombre d eleves",
            "nb eleves",
            "eleves",
        ])],
        "absences" => vec![
            trouver(&[
                "demi journees",
                "demi journees d absence",
                "demi journees absence",
                "nb demi journees",
                "absences",
                "total",
            ]),
            trouver(&[
                "non justifiees",
                "demi journees non justifiees",
                "injustifiees",
                "non reglees",
                "non justifie",
            ]),
        ],
        "retards" => vec![trouver(&[
            "retards",
            "nb retards",
            "nombre de retards",
            "total retards",
            "total",
        ])],
        "moyennes" => vec![trouver(&[
            "moyenne",
            "moyenne generale",
            "moy",
            "moyenne eleve",
        ])],
        _ => return Err("Comparaison inconnue.".into()),
    };
    if valeurs[0].is_none() || (domaine == "effectifs" && classe.is_none()) {
        return Err(format!(
            "Colonnes attendues : {}.",
            DOMAINES_DOUBLON
                .iter()
                .find(|d| d.0 == domaine)
                .map_or("", |d| d.2)
        ));
    }
    if domaine != "effectifs"
        && ine.is_none()
        && eleve.is_none()
        && (nom.is_none() || prenom.is_none())
    {
        return Err("Il faut l'INE, ou le nom et le prénom, pour reconnaître les élèves.".into());
    }
    let mut out = Vec::new();
    for (i, l) in lignes {
        let c = cellules(l, sep);
        let lire = |p: Option<usize>| {
            p.and_then(|p| c.get(p))
                .map(String::as_str)
                .unwrap_or("")
                .trim()
        };
        let libelle = if domaine == "effectifs" {
            lire(classe).to_string()
        } else if eleve.is_some() {
            lire(eleve).to_string()
        } else {
            format!("{} {}", lire(nom), lire(prenom)).trim().to_string()
        };
        let ine = Some(lire(ine).to_uppercase()).filter(|x| !x.is_empty());
        if libelle.is_empty() && ine.is_none() {
            continue;
        }
        let mut v = Vec::with_capacity(valeurs.len());
        for p in &valeurs {
            let brut = centiemes(lire(*p))
                .map_err(|()| format!("Ligne {} : « {} » n'est pas un nombre.", i + 1, lire(*p)))?;
            v.push(match brut {
                Some(x) if domaine == "moyennes" => Some(x),
                Some(x) if x % 100 == 0 => Some(x / 100),
                Some(_) => return Err(format!("Ligne {} : un nombre entier est attendu.", i + 1)),
                None => None,
            });
        }
        out.push(LigneOfficielle {
            ine,
            libelle: libelle.chars().take(160).collect(),
            valeurs: v,
        });
    }
    if out.is_empty() {
        return Err("Aucune ligne sous les titres du tableau.".into());
    }
    if out.len() > 10_000 {
        return Err("Plus de 10 000 lignes : déposez une classe ou une période à la fois.".into());
    }
    Ok(out)
}

// ── Comparaison ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// Ce que ScolIA sait d'un sujet (classe ou élève).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneScolia {
    pub id: Uuid,
    pub ine: Option<String>,
    pub libelle: String,
    pub valeurs: Vec<Option<i64>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ecart {
    pub sujet: Option<Uuid>,
    pub libelle_officiel: Option<String>,
    pub indicateur: &'static str,
    pub scolia: Option<String>,
    pub officiel: Option<String>,
    pub nature: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comparaison {
    pub elements: usize,
    pub concordants: usize,
    pub ecarts: Vec<Ecart>,
}

/// Valeur lisible : « 12,50 » pour une moyenne, l'entier sinon.
pub fn valeur_lisible(indicateur: &str, v: i64) -> String {
    if indicateur == "moyenne" {
        format!("{},{:02}", v / 100, v % 100)
    } else {
        v.to_string()
    }
}

/// Compare les deux listes. Un sujet est reconnu à son INE, sinon à son nom s'il est seul à le porter ; deux homonymes ne sont jamais
/// rapprochés au hasard (R-MSE22). Un indicateur absent du tableau n'est pas comparé.
pub fn comparer(
    domaine: &str,
    scolia: &[LigneScolia],
    officiel: &[LigneOfficielle],
) -> Comparaison {
    use std::collections::{HashMap, HashSet};
    let ind = indicateurs(domaine);
    let mut par_ine: HashMap<&str, usize> = HashMap::new();
    let mut par_nom: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, l) in scolia.iter().enumerate() {
        if let Some(x) = l.ine.as_deref() {
            par_ine.insert(x, i);
        }
        par_nom.entry(cle_nom(&l.libelle)).or_default().push(i);
    }
    let colonnes: Vec<bool> = (0..ind.len())
        .map(|k| {
            officiel
                .iter()
                .any(|l| l.valeurs.get(k).copied().flatten().is_some())
        })
        .collect();
    let mut vus: HashSet<usize> = HashSet::new();
    let mut r = Comparaison::default();
    for o in officiel {
        let trouve = o
            .ine
            .as_deref()
            .and_then(|x| par_ine.get(x).copied())
            .or_else(
                || match par_nom.get(&cle_nom(&o.libelle)).map(Vec::as_slice) {
                    Some([seul]) => Some(*seul),
                    _ => None,
                },
            )
            .filter(|i| vus.insert(*i));
        r.elements += 1;
        let Some(i) = trouve else {
            r.ecarts.push(Ecart {
                sujet: None,
                libelle_officiel: Some(if o.libelle.is_empty() {
                    o.ine.clone().unwrap_or_default()
                } else {
                    o.libelle.clone()
                }),
                indicateur: "inconnu",
                scolia: None,
                officiel: None,
                nature: "absent_scolia",
            });
            continue;
        };
        let avant = r.ecarts.len();
        for (k, code) in ind.iter().enumerate().filter(|(k, _)| colonnes[*k]) {
            let (s, f) = (
                scolia[i].valeurs.get(k).copied().flatten(),
                o.valeurs.get(k).copied().flatten(),
            );
            // Aucune absence se dit « 0 » d'un côté et rien de l'autre.
            let (s, f) = if domaine == "moyennes" {
                (s, f)
            } else {
                (Some(s.unwrap_or(0)), Some(f.unwrap_or(0)))
            };
            if s == f {
                continue;
            }
            let nature = match (s, f) {
                (Some(_), None) => "scolia_plus",
                (None, Some(_)) => "officiel_plus",
                _ if domaine == "moyennes" => "differentes",
                (a, b) if a > b => "scolia_plus",
                _ => "officiel_plus",
            };
            r.ecarts.push(Ecart {
                sujet: Some(scolia[i].id),
                libelle_officiel: None,
                indicateur: code,
                scolia: s.map(|v| valeur_lisible(code, v)),
                officiel: f.map(|v| valeur_lisible(code, v)),
                nature,
            });
        }
        r.concordants += usize::from(r.ecarts.len() == avant);
    }
    // Ce que l'outil officiel ne connaît pas : un élève sans absence ou sans moyenne ici n'est pas un écart.
    for (i, l) in scolia.iter().enumerate().filter(|(i, _)| !vus.contains(i)) {
        let _ = i;
        let Some((k, v)) = l.valeurs.iter().enumerate().find_map(|(k, v)| {
            v.filter(|x| domaine == "moyennes" || *x > 0)
                .map(|v| (k, v))
        }) else {
            continue;
        };
        r.elements += 1;
        r.ecarts.push(Ecart {
            sujet: Some(l.id),
            libelle_officiel: None,
            indicateur: ind[k],
            scolia: Some(valeur_lisible(ind[k], v)),
            officiel: None,
            nature: "absent_officiel",
        });
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    fn s(nom: &str, ine: Option<&str>, v: &[Option<i64>]) -> LigneScolia {
        LigneScolia {
            id: Uuid::from_u128(N.fetch_add(1, std::sync::atomic::Ordering::Relaxed).into()),
            ine: ine.map(Into::into),
            libelle: nom.into(),
            valeurs: v.to_vec(),
        }
    }

    #[test]
    fn colonnes_reconnues_dans_le_desordre() {
        let l = lire_tableau("absences", "Prénom;Nom;Classe;Non justifiées;Demi-journées\nZoé;Lémery;2A;1;4\n\n\"Tom\";\"Du;Bois\";2A;;0\n").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(
            (l[0].libelle.as_str(), l[0].valeurs.clone()),
            ("Lémery Zoé", vec![Some(4), Some(1)])
        );
        assert_eq!(
            (l[1].libelle.as_str(), l[1].valeurs.clone()),
            ("Du;Bois Tom", vec![Some(0), None])
        );
    }

    #[test]
    fn un_tableau_mal_fait_dit_pourquoi() {
        assert!(lire_tableau("effectifs", "").is_err());
        assert!(lire_tableau("effectifs", "a;b\n1;2")
            .unwrap_err()
            .contains("classe ; effectif"));
        assert!(lire_tableau("moyennes", "Nom;Moyenne\nX;12")
            .unwrap_err()
            .contains("INE"));
        assert!(lire_tableau("effectifs", "Classe;Effectif\n2A;trente2")
            .unwrap_err()
            .starts_with("Ligne 2"));
        assert!(lire_tableau("effectifs", "Classe;Effectif\n2A;30,5").is_err());
        assert!(lire_tableau("effectifs", "Classe;Effectif\n").is_err());
        assert!(lire_tableau("paie", "a;b\n1;2").is_err());
    }

    #[test]
    fn moyennes_en_centiemes_et_non_notes() {
        let l = lire_tableau(
            "moyennes",
            "INE\tMoyenne générale\n0123A\t12,456\n0123B\tNN\n0123C\t8.5",
        )
        .unwrap();
        let v: Vec<_> = l.iter().map(|x| x.valeurs[0]).collect();
        assert_eq!(v, [Some(1246), None, Some(850)]);
    }

    #[test]
    fn effectifs_compares() {
        let ici = [
            s("Seconde A", None, &[Some(30)]),
            s("Seconde B", None, &[Some(28)]),
            s("Seconde C", None, &[Some(12)]),
        ];
        let la = lire_tableau(
            "effectifs",
            "Classe,Effectif\nSECONDE A,30\nseconde b,29\nTerminale,9",
        )
        .unwrap();
        let c = comparer("effectifs", &ici, &la);
        assert_eq!((c.elements, c.concordants), (4, 1));
        let natures: Vec<_> = c.ecarts.iter().map(|e| e.nature).collect();
        assert_eq!(
            natures,
            ["officiel_plus", "absent_scolia", "absent_officiel"]
        );
    }

    #[test]
    fn deux_homonymes_ne_sont_jamais_rapproches_au_hasard() {
        let ici = [
            s("Martin Léa", Some("1A"), &[Some(2), Some(0)]),
            s("Martin Léa", Some("2B"), &[Some(5), Some(0)]),
        ];
        let sans = lire_tableau("absences", "Nom;Prénom;Demi-journées\nMartin;Léa;2").unwrap();
        assert_eq!(
            comparer("absences", &ici, &sans).ecarts[0].nature,
            "absent_scolia"
        );
        let avec = lire_tableau("absences", "INE;Demi-journées\n2b;5\n1A;2").unwrap();
        let c = comparer("absences", &ici, &avec);
        assert_eq!((c.elements, c.concordants, c.ecarts.len()), (2, 2, 0));
    }

    #[test]
    fn sans_absence_des_deux_cotes_n_est_pas_un_ecart() {
        let ici = [
            s("Petit Ana", None, &[None, None]),
            s("Roux Max", None, &[None, None]),
        ];
        let la = lire_tableau(
            "absences",
            "Nom;Prénom;Demi-journées;Non justifiées\nPetit;Ana;0;0",
        )
        .unwrap();
        let c = comparer("absences", &ici, &la);
        assert_eq!((c.elements, c.concordants, c.ecarts.len()), (1, 1, 0));
    }

    #[test]
    fn moyenne_absente_d_un_cote() {
        let ici = [
            s("Petit Ana", None, &[Some(1250)]),
            s("Roux Max", None, &[None]),
        ];
        let la = lire_tableau(
            "moyennes",
            "Nom et prénom;Moyenne\nPetit Ana;12,5\nMax Roux;9",
        )
        .unwrap();
        let c = comparer("moyennes", &ici, &la);
        assert_eq!((c.concordants, c.ecarts.len()), (1, 1));
        assert_eq!(
            (c.ecarts[0].nature, c.ecarts[0].officiel.as_deref()),
            ("officiel_plus", Some("9,00"))
        );
    }

    #[test]
    fn les_retards_se_comptent_par_eleve() {
        let l = lire_tableau("retards", "INE;Nombre de retards\n1a;3\n2b;0").unwrap();
        let eleve = |ine: &str, n: i64| LigneScolia {
            id: Uuid::from_u128(n as u128 + 1),
            ine: Some(ine.to_string()),
            libelle: ine.to_string(),
            valeurs: vec![Some(n)],
        };
        let c = comparer("retards", &[eleve("1A", 1), eleve("2B", 0)], &l);
        assert_eq!((c.elements, c.concordants), (2, 1));
        assert_eq!(c.ecarts[0].nature, "officiel_plus");
    }
}
