//! Logique pure de l'écran des prélèvements (aucune dépendance au navigateur).

use ent_types::paiements_prelevements::LotDto;
use ent_web_ui::TonEtat;

/// `12 345,60 €` (espace insécable avant l'euro, séparateur de milliers fin).
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let abs = centimes.unsigned_abs();
    let entier = (abs / 100).to_string();
    let mut groupes = Vec::new();
    let octets = entier.as_bytes();
    let mut fin = octets.len();
    while fin > 3 {
        groupes.push(&entier[fin - 3..fin]);
        fin -= 3;
    }
    groupes.push(&entier[..fin]);
    groupes.reverse();
    format!(
        "{signe}{},{:02}\u{a0}€",
        groupes.join("\u{202f}"),
        abs % 100
    )
}

pub fn libelle_etat_creancier(etat: &str) -> &'static str {
    match etat {
        "en_attente_second" => "Attend la seconde validation",
        "actif" => "Actif",
        "remplace" => "Remplacé",
        "refuse" => "Refusé",
        _ => "Inconnu",
    }
}

pub fn ton_etat_creancier(etat: &str) -> TonEtat {
    match etat {
        "actif" => TonEtat::Ok,
        "en_attente_second" => TonEtat::Avertissement,
        "refuse" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_statut_prenotification(statut: &str) -> &'static str {
    match statut {
        "a_remettre" => "À remettre",
        "remise_prouvee" => "Remise prouvée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn ton_statut_prenotification(statut: &str) -> TonEtat {
    match statut {
        "remise_prouvee" => TonEtat::Ok,
        "a_remettre" => TonEtat::Avertissement,
        "annulee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_statut_lot(statut: &str) -> &'static str {
    match statut {
        "prepare" => "Préparé",
        "attente_seconde_validation" => "Attend la seconde validation",
        "valide" => "Validé",
        "remis" => "Remis à la banque",
        "execute" => "Exécuté",
        "annule" => "Annulé",
        _ => "Inconnu",
    }
}

pub fn ton_statut_lot(statut: &str) -> TonEtat {
    match statut {
        "execute" | "valide" | "remis" => TonEtat::Ok,
        "prepare" | "attente_seconde_validation" => TonEtat::Avertissement,
        "annule" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// Explication en clair d'un foyer écarté du lot.
pub fn libelle_ecart(code: &str) -> &'static str {
    match code {
        "paiement_manuel" => "Réglé autrement",
        "mandat_absent" => "Aucun mandat actif",
        "mandat_suspendu" => "Mandat suspendu",
        "mandat_caduc" => "Mandat caduc",
        "mandat_autre_creancier" => "Mandat d'un autre créancier",
        "plan_apurement" => "Plan d'apurement en cours",
        "dossier_suspendu" => "Dossier suspendu",
        "sans_prenotification" => "Pré-notification non prouvée",
        "prenotification_inadaptee" => "Pré-notification à refaire (montant ou date)",
        "deja_presentee" => "Déjà présenté",
        "date_trop_proche" => "Échéance trop proche",
        "reporte_comptabilite" => "Retiré par la comptabilité",
        "demande_famille" => "La famille a signalé une difficulté",
        "retire_a_la_main" => "Famille retirée à la main",
        "prelevement_historique" => "Prélèvement historique en cours",
        _ => "Écarté",
    }
}

/// Actions proposées selon l'état du lot : (valider, fichier, remettre, constater, annuler).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionsLot {
    pub valider: bool,
    pub fichier: bool,
    pub remettre: bool,
    pub constater: bool,
    pub annuler: bool,
    /// Fichier déjà produit : l'annulation exige d'attester qu'il n'a pas été déposé à la banque.
    pub attester_non_depot: bool,
}

pub fn actions_lot(statut: &str, fichier_produit: bool) -> ActionsLot {
    ActionsLot {
        valider: matches!(statut, "prepare" | "attente_seconde_validation"),
        fichier: matches!(statut, "valide" | "remis"),
        remettre: statut == "valide",
        constater: statut == "remis",
        annuler: matches!(statut, "prepare" | "attente_seconde_validation" | "valide"),
        attester_non_depot: statut == "valide" && fichier_produit,
    }
}

/// Phrase de synthèse d'un lot : nombre de lignes, total, foyers écartés.
pub fn synthese_lot(l: &LotDto) -> String {
    let lignes = if l.nb_lignes == 1 {
        "1 prélèvement".to_string()
    } else {
        format!("{} prélèvements", l.nb_lignes)
    };
    let mut s = format!("{lignes} pour {}", euros(l.total_centimes));
    if l.nb_ecartes > 0 {
        s.push_str(&format!(
            ", {} foyer{} écarté{}",
            l.nb_ecartes,
            if l.nb_ecartes > 1 { "s" } else { "" },
            if l.nb_ecartes > 1 { "s" } else { "" }
        ));
    }
    if l.seconde_validation_requise {
        s.push_str(&format!(
            " (seconde validation au-delà de {})",
            euros(l.seuil_seconde_validation_centimes)
        ));
    }
    s
}

/// Mois attendu par le serveur : `AAAA-MM`.
pub fn mois_recevable(mois: &str) -> bool {
    let m = mois.trim();
    let b = m.as_bytes();
    b.len() == 7
        && b[4] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && matches!(
            &m[5..],
            "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12"
        )
}

/// Contrôle de saisie du créancier avant envoi (le serveur contrôle encore : ICS, clé de l'IBAN).
pub fn creancier_recevable(
    nom: &str,
    ics: &str,
    iban: &str,
    rue: &str,
    code_postal: &str,
    ville: &str,
) -> Result<(), &'static str> {
    if nom.trim().is_empty() {
        return Err("Indiquez le nom du créancier.");
    }
    if ics.trim().is_empty() {
        return Err("Indiquez l'identifiant créancier SEPA (ICS).");
    }
    let net: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    if net.len() < 15 || net.len() > 34 || !net.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("L'IBAN saisi n'est pas valide.");
    }
    if rue.trim().is_empty() || code_postal.trim().is_empty() || ville.trim().is_empty() {
        return Err("L'adresse du créancier est obligatoire (rue, code postal, ville).");
    }
    Ok(())
}

/// Adresse `data:` pour enregistrer le fichier reçu (encodage pour cent hors `A-Za-z0-9-_.~`).
pub fn lien_telechargement(contenu: &str, type_mime: &str) -> String {
    let mut out = format!("data:{type_mime};charset=utf-8,");
    for b in contenu.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            autre => out.push_str(&format!("%{autre:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_en_euros_avec_milliers() {
        assert_eq!(euros(0), "0,00\u{a0}€");
        assert_eq!(euros(123_456), "1\u{202f}234,56\u{a0}€");
        assert_eq!(euros(-5), "-0,05\u{a0}€");
        assert_eq!(euros(100_000_000), "1\u{202f}000\u{202f}000,00\u{a0}€");
    }

    #[test]
    fn libelles_couvrent_tous_les_etats() {
        for s in ["en_attente_second", "actif", "remplace", "refuse"] {
            assert_ne!(libelle_etat_creancier(s), "Inconnu", "{s}");
        }
        for s in ["a_remettre", "remise_prouvee", "annulee"] {
            assert_ne!(libelle_statut_prenotification(s), "Inconnu", "{s}");
        }
        for s in [
            "prepare",
            "attente_seconde_validation",
            "valide",
            "remis",
            "execute",
            "annule",
        ] {
            assert_ne!(libelle_statut_lot(s), "Inconnu", "{s}");
        }
        for c in [
            "paiement_manuel",
            "mandat_absent",
            "mandat_suspendu",
            "mandat_caduc",
            "mandat_autre_creancier",
            "plan_apurement",
            "dossier_suspendu",
            "sans_prenotification",
            "prenotification_inadaptee",
            "deja_presentee",
            "date_trop_proche",
            "prelevement_historique",
            "reporte_comptabilite",
        ] {
            assert_ne!(libelle_ecart(c), "Écarté", "{c}");
        }
    }

    #[test]
    fn actions_selon_l_etat_du_lot() {
        assert!(
            actions_lot("prepare", false).valider
                && actions_lot("prepare", false).annuler
                && !actions_lot("prepare", false).fichier
        );
        let v = actions_lot("valide", false);
        assert!(v.fichier && v.remettre && v.annuler && !v.valider && !v.constater);
        let r = actions_lot("remis", true);
        assert!(r.fichier && r.constater && !r.annuler && !r.remettre);
        let e = actions_lot("execute", true);
        assert!(!e.valider && !e.fichier && !e.remettre && !e.constater && !e.annuler);
        assert!(!actions_lot("annule", true).annuler);
    }

    /// Un lot dont le fichier existe garde une issue : annulation avec attestation, ou dépôt déclaré à sa date.
    #[test]
    fn fichier_produit_l_annulation_demande_une_attestation() {
        let v = actions_lot("valide", true);
        assert!(v.annuler && v.attester_non_depot && v.remettre);
        assert!(!actions_lot("valide", false).attester_non_depot);
        assert!(!actions_lot("remis", true).attester_non_depot);
    }

    #[test]
    fn mois_au_format_attendu() {
        assert!(mois_recevable("2027-03"));
        assert!(mois_recevable(" 2027-12 "));
        assert!(!mois_recevable("2027-13"));
        assert!(!mois_recevable("2027-3"));
        assert!(!mois_recevable("03/2027"));
    }

    #[test]
    fn saisie_du_creancier() {
        let ok = |n, i, b, r, c, v| creancier_recevable(n, i, b, r, c, v);
        assert!(ok(
            "OGEC",
            "FR12ZZZ123456",
            "FR14 2004 1010 0505 0001 3M02 606",
            "1 rue X",
            "76000",
            "Rouen"
        )
        .is_ok());
        assert!(ok(
            " ",
            "FR12ZZZ123456",
            "FR14 2004 1010 0505 0001 3M02 606",
            "r",
            "c",
            "v"
        )
        .is_err());
        assert!(ok(
            "OGEC",
            "",
            "FR14 2004 1010 0505 0001 3M02 606",
            "r",
            "c",
            "v"
        )
        .is_err());
        assert!(ok("OGEC", "FR12ZZZ123456", "FR14", "r", "c", "v").is_err());
        assert!(ok(
            "OGEC",
            "FR12ZZZ123456",
            "FR14 2004 1010 0505 0001 3M02 606",
            "r",
            "",
            "v"
        )
        .is_err());
    }

    #[test]
    fn lien_encode_le_xml() {
        let l = lien_telechargement("<a b=\"1\"/>", "application/xml");
        assert!(l.starts_with("data:application/xml;charset=utf-8,"));
        assert!(l.ends_with("%3Ca%20b%3D%221%22%2F%3E"));
    }
}
