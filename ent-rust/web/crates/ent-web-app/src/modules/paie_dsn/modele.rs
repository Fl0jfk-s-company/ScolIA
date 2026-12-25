//! Logique d'écran pure des déclarations sociales nominatives (socle 49, RH17) : libellés et phrases. Le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_web_ui::TonEtat;

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "generee" => "Générée",
        "controlee" => "Contrôlée",
        "deposee" => "Déposée",
        "acceptee" => "Acceptée",
        "rejetee" => "Rejetée",
        "abandonnee" => "Abandonnée",
        _ => "État inconnu",
    }
}

pub fn ton_etat(code: &str) -> TonEtat {
    match code {
        "acceptee" => TonEtat::Ok,
        "rejetee" => TonEtat::Mal,
        "generee" | "controlee" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "mensuelle" => "DSN mensuelle",
        "arret" => "Signalement d'arrêt",
        "reprise" => "Signalement de reprise",
        "fin_contrat" => "Signalement de fin de contrat",
        _ => "Déclaration",
    }
}

/// « Décembre 2026 » : le mois de la déclaration.
pub fn phrase_mois(annee: i32, mois: i32) -> String {
    const NOMS: [&str; 12] = [
        "Janvier",
        "Février",
        "Mars",
        "Avril",
        "Mai",
        "Juin",
        "Juillet",
        "Août",
        "Septembre",
        "Octobre",
        "Novembre",
        "Décembre",
    ];
    match usize::try_from(mois - 1).ok().and_then(|i| NOMS.get(i)) {
        Some(n) => format!("{n} {annee}"),
        None => format!("{mois:02}/{annee}"),
    }
}

/// Une DSN n'est déposable que sans anomalie bloquante et tant qu'elle n'est pas déjà déposée.
pub fn deposable(etat: &str, bloquants: i32) -> bool {
    etat == "controlee" && bloquants == 0
}

pub fn phrase_anomalies(bloquants: i32, non_bloquants: i32) -> String {
    match (bloquants, non_bloquants) {
        (0, 0) => "Aucune anomalie".to_string(),
        (0, n) => format!("{n} anomalie(s) non bloquante(s) : à motiver avant dépôt"),
        (b, _) => format!("{b} anomalie(s) bloquante(s) : dépôt impossible"),
    }
}

pub fn phrase_depot(le: Option<NaiveDate>) -> String {
    match le {
        Some(d) => format!("Déposée le {}", d.format("%d/%m/%Y")),
        None => "Pas encore déposée".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mois_en_francais() {
        assert_eq!(phrase_mois(2026, 12), "Décembre 2026");
        assert_eq!(phrase_mois(2026, 13), "13/2026");
    }

    #[test]
    fn depot_refuse_avec_bloquant_ou_deja_deposee() {
        assert!(deposable("controlee", 0));
        assert!(!deposable("controlee", 1));
        assert!(!deposable("deposee", 0));
    }

    #[test]
    fn phrases() {
        assert_eq!(phrase_anomalies(0, 0), "Aucune anomalie");
        assert!(phrase_anomalies(2, 1).contains("dépôt impossible"));
        assert!(phrase_anomalies(0, 3).contains("à motiver"));
        assert_eq!(phrase_depot(None), "Pas encore déposée");
        assert_eq!(libelle_etat("rejetee"), "Rejetée");
        assert_eq!(ton_etat("rejetee"), TonEtat::Mal);
        assert_eq!(libelle_nature("arret"), "Signalement d'arrêt");
    }
}
