//! Logique pure de l'écran du recouvrement (situations, crédits, remboursements) : aucune dépendance au navigateur.

use chrono::{DateTime, Utc};
use ent_types::paiements_recouvrement::RemboursementDto;
use ent_web_ui::TonEtat;

use crate::noyau::temps::date_heure_paris;

pub const SITUATIONS: [(&str, &str); 7] = [
    ("oubli", "Oubli (les relances continuent)"),
    ("contestation", "Contestation (relances suspendues)"),
    ("plan", "Plan d'apurement (relances suspendues)"),
    (
        "difficulte",
        "Difficulté de la famille (relances suspendues)",
    ),
    ("deuil", "Deuil (relances suspendues)"),
    ("conflit_parental", "Conflit parental (relances suspendues)"),
    ("procedure", "Procédure en cours (relances suspendues)"),
];

pub const ORIGINES: [(&str, &str); 4] = [
    ("excedent_bourse", "Excédent de bourse"),
    ("excedent_voyage", "Excédent de voyage"),
    ("caution", "Caution"),
    ("depart", "Départ de l'établissement"),
];

pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    format!(
        "{signe}{},{:02}\u{a0}€",
        centimes.abs() / 100,
        centimes.abs() % 100
    )
}

/// « 12,5 », « 12.50 », « 1 200,00 » → centimes. Refuse zéro, le négatif et plus de deux décimales.
pub fn montant_en_centimes(s: &str) -> Result<i64, &'static str> {
    let t: String = s
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}')
        .collect::<String>()
        .replace(',', ".");
    if t.is_empty() {
        return Err("Indiquez un montant en euros.");
    }
    let (entier, decimales) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if entier.is_empty() && decimales.is_empty()
        || decimales.len() > 2
        || !entier.chars().all(|c| c.is_ascii_digit())
        || !decimales.chars().all(|c| c.is_ascii_digit())
    {
        return Err("Montant invalide : euros et au plus deux décimales.");
    }
    let e: i64 = if entier.is_empty() {
        0
    } else {
        entier.parse().map_err(|_| "Montant trop grand.")?
    };
    let d: i64 = format!("{decimales:0<2}")
        .parse()
        .map_err(|_| "Montant invalide.")?;
    let total = e
        .checked_mul(100)
        .and_then(|x| x.checked_add(d))
        .ok_or("Montant trop grand.")?;
    if total <= 0 {
        return Err("Le montant doit être positif.");
    }
    if total > 100_000_000 {
        return Err("Montant trop grand (1 000 000 € au plus).");
    }
    Ok(total)
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "a_valider" => "À valider (N3)",
        "attente_seconde_validation" => "En attente de la seconde validation",
        "valide" => "Validé : à remettre",
        "remis" => "Remis : exécution à constater",
        "execute" => "Exécuté",
        "annule" => "Annulé",
        "rejete" => "Rejeté par la banque : montant rendu au crédit",
        _ => "Inconnu",
    }
}

/// « le vendredi 25 décembre, 11:39 » (heure de Paris), au milieu d'une phrase.
pub fn le_jour(utc: DateTime<Utc>) -> String {
    format!("le {}", date_heure_paris(utc).to_lowercase())
}

/// Le bouton de validation dit laquelle des deux validations il donne.
pub fn libelle_valider(statut: &str) -> &'static str {
    match statut {
        "attente_seconde_validation" => "Donner la seconde validation",
        _ => "Valider (N3)",
    }
}

/// La remise à la banque est-elle encore retenue par le délai de 48 heures d'un IBAN récent ?
pub fn remise_retenue(r: &RemboursementDto, maintenant: DateTime<Utc>) -> bool {
    r.remise_possible_le.is_some_and(|le| le > maintenant)
}

/// Ce qui reste à faire, et pourquoi, tant qu'une seconde personne ou le délai de 48 heures retient le remboursement.
pub fn consigne_second_regard(
    r: &RemboursementDto,
    maintenant: DateTime<Utc>,
) -> Option<(&'static str, String)> {
    let iban_recent = r.second_regard_motif.as_deref() == Some("iban_recent");
    let raison = match r.second_regard_motif.as_deref() {
        Some("iban_recent") => "Le compte bancaire est enregistré depuis moins de 30 jours.",
        Some("cumul") => {
            "Le seuil est dépassé avec les autres remboursements des 30 derniers jours."
        }
        _ => "Le montant dépasse le seuil de l'établissement.",
    };
    let retenue = r
        .remise_possible_le
        .filter(|_| remise_retenue(r, maintenant));
    match r.statut.as_str() {
        "a_valider" if r.seconde_validation_requise => Some((
            "Deux personnes, autres que celle qui a fait la demande, doivent valider",
            if iban_recent {
                format!("{raison} Le payeur est prévenu dès la première validation, et la remise à la banque attend 48 heures pour qu'il puisse réagir. Si vous n'êtes que deux, la famille peut faire elle-même la demande depuis son espace, ou remboursez par chèque.")
            } else {
                raison.to_string()
            },
        )),
        "attente_seconde_validation" => {
            let premiere = r
                .valide_1_le
                .map(|le| format!(" Première validation donnée {}.", le_jour(le)))
                .unwrap_or_default();
            let delai = retenue
                .map(|le| {
                    format!(
                        " La seconde validation peut être donnée dès maintenant ; la remise à la banque sera possible 48 heures après la première, {}.",
                        le_jour(le)
                    )
                })
                .unwrap_or_default();
            Some((
                "Une autre personne doit donner la seconde validation",
                format!("{raison}{premiere} Ni cette personne ni celle qui a fait la demande ne peuvent donner la seconde.{delai}"),
            ))
        }
        "valide" => retenue.map(|le| {
            (
                "Validé, remise à la banque retenue 48 heures",
                format!(
                    "{raison} Le payeur est prévenu et a le temps de réagir. Remise possible {}.",
                    le_jour(le)
                ),
            )
        }),
        _ => None,
    }
}

pub fn ton_statut(s: &str) -> TonEtat {
    match s {
        "execute" => TonEtat::Ok,
        "annule" => TonEtat::Neutre,
        "rejete" => TonEtat::Avertissement,
        "a_valider" | "attente_seconde_validation" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_mode(m: &str) -> &'static str {
    match m {
        "virement" => "Virement vers l'IBAN du mandat",
        "cheque" => "Chèque",
        _ => "Inconnu",
    }
}

/// Ce que la famille lit d'un remboursement (sans le vocabulaire interne).
pub fn libelle_statut_famille(s: &str) -> &'static str {
    match s {
        "a_valider" | "attente_seconde_validation" => "Demande reçue, en cours de validation",
        "valide" => "Validé, en cours d'envoi",
        "remis" => "Envoyé à la banque, en attente d'exécution",
        "execute" => "Effectué",
        "annule" => "Annulé",
        "rejete" => "Non abouti : le montant est de nouveau disponible",
        _ => "Inconnu",
    }
}

pub fn jour_valide(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_en_euros() {
        assert_eq!(montant_en_centimes("12,5"), Ok(1250));
        assert_eq!(montant_en_centimes("12.50"), Ok(1250));
        assert_eq!(montant_en_centimes("1 200,00"), Ok(120_000));
        assert_eq!(montant_en_centimes("0,01"), Ok(1));
        assert!(montant_en_centimes("0").is_err());
        assert!(montant_en_centimes("-3").is_err());
        assert!(montant_en_centimes("1,234").is_err());
        assert!(montant_en_centimes("abc").is_err());
        assert!(montant_en_centimes("").is_err());
        assert!(montant_en_centimes("2000000").is_err());
    }

    #[test]
    fn affichage_en_euros() {
        assert_eq!(euros(1250), "12,50\u{a0}€");
        assert_eq!(euros(5), "0,05\u{a0}€");
        assert_eq!(euros(-1250), "-12,50\u{a0}€");
    }

    #[test]
    fn libelles_connus() {
        for s in [
            "a_valider",
            "attente_seconde_validation",
            "valide",
            "remis",
            "execute",
            "annule",
            "rejete",
        ] {
            assert_ne!(libelle_statut(s), "Inconnu");
            assert_ne!(libelle_statut_famille(s), "Inconnu");
        }
        assert_eq!(libelle_mode("paypal"), "Inconnu");
        assert!(jour_valide("2026-12-13"));
        assert!(!jour_valide("13/12/2026"));
    }

    fn remboursement(statut: &str, motif: Option<&str>) -> RemboursementDto {
        let instant = |s: &str| Some(s.parse::<DateTime<Utc>>().unwrap());
        let recent = motif == Some("iban_recent") && statut != "a_valider";
        RemboursementDto {
            id: uuid::Uuid::nil(),
            numero: 1,
            credit_id: uuid::Uuid::nil(),
            foyer_id: uuid::Uuid::nil(),
            montant_centimes: 5000,
            mode: "virement".into(),
            statut: statut.into(),
            iban_masque: None,
            en_lot: false,
            titulaire_mandat: None,
            seconde_validation_requise: motif.is_some(),
            second_regard_motif: motif.map(Into::into),
            remise_possible_le: if recent {
                instant("2026-12-27T09:00:00Z")
            } else {
                None
            },
            demande_le: instant("2026-12-24T08:00:00Z").unwrap(),
            valide_1_le: if statut == "a_valider" {
                None
            } else {
                instant("2026-12-25T09:00:00Z")
            },
            valide_2_le: None,
            remis_le: None,
            reference_remise: None,
            execute_le: None,
            execute_mention: None,
            motif_annulation: None,
            rejete_le: None,
            motif_rejet: None,
        }
    }

    #[test]
    fn iban_recent_dit_qui_valide_et_quand_la_remise_est_possible() {
        let avant: DateTime<Utc> = "2026-12-26T09:00:00Z".parse().unwrap();
        let apres: DateTime<Utc> = "2026-12-27T09:00:00Z".parse().unwrap();
        let r = remboursement("a_valider", Some("iban_recent"));
        let (titre, texte) = consigne_second_regard(&r, avant).unwrap();
        assert!(titre.contains("Deux personnes") && texte.contains("48 heures"));

        let r = remboursement("attente_seconde_validation", Some("iban_recent"));
        let (titre, texte) = consigne_second_regard(&r, avant).unwrap();
        assert!(titre.contains("autre personne"));
        // Heure de Paris, en hiver : 9 h UTC se lit 10 h.
        assert!(
            texte.contains("27 décembre") && texte.contains("10:00"),
            "{texte}"
        );
        assert!(texte.contains("dès maintenant"));

        let r = remboursement("valide", Some("iban_recent"));
        assert!(remise_retenue(&r, avant));
        assert!(consigne_second_regard(&r, avant).is_some());
        assert!(
            !remise_retenue(&r, apres),
            "à l'heure dite, la remise s'ouvre"
        );
        assert_eq!(consigne_second_regard(&r, apres), None);
    }

    #[test]
    fn sans_second_regard_aucune_consigne() {
        let le: DateTime<Utc> = "2026-12-26T09:00:00Z".parse().unwrap();
        for s in ["a_valider", "valide", "remis", "execute", "annule"] {
            assert_eq!(consigne_second_regard(&remboursement(s, None), le), None);
        }
        let r = remboursement("attente_seconde_validation", Some("cumul"));
        let (_, texte) = consigne_second_regard(&r, le).unwrap();
        assert!(texte.contains("30 derniers jours") && !texte.contains("48 heures"));
        assert_ne!(
            libelle_valider("a_valider"),
            libelle_valider("attente_seconde_validation")
        );
    }

    #[test]
    fn la_famille_ne_lit_aucun_vocabulaire_interne() {
        for s in ["a_valider", "attente_seconde_validation", "valide", "remis"] {
            let l = libelle_statut_famille(s);
            assert!(!l.contains("N3") && !l.contains("seconde"), "{l}");
        }
    }
}
