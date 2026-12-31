//! Logique pure de l'écran « Internat » (socle 41, lot I2) : libellés, tons, regroupement par chambre, avancement.
//! Aucune règle métier : le serveur décide (droits, périmètre, états, élèves protégés).

use ent_types::internat_nuit::{AppelDto, AppelLigneDto, CasDto};
use ent_web_ui::TonEtat;

/// Types d'appel proposés à l'ouverture, dans l'ordre d'une soirée.
pub const TYPES_APPEL: [(&str, &str); 7] = [
    ("arrivee", "Arrivée"),
    ("etude", "Étude"),
    ("soir", "Appel du soir"),
    ("extinction", "Extinction des feux"),
    ("ronde", "Ronde"),
    ("matin", "Appel du matin"),
    ("rassemblement", "Rassemblement"),
];

/// Marques de pointage proposées en un geste, dans l'ordre d'affichage.
pub const MARQUES: [(&str, &str); 5] = [
    ("present", "Présent"),
    ("absent", "Absent"),
    ("activite", "En activité"),
    ("infirmerie", "À l'infirmerie"),
    ("parti", "Parti"),
];

/// Élève que la liste figée n'attend pas cette nuit (vacances, sortie, retiré) : le serveur n'accepte pour lui que
/// « présent, non attendu ».
pub fn non_attendu(statut: &str) -> bool {
    matches!(statut, "retire" | "non_attendu")
}

/// Marques proposées pour une ligne, selon qu'elle est attendue ou non.
pub fn marques_possibles(statut: &str) -> &'static [(&'static str, &'static str)] {
    if non_attendu(statut) {
        &[("non_attendu_present", "Présent, non attendu")]
    } else {
        &MARQUES
    }
}

pub fn libelle_type_appel(code: &str) -> String {
    TYPES_APPEL
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn libelle_perimetre(code: &str) -> &'static str {
    match code {
        "internat" => "Tout l'internat",
        "batiment" => "Un bâtiment",
        "zone" => "Une zone",
        "liste" => "Une liste de chambres",
        _ => "Périmètre",
    }
}

pub fn libelle_etat_appel(code: &str) -> &'static str {
    match code {
        "ouvert" => "Ouvert",
        "clos" => "Clos, à valider",
        "valide" => "Validé",
        _ => "État inconnu",
    }
}

pub fn ton_etat_appel(code: &str) -> TonEtat {
    match code {
        "ouvert" => TonEtat::Info,
        "clos" => TonEtat::Avertissement,
        "valide" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_marque(code: &str) -> String {
    MARQUES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| match code {
            "non_attendu_present" => "Présent, non attendu".to_string(),
            "vu" => "Vu".to_string(),
            "retard" => "En retard".to_string(),
            autre => autre.to_string(),
        })
}

pub fn ton_marque(code: &str) -> TonEtat {
    match code {
        "present" | "vu" | "non_attendu_present" => TonEtat::Ok,
        "absent" => TonEtat::Mal,
        "retard" | "infirmerie" | "parti" | "activite" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_nature_cas(code: &str) -> &'static str {
    match code {
        "non_retrouve" => "Élève non retrouvé",
        "non_rentre" => "Élève non rentré",
        "non_recupere" => "Élève non récupéré",
        "retard_retour" => "Retard de retour",
        "non_couvert" => "Attendu non couvert par l'appel du soir",
        _ => "Cas",
    }
}

/// Appel actuellement ouvert, puis clos, puis validés ; à état égal, par heure d'ouverture.
pub fn ordonner_appels(mut l: Vec<AppelDto>) -> Vec<AppelDto> {
    fn rang(e: &str) -> u8 {
        match e {
            "ouvert" => 0,
            "clos" => 1,
            _ => 2,
        }
    }
    l.sort_by(|a, b| {
        rang(&a.etat)
            .cmp(&rang(&b.etat))
            .then(a.ouvert_le.cmp(&b.ouvert_le))
    });
    l
}

/// « 12 / 48 pointés ».
pub fn avancement(pointes: i32, attendus: usize) -> String {
    format!("{pointes} / {attendus} pointés")
}

/// Nom affiché : jamais celui d'un élève protégé (le serveur ne l'envoie pas).
pub fn nom_ligne(l: &AppelLigneDto) -> String {
    if l.protege {
        return "Élève protégé".to_string();
    }
    match (l.prenom.as_deref(), l.nom.as_deref()) {
        (Some(p), Some(n)) => format!("{p} {n}"),
        (Some(x), None) | (None, Some(x)) => x.to_string(),
        (None, None) => "Élève".to_string(),
    }
}

pub fn nom_cas(c: &CasDto) -> String {
    if c.protege {
        return "Élève protégé".to_string();
    }
    match (c.prenom.as_deref(), c.nom.as_deref()) {
        (Some(p), Some(n)) => format!("{p} {n}"),
        (Some(x), None) | (None, Some(x)) => x.to_string(),
        (None, None) => "Élève".to_string(),
    }
}

/// Lieu : « Chambre 12 · lit 2 » (ou seulement la chambre, ou « Sans chambre »).
pub fn lieu_ligne(l: &AppelLigneDto) -> String {
    match (l.chambre_code.as_deref(), l.lit_numero) {
        (Some(c), Some(n)) => format!("Chambre {c} · lit {n}"),
        (Some(c), None) => format!("Chambre {c}"),
        _ => "Sans chambre".to_string(),
    }
}

/// Lignes regroupées par chambre (ordre d'apparition conservé, « Sans chambre » à la fin).
pub fn par_chambre(lignes: &[AppelLigneDto]) -> Vec<(String, Vec<AppelLigneDto>)> {
    let mut groupes: Vec<(String, Vec<AppelLigneDto>)> = Vec::new();
    let mut sans: Vec<AppelLigneDto> = Vec::new();
    for l in lignes {
        match l.chambre_code.as_deref() {
            Some(c) => match groupes.iter_mut().find(|(code, _)| code == c) {
                Some((_, v)) => v.push(l.clone()),
                None => groupes.push((c.to_string(), vec![l.clone()])),
            },
            None => sans.push(l.clone()),
        }
    }
    groupes.sort_by(|a, b| a.0.cmp(&b.0));
    if !sans.is_empty() {
        groupes.push(("Sans chambre".to_string(), sans));
    }
    groupes
}

/// Une ligne qui demande l'attention : conflit de pointage, marque contradictoire, élève non encore pointé.
pub fn alertes_ligne(l: &AppelLigneDto) -> Vec<&'static str> {
    let mut v = Vec::new();
    if non_attendu(&l.statut) {
        v.push("Non attendu cette nuit : ne le pointez que s'il est là.");
    }
    if l.conflit {
        v.push("Deux surveillants ont pointé cet élève en sens contraire : vérifiez.");
    }
    if l.renvoi_infirmerie {
        v.push("À l'infirmerie : voir l'infirmerie.");
    }
    if l.corrige {
        v.push("Pointage corrigé après coup.");
    }
    v
}

/// Seul un appel ouvert se pointe en un geste ; clos ou validé, la ligne propose « Corriger » avec un motif.
pub fn pointage_possible(etat: &str) -> bool {
    etat == "ouvert"
}

/// Clôture proposée sur un appel ouvert, validation sur un appel clos.
pub fn action_suivante(etat: &str) -> Option<&'static str> {
    match etat {
        "ouvert" => Some("Clore l'appel"),
        "clos" => Some("Valider l'appel"),
        _ => None,
    }
}

/// Compte-rendu d'une clôture ou d'une validation, en une phrase.
pub fn message_validation(urgence: &str, ecarts: i32, cas: i32) -> String {
    if ecarts == 0 {
        "Appel validé : aucun écart.".to_string()
    } else {
        format!("Appel validé ({urgence}) : {ecarts} écart(s), {cas} cas ouvert(s).")
    }
}

pub fn message_cloture(cas_ouverts: usize) -> String {
    if cas_ouverts == 0 {
        "Appel clos.".to_string()
    } else {
        format!("Appel clos : {cas_ouverts} cas ouvert(s) à traiter.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone, Utc};
    use uuid::Uuid;

    fn ligne(nom: &str, chambre: Option<&str>, lit: Option<i16>) -> AppelLigneDto {
        AppelLigneDto {
            eleve_id: Uuid::from_u128(7),
            nom: Some(nom.into()),
            prenom: Some("Léa".into()),
            protege: false,
            chambre_code: chambre.map(Into::into),
            lit_numero: lit,
            statut: "attendu".into(),
            motif_code: None,
            permission: None,
            marque: None,
            marque_a: None,
            marque_par_user_id: None,
            retour_attendu: None,
            conflit: false,
            marques_en_conflit: vec![],
            renvoi_infirmerie: false,
            corrige: false,
        }
    }

    fn appel(etat: &str, h: u32) -> AppelDto {
        AppelDto {
            id: Uuid::from_u128(7),
            nuit: NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(),
            type_appel: "soir".into(),
            perimetre: "internat".into(),
            batiment_id: None,
            zone_id: None,
            liste_id: None,
            etat: etat.into(),
            a_posteriori: false,
            ouvert_le: Utc.with_ymd_and_hms(2026, 12, 14, h, 0, 0).unwrap(),
            clos_le: None,
            valide_le: None,
            nb_attendus: 10,
            nb_ecarts: None,
            complement: 0,
        }
    }

    #[test]
    fn libelles_connus_et_inconnus() {
        assert_eq!(libelle_type_appel("soir"), "Appel du soir");
        assert_eq!(libelle_type_appel("autre"), "autre");
        assert_eq!(libelle_etat_appel("clos"), "Clos, à valider");
        assert_eq!(
            libelle_marque("non_attendu_present"),
            "Présent, non attendu"
        );
        assert_eq!(libelle_marque("present"), "Présent");
        assert_eq!(libelle_nature_cas("non_rentre"), "Élève non rentré");
        assert_eq!(libelle_perimetre("zone"), "Une zone");
    }

    #[test]
    fn tons_par_etat_et_marque() {
        assert_eq!(ton_etat_appel("valide"), TonEtat::Ok);
        assert_eq!(ton_etat_appel("clos"), TonEtat::Avertissement);
        assert_eq!(ton_marque("absent"), TonEtat::Mal);
        assert_eq!(ton_marque("present"), TonEtat::Ok);
        assert_eq!(ton_marque("zzz"), TonEtat::Neutre);
    }

    #[test]
    fn appels_ouverts_d_abord() {
        let l = ordonner_appels(vec![
            appel("valide", 20),
            appel("ouvert", 22),
            appel("clos", 21),
            appel("ouvert", 19),
        ]);
        let etats: Vec<&str> = l.iter().map(|a| a.etat.as_str()).collect();
        assert_eq!(etats, ["ouvert", "ouvert", "clos", "valide"]);
        assert!(l[0].ouvert_le < l[1].ouvert_le);
    }

    #[test]
    fn regroupement_par_chambre() {
        let l = vec![
            ligne("B", Some("12"), Some(2)),
            ligne("A", Some("11"), Some(1)),
            ligne("C", Some("12"), Some(1)),
            ligne("D", None, None),
        ];
        let g = par_chambre(&l);
        let codes: Vec<&str> = g.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(codes, ["11", "12", "Sans chambre"]);
        assert_eq!(g[1].1.len(), 2);
        assert_eq!(lieu_ligne(&l[0]), "Chambre 12 · lit 2");
        assert_eq!(lieu_ligne(&l[3]), "Sans chambre");
    }

    #[test]
    fn eleve_protege_jamais_nomme() {
        let mut l = ligne("Martin", Some("12"), Some(1));
        assert_eq!(nom_ligne(&l), "Léa Martin");
        l.protege = true;
        l.nom = None;
        l.prenom = None;
        assert_eq!(nom_ligne(&l), "Élève protégé");
    }

    #[test]
    fn avancement_et_actions() {
        assert_eq!(avancement(12, 48), "12 / 48 pointés");
        assert!(pointage_possible("ouvert"));
        assert!(!pointage_possible("clos"));
        assert_eq!(action_suivante("ouvert"), Some("Clore l'appel"));
        assert_eq!(action_suivante("clos"), Some("Valider l'appel"));
        assert_eq!(action_suivante("valide"), None);
        assert_eq!(message_cloture(0), "Appel clos.");
        assert_eq!(
            message_cloture(2),
            "Appel clos : 2 cas ouvert(s) à traiter."
        );
        assert_eq!(
            message_validation("U1", 0, 0),
            "Appel validé : aucun écart."
        );
        assert_eq!(
            message_validation("U3", 2, 1),
            "Appel validé (U3) : 2 écart(s), 1 cas ouvert(s)."
        );
    }

    #[test]
    fn alertes_de_ligne() {
        let mut l = ligne("A", Some("1"), Some(1));
        assert!(alertes_ligne(&l).is_empty());
        l.conflit = true;
        l.corrige = true;
        assert_eq!(alertes_ligne(&l).len(), 2);
    }

    #[test]
    fn un_eleve_non_attendu_n_a_que_la_marque_acceptee_par_le_serveur() {
        assert_eq!(marques_possibles("attendu").len(), MARQUES.len());
        for statut in ["retire", "non_attendu"] {
            assert_eq!(marques_possibles(statut)[0].0, "non_attendu_present");
            assert_eq!(marques_possibles(statut).len(), 1);
        }
    }
}
