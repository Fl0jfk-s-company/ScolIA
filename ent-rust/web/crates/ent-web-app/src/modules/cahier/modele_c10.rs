//! Logique d'écran pure du lot C10 (exercices à correction automatique, **côté élève**) : sans Leptos ni réseau, testée en
//! natif. **Aucune règle de correction ici** : la correction, le moment où elle est servie (R-C31), le nombre de tentatives,
//! la durée accordée (majoration comprise, sans motif) et l'appareil qui a la main sont décidés par le serveur. Ce module
//! prépare les corps de réponse selon le type de question (contrat de `ent-db`) et formate ce que le serveur annonce.
//! Un score est une **proposition** (R-C20) : jamais présenté comme une note.

use ent_web_api::cahier_c10_types::{
    CorrectionQuestionDto, ElementBody, ElementDto, ExerciceEleveDto, QuestionSujetDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Libellé d'un type de question.
pub fn libelle_type(code: &str) -> &'static str {
    match code {
        "choix_unique" => "Choix unique",
        "choix_multiple" => "Choix multiple",
        "vrai_faux" => "Vrai ou faux",
        "courte" => "Réponse courte",
        "numerique" => "Réponse numérique",
        "association" => "Association",
        "ordre" => "Mise en ordre",
        "trous" => "Texte à trous",
        _ => "Question",
    }
}

/// Consigne d'aide propre au type (lue par le lecteur d'écran avant les choix).
pub fn aide_type(code: &str) -> &'static str {
    match code {
        "choix_unique" => "Une seule réponse est attendue.",
        "choix_multiple" => "Plusieurs réponses sont possibles.",
        "vrai_faux" => "Choisissez vrai ou faux.",
        "courte" => "Répondez en quelques mots.",
        "numerique" => "Répondez par un nombre (la virgule est acceptée).",
        "association" => "Associez chaque élément à une proposition.",
        "ordre" => "Donnez à chaque élément sa position (1 = premier).",
        "trous" => "Complétez chaque trou.",
        _ => "",
    }
}

/// Phrase sur le moment de la correction (mode du serveur).
pub fn phrase_correction(mode: &str) -> &'static str {
    match mode {
        "question" => "Correction après chaque question.",
        "remise" => "Correction à la remise.",
        "echeance" => "Correction après l'échéance du travail.",
        "jamais" => "Pas de correction détaillée : seul le score proposé s'affiche.",
        _ => "",
    }
}

/// Décimal à la française : « 7,5 » (deux décimales au plus, sans zéros inutiles).
pub fn nombre(x: f64) -> String {
    let arrondi = (x * 100.0).round() / 100.0;
    let mut s = format!("{arrondi:.2}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s.replace('.', ",")
}

/// « 7,5 sur 10 » : une proposition, jamais une note.
pub fn score_texte(score: f64, bareme: f64) -> String {
    format!("{} sur {}", nombre(score), nombre(bareme))
}

pub fn points_texte(points: f64) -> String {
    if (points - 1.0).abs() < f64::EPSILON {
        "1 point".to_string()
    } else {
        format!("{} points", nombre(points))
    }
}

/// Temps restant : « 12 min 05 s », « 45 s ».
pub fn minuteur(secondes: i64) -> String {
    let s = secondes.max(0);
    let (h, m, r) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h} h {m:02} min")
    } else if m > 0 {
        format!("{m} min {r:02} s")
    } else {
        format!("{r} s")
    }
}

/// Seuils où le minuteur est annoncé au lecteur d'écran (jamais à chaque seconde).
pub fn seuil_annonce(restantes: i64) -> bool {
    matches!(restantes, 600 | 300 | 60 | 30 | 10)
}

pub fn ton_minuteur(restantes: i64) -> TonEtat {
    if restantes <= 60 {
        TonEtat::Mal
    } else if restantes <= 300 {
        TonEtat::Avertissement
    } else {
        TonEtat::Neutre
    }
}

/// Ce que dit le bouton d'un exercice de la liste : (libellé, reprise ?).
pub fn action_exercice(e: &ExerciceEleveDto) -> Option<(&'static str, bool)> {
    if e.tentative_ouverte_id.is_some() {
        Some(("Reprendre", true))
    } else if e.peut_commencer {
        Some((
            if e.tentatives_faites > 0 {
                "Recommencer"
            } else {
                "Commencer"
            },
            false,
        ))
    } else {
        None
    }
}

/// Pourquoi on ne peut pas (re)commencer : dit en toutes lettres, jamais un bouton grisé muet.
pub fn raison_indisponible(e: &ExerciceEleveDto) -> &'static str {
    if e.tentatives_faites >= i32::from(e.tentatives_max) {
        "Vous avez utilisé toutes vos tentatives."
    } else {
        "Cet exercice n'est pas disponible pour le moment."
    }
}

pub fn phrase_tentatives(e: &ExerciceEleveDto) -> String {
    format!(
        "{} tentative{} sur {}",
        e.tentatives_faites,
        if e.tentatives_faites > 1 { "s" } else { "" },
        e.tentatives_max
    )
}

pub fn phrase_terminee_par(code: Option<&str>) -> &'static str {
    match code {
        Some("temps") => "Le temps est écoulé : vos réponses enregistrées ont été remises.",
        Some("echeance") => {
            "Le ramassage du travail est clos : vos réponses enregistrées ont été remises."
        }
        _ => "Vous avez remis cet exercice.",
    }
}

// ─────────────────────────── réponses : corps à envoyer selon le type ───────────────────────────

fn element(rang: i16, choix_id: Option<Uuid>, valeur: Option<String>) -> ElementBody {
    ElementBody {
        rang,
        choix_id,
        valeur,
    }
}

/// Choix unique, vrai/faux, choix multiple : un élément par choix retenu.
pub fn elements_choix(retenus: &[Uuid]) -> Vec<ElementBody> {
    retenus.iter().map(|c| element(1, Some(*c), None)).collect()
}

/// Réponse courte ou numérique : un élément de rang 1, rien si le champ est vide.
pub fn elements_texte(texte: &str) -> Vec<ElementBody> {
    let t = texte.trim();
    if t.is_empty() {
        Vec::new()
    } else {
        vec![element(1, None, Some(t.to_string()))]
    }
}

/// Texte à trous : un élément par trou renseigné (rang = numéro du trou).
pub fn elements_trous(valeurs: &[String]) -> Vec<ElementBody> {
    valeurs
        .iter()
        .enumerate()
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(i, v)| element(i as i16 + 1, None, Some(v.trim().to_string())))
        .collect()
}

/// Association : un élément par choix apparié (la proposition choisie).
pub fn elements_association(paires: &[(Uuid, String)]) -> Vec<ElementBody> {
    paires
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(c, v)| element(1, Some(*c), Some(v.clone())))
        .collect()
}

/// Mise en ordre : la position (1 à n) donnée à chaque élément ; des positions en double ne partent pas.
pub fn elements_ordre(positions: &[(Uuid, String)]) -> Result<Vec<ElementBody>, String> {
    let n = positions.len() as i16;
    let mut out: Vec<ElementBody> = Vec::new();
    for (c, p) in positions {
        if p.is_empty() {
            continue;
        }
        let rang: i16 = p.parse().map_err(|_| "Position illisible.".to_string())?;
        if !(1..=n).contains(&rang) {
            return Err(format!("Les positions vont de 1 à {n}."));
        }
        if out.iter().any(|e| e.rang == rang) {
            return Err(
                "Deux éléments ont la même position : chaque position ne sert qu'une fois.".into(),
            );
        }
        out.push(element(rang, Some(*c), None));
    }
    Ok(out)
}

/// Positions possibles d'une mise en ordre : (valeur, libellé), « — » en tête.
pub fn options_positions(n: usize) -> Vec<(String, String)> {
    std::iter::once((String::new(), "—".to_string()))
        .chain((1..=n).map(|i| (i.to_string(), i.to_string())))
        .collect()
}

// ─────────────────────────── réponses déjà enregistrées → état de départ ───────────────────────────

pub fn choix_initiaux(saisies: &[ElementDto]) -> Vec<Uuid> {
    saisies.iter().filter_map(|e| e.choix_id).collect()
}

pub fn texte_initial(saisies: &[ElementDto]) -> String {
    saisies
        .iter()
        .find_map(|e| e.valeur.clone())
        .unwrap_or_default()
}

pub fn trous_initiaux(nb: usize, saisies: &[ElementDto]) -> Vec<String> {
    let mut v = vec![String::new(); nb];
    for e in saisies {
        let i = usize::try_from(e.rang).unwrap_or(0);
        if (1..=nb).contains(&i) {
            v[i - 1] = e.valeur.clone().unwrap_or_default();
        }
    }
    v
}

/// Une entrée par choix de la question, dans l'ordre servi ; valeur vide = pas encore répondu.
pub fn paires_initiales(q: &QuestionSujetDto, saisies: &[ElementDto]) -> Vec<(Uuid, String)> {
    q.choix
        .iter()
        .map(|c| {
            let v = saisies
                .iter()
                .find(|e| e.choix_id == Some(c.id))
                .and_then(|e| e.valeur.clone())
                .unwrap_or_default();
            (c.id, v)
        })
        .collect()
}

pub fn positions_initiales(q: &QuestionSujetDto, saisies: &[ElementDto]) -> Vec<(Uuid, String)> {
    q.choix
        .iter()
        .map(|c| {
            let v = saisies
                .iter()
                .find(|e| e.choix_id == Some(c.id))
                .map(|e| e.rang.to_string())
                .unwrap_or_default();
            (c.id, v)
        })
        .collect()
}

/// Une question est-elle répondue (au moins un élément) ?
pub fn nb_repondues(questions: &[QuestionSujetDto], reponses: &[(Uuid, usize)]) -> usize {
    questions
        .iter()
        .filter(|q| reponses.iter().any(|(id, n)| *id == q.id && *n > 0))
        .count()
}

// ─────────────────────────── correction servie ───────────────────────────

fn libelle_choix(q: &QuestionSujetDto, id: Uuid) -> String {
    q.choix
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.libelle.clone())
        .unwrap_or_default()
}

/// Verdict d'une question : « Correct, 2 points. » / « Incorrect : 0 point. »
pub fn verdict(c: &CorrectionQuestionDto) -> String {
    if c.correcte {
        format!("Correct : {}.", points_texte(c.points))
    } else if c.points > 0.0 {
        format!("Partiellement correct : {}.", points_texte(c.points))
    } else {
        "Incorrect : 0 point.".to_string()
    }
}

pub fn ton_verdict(c: &CorrectionQuestionDto) -> TonEtat {
    if c.correcte {
        TonEtat::Ok
    } else if c.points > 0.0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Mal
    }
}

/// Le corrigé en phrases (seulement si le serveur l'a servi en entier : `complete`).
pub fn corrige_texte(q: &QuestionSujetDto, c: &CorrectionQuestionDto) -> Vec<String> {
    if !c.complete {
        return Vec::new();
    }
    let mut l = Vec::new();
    if !c.choix_corrects.is_empty() && q.type_question != "ordre" {
        let t: Vec<String> = c
            .choix_corrects
            .iter()
            .map(|id| libelle_choix(q, *id))
            .collect();
        l.push(format!("Bonne réponse : {}.", t.join(" ; ")));
    }
    if !c.appariements.is_empty() {
        let t: Vec<String> = c
            .appariements
            .iter()
            .map(|e| {
                format!(
                    "{} ↔ {}",
                    e.choix_id
                        .map(|id| libelle_choix(q, id))
                        .unwrap_or_default(),
                    e.valeur.clone().unwrap_or_default()
                )
            })
            .collect();
        l.push(format!("Associations attendues : {}.", t.join(" ; ")));
    }
    if !c.ordre_attendu.is_empty() {
        let t: Vec<String> = c
            .ordre_attendu
            .iter()
            .map(|id| libelle_choix(q, *id))
            .collect();
        l.push(format!("Ordre attendu : {}.", t.join(" → ")));
    }
    if !c.reponses_acceptees.is_empty() {
        let t: Vec<String> = c
            .reponses_acceptees
            .iter()
            .map(|r| {
                if q.type_question == "trous" {
                    format!("trou {} : {}", r.trou, r.valeur)
                } else {
                    r.valeur.clone()
                }
            })
            .collect();
        l.push(format!("Réponse acceptée : {}.", t.join(" ; ")));
    }
    if let Some(e) = c.explication.as_deref().filter(|e| !e.trim().is_empty()) {
        l.push(format!("Explication : {e}"));
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::cahier_c10_types::{ChoixSujetDto, ReponseAttendueDto};

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn question(type_question: &str, nb_choix: u128) -> QuestionSujetDto {
        QuestionSujetDto {
            id: id(100),
            rang: 1,
            type_question: type_question.into(),
            enonce: "Énoncé".into(),
            points: 2.0,
            choix: (1..=nb_choix)
                .map(|i| ChoixSujetDto {
                    id: id(i),
                    libelle: format!("Choix {i}"),
                })
                .collect(),
            propositions: vec![],
            nb_trous: 0,
        }
    }

    fn el(rang: i16, c: Option<u128>, v: Option<&str>) -> ElementDto {
        ElementDto {
            rang,
            choix_id: c.map(id),
            valeur: v.map(str::to_string),
        }
    }

    #[test]
    fn nombres_a_la_francaise() {
        assert_eq!(nombre(7.5), "7,5");
        assert_eq!(nombre(10.0), "10");
        assert_eq!(nombre(0.333), "0,33");
        assert_eq!(score_texte(7.5, 10.0), "7,5 sur 10");
        assert_eq!(points_texte(1.0), "1 point");
        assert_eq!(points_texte(2.5), "2,5 points");
    }

    #[test]
    fn minuteur_et_seuils() {
        assert_eq!(minuteur(725), "12 min 05 s");
        assert_eq!(minuteur(45), "45 s");
        assert_eq!(minuteur(3720), "1 h 02 min");
        assert_eq!(minuteur(-3), "0 s");
        assert!(seuil_annonce(300) && seuil_annonce(60) && !seuil_annonce(299));
        assert_eq!(ton_minuteur(61), TonEtat::Avertissement);
        assert_eq!(ton_minuteur(60), TonEtat::Mal);
        assert_eq!(ton_minuteur(900), TonEtat::Neutre);
    }

    #[test]
    fn corps_par_type() {
        assert!(elements_choix(&[]).is_empty());
        let e = elements_choix(&[id(1), id(2)]);
        assert_eq!(e.len(), 2);
        assert!(e.iter().all(|x| x.rang == 1 && x.valeur.is_none()));
        assert!(elements_texte("  ").is_empty());
        assert_eq!(
            elements_texte(" Paris ")[0].valeur.as_deref(),
            Some("Paris")
        );
        let t = elements_trous(&["a".into(), "".into(), " c ".into()]);
        assert_eq!(
            t.iter().map(|x| x.rang).collect::<Vec<_>>(),
            vec![1, 3],
            "le rang est le numéro du trou"
        );
        assert_eq!(t[1].valeur.as_deref(), Some("c"));
        let a = elements_association(&[(id(1), "X".into()), (id(2), String::new())]);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].choix_id, Some(id(1)));
    }

    #[test]
    fn ordre_refuse_les_positions_en_double_ou_hors_borne() {
        let ok = elements_ordre(&[(id(1), "2".into()), (id(2), "1".into()), (id(3), "".into())])
            .unwrap();
        assert_eq!(ok.len(), 2);
        assert!(elements_ordre(&[(id(1), "1".into()), (id(2), "1".into())])
            .unwrap_err()
            .contains("même position"));
        assert!(elements_ordre(&[(id(1), "3".into()), (id(2), "1".into())])
            .unwrap_err()
            .contains("de 1 à 2"));
        assert!(elements_ordre(&[(id(1), "x".into())]).is_err());
        assert_eq!(options_positions(3).len(), 4);
    }

    #[test]
    fn etat_de_depart_depuis_les_reponses_enregistrees() {
        let q = question("association", 2);
        let p = paires_initiales(&q, &[el(1, Some(2), Some("Rome"))]);
        assert_eq!(p, vec![(id(1), String::new()), (id(2), "Rome".to_string())]);
        let o = positions_initiales(
            &question("ordre", 3),
            &[el(2, Some(1), None), el(1, Some(3), None)],
        );
        assert_eq!(o[0].1, "2");
        assert_eq!(o[1].1, "");
        assert_eq!(o[2].1, "1");
        assert_eq!(
            trous_initiaux(3, &[el(2, None, Some("b")), el(9, None, Some("hors"))]),
            vec!["", "b", ""]
        );
        assert_eq!(texte_initial(&[el(1, None, Some("42"))]), "42");
        assert_eq!(
            choix_initiaux(&[el(1, Some(1), None), el(1, Some(2), None)]),
            vec![id(1), id(2)]
        );
    }

    #[test]
    fn compte_des_questions_repondues() {
        let qs = vec![question("courte", 0), {
            let mut q = question("courte", 0);
            q.id = id(101);
            q
        }];
        assert_eq!(nb_repondues(&qs, &[(id(100), 1), (id(101), 0)]), 1);
    }

    fn correction(correcte: bool, points: f64, complete: bool) -> CorrectionQuestionDto {
        CorrectionQuestionDto {
            question_id: id(100),
            correcte,
            points,
            choix_corrects: vec![id(2)],
            appariements: vec![],
            ordre_attendu: vec![],
            reponses_acceptees: vec![ReponseAttendueDto {
                trou: 1,
                valeur: "Paris".into(),
            }],
            explication: Some("Parce que.".into()),
            complete,
        }
    }

    #[test]
    fn verdicts() {
        assert_eq!(verdict(&correction(true, 2.0, true)), "Correct : 2 points.");
        assert_eq!(
            verdict(&correction(false, 1.0, true)),
            "Partiellement correct : 1 point."
        );
        assert_eq!(
            verdict(&correction(false, 0.0, true)),
            "Incorrect : 0 point."
        );
        assert_eq!(ton_verdict(&correction(true, 2.0, true)), TonEtat::Ok);
    }

    #[test]
    fn corrige_seulement_s_il_est_complet() {
        let q = question("choix_unique", 3);
        // Verdict seul (l'élève peut encore repasser l'exercice) : aucun corrigé à l'écran.
        assert!(corrige_texte(&q, &correction(false, 0.0, false)).is_empty());
        let t = corrige_texte(&q, &correction(false, 0.0, true));
        assert!(t[0].contains("Choix 2"), "{t:?}");
        assert!(t.iter().any(|l| l.contains("Paris")));
        assert!(t.iter().any(|l| l.starts_with("Explication")));
    }

    #[test]
    fn actions_de_la_liste() {
        let mut e = ExerciceEleveDto {
            exercice_id: id(1),
            ordre: 1,
            titre: "T".into(),
            consigne: String::new(),
            nb_questions: 3,
            bareme: 10.0,
            tentatives_max: 2,
            tentatives_faites: 0,
            duree_accordee_min: None,
            correction: "remise".into(),
            tentative_ouverte_id: None,
            dernier_score: None,
            peut_commencer: true,
        };
        assert_eq!(action_exercice(&e), Some(("Commencer", false)));
        e.tentatives_faites = 1;
        assert_eq!(action_exercice(&e), Some(("Recommencer", false)));
        e.tentative_ouverte_id = Some(id(9));
        assert_eq!(action_exercice(&e), Some(("Reprendre", true)));
        e.tentative_ouverte_id = None;
        e.tentatives_faites = 2;
        e.peut_commencer = false;
        assert_eq!(action_exercice(&e), None);
        assert!(raison_indisponible(&e).contains("toutes vos tentatives"));
        assert_eq!(phrase_tentatives(&e), "2 tentatives sur 2");
    }

    #[test]
    fn fin_par_le_temps() {
        assert!(phrase_terminee_par(Some("temps")).contains("temps est écoulé"));
        assert!(phrase_terminee_par(Some("echeance")).contains("clos"));
        assert!(phrase_terminee_par(None).contains("remis"));
    }
}
