//! Logique d'écran pure de la banque d'exercices (C10, côté professeur), testée en natif : transformer une saisie simple
//! (une ligne par choix) en corps de requête, et l'inverse pour modifier. Le serveur valide tout.

use ent_web_api::cahier_c10_types::{
    ChoixBody, CorrectionBody, CorrigeChoixBody, CorrigeQuestionBody, ExerciceDto, QuestionBody,
    QuestionDto, ReponseAttendueBody, TYPES_QUESTION,
};

use super::modele_c10::libelle_type;

/// Saisie d'une question telle qu'on la tape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SaisieQuestion {
    pub type_question: String,
    pub enonce: String,
    pub points: String,
    /// Voir [`aide_saisie`].
    pub reponses: String,
    /// Vrai/faux : « vrai » ou « faux ».
    pub vrai: String,
    pub tolerance: String,
    pub explication: String,
    pub facultative: bool,
    /// Réponse courte ou à trous : majuscules, puis accents, exigés.
    pub casse: bool,
    pub accents: bool,
}

pub fn question_vide() -> SaisieQuestion {
    SaisieQuestion {
        type_question: "choix_unique".into(),
        points: "1".into(),
        vrai: "vrai".into(),
        ..Default::default()
    }
}

pub fn options_types() -> Vec<(String, String)> {
    TYPES_QUESTION
        .iter()
        .map(|t| (t.to_string(), libelle_type(t).to_string()))
        .collect()
}

pub fn aide_saisie(type_question: &str) -> &'static str {
    match type_question {
        "choix_unique" | "choix_multiple" => {
            "Un choix par ligne ; mettez * devant chaque bonne réponse."
        }
        "vrai_faux" => "Indiquez ci-dessous la bonne réponse.",
        "courte" => "Une réponse acceptée par ligne.",
        "numerique" => "La valeur attendue (la tolérance se règle à part).",
        "association" => "Une paire par ligne : élément = élément associé.",
        "ordre" => "Les éléments, un par ligne, dans le bon ordre.",
        "trous" => {
            "Écrivez les trous [[1]], [[2]]… dans l'énoncé, puis une réponse par ligne : 1 = mot."
        }
        _ => "",
    }
}

/// Types où l'élève écrit un mot : les majuscules et les accents peuvent compter.
pub fn texte_saisi(type_question: &str) -> bool {
    matches!(type_question, "courte" | "trous")
}

fn nombre(t: &str, quoi: &str) -> Result<f64, String> {
    t.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{quoi} : saisissez un nombre."))
}

fn lignes(t: &str) -> Vec<&str> {
    t.lines().map(str::trim).filter(|l| !l.is_empty()).collect()
}

fn paire(l: &str, num: usize) -> Result<(&str, &str), String> {
    l.split_once('=')
        .map(|(a, b)| (a.trim(), b.trim()))
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
        .ok_or_else(|| format!("Question {num} : chaque ligne s'écrit « élément = réponse »."))
}

pub fn corps_question(s: &SaisieQuestion, num: usize) -> Result<QuestionBody, String> {
    if s.enonce.trim().is_empty() {
        return Err(format!("Question {num} : écrivez l'énoncé."));
    }
    let points = nombre(&s.points, &format!("Question {num}, points"))?;
    if points <= 0.0 {
        return Err(format!(
            "Question {num} : les points sont supérieurs à zéro."
        ));
    }
    let mut q = QuestionBody {
        type_question: s.type_question.clone(),
        enonce: s.enonce.trim().to_string(),
        points,
        explication: Some(s.explication.trim().to_string()).filter(|e| !e.is_empty()),
        facultative: s.facultative,
        choix: vec![],
        vrai: None,
        reponses: vec![],
        tolerance: None,
        casse: texte_saisi(&s.type_question) && s.casse,
        accents: texte_saisi(&s.type_question) && s.accents,
    };
    let l = lignes(&s.reponses);
    match s.type_question.as_str() {
        "choix_unique" | "choix_multiple" => {
            q.choix = l
                .iter()
                .map(|x| {
                    let (correct, libelle) = match x.strip_prefix('*') {
                        Some(r) => (true, r.trim()),
                        None => (false, *x),
                    };
                    ChoixBody {
                        libelle: libelle.to_string(),
                        correct,
                        apparie: None,
                    }
                })
                .collect();
            let bonnes = q.choix.iter().filter(|c| c.correct).count();
            if q.choix.len() < 2 {
                return Err(format!("Question {num} : proposez au moins deux choix."));
            }
            if bonnes == 0 || (s.type_question == "choix_unique" && bonnes != 1) {
                return Err(format!(
                    "Question {num} : marquez d'une * {}.",
                    if s.type_question == "choix_unique" {
                        "la seule bonne réponse"
                    } else {
                        "les bonnes réponses"
                    }
                ));
            }
        }
        "vrai_faux" => q.vrai = Some(s.vrai == "vrai"),
        "courte" => {
            if l.is_empty() {
                return Err(format!("Question {num} : donnez une réponse acceptée."));
            }
            q.reponses = l
                .iter()
                .map(|v| ReponseAttendueBody {
                    trou: 1,
                    valeur: v.to_string(),
                })
                .collect();
        }
        "numerique" => {
            let v = nombre(l.first().copied().unwrap_or(""), &format!("Question {num}"))?;
            q.reponses = vec![ReponseAttendueBody {
                trou: 1,
                valeur: v.to_string(),
            }];
            if !s.tolerance.trim().is_empty() {
                q.tolerance = Some(nombre(&s.tolerance, "Tolérance")?);
            }
        }
        "association" => {
            if l.len() < 2 {
                return Err(format!("Question {num} : au moins deux paires."));
            }
            q.choix = l
                .iter()
                .map(|x| {
                    paire(x, num).map(|(a, b)| ChoixBody {
                        libelle: a.to_string(),
                        correct: false,
                        apparie: Some(b.to_string()),
                    })
                })
                .collect::<Result<_, _>>()?;
        }
        "ordre" => {
            if l.len() < 2 {
                return Err(format!("Question {num} : au moins deux éléments."));
            }
            q.choix = l
                .iter()
                .map(|x| ChoixBody {
                    libelle: x.to_string(),
                    correct: false,
                    apparie: None,
                })
                .collect();
        }
        "trous" => {
            q.reponses = l
                .iter()
                .map(|x| {
                    let (n, v) = paire(x, num)?;
                    let trou = n.parse::<i16>().map_err(|_| {
                        format!("Question {num} : « {n} » n'est pas un numéro de trou.")
                    })?;
                    Ok(ReponseAttendueBody {
                        trou,
                        valeur: v.to_string(),
                    })
                })
                .collect::<Result<_, String>>()?;
            if q.reponses.is_empty() || !q.enonce.contains("[[1]]") {
                return Err(format!(
                    "Question {num} : écrivez [[1]] dans l'énoncé et sa réponse dessous."
                ));
            }
        }
        _ => return Err(format!("Question {num} : type inconnu.")),
    }
    Ok(q)
}

/// La saisie d'une question existante, pour la modifier.
pub fn saisie_de(q: &QuestionDto) -> SaisieQuestion {
    let mut choix = q.choix.clone();
    choix.sort_by_key(|c| c.ordre);
    let reponses = match q.type_question.as_str() {
        "choix_unique" | "choix_multiple" => choix
            .iter()
            .map(|c| format!("{}{}", if c.correct { "* " } else { "" }, c.libelle))
            .collect::<Vec<_>>()
            .join("\n"),
        "association" => choix
            .iter()
            .map(|c| format!("{} = {}", c.libelle, c.apparie.clone().unwrap_or_default()))
            .collect::<Vec<_>>()
            .join("\n"),
        "ordre" => choix
            .iter()
            .map(|c| c.libelle.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        "trous" => q
            .reponses
            .iter()
            .map(|r| format!("{} = {}", r.trou, r.valeur))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => q
            .reponses
            .iter()
            .map(|r| r.valeur.clone())
            .collect::<Vec<_>>()
            .join("\n"),
    };
    // Vrai/faux : le serveur rend deux choix « Vrai » / « Faux ».
    let vrai = choix
        .iter()
        .find(|c| c.correct)
        .map(|c| c.libelle.to_lowercase())
        .filter(|l| l == "faux")
        .map_or("vrai", |_| "faux");
    SaisieQuestion {
        type_question: q.type_question.clone(),
        enonce: q.enonce.clone(),
        points: q.points.to_string().replace('.', ","),
        reponses,
        vrai: vrai.to_string(),
        tolerance: q
            .tolerance
            .map(|t| t.to_string().replace('.', ","))
            .unwrap_or_default(),
        explication: q.explication.clone().unwrap_or_default(),
        facultative: q.facultative,
        casse: q.casse,
        accents: q.accents,
    }
}

/// Rectifier un corrigé faux (CC-64) sans changer les énoncés : les choix sont retrouvés par leur libellé ; l'ordre,
/// le type et le nombre de questions ne doivent pas changer (sinon, modifier l'exercice).
pub fn corps_correction(
    motif: &str,
    original: &ExerciceDto,
    saisies: &[SaisieQuestion],
) -> Result<CorrectionBody, String> {
    let motif = motif.trim();
    if motif.chars().count() < 3 {
        return Err("Indiquez le motif de la rectification.".to_string());
    }
    if original.questions.len() != saisies.len() {
        return Err("Pour rectifier, gardez le même nombre de questions.".to_string());
    }
    let mut origines = original.questions.clone();
    origines.sort_by_key(|q| q.ordre);
    let mut questions = Vec::new();
    for (i, (o, s)) in origines.iter().zip(saisies).enumerate() {
        if o.type_question != s.type_question {
            return Err(format!("Question {} : le type ne change pas.", i + 1));
        }
        if *s == saisie_de(o) {
            continue;
        }
        // Seul le corrigé se rectifie : le serveur ignorerait le reste sans le dire.
        let avant = saisie_de(o);
        if s.enonce.trim() != o.enonce.trim()
            || s.points.trim() != avant.points
            || s.facultative != o.facultative
        {
            return Err(format!(
                "Question {} : l'énoncé, les points et le caractère facultatif ne se rectifient pas ; enregistrez une nouvelle version.",
                i + 1
            ));
        }
        if o.type_question == "ordre" && lignes(&s.reponses) != lignes(&avant.reponses) {
            return Err(format!(
                "Question {} : l'ordre attendu ne se rectifie pas ; enregistrez une nouvelle version.",
                i + 1
            ));
        }
        let q = corps_question(s, i + 1)?;
        if o.type_question != "vrai_faux" && q.choix.len() != o.choix.len() {
            return Err(format!(
                "Question {} : le nombre de choix ne change pas.",
                i + 1
            ));
        }
        let choix = if o.type_question == "vrai_faux" || q.choix.is_empty() {
            vec![]
        } else {
            q.choix
                .iter()
                .map(|c| {
                    o.choix
                        .iter()
                        .find(|x| x.libelle == c.libelle)
                        .map(|x| CorrigeChoixBody {
                            choix_id: x.id,
                            correct: c.correct,
                            apparie: c.apparie.clone(),
                        })
                        .ok_or_else(|| {
                            format!("Question {} : le libellé des choix ne change pas.", i + 1)
                        })
                })
                .collect::<Result<Vec<_>, _>>()?
        };
        questions.push(CorrigeQuestionBody {
            question_id: o.id,
            choix,
            vrai: q.vrai,
            reponses: (!q.reponses.is_empty()).then_some(q.reponses),
            // Vidée, la tolérance redevient nulle et l'explication disparaît (absentes, le serveur garderait les anciennes).
            tolerance: q.tolerance.or(o.tolerance.map(|_| 0.0)),
            casse: Some(q.casse),
            accents: Some(q.accents),
            explication: Some(q.explication.unwrap_or_default()),
        });
    }
    if questions.is_empty() {
        return Err("Aucune réponse n'a changé.".to_string());
    }
    Ok(CorrectionBody {
        motif: motif.to_string(),
        questions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie(type_question: &str, reponses: &str) -> SaisieQuestion {
        SaisieQuestion {
            type_question: type_question.into(),
            enonce: "Énoncé [[1]]".into(),
            reponses: reponses.into(),
            ..question_vide()
        }
    }

    #[test]
    fn chaque_type_se_saisit_en_lignes() {
        let q = corps_question(&saisie("choix_unique", "* oui\nnon"), 1).unwrap();
        assert_eq!(q.choix.iter().filter(|c| c.correct).count(), 1);
        assert!(corps_question(&saisie("choix_unique", "* a\n* b"), 1).is_err());
        assert!(corps_question(&saisie("choix_multiple", "* a\n* b\nc"), 1).is_ok());
        let q = corps_question(&saisie("association", "chien = dog\nchat = cat"), 1).unwrap();
        assert_eq!(q.choix[1].apparie.as_deref(), Some("cat"));
        let q = corps_question(&saisie("trous", "1 = Paris"), 1).unwrap();
        assert_eq!(q.reponses[0].trou, 1);
        let q = corps_question(&saisie("numerique", "3,5"), 1).unwrap();
        assert_eq!(q.reponses[0].valeur, "3.5");
        assert!(corps_question(&saisie("courte", "  "), 1).is_err());
        assert!(corps_question(&saisie("ordre", "a\nb"), 1).is_ok());
    }

    fn exercice(q: QuestionDto) -> ExerciceDto {
        serde_json::from_value(serde_json::json!({
            "resume": {
                "id": uuid::Uuid::from_u128(1), "titre": "T", "matiere_id": null, "partage": "prive", "version": 1,
                "fige": true, "nb_questions": 1, "bareme": 1.0, "mien": true, "auteur": "A", "modifie_le": "2026-12-26T08:00:00Z"
            },
            "consigne": "", "tentatives_max": 1, "melange": false, "correction": "remise", "duree_limite_min": null,
            "racine_id": uuid::Uuid::from_u128(1), "parent_id": null, "copie_de_id": null, "version_corrige": 1,
            "nouvelle_version": false, "questions": [q]
        }))
        .unwrap()
    }

    fn question(type_question: &str) -> QuestionDto {
        serde_json::from_value(serde_json::json!({
            "id": uuid::Uuid::from_u128(2), "ordre": 1, "type_question": type_question, "enonce": "Capitale ?", "points": 1.0,
            "explication": "Voir la leçon", "facultative": false, "choix": [], "reponses": [{"trou": 1, "valeur": "Paris"}],
            "tolerance": null, "casse": true, "accents": true
        }))
        .unwrap()
    }

    #[test]
    fn modifier_garde_l_exigence_de_majuscules_et_d_accents() {
        let q = corps_question(&saisie_de(&question("courte")), 1).unwrap();
        assert!(q.casse && q.accents);
    }

    #[test]
    fn rectifier_ne_touche_que_le_corrige() {
        let o = exercice(question("courte"));
        let origine = saisie_de(&o.questions[0]);
        assert!(corps_correction("corrigé faux", &o, std::slice::from_ref(&origine)).is_err());
        let mut enonce = origine.clone();
        enonce.enonce = "Autre ?".into();
        assert!(corps_correction("corrigé faux", &o, &[enonce]).is_err());
        let mut s = origine;
        s.reponses = "Paris\nParis (France)".into();
        s.explication = String::new();
        let b = corps_correction("corrigé faux", &o, &[s]).unwrap();
        assert_eq!(b.questions[0].reponses.as_ref().unwrap().len(), 2);
        assert_eq!(b.questions[0].explication.as_deref(), Some(""));
        assert_eq!(b.questions[0].casse, Some(true));
    }
}
