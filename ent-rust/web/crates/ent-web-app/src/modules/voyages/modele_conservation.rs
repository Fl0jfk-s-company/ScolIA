//! Conservation et purge des données de voyage (lot V15a) : libellés et saisie. **Aucune règle métier** : durées
//! raccourcissables ou non, catégories purgeables ici, traces : serveur. Aucune donnée d'élève ni nom.

use ent_types::voyages::{ConservationEcheanceDto, ConservationPurgeDto, ConservationRegleDto};

use crate::noyau::temps::date_heure_paris;

pub fn libelle_categorie(c: &str) -> &'static str {
    match c {
        "contacts_chauffeur" => "Coordonnées des chauffeurs",
        "courrier_non_rattache" => "Courriers entrants non rattachés",
        "copies_identite" => "Copies de pièces d'identité",
        "fiches_hors_ligne" => "Fiches hors ligne",
        "journal_photos" => "Photos du journal de séjour",
        "autorisations_parentales" => "Autorisations parentales",
        "dossier" => "Dossier de la sortie",
        "pieces_comptables" => "Pièces comptables",
        _ => "Catégorie inconnue",
    }
}

pub fn duree(jours: i32) -> String {
    match jours {
        0 => "à la fin du dossier".to_string(),
        1 => "1 jour".to_string(),
        j if j >= 365 && j % 365 == 0 => format!("{} an(s)", j / 365),
        j => format!("{j} jours"),
    }
}

pub fn ligne_regle(r: &ConservationRegleDto) -> String {
    let mut s = format!(
        "{} · conservée {}",
        libelle_categorie(&r.categorie),
        duree(r.duree_jours)
    );
    if r.personnalisee {
        s.push_str(&format!(" (défaut : {})", duree(r.duree_defaut_jours)));
    }
    if !r.modifiable {
        s.push_str(" · obligation légale, durée non modifiable");
    }
    s
}

pub fn a_purger(e: &[ConservationEcheanceDto], categorie: &str) -> i64 {
    e.iter()
        .find(|x| x.categorie == categorie)
        .map(|x| x.a_purger)
        .unwrap_or(0)
}

pub fn ligne_purge(p: &ConservationPurgeDto) -> String {
    format!(
        "{} · {} · {} ligne(s), {} objet(s)",
        date_heure_paris(p.fait_le),
        libelle_categorie(&p.categorie),
        p.nb_lignes,
        p.nb_objets
    )
}

/// Nouvelle durée en jours ; le serveur refuse tout allongement.
pub fn composer_duree(t: &str) -> Result<i32, String> {
    t.trim()
        .parse::<i32>()
        .ok()
        .filter(|j| *j >= 0)
        .ok_or_else(|| "Indiquez un nombre de jours entier.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regle(modifiable: bool, perso: bool) -> ConservationRegleDto {
        ConservationRegleDto {
            categorie: "dossier".into(),
            duree_defaut_jours: 1826,
            duree_jours: 730,
            personnalisee: perso,
            modifiable,
            purge_ici: false,
        }
    }

    #[test]
    fn durees() {
        assert_eq!(duree(0), "à la fin du dossier");
        assert_eq!(duree(730), "2 an(s)");
        assert_eq!(duree(90), "90 jours");
    }

    #[test]
    fn regles() {
        assert!(ligne_regle(&regle(true, true)).contains("défaut"));
        assert!(ligne_regle(&regle(false, false)).contains("non modifiable"));
    }

    #[test]
    fn saisie() {
        assert!(composer_duree("x").is_err());
        assert!(composer_duree("-3").is_err());
        assert_eq!(composer_duree(" 30 "), Ok(30));
    }

    #[test]
    fn echeances() {
        let e = vec![ConservationEcheanceDto {
            categorie: "dossier".into(),
            a_purger: 4,
        }];
        assert_eq!((a_purger(&e, "dossier"), a_purger(&e, "autre")), (4, 0));
    }
}
