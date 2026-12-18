//! Logique d'écran pure des cours d'enseignement (sans Leptos ni réseau), testée en natif. Le serveur décide de tout
//! (droits, vacance, effet d'une fermeture) ; ces fonctions préparent libellés, filtres et saisies.

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::referentiel_admin::PersonnelDto;
use ent_types::structure_cours::{CoursDto, EtatRepriseDto};
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub type ErreurChamp = (&'static str, String);

pub fn libelle_source(s: &str) -> &'static str {
    match s {
        "saisie" => "Saisi",
        "reprise" => "Repris de l'ancien modèle",
        "service" => "Créé depuis un service",
        "generation" => "Généré",
        _ => "Origine inconnue",
    }
}

/// « 1 h 30 », « 2 h », « 0 h 45 » ; absent = « non précisé ».
pub fn libelle_heures(h: Option<f64>) -> String {
    let Some(h) = h else {
        return "non précisé".to_string();
    };
    let minutes = (h * 60.0).round() as i64;
    match (minutes / 60, minutes % 60) {
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

pub fn cours_ferme(c: &CoursDto) -> bool {
    c.ferme_le.is_some()
}

/// Libellé et ton de l'état : fermé, vacant (sans professeur), à vérifier, en cours.
pub fn etat_cours(c: &CoursDto) -> (String, TonEtat) {
    if let Some(d) = c.ferme_le {
        (
            format!("Fermé le {}", d.format("%d/%m/%Y")),
            TonEtat::Neutre,
        )
    } else if c.vacant {
        ("Sans professeur".to_string(), TonEtat::Avertissement)
    } else {
        ("En cours".to_string(), TonEtat::Ok)
    }
}

fn sans_accent(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            x => x,
        })
        .collect()
}

/// Filtre local sur le libellé ou la classe / le groupe, trié par cible puis libellé.
pub fn filtrer_cours(cours: &[CoursDto], texte: &str, a_verifier_seulement: bool) -> Vec<CoursDto> {
    let t = sans_accent(texte.trim());
    let mut v: Vec<CoursDto> = cours
        .iter()
        .filter(|c| !a_verifier_seulement || c.a_verifier)
        .filter(|c| {
            t.is_empty()
                || sans_accent(&c.libelle).contains(&t)
                || sans_accent(&c.cible_code).contains(&t)
        })
        .cloned()
        .collect();
    v.sort_by_key(|c| (sans_accent(&c.cible_code), sans_accent(&c.libelle)));
    v
}

pub fn resume_cours(affiches: usize, total: usize) -> String {
    let pluriel = |n: usize| if n > 1 { "s" } else { "" };
    match (affiches, total) {
        (0, _) => "Aucun cours.".to_string(),
        (a, t) if a == t => format!("{a} cours."),
        (a, t) => format!("{a} cours affiché{} sur {t}.", pluriel(a)),
    }
}

/// Noms des professeurs (annuaire borné à 100 par le serveur) : un identifiant n'est jamais affiché.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Noms(HashMap<Uuid, String>);

impl Noms {
    pub fn depuis_annuaire(p: &[PersonnelDto]) -> Self {
        Self(p.iter().map(|x| (x.user_id, x.label.clone())).collect())
    }

    pub fn nom(&self, id: Uuid) -> String {
        self.0
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "Professeur non listé".to_string())
    }
}

/// Date de fermeture : obligatoire, au format AAAA-MM-JJ, jamais avant l'ouverture du cours.
pub fn composer_fermeture(
    saisie: &str,
    ouvert_le: NaiveDate,
) -> Result<NaiveDate, Vec<ErreurChamp>> {
    let d = NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d").map_err(|_| {
        vec![(
            "cf-date",
            "La date de fermeture est obligatoire et doit être valide.".to_string(),
        )]
    })?;
    if d < ouvert_le {
        return Err(vec![(
            "cf-date",
            format!(
                "Le cours est ouvert depuis le {} : la fermeture ne peut pas être antérieure.",
                ouvert_le.format("%d/%m/%Y")
            ),
        )]);
    }
    Ok(d)
}

/// Message après fermeture : dit ce que le serveur signale (créneaux d'emploi du temps qui visent encore le cours).
pub fn message_fermeture(creneaux_touches: i64) -> String {
    match creneaux_touches {
        0 => "Cours fermé.".to_string(),
        1 => "Cours fermé. 1 créneau d'emploi du temps le vise encore : à reprendre.".to_string(),
        n => format!("Cours fermé. {n} créneaux d'emploi du temps le visent encore : à reprendre."),
    }
}

/// Lignes lisibles de l'état de la reprise ; vide si rien n'est à traiter.
pub fn alertes_reprise(r: &EtatRepriseDto) -> Vec<String> {
    let mut v = Vec::new();
    if r.services_a_traiter > 0 {
        v.push(format!(
            "{} service(s) d'enseignement pas encore rattaché(s) à un cours.",
            r.services_a_traiter
        ));
    }
    if r.cours_a_verifier > 0 {
        v.push(format!(
            "{} cours repris sans matière ni libellé : à revoir.",
            r.cours_a_verifier
        ));
    }
    if r.cours_vacants > 0 {
        v.push(format!(
            "{} cours ouvert(s) sans professeur.",
            r.cours_vacants
        ));
    }
    if r.creneaux_sans_cours > 0 {
        v.push(format!(
            "{} créneau(x) d'emploi du temps sans cours.",
            r.creneaux_sans_cours
        ));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cours(libelle: &str, cible: &str) -> CoursDto {
        CoursDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            libelle: libelle.into(),
            matiere_id: None,
            offre_id: None,
            classe_id: None,
            groupe_id: None,
            cible_code: cible.into(),
            heures_hebdo: None,
            semaines: None,
            ouvert_le: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            ferme_le: None,
            source: "saisie".into(),
            a_verifier: false,
            nb_services: 1,
            vacant: false,
        }
    }

    #[test]
    fn les_heures_se_lisent_en_heures_et_minutes() {
        assert_eq!(libelle_heures(Some(1.5)), "1 h 30");
        assert_eq!(libelle_heures(Some(2.0)), "2 h");
        assert_eq!(libelle_heures(Some(0.75)), "0 h 45");
        assert_eq!(libelle_heures(None), "non précisé");
    }

    #[test]
    fn l_etat_distingue_ferme_vacant_et_en_cours() {
        let mut c = cours("Maths", "6A");
        assert_eq!(etat_cours(&c).0, "En cours");
        c.vacant = true;
        assert_eq!(etat_cours(&c).0, "Sans professeur");
        c.ferme_le = NaiveDate::from_ymd_opt(2027, 1, 5);
        assert_eq!(etat_cours(&c).0, "Fermé le 05/01/2027");
        assert!(cours_ferme(&c));
    }

    #[test]
    fn le_filtre_ignore_accents_et_trie_par_cible() {
        let tout = vec![
            cours("Éducation musicale", "6B"),
            cours("Maths", "6A"),
            cours("Maths", "5C"),
        ];
        assert_eq!(filtrer_cours(&tout, "education", false).len(), 1);
        let t = filtrer_cours(&tout, "", false);
        assert_eq!(
            t.iter().map(|c| c.cible_code.as_str()).collect::<Vec<_>>(),
            ["5C", "6A", "6B"]
        );
        assert_eq!(filtrer_cours(&tout, "6a", false).len(), 1);
        let mut v = cours("Reprise", "6A");
        v.a_verifier = true;
        assert_eq!(filtrer_cours(&[v, cours("X", "6A")], "", true).len(), 1);
    }

    #[test]
    fn un_professeur_inconnu_n_affiche_jamais_son_identifiant() {
        let id = Uuid::from_u128(7);
        let noms = Noms::depuis_annuaire(&[PersonnelDto {
            user_id: id,
            email: "a@b.fr".into(),
            role: "prof".into(),
            label: "Mme Durand".into(),
        }]);
        assert_eq!(noms.nom(id), "Mme Durand");
        assert_eq!(noms.nom(Uuid::from_u128(8)), "Professeur non listé");
    }

    #[test]
    fn la_fermeture_exige_une_date_valide_non_anterieure_a_l_ouverture() {
        let ouvert = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        assert!(composer_fermeture("", ouvert).is_err());
        assert!(composer_fermeture("01/10/2026", ouvert).is_err());
        assert!(composer_fermeture("2026-08-31", ouvert).is_err());
        assert_eq!(composer_fermeture("2026-09-01", ouvert).unwrap(), ouvert);
    }

    #[test]
    fn le_message_de_fermeture_signale_les_creneaux_a_reprendre() {
        assert_eq!(message_fermeture(0), "Cours fermé.");
        assert!(message_fermeture(1).contains("1 créneau"));
        assert!(message_fermeture(4).contains("4 créneaux"));
    }

    #[test]
    fn la_reprise_ne_dit_que_ce_qui_reste_a_traiter() {
        assert!(alertes_reprise(&EtatRepriseDto::default()).is_empty());
        let r = EtatRepriseDto {
            cours_vacants: 2,
            cours_a_verifier: 1,
            ..Default::default()
        };
        assert_eq!(alertes_reprise(&r).len(), 2);
    }

    #[test]
    fn la_source_inconnue_est_dite() {
        assert_eq!(libelle_source("reprise"), "Repris de l'ancien modèle");
        assert_eq!(libelle_source("zzz"), "Origine inconnue");
    }
}
