//! Logique d'écran pure de « Mes élèves à aménagement » (sans Leptos ni réseau) : tri (non lus d'abord), filtre local,
//! libellés. Aucune règle de droit ici : le serveur décide de ce que la personne voit.

use ent_types::inclusion::EleveAmenageDto;

/// Clé de tri insensible à la casse : nom, puis prénom.
fn cle(e: &EleveAmenageDto) -> (String, String) {
    (e.nom.trim().to_lowercase(), e.prenom.trim().to_lowercase())
}

/// Non lus d'abord, puis par nom et prénom.
pub fn trier(liste: &[EleveAmenageDto]) -> Vec<&EleveAmenageDto> {
    let mut v: Vec<&EleveAmenageDto> = liste.iter().collect();
    v.sort_by(|a, b| a.lu.cmp(&b.lu).then_with(|| cle(a).cmp(&cle(b))));
    v
}

pub fn nb_non_lus(liste: &[EleveAmenageDto]) -> usize {
    liste.iter().filter(|e| !e.lu).count()
}

/// Filtre local : texte cherché dans le nom, le prénom et la classe (sans casse), et option « non lus seulement ».
pub fn filtrer<'a>(
    liste: &'a [EleveAmenageDto],
    texte: &str,
    non_lus_seulement: bool,
) -> Vec<&'a EleveAmenageDto> {
    let t = texte.trim().to_lowercase();
    trier(liste)
        .into_iter()
        .filter(|e| !non_lus_seulement || !e.lu)
        .filter(|e| {
            t.is_empty()
                || e.nom.to_lowercase().contains(&t)
                || e.prenom.to_lowercase().contains(&t)
                || e.classe
                    .as_deref()
                    .is_some_and(|c| c.to_lowercase().contains(&t))
        })
        .collect()
}

/// « Harry Potter » (prénom puis nom).
pub fn nom_complet(e: &EleveAmenageDto) -> String {
    format!("{} {}", e.prenom.trim(), e.nom.trim())
        .trim()
        .to_string()
}

pub fn libelle_lecture(lu: bool) -> &'static str {
    if lu {
        "Lu"
    } else {
        "À lire"
    }
}

/// Résumé du nombre de non lus, pour l'annonce vocale et l'en-tête de liste.
pub fn resume_non_lus(n: usize) -> String {
    match n {
        0 => "Toutes les mesures en vigueur sont lues.".to_string(),
        1 => "1 élève dont vous n'avez pas lu les mesures.".to_string(),
        n => format!("{n} élèves dont vous n'avez pas lu les mesures."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn e(id: u128, nom: &str, prenom: &str, classe: Option<&str>, lu: bool) -> EleveAmenageDto {
        EleveAmenageDto {
            eleve_id: Uuid::from_u128(id),
            nom: nom.into(),
            prenom: prenom.into(),
            classe: classe.map(Into::into),
            mesures: vec![],
            lu,
        }
    }

    fn jeu() -> Vec<EleveAmenageDto> {
        vec![
            e(1, "Weasley", "Ron", Some("5A"), true),
            e(2, "potter", "Harry", Some("5B"), false),
            e(3, "Granger", "Hermione", None, false),
            e(4, "Abbott", "Hannah", Some("5A"), true),
        ]
    }

    #[test]
    fn non_lus_d_abord_puis_ordre_alphabetique_sans_casse() {
        let j = jeu();
        let ids: Vec<u128> = trier(&j).iter().map(|x| x.eleve_id.as_u128()).collect();
        assert_eq!(ids, vec![3, 2, 4, 1]);
    }

    #[test]
    fn compte_des_non_lus_et_phrase() {
        let j = jeu();
        assert_eq!(nb_non_lus(&j), 2);
        assert_eq!(
            resume_non_lus(0),
            "Toutes les mesures en vigueur sont lues."
        );
        assert!(resume_non_lus(1).starts_with("1 élève "));
        assert!(resume_non_lus(2).starts_with("2 élèves "));
    }

    #[test]
    fn filtre_par_texte_sur_nom_prenom_et_classe() {
        let j = jeu();
        assert_eq!(filtrer(&j, "POTT", false).len(), 1);
        assert_eq!(filtrer(&j, "hermi", false).len(), 1);
        assert_eq!(filtrer(&j, " 5a ", false).len(), 2);
        assert_eq!(filtrer(&j, "", false).len(), 4);
        assert!(filtrer(&j, "zzz", false).is_empty());
    }

    #[test]
    fn filtre_non_lus_seulement() {
        let j = jeu();
        let l = filtrer(&j, "", true);
        assert_eq!(l.len(), 2);
        assert!(l.iter().all(|x| !x.lu));
        // Un élève sans classe n'est pas trouvé par une classe, jamais de panique.
        assert!(filtrer(&j, "5b", true).iter().all(|x| x.nom == "potter"));
    }

    #[test]
    fn noms_et_libelles() {
        assert_eq!(
            nom_complet(&e(1, " Weasley ", " Ron ", None, true)),
            "Ron Weasley"
        );
        assert_eq!(libelle_lecture(true), "Lu");
        assert_eq!(libelle_lecture(false), "À lire");
    }
}
