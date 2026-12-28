//! Logique d'écran pure du registre des mouvements et des fermetures de l'infirmerie (socle 34, S2a, écrans SW2) :
//! libellés, période, fermeture. Le serveur décide (cercle de soins, bornes, droits) ; ni motif ni soin dans ce domaine.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_web_api::{EtatFermetures, FermetureInfirmerie, LigneRegistre};
use ent_web_ui::TonEtat;

use crate::noyau::temps::{a_paris, paris_vers_utc};

/// Motifs d'une fermeture déclarée : (code, libellé).
pub const MOTIFS_FERMETURE: [(&str, &str); 5] = [
    ("absence", "Absence du soignant"),
    ("poste_vacant", "Poste vacant"),
    ("formation", "Formation"),
    ("sortie_scolaire", "Sortie scolaire"),
    ("autre", "Autre"),
];

/// Mesures de premiers secours (codes du serveur) : (code, libellé).
pub const MESURES: [(&str, &str); 10] = [
    ("repos_allonge", "Repos allongé"),
    ("froid", "Froid"),
    ("pansement", "Pansement"),
    ("lavage_plaie", "Lavage de plaie"),
    ("surveillance", "Surveillance"),
    ("position_laterale", "Position latérale de sécurité"),
    ("sucre", "Sucre"),
    ("appel_15", "Appel du 15"),
    ("appel_famille", "Appel à la famille"),
    ("appel_infirmiere", "Appel à l'infirmière"),
];

/// Le registre se lit sur un an au plus (limite du serveur).
pub const PERIODE_MAX_JOURS: i64 = 366;

fn libelle_dans(liste: &[(&str, &str)], code: &str, defaut: &'static str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| defaut.to_string())
}

pub fn libelle_motif(code: &str) -> String {
    libelle_dans(&MOTIFS_FERMETURE, code, "Motif inconnu")
}

pub fn libelle_mesure(code: &str) -> String {
    libelle_dans(&MESURES, code, "Mesure inconnue")
}

pub fn options_motifs() -> Vec<(String, String)> {
    MOTIFS_FERMETURE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_origine(code: &str) -> &'static str {
    match code {
        "envoye" => "Envoyé par un adulte",
        "venu_seul" => "Venu seul",
        "premiers_secours" => "Premiers secours (vie scolaire)",
        _ => "Origine inconnue",
    }
}

pub fn libelle_issue(code: &str) -> &'static str {
    match code {
        "retour_classe" => "Retour en classe",
        "secours" => "Secours appelés",
        "parti_sans_autorisation" => "Parti sans autorisation",
        "non_arrive" => "Jamais arrivé",
        "domicile" => "Retour au domicile",
        "transport_famille" => "Transport par la famille",
        "internat" => "Retour à l'internat",
        _ => "Issue inconnue",
    }
}

/// « 05/12 09:42 » à l'heure de Paris.
pub fn date_heure(t: DateTime<Utc>) -> String {
    a_paris(t).format("%d/%m %H:%M").to_string()
}

/// Période demandée : jours de début et de fin, ou la raison du refus.
pub fn valider_periode(du: &str, au: &str) -> Result<(NaiveDate, NaiveDate), String> {
    let lire = |t: &str, nom: &str| {
        NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").map_err(|_| format!("Indiquez le {nom}."))
    };
    let (d, a) = (lire(du, "premier jour")?, lire(au, "dernier jour")?);
    if a < d {
        return Err("Le dernier jour précède le premier.".to_string());
    }
    if (a - d).num_days() > PERIODE_MAX_JOURS {
        return Err("Le registre se lit sur un an au plus.".to_string());
    }
    Ok((d, a))
}

/// Détail d'une ligne du registre : origine, heures, contexte, mesures, issue.
pub fn detail_ligne(l: &LigneRegistre) -> String {
    let mut p: Vec<String> = vec![libelle_origine(&l.origine).to_string()];
    if let Some(a) = l.arrivee_le.or(l.envoye_le) {
        p.push(date_heure(a));
    }
    if l.a_posteriori {
        p.push("saisie différée".to_string());
    }
    if !l.mesures.is_empty() {
        p.push(
            l.mesures
                .iter()
                .map(|m| libelle_mesure(m))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if let Some(i) = l.issue.as_deref() {
        let mut t = libelle_issue(i).to_string();
        if let Some(n) = l.secours_numero.as_deref() {
            t.push_str(&format!(" ({n})"));
        }
        if let Some(h) = l.issue_le {
            t.push_str(&format!(" à {}", a_paris(h).format("%H:%M")));
        }
        p.push(t);
    }
    if let Some(h) = l.secours_arrivee_le {
        p.push(format!("secours arrivés à {}", a_paris(h).format("%H:%M")));
    }
    p.join(" · ")
}

/// Des secours appelés dont l'arrivée n'est pas encore notée (le serveur refuse hors de ce cas).
pub fn arrivee_secours_a_noter(l: &LigneRegistre) -> bool {
    l.issue.as_deref() == Some("secours") && l.secours_arrivee_le.is_none() && !l.annule
}

/// Heure d'arrivée des secours saisie (Paris, `datetime-local`) : exigée ici, pour ne pas noter « maintenant »
/// sur une ligne ancienne.
pub fn heure_arrivee_secours(heure: &str) -> Result<DateTime<Utc>, &'static str> {
    chrono::NaiveDateTime::parse_from_str(heure.trim(), "%Y-%m-%dT%H:%M")
        .map(paris_vers_utc)
        .map_err(|_| "Indiquez l'heure d'arrivée des secours.")
}

/// Fin prévue d'une fermeture : la fin du jour choisi à l'heure de Paris (23:59), ou aucune.
pub fn fin_prevue(jour: &str) -> Result<Option<DateTime<Utc>>, &'static str> {
    let j = jour.trim();
    if j.is_empty() {
        return Ok(None);
    }
    let d = NaiveDate::parse_from_str(j, "%Y-%m-%d").map_err(|_| "Date de fin invalide.")?;
    Ok(Some(paris_vers_utc(
        d.and_hms_opt(23, 59, 0).ok_or("Date de fin invalide.")?,
    )))
}

pub fn motif_choisi(motif: &str) -> Result<&str, &'static str> {
    if MOTIFS_FERMETURE.iter().any(|(c, _)| *c == motif) {
        Ok(motif)
    } else {
        Err("Choisissez le motif de la fermeture.")
    }
}

pub const CHAMPS_CORRECTION: [(&str, &str); 3] = [
    ("arrivee_le", "Heure d'arrivée"),
    ("issue_le", "Heure de l'issue"),
    ("annulation", "Annuler le mouvement"),
];

pub fn options_corrections() -> Vec<(String, String)> {
    std::iter::once((String::new(), "—".to_string()))
        .chain(
            CHAMPS_CORRECTION
                .iter()
                .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
        )
        .collect()
}

/// Champ, heure (Paris, saisie `datetime-local`) et motif : une annulation ne porte pas d'heure.
pub fn valider_correction(
    champ: &str,
    heure: &str,
    motif: &str,
) -> Result<(String, Option<DateTime<Utc>>, String), &'static str> {
    if !CHAMPS_CORRECTION.iter().any(|(c, _)| *c == champ) {
        return Err("Choisissez ce qui est corrigé.");
    }
    let motif = motif.trim();
    if motif.chars().count() < 10 {
        return Err("Le motif compte au moins 10 caractères.");
    }
    let valeur = if champ == "annulation" {
        None
    } else {
        let h = chrono::NaiveDateTime::parse_from_str(heure.trim(), "%Y-%m-%dT%H:%M")
            .map_err(|_| "Indiquez l'heure exacte.")?;
        Some(paris_vers_utc(h))
    };
    Ok((champ.to_string(), valeur, motif.to_string()))
}

/// La fermeture en cours peut être rouverte une fois, tant qu'elle ne l'est pas.
pub fn peut_rouvrir(e: &EtatFermetures) -> Option<&FermetureInfirmerie> {
    e.fermeture.as_ref().filter(|f| f.rouverte_le.is_none())
}

pub fn periode_fermeture(f: &FermetureInfirmerie) -> String {
    match f.fin_prevue {
        Some(fin) => format!("du {} au {}", date_heure(f.debut), date_heure(fin)),
        None => format!("depuis le {}, sans fin prévue", date_heure(f.debut)),
    }
}

pub fn ton_ligne(l: &LigneRegistre) -> TonEtat {
    if l.annule {
        TonEtat::Neutre
    } else if l.urgent {
        TonEtat::Mal
    } else {
        TonEtat::Info
    }
}

/// Premier jour proposé : il y a sept jours.
pub fn debut_par_defaut(aujourdhui: NaiveDate) -> NaiveDate {
    aujourdhui - Duration::days(7)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn jour(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn ligne() -> LigneRegistre {
        LigneRegistre {
            id: Uuid::nil(),
            eleve_nom: "Alex Martin".into(),
            classe: None,
            origine: "premiers_secours".into(),
            urgent: false,
            envoye_le: None,
            arrivee_le: DateTime::from_timestamp(1_790_000_000, 0),
            a_posteriori: true,
            contexte: "journee".into(),
            confidentiel: false,
            issue: Some("secours".into()),
            issue_le: DateTime::from_timestamp(1_790_000_600, 0),
            secours_numero: Some("15".into()),
            secours_appel_le: None,
            secours_arrivee_le: None,
            mesures: vec!["froid".into(), "appel_15".into()],
            a_valider: false,
            annule: false,
            corrections: 0,
        }
    }

    #[test]
    fn arrivee_des_secours_une_seule_fois() {
        let mut l = ligne();
        assert!(arrivee_secours_a_noter(&l));
        l.secours_arrivee_le = l.issue_le;
        assert!(!arrivee_secours_a_noter(&l));
        assert!(detail_ligne(&l).contains("secours arrivés à"));
        l.secours_arrivee_le = None;
        l.annule = true;
        assert!(!arrivee_secours_a_noter(&l));
        assert!(heure_arrivee_secours("").is_err());
        assert!(heure_arrivee_secours("2026-12-27T10:15").is_ok());
    }

    #[test]
    fn chaque_code_a_un_libelle() {
        for (c, _) in MOTIFS_FERMETURE {
            assert_ne!(libelle_motif(c), "Motif inconnu", "{c}");
        }
        for (c, _) in MESURES {
            assert_ne!(libelle_mesure(c), "Mesure inconnue", "{c}");
        }
        for o in ["envoye", "venu_seul", "premiers_secours"] {
            assert_ne!(libelle_origine(o), "Origine inconnue", "{o}");
        }
        for i in [
            "retour_classe",
            "secours",
            "parti_sans_autorisation",
            "non_arrive",
            "domicile",
            "transport_famille",
            "internat",
        ] {
            assert_ne!(libelle_issue(i), "Issue inconnue", "{i}");
        }
        assert_eq!(options_motifs().len(), 5);
    }

    #[test]
    fn la_periode_est_controlee() {
        assert_eq!(
            valider_periode("2026-12-01", "2026-12-05"),
            Ok((jour(12, 1), jour(12, 5)))
        );
        assert!(valider_periode("", "2026-12-05").is_err());
        assert!(valider_periode("2026-12-05", "2026-12-01").is_err());
        assert!(valider_periode("2025-01-01", "2026-12-01").is_err());
        assert_eq!(debut_par_defaut(jour(12, 8)), jour(12, 1));
    }

    #[test]
    fn la_ligne_du_registre_ne_porte_ni_motif_ni_soin() {
        let d = detail_ligne(&ligne());
        assert!(d.starts_with("Premiers secours (vie scolaire) · "));
        assert!(d.contains("saisie différée"));
        assert!(d.contains("Froid, Appel du 15"));
        assert!(d.contains("Secours appelés (15)"));
        assert_eq!(ton_ligne(&ligne()), TonEtat::Info);
        let mut a = ligne();
        a.annule = true;
        assert_eq!(ton_ligne(&a), TonEtat::Neutre);
    }

    #[test]
    fn la_correction_porte_une_heure_sauf_annulation() {
        let motif = "Saisie faite après coup";
        assert!(valider_correction("", "", motif).is_err());
        assert!(valider_correction("arrivee_le", "", motif).is_err());
        assert!(valider_correction("arrivee_le", "2026-12-05T09:30", "court").is_err());
        assert!(valider_correction("issue_le", "2026-12-05T09:30", motif)
            .unwrap()
            .1
            .is_some());
        assert_eq!(valider_correction("annulation", "", motif).unwrap().1, None);
    }

    #[test]
    fn la_fermeture_se_prepare_et_se_rouvre_une_fois() {
        assert_eq!(fin_prevue(""), Ok(None));
        assert!(fin_prevue("demain").is_err());
        assert!(fin_prevue("2026-12-10").unwrap().is_some());
        assert!(motif_choisi("formation").is_ok());
        assert!(motif_choisi("").is_err());
        let f = FermetureInfirmerie {
            id: Uuid::nil(),
            debut: DateTime::from_timestamp(1_790_000_000, 0).unwrap(),
            fin_prevue: None,
            motif: "absence".into(),
            rouverte_le: None,
        };
        let mut e = EtatFermetures {
            ouverte: false,
            cause: Some("fermeture".into()),
            fermeture: Some(f.clone()),
            fermetures_a_venir: vec![],
        };
        assert!(peut_rouvrir(&e).is_some());
        assert!(periode_fermeture(&f).contains("sans fin prévue"));
        e.fermeture.as_mut().unwrap().rouverte_le = f.fin_prevue.or(Some(f.debut));
        assert!(peut_rouvrir(&e).is_none());
    }
}
