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

/// Ce que la purge détruit (et ce qu'elle laisse), pour les catégories dont le contenu mérite d'être dit. Les durées sont
/// celles de la ligne de la catégorie (raccourcissables) : ce texte ne les répète pas.
pub fn description_categorie(c: &str) -> Option<&'static str> {
    match c {
        "copies_identite" => Some(
            "Détruit les copies de pièces d'identité conservées par un agent (seulement si l'établissement l'a autorisé) ; la mention « pièce vue » reste.",
        ),
        "autorisations_parentales" => Some(
            "Détruit seulement les scans des coupons signés, après la fin de l'année scolaire de la sortie (sortie close, refusée ou annulée). La décision de chaque famille (qui, quand, empreinte) reste comme preuve.",
        ),
        "dossier" => Some(
            "Détruit, une fois la sortie terminée, les fichiers nominatifs (listes, autorisations d'adulte), les pièces du bilan pédagogique, la nationalité et le titre de séjour du dossier préfecture et les pièces d'identité vues. Les pièces comptables ne sont jamais touchées ; la trace « transmis le » du dossier préfecture reste.",
        ),
        "fiches_hors_ligne" => Some(
            "Rien n'est purgé ici : la fiche d'urgence est générée à la demande et n'est pas stockée. Seule reste la trace d'accès, sans contenu, gardée comme preuve d'accès à des données de santé.",
        ),
        "pieces_comptables" => Some("Jamais purgées : obligation légale de conservation."),
        _ => None,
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
    fn descriptions_des_categories_purgees() {
        // Les trois catégories purgées automatiquement depuis le second morceau L22 sont décrites.
        for c in ["copies_identite", "autorisations_parentales", "dossier"] {
            assert!(description_categorie(c).is_some(), "{c}");
        }
        assert!(description_categorie("autorisations_parentales")
            .unwrap()
            .contains("scans"));
        assert!(description_categorie("dossier")
            .unwrap()
            .contains("pièces comptables"));
        assert!(description_categorie("fiches_hors_ligne")
            .unwrap()
            .contains("Rien n'est purgé"));
        assert!(description_categorie("inconnue").is_none());
        // Toute catégorie connue a un libellé propre (aucune « Catégorie inconnue »).
        for c in [
            "contacts_chauffeur",
            "courrier_non_rattache",
            "copies_identite",
            "fiches_hors_ligne",
            "journal_photos",
            "autorisations_parentales",
            "dossier",
            "pieces_comptables",
        ] {
            assert_ne!(libelle_categorie(c), "Catégorie inconnue");
        }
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
