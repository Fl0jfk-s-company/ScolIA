//! Logique d'écran pure du relevé expliqué de la famille et de l'élève (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : la publication, la moyenne et son explication (moteur du socle 21), le caractère
//! provisoire, le seuil d'effectif des statistiques, le lien « voir les notes » et l'exclusivité de la simulation sont
//! décidés par le serveur. L'écran met en forme les millièmes de point, prépare les corps et dit les états en mots
//! simples. **Des statistiques, jamais un classement** : aucun rang ni tri par valeur.

use ent_types::evaluations_v7::{
    controler_message_revision, controler_simulation, DemanderRevisionBody, ResultatReleveDto,
    SimulationBody, StatsFamilleDto, REVISION_MESSAGE_MAX,
};
use uuid::Uuid;

pub const MESSAGE_MAX: usize = REVISION_MESSAGE_MAX;

/// Millièmes de point → « 12,5 » (dixième, virgule française, arrondi au plus proche).
pub fn points(m: i64) -> String {
    let dixiemes = (m.abs() + 50) / 100;
    let t = format!("{},{}", dixiemes / 10, dixiemes % 10);
    if m < 0 && dixiemes != 0 {
        format!("−{t}")
    } else {
        t
    }
}

/// « 14,5 » ou « — » si aucune moyenne.
pub fn moyenne(m: Option<i64>) -> String {
    m.map_or_else(|| "—".to_string(), points)
}

/// « 13,0 / 20 » pour une note, ou le libellé court du statut (« Abs », « Disp », « NR »…).
pub fn texte_resultat(r: &ResultatReleveDto) -> String {
    match r.valeur_m {
        Some(v) => format!("{} / {}", points(v), points(r.bareme_m)),
        None if !r.abreviation.is_empty() => r.abreviation.clone(),
        None => "—".to_string(),
    }
}

/// Statistiques d'une évaluation en une phrase ; la médiane n'est dite que si le serveur l'envoie.
pub fn phrase_stats(s: &StatsFamilleDto) -> String {
    let mut t = format!(
        "Classe ({} élèves notés) : moyenne {}, de {} à {}",
        s.effectif,
        points(s.moyenne_m),
        points(s.min_m),
        points(s.max_m)
    );
    if let Some(m) = s.mediane_m {
        t.push_str(&format!(", médiane {}", points(m)));
    }
    t
}

pub fn libelle_etat_revision(code: &str) -> &'static str {
    match code {
        "ouverte" => "En attente de réponse",
        "repondue" => "Répondue",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

pub fn libelle_nature_rattrapage(code: &str) -> &'static str {
    match code {
        "rattrapage" => "Rattrapage",
        "remplacement" => "Évaluation de remplacement",
        _ => "À passer",
    }
}

pub fn libelle_categorie_glossaire(code: &str) -> &'static str {
    match code {
        "statut" => "Statuts d'un résultat",
        "mention" => "Mentions",
        "statistique" => "Statistiques",
        _ => "Autres",
    }
}

/// Lit un nombre de points saisi (« 12 », « 12,5 », « 12.5 ») en millièmes ; zéro admis (une note peut être 0),
/// 3 décimales au plus.
pub fn lire_points(texte: &str, quoi: &str) -> Result<i64, String> {
    let t = texte.trim().replace(',', ".");
    if t.is_empty() {
        return Err(format!("Indiquez {quoi}."));
    }
    let (entier, dec) = t.split_once('.').unwrap_or((&t, ""));
    if entier.is_empty()
        || !entier.chars().all(|c| c.is_ascii_digit())
        || !dec.chars().all(|c| c.is_ascii_digit())
        || dec.len() > 3
        || entier.len() > 4
    {
        return Err(format!("Écrivez {quoi} en points, par exemple 12 ou 12,5."));
    }
    let e: i64 = entier
        .parse()
        .map_err(|_| "Nombre illisible.".to_string())?;
    let mut d: i64 = if dec.is_empty() {
        0
    } else {
        dec.parse().map_err(|_| "Nombre illisible.".to_string())?
    };
    for _ in dec.len()..3 {
        d *= 10;
    }
    Ok(e * 1000 + d)
}

/// Demande de révision : un message tracé au professeur, pas un recours (le texte est borné comme au serveur).
pub fn corps_revision(
    eleve: Uuid,
    evaluation: Uuid,
    message: &str,
) -> Result<DemanderRevisionBody, String> {
    let m = controler_message_revision(message).map_err(|e| {
        let mut c = e.chars();
        c.next()
            .map(|p| p.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
            + "."
    })?;
    Ok(DemanderRevisionBody {
        eleve_id: eleve,
        evaluation_id: evaluation,
        message: m,
    })
}

/// Simulation : note imaginée, barème et coefficient lus en points ; les bornes sont celles du serveur.
pub fn corps_simulation(
    periode: Uuid,
    matiere: &str,
    note: &str,
    bareme: &str,
    coef: &str,
) -> Result<SimulationBody, String> {
    let matiere = Uuid::parse_str(matiere).map_err(|_| "Choisissez la matière.".to_string())?;
    let valeur_m = lire_points(note, "la note imaginée")?;
    let bareme_m = if bareme.trim().is_empty() {
        None
    } else {
        Some(lire_points(bareme, "le barème")?)
    };
    let coef_m = if coef.trim().is_empty() {
        None
    } else {
        Some(lire_points(coef, "le coefficient")?)
    };
    let b = SimulationBody {
        periode_id: periode,
        matiere_id: matiere,
        valeur_m,
        bareme_m,
        coef_m,
    };
    controler_simulation(&b).map_err(|e| {
        let mut c = e.chars();
        c.next()
            .map(|p| p.to_uppercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
            + "."
    })?;
    Ok(b)
}

/// Phrase d'écart d'une simulation (le signe seul ne suffit pas à un lecteur d'écran).
pub fn phrase_simulation(avant: Option<i64>, apres: Option<i64>, quoi: &str) -> String {
    match (avant, apres) {
        (Some(a), Some(b)) => format!("{quoi} : {} avant, {} après", points(a), points(b)),
        (None, Some(b)) => format!("{quoi} : {} (aucune moyenne avant)", points(b)),
        _ => format!("{quoi} : non calculable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn resultat(valeur_m: Option<i64>, abreviation: &str) -> ResultatReleveDto {
        ResultatReleveDto {
            evaluation_id: Uuid::nil(),
            titre: "DS".into(),
            date_eval: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            statut: "note".into(),
            abreviation: abreviation.into(),
            valeur_m,
            bareme_m: 20_000,
            coef_m: 1_000,
            commentaire: None,
            stats: None,
            revision_possible: true,
        }
    }

    #[test]
    fn points_a_la_francaise() {
        assert_eq!(points(12_500), "12,5");
        assert_eq!(points(9_950), "10,0");
        assert_eq!(points(0), "0,0");
        assert_eq!(points(-800), "−0,8");
        assert_eq!(moyenne(None), "—");
    }

    #[test]
    fn resultat_note_ou_statut() {
        assert_eq!(texte_resultat(&resultat(Some(13_000), "")), "13,0 / 20,0");
        assert_eq!(texte_resultat(&resultat(None, "Abs")), "Abs");
        assert_eq!(texte_resultat(&resultat(None, "")), "—");
    }

    #[test]
    fn mediane_dite_seulement_si_envoyee() {
        let s = StatsFamilleDto {
            effectif: 24,
            moyenne_m: 11_200,
            min_m: 4_000,
            max_m: 18_500,
            mediane_m: None,
        };
        assert!(!phrase_stats(&s).contains("médiane"));
        let s = StatsFamilleDto {
            mediane_m: Some(11_000),
            ..s
        };
        assert!(phrase_stats(&s).contains("médiane 11,0"));
    }

    #[test]
    fn lecture_de_points() {
        assert_eq!(lire_points("12,5", "la note"), Ok(12_500));
        assert_eq!(lire_points("0", "la note"), Ok(0));
        assert_eq!(lire_points("12.25", "la note"), Ok(12_250));
        assert!(lire_points("", "la note").is_err());
        assert!(lire_points("douze", "la note").is_err());
        assert!(lire_points("1,2345", "la note").is_err());
    }

    #[test]
    fn revision_bornee_comme_le_serveur() {
        let e = Uuid::nil();
        assert!(corps_revision(e, e, "ok").is_err());
        assert!(corps_revision(e, e, &"a".repeat(MESSAGE_MAX + 1)).is_err());
        assert_eq!(
            corps_revision(e, e, "  Un exercice oublié ?  ")
                .unwrap()
                .message,
            "Un exercice oublié ?"
        );
    }

    #[test]
    fn simulation_lue_puis_bornee() {
        let p = Uuid::nil();
        let m = Uuid::nil().to_string();
        let b = corps_simulation(p, &m, "14", "", "").unwrap();
        assert_eq!((b.valeur_m, b.bareme_m, b.coef_m), (14_000, None, None));
        assert!(corps_simulation(p, &m, "25", "", "").is_err());
        assert!(corps_simulation(p, "", "14", "", "").is_err());
        assert!(corps_simulation(p, &m, "8", "10", "0").is_err());
        assert!(phrase_simulation(Some(11_000), Some(12_000), "Matière")
            .contains("11,0 avant, 12,0 après"));
        assert!(phrase_simulation(None, None, "Matière").contains("non calculable"));
    }
}
