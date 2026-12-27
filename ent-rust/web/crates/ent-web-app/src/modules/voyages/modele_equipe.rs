//! Logique d'écran pure des gestes d'équipe (classe entière, repas au self, suivi des signatures,
//! dossiers à décider). Aucune règle métier : le serveur décide des droits et des états.

use chrono::{Duration, NaiveDate};
use ent_types::voyages::{CandidatsClasseDto, ParticipantDto};
use ent_web_api::{LigneRepasDto, LigneSuiviSignaturesDto};
use uuid::Uuid;

/// Élèves d'une classe du registre qui ne sont pas encore inscrits.
pub fn non_inscrits(g: &CandidatsClasseDto) -> Vec<Uuid> {
    g.eleves
        .iter()
        .filter(|e| !e.deja_inscrit)
        .map(|e| e.eleve_id)
        .collect()
}

/// Participants encore présents, regroupés par classe : `(classe, participants)`, triés par classe.
pub fn actifs_par_classe(l: &[ParticipantDto]) -> Vec<(String, Vec<Uuid>)> {
    let mut m = std::collections::BTreeMap::<String, Vec<Uuid>>::new();
    for p in l.iter().filter(|p| {
        !matches!(
            p.etat.as_str(),
            "desiste" | "retire" | "exclu_disciplinaire"
        )
    }) {
        if let Some(c) = &p.classe {
            m.entry(c.clone()).or_default().push(p.id);
        }
    }
    m.into_iter().collect()
}

/// Jours de la sortie (bornés à 60 pour le formulaire).
pub fn jours(debut: NaiveDate, fin: NaiveDate) -> Vec<NaiveDate> {
    (0..=(fin - debut).num_days().clamp(0, 59))
        .map(|n| debut + Duration::days(n))
        .collect()
}

pub const CATEGORIES_REPAS: [(&str, &str); 4] = [
    ("self_eleve", "Repas au self (élèves)"),
    ("self_adulte", "Repas au self (adultes)"),
    ("boisson", "Boissons"),
    ("gouter", "Goûters et viennoiseries"),
];

pub fn libelle_categorie_repas(c: &str) -> &'static str {
    CATEGORIES_REPAS
        .iter()
        .find(|(x, _)| *x == c)
        .map(|(_, l)| *l)
        .unwrap_or("Paniers-repas")
}

/// Lignes après ajout ou remplacement d'une ligne (même jour, catégorie et variante) ; une quantité
/// nulle la retire. Les paniers (calculés) sont repris tels quels.
pub fn poser_ligne(lignes: &[LigneRepasDto], nouvelle: LigneRepasDto) -> Vec<LigneRepasDto> {
    let mut v: Vec<LigneRepasDto> = lignes
        .iter()
        .filter(|l| {
            !(l.jour == nouvelle.jour
                && l.categorie == nouvelle.categorie
                && l.variante == nouvelle.variante)
        })
        .cloned()
        .collect();
    if nouvelle.quantite > 0 {
        v.push(nouvelle);
    }
    v
}

/// Quantité saisie : entier de 1 à 2000.
pub fn lire_quantite(s: &str) -> Result<i32, String> {
    s.trim()
        .parse::<i32>()
        .ok()
        .filter(|n| (1..=2000).contains(n))
        .ok_or_else(|| "La quantité est un nombre entre 1 et 2000.".to_string())
}

pub const FILTRES_SUIVI: [(&str, &str); 6] = [
    ("tous", "Tous les élèves"),
    ("incomplets", "Dossier incomplet"),
    ("refus", "Refus"),
    ("bloques", "Bloqués"),
    ("revoir", "Signature à revoir"),
    ("prets", "Prêts"),
];

pub fn garder(l: &LigneSuiviSignaturesDto, filtre: &str) -> bool {
    match filtre {
        "incomplets" => l.manque,
        "refus" => l.cellules.iter().any(|c| c.etat == "refusee"),
        "bloques" => l.etat == "bloque",
        "revoir" => l.cellules.iter().any(|c| c.etat == "a_revoir"),
        "prets" => l.etat == "pret",
        _ => true,
    }
}

pub fn libelle_exigence(code: &str) -> &'static str {
    match code {
        "autorisation_participation" => "Autorisation",
        "autorisation_soins" => "Soins",
        "droit_image" => "Image",
        "desaccord_titulaire" => "Désaccord",
        "piece_identite" => "Pièce d'identité",
        "autorisation_sortie_territoire" => "Autorisation de sortie du territoire",
        _ => "Pièce",
    }
}

/// Libellé d'une cellule du suivi : « Soins reçue », mais « Désaccord des responsables » pour un désaccord.
pub fn libelle_cellule(code: &str, etat: &str) -> String {
    if code == "desaccord_titulaire" {
        return "Désaccord des responsables".to_string();
    }
    format!("{} {}", libelle_exigence(code), libelle_etat_exigence(etat))
}

pub fn libelle_etat_exigence(etat: &str) -> &'static str {
    match etat {
        "attendue" => "attendue",
        "remplie" => "reçue",
        "refusee" => "refusée",
        "a_revoir" => "à revoir",
        "derogee" => "dispensée",
        "levee" => "levé",
        _ => "à suivre",
    }
}

/// Dispense possible : exigences non légales seulement, jamais sur un refus (le serveur revérifie).
pub fn dispensable(code: &str, etat: &str) -> bool {
    matches!(code, "autorisation_soins" | "droit_image") && matches!(etat, "attendue" | "a_revoir")
}

pub const CATEGORIES_PIECE: [(&str, &str); 4] = [
    ("programme", "Programme"),
    ("liste", "Liste"),
    ("document", "Document"),
    ("chauffeur", "Programme du chauffeur"),
];

pub fn libelle_categorie_piece(c: &str) -> &'static str {
    CATEGORIES_PIECE
        .iter()
        .find(|(x, _)| *x == c)
        .map(|(_, l)| *l)
        .unwrap_or("Fichier")
}

pub fn taille_lisible(octets: i32) -> String {
    if octets >= 1_048_576 {
        format!("{:.1} Mo", f64::from(octets) / 1_048_576.0).replace('.', ",")
    } else {
        format!("{} Ko", (octets / 1024).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::CelluleSuiviDto;

    fn ligne(jour: &str, cat: &str, q: i32) -> LigneRepasDto {
        LigneRepasDto {
            jour: jour.into(),
            categorie: cat.into(),
            variante: "standard".into(),
            quantite: q,
        }
    }

    #[test]
    fn une_ligne_de_repas_remplace_la_meme_et_garde_les_paniers() {
        let l = [
            ligne("2027-03-10", "panier", 30),
            ligne("2027-03-10", "gouter", 30),
        ];
        let v = poser_ligne(&l, ligne("2027-03-10", "gouter", 12));
        assert_eq!(
            v,
            vec![
                ligne("2027-03-10", "panier", 30),
                ligne("2027-03-10", "gouter", 12)
            ]
        );
        assert_eq!(poser_ligne(&l, ligne("2027-03-10", "gouter", 0)).len(), 1);
        assert!(lire_quantite("0").is_err() && lire_quantite("abc").is_err());
        assert_eq!(lire_quantite(" 25 "), Ok(25));
    }

    #[test]
    fn les_jours_de_la_sortie_sont_bornes() {
        let d = |j| NaiveDate::from_ymd_opt(2027, 3, j).unwrap();
        assert_eq!(jours(d(10), d(12)), vec![d(10), d(11), d(12)]);
        assert_eq!(jours(d(10), d(10)).len(), 1);
    }

    #[test]
    fn les_exigences_de_l_etranger_ont_leur_libelle() {
        assert_eq!(
            libelle_cellule("piece_identite", "attendue"),
            "Pièce d'identité attendue"
        );
        assert_eq!(
            libelle_exigence("autorisation_sortie_territoire"),
            "Autorisation de sortie du territoire"
        );
    }

    #[test]
    fn un_desaccord_ne_se_dit_pas_attendu() {
        assert_eq!(
            libelle_cellule("desaccord_titulaire", "attendue"),
            "Désaccord des responsables"
        );
        assert_eq!(
            libelle_cellule("autorisation_soins", "remplie"),
            "Soins reçue"
        );
    }

    #[test]
    fn le_suivi_se_filtre_et_la_dispense_reste_non_legale() {
        let l = LigneSuiviSignaturesDto {
            participant_id: Uuid::nil(),
            nom: "D".into(),
            prenom: "L".into(),
            classe: None,
            etat: "bloque".into(),
            cellules: vec![CelluleSuiviDto {
                code: "autorisation_participation".into(),
                etat: "refusee".into(),
            }],
            manque: true,
        };
        assert!(
            garder(&l, "tous")
                && garder(&l, "refus")
                && garder(&l, "bloques")
                && garder(&l, "incomplets")
        );
        assert!(!garder(&l, "prets") && !garder(&l, "revoir"));
        assert!(dispensable("droit_image", "attendue"));
        assert!(!dispensable("droit_image", "refusee"));
        assert!(!dispensable("autorisation_participation", "attendue"));
    }
}
