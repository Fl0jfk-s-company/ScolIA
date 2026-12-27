//! Modèle d'écran de l'atelier (pur, testé en natif).

use ent_types::edt_t1::{ConflitPlanDto, PlacementEdtDto, PositionPlacementDto, RapportRepriseDto};
use ent_types::referentiel_admin::{AnneeStatutDto, CreneauGrilleDto};
use ent_types::structure_cours::CoursDto;
use ent_web_api::SalleApi;
use uuid::Uuid;

pub const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

pub fn annee_par_defaut(annees: &[AnneeStatutDto]) -> String {
    annees
        .iter()
        .find(|a| a.courante)
        .or(annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default()
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "brouillon",
        "publiee" => "publiée",
        "abandonnee" => "abandonnée",
        "remplacee" => "remplacée",
        _ => "figée",
    }
}

/// Seul un brouillon se modifie ; le serveur le vérifie aussi.
pub fn modifiable(etat: &str) -> bool {
    etat == "brouillon"
}

/// Créneaux de la grille, dans l'ordre de la journée, un par code.
pub fn options_grille(grille: &[CreneauGrilleDto]) -> Vec<(String, String)> {
    let mut g: Vec<&CreneauGrilleDto> = grille.iter().collect();
    g.sort_by_key(|c| (c.heure_debut, c.ordre));
    let mut v: Vec<(String, String)> = Vec::new();
    for c in g {
        if !v.iter().any(|(code, _)| code == &c.code) {
            v.push((
                c.code.clone(),
                format!("{} ({})", c.libelle, c.heure_debut.format("%H:%M")),
            ));
        }
    }
    v
}

pub fn position(
    jour: &str,
    debut: &str,
    duree: &str,
    semaine: &str,
    salle: &str,
) -> PositionPlacementDto {
    PositionPlacementDto {
        jour_semaine: jour.parse().unwrap_or(0),
        creneau_debut_code: debut.to_string(),
        duree_creneaux: duree.trim().parse().unwrap_or(0),
        semaine_type: semaine.to_string(),
        lieux: Uuid::parse_str(salle).into_iter().collect(),
    }
}

pub fn libelle_placement(p: &PlacementEdtDto, cours: &[CoursDto], salles: &[SalleApi]) -> String {
    let jour = usize::try_from(p.jour_semaine - 1)
        .ok()
        .and_then(|i| JOURS.get(i))
        .copied()
        .unwrap_or("?");
    let quand = match (
        &p.creneau_debut_code,
        p.heure_debut_libre,
        p.heure_fin_libre,
    ) {
        (Some(c), ..) => format!("{c} × {}", p.duree_creneaux.unwrap_or(1)),
        (None, Some(d), Some(f)) => format!("{}-{}", d.format("%H:%M"), f.format("%H:%M")),
        _ => "horaire à préciser".to_string(),
    };
    let quoi = cours.iter().find(|c| c.id == p.cours_id).map_or_else(
        || "cours fermé".to_string(),
        |c| format!("{} {}", c.cible_code, c.libelle),
    );
    let mut s = format!("{jour} {quand} · {quoi}");
    if p.semaine_type != "toutes" {
        s.push_str(&format!(" · semaine {}", p.semaine_type));
    }
    if let Some(l) = p
        .lieux
        .first()
        .and_then(|id| salles.iter().find(|x| x.id == *id))
    {
        s.push_str(&format!(" · {}", l.libelle));
    }
    s
}

pub fn libelle_conflit(c: &ConflitPlanDto, noms: &[(Uuid, String)]) -> String {
    let nom = |id: Uuid| {
        noms.iter()
            .find(|(i, _)| *i == id)
            .map_or("un cours", |(_, n)| n.as_str())
    };
    let quoi = match c.nature.as_str() {
        "cours" => "Même cours en même temps",
        "intervenant" => "Même professeur en même temps",
        "lieu" => "Même salle en même temps",
        _ => "Chevauchement",
    };
    format!("{quoi} : {} / {}", nom(c.placement_a), nom(c.placement_b))
}

pub fn bilan_reprise(r: &RapportRepriseDto) -> Vec<String> {
    let mut v = vec![format!(
        "{} cours placés, {} mis à jour, {} inchangés, {} retirés.",
        r.placements_crees, r.placements_mis_a_jour, r.placements_inchanges, r.placements_retires
    )];
    if r.hors_grille > 0 {
        v.push(format!("{} horaires hors de la grille.", r.hors_grille));
    }
    if r.sans_lieu > 0 {
        v.push(format!("{} salles non reconnues.", r.sans_lieu));
    }
    for s in r.sans_cours.iter().take(20) {
        let jour = usize::try_from(s.jour_semaine - 1)
            .ok()
            .and_then(|i| JOURS.get(i))
            .copied()
            .unwrap_or("?");
        v.push(format!(
            "Sans cours correspondant : {} {}, {jour} {}. Vérifiez que la classe a un cours de ce nom de matière, puis relancez.",
            s.classe,
            s.matiere_libelle,
            s.heure_debut.format("%H:%M")
        ));
    }
    if r.sans_cours.len() > 20 {
        v.push(format!("Et {} autre(s).", r.sans_cours.len() - 20));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_position_saisie_porte_la_salle_choisie() {
        let salle = Uuid::from_u128(7);
        let p = position("2", "M2", " 2 ", "A", &salle.to_string());
        assert_eq!((p.jour_semaine, p.duree_creneaux), (2, 2));
        assert_eq!(p.lieux, [salle]);
        assert!(position("1", "M1", "1", "toutes", "").lieux.is_empty());
    }

    #[test]
    fn seul_un_brouillon_se_modifie() {
        assert!(modifiable("brouillon"));
        assert!(!modifiable("publiee"));
    }

    #[test]
    fn un_conflit_nomme_les_deux_cours() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let c = ConflitPlanDto {
            nature: "lieu".into(),
            placement_a: a,
            placement_b: b,
            jour_semaine: 1,
        };
        assert_eq!(
            libelle_conflit(&c, &[(a, "6A Maths".into())]),
            "Même salle en même temps : 6A Maths / un cours"
        );
    }
}
