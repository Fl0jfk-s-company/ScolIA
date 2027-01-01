//! Modèle d'écran de l'atelier (pur, testé en natif).

use ent_types::edt_t1::{
    ConflitPlanDto, PieceBesoinDto, PlacementEdtDto, PositionPlacementDto, RapportRepriseDto,
};
use ent_types::edt_t8::{GenerationEdtDto, ManqueGenerationDto, ReglageCalculDto};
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

/// Le réglage saisi (heures de journée en heures, pauses en minutes), ou le message à afficher.
pub fn reglage_saisi(
    pause_eleves: &str,
    pause_profs: &str,
    amplitude_eleves: &str,
    amplitude_profs: &str,
    obligatoire: bool,
) -> Result<ReglageCalculDto, String> {
    let pause = |t: &str| {
        t.trim()
            .parse::<i16>()
            .ok()
            .filter(|m| (0..=240).contains(m))
            .ok_or_else(|| "La pause se saisit en minutes, de 0 (pas de limite) à 240.".to_string())
    };
    let amplitude = |t: &str| {
        t.trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .map(|h| (h * 60.0).round())
            .filter(|m| *m == 0.0 || (60.0..=900.0).contains(m))
            .map(|m| m as i16)
            .ok_or_else(|| {
                "La journée se saisit en heures, de 1 à 15, ou 0 (pas de limite).".to_string()
            })
    };
    Ok(ReglageCalculDto {
        pause_eleves: pause(pause_eleves)?,
        pause_profs: pause(pause_profs)?,
        amplitude_eleves: amplitude(amplitude_eleves)?,
        amplitude_profs: amplitude(amplitude_profs)?,
        obligatoire,
    })
}

/// Des minutes en heures, pour la saisie (« 9 », « 8.5 »).
pub fn en_heures(minutes: i16) -> String {
    format!("{}", f64::from(minutes) / 60.0)
}

/// La phrase qui résume un calcul.
pub fn bilan_generation(g: &GenerationEdtDto) -> String {
    match (g.etat.as_str(), g.motif_echec.as_deref()) {
        ("en_calcul", _) => "Calcul en cours…".to_string(),
        ("terminee", _) => {
            let mut t = vec![format!("{} séance(s) placée(s)", g.placees)];
            if g.non_placees > 0 {
                t.push(format!("{} sans place", g.non_placees));
            }
            if g.deplacees > 0 {
                t.push(format!("{} déplacée(s)", g.deplacees));
            }
            let mut phrase = format!("{}.", t.join(", "));
            phrase.push_str(&format!(
                " Trous : {} pour les classes, {} pour les professeurs.",
                g.trous_classes, g.trous_professeurs
            ));
            if g.voeux_non_suivis > 0 {
                phrase.push_str(&format!(
                    " {} préférence(s) non suivie(s).",
                    g.voeux_non_suivis
                ));
            }
            if g.pauses_courtes > 0 {
                phrase.push_str(&format!(
                    " {} journée(s) avec une pause de midi trop courte.",
                    g.pauses_courtes
                ));
            }
            if g.journees_longues > 0 {
                phrase.push_str(&format!(
                    " {} journée(s) trop longue(s).",
                    g.journees_longues
                ));
            }
            if g.cours_sans_heures > 0 {
                phrase.push_str(&format!(
                    " {} cours sans nombre d'heures, donc non placés.",
                    g.cours_sans_heures
                ));
            }
            if g.budget_epuise {
                phrase.push_str(
                    " Le temps de calcul a été atteint : un autre essai peut faire mieux.",
                );
            }
            phrase
        }
        (_, Some("rien_a_placer")) => {
            "Rien à placer : aucun cours de l'année n'a de nombre d'heures.".to_string()
        }
        (_, Some("grille_absente")) => {
            "Aucune grille horaire : créez-la avant de calculer.".to_string()
        }
        (_, Some("interrompu")) => "Le calcul a été interrompu : relancez-le.".to_string(),
        _ => "Le calcul a échoué : relancez-le.".to_string(),
    }
}

/// Pourquoi une séance n'a pas de place, en clair.
pub fn raison_manque(m: &ManqueGenerationDto) -> String {
    let cours = match &m.classe {
        Some(c) => format!("{c} {}", m.cours_libelle),
        None => m.cours_libelle.clone(),
    };
    let debut = format!("{cours}, {} créneau(x) :", m.duree);
    if m.aucune_salle_du_type {
        return format!("{debut} aucune salle du type demandé.");
    }
    if m.trop_long {
        return format!("{debut} aucune demi-journée n'est assez longue.");
    }
    let motifs = [
        (m.intervenant_pris, "le professeur a déjà un cours"),
        (
            m.intervenant_indisponible,
            "le professeur n'est pas disponible",
        ),
        (m.classe_prise, "les élèves ont déjà un cours"),
        (m.salle_prise, "aucune salle n'est libre"),
        (m.plage_fermee, "la plage est fermée"),
        (
            m.journee_hors_limite,
            "la pause de midi ou la longueur de journée serait dépassée",
        ),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, t)| format!("{t} sur {n}"))
    .collect::<Vec<_>>();
    format!(
        "{debut} sur {} créneaux possibles, {}.",
        m.cases,
        motifs.join(", ")
    )
}

/// Retouche faite à la main, pour l'annuler ou la rétablir pendant la séance de travail (EDT-129).
#[derive(Clone, Debug, PartialEq)]
pub enum Geste {
    Deplacement {
        id: Uuid,
        avant: PositionPlacementDto,
        apres: PositionPlacementDto,
        /// Les cours de la barrette ont suivi : l'annulation les ramène aussi.
        barrette: bool,
    },
    /// Placements dont le verrou a changé, et l'état posé.
    Verrou {
        ids: Vec<Uuid>,
        verrouille: bool,
    },
    Echange {
        premier: Uuid,
        second: Uuid,
    },
}

impl Geste {
    /// Le geste qui défait celui-ci.
    pub fn inverse(&self) -> Self {
        match self.clone() {
            Self::Deplacement {
                id,
                avant,
                apres,
                barrette,
            } => Self::Deplacement {
                id,
                avant: apres,
                apres: avant,
                barrette,
            },
            Self::Verrou { ids, verrouille } => Self::Verrou {
                ids,
                verrouille: !verrouille,
            },
            echange => echange,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Historique {
    pub faits: Vec<Geste>,
    pub annules: Vec<Geste>,
}

impl Historique {
    /// Un nouveau geste efface ce qu'on pouvait rétablir.
    pub fn noter(&mut self, g: Geste) {
        self.faits.push(g);
        self.annules.clear();
    }

    pub fn annule(&mut self) {
        if let Some(g) = self.faits.pop() {
            self.annules.push(g);
        }
    }

    pub fn retablit(&mut self) {
        if let Some(g) = self.annules.pop() {
            self.faits.push(g);
        }
    }
}

/// La position d'un placement sur la grille ; `None` hors grille (le retour n'est pas possible).
pub fn position_de(p: &PlacementEdtDto) -> Option<PositionPlacementDto> {
    Some(PositionPlacementDto {
        jour_semaine: p.jour_semaine,
        creneau_debut_code: p.creneau_debut_code.clone()?,
        duree_creneaux: p.duree_creneaux?,
        semaine_type: p.semaine_type.clone(),
        lieux: p.lieux.clone(),
    })
}

/// Placements dont le verrou doit changer pour ne laisser libres que ceux de `libres` (EDT-128) :
/// (à verrouiller, à déverrouiller).
pub fn reprise_partielle(
    placements: &[PlacementEdtDto],
    libres: &[Uuid],
) -> (Vec<Uuid>, Vec<Uuid>) {
    let ids = |libre: bool| {
        placements
            .iter()
            .filter(|p| libres.contains(&p.cours_id) == libre && p.verrouille == libre)
            .map(|p| p.id)
            .collect()
    };
    (ids(false), ids(true))
}

/// « 2 + 1 + 1A » : une séance de deux créneaux, une d'un créneau, une d'un créneau en semaine A.
pub fn lire_decoupage(texte: &str) -> Option<Vec<PieceBesoinDto>> {
    let morceaux: Vec<&str> = texte
        .split('+')
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect();
    if morceaux.is_empty() {
        return None;
    }
    morceaux
        .into_iter()
        .map(|m| {
            let chiffres: String = m.chars().take_while(char::is_ascii_digit).collect();
            let semaine = m[chiffres.len()..].trim().to_uppercase();
            let duree = chiffres
                .parse::<i16>()
                .ok()
                .filter(|d| (1..=12).contains(d))?;
            if !matches!(semaine.as_str(), "" | "A" | "B") {
                return None;
            }
            Some(PieceBesoinDto {
                duree_creneaux: duree,
                semaine_type: if semaine.is_empty() {
                    "toutes".into()
                } else {
                    semaine
                },
                placee: false,
            })
        })
        .collect()
}

pub fn ecrire_decoupage(pieces: &[PieceBesoinDto]) -> String {
    pieces
        .iter()
        .map(|p| {
            let semaine = match p.semaine_type.as_str() {
                "toutes" => "",
                s => s,
            };
            format!("{}{semaine}", p.duree_creneaux)
        })
        .collect::<Vec<_>>()
        .join(" + ")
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

    #[test]
    fn le_manque_est_dit_en_clair() {
        let m = ManqueGenerationDto {
            cours_libelle: "Maths".into(),
            classe: Some("4B".into()),
            duree: 1,
            cases: 20,
            trop_long: false,
            plage_fermee: 0,
            intervenant_indisponible: 8,
            intervenant_pris: 12,
            classe_prise: 0,
            salle_prise: 0,
            aucune_salle_du_type: false,
            journee_hors_limite: 0,
        };
        assert_eq!(
            raison_manque(&m),
            "4B Maths, 1 créneau(x) : sur 20 créneaux possibles, le professeur a déjà un cours sur 12, le professeur n'est pas disponible sur 8."
        );
        let m = ManqueGenerationDto {
            aucune_salle_du_type: true,
            ..m
        };
        assert!(raison_manque(&m).ends_with("aucune salle du type demandé."));
    }

    #[test]
    fn le_reglage_se_saisit_en_heures_et_minutes() {
        let r = reglage_saisi("60", "45", "8,5", "0", true).expect("valide");
        assert_eq!(
            (r.amplitude_eleves, r.amplitude_profs, r.obligatoire),
            (510, 0, true)
        );
        assert_eq!(en_heures(510), "8.5");
        assert!(reglage_saisi("300", "45", "9", "10", false).is_err());
        assert!(reglage_saisi("60", "45", "0.5", "10", false).is_err());
    }

    #[test]
    fn annuler_puis_retablir() {
        let mut h = Historique::default();
        let g = Geste::Verrou {
            ids: vec![Uuid::nil()],
            verrouille: true,
        };
        h.noter(g.clone());
        assert_eq!(g.inverse().inverse(), g);
        h.annule();
        assert!(h.faits.is_empty() && h.annules.len() == 1);
        h.retablit();
        assert_eq!(h.faits, vec![g]);
    }

    #[test]
    fn le_decoupage_se_lit_et_se_reecrit() {
        let p = lire_decoupage("2 + 1+1a").unwrap();
        assert_eq!(
            p.iter()
                .map(|p| (p.duree_creneaux, p.semaine_type.as_str()))
                .collect::<Vec<_>>(),
            [(2, "toutes"), (1, "toutes"), (1, "A")]
        );
        assert_eq!(ecrire_decoupage(&p), "2 + 1 + 1A");
        for faux in ["", "0", "13", "1C", "a"] {
            assert!(lire_decoupage(faux).is_none(), "{faux}");
        }
    }
}
