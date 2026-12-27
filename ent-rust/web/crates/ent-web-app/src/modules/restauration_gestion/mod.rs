//! **Restauration, gestion** (socle 40) : inscriptions au service (R1), mois et facturation (R6), commensaux et
//! préférences (R7), paniers et commandes (R8), « mon repas » du personnel.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Inscriptions et non-repas | `/web/repas/inscriptions` | `repas.gerer` |
//! | Mois de restauration | `/web/repas/mois` | `repas.gerer`, `facturation.lire` |
//! | Commensaux et préférences | `/web/repas/commensaux` | `repas.gerer` |
//! | Paniers et commandes | `/web/repas/paniers` | `repas.gerer`, direction, secrétariat |
//! | Mon repas au self | `/web/repas/mon-repas` | personnel |
//!
//! Aucune règle dans les écrans : le serveur juge les droits, les délais et la visibilité des fiches.

mod commensaux;
mod famille;
mod inscriptions;
mod mois;
mod mon_repas;
mod paniers;

pub use commensaux::PageCommensauxRepas;
pub use famille::PreferencesEtRemises;
pub use inscriptions::PageInscriptionsRepas;
pub use mois::PageMoisRepas;
pub use mon_repas::PageMonRepas;
pub use paniers::PagePaniersRepas;

use chrono::NaiveDate;

/// Lit la valeur d'un champ `date`.
pub(crate) fn lire_date(v: &str) -> Result<NaiveDate, &'static str> {
    NaiveDate::parse_from_str(v.trim(), "%Y-%m-%d").map_err(|_| "Indiquez une date.")
}

/// Lundi à dimanche, pour les cases à cocher.
pub(crate) const JOURS: [&str; 7] = ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"];

/// « Lun, Mar, Jeu ».
pub(crate) fn resume_jours(j: &[bool; 7]) -> String {
    JOURS
        .iter()
        .zip(j)
        .filter(|(_, actif)| **actif)
        .map(|(n, _)| *n)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Libellé d'un code du socle 40 (préférences, qualités, motifs) ; un code inconnu reste tel quel.
pub(crate) fn libelle(code: &str) -> &str {
    match code {
        "vegetarien" => "Végétarien",
        "sans_viande" => "Sans viande",
        "sans_porc" => "Sans porc",
        "sans_poisson" => "Sans poisson",
        "personnel" => "Personnel",
        "stagiaire" => "Stagiaire",
        "intervenant" => "Intervenant",
        "invite" => "Invité",
        "eleve_externe" => "Élève d'un autre établissement",
        "salarie_organisme" => "Salarié de l'organisme",
        "agent_public" => "Agent public",
        "autre" => "Autre",
        "absence_justifiee" => "Absence justifiée",
        "stage" => "Stage",
        "depart" => "Départ",
        "deposee" => "À décider",
        "accordee" => "Accordée",
        "refusee" => "Refusée",
        "sur_place" => "Sur place",
        "panier" => "Paniers",
        "examen" => "Examen",
        "journee_banalisee" => "Journée banalisée",
        "reunion" => "Réunion",
        "jury" => "Jury",
        "demandee" => "Demandée",
        "confirmee" => "Confirmée",
        "annulee" => "Annulée",
        autre => autre,
    }
}

pub(crate) fn options(codes: &[&str]) -> Vec<(String, String)> {
    codes
        .iter()
        .map(|c| (c.to_string(), libelle(c).to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jours_et_dates_lisibles() {
        assert_eq!(
            resume_jours(&[true, true, false, true, false, false, false]),
            "Lun, Mar, Jeu"
        );
        assert!(lire_date("2026-09-01").is_ok() && lire_date("01/09/2026").is_err());
        assert_eq!(libelle("sans_porc"), "Sans porc");
        assert_eq!(libelle("zzz"), "zzz");
    }
}
