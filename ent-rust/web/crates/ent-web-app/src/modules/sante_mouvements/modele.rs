//! Logique d'écran pure des mouvements de l'infirmerie (socle 34, S2a, écrans SW1) : libellés, tons, saisies.
//! Aucun motif ni soin n'existe dans ce domaine : le serveur ne les porte pas. L'autorité (cercle de soins,
//! confidentialité, N-0) reste au serveur ; l'écran n'affiche que ce qu'il reçoit.

use chrono::{DateTime, Utc};
use ent_web_api::{EtatInfirmerie, MouvementSante};
use ent_web_ui::TonEtat;

use crate::noyau::temps::a_paris;

/// Repos : bornes du serveur (5 à 120 minutes).
pub const REPOS_MIN: i64 = 5;
pub const REPOS_MAX: i64 = 120;

/// Issues proposées à l'infirmerie : (code, libellé). Les remises à la famille relèvent d'un autre écran.
pub const ISSUES: [(&str, &str); 4] = [
    ("retour_classe", "Retour en classe"),
    ("secours", "Secours appelés"),
    ("parti_sans_autorisation", "Parti sans autorisation"),
    ("non_arrive", "Jamais arrivé"),
];

/// Mesures de premiers secours (codes du serveur).
pub const MESURES_SECOURS: [(&str, &str); 10] = [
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

pub const ISSUES_SECOURS: [(&str, &str); 3] = [
    ("retour_classe", "Retour en classe"),
    ("secours", "Secours appelés"),
    ("parti_sans_autorisation", "Parti sans autorisation"),
];

/// Au moins une mesure ; un numéro si les secours ont été appelés (et seulement alors).
pub fn valider_secours(
    mesures: &[String],
    issue: &str,
    numero: &str,
) -> Result<Option<String>, &'static str> {
    if mesures.is_empty() {
        return Err("Cochez au moins une mesure.");
    }
    if issue != "secours" {
        return Ok(None);
    }
    if NUMEROS_SECOURS.iter().any(|(c, _)| *c == numero) {
        Ok(Some(numero.to_string()))
    } else {
        Err("Indiquez le numéro appelé.")
    }
}

pub const NUMEROS_SECOURS: [(&str, &str); 4] = [
    ("15", "15 (SAMU)"),
    ("18", "18 (pompiers)"),
    ("112", "112 (urgences)"),
    ("114", "114 (urgences par SMS)"),
];

pub const CONTEXTES: [(&str, &str); 3] = [
    ("journee", "Journée"),
    ("nuit_internat", "Nuit d'internat"),
    ("sortie", "Sortie"),
];

pub fn options_de(liste: &[(&str, &str)], premier: Option<&str>) -> Vec<(String, String)> {
    premier
        .map(|p| (String::new(), p.to_string()))
        .into_iter()
        .chain(liste.iter().map(|(c, l)| (c.to_string(), l.to_string())))
        .collect()
}

fn libelle_dans(liste: &[(&str, &str)], code: &str, defaut: &'static str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| defaut.to_string())
}

pub const RESULTATS_APPEL: [(&str, &str); 4] = [
    ("joint", "Joint"),
    ("messagerie", "Message laissé"),
    ("sans_reponse", "Sans réponse"),
    ("numero_errone", "Numéro erroné"),
];
pub const MODES_REMISE: [(&str, &str); 4] = [
    ("famille", "Avec la famille"),
    ("transport_famille", "Transport organisé par la famille"),
    ("majeur_seul", "Élève majeur, seul"),
    ("internat", "Retour à l'internat"),
];
pub const PREUVES: [(&str, &str); 2] = [
    ("remis_a", "Coché « remis à »"),
    ("signature_tablette", "Signature sur la tablette"),
];
pub const CAUSES_REFUS: [(&str, &str); 4] = [
    ("interdite", "Personne interdite"),
    ("non_autorisee", "Non autorisée à venir le chercher"),
    ("inconnue", "Inconnue au dossier"),
    ("piece_absente", "Pas de pièce d'identité"),
];

pub fn libelle_de(liste: &[(&str, &str)], code: &str) -> String {
    libelle_dans(liste, code, "Inconnu")
}

/// « Molly Weasley (mère, responsable légal) · 06… · peut venir le chercher ».
pub fn resume_joignable(j: &ent_web_api::Joignable) -> String {
    let mut s = format!(
        "{} ({}{})",
        j.nom,
        j.relation,
        if j.titulaire {
            ", responsable légal"
        } else {
            ""
        }
    );
    for t in [&j.telephone, &j.telephone_2].into_iter().flatten() {
        s.push_str(&format!(" · {t}"));
    }
    if j.peut_recuperer {
        s.push_str(" · peut venir le chercher");
    }
    s
}

pub fn libelle_issue(code: &str) -> String {
    libelle_dans(&ISSUES, code, "Issue inconnue")
}

pub fn libelle_contexte(code: &str) -> String {
    libelle_dans(&CONTEXTES, code, "Contexte inconnu")
}

pub fn libelle_origine(code: &str) -> &'static str {
    match code {
        "envoye" => "Envoyé par un adulte",
        "venu_seul" => "Venu seul",
        "premiers_secours" => "Premiers secours (vie scolaire)",
        _ => "Origine inconnue",
    }
}

pub fn libelle_cause(cause: Option<&str>) -> &'static str {
    match cause {
        Some("fermeture") => "Infirmerie fermée (fermeture déclarée)",
        Some("sans_soignant") => "Infirmerie fermée (aucun soignant en fonction)",
        _ => "Infirmerie fermée",
    }
}

/// Titre de l'état de l'infirmerie.
pub fn titre_etat(e: &EtatInfirmerie) -> &'static str {
    if e.ouverte {
        "Infirmerie ouverte"
    } else {
        libelle_cause(e.cause.as_deref())
    }
}

pub fn ton_etat(e: &EtatInfirmerie) -> TonEtat {
    if e.ouverte {
        TonEtat::Ok
    } else {
        TonEtat::Mal
    }
}

/// Statut d'un envoi vu de l'envoyeur : jamais de motif, « pris en charge » pour tout ce qui est confidentiel.
pub fn libelle_statut_envoi(statut: &str) -> &'static str {
    match statut {
        "en_route" => "En route",
        "non_arrive" => "Jamais arrivé : à rechercher",
        "retour_en_classe" => "Retour en classe",
        "pris_en_charge" => "Pris en charge",
        _ => "Statut inconnu",
    }
}

pub fn ton_statut_envoi(statut: &str) -> TonEtat {
    match statut {
        "non_arrive" => TonEtat::Mal,
        "en_route" => TonEtat::Avertissement,
        "retour_en_classe" => TonEtat::Ok,
        _ => TonEtat::Info,
    }
}

/// « 09:42 » à l'heure de Paris.
pub fn heure_paris(t: DateTime<Utc>) -> String {
    a_paris(t).format("%H:%M").to_string()
}

pub fn depuis(t: DateTime<Utc>) -> String {
    format!("depuis {}", heure_paris(t))
}

/// Repos en minutes, ou la raison du refus (les bornes sont aussi contrôlées par le serveur).
pub fn valider_repos(texte: &str) -> Result<i64, String> {
    let m: i64 = texte
        .trim()
        .parse()
        .map_err(|_| "Indiquez une durée en minutes.".to_string())?;
    if (REPOS_MIN..=REPOS_MAX).contains(&m) {
        Ok(m)
    } else {
        Err(format!(
            "La durée du repos va de {REPOS_MIN} à {REPOS_MAX} minutes."
        ))
    }
}

/// Issue et numéro de secours à envoyer : des secours appelés exigent le numéro appelé.
pub fn choix_issue(issue: &str, numero: &str) -> Result<(String, Option<String>), &'static str> {
    if !ISSUES.iter().any(|(c, _)| *c == issue) {
        return Err("Choisissez l'issue du mouvement.");
    }
    if issue == "secours" {
        if !NUMEROS_SECOURS.iter().any(|(c, _)| *c == numero) {
            return Err("Indiquez le numéro appelé (15, 18, 112 ou 114).");
        }
        Ok((issue.to_string(), Some(numero.to_string())))
    } else {
        Ok((issue.to_string(), None))
    }
}

/// Ligne d'un mouvement présent ou en route : origine, urgence, heure, repos.
pub fn detail_mouvement(m: &MouvementSante) -> String {
    let mut p: Vec<String> = vec![libelle_origine(&m.origine).to_string()];
    if let Some(a) = m.arrivee_le {
        p.push(format!(
            "arrivé à {}{}",
            heure_paris(a),
            if m.a_posteriori {
                " (saisie différée)"
            } else {
                ""
            }
        ));
    } else if let Some(e) = m.envoye_le {
        p.push(format!("envoyé à {}", heure_paris(e)));
    }
    if m.contexte != "journee" {
        p.push(libelle_contexte(&m.contexte));
    }
    if let Some(r) = m.repos_jusqua {
        p.push(format!("repos jusqu'à {}", heure_paris(r)));
    }
    p.join(" · ")
}

pub fn phrase_issue(nom: &str, issue: &str) -> String {
    format!(
        "Clore le mouvement de {nom} : {} ?",
        libelle_issue(issue).to_lowercase()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn etat(ouverte: bool, cause: Option<&str>) -> EtatInfirmerie {
        EtatInfirmerie {
            ouverte,
            cause: cause.map(String::from),
            fermeture: None,
            consigne: None,
        }
    }

    fn mouvement() -> MouvementSante {
        MouvementSante {
            id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            eleve_nom: "Alex Martin".into(),
            classe: Some("6A".into()),
            origine: "envoye".into(),
            urgent: false,
            envoye_le: Some(DateTime::from_timestamp(1_790_000_000, 0).unwrap()),
            arrivee_le: None,
            a_posteriori: false,
            contexte: "journee".into(),
            confidentiel: false,
            repos_jusqua: None,
            issue: None,
            secours_numero: None,
            mesures: vec![],
            a_valider: false,
        }
    }

    #[test]
    fn l_etat_de_l_infirmerie_se_lit() {
        assert_eq!(titre_etat(&etat(true, None)), "Infirmerie ouverte");
        assert_eq!(ton_etat(&etat(true, None)), TonEtat::Ok);
        assert!(titre_etat(&etat(false, Some("sans_soignant"))).contains("aucun soignant"));
        assert!(titre_etat(&etat(false, Some("fermeture"))).contains("fermeture"));
        assert_eq!(ton_etat(&etat(false, None)), TonEtat::Mal);
    }

    #[test]
    fn chaque_code_a_un_libelle() {
        for (c, _) in ISSUES {
            assert_ne!(libelle_issue(c), "Issue inconnue", "{c}");
        }
        for (c, _) in CONTEXTES {
            assert_ne!(libelle_contexte(c), "Contexte inconnu", "{c}");
        }
        for o in ["envoye", "venu_seul", "premiers_secours"] {
            assert_ne!(libelle_origine(o), "Origine inconnue", "{o}");
        }
        for s in [
            "en_route",
            "non_arrive",
            "retour_en_classe",
            "pris_en_charge",
        ] {
            assert_ne!(libelle_statut_envoi(s), "Statut inconnu", "{s}");
        }
        assert_eq!(ton_statut_envoi("non_arrive"), TonEtat::Mal);
    }

    #[test]
    fn le_repos_reste_dans_les_bornes() {
        assert_eq!(valider_repos(" 20 "), Ok(20));
        assert!(valider_repos("4").is_err());
        assert!(valider_repos("121").is_err());
        assert!(valider_repos("abc").is_err());
        assert!(valider_repos("").is_err());
    }

    #[test]
    fn des_secours_exigent_le_numero_appele() {
        assert!(choix_issue("", "").is_err());
        assert!(choix_issue("domicile", "").is_err());
        assert_eq!(
            choix_issue("retour_classe", "15"),
            Ok(("retour_classe".to_string(), None))
        );
        assert!(choix_issue("secours", "").is_err());
        assert!(choix_issue("secours", "17").is_err());
        assert_eq!(
            choix_issue("secours", "15"),
            Ok(("secours".to_string(), Some("15".to_string())))
        );
    }

    #[test]
    fn le_detail_d_un_mouvement_ne_porte_ni_motif_ni_soin() {
        let mut m = mouvement();
        assert!(detail_mouvement(&m).starts_with("Envoyé par un adulte · envoyé à "));
        m.arrivee_le = m.envoye_le;
        m.a_posteriori = true;
        m.contexte = "nuit_internat".into();
        let d = detail_mouvement(&m);
        assert!(d.contains("saisie différée") && d.contains("Nuit d'internat"));
        assert!(phrase_issue("Alex Martin", "retour_classe").contains("retour en classe"));
        assert_eq!(options_de(&ISSUES, Some("—")).len(), 5);
    }

    #[test]
    fn les_premiers_secours_exigent_une_mesure_et_le_numero() {
        let m = vec!["froid".to_string()];
        assert!(valider_secours(&[], "retour_classe", "").is_err());
        assert_eq!(valider_secours(&m, "retour_classe", "15"), Ok(None));
        assert!(valider_secours(&m, "secours", "").is_err());
        assert_eq!(valider_secours(&m, "secours", "15"), Ok(Some("15".into())));
    }
}
