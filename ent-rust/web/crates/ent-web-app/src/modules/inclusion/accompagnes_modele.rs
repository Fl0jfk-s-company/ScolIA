//! Logique d'écran pure de « Mes accompagnés » (sans Leptos ni réseau). Les contrôles d'une note sont alignés sur le
//! serveur (`ent-db::inclusion_in4a`) : 1 à 600 points de code après trim ; le serveur refuse en plus toute note qui
//! nomme un trouble ou un diagnostic, et c'est lui qui juge (son message est affiché tel quel).

use ent_types::inclusion::{MonAccompagneDto, PlageDto, NOTE_ACCOMPAGNEMENT_MAX};

pub fn libelle_type(code: &str) -> &'static str {
    match code {
        "individuelle" => "Accompagnement individuel",
        "mutualisee" => "Accompagnement mutualisé",
        "collective" => "Accompagnement collectif",
        _ => "Accompagnement",
    }
}

pub fn libelle_nature_plage(code: &str) -> &'static str {
    match code {
        "cours" => "En cours",
        "pause_meridienne" => "Pause méridienne",
        _ => "Plage",
    }
}

/// Jour de 1 (lundi) à 7 (dimanche) ; toute autre valeur est dite telle quelle plutôt que devinée.
pub fn nom_jour(j: i16) -> &'static str {
    match j {
        1 => "Lundi",
        2 => "Mardi",
        3 => "Mercredi",
        4 => "Jeudi",
        5 => "Vendredi",
        6 => "Samedi",
        7 => "Dimanche",
        _ => "Jour inconnu",
    }
}

/// « Lundi, 08h00 à 10h00, en cours ».
pub fn phrase_plage(p: &PlageDto) -> String {
    format!(
        "{}, {} à {}, {}",
        nom_jour(p.jour_semaine),
        p.debut.format("%Hh%M"),
        p.fin.format("%Hh%M"),
        libelle_nature_plage(&p.nature).to_lowercase()
    )
}

/// Plages dans l'ordre de la semaine puis de l'heure.
pub fn plages_ordonnees(a: &MonAccompagneDto) -> Vec<&PlageDto> {
    let mut v: Vec<&PlageDto> = a.plages.iter().collect();
    v.sort_by_key(|p| (p.jour_semaine, p.debut));
    v
}

/// Accompagnés par nom puis prénom, sans tenir compte de la casse.
pub fn trier(liste: &[MonAccompagneDto]) -> Vec<&MonAccompagneDto> {
    let mut v: Vec<&MonAccompagneDto> = liste.iter().collect();
    v.sort_by_key(|a| (a.nom.trim().to_lowercase(), a.prenom.trim().to_lowercase()));
    v
}

pub fn nom_complet(a: &MonAccompagneDto) -> String {
    format!("{} {}", a.prenom.trim(), a.nom.trim())
        .trim()
        .to_string()
}

/// Nombre de points de code de la note telle qu'elle sera envoyée (après trim).
pub fn longueur_note(texte: &str) -> usize {
    texte.trim().chars().count()
}

pub fn compteur(texte: &str) -> String {
    format!(
        "{} / {} caractères",
        longueur_note(texte),
        NOTE_ACCOMPAGNEMENT_MAX
    )
}

/// Contrôle local de la note ; `Ok` renvoie le texte trimmé à envoyer.
pub fn verifier_note(texte: &str) -> Result<String, &'static str> {
    let t = texte.trim();
    match t.chars().count() {
        0 => Err("La note est vide."),
        n if n > NOTE_ACCOMPAGNEMENT_MAX => Err("La note dépasse 600 caractères."),
        _ => Ok(t.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;
    use uuid::Uuid;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    fn plage(nature: &str, j: i16, d: NaiveTime, f: NaiveTime) -> PlageDto {
        PlageDto {
            nature: nature.into(),
            jour_semaine: j,
            debut: d,
            fin: f,
        }
    }

    fn acc(nom: &str, prenom: &str) -> MonAccompagneDto {
        MonAccompagneDto {
            accompagnement_id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            nom: nom.into(),
            prenom: prenom.into(),
            type_accompagnement: "individuelle".into(),
            plages: vec![],
            mesures: vec![],
        }
    }

    #[test]
    fn libelles_connus_et_repli() {
        assert_eq!(libelle_type("mutualisee"), "Accompagnement mutualisé");
        assert_eq!(libelle_type("autre"), "Accompagnement");
        assert_eq!(libelle_nature_plage("pause_meridienne"), "Pause méridienne");
        assert_eq!(libelle_nature_plage("x"), "Plage");
        assert_eq!(nom_jour(7), "Dimanche");
        assert_eq!(nom_jour(0), "Jour inconnu");
    }

    #[test]
    fn phrase_et_ordre_des_plages() {
        let p = plage("cours", 1, t(8, 0), t(10, 5));
        assert_eq!(phrase_plage(&p), "Lundi, 08h00 à 10h05, en cours");
        let mut a = acc("A", "B");
        a.plages = vec![
            plage("cours", 3, t(9, 0), t(10, 0)),
            plage("pause_meridienne", 1, t(12, 0), t(13, 0)),
            plage("cours", 1, t(8, 0), t(9, 0)),
        ];
        let o: Vec<(i16, NaiveTime)> = plages_ordonnees(&a)
            .iter()
            .map(|p| (p.jour_semaine, p.debut))
            .collect();
        assert_eq!(o, vec![(1, t(8, 0)), (1, t(12, 0)), (3, t(9, 0))]);
    }

    #[test]
    fn tri_par_nom_sans_casse() {
        let l = vec![acc("weasley", "Ron"), acc("Granger", "Hermione")];
        assert_eq!(trier(&l)[0].nom, "Granger");
        assert_eq!(
            nom_complet(&acc(" Granger ", " Hermione ")),
            "Hermione Granger"
        );
    }

    #[test]
    fn note_bornes_en_points_de_code() {
        assert_eq!(verifier_note("   "), Err("La note est vide."));
        assert_eq!(verifier_note("  ok  "), Ok("ok".to_string()));
        // 600 points de code passent, même s'ils pèsent plus de 600 octets.
        assert!(verifier_note(&"é".repeat(600)).is_ok());
        assert_eq!(
            verifier_note(&"é".repeat(601)),
            Err("La note dépasse 600 caractères.")
        );
        // Les espaces autour ne comptent pas.
        assert!(verifier_note(&format!(" {} ", "a".repeat(600))).is_ok());
        assert_eq!(compteur(" ab "), "2 / 600 caractères");
    }
}
