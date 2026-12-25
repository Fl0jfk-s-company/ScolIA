//! Modèle **pur** de la restauration (socle 40, lots R0 et R1) : libellés, validations, regroupements.
//! Aucun appel réseau, aucun droit calculé : le serveur décide (`repas.scanner`, `repas.gerer`), du jour de
//! passage (Paris) et du délai d'une saisie a posteriori ; l'écran affiche. Aucun numéro de badge n'est
//! conservé ni affiché (RR-07), aucun diagnostic non plus : seulement des consignes codées.

use chrono::{Duration, NaiveDate};
use ent_web_api::restauration::{
    ActiviteRepasDto, ConsignesPassageDto, PassageRepasDto, VolumeLigneDto,
};
use ent_web_ui::{Niveau, TonEtat};
use uuid::Uuid;

/// Types de passage que le serveur accepte, dans l'ordre d'affichage.
pub const KINDS: [&str; 5] = ["midi", "soir", "etude", "garderie", "autre"];

/// Causes codées d'une saisie a posteriori ou d'une annulation.
pub const CAUSES: [&str; 6] = [
    "erreur_eleve",
    "doublon",
    "oubli_badge",
    "panne_lecteur",
    "erreur_saisie",
    "autre",
];

/// Nombre de jours montrés dans les volumes prévus pour la cuisine.
pub const JOURS_VOLUMES: i64 = 7;

pub fn libelle_kind(code: &str) -> &'static str {
    match code {
        "midi" => "Repas du midi",
        "soir" => "Repas du soir",
        "etude" => "Étude",
        "garderie" => "Garderie",
        "autre" => "Autre",
        _ => "Service inconnu",
    }
}

pub fn libelle_cause(code: &str) -> &'static str {
    match code {
        "erreur_eleve" => "Erreur de l'élève",
        "doublon" => "Doublon",
        "oubli_badge" => "Badge oublié",
        "panne_lecteur" => "Panne du lecteur",
        "erreur_saisie" => "Erreur de saisie",
        "autre" => "Autre",
        _ => "Cause inconnue",
    }
}

pub fn libelle_source(code: &str) -> &'static str {
    match code {
        "scan" | "badge" => "Badge",
        "manuel" | "manuelle" => "Saisie manuelle",
        "a_posteriori" => "Saisie après coup",
        _ => "Autre source",
    }
}

/// Options `(valeur, libellé)` d'une liste de codes.
pub fn options_kinds() -> Vec<(String, String)> {
    KINDS
        .iter()
        .map(|c| ((*c).to_string(), libelle_kind(c).to_string()))
        .collect()
}

pub fn options_causes() -> Vec<(String, String)> {
    CAUSES
        .iter()
        .map(|c| ((*c).to_string(), libelle_cause(c).to_string()))
        .collect()
}

/// Le badge est lu au scanner : on ne garde que du texte non vide, sans espaces autour.
pub fn valider_badge(saisie: &str) -> Result<String, &'static str> {
    let b = saisie.trim();
    if b.is_empty() {
        Err("Présentez le badge ou saisissez son numéro.")
    } else if b.chars().count() > 128 || b.chars().any(char::is_control) {
        Err("Ce numéro de badge n'est pas valide.")
    } else {
        Ok(b.to_string())
    }
}

/// Cause d'une saisie a posteriori : vide = passage en direct ; sinon une cause du catalogue.
pub fn cause_a_posteriori(choix: &str) -> Result<Option<String>, &'static str> {
    if choix.is_empty() {
        Ok(None)
    } else if CAUSES.contains(&choix) {
        Ok(Some(choix.to_string()))
    } else {
        Err("Cause inconnue.")
    }
}

/// Une annulation exige toujours une cause codée.
pub fn cause_annulation(choix: &str) -> Result<String, &'static str> {
    if CAUSES.contains(&choix) {
        Ok(choix.to_string())
    } else {
        Err("Choisissez la cause de l'annulation.")
    }
}

/// « Prénom NOM » ; un élève dont le nom est masqué par le serveur reste anonyme ici.
pub fn nom_eleve(p: &PassageRepasDto) -> String {
    match (&p.eleve_prenom, &p.eleve_nom) {
        (Some(pr), Some(n)) => format!("{pr} {}", n.to_uppercase()),
        (None, Some(n)) => n.to_uppercase(),
        (Some(pr), None) => pr.clone(),
        (None, None) => "Élève".to_string(),
    }
}

/// Niveau, message et consignes `(code, libellé)` à lister.
pub type LectureConsignes = (Niveau, String, Vec<(String, String)>);

/// Ce que le self doit montrer des consignes d'un élève qui vient de passer.
/// `(niveau, message, consignes à lister)` ; `None` quand il n'y a rien à dire.
pub fn lecture_consignes(c: &ConsignesPassageDto) -> Option<LectureConsignes> {
    match c {
        ConsignesPassageDto::Disponibles { consignes } if consignes.is_empty() => None,
        ConsignesPassageDto::Disponibles { consignes } => Some((
            Niveau::Avertissement,
            "Consigne alimentaire : vérifiez le plateau avant de servir.".to_string(),
            consignes
                .iter()
                .map(|x| (x.code.clone(), x.libelle.clone()))
                .collect(),
        )),
        ConsignesPassageDto::SanteDesactivee => Some((
            Niveau::Info,
            "Le suivi de santé n'est pas activé : les consignes sont à demander à l'infirmerie."
                .to_string(),
            Vec::new(),
        )),
        ConsignesPassageDto::Indisponibles => Some((
            Niveau::Avertissement,
            "Consignes indisponibles : en cas de doute, demandez à l'infirmerie.".to_string(),
            Vec::new(),
        )),
    }
}

/// Nombre de passages par activité, dans l'ordre des activités, activités vides omises.
pub fn passages_par_activite(
    passages: &[PassageRepasDto],
    activites: &[ActiviteRepasDto],
) -> Vec<(String, usize)> {
    activites
        .iter()
        .filter_map(|a| {
            let n = passages.iter().filter(|p| p.activite_id == a.id).count();
            (n > 0).then(|| (a.libelle.clone(), n))
        })
        .collect()
}

/// Libellé d'une activité d'après son identifiant.
pub fn libelle_activite(id: Uuid, activites: &[ActiviteRepasDto]) -> String {
    activites
        .iter()
        .find(|a| a.id == id)
        .map_or_else(|| "Service".to_string(), |a| a.libelle.clone())
}

/// Le passage a été saisi après coup : à signaler pour que la cuisine ne s'y fie pas à l'aveugle.
pub fn ton_passage(p: &PassageRepasDto) -> TonEtat {
    if p.a_posteriori.is_some() {
        TonEtat::Avertissement
    } else {
        TonEtat::Ok
    }
}

/// Fenêtre de volumes : le jour et les `JOURS_VOLUMES - 1` suivants.
pub fn fenetre_volumes(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    (jour, jour + Duration::days(JOURS_VOLUMES - 1))
}

/// Volumes regroupés par jour (ordre croissant), lignes triées par code d'activité.
pub fn volumes_par_jour(lignes: &[VolumeLigneDto]) -> Vec<(NaiveDate, Vec<VolumeLigneDto>)> {
    let mut jours: Vec<NaiveDate> = lignes.iter().map(|l| l.jour).collect();
    jours.sort();
    jours.dedup();
    jours
        .into_iter()
        .map(|j| {
            let mut l: Vec<VolumeLigneDto> =
                lignes.iter().filter(|x| x.jour == j).cloned().collect();
            l.sort_by(|a, b| a.activite_code.cmp(&b.activite_code));
            (j, l)
        })
        .collect()
}

pub fn total_prevus(lignes: &[VolumeLigneDto]) -> i64 {
    lignes.iter().map(|l| l.nb_prevus).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::restauration::ConsigneAlimentaireDto;

    fn passage(n: u128, activite: u128, post: Option<&str>) -> PassageRepasDto {
        PassageRepasDto {
            id: Uuid::from_u128(n),
            eleve_id: Uuid::from_u128(n + 100),
            activite_id: Uuid::from_u128(activite),
            jour: NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
            source: "scan".into(),
            eleve_nom: Some("Durand".into()),
            eleve_prenom: Some("Léa".into()),
            a_posteriori: post.map(Into::into),
            consignes: None,
        }
    }

    fn activite(n: u128, libelle: &str) -> ActiviteRepasDto {
        ActiviteRepasDto {
            id: Uuid::from_u128(n),
            code: libelle.to_lowercase(),
            libelle: libelle.into(),
            kind: "midi".into(),
            actif: true,
        }
    }

    #[test]
    fn libelles_connus_et_inconnus() {
        for k in KINDS {
            assert_ne!(libelle_kind(k), "Service inconnu");
        }
        for c in CAUSES {
            assert_ne!(libelle_cause(c), "Cause inconnue");
        }
        assert_eq!(libelle_kind("x"), "Service inconnu");
        assert_eq!(libelle_cause("x"), "Cause inconnue");
        assert_eq!(options_kinds().len(), KINDS.len());
        assert_eq!(options_causes().len(), CAUSES.len());
    }

    #[test]
    fn badge_valide_ou_refuse() {
        assert_eq!(valider_badge("  A1B2 ").unwrap(), "A1B2");
        assert!(valider_badge("   ").is_err());
        assert!(valider_badge(&"9".repeat(129)).is_err());
        assert!(valider_badge("12\n34").is_err());
    }

    #[test]
    fn causes_a_posteriori_et_annulation() {
        assert_eq!(cause_a_posteriori("").unwrap(), None);
        assert_eq!(
            cause_a_posteriori("oubli_badge").unwrap().as_deref(),
            Some("oubli_badge")
        );
        assert!(cause_a_posteriori("inventee").is_err());
        assert!(cause_annulation("").is_err());
        assert!(cause_annulation("doublon").is_ok());
    }

    #[test]
    fn nom_eleve_selon_ce_que_le_serveur_donne() {
        assert_eq!(nom_eleve(&passage(1, 1, None)), "Léa DURAND");
        let mut p = passage(1, 1, None);
        p.eleve_nom = None;
        p.eleve_prenom = None;
        assert_eq!(nom_eleve(&p), "Élève");
    }

    #[test]
    fn consignes_au_passage() {
        let vide = ConsignesPassageDto::Disponibles { consignes: vec![] };
        assert!(lecture_consignes(&vide).is_none());
        let une = ConsignesPassageDto::Disponibles {
            consignes: vec![ConsigneAlimentaireDto {
                code: "sans_porc".into(),
                libelle: "Sans porc".into(),
            }],
        };
        let (n, _, l) = lecture_consignes(&une).unwrap();
        assert_eq!(n, Niveau::Avertissement);
        assert_eq!(l, vec![("sans_porc".to_string(), "Sans porc".to_string())]);
        let (n, m, _) = lecture_consignes(&ConsignesPassageDto::SanteDesactivee).unwrap();
        assert_eq!(n, Niveau::Info);
        assert!(m.contains("infirmerie"));
        let (n, _, _) = lecture_consignes(&ConsignesPassageDto::Indisponibles).unwrap();
        assert_eq!(n, Niveau::Avertissement);
    }

    #[test]
    fn decompte_par_activite_omet_les_vides() {
        let acts = vec![activite(1, "Midi"), activite(2, "Soir")];
        let ps = vec![passage(1, 1, None), passage(2, 1, Some("doublon"))];
        assert_eq!(
            passages_par_activite(&ps, &acts),
            vec![("Midi".to_string(), 2)]
        );
        assert_eq!(libelle_activite(Uuid::from_u128(2), &acts), "Soir");
        assert_eq!(libelle_activite(Uuid::from_u128(9), &acts), "Service");
        assert_eq!(ton_passage(&ps[0]), TonEtat::Ok);
        assert_eq!(ton_passage(&ps[1]), TonEtat::Avertissement);
    }

    #[test]
    fn volumes_regroupes_et_totalises() {
        let d = |j| NaiveDate::from_ymd_opt(2026, 12, j).unwrap();
        let l = |j, code: &str, n| VolumeLigneDto {
            jour: d(j),
            activite_id: Uuid::from_u128(1),
            activite_code: code.into(),
            kind: "midi".into(),
            nb_prevus: n,
        };
        let lignes = vec![l(8, "soir", 4), l(7, "midi", 10), l(8, "midi", 12)];
        let g = volumes_par_jour(&lignes);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].0, d(7));
        assert_eq!(g[1].1[0].activite_code, "midi");
        assert_eq!(total_prevus(&lignes), 26);
        let (a, b) = fenetre_volumes(d(7));
        assert_eq!((a, b), (d(7), d(13)));
    }
}
