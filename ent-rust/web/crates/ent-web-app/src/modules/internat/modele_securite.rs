//! Logique d'écran de la sécurité de nuit (socle 41, palier I5) : libellés d'état, tri des
//! présents (à chercher d'abord), composition d'un exercice. Pure : ni Leptos ni réseau. Le
//! périmètre et le masquage des élèves protégés restent côté serveur.

use chrono::NaiveDateTime;
use ent_types::internat_securite::{ExerciceSaisieDto, PresentNuitDto, ZonePresentsDto};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use super::modele_commun::ErreurChamp;
use crate::noyau::temps::paris_vers_utc;

pub const TYPES_EXERCICE: [(&str, &str); 3] = [
    ("evacuation", "Évacuation"),
    ("confinement", "Confinement"),
    ("alerte_reelle", "Alerte réelle"),
];

pub fn libelle_type_exercice(code: &str) -> String {
    TYPES_EXERCICE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

pub fn libelle_etat_present(code: &str) -> &'static str {
    match code {
        "present" => "Présent",
        "a_chercher" => "À chercher",
        "hors_internat" => "Hors internat (retour attendu)",
        "infirmerie" => "À l'infirmerie",
        "couvert" => "Couvert (ne pas chercher)",
        _ => "État inconnu",
    }
}

pub fn ton_etat_present(code: &str) -> TonEtat {
    match code {
        "present" => TonEtat::Ok,
        "a_chercher" => TonEtat::Mal,
        "hors_internat" | "infirmerie" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_obligation(code: &str) -> &'static str {
    match code {
        "fait" => "Fait",
        "a_faire" => "À faire",
        "en_retard" => "En retard",
        _ => "État inconnu",
    }
}

pub fn ton_obligation(code: &str) -> TonEtat {
    match code {
        "fait" => TonEtat::Ok,
        "en_retard" => TonEtat::Mal,
        "a_faire" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Lignes d'une zone, les élèves à chercher d'abord, puis par chambre.
pub fn lignes_triees(zone: &ZonePresentsDto) -> Vec<PresentNuitDto> {
    let mut v = zone.lignes.clone();
    v.sort_by(|a, b| {
        let rang = |x: &PresentNuitDto| u8::from(x.etat != "a_chercher");
        rang(a)
            .cmp(&rang(b))
            .then_with(|| a.chambre_code.cmp(&b.chambre_code))
            .then_with(|| a.lit_numero.cmp(&b.lit_numero))
    });
    v
}

/// Titre d'une zone : « Aile A · Bâtiment Nord » ou « Sans chambre ».
pub fn titre_zone(z: &ZonePresentsDto) -> String {
    match (&z.batiment_libelle, &z.zone_libelle) {
        (Some(b), Some(zl)) => format!("{zl} · {b}"),
        (None, Some(zl)) => zl.clone(),
        (Some(b), None) => b.clone(),
        (None, None) => "Sans chambre".to_string(),
    }
}

/// Phrase d'alerte quand la liste n'est pas complète pour le demandeur (compteur seul).
pub fn avertissement_portee(restreinte: bool, hors_portee: i32) -> Option<String> {
    if !restreinte && hors_portee == 0 {
        return None;
    }
    Some(format!(
        "Cette liste est limitée à votre périmètre : {hors_portee} interne(s) hors périmètre ne figurent pas ici. Ne la considérez pas comme complète."
    ))
}

#[derive(Clone, Debug, Default)]
pub struct SaisieExercice {
    pub batiment: String,
    pub type_exercice: String,
    /// Date et heure locales saisies (`2026-12-08T22:30`).
    pub quand: String,
    pub duree_minutes: String,
    pub presents: String,
    pub observations: String,
}

pub fn composer_exercice(s: &SaisieExercice) -> Result<ExerciceSaisieDto, Vec<ErreurChamp>> {
    let err = |champ: &str, m: &str| Err(vec![(champ.to_string(), m.to_string())]);
    let Ok(batiment) = s.batiment.parse::<Uuid>() else {
        return err("exe-batiment", "Choisissez le bâtiment.");
    };
    if !TYPES_EXERCICE.iter().any(|(c, _)| *c == s.type_exercice) {
        return err("exe-type", "Choisissez le type d'exercice.");
    }
    let Ok(local) = NaiveDateTime::parse_from_str(s.quand.trim(), "%Y-%m-%dT%H:%M") else {
        return err("exe-quand", "Indiquez la date et l'heure de l'exercice.");
    };
    let minutes = match s.duree_minutes.trim().parse::<i32>() {
        Ok(m) if (0..=600).contains(&m) => m,
        _ => return err("exe-duree", "Durée en minutes, de 0 à 600."),
    };
    let presents = match s.presents.trim() {
        "" => None,
        t => match t.parse::<i32>() {
            Ok(n) if (0..=2000).contains(&n) => Some(n),
            _ => return err("exe-presents", "Nombre de présents comptés, de 0 à 2 000."),
        },
    };
    let obs = s.observations.trim();
    if obs.chars().count() > 2000 {
        return err(
            "exe-obs",
            "Observations trop longues (2 000 caractères au plus).",
        );
    }
    Ok(ExerciceSaisieDto {
        batiment_id: batiment,
        type_exercice: s.type_exercice.clone(),
        a: paris_vers_utc(local),
        duree_secondes: minutes * 60,
        appel_id: None,
        presents_comptes: presents,
        observations: (!obs.is_empty()).then(|| obs.to_string()),
        remplace_id: None,
        motif_correction: None,
    })
}

/// « 3 min 20 s ».
pub fn duree_texte(secondes: i32) -> String {
    let (m, s) = (secondes / 60, secondes % 60);
    if m == 0 {
        format!("{s} s")
    } else if s == 0 {
        format!("{m} min")
    } else {
        format!("{m} min {s} s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(etat: &str, chambre: &str) -> PresentNuitDto {
        PresentNuitDto {
            eleve_id: Uuid::from_u128(1),
            nom: None,
            prenom: None,
            protege: false,
            chambre_code: Some(chambre.into()),
            lit_numero: Some(1),
            etat: etat.into(),
            derniere_marque: None,
            dernier_pointage_a: None,
            motif_code: None,
        }
    }

    fn zone(lignes: Vec<PresentNuitDto>) -> ZonePresentsDto {
        ZonePresentsDto {
            zone_id: None,
            zone_libelle: Some("Aile A".into()),
            batiment_id: None,
            batiment_libelle: Some("Nord".into()),
            presents: 0,
            a_chercher: 0,
            hors_internat: 0,
            infirmerie: 0,
            couverts: 0,
            hors_portee: 0,
            lignes,
        }
    }

    fn saisie() -> SaisieExercice {
        SaisieExercice {
            batiment: Uuid::from_u128(7).to_string(),
            type_exercice: "evacuation".into(),
            quand: "2026-12-08T22:30".into(),
            duree_minutes: "4".into(),
            presents: "52".into(),
            observations: String::new(),
        }
    }

    #[test]
    fn a_chercher_en_premier() {
        let z = zone(vec![
            ligne("present", "A1"),
            ligne("a_chercher", "B2"),
            ligne("couvert", "A0"),
        ]);
        let t = lignes_triees(&z);
        assert_eq!(t[0].etat, "a_chercher");
        assert_eq!(t[1].chambre_code.as_deref(), Some("A0"));
    }

    #[test]
    fn titres_de_zone() {
        assert_eq!(titre_zone(&zone(vec![])), "Aile A · Nord");
        let mut z = zone(vec![]);
        z.zone_libelle = None;
        z.batiment_libelle = None;
        assert_eq!(titre_zone(&z), "Sans chambre");
    }

    #[test]
    fn liste_restreinte_jamais_presentee_comme_complete() {
        assert!(avertissement_portee(false, 0).is_none());
        assert!(avertissement_portee(true, 0).unwrap().contains("complète"));
        assert!(avertissement_portee(false, 3)
            .unwrap()
            .contains("3 interne"));
    }

    #[test]
    fn exercice_valide_converti_en_secondes_et_en_utc() {
        let e = composer_exercice(&saisie()).unwrap();
        assert_eq!(e.duree_secondes, 240);
        assert_eq!(e.presents_comptes, Some(52));
        // 22 h 30 à Paris en décembre = 21 h 30 UTC.
        assert_eq!(e.a.format("%Y-%m-%d %H:%M").to_string(), "2026-12-08 21:30");
        assert!(e.observations.is_none());
    }

    #[test]
    fn exercice_refuse_les_saisies_incoherentes() {
        for (champ, modif) in [
            (
                "exe-batiment",
                SaisieExercice {
                    batiment: "x".into(),
                    ..saisie()
                },
            ),
            (
                "exe-type",
                SaisieExercice {
                    type_exercice: "danse".into(),
                    ..saisie()
                },
            ),
            (
                "exe-quand",
                SaisieExercice {
                    quand: "demain".into(),
                    ..saisie()
                },
            ),
            (
                "exe-duree",
                SaisieExercice {
                    duree_minutes: "-1".into(),
                    ..saisie()
                },
            ),
            (
                "exe-duree",
                SaisieExercice {
                    duree_minutes: "601".into(),
                    ..saisie()
                },
            ),
            (
                "exe-presents",
                SaisieExercice {
                    presents: "beaucoup".into(),
                    ..saisie()
                },
            ),
            (
                "exe-obs",
                SaisieExercice {
                    observations: "x".repeat(2001),
                    ..saisie()
                },
            ),
        ] {
            let e = composer_exercice(&modif).unwrap_err();
            assert_eq!(e[0].0, champ);
        }
        assert!(composer_exercice(&SaisieExercice {
            presents: String::new(),
            ..saisie()
        })
        .unwrap()
        .presents_comptes
        .is_none());
    }

    #[test]
    fn libelles_et_durees() {
        assert_eq!(duree_texte(45), "45 s");
        assert_eq!(duree_texte(240), "4 min");
        assert_eq!(duree_texte(200), "3 min 20 s");
        assert_eq!(libelle_type_exercice("alerte_reelle"), "Alerte réelle");
        assert_eq!(libelle_obligation("en_retard"), "En retard");
        assert!(matches!(ton_etat_present("a_chercher"), TonEtat::Mal));
    }
}
