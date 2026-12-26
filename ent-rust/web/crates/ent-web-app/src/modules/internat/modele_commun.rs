//! Aides d'écran de l'internat reprises de l'ancien modèle (socle 41) : libellés de lit, emplacement, nom de ligne.

use chrono::{Duration, NaiveDate, NaiveDateTime};
use leptos::prelude::*;

use crate::noyau::droits::Role;
use crate::noyau::session::ContexteSession;

/// Erreur de saisie : (identifiant du champ, message).
pub type ErreurChamp = (String, String);

/// Nuit en cours, datée du soir : elle court de midi à midi (même règle que `ent_nuit_etab` côté serveur). À 0 h 30 comme
/// à 8 h, c'est encore la nuit commencée la veille.
pub fn nuit_en_cours(maintenant: NaiveDateTime) -> NaiveDate {
    (maintenant - Duration::hours(12)).date()
}

/// Rôles à qui le serveur réserve l'arbitrage d'un désaccord et les réglages de l'internat.
pub fn est_direction(role: &str) -> bool {
    matches!(
        Role::depuis(role),
        Some(Role::Direction) | Some(Role::Admin)
    )
}

/// La personne connectée est de la direction (faux hors de la coquille ou avant la réponse du serveur).
pub fn use_est_direction() -> Signal<bool> {
    let session = use_context::<ContexteSession>();
    Signal::derive(move || {
        session
            .and_then(|s| s.moi.get())
            .and_then(Result::ok)
            .is_some_and(|m| est_direction(&m.role))
    })
}

/// Nom affiché d'une ligne : jamais le nom d'un élève protégé (le serveur ne l'envoie pas).
pub fn nom_ligne(prenom: &Option<String>, nom: &Option<String>, protege: bool) -> String {
    if protege {
        return "Élève protégé (nom masqué)".to_string();
    }
    match (prenom, nom) {
        (Some(p), Some(n)) => format!("{p} {n}"),
        (None, Some(n)) => n.clone(),
        (Some(p), None) => p.clone(),
        (None, None) => "Élève".to_string(),
    }
}

/// Emplacement : « Chambre 12 · lit 2 ».
pub fn emplacement(chambre: &Option<String>, lit: Option<i16>) -> String {
    match (chambre, lit) {
        (Some(c), Some(l)) => format!("Chambre {c} · lit {l}"),
        (Some(c), None) => format!("Chambre {c}"),
        (None, _) => "Sans chambre".to_string(),
    }
}

pub fn libelle_public(code: Option<&str>) -> &'static str {
    match code {
        Some("filles") => "Filles",
        Some("garcons") => "Garçons",
        Some("commun") => "Parties communes",
        _ => "Public non précisé",
    }
}

pub fn libelle_etat_lit(code: &str) -> &'static str {
    match code {
        "libre" => "libre",
        "occupe" => "occupé",
        "neutralise" => "neutralisé",
        _ => "inconnu",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_nuit_court_de_midi_a_midi() {
        let jour = |j| NaiveDate::from_ymd_opt(2026, 12, j).unwrap();
        let a = |j, h, m| jour(j).and_hms_opt(h, m, 0).unwrap();
        assert_eq!(nuit_en_cours(a(22, 21, 0)), jour(22));
        assert_eq!(nuit_en_cours(a(23, 0, 30)), jour(22));
        assert_eq!(nuit_en_cours(a(23, 8, 0)), jour(22));
        assert_eq!(nuit_en_cours(a(23, 11, 59)), jour(22));
        assert_eq!(nuit_en_cours(a(23, 12, 0)), jour(23));
        // Passage d'année.
        assert_eq!(
            nuit_en_cours(
                NaiveDate::from_ymd_opt(2027, 1, 1)
                    .unwrap()
                    .and_hms_opt(3, 0, 0)
                    .unwrap()
            ),
            jour(31)
        );
    }

    #[test]
    fn seule_la_direction_arbitre_et_regle() {
        assert!(est_direction("direction") && est_direction("admin"));
        assert!(!est_direction("cpe") && !est_direction("administratif") && !est_direction(""));
    }

    /// Une zone de texte ne se vide qu'**après** le succès de l'écriture, dans son futur (`try_set`) : vidée juste après
    /// `lancer`, un refus ou une coupure perdait le récit saisi.
    #[test]
    fn aucun_champ_vide_avant_la_reponse_du_serveur() {
        for (nom, source) in [
            ("vie.rs", include_str!("vie.rs")),
            ("securite.rs", include_str!("securite.rs")),
            ("hebergement.rs", include_str!("hebergement.rs")),
            ("sorties.rs", include_str!("sorties.rs")),
        ] {
            assert!(!source.contains(".set(String::new())"), "{nom}");
        }
    }

    /// La date d'un écran est posée à la création du signal : posée par un `Effect`, elle arrive après le premier chargement et
    /// l'écran reste sur « Date invalide ».
    #[test]
    fn la_date_initiale_n_est_jamais_posee_par_un_effet() {
        for (nom, source, debut) in [
            (
                "sorties.rs",
                include_str!("sorties.rs"),
                "let jour_texte = RwSignal::new(aujourdhui()",
            ),
            (
                "vie.rs",
                include_str!("vie.rs"),
                "let nuit_texte = RwSignal::new(nuit_en_cours(",
            ),
        ] {
            assert!(source.contains(debut), "{nom}");
        }
    }

    /// Avant midi, « ce soir » désigne encore la nuit commencée la veille : la date civile ferait ouvrir un appel sur une
    /// nuit future, que le serveur refuse.
    #[test]
    fn les_ecrans_de_la_nuit_suivent_la_nuit_en_cours() {
        for (nom, source) in [
            ("mod.rs", include_str!("mod.rs")),
            ("nuit.rs", include_str!("nuit.rs")),
        ] {
            assert!(source.contains("nuit.set(Some(nuit_en_cours("), "{nom}");
        }
    }
}
