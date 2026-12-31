//! Modèle **pur** des grilles tarifaires (socle 24, lot F3) : libellés, cycle de vie, validations de
//! saisie, regroupements. Aucun appel réseau, aucun droit calculé : le serveur décide (droits
//! `facturation.*`, contrôles avant proposition, transitions). Les actions proposées ici ne servent
//! qu'à ne pas montrer des boutons sans objet ; le serveur refuse toute transition illégitime.
//! Montants en centimes entiers, taux en points de base, jamais de flottant.

use chrono::NaiveDate;
use ent_types::finances_auto::{ChoixDto, ChoixTarifsDto};
use ent_types::finances_grilles::{GrilleVersionDto, TarifGrilleDto};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Ce qu'on peut tenter sur une version selon son statut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions {
    pub modifier_tarifs: bool,
    pub proposer: bool,
    pub retour_brouillon: bool,
    pub voter: bool,
    pub mettre_en_vigueur: bool,
    pub corriger: bool,
    pub publier: bool,
    pub abandonner: bool,
}

pub fn actions_possibles(statut: &str) -> Actions {
    match statut {
        "brouillon" => Actions {
            modifier_tarifs: true,
            proposer: true,
            abandonner: true,
            ..Actions::default()
        },
        "proposee" => Actions {
            retour_brouillon: true,
            voter: true,
            abandonner: true,
            ..Actions::default()
        },
        "votee" => Actions {
            mettre_en_vigueur: true,
            abandonner: true,
            ..Actions::default()
        },
        "en_vigueur" => Actions {
            corriger: true,
            publier: true,
            ..Actions::default()
        },
        "close" => Actions {
            publier: true,
            ..Actions::default()
        },
        _ => Actions::default(),
    }
}

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "brouillon" => "Brouillon",
        "proposee" => "Proposée au vote",
        "votee" => "Votée",
        "en_vigueur" => "En vigueur",
        "close" => "Close",
        "abandonnee" => "Abandonnée",
        _ => "Statut inconnu",
    }
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "en_vigueur" => TonEtat::Ok,
        "proposee" | "votee" => TonEtat::Info,
        "brouillon" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "contribution_r442_48_1" => "Contribution des familles (R. 442-48-1)",
        "contribution_r442_48_2" => "Contribution des familles (R. 442-48-2)",
        "demi_pension" => "Demi-pension",
        "internat" => "Internat",
        "externat_surveille" => "Externat surveillé",
        "prestation_facultative" => "Prestation facultative",
        "sortie_voyage" => "Sortie ou voyage",
        "fournitures" => "Fournitures",
        "frais_dossier" => "Frais de dossier",
        "autre_motivee" => "Autre (motivée)",
        "non_qualifie" => "Non qualifié",
        _ => "Nature inconnue",
    }
}

/// « Titre de la version » : `2026-2027 · version 2 · Rentrée 2026`.
pub fn titre_version(v: &GrilleVersionDto) -> String {
    if v.libelle.trim().is_empty() {
        format!("{} · version {}", v.annee_scolaire, v.numero)
    } else {
        format!(
            "{} · version {} · {}",
            v.annee_scolaire, v.numero, v.libelle
        )
    }
}

/// `123456` → `1 234,56 €`.
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let abs = centimes.unsigned_abs();
    let entiers = (abs / 100).to_string();
    let mut groupes = String::new();
    for (i, c) in entiers.chars().enumerate() {
        if i > 0 && (entiers.len() - i).is_multiple_of(3) {
            groupes.push('\u{202F}');
        }
        groupes.push(c);
    }
    format!("{signe}{groupes},{:02}\u{a0}€", abs % 100)
}

/// Une ligne de l'éditeur de tranches, telle que saisie.
pub struct LigneTranche {
    pub code: String,
    pub libelle: String,
    pub min: String,
    pub max: String,
}

/// Lignes vides ignorées ; le zéro est permis comme borne basse. Le serveur juge les chevauchements.
pub fn lire_tranches(
    lignes: &[LigneTranche],
) -> Result<Vec<ent_web_api::finances_grilles::NouvelleTranche>, String> {
    let borne = |s: &str| -> Result<i64, String> {
        if matches!(s.trim(), "0" | "0,00" | "0.00") {
            return Ok(0);
        }
        centimes_depuis_saisie(s).map_err(str::to_string)
    };
    lignes
        .iter()
        .filter(|l| {
            ![&l.code, &l.libelle, &l.min, &l.max]
                .iter()
                .all(|s| s.trim().is_empty())
        })
        .map(|l| {
            Ok(ent_web_api::finances_grilles::NouvelleTranche {
                code: l.code.trim().to_uppercase(),
                libelle: l.libelle.trim().to_string(),
                qf_min_centimes: borne(&l.min)?,
                qf_max_centimes: (!l.max.trim().is_empty())
                    .then(|| borne(&l.max))
                    .transpose()?,
            })
        })
        .collect()
}

/// Saisie d'un montant en euros (`12`, `12,5`, `1 200,00`, `12.50`) → centimes, strictement positif.
pub fn centimes_depuis_saisie(s: &str) -> Result<i64, &'static str> {
    let propre: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '\u{202F}')
        .map(|c| if c == '.' { ',' } else { c })
        .collect();
    if propre.is_empty() {
        return Err("Montant obligatoire.");
    }
    let (e, d) = propre.split_once(',').unwrap_or((propre.as_str(), ""));
    if e.is_empty()
        || !e.chars().all(|c| c.is_ascii_digit())
        || d.len() > 2
        || !d.chars().all(|c| c.is_ascii_digit())
        || e.len() > 9
    {
        return Err("Montant invalide (exemple : 1 200,00).");
    }
    let centimes = e.parse::<i64>().map_err(|_| "Montant invalide.")? * 100
        + match d.len() {
            0 => 0,
            1 => d.parse::<i64>().map_err(|_| "Montant invalide.")? * 10,
            _ => d.parse::<i64>().map_err(|_| "Montant invalide.")?,
        };
    if centimes <= 0 {
        Err("Le montant doit être supérieur à zéro.")
    } else {
        Ok(centimes)
    }
}

/// `AAAA-AAAA` avec la seconde année égale à la première plus un.
pub fn annee_valide(s: &str) -> bool {
    let Some((a, b)) = s.trim().split_once('-') else {
        return false;
    };
    match (a.parse::<i32>(), b.parse::<i32>()) {
        (Ok(a), Ok(b)) => a.to_string().len() == 4 && b == a + 1,
        _ => false,
    }
}

pub fn lire_date(s: &str) -> Result<NaiveDate, &'static str> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| "Choisissez une date.")
}

/// Un texte obligatoire (motif, référence de délibération) : non vide, borné.
pub fn texte_obligatoire(s: &str, nom: &'static str) -> Result<String, String> {
    let t = s.trim();
    if t.is_empty() {
        Err(format!("{nom} obligatoire."))
    } else if t.chars().count() > 500 {
        Err(format!("{nom} trop long (500 caractères au plus)."))
    } else {
        Ok(t.to_string())
    }
}

/// Valeur facultative d'un champ de tarif : vide = absent.
pub fn optionnel(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Portée d'un tarif en une phrase : niveau, régime, quotient familial.
pub fn portee_tarif(t: &TarifGrilleDto) -> String {
    let mut p: Vec<String> = Vec::new();
    if let Some(n) = &t.niveau {
        p.push(format!("niveau {n}"));
    }
    if let Some(r) = &t.regime {
        p.push(format!("régime {r}"));
    }
    match (t.qf_min_centimes, t.qf_max_centimes) {
        (Some(a), Some(b)) => p.push(format!("QF de {} à {}", euros(a), euros(b))),
        (Some(a), None) => p.push(format!("QF à partir de {}", euros(a))),
        (None, Some(b)) => p.push(format!("QF jusqu'à {}", euros(b))),
        (None, None) => {}
    }
    match t.statut_apprenant.as_deref() {
        Some("apprenti") => p.push("apprentis".to_string()),
        Some("scolaire") => p.push("sous statut scolaire".to_string()),
        _ => {}
    }
    if p.is_empty() {
        "Tous élèves".to_string()
    } else {
        p.join(", ")
    }
}

/// Portée d'un tarif, avec le nom de la classe, de la formation et du site quand il en vise un.
pub fn portee_avec_noms(t: &TarifGrilleDto, choix: Option<&ChoixTarifsDto>) -> String {
    let nom = |id: Option<Uuid>, liste: fn(&ChoixTarifsDto) -> &Vec<ChoixDto>, quoi: &str| {
        id.map(|id| {
            choix
                .and_then(|c| liste(c).iter().find(|x| x.id == id))
                .map_or_else(
                    || format!("{quoi} désigné(e)"),
                    |x| format!("{quoi} {}", x.libelle),
                )
        })
    };
    let mut p: Vec<String> = [
        nom(t.classe_id, |c| &c.classes, "classe"),
        nom(t.mef_id, |c| &c.formations, "formation"),
        nom(t.site_id, |c| &c.sites, "site"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let reste = portee_tarif(t);
    if p.is_empty() {
        return reste;
    }
    if reste != "Tous élèves" {
        p.push(reste);
    }
    p.join(", ")
}

/// Tarifs regroupés par article (ordre d'apparition), pour un tableau lisible.
pub fn tarifs_par_article(tarifs: &[TarifGrilleDto]) -> Vec<(String, Vec<TarifGrilleDto>)> {
    let mut groupes: Vec<(String, Vec<TarifGrilleDto>)> = Vec::new();
    for t in tarifs {
        let cle = format!("{} — {}", t.article_code, t.article_libelle);
        match groupes.iter_mut().find(|(c, _)| *c == cle) {
            Some((_, v)) => v.push(t.clone()),
            None => groupes.push((cle, vec![t.clone()])),
        }
    }
    groupes
}

/// Adresse `data:` pour enregistrer un fichier reçu (CSV) : tout est encodé sauf `A-Za-z0-9-_.~`.
pub fn lien_telechargement(contenu: &str, type_mime: &str) -> String {
    let mut out = format!("data:{type_mime};charset=utf-8,");
    for b in contenu.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            autre => out.push_str(&format!("%{autre:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn tarif(code: &str, niveau: Option<&str>, montant: i64) -> TarifGrilleDto {
        TarifGrilleDto {
            id: Uuid::from_u128(montant as u128),
            grille_version_id: Uuid::from_u128(1),
            annee_scolaire: "2026-2027".into(),
            article_id: Uuid::from_u128(2),
            article_code: code.into(),
            article_libelle: "Libellé".into(),
            categorie: "scolarite".into(),
            niveau: niveau.map(Into::into),
            regime: None,
            classe_id: None,
            mef_id: None,
            site_id: None,
            statut_apprenant: None,
            qf_min_centimes: None,
            qf_max_centimes: None,
            montant_annuel_centimes: montant,
            tarif_par_defaut: false,
        }
    }

    #[test]
    fn cycle_de_vie_et_actions() {
        assert!(actions_possibles("brouillon").modifier_tarifs);
        assert!(actions_possibles("brouillon").proposer);
        assert!(!actions_possibles("proposee").modifier_tarifs);
        assert!(actions_possibles("proposee").voter);
        assert!(actions_possibles("votee").mettre_en_vigueur);
        assert!(actions_possibles("en_vigueur").corriger);
        assert!(actions_possibles("en_vigueur").publier);
        assert_eq!(actions_possibles("abandonnee"), Actions::default());
        assert_eq!(actions_possibles("inconnu"), Actions::default());
    }

    #[test]
    fn libelles() {
        for s in [
            "brouillon",
            "proposee",
            "votee",
            "en_vigueur",
            "close",
            "abandonnee",
        ] {
            assert_ne!(libelle_statut(s), "Statut inconnu");
        }
        assert_eq!(libelle_statut("x"), "Statut inconnu");
        assert_eq!(ton_statut("en_vigueur"), TonEtat::Ok);
        for n in ent_types::finances_grilles::NATURES_LEGALES {
            assert_ne!(libelle_nature(n), "Nature inconnue", "{n}");
        }
        assert_eq!(libelle_nature("non_qualifie"), "Non qualifié");
    }

    #[test]
    fn montants() {
        assert_eq!(euros(123456), "1\u{202F}234,56\u{a0}€");
        assert_eq!(euros(-5), "-0,05\u{a0}€");
        assert_eq!(centimes_depuis_saisie("1 200,00"), Ok(120_000));
        assert_eq!(centimes_depuis_saisie("12.5"), Ok(1250));
        assert_eq!(centimes_depuis_saisie("0,07"), Ok(7));
        assert!(centimes_depuis_saisie("").is_err());
        assert!(centimes_depuis_saisie("0").is_err());
        assert!(centimes_depuis_saisie("-3").is_err());
        assert!(centimes_depuis_saisie("1,234").is_err());
        assert!(centimes_depuis_saisie("abc").is_err());
    }

    #[test]
    fn annees_dates_textes() {
        assert!(annee_valide("2026-2027"));
        assert!(!annee_valide("2026-2028"));
        assert!(!annee_valide("26-27"));
        assert!(lire_date("2026-09-01").is_ok());
        assert!(lire_date("").is_err());
        assert!(texte_obligatoire("  ", "Motif").is_err());
        assert_eq!(
            texte_obligatoire(" CA du 3 juin ", "Référence").unwrap(),
            "CA du 3 juin"
        );
        assert!(texte_obligatoire(&"x".repeat(501), "Motif").is_err());
        assert_eq!(optionnel("  "), None);
        assert_eq!(optionnel(" 6e ").as_deref(), Some("6e"));
    }

    #[test]
    fn tarifs_regroupes_et_portee() {
        let ts = vec![
            tarif("SCOL", Some("6e"), 100),
            tarif("DP", None, 200),
            tarif("SCOL", Some("5e"), 300),
        ];
        let g = tarifs_par_article(&ts);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].1.len(), 2);
        assert_eq!(portee_tarif(&ts[0]), "niveau 6e");
        assert_eq!(portee_tarif(&ts[1]), "Tous élèves");
        let mut t = tarif("X", None, 1);
        t.qf_min_centimes = Some(0);
        t.qf_max_centimes = Some(50_000);
        assert!(portee_tarif(&t).starts_with("QF de 0,00"));
    }

    #[test]
    fn titre_et_telechargement() {
        let v = GrilleVersionDto {
            id: Uuid::from_u128(1),
            annee_scolaire: "2026-2027".into(),
            numero: 2,
            libelle: String::new(),
            statut: "brouillon".into(),
            remplace_id: None,
            motif: None,
            effet_retroactif: false,
            propose_le: None,
            vote_le: None,
            vote_reference: None,
            vote_document_id: None,
            en_vigueur_du: None,
            close_le: None,
            publiee_le: None,
            nb_tarifs: 0,
            nb_tranches: 0,
        };
        assert_eq!(titre_version(&v), "2026-2027 · version 2");
        let l = lien_telechargement("a;b é", "text/csv");
        assert!(l.starts_with("data:text/csv;charset=utf-8,"));
        assert!(l.contains("a%3Bb%20%C3%A9"));
    }
}

#[cfg(test)]
mod tests_tranches {
    use super::*;

    #[test]
    fn lignes_vides_ignorees_et_zero_permis() {
        let l = |c: &str, min: &str, max: &str| LigneTranche {
            code: c.into(),
            libelle: c.into(),
            min: min.into(),
            max: max.into(),
        };
        let t = lire_tranches(&[l("t1", "0", "500"), l("", "", ""), l("t2", "500", "")]).unwrap();
        assert_eq!(
            (
                t.len(),
                t[0].code.as_str(),
                t[0].qf_min_centimes,
                t[0].qf_max_centimes,
                t[1].qf_max_centimes
            ),
            (2, "T1", 0, Some(50_000), None)
        );
        assert!(lire_tranches(&[l("t1", "x", "")]).is_err());
    }
}
