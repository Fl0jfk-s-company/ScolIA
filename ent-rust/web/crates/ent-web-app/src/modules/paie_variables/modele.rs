//! Logique d'écran pure des variables de paie (socle 49, lots RH-W1 à RH-W3 : temps et variables) : libellés, montants,
//! règles d'affichage des gestes. Le serveur reste l'autorité (droits, jamais pour sa propre paie, gel d'une période arrêtée).

use chrono::{Datelike, NaiveDate};
use ent_types::paie_rh::{AnomaliePeriodeDto, SalarieDto, VariableDto};
use ent_web_ui::TonEtat;

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// « Maud Fontaine (matricule M12) » : un matricule seul ne suffit pas à reconnaître quelqu'un. « Matricule M12 » sans nom.
pub fn libelle_salarie(s: &SalarieDto) -> String {
    match &s.nom {
        Some(nom) => format!("{nom} (matricule {})", s.matricule),
        None => format!("Matricule {}", s.matricule),
    }
}

/// « décembre 2026 » à partir d'un jour quelconque du mois.
pub fn libelle_mois_annee(d: NaiveDate) -> String {
    format!("{} {}", MOIS[d.month0() as usize], d.year())
}

pub fn libelle_etat_periode(code: &str) -> &'static str {
    match code {
        "ouverte" => "Ouverte",
        "arretee" => "Arrêtée",
        _ => "État inconnu",
    }
}

pub fn ton_periode(code: &str) -> TonEtat {
    match code {
        "arretee" => TonEtat::Ok,
        "ouverte" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_variable(code: &str) -> &'static str {
    match code {
        "brouillon" => "À valider",
        "validee" => "Validée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn ton_variable(code: &str) -> TonEtat {
    match code {
        "validee" => TonEtat::Ok,
        "brouillon" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_source(code: &str) -> &'static str {
    match code {
        "absp_element" => "Absence ou élément de paie",
        "rh_heure" => "Heure déclarée",
        "decision" => "Décision de la direction",
        "manuelle" => "Saisie à la main",
        _ => "Source inconnue",
    }
}

/// Montant en centimes : « 12,50 € », « -30,00 € ».
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    format!("{signe}{},{:02} €", a / 100, a % 100)
}

/// Quantité d'une variable selon son unité : `heure` et `jour` en millièmes, `centimes` en euros.
pub fn phrase_quantite(unite: &str, q: i64) -> String {
    let signe = if q < 0 { "-" } else { "" };
    let a = q.unsigned_abs();
    match unite {
        "heure" => format!("{signe}{},{:02} h", a / 1000, (a % 1000) / 10),
        "jour" => format!("{signe}{},{:03} j", a / 1000, a % 1000),
        "centimes" => euros(q),
        _ => q.to_string(),
    }
}

/// « 12,50 » ou « 12.5 » → 1250 centimes ; refuse le négatif, le zéro et plus de deux décimales.
pub fn montant_en_centimes(texte: &str) -> Option<i64> {
    // Un montant collé d'un tableur porte souvent des espaces insécables (U+00A0, U+202F).
    let t = texte.replace(char::is_whitespace, "").replace(',', ".");
    if t.is_empty() || t.starts_with('-') {
        return None;
    }
    let (ent, dec) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if ent.is_empty()
        || dec.len() > 2
        || !ent.chars().all(|c| c.is_ascii_digit())
        || !dec.chars().all(|c| c.is_ascii_digit())
        || ent.len() > 9
    {
        return None;
    }
    let e: i64 = ent.parse().ok()?;
    let d: i64 = match dec.len() {
        0 => 0,
        1 => dec.parse::<i64>().ok()? * 10,
        _ => dec.parse().ok()?,
    };
    let total = e * 100 + d;
    (total > 0).then_some(total)
}

/// Décider une prime pose aussitôt la variable : il faut les deux droits (`paie.variables.gerer` et `.decider`).
pub fn peut_decider_prime(gerer: bool, decider: bool) -> bool {
    gerer && decider
}

/// Mois choisi (« AAAA-MM ») ; vide : le mois en cours ; illisible : refus expliqué.
pub fn mois_demande(saisie: &str, aujourd_hui: NaiveDate) -> Result<NaiveDate, &'static str> {
    let s = saisie.trim();
    if s.is_empty() {
        return Ok(aujourd_hui);
    }
    NaiveDate::parse_from_str(&format!("{s}-01"), "%Y-%m-%d")
        .map_err(|_| "Mois illisible (attendu AAAA-MM).")
}

/// Durée en heures et minutes saisie en centièmes d'heure : « 1,5 » → 150. Refuse le négatif, le zéro et plus de 24 h.
pub fn heures_en_centiemes(texte: &str) -> Option<i32> {
    let c = montant_en_centimes(texte)?;
    (c <= 2400).then_some(c as i32)
}

pub fn phrase_heures(centi: i32) -> String {
    format!("{},{:02} h", centi / 100, centi % 100)
}

pub fn libelle_nature_heure(code: &str) -> &'static str {
    match code {
        "complementaire" => "Heure complémentaire",
        "supplementaire" => "Heure supplémentaire",
        _ => "Heure",
    }
}

pub fn libelle_etat_heure(code: &str) -> &'static str {
    match code {
        "demandee" => "À valider",
        "validee" => "Validée",
        "refusee" => "Refusée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn libelle_rubrique(code: &str) -> &'static str {
    match code {
        "retenue" => "Retenue",
        "acompte" => "Acompte",
        "avance" => "Avance sur salaire",
        "indemnite_transport" => "Indemnité de transport",
        "prime" => "Prime",
        "indemnite" => "Indemnité",
        _ => "Autre rubrique",
    }
}

/// Motif libre : 3 à 300 caractères (le serveur revérifie).
pub fn motif_valide(m: &str) -> bool {
    (3..=300).contains(&m.trim().chars().count())
}

pub fn libelle_anomalie(code: &str) -> &'static str {
    match code {
        "prime_sans_decision" => "Prime sans décision de la direction",
        "manuelle_sans_motif" => "Saisie à la main sans motif",
        "double_source" => "Même fait compté deux fois",
        "heures_non_validees" => "Heures non validées",
        "variable_salarie_sorti" => "Variable d'un salarié sorti",
        "heures_hors_limites" => "Heures hors limites",
        "ecart_mois_precedent" => "Écart important avec le mois précédent",
        _ => "Anomalie",
    }
}

pub fn ton_anomalie(a: &AnomaliePeriodeDto) -> TonEtat {
    if a.motivee {
        TonEtat::Neutre
    } else if a.gravite == "bloquante" {
        TonEtat::Mal
    } else {
        TonEtat::Avertissement
    }
}

/// Nombre d'anomalies bloquantes encore sans motif.
pub fn bloquantes_a_motiver(l: &[AnomaliePeriodeDto]) -> usize {
    l.iter()
        .filter(|a| a.gravite == "bloquante" && !a.motivee)
        .count()
}

/// Le bouton « Arrêter » n'est proposé que sur une période ouverte sans anomalie bloquante non motivée.
pub fn peut_proposer_arret(etat_periode: &str, anomalies: &[AnomaliePeriodeDto]) -> bool {
    etat_periode == "ouverte" && bloquantes_a_motiver(anomalies) == 0
}

/// Une variable vivante peut être annulée tant que la période est ouverte.
pub fn peut_annuler(etat_periode: &str, v: &VariableDto) -> bool {
    etat_periode == "ouverte" && v.etat != "annulee"
}

/// Une variable vivante peut être contestée par le salarié tant que la période est ouverte.
pub fn peut_contester(etat_periode: &str, v: &VariableDto) -> bool {
    etat_periode == "ouverte" && v.etat != "annulee"
}

/// Résumé d'une collecte : « 3 variable(s) créée(s), 1 annulée(s) ».
pub fn phrase_collecte(creees: u32, annulees: u32) -> String {
    if creees == 0 && annulees == 0 {
        "Rien de nouveau : les variables sont à jour.".to_string()
    } else {
        format!("{creees} variable(s) créée(s), {annulees} annulée(s).")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn anomalie(gravite: &str, motivee: bool) -> AnomaliePeriodeDto {
        AnomaliePeriodeDto {
            code: "prime_sans_decision".into(),
            gravite: gravite.into(),
            salarie_id: Uuid::nil(),
            message: String::new(),
            motivee,
        }
    }

    fn variable(etat: &str) -> VariableDto {
        VariableDto {
            id: Uuid::nil(),
            salarie_id: Uuid::nil(),
            rubrique_code: "retenue".into(),
            rubrique_libelle: "Retenue".into(),
            unite: "centimes".into(),
            quantite: -3000,
            mois_fait: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            regularisation: false,
            source_type: "manuelle".into(),
            etat: etat.into(),
        }
    }

    #[test]
    fn montants_saisis() {
        assert_eq!(montant_en_centimes("12,50"), Some(1250));
        assert_eq!(montant_en_centimes("12.5"), Some(1250));
        assert_eq!(montant_en_centimes(" 7 "), Some(700));
        assert_eq!(montant_en_centimes("0"), None);
        assert_eq!(montant_en_centimes("-3"), None);
        assert_eq!(montant_en_centimes("1,234"), None);
        assert_eq!(montant_en_centimes("abc"), None);
        assert_eq!(montant_en_centimes(""), None);
        assert_eq!(montant_en_centimes(",5"), None);
    }

    #[test]
    fn montants_colles_avec_espaces_insecables() {
        assert_eq!(montant_en_centimes("1\u{202f}234,56"), Some(123_456));
        assert_eq!(montant_en_centimes("1\u{a0}234,5\u{a0}"), Some(123_450));
    }

    #[test]
    fn prime_demande_les_deux_droits() {
        assert!(peut_decider_prime(true, true));
        assert!(!peut_decider_prime(false, true));
        assert!(!peut_decider_prime(true, false));
    }

    #[test]
    fn mois_choisi_ou_en_cours() {
        let j = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
        assert_eq!(mois_demande("", j), Ok(j));
        assert_eq!(
            mois_demande("2026-11", j),
            Ok(NaiveDate::from_ymd_opt(2026, 11, 1).unwrap())
        );
        assert!(mois_demande("2026-13", j).is_err());
    }

    #[test]
    fn heures_saisies() {
        assert_eq!(heures_en_centiemes("1,5"), Some(150));
        assert_eq!(heures_en_centiemes("24"), Some(2400));
        assert_eq!(heures_en_centiemes("25"), None);
        assert_eq!(phrase_heures(150), "1,50 h");
    }

    #[test]
    fn phrases_de_quantite() {
        assert_eq!(phrase_quantite("heure", 1500), "1,50 h");
        assert_eq!(phrase_quantite("jour", 2500), "2,500 j");
        assert_eq!(phrase_quantite("centimes", -3000), "-30,00 €");
        assert_eq!(phrase_quantite("heure", -250), "-0,25 h");
        assert_eq!(euros(5), "0,05 €");
    }

    #[test]
    fn mois_en_lettres() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        assert_eq!(libelle_mois_annee(d), "décembre 2026");
    }

    #[test]
    fn arret_propose_seulement_si_les_bloquantes_sont_motivees() {
        let l = [
            anomalie("bloquante", false),
            anomalie("avertissement", false),
        ];
        assert_eq!(bloquantes_a_motiver(&l), 1);
        assert!(!peut_proposer_arret("ouverte", &l));
        let l = [
            anomalie("bloquante", true),
            anomalie("avertissement", false),
        ];
        assert!(peut_proposer_arret("ouverte", &l));
        assert!(!peut_proposer_arret("arretee", &l));
        assert_eq!(ton_anomalie(&l[0]), TonEtat::Neutre);
        assert_eq!(ton_anomalie(&l[1]), TonEtat::Avertissement);
    }

    #[test]
    fn gestes_sur_une_variable() {
        assert!(peut_annuler("ouverte", &variable("validee")));
        assert!(!peut_annuler("arretee", &variable("validee")));
        assert!(!peut_annuler("ouverte", &variable("annulee")));
        assert!(peut_contester("ouverte", &variable("brouillon")));
        assert!(!peut_contester("arretee", &variable("brouillon")));
    }

    #[test]
    fn motif_borne() {
        assert!(!motif_valide("ab"));
        assert!(motif_valide("abc"));
        assert!(!motif_valide(&"x".repeat(301)));
    }

    #[test]
    fn collecte_en_phrase() {
        assert!(phrase_collecte(0, 0).starts_with("Rien"));
        assert_eq!(
            phrase_collecte(3, 1),
            "3 variable(s) créée(s), 1 annulée(s)."
        );
    }

    #[test]
    fn un_salarie_se_reconnait_a_son_nom() {
        let mut s = SalarieDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            employeur_id: Uuid::nil(),
            matricule: "M12".into(),
            nom: Some("Maud Fontaine".into()),
            nir_masque: String::new(),
            iban_masque: None,
            iban_en_attente: false,
            opposition_bulletin_electronique: false,
            cree_le: chrono::DateTime::UNIX_EPOCH,
        };
        assert_eq!(libelle_salarie(&s), "Maud Fontaine (matricule M12)");
        s.nom = None;
        assert_eq!(libelle_salarie(&s), "Matricule M12");
    }
}
