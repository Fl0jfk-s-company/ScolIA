//! Logique d'écran pure des écrans RH9 et RH23 à RH26 : libellés, saisies et exports. Les règles restent au serveur.

use chrono::NaiveDate;

pub const REGIMES: [(&str, &str); 8] = [
    ("droit_prive_ccn", "Droit privé, convention collective"),
    ("droit_prive_code_travail", "Droit privé, Code du travail"),
    ("droit_public_contractuel", "Droit public, contractuel"),
    ("agent_public_etat", "Agent public de l'État"),
    ("fonctionnaire_territorial", "Fonctionnaire territorial"),
    (
        "maitre_agree_contrat_simple",
        "Maître agréé (contrat simple)",
    ),
    ("volontaire", "Volontaire"),
    ("benevole", "Bénévole"),
];
pub const PAYEURS: [(&str, &str); 8] = [
    ("organisme_gestion", "Organisme de gestion"),
    ("etat_rectorat", "État (rectorat)"),
    ("etat_dsden", "État (DSDEN)"),
    ("eple_mutualisateur", "Établissement mutualisateur"),
    ("eple_lui_meme", "L'établissement lui-même"),
    ("dgfip_paye_a_facon", "DGFiP (paye à façon)"),
    ("collectivite", "Collectivité"),
    ("aucun", "Aucun"),
];
pub const TRAITEMENTS: [(&str, &str); 4] = [
    ("paie", "Paie"),
    ("suivi_etat", "Suivi et état mensuel"),
    ("suivi", "Suivi seul"),
    ("rien", "Rien"),
];
pub const NATURES_ENGAGEMENT: [(&str, &str); 19] = [
    ("a_preciser", "Nature à préciser"),
    ("titulaire", "Titulaire"),
    ("stagiaire", "Stagiaire"),
    ("contractuel", "Contractuel"),
    ("vacataire", "Vacataire"),
    ("maitre_contractuel", "Maître contractuel"),
    ("maitre_agree", "Maître agréé"),
    ("delegue_auxiliaire", "Délégué auxiliaire"),
    ("aed", "AED"),
    ("aesh", "AESH"),
    ("assistant_langue", "Assistant de langue"),
    ("salarie_organisme", "Salarié de l'organisme de gestion"),
    ("agent_collectivite", "Agent de la collectivité"),
    ("mis_a_disposition", "Mis à disposition"),
    ("intervenant", "Intervenant"),
    ("benevole", "Bénévole"),
    ("service_civique", "Service civique"),
    ("apprenti", "Apprenti"),
    ("stagiaire_ecole", "Stagiaire d'école"),
];
/// Anomalies rendues par le contrôle d'un état, dites en clair.
pub const ANOMALIES_ETAT: [(&str, &str); 4] = [
    ("etat_vide", "L'état ne contient aucune ligne"),
    (
        "engagement_sans_regime",
        "Engagement sans régime confirmé à la date de la ligne",
    ),
    ("contrat_echu", "Contrat terminé avant le mois de l'état"),
    (
        "ecart_mois_precedent",
        "Service fait le mois précédent, absent ce mois-ci",
    ),
];
pub const NATURES_PAYEUR: [(&str, &str); 5] = [
    ("etat_rectorat", "État (rectorat)"),
    ("etat_dsden", "État (DSDEN)"),
    ("eple_mutualisateur", "Établissement mutualisateur"),
    ("dgfip_paye_a_facon", "DGFiP (paye à façon)"),
    ("collectivite", "Collectivité"),
];
pub const FORMATS_PAYEUR: [(&str, &str); 3] = [
    ("fichier", "Fichier"),
    ("pdf_signe", "PDF signé"),
    ("demarche_en_ligne", "Démarche en ligne"),
];
pub const NATURES_LIGNE: [(&str, &str); 8] = [
    ("service_fait", "Service fait"),
    ("absence", "Absence"),
    ("conge_paye", "Congé payé"),
    ("greve", "Grève"),
    ("autorisation_absence", "Autorisation d'absence"),
    ("formation", "Formation"),
    ("hse", "Heures supplémentaires"),
    ("suppleance", "Suppléance"),
];
pub const CADRES: [(&str, &str); 4] = [
    ("aed", "AED"),
    ("aesh", "AESH"),
    ("pec", "PEC"),
    ("vacation", "Vacation"),
];
pub const HABILITATIONS: [(&str, &str); 8] = [
    ("electrique", "Habilitation électrique"),
    ("caces", "CACES"),
    ("sst", "Sauveteur secouriste du travail"),
    ("incendie", "Incendie"),
    ("hygiene_alimentaire", "Hygiène alimentaire"),
    ("travail_en_hauteur", "Travail en hauteur"),
    ("produits_chimiques", "Produits chimiques"),
    ("autre", "Autre"),
];
pub const EPI: [(&str, &str); 8] = [
    ("chaussures", "Chaussures"),
    ("gants", "Gants"),
    ("casque", "Casque"),
    ("vetement", "Vêtement"),
    ("protection_auditive", "Protection auditive"),
    ("lunettes", "Lunettes"),
    ("masque", "Masque"),
    ("autre", "Autre"),
];
pub const LIEUX: [(&str, &str); 3] = [
    ("etablissement", "Établissement"),
    ("trajet", "Trajet"),
    ("exterieur", "Extérieur"),
];
pub const CATEGORIES_ACCIDENT: [(&str, &str); 6] = [
    ("chute", "Chute"),
    ("manutention", "Manutention"),
    ("outil", "Outil"),
    ("circulation", "Circulation"),
    ("produit", "Produit"),
    ("autre", "Autre"),
];
pub const CATEGORIES_CONTRAT: [(&str, &str); 5] = [
    ("cdi", "CDI"),
    ("cdd", "CDD"),
    ("alternance", "Alternance"),
    ("vacation", "Vacation"),
    ("autre", "Autre"),
];

/// Libellé d'un code d'une liste fermée ; un code inconnu reste lisible.
pub fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.replace('_', " "), |(_, l)| (*l).to_string())
}

/// Options d'une liste de choix.
pub fn options(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "prepare" => "Préparé",
        "controle" => "Contrôlé",
        "arrete" => "Arrêté",
        "remis" => "Remis",
        "accuse" => "Accusé reçu",
        _ => "Inconnu",
    }
}

/// Un état arrêté, remis ou accusé n'est plus modifiable.
pub fn modifiable(etat: &str) -> bool {
    matches!(etat, "prepare" | "controle")
}

pub fn date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn periode(du: NaiveDate, au: Option<NaiveDate>) -> String {
    match au {
        Some(a) => format!("du {} au {}", date(du), date(a)),
        None => format!("depuis le {}", date(du)),
    }
}

/// Champ `date` : `AAAA-MM-JJ`.
pub fn lire_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

/// Champ `month` (`AAAA-MM`) : premier jour du mois.
pub fn lire_mois(s: &str) -> Option<NaiveDate> {
    lire_date(&format!("{}-01", s.trim()))
}

/// « 12,5 » → 1250 centièmes d'heure ; `None` si la saisie n'est pas un nombre positif à deux décimales au plus.
pub fn lire_centiemes(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let (e, d) = s.split_once('.').unwrap_or((&s, ""));
    let chiffres = |t: &str| t.chars().all(|c| c.is_ascii_digit());
    if e.is_empty() || e.len() > 6 || d.len() > 2 || !chiffres(e) || !chiffres(d) {
        return None;
    }
    Some(e.parse::<i64>().ok()? * 100 + format!("{d:0<2}").parse::<i64>().ok()?)
}

pub fn heures(centiemes: i64) -> String {
    format!("{},{:02} h", centiemes / 100, centiemes % 100)
}

pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let c = centimes.unsigned_abs();
    format!("{signe}{},{:02} €", c / 100, c % 100)
}

/// Valeur masquée par le secret statistique (ou absente) : jamais un zéro.
pub fn ou_masque<T>(v: Option<T>, texte: impl Fn(T) -> String) -> String {
    v.map_or_else(|| "masqué".to_string(), texte)
}

/// Cellule CSV sans séparateur ni saut de ligne, et jamais interprétée comme une formule par un tableur.
pub fn cellule_csv(v: &str) -> String {
    let t: String = v
        .chars()
        .map(|c| {
            if c == ';' || c == '"' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    if t.starts_with(['=', '+', '-', '@']) {
        format!("'{t}")
    } else {
        t
    }
}

/// CSV à point-virgule, avec la marque d'ordre des octets pour les accents.
pub fn csv(entete: &[&str], lignes: &[Vec<String>]) -> String {
    let mut s = String::from("\u{feff}");
    s.push_str(&entete.join(";"));
    s.push('\n');
    for l in lignes {
        s.push_str(
            &l.iter()
                .map(|c| cellule_csv(c))
                .collect::<Vec<_>>()
                .join(";"),
        );
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisies() {
        assert_eq!(lire_centiemes("12,5"), Some(1250));
        assert_eq!(lire_centiemes("3"), Some(300));
        assert_eq!(lire_centiemes("0.07"), Some(7));
        assert_eq!(lire_centiemes("-1"), None);
        assert_eq!(lire_centiemes("1,234"), None);
        assert_eq!(lire_centiemes(""), None);
        assert_eq!(lire_mois("2026-12"), NaiveDate::from_ymd_opt(2026, 12, 1));
        assert_eq!(lire_mois("décembre"), None);
    }

    #[test]
    fn affichage_et_export() {
        assert_eq!(euros(123_405), "1234,05 €");
        assert_eq!(heures(1250), "12,50 h");
        assert_eq!(ou_masque(None::<i64>, euros), "masqué");
        assert_eq!(libelle(&PAYEURS, "etat_dsden"), "État (DSDEN)");
        assert_eq!(libelle(&PAYEURS, "autre_chose"), "autre chose");
        assert_eq!(cellule_csv("=1;2\n3"), "'=1 2 3");
        assert_eq!(csv(&["a"], &[vec!["b".into()]]), "\u{feff}a\nb\n");
        assert!(modifiable("controle") && !modifiable("arrete"));
    }
}
