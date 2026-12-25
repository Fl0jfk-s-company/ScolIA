//! Logique d'écran pure du centre de notifications : regroupement par jour de Paris, compteur de non lues.
//! Sans Leptos ni réseau, testée en natif.

use chrono::NaiveDate;
use ent_web_api::NotificationRecue;

use crate::noyau::temps::a_paris;

pub fn non_lues(l: &[NotificationRecue]) -> usize {
    l.iter().filter(|n| !n.lu).count()
}

pub fn resume(l: &[NotificationRecue]) -> String {
    let n = l.len();
    let nl = non_lues(l);
    match (n, nl) {
        (0, _) => "Aucune notification".to_string(),
        (n, 0) => format!(
            "{n} notification{}, toutes lues",
            if n > 1 { "s" } else { "" }
        ),
        (n, 1) => format!(
            "{n} notification{}, 1 non lue",
            if n > 1 { "s" } else { "" }
        ),
        (n, nl) => format!("{n} notifications, {nl} non lues"),
    }
}

/// Notifications regroupées par jour de Paris, du plus récent au plus ancien (ordre du serveur conservé
/// à l'intérieur d'un jour).
pub fn par_jour(l: &[NotificationRecue]) -> Vec<(NaiveDate, Vec<NotificationRecue>)> {
    let mut groupes: Vec<(NaiveDate, Vec<NotificationRecue>)> = Vec::new();
    for n in l {
        let jour = a_paris(n.created_at).date();
        match groupes.iter_mut().find(|(j, _)| *j == jour) {
            Some((_, v)) => v.push(n.clone()),
            None => groupes.push((jour, vec![n.clone()])),
        }
    }
    groupes.sort_by_key(|g| std::cmp::Reverse(g.0));
    groupes
}

/// Adresse de l'écran de l'élève concerné, seulement pour le personnel qui sait l'ouvrir : jamais pour
/// une famille (la fiche hub est réservée au personnel). Le serveur reste juge.
pub fn lien_eleve(n: &NotificationRecue, personnel: bool) -> Option<String> {
    n.eleve_id
        .filter(|_| personnel)
        .map(|e| format!("/web/eleves/{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn notif(h: u32, jour: u32, lu: bool, eleve: bool) -> NotificationRecue {
        NotificationRecue {
            id: Uuid::nil(),
            eleve_id: eleve.then(Uuid::nil),
            kind: "x".into(),
            titre: "T".into(),
            corps: "C".into(),
            lu,
            created_at: Utc.with_ymd_and_hms(2026, 12, jour, h, 0, 0).unwrap(),
        }
    }

    #[test]
    fn resumes() {
        assert_eq!(resume(&[]), "Aucune notification");
        assert_eq!(
            resume(&[notif(8, 1, true, false)]),
            "1 notification, toutes lues"
        );
        assert_eq!(
            resume(&[notif(8, 1, false, false)]),
            "1 notification, 1 non lue"
        );
        let l = vec![
            notif(8, 1, false, false),
            notif(9, 1, false, false),
            notif(9, 2, true, false),
        ];
        assert_eq!(resume(&l), "3 notifications, 2 non lues");
    }

    #[test]
    fn regroupement_par_jour_de_paris_recent_d_abord() {
        let l = vec![
            notif(8, 2, false, false),
            notif(9, 2, true, false),
            notif(8, 1, true, false),
        ];
        let g = par_jour(&l);
        assert_eq!(g.len(), 2);
        assert!(g[0].0 > g[1].0);
        assert_eq!(g[0].1.len(), 2);
        // 23 h 30 UTC le 1er est déjà le 2 à Paris.
        let tard = vec![notif(23, 1, true, false), notif(8, 2, true, false)];
        assert_eq!(par_jour(&tard).len(), 1);
    }

    #[test]
    fn le_lien_vers_l_eleve_est_reserve_au_personnel() {
        let n = notif(8, 1, false, true);
        assert!(lien_eleve(&n, true).is_some());
        assert!(lien_eleve(&n, false).is_none());
        assert!(lien_eleve(&notif(8, 1, false, false), true).is_none());
    }
}
