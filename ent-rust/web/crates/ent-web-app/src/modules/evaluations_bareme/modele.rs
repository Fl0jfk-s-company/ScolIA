//! Logique d'écran pure du barème détaillé (socle 21, V3f), sans Leptos ni réseau, testée en natif.
//!
//! Aucune règle métier ici : la note est la somme des points (le moteur la lit), la somme des maximums égale le
//! barème, un détail « périmé » n'est plus montré, la conversion exige un aperçu et son empreinte : tout cela vient du
//! serveur. L'écran convertit les saisies en millièmes de point, n'envoie que les lignes modifiées et refuse
//! seulement ce que le serveur refuserait (bornes, somme, ligne incomplète).

use ent_types::evaluations_v3f::{
    ApercuConversionDto, AppliquerConversionBody, BaremeDetailleDto, ConversionBody,
    DefinirBaremeBody, DetailEleveDto, DetailEleveSaisiDto, ExerciceDto, ExerciceSaisiDto,
    PointsExerciceDto, ReussiteExerciceDto, MAX_ELEVES_DETAILS, MAX_EXERCICES,
};
use uuid::Uuid;

pub const MAXIMUM_M: i64 = 1_000_000;
pub const LIBELLE_EXERCICE_MAX: usize = 160;
pub const MOTIF_MIN: usize = 3;
pub const MOTIF_MAX: usize = 500;

/// « 12 », « 12,5 », « 12.25 » → millièmes de point (3 décimales au plus, jamais négatif).
pub fn milliemes(texte: &str) -> Result<i64, String> {
    let t = texte.trim().replace(',', ".");
    if t.is_empty() {
        return Err("Saisissez un nombre de points.".to_string());
    }
    let (entier, decimales) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if entier.is_empty() && decimales.is_empty() {
        return Err("Ce nombre de points n'est pas valide.".to_string());
    }
    if !entier.chars().all(|c| c.is_ascii_digit()) || !decimales.chars().all(|c| c.is_ascii_digit())
    {
        return Err("Ce nombre de points n'est pas valide.".to_string());
    }
    if decimales.len() > 3 {
        return Err("Trois décimales au plus (le millième de point).".to_string());
    }
    let e: i64 = if entier.is_empty() {
        0
    } else {
        entier
            .parse()
            .map_err(|_| "Ce nombre de points est trop grand.".to_string())?
    };
    let d: i64 = format!("{decimales:0<3}").parse().unwrap_or(0);
    e.checked_mul(1000)
        .and_then(|v| v.checked_add(d))
        .ok_or_else(|| "Ce nombre de points est trop grand.".to_string())
}

/// Millièmes → « 2,5 » (zéros de fin retirés).
pub fn points_texte(m: i64) -> String {
    let signe = if m < 0 { "−" } else { "" };
    let a = m.abs();
    let (e, d) = (a / 1000, a % 1000);
    if d == 0 {
        format!("{signe}{e}")
    } else {
        let dec = format!("{d:03}");
        format!("{signe}{e},{}", dec.trim_end_matches('0'))
    }
}

/// Exercices à envoyer : libellés non vides (160 au plus), maximums de 0,001 à 1000, au plus 40, et leur somme égale
/// au barème (une liste vide retire le barème détaillé).
pub fn exercices_saisis(
    lignes: &[(String, String)],
    bareme_m: i64,
) -> Result<Vec<ExerciceSaisiDto>, String> {
    if lignes.len() > MAX_EXERCICES {
        return Err(format!(
            "Un barème détaillé compte {MAX_EXERCICES} exercices au plus."
        ));
    }
    let mut somme = 0i64;
    let mut sortie = Vec::with_capacity(lignes.len());
    for (i, (libelle, max)) in lignes.iter().enumerate() {
        let l = libelle.trim();
        if l.is_empty() || l.chars().count() > LIBELLE_EXERCICE_MAX {
            return Err(format!(
                "Exercice {} : un libellé de 1 à {LIBELLE_EXERCICE_MAX} caractères est obligatoire.",
                i + 1
            ));
        }
        let m = milliemes(max).map_err(|e| format!("Exercice {} : {e}", i + 1))?;
        if m <= 0 || m > MAXIMUM_M {
            return Err(format!(
                "Exercice {} : le maximum est entre 0,001 et 1000 points.",
                i + 1
            ));
        }
        somme += m;
        sortie.push(ExerciceSaisiDto {
            libelle: l.to_string(),
            maximum_m: m,
        });
    }
    if !sortie.is_empty() && somme != bareme_m {
        return Err(format!(
            "La somme des maximums ({}) doit égaler le barème de l'évaluation ({}).",
            points_texte(somme),
            points_texte(bareme_m)
        ));
    }
    Ok(sortie)
}

pub fn corps_bareme(
    version: i32,
    lignes: &[(String, String)],
    bareme_m: i64,
) -> Result<DefinirBaremeBody, String> {
    Ok(DefinirBaremeBody {
        version_attendue: version,
        exercices: exercices_saisis(lignes, bareme_m)?,
    })
}

/// Textes de départ d'une ligne de détail : un par exercice (vide si aucun point, jamais pour un exercice annulé).
pub fn textes_initiaux(l: &DetailEleveDto, exercices: &[ExerciceDto]) -> Vec<String> {
    exercices
        .iter()
        .enumerate()
        .map(|(i, x)| {
            if x.annule {
                String::new()
            } else {
                l.points_m
                    .get(i)
                    .copied()
                    .flatten()
                    .map(points_texte)
                    .unwrap_or_default()
            }
        })
        .collect()
}

/// Ligne à envoyer : `Ok(None)` si rien n'a changé ou si tout est vide, une erreur si la ligne est incomplète ou
/// dépasse un maximum (un exercice annulé ne se saisit pas). Le serveur reste juge.
pub fn ligne_detail(
    l: &DetailEleveDto,
    saisies: &[String],
    exercices: &[ExerciceDto],
    motif: &str,
) -> Result<Option<DetailEleveSaisiDto>, String> {
    let initiaux = textes_initiaux(l, exercices);
    let nom = format!("{} {}", l.prenom, l.nom);
    let actifs: Vec<usize> = exercices
        .iter()
        .enumerate()
        .filter(|(_, x)| !x.annule)
        .map(|(i, _)| i)
        .collect();
    let norm = |s: &str| s.trim().replace('.', ",");
    if actifs
        .iter()
        .all(|&i| norm(saisies.get(i).map_or("", String::as_str)) == norm(&initiaux[i]))
    {
        return Ok(None);
    }
    if actifs
        .iter()
        .all(|&i| saisies.get(i).is_none_or(|s| s.trim().is_empty()))
    {
        return Ok(None);
    }
    let mut points = Vec::with_capacity(actifs.len());
    for &i in &actifs {
        let s = saisies.get(i).map_or("", String::as_str);
        if s.trim().is_empty() {
            return Err(format!(
                "{nom} : complétez tous les exercices (ou videz toute la ligne)."
            ));
        }
        let m = milliemes(s).map_err(|e| format!("{nom}, {} : {e}", exercices[i].libelle))?;
        if m > exercices[i].maximum_m {
            return Err(format!(
                "{nom}, {} : {} points au plus.",
                exercices[i].libelle,
                points_texte(exercices[i].maximum_m)
            ));
        }
        points.push(PointsExerciceDto {
            exercice_id: exercices[i].id,
            points_m: m,
        });
    }
    let motif = motif.trim();
    Ok(Some(DetailEleveSaisiDto {
        eleve_id: l.eleve_id,
        points,
        version_attendue: l.version,
        motif: (!motif.is_empty()).then(|| motif.to_string()),
    }))
}

/// Total d'une ligne en cours de saisie, pour l'afficher à côté (la note, elle, vient du serveur).
pub fn total_saisi(saisies: &[String], exercices: &[ExerciceDto]) -> Option<i64> {
    let mut somme = 0i64;
    let mut vu = false;
    for (i, x) in exercices.iter().enumerate() {
        if x.annule {
            continue;
        }
        let s = saisies.get(i).map_or("", String::as_str);
        if s.trim().is_empty() {
            continue;
        }
        somme += milliemes(s).ok()?;
        vu = true;
    }
    vu.then_some(somme)
}

/// Lignes à envoyer pour tout le tableau : s'arrête à la première ligne invalide (message nommé).
pub fn lignes_a_envoyer(
    lignes: &[DetailEleveDto],
    saisies: &[Vec<String>],
    exercices: &[ExerciceDto],
    motif: &str,
) -> Result<Vec<DetailEleveSaisiDto>, String> {
    let mut sortie = Vec::new();
    for (l, s) in lignes.iter().zip(saisies.iter()) {
        if let Some(d) = ligne_detail(l, s, exercices, motif)? {
            sortie.push(d);
        }
    }
    if sortie.len() > MAX_ELEVES_DETAILS {
        return Err(format!(
            "Au plus {MAX_ELEVES_DETAILS} élèves par envoi : enregistrez en deux fois."
        ));
    }
    Ok(sortie)
}

/// Réussite d'un exercice, en phrase (sans nom ni rang).
pub fn phrase_reussite(r: &ReussiteExerciceDto, libelle: &str, maximum_m: i64) -> String {
    match r.moyenne_m {
        None => format!("{libelle} : aucun détail à jour."),
        Some(m) => format!(
            "{libelle} : moyenne {} sur {} ({} élève(s)). Répartition : {} sous le quart, {} du quart à la moitié, {} de la moitié aux trois quarts, {} à trois quarts et plus.",
            points_texte(m),
            points_texte(maximum_m),
            r.effectif,
            r.repartition[0],
            r.repartition[1],
            r.repartition[2],
            r.repartition[3]
        ),
    }
}

/// Phrase de cohérence du barème détaillé.
pub fn phrase_bareme(b: &BaremeDetailleDto) -> String {
    if b.exercices.is_empty() {
        return "Aucun barème détaillé : la note se saisit directement dans la grille.".to_string();
    }
    let coherent = if b.somme_maximums_m == b.bareme_m {
        "la somme des exercices égale le barème".to_string()
    } else {
        format!(
            "attention : la somme des exercices ({}) diffère du barème ({})",
            points_texte(b.somme_maximums_m),
            points_texte(b.bareme_m)
        )
    };
    format!(
        "Barème sur {} ; {coherent}. {} détail(s) à jour, {} périmé(s).",
        points_texte(b.bareme_m),
        b.nb_details_a_jour,
        b.nb_details_perimes
    )
}

/// Demande de conversion : un nouveau barème **ou** un exercice à annuler, jamais les deux ni aucun.
pub fn corps_conversion(
    version: i32,
    nouveau_bareme: &str,
    exercice: &str,
) -> Result<ConversionBody, String> {
    let nb = nouveau_bareme.trim();
    let ex = exercice.trim();
    match (nb.is_empty(), ex.is_empty()) {
        (true, true) => Err("Choisissez un nouveau barème ou un exercice à annuler.".to_string()),
        (false, false) => {
            Err("Un nouveau barème et l'annulation d'un exercice ne se combinent pas.".to_string())
        }
        (false, true) => {
            let m = milliemes(nb)?;
            if m <= 0 || m > MAXIMUM_M {
                return Err("Le barème est entre 0,001 et 1000 points.".to_string());
            }
            Ok(ConversionBody {
                version_attendue: version,
                nouveau_bareme_m: Some(m),
                annuler_exercice_id: None,
            })
        }
        (true, false) => Ok(ConversionBody {
            version_attendue: version,
            nouveau_bareme_m: None,
            annuler_exercice_id: Some(
                Uuid::parse_str(ex).map_err(|_| "Exercice inconnu.".to_string())?,
            ),
        }),
    }
}

/// Confirmation : la même demande que l'aperçu, son empreinte et un motif de 3 à 500 caractères.
pub fn corps_application(
    demande: &ConversionBody,
    apercu: &ApercuConversionDto,
    motif: &str,
) -> Result<AppliquerConversionBody, String> {
    let m = motif.trim();
    let n = m.chars().count();
    if !(MOTIF_MIN..=MOTIF_MAX).contains(&n) {
        return Err(format!(
            "Le motif doit faire entre {MOTIF_MIN} et {MOTIF_MAX} caractères."
        ));
    }
    Ok(AppliquerConversionBody {
        version_attendue: demande.version_attendue,
        nouveau_bareme_m: demande.nouveau_bareme_m,
        annuler_exercice_id: demande.annuler_exercice_id,
        empreinte: apercu.empreinte.clone(),
        motif: m.to_string(),
    })
}

pub fn phrase_apercu(a: &ApercuConversionDto) -> String {
    let mut p = format!(
        "Le barème passe de {} à {} ; {} note(s) seraient converties.",
        points_texte(a.bareme_avant_m),
        points_texte(a.bareme_apres_m),
        a.lignes.len()
    );
    if a.nb_non_convertibles > 0 {
        p.push_str(&format!(
            " {} élève(s) notés ne peuvent pas être convertis (période arrêtée sans droit de correction, ou élève protégé).",
            a.nb_non_convertibles
        ));
    }
    if a.publiee {
        p.push_str(" L'évaluation est publiée : les familles verront les nouvelles notes.");
    }
    p
}

pub fn libelle_source(source: &str) -> &'static str {
    match source {
        "detail" => "somme des exercices restants",
        "proportion" => "règle de trois",
        _ => "calcul du serveur",
    }
}

/// Une évaluation se détaille si elle est ouverte (le serveur refuse les autres).
pub fn detaillable(etat: &str) -> bool {
    etat == "ouverte"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La grille des notes désigne une période de l'année ; un identifiant de période de notes répond 404.
    #[test]
    fn la_page_lit_les_periodes_de_l_annee() {
        let source = include_str!("mod.rs");
        assert!(source.contains("periodes_notes_annee()"));
        assert!(!source.contains("periodes_notes()"));
    }

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn exercice(n: u128, max: i64, annule: bool) -> ExerciceDto {
        ExerciceDto {
            id: id(n),
            ordre: n as i16,
            libelle: format!("Ex {n}"),
            maximum_m: max,
            annule,
        }
    }

    fn eleve(points: Vec<Option<i64>>, version: Option<i32>) -> DetailEleveDto {
        DetailEleveDto {
            eleve_id: id(50),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            statut: version.map(|_| "note".to_string()),
            note_m: None,
            version,
            points_m: points,
            a_jour: true,
        }
    }

    #[test]
    fn les_points_se_convertissent_en_milliemes() {
        assert_eq!(milliemes("12"), Ok(12_000));
        assert_eq!(milliemes("12,5"), Ok(12_500));
        assert_eq!(milliemes(" 0.25 "), Ok(250));
        assert_eq!(milliemes("1,125"), Ok(1_125));
        assert_eq!(milliemes(",5"), Ok(500));
        for mauvais in ["", " ", "a", "-1", "1,1234", "1,2,3", "1e3", "."] {
            assert!(milliemes(mauvais).is_err(), "{mauvais}");
        }
    }

    #[test]
    fn les_points_s_affichent_sans_zeros_inutiles() {
        assert_eq!(points_texte(2_500), "2,5");
        assert_eq!(points_texte(3_000), "3");
        assert_eq!(points_texte(1_125), "1,125");
        assert_eq!(points_texte(20), "0,02");
        assert_eq!(points_texte(-500), "−0,5");
        for m in [0, 1, 20, 500, 12_345, 1_000_000] {
            assert_eq!(milliemes(&points_texte(m)), Ok(m));
        }
    }

    #[test]
    fn le_bareme_exige_une_somme_egale() {
        let l = |a: &str, b: &str| (a.to_string(), b.to_string());
        let ok = exercices_saisis(&[l("Ex 1", "12"), l("Ex 2", "8")], 20_000).unwrap();
        assert_eq!(ok.len(), 2);
        assert!(exercices_saisis(&[l("Ex 1", "12"), l("Ex 2", "7")], 20_000)
            .unwrap_err()
            .contains("doit égaler"));
        assert!(exercices_saisis(&[l(" ", "20")], 20_000).is_err());
        assert!(exercices_saisis(&[l("Ex", "0")], 20_000).is_err());
        assert!(exercices_saisis(&[l("Ex", "1001")], 1_001_000).is_err());
        assert!(exercices_saisis(&[l(&"x".repeat(161), "20")], 20_000).is_err());
        assert!(exercices_saisis(&[l("Ex", "abc")], 20_000)
            .unwrap_err()
            .starts_with("Exercice 1"));
        assert_eq!(exercices_saisis(&[], 20_000), Ok(vec![]));
        let trop: Vec<_> = (0..41).map(|i| l(&format!("E{i}"), "0,5")).collect();
        assert!(exercices_saisis(&trop, 20_500).is_err());
    }

    #[test]
    fn une_ligne_inchangee_ou_vide_ne_part_pas() {
        let ex = [exercice(1, 12_000, false), exercice(2, 8_000, false)];
        let l = eleve(vec![Some(10_000), Some(6_500)], Some(3));
        assert_eq!(
            ligne_detail(&l, &["10".into(), "6,5".into()], &ex, "").unwrap(),
            None
        );
        assert_eq!(
            ligne_detail(&l, &["10".into(), "6.5".into()], &ex, "").unwrap(),
            None
        );
        let vide = eleve(vec![None, None], None);
        assert_eq!(
            ligne_detail(&vide, &["".into(), " ".into()], &ex, "").unwrap(),
            None
        );
    }

    #[test]
    fn une_ligne_modifiee_part_avec_sa_version_et_son_motif() {
        let ex = [exercice(1, 12_000, false), exercice(2, 8_000, false)];
        let l = eleve(vec![Some(10_000), Some(6_500)], Some(3));
        let d = ligne_detail(&l, &["11".into(), "6,5".into()], &ex, " Erreur de report ")
            .unwrap()
            .unwrap();
        assert_eq!(d.version_attendue, Some(3));
        assert_eq!(d.motif.as_deref(), Some("Erreur de report"));
        assert_eq!(
            d.points,
            vec![
                PointsExerciceDto {
                    exercice_id: id(1),
                    points_m: 11_000
                },
                PointsExerciceDto {
                    exercice_id: id(2),
                    points_m: 6_500
                },
            ]
        );
        let neuf = eleve(vec![None, None], None);
        let d = ligne_detail(&neuf, &["1".into(), "2".into()], &ex, "")
            .unwrap()
            .unwrap();
        assert_eq!(d.version_attendue, None);
        assert_eq!(d.motif, None);
    }

    #[test]
    fn une_ligne_incomplete_ou_trop_haute_est_refusee_avec_le_nom() {
        let ex = [exercice(1, 12_000, false), exercice(2, 8_000, false)];
        let l = eleve(vec![None, None], None);
        let e = ligne_detail(&l, &["5".into(), "".into()], &ex, "").unwrap_err();
        assert!(e.starts_with("Léa Martin : complétez"));
        let e = ligne_detail(&l, &["13".into(), "1".into()], &ex, "").unwrap_err();
        assert!(e.contains("Ex 1") && e.contains("12 points au plus"));
        assert!(ligne_detail(&l, &["a".into(), "1".into()], &ex, "").is_err());
    }

    #[test]
    fn un_exercice_annule_ne_se_saisit_pas() {
        let ex = [exercice(1, 12_000, false), exercice(2, 8_000, true)];
        let l = eleve(vec![Some(10_000), Some(3_000)], Some(2));
        assert_eq!(
            textes_initiaux(&l, &ex),
            vec!["10".to_string(), String::new()]
        );
        let d = ligne_detail(&l, &["11".into(), "9".into()], &ex, "")
            .unwrap()
            .unwrap();
        assert_eq!(d.points.len(), 1);
        assert_eq!(d.points[0].exercice_id, id(1));
        assert_eq!(total_saisi(&["11".into(), "9".into()], &ex), Some(11_000));
        assert_eq!(total_saisi(&["".into(), "".into()], &ex), None);
        assert_eq!(total_saisi(&["x".into(), "".into()], &ex), None);
    }

    #[test]
    fn le_tableau_s_arrete_a_la_premiere_ligne_invalide() {
        let ex = [exercice(1, 12_000, false)];
        let a = eleve(vec![None], None);
        let mut b = eleve(vec![None], None);
        b.eleve_id = id(51);
        b.nom = "Durand".into();
        let r = lignes_a_envoyer(
            &[a.clone(), b.clone()],
            &[vec!["5".into()], vec!["99".into()]],
            &ex,
            "",
        );
        assert!(r.unwrap_err().contains("Durand"));
        let ok = lignes_a_envoyer(&[a, b], &[vec!["5".into()], vec!["".into()]], &ex, "").unwrap();
        assert_eq!(ok.len(), 1);
    }

    #[test]
    fn la_conversion_est_un_bareme_ou_un_exercice() {
        assert!(corps_conversion(1, "", "").is_err());
        assert!(corps_conversion(1, "10", &id(1).to_string()).is_err());
        assert!(corps_conversion(1, "0", "").is_err());
        assert!(corps_conversion(1, "1001", "").is_err());
        assert!(corps_conversion(1, "", "pas-un-uuid").is_err());
        let b = corps_conversion(4, "10", "").unwrap();
        assert_eq!(
            (
                b.nouveau_bareme_m,
                b.annuler_exercice_id,
                b.version_attendue
            ),
            (Some(10_000), None, 4)
        );
        let e = corps_conversion(4, "", &id(7).to_string()).unwrap();
        assert_eq!(e.annuler_exercice_id, Some(id(7)));
    }

    fn apercu(lignes: usize, non_conv: i32, publiee: bool) -> ApercuConversionDto {
        ApercuConversionDto {
            evaluation_id: id(1),
            bareme_avant_m: 20_000,
            bareme_apres_m: 10_000,
            lignes: (0..lignes)
                .map(|i| ent_types::evaluations_v3f::LigneConversionDto {
                    eleve_id: id(i as u128),
                    nom: "N".into(),
                    prenom: "P".into(),
                    version: 1,
                    avant_m: 10_000,
                    apres_m: 5_000,
                    source: "proportion".into(),
                })
                .collect(),
            nb_non_convertibles: non_conv,
            publiee,
            empreinte: "abc".into(),
        }
    }

    #[test]
    fn la_confirmation_reprend_la_demande_et_l_empreinte() {
        let demande = corps_conversion(4, "10", "").unwrap();
        let a = apercu(2, 0, false);
        assert!(corps_application(&demande, &a, "ab").is_err());
        let c = corps_application(&demande, &a, " Barème erroné ").unwrap();
        assert_eq!(c.empreinte, "abc");
        assert_eq!(c.nouveau_bareme_m, Some(10_000));
        assert_eq!(c.motif, "Barème erroné");
        assert_eq!(c.version_attendue, 4);
    }

    #[test]
    fn l_apercu_dit_ce_qui_ne_sera_pas_converti() {
        let p = phrase_apercu(&apercu(3, 2, true));
        assert!(p.starts_with("Le barème passe de 20 à 10 ; 3 note(s)"));
        assert!(p.contains("2 élève(s) notés ne peuvent pas être convertis"));
        assert!(p.contains("publiée"));
        assert!(!phrase_apercu(&apercu(1, 0, false)).contains("publiée"));
        assert_eq!(libelle_source("detail"), "somme des exercices restants");
    }

    #[test]
    fn la_reussite_ne_nomme_personne() {
        let r = ReussiteExerciceDto {
            exercice_id: id(1),
            effectif: 20,
            moyenne_m: Some(7_250),
            repartition: [2, 5, 8, 5],
        };
        let p = phrase_reussite(&r, "Ex 1", 12_000);
        assert!(p.contains("moyenne 7,25 sur 12 (20 élève(s))"));
        assert!(p.contains("2 sous le quart"));
        let vide = ReussiteExerciceDto {
            moyenne_m: None,
            effectif: 0,
            ..r
        };
        assert!(phrase_reussite(&vide, "Ex 1", 12_000).contains("aucun détail à jour"));
    }

    #[test]
    fn la_phrase_du_bareme_signale_une_incoherence() {
        let mut b = BaremeDetailleDto {
            evaluation_id: id(1),
            version: 1,
            bareme_m: 20_000,
            somme_maximums_m: 20_000,
            detail_visible_eleve: false,
            publiee: false,
            exercices: vec![],
            reussite: vec![],
            nb_details_a_jour: 0,
            nb_details_perimes: 0,
            redefinissable: true,
        };
        assert!(phrase_bareme(&b).starts_with("Aucun barème détaillé"));
        b.exercices = vec![exercice(1, 20_000, false)];
        b.nb_details_a_jour = 3;
        b.nb_details_perimes = 1;
        assert_eq!(
            phrase_bareme(&b),
            "Barème sur 20 ; la somme des exercices égale le barème. 3 détail(s) à jour, 1 périmé(s)."
        );
        b.somme_maximums_m = 18_000;
        assert!(phrase_bareme(&b)
            .contains("attention : la somme des exercices (18) diffère du barème (20)"));
        assert!(detaillable("ouverte") && !detaillable("annulee") && !detaillable("brouillon"));
    }
}
