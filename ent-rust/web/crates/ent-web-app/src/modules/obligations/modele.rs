//! Logique d'écran pure des obligations légales : libellés et fichier CSV d'une liste à la mairie.

use chrono::NaiveDate;
use ent_types::obligations::{CommuneConstatDto, CommuneMairieDto};

pub const CATEGORIES: [(&str, &str); 5] = [
    ("benevole", "Bénévole"),
    ("accompagnateur", "Parent ou adulte accompagnateur"),
    ("intervenant", "Intervenant extérieur"),
    ("salarie", "Salarié sans compte"),
    ("stagiaire", "Stagiaire"),
];

pub const ORIGINES: [(&str, &str); 2] = [
    ("attestation", "Attestation vérifiée par l'établissement"),
    ("rectorat", "Contrôle assuré par le rectorat"),
];

pub const STATUTS: [(&str, &str); 2] = [("valide", "Conforme"), ("non_valide", "Non conforme")];

pub const NATURES: [(&str, &str); 2] = [
    ("rentree", "Liste de rentrée"),
    ("mutations", "Arrivées et départs du mois"),
];

pub fn options(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(v, l)| (v.to_string(), l.to_string()))
        .collect()
}

pub fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(v, _)| *v == code)
        .map_or_else(|| code.to_string(), |(_, l)| l.to_string())
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "non_valide" => "Non conforme",
        "echue" => "Échue",
        "bientot_echue" => "Bientôt échue",
        "valide" => "À jour",
        _ => "À vérifier",
    }
}

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Une cellule ouverte dans un tableur ne doit jamais s'exécuter comme une formule.
pub fn cellule_csv(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

pub const CATEGORIES_ERP: [(&str, &str); 5] = [
    ("1", "1re catégorie (plus de 1 500 personnes)"),
    ("2", "2e catégorie (701 à 1 500)"),
    ("3", "3e catégorie (301 à 700)"),
    (
        "4",
        "4e catégorie (300 au plus, au-dessus du seuil de la 5e)",
    ),
    ("5", "5e catégorie (petit établissement)"),
];

pub const ETATS_RUBRIQUE: [(&str, &str); 3] = [
    ("a_completer", "À compléter"),
    ("fourni", "Fourni"),
    ("sans_objet", "Sans objet"),
];

/// La liste nominative d'une commune d'un constat d'effectifs.
pub fn csv_constat(c: &CommuneConstatDto) -> String {
    let mut s = String::from("\u{feff}Nom;Prénom;Date de naissance;Niveau\r\n");
    for e in &c.eleves {
        let ligne = [
            e.nom.clone(),
            e.prenom.clone(),
            e.date_naissance.map(date_fr).unwrap_or_default(),
            e.niveau.clone(),
        ]
        .iter()
        .map(|v| cellule_csv(v))
        .collect::<Vec<_>>()
        .join(";");
        s.push_str(&ligne);
        s.push_str("\r\n");
    }
    s
}

/// Le fichier d'une commune, séparé par des points-virgules, avec marque d'ordre des octets pour les tableurs.
pub fn csv_commune(c: &CommuneMairieDto) -> String {
    let mut s = String::from(
        "\u{feff}Nom;Prénom;Date de naissance;Lieu de naissance;Adresse;Responsables;Mouvement;Date du mouvement\r\n",
    );
    for e in &c.enfants {
        let responsables = e
            .responsables
            .iter()
            .map(|r| format!("{} {} ({})", r.nom, r.prenom, r.adresse))
            .collect::<Vec<_>>()
            .join(" / ");
        let mouvement = match e.mouvement.as_deref() {
            Some("arrivee") => "Arrivée",
            Some("depart") => "Départ",
            _ => "",
        };
        let ligne = [
            e.nom.clone(),
            e.prenom.clone(),
            date_fr(e.date_naissance),
            e.lieu_naissance.clone(),
            e.adresse.clone(),
            responsables,
            mouvement.to_string(),
            e.date_mouvement.map(date_fr).unwrap_or_default(),
        ]
        .iter()
        .map(|v| cellule_csv(v))
        .collect::<Vec<_>>()
        .join(";");
        s.push_str(&ligne);
        s.push_str("\r\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::obligations::{EnfantMairieDto, ResponsableMairieDto};

    #[test]
    fn le_fichier_d_une_commune_neutralise_les_formules() {
        let c = CommuneMairieDto {
            commune_cog: "75056".into(),
            commune: "Paris".into(),
            envoye_le: None,
            enfants: vec![EnfantMairieDto {
                eleve_id: uuid::Uuid::nil(),
                nom: "=Essai".into(),
                prenom: "A \"b\"".into(),
                date_naissance: NaiveDate::from_ymd_opt(2018, 3, 4).expect("date"),
                lieu_naissance: String::new(),
                adresse: "1 rue des Essais".into(),
                responsables: vec![ResponsableMairieDto {
                    nom: "Essai".into(),
                    prenom: "Parent".into(),
                    adresse: String::new(),
                }],
                mouvement: Some("depart".into()),
                date_mouvement: NaiveDate::from_ymd_opt(2026, 10, 1),
            }],
        };
        let s = csv_commune(&c);
        assert!(s.contains("\"'=Essai\";\"A \"\"b\"\"\";\"04/03/2018\""));
        assert!(s.contains("\"Départ\";\"01/10/2026\""));
    }
}
