//! Logique d'écran des achats récurrents (socle 48, CG3b), sans Leptos ni réseau : libellés, phrases lisibles sans la couleur,
//! contrôle de saisie avant envoi, gestes proposés. Aucune règle métier : le serveur décide.

use chrono::NaiveDate;
use ent_types::comptabilite_achats::LigneDemandeBody;
use ent_types::comptabilite_recurrences::*;
use ent_web_ui::TonEtat;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

pub const JOURS: [(&str, &str); 7] = [
    ("1", "lundi"),
    ("2", "mardi"),
    ("3", "mercredi"),
    ("4", "jeudi"),
    ("5", "vendredi"),
    ("6", "samedi"),
    ("7", "dimanche"),
];

pub fn libelle_jour(n: i16) -> &'static str {
    JOURS
        .iter()
        .find(|(c, _)| c.parse::<i16>().ok() == Some(n))
        .map(|(_, l)| *l)
        .unwrap_or("jour inconnu")
}

pub fn libelle_etat_recurrence(etat: &str) -> &'static str {
    match etat {
        "active" => "active",
        "suspendue" => "suspendue",
        "terminee" => "terminée",
        _ => "état inconnu",
    }
}

pub fn ton_recurrence(etat: &str) -> TonEtat {
    match etat {
        "active" => TonEtat::Ok,
        "suspendue" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// « Lait du lundi : chaque lundi, 1 ligne, prochaine échéance le 21/12/2026 ».
pub fn phrase_recurrence(r: &RecurrenceDto) -> String {
    let rythme = match (r.periodicite.as_str(), r.jour_semaine, r.jour_du_mois) {
        ("hebdomadaire", Some(j), _) => format!("chaque {}", libelle_jour(j)),
        ("mensuelle", _, Some(j)) => format!("le {j} de chaque mois"),
        _ => "rythme inconnu".to_string(),
    };
    let mut s = format!("{} : {rythme}, {} ligne(s)", r.objet, r.nb_lignes);
    match r.prochaine_echeance {
        Some(p) => s.push_str(&format!(", prochaine échéance le {}", p.format("%d/%m/%Y"))),
        None => s.push_str(", plus d'échéance"),
    }
    if let Some(f) = r.date_fin {
        s.push_str(&format!(", jusqu'au {}", f.format("%d/%m/%Y")));
    }
    if let Some(m) = r.motif_etat.as_deref() {
        s.push_str(&format!(" — {m}"));
    }
    s
}

pub fn phrase_occurrence(o: &OccurrenceDto) -> String {
    let date = o.echeance.format("%d/%m/%Y");
    match o.issue.as_str() {
        "generee" => format!(
            "{date} : brouillon {} préparé",
            o.demande_numero.as_deref().unwrap_or("")
        ),
        "ignoree" => format!(
            "{date} : ignorée ({})",
            o.detail.as_deref().unwrap_or("trop ancienne")
        ),
        "echec" => format!(
            "{date} : non préparée ({})",
            o.detail.as_deref().unwrap_or("cause inconnue")
        ),
        _ => format!("{date} : issue inconnue"),
    }
}

/// « DA-2026-00007 — Cartouches : 200,00 € HT, en attente de la direction depuis 5 jour(s), 2 relance(s) ».
pub fn phrase_attente(d: &DemandeEnAttenteDto) -> String {
    let etape = if d.etape_attendue == "direction" {
        "la direction"
    } else {
        "le responsable"
    };
    let mut s = format!(
        "{} — {} : {} HT, attend {etape} depuis {} jour(s), {} relance(s)",
        d.numero,
        d.objet,
        euros(d.total_ht_centimes),
        d.jours_attente,
        d.nb_relances
    );
    if let Some(l) = d.derniere_relance_le {
        s.push_str(&format!(", dernière le {}", l.format("%d/%m/%Y")));
    }
    s
}

pub fn phrase_groupe(g: &GroupeRegroupableDto) -> String {
    format!(
        "Fournisseur {} : {} demandes validées, {} HT au total",
        g.fournisseur_numero,
        g.nb_demandes,
        euros(g.total_ht_centimes)
    )
}

pub fn phrase_demande_regroupable(d: &DemandeRegroupableDto) -> String {
    let mut s = format!(
        "{} — {} : {} HT",
        d.numero,
        d.objet,
        euros(d.total_ht_centimes)
    );
    if let Some(j) = d.date_souhaitee {
        s.push_str(&format!(", souhaitée le {}", j.format("%d/%m/%Y")));
    }
    s
}

fn texte_ou_none(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|t| !t.is_empty())
}

/// Une ligne du modèle depuis la saisie : l'article du catalogue ou une désignation, une quantité, un prix et un compte.
pub fn composer_ligne(
    article: &str,
    designation: &str,
    quantite: &str,
    pu: &str,
    compte: &str,
) -> Result<LigneDemandeBody, String> {
    let article = texte_ou_none(article);
    let designation = texte_ou_none(designation);
    if article.is_none() && designation.is_none() {
        return Err("Indiquez un article du catalogue ou une désignation.".into());
    }
    let q: i32 = quantite
        .trim()
        .parse()
        .map_err(|_| "Quantité : un nombre entier.".to_string())?;
    if !(1..=1_000_000).contains(&q) {
        return Err("Quantité : de 1 à 1 000 000.".into());
    }
    let pu_ht_centimes = match texte_ou_none(pu) {
        Some(p) => Some(centimes_depuis_saisie(&p)?),
        None if article.is_some() => None,
        None => return Err("Prix unitaire HT obligatoire sans article du catalogue.".into()),
    };
    Ok(LigneDemandeBody {
        designation,
        quantite: q,
        pu_ht_centimes,
        compte_numero: texte_ou_none(compte),
        article_code: article,
        ..Default::default()
    })
}

/// La récurrence depuis la saisie. `jour` : jour de la semaine (1 à 7) ou du mois (1 à 28) selon la périodicité.
pub fn composer_recurrence(
    objet: &str,
    periodicite: &str,
    jour: &str,
    debut: &str,
    fin: &str,
    lignes: Vec<LigneDemandeBody>,
) -> Result<CreerRecurrenceBody, String> {
    let objet = objet.trim();
    if objet.is_empty() {
        return Err("L'objet est obligatoire.".into());
    }
    if objet.chars().count() > 200 {
        return Err("Objet : 200 caractères au plus.".into());
    }
    if lignes.is_empty() {
        return Err("Ajoutez au moins une ligne.".into());
    }
    let j: i16 = jour
        .trim()
        .parse()
        .map_err(|_| "Jour : un nombre.".to_string())?;
    let (jour_semaine, jour_du_mois) = match periodicite {
        "hebdomadaire" if (1..=7).contains(&j) => (Some(j), None),
        "mensuelle" if (1..=28).contains(&j) => (None, Some(j)),
        "hebdomadaire" => return Err("Jour de la semaine : de lundi à dimanche.".into()),
        "mensuelle" => return Err("Jour du mois : de 1 à 28.".into()),
        _ => return Err("Périodicité : hebdomadaire ou mensuelle.".into()),
    };
    let date = |s: &str, nom: &str| {
        NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
            .map_err(|_| format!("{nom} : une date valide."))
    };
    let date_debut = date(debut, "Date de début")?;
    let date_fin = match texte_ou_none(fin) {
        Some(f) => Some(date(&f, "Date de fin")?),
        None => None,
    };
    if date_fin.is_some_and(|f| f < date_debut) {
        return Err("La date de fin précède la date de début.".into());
    }
    Ok(CreerRecurrenceBody {
        objet: objet.to_string(),
        periodicite: periodicite.to_string(),
        jour_semaine,
        jour_du_mois,
        date_debut,
        date_fin,
        lignes,
        ..Default::default()
    })
}

/// Réglages de relance depuis la saisie (quatre entiers) : tout champ vide reste inchangé.
pub fn composer_parametres(
    apres: &str,
    intervalle: &str,
    max: &str,
    rattrapage: &str,
) -> Result<ModifierAchatsParametreBody, String> {
    fn champ(s: &str, nom: &str, min: i32, max: i32) -> Result<Option<i32>, String> {
        let t = s.trim();
        if t.is_empty() {
            return Ok(None);
        }
        let n: i32 = t
            .parse()
            .map_err(|_| format!("{nom} : un nombre entier."))?;
        if !(min..=max).contains(&n) {
            return Err(format!("{nom} : de {min} à {max}."));
        }
        Ok(Some(n))
    }
    Ok(ModifierAchatsParametreBody {
        relance_apres_jours: champ(apres, "Première relance (jours)", 1, 60)?,
        relance_intervalle_jours: champ(intervalle, "Intervalle entre relances (jours)", 1, 60)?,
        relance_max: champ(max, "Nombre de relances", 1, 20)?,
        rattrapage_max_jours: champ(
            rattrapage,
            "Rattrapage des échéances manquées (jours)",
            0,
            60,
        )?,
    })
}

pub fn phrase_parametres(p: &AchatsParametreDto) -> String {
    format!(
        "Première relance après {} jour(s), puis tous les {} jour(s), au plus {} fois ; une échéance de plus de {} jour(s) n'est pas rattrapée.",
        p.relance_apres_jours, p.relance_intervalle_jours, p.relance_max, p.rattrapage_max_jours
    )
}

/// Gestes proposés sur une récurrence selon son état (le serveur contrôle : propriétaire, état).
pub fn actions_recurrence(etat: &str) -> Vec<&'static str> {
    match etat {
        "active" => vec!["generer", "suspendre", "terminer"],
        "suspendue" => vec!["reprendre", "terminer"],
        _ => vec![],
    }
}

pub fn libelle_action(a: &str) -> &'static str {
    match a {
        "generer" => "Préparer maintenant",
        "suspendre" => "Suspendre",
        "reprendre" => "Reprendre",
        "terminer" => "Terminer",
        _ => "Action",
    }
}

pub fn motif_requis(a: &str) -> bool {
    matches!(a, "suspendre" | "terminer")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn rec() -> RecurrenceDto {
        RecurrenceDto {
            id: Uuid::nil(),
            objet: "Lait du lundi".into(),
            demandeur_user_id: Uuid::nil(),
            fournisseur_id: None,
            fournisseur_suggere: None,
            lieu_livraison: None,
            justification: None,
            periodicite: "hebdomadaire".into(),
            jour_semaine: Some(1),
            jour_du_mois: None,
            date_debut: NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(),
            date_fin: None,
            prochaine_echeance: NaiveDate::from_ymd_opt(2026, 12, 21),
            etat: "active".into(),
            motif_etat: None,
            nb_lignes: 2,
        }
    }

    #[test]
    fn phrases_lisibles_sans_la_couleur() {
        assert_eq!(
            phrase_recurrence(&rec()),
            "Lait du lundi : chaque lundi, 2 ligne(s), prochaine échéance le 21/12/2026"
        );
        let m = RecurrenceDto {
            periodicite: "mensuelle".into(),
            jour_semaine: None,
            jour_du_mois: Some(5),
            etat: "suspendue".into(),
            motif_etat: Some("vacances".into()),
            ..rec()
        };
        assert!(
            phrase_recurrence(&m).contains("le 5 de chaque mois")
                && phrase_recurrence(&m).ends_with("— vacances")
        );
        let o = OccurrenceDto {
            echeance: NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(),
            issue: "echec".into(),
            demande_id: None,
            demande_numero: None,
            detail: Some("fournisseur bloqué".into()),
            le: Utc.with_ymd_and_hms(2026, 12, 28, 8, 0, 0).unwrap(),
        };
        assert_eq!(
            phrase_occurrence(&o),
            "28/12/2026 : non préparée (fournisseur bloqué)"
        );
    }

    #[test]
    fn ligne_du_modele_exige_un_article_ou_un_prix() {
        assert!(composer_ligne("", "", "1", "1", "606400").is_err());
        assert!(composer_ligne("", "Lait", "0", "1", "606400").is_err());
        assert!(composer_ligne("", "Lait", "1", "", "606400").is_err());
        let l = composer_ligne("", "Lait", "10", "1,20", "606400").unwrap();
        assert_eq!((l.quantite, l.pu_ht_centimes), (10, Some(120)));
        // Un article du catalogue apporte son prix du jour.
        let l = composer_ligne("RAMETTE", "", "5", "", "").unwrap();
        assert_eq!(
            (l.article_code.as_deref(), l.pu_ht_centimes, l.compte_numero),
            (Some("RAMETTE"), None, None)
        );
    }

    #[test]
    fn recurrence_composee_et_controlee_avant_envoi() {
        let l = vec![composer_ligne("", "Lait", "10", "1", "606400").unwrap()];
        let b = composer_recurrence(" Lait ", "hebdomadaire", "1", "2026-12-21", "", l.clone())
            .unwrap();
        assert_eq!(
            (b.objet.as_str(), b.jour_semaine, b.jour_du_mois, b.date_fin),
            ("Lait", Some(1), None, None)
        );
        let b = composer_recurrence(
            "Lait",
            "mensuelle",
            "5",
            "2026-12-21",
            "2027-06-30",
            l.clone(),
        )
        .unwrap();
        assert_eq!((b.jour_semaine, b.jour_du_mois), (None, Some(5)));
        assert!(composer_recurrence("", "hebdomadaire", "1", "2026-12-21", "", l.clone()).is_err());
        assert!(
            composer_recurrence("x", "hebdomadaire", "8", "2026-12-21", "", l.clone()).is_err()
        );
        assert!(composer_recurrence("x", "mensuelle", "31", "2026-12-21", "", l.clone()).is_err());
        assert!(composer_recurrence("x", "annuelle", "1", "2026-12-21", "", l.clone()).is_err());
        assert!(
            composer_recurrence("x", "hebdomadaire", "1", "21/12/2026", "", l.clone()).is_err()
        );
        assert!(
            composer_recurrence("x", "hebdomadaire", "1", "2026-12-21", "2026-12-01", l).is_err()
        );
        assert!(composer_recurrence("x", "hebdomadaire", "1", "2026-12-21", "", vec![]).is_err());
    }

    #[test]
    fn reglages_de_relance_controles_avant_envoi() {
        let b = composer_parametres("3", "", "4", " 7 ").unwrap();
        assert_eq!(
            (
                b.relance_apres_jours,
                b.relance_intervalle_jours,
                b.relance_max,
                b.rattrapage_max_jours
            ),
            (Some(3), None, Some(4), Some(7))
        );
        assert!(composer_parametres("0", "", "", "").is_err());
        assert!(composer_parametres("", "61", "", "").is_err());
        assert!(composer_parametres("", "", "x", "").is_err());
        assert!(composer_parametres("", "", "", "-1").is_err());
        let p = AchatsParametreDto {
            relance_apres_jours: 3,
            relance_intervalle_jours: 2,
            relance_max: 4,
            rattrapage_max_jours: 7,
        };
        assert!(
            phrase_parametres(&p).starts_with("Première relance après 3 jour(s), puis tous les 2")
        );
    }

    #[test]
    fn gestes_selon_l_etat() {
        assert_eq!(
            actions_recurrence("active"),
            vec!["generer", "suspendre", "terminer"]
        );
        assert_eq!(
            actions_recurrence("suspendue"),
            vec!["reprendre", "terminer"]
        );
        assert!(actions_recurrence("terminee").is_empty());
        assert!(
            motif_requis("suspendre") && motif_requis("terminer") && !motif_requis("reprendre")
        );
    }

    #[test]
    fn attente_et_regroupement() {
        let d = DemandeEnAttenteDto {
            demande_id: Uuid::nil(),
            numero: "DA-2026-00007".into(),
            objet: "Cartouches".into(),
            demandeur_user_id: Uuid::nil(),
            total_ht_centimes: 20_000,
            etape_attendue: "direction".into(),
            soumise_le: Utc.with_ymd_and_hms(2026, 12, 10, 9, 0, 0).unwrap(),
            jours_attente: 5,
            nb_relances: 2,
            derniere_relance_le: None,
            relance_possible: true,
        };
        assert_eq!(phrase_attente(&d), "DA-2026-00007 — Cartouches : 200,00\u{a0}€ HT, attend la direction depuis 5 jour(s), 2 relance(s)");
        let g = GroupeRegroupableDto {
            fournisseur_id: Uuid::nil(),
            fournisseur_numero: "F000003".into(),
            nb_demandes: 2,
            total_ht_centimes: 30_000,
            demandes: vec![],
        };
        assert_eq!(
            phrase_groupe(&g),
            "Fournisseur F000003 : 2 demandes validées, 300,00\u{a0}€ HT au total"
        );
    }
}
