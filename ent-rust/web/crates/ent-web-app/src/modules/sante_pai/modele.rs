//! Libellés et petits calculs d'affichage du PAI : sans Leptos ni réseau, aucune règle métier.

use ent_web_api::{LignePai, VersionPai};

pub const ORIGINES: [(&str, &str); 3] = [
    ("demande_famille", "Demande de la famille"),
    ("proposition", "Proposition de l'établissement"),
    ("autre_etablissement", "Venu d'un autre établissement"),
];
pub const SORTIES: [(&str, &str); 3] = [
    ("avec_nuitee", "Sorties avec nuitée"),
    ("sans_nuitee", "Sorties sans nuitée"),
    ("avec_conditions", "Sorties avec conditions"),
];
pub const PARTIES: [(&str, &str); 6] = [
    ("medecin", "Médecin"),
    ("titulaire", "Responsable légal"),
    ("eleve", "Élève"),
    ("chef", "Chef d'établissement"),
    ("infirmier", "Infirmier"),
    ("collectivite", "Collectivité"),
];
pub const MOTIFS_RETRAIT: [(&str, &str); 3] = [
    ("fin_de_besoin", "Plus nécessaire"),
    ("depart_eleve", "Départ de l'élève"),
    ("erreur_de_saisie", "Erreur de saisie"),
];
pub const DECISIONS: [(&str, &str); 3] = [
    ("mesures_maintenues", "Maintenir les mesures"),
    ("mesures_abandonnees", "Abandonner les mesures"),
    ("opposition_retiree", "Opposition retirée"),
];
pub const MOTIFS_RECONDUCTION: [(&str, &str); 3] = [
    ("rentree", "Rentrée"),
    ("autre_etablissement", "Arrivée d'un autre établissement"),
    ("ordonnance_en_attente", "Ordonnance en attente"),
];

pub fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn options(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "en_preparation" => "En préparation",
        "en_vigueur" => "En vigueur",
        "retire" => "Retiré",
        _ => "À vérifier",
    }
}

pub fn libelle_statut_version(statut: &str) -> &'static str {
    match statut {
        "a_signer" => "à signer",
        "en_vigueur" => "en vigueur",
        "remplacee" => "remplacée",
        "abandonnee" => "abandonnée",
        _ => "",
    }
}

/// Ce qui demande un geste sur une ligne du registre, dans l'ordre d'urgence.
pub fn alertes(l: &LignePai) -> Vec<String> {
    let mut v = Vec::new();
    if l.soins_suspendus {
        v.push("Soins suspendus : ordonnance à renouveler".to_string());
    }
    if l.oppositions_ouvertes > 0 {
        v.push(format!(
            "{} opposition(s) à traiter",
            l.oppositions_ouvertes
        ));
    }
    if l.version_a_signer.is_some() {
        v.push("Signatures attendues".to_string());
    }
    if l.a_regulariser {
        v.push("À régulariser : nouvelle version à préparer".to_string());
    }
    v
}

/// La version qu'on signe ou qu'on applique : celle à signer si elle existe, sinon celle en vigueur.
pub fn version_courante(versions: &[VersionPai]) -> Option<&VersionPai> {
    versions
        .iter()
        .find(|v| v.statut == "a_signer")
        .or_else(|| versions.iter().find(|v| v.statut == "en_vigueur"))
}

pub fn parties_attendues(v: &VersionPai) -> String {
    v.manquantes
        .iter()
        .map(|p| libelle(&PARTIES, p))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne() -> LignePai {
        LignePai {
            id: uuid::Uuid::nil(),
            eleve_id: uuid::Uuid::nil(),
            nom: "Potter".into(),
            prenom: "Harry".into(),
            classe: None,
            etat: "en_vigueur".into(),
            version_en_vigueur: Some(1),
            version_a_signer: None,
            echeance: None,
            couvert_jusqu: None,
            oppositions_ouvertes: 0,
            a_regulariser: false,
            soins_suspendus: false,
        }
    }

    #[test]
    fn un_pai_a_jour_ne_demande_rien() {
        assert!(alertes(&ligne()).is_empty());
    }

    #[test]
    fn les_soins_suspendus_passent_en_premier() {
        let mut l = ligne();
        l.soins_suspendus = true;
        l.oppositions_ouvertes = 1;
        let a = alertes(&l);
        assert_eq!(a.len(), 2);
        assert!(a[0].starts_with("Soins suspendus"));
    }

    #[test]
    fn un_code_inconnu_reste_lisible() {
        assert_eq!(libelle(&PARTIES, "chef"), "Chef d'établissement");
        assert_eq!(libelle(&PARTIES, "autre"), "autre");
    }
}
