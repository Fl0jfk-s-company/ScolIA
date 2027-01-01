//! Logique d'écran des notes de frais (socle 48, CG6b), sans Leptos ni réseau : libellés, phrases lisibles sans la couleur,
//! contrôle de saisie avant envoi, gestes proposés. Aucune règle métier : le serveur décide (droits, séparation des tâches, plafonds).

use chrono::NaiveDate;
use ent_types::comptabilite_notes_frais::*;
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};

/// Natures de dépense proposées, dans l'ordre d'affichage : (code, libellé).
pub const NATURES: [(&str, &str); 7] = [
    ("repas", "Repas"),
    ("transport", "Transport"),
    ("hebergement", "Hébergement"),
    ("peage_parking", "Péage, parking"),
    ("fournitures", "Fournitures"),
    ("autre", "Autre dépense"),
    ("kilometrique", "Frais kilométriques"),
];

pub fn libelle_nature(code: &str) -> &'static str {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("dépense")
}

pub fn libelle_etat_note(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "brouillon",
        "soumise" => "soumise, à valider",
        "a_completer" => "à compléter",
        "validee" => "validée, à comptabiliser",
        "refusee" => "refusée",
        "comptabilisee" => "comptabilisée, à rembourser",
        "payee" => "remboursée",
        "annulee" => "annulée",
        _ => "état inconnu",
    }
}

pub fn ton_note(etat: &str) -> TonEtat {
    match etat {
        "payee" => TonEtat::Ok,
        "validee" | "comptabilisee" => TonEtat::Info,
        "soumise" | "a_completer" => TonEtat::Avertissement,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

fn libelle_etape(e: &str) -> &'static str {
    match e {
        "direction" => "la direction",
        _ => "le responsable",
    }
}

/// « NF-2026-00012 — Colloque à Rouen : 84,20 € TTC, soumise, à valider (attendue : le responsable) ».
pub fn phrase_note(n: &NoteFraisDto) -> String {
    let mut s = format!(
        "{} — {} : {} TTC, {}",
        n.numero,
        n.objet,
        euros(n.total_ttc_centimes),
        libelle_etat_note(&n.etat)
    );
    if n.etat == "soumise" {
        if let Some(e) = n.etape_attendue.as_deref() {
            s.push_str(&format!(" (attendue : {})", libelle_etape(e)));
        }
    }
    if let Some(m) = n
        .motif_decision
        .as_deref()
        .filter(|_| matches!(n.etat.as_str(), "refusee" | "a_completer"))
    {
        s.push_str(&format!(", motif : {m}"));
    }
    if let Some(m) = n.annulee_motif.as_deref() {
        s.push_str(&format!(", motif : {m}"));
    }
    s
}

/// « 12/03/2026 — Repas : déjeuner client, 24,00 € TTC (dont 4,00 € de TVA), compte 625600, justificatif joint ».
pub fn phrase_ligne(l: &LigneNoteFraisDto) -> String {
    let mut s = format!(
        "{} — {} : {}, {} TTC",
        l.date_depense.format("%d/%m/%Y"),
        libelle_nature(&l.nature),
        l.libelle,
        euros(l.montant_ttc_centimes)
    );
    if l.nature == "kilometrique" {
        if let (Some(km), Some(cv)) = (l.distance_km, l.cv_fiscaux) {
            s.push_str(&format!(
                " ({km} km, {cv} CV, trajet {}",
                l.trajet.as_deref().unwrap_or("non précisé")
            ));
            if let Some(c) = l.cumul_avant_km.filter(|c| *c > 0) {
                s.push_str(&format!(", {c} km déjà indemnisés cette année"));
            }
            s.push(')');
        }
    } else {
        if l.montant_tva_centimes > 0 {
            s.push_str(&format!(" (dont {} de TVA)", euros(l.montant_tva_centimes)));
        }
        s.push_str(if l.justificatif_objet_id.is_some() {
            ", justificatif joint"
        } else {
            ", justificatif manquant"
        });
    }
    s.push_str(&format!(", compte {}", l.compte_numero));
    s
}

pub fn phrase_total_agent(t: &TotalNotesFraisAgentDto) -> String {
    format!(
        "Agent {} : {} note(s), {} TTC",
        &t.agent_user_id.to_string()[..8],
        t.nb_notes,
        euros(t.total_ttc_centimes)
    )
}

pub fn phrase_bareme(b: &BaremeKmDto) -> String {
    let cv = if b.cv_min == b.cv_max {
        format!("{} CV", b.cv_min)
    } else if b.cv_max >= 50 {
        format!("{} CV et plus", b.cv_min)
    } else {
        format!("{} à {} CV", b.cv_min, b.cv_max)
    };
    let m = |milli: i32| format!("{},{:03} €/km", milli / 1000, milli % 1000);
    format!(
        "{cv} : jusqu'à {} km {} ; jusqu'à {} km {} + {} ; au-delà {}{}",
        b.d1_max_km,
        m(b.tranche1_milli),
        b.d2_max_km,
        m(b.tranche2_milli),
        euros(b.tranche2_forfait_centimes),
        m(b.tranche3_milli),
        if b.a_confirmer {
            " (à confirmer par l'expert-comptable)"
        } else {
            ""
        }
    )
}

fn entier(s: &str, nom: &str, min: i32, max: i32) -> Result<i32, String> {
    let n: i32 = s
        .trim()
        .parse()
        .map_err(|_| format!("{nom} : un nombre entier."))?;
    if !(min..=max).contains(&n) {
        return Err(format!("{nom} : de {min} à {max}."));
    }
    Ok(n)
}

/// Une ligne saisie à l'écran → corps de requête : mêmes contrôles de forme que le serveur, pour répondre avant l'envoi.
#[allow(clippy::too_many_arguments)]
pub fn composer_ligne(
    nature: &str,
    date: &str,
    libelle: &str,
    montant_ttc: &str,
    tva_pct: &str,
    trajet: &str,
    distance_km: &str,
    cv_fiscaux: &str,
    justificatif: &str,
) -> Result<LigneNoteFraisBody, String> {
    if !NATURES.iter().any(|(c, _)| *c == nature) {
        return Err("Choisissez la nature de la dépense.".into());
    }
    let date_depense = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de la dépense : jour, mois, année.".to_string())?;
    let l = libelle.trim();
    if l.is_empty() || l.chars().count() > 200 {
        return Err("Libellé : 1 à 200 caractères.".into());
    }
    let justificatif_objet_id =
        match justificatif.trim() {
            "" => None,
            j => Some(Uuid::parse_str(j).map_err(|_| {
                "Justificatif : identifiant du fichier déposé invalide.".to_string()
            })?),
        };
    let mut b = LigneNoteFraisBody {
        date_depense: Some(date_depense),
        nature: nature.to_string(),
        libelle: l.to_string(),
        justificatif_objet_id,
        ..Default::default()
    };
    if nature == "kilometrique" {
        let t = trajet.trim();
        if t.is_empty() || t.chars().count() > 200 {
            return Err("Trajet : de 1 à 200 caractères (départ, arrivée, motif).".into());
        }
        b.trajet = Some(t.to_string());
        b.distance_km = Some(entier(distance_km, "Distance (km)", 1, 5000)?);
        b.cv_fiscaux =
            Some(i16::try_from(entier(cv_fiscaux, "Puissance fiscale (CV)", 1, 50)?).unwrap_or(1));
        return Ok(b);
    }
    b.montant_ttc_centimes =
        Some(centimes_depuis_saisie(montant_ttc).map_err(|e| format!("Montant TTC : {e}"))?);
    b.tva_bp = Some(if tva_pct.trim().is_empty() {
        0
    } else {
        let pct: f64 = tva_pct
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| "TVA : un taux en pourcentage.".to_string())?;
        if !(0.0..=30.0).contains(&pct) {
            return Err("TVA : entre 0 et 30 %.".into());
        }
        (pct * 100.0).round() as i32
    });
    Ok(b)
}

pub fn composer_note(
    objet: &str,
    lignes: Vec<LigneNoteFraisBody>,
) -> Result<CreerNoteFraisBody, String> {
    let o = objet.trim();
    if o.is_empty() || o.chars().count() > 200 {
        return Err(
            "Objet : 1 à 200 caractères (par exemple « Colloque à Rouen, 12 mars »).".into(),
        );
    }
    if lignes.is_empty() {
        return Err("Ajoutez au moins une ligne de frais.".into());
    }
    Ok(CreerNoteFraisBody {
        objet: o.to_string(),
        lignes,
    })
}

/// Lignes d'une note existante renvoyées au serveur avec le justificatif `objet` posé sur la ligne `ligne` : `PUT` remplace toutes
/// les lignes, on rend donc les autres telles quelles (un trajet repart avec sa distance et sa puissance, le barème le recalcule).
pub fn lignes_avec_justificatif(
    lignes: &[LigneNoteFraisDto],
    ligne: Uuid,
    objet: Uuid,
) -> Vec<LigneNoteFraisBody> {
    lignes
        .iter()
        .map(|l| {
            let km = l.nature == "kilometrique";
            LigneNoteFraisBody {
                date_depense: Some(l.date_depense),
                nature: l.nature.clone(),
                libelle: l.libelle.clone(),
                montant_ttc_centimes: (!km).then_some(l.montant_ttc_centimes),
                tva_bp: (!km).then_some(l.tva_bp),
                compte_numero: Some(l.compte_numero.clone()),
                trajet: l.trajet.clone(),
                distance_km: l.distance_km,
                cv_fiscaux: l.cv_fiscaux,
                justificatif_objet_id: if l.id == ligne {
                    Some(objet)
                } else {
                    l.justificatif_objet_id
                },
            }
        })
        .collect()
}

/// Une pièce se joint à une dépense (pas à un trajet) sans justificatif, sur sa propre note encore modifiable.
pub fn peut_joindre_piece(n: &NoteFraisDto, a_moi: bool, l: &LigneNoteFraisDto) -> bool {
    a_moi
        && matches!(n.etat.as_str(), "brouillon" | "a_completer")
        && l.nature != "kilometrique"
        && l.justificatif_objet_id.is_none()
}

/// Droits du moteur utiles à l'écran (le serveur reste seul juge).
#[derive(Clone, Copy, Default)]
pub struct DroitsNotes {
    pub valideur: bool,
    pub direction: bool,
    pub comptable: bool,
    pub regleur: bool,
}

/// Gestes proposés sur une note selon son état et le rôle de la personne ; `a_moi` : c'est sa propre note.
pub fn actions_note(n: &NoteFraisDto, a_moi: bool, d: DroitsNotes) -> Vec<&'static str> {
    let mut v = Vec::new();
    match n.etat.as_str() {
        "brouillon" | "a_completer" if a_moi => {
            v.push("soumettre");
            v.push("annuler");
        }
        "soumise" => {
            let etape_ok = match n.etape_attendue.as_deref() {
                Some("direction") => d.direction,
                _ => d.valideur,
            };
            if !a_moi && etape_ok {
                v.extend(["valider", "renvoyer", "refuser"]);
            }
            if a_moi || d.valideur {
                v.push("annuler");
            }
        }
        "validee" => {
            if !a_moi && d.comptable {
                v.push("comptabiliser");
            }
            if d.valideur || d.comptable {
                v.push("annuler");
            }
        }
        "comptabilisee" if !a_moi && d.regleur => v.push("regler"),
        _ => {}
    }
    v
}

pub fn libelle_action(a: &str) -> &'static str {
    match a {
        "soumettre" => "Soumettre à validation",
        "valider" => "Valider",
        "renvoyer" => "Renvoyer à compléter",
        "refuser" => "Refuser",
        "annuler" => "Annuler la note",
        "comptabiliser" => "Comptabiliser",
        "regler" => "Constater le remboursement",
        _ => "Action",
    }
}

/// Phrase de confirmation après l'action (« Note validée. »).
pub fn confirmation_action(a: &str) -> &'static str {
    match a {
        "soumettre" => "Note soumise à validation.",
        "valider" => "Note validée.",
        "renvoyer" => "Note renvoyée à son auteur pour complément.",
        "refuser" => "Note refusée.",
        "annuler" => "Note annulée.",
        "comptabiliser" => "Note comptabilisée.",
        "regler" => "Remboursement constaté.",
        _ => "Action enregistrée.",
    }
}

/// Le motif est obligatoire pour refuser, renvoyer et annuler.
pub fn motif_requis(a: &str) -> bool {
    matches!(a, "refuser" | "renvoyer" | "annuler")
}

/// Réglages des notes de frais : plafonds en euros, ancienneté en jours.
pub fn composer_parametres_notes(
    plafond_note: &str,
    plafond_ligne: &str,
    anciennete: &str,
) -> Result<ModifierNoteFraisParametreBody, String> {
    let euros = |nom: &str, s: &str| {
        centimes_depuis_saisie(s)
            .ok()
            .filter(|c| *c > 0)
            .ok_or_else(|| format!("{nom} : un montant en euros, au-dessus de zéro."))
    };
    Ok(ModifierNoteFraisParametreBody {
        plafond_note_centimes: Some(euros("Plafond d'une note", plafond_note)?),
        plafond_ligne_centimes: Some(euros("Plafond d'une ligne", plafond_ligne)?),
        anciennete_max_jours: Some(
            anciennete
                .trim()
                .parse::<i32>()
                .ok()
                .filter(|j| *j > 0)
                .ok_or_else(|| "Ancienneté : un nombre de jours.".to_string())?,
        ),
    })
}

/// « 0,529 » (€ par kilomètre) en millièmes : 529.
pub fn millimes_depuis_saisie(s: &str) -> Result<i32, String> {
    let t = s.trim().replace(',', ".");
    let (entier, decimales) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let chiffres = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
    if entier.is_empty() || entier.len() > 2 || decimales.len() > 3 {
        return Err("Coefficient : en euros par kilomètre, trois décimales au plus.".into());
    }
    if !chiffres(entier) || !chiffres(decimales) {
        return Err("Coefficient : en euros par kilomètre, trois décimales au plus.".into());
    }
    let v: i32 = format!("{entier}{decimales:0<3}")
        .parse()
        .map_err(|_| "Coefficient illisible.".to_string())?;
    if !(1..=5000).contains(&v) {
        return Err("Coefficient : de 0,001 à 5 € par kilomètre.".into());
    }
    Ok(v)
}

/// 529 → « 0,529 ».
pub fn saisie_depuis_millimes(v: i32) -> String {
    format!("{},{:03}", v / 1000, v % 1000)
}

/// 123456 centimes → « 1234,56 ».
pub fn saisie_depuis_centimes(c: i64) -> String {
    format!("{},{:02}", c / 100, c % 100)
}

pub struct SaisieBareme<'a> {
    pub d1: &'a str,
    pub d2: &'a str,
    pub tranche1: &'a str,
    pub tranche2: &'a str,
    pub forfait: &'a str,
    pub tranche3: &'a str,
}

/// Une tranche complète est renvoyée : la ligne devient « confirmée ».
pub fn composer_bareme(s: SaisieBareme<'_>) -> Result<ModifierBaremeKmBody, String> {
    let km = |x: &str| {
        x.trim()
            .parse::<i32>()
            .ok()
            .filter(|v| *v > 0)
            .ok_or_else(|| "Borne : un nombre de kilomètres.".to_string())
    };
    let (d1, d2) = (km(s.d1)?, km(s.d2)?);
    if d1 >= d2 {
        return Err("La première borne précède la seconde.".into());
    }
    let forfait = if s.forfait.trim().is_empty() {
        0
    } else {
        centimes_depuis_saisie(s.forfait).map_err(|e| format!("Forfait : {e}"))?
    };
    Ok(ModifierBaremeKmBody {
        d1_max_km: Some(d1),
        d2_max_km: Some(d2),
        tranche1_milli: Some(millimes_depuis_saisie(s.tranche1)?),
        tranche2_milli: Some(millimes_depuis_saisie(s.tranche2)?),
        tranche2_forfait_centimes: Some(forfait),
        tranche3_milli: Some(millimes_depuis_saisie(s.tranche3)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reglages_et_bareme_saisis() {
        let p = composer_parametres_notes("500", "150,50", "90").unwrap();
        assert_eq!(p.plafond_note_centimes, Some(50_000));
        assert_eq!(p.plafond_ligne_centimes, Some(15_050));
        assert!(composer_parametres_notes("0", "1", "90").is_err());
        assert!(composer_parametres_notes("1", "1", "x").is_err());
        assert_eq!(millimes_depuis_saisie("0,529"), Ok(529));
        assert_eq!(millimes_depuis_saisie("0.6"), Ok(600));
        assert_eq!(saisie_depuis_millimes(529), "0,529");
        assert!(millimes_depuis_saisie("6").is_err());
        assert!(millimes_depuis_saisie("0,5294").is_err());
        let s = |d2| SaisieBareme {
            d1: "5000",
            d2,
            tranche1: "0,6",
            tranche2: "0,3",
            forfait: "1500",
            tranche3: "0,4",
        };
        assert_eq!(
            composer_bareme(s("20000"))
                .unwrap()
                .tranche2_forfait_centimes,
            Some(150_000)
        );
        assert!(composer_bareme(s("4000")).is_err());
    }
    use chrono::{TimeZone, Utc};

    fn note(etat: &str) -> NoteFraisDto {
        NoteFraisDto {
            id: Uuid::nil(),
            numero: "NF-2026-00001".into(),
            agent_user_id: Uuid::nil(),
            objet: "Colloque".into(),
            etat: etat.into(),
            total_ht_centimes: 7_000,
            total_tva_centimes: 1_400,
            total_ttc_centimes: 8_400,
            nb_lignes: 1,
            niveau_requis: None,
            etape_attendue: Some("responsable".into()),
            derogation_plafond_motif: None,
            soumise_le: None,
            valide_1_par_user_id: None,
            valide_1_le: None,
            valide_2_par_user_id: None,
            valide_2_le: None,
            motif_decision: None,
            annulee_motif: None,
            tiers_numero: None,
            comptabilisee_le: None,
            cree_le: Utc.with_ymd_and_hms(2026, 3, 1, 9, 0, 0).unwrap(),
        }
    }

    #[test]
    fn chaque_action_a_une_confirmation_lisible() {
        for a in [
            "soumettre",
            "valider",
            "renvoyer",
            "refuser",
            "annuler",
            "comptabiliser",
            "regler",
        ] {
            assert!(confirmation_action(a).ends_with('.'));
            assert_ne!(confirmation_action(a), "Action enregistrée.");
        }
    }

    #[test]
    fn phrase_note_dit_l_etat_et_l_etape_sans_la_couleur() {
        let p = phrase_note(&note("soumise"));
        assert!(
            p.contains("soumise, à valider")
                && p.contains("attendue : le responsable")
                && p.contains("84,00")
        );
    }

    #[test]
    fn ligne_depense_exige_un_montant_et_une_date() {
        assert!(composer_ligne("repas", "", "Déjeuner", "24", "10", "", "", "", "").is_err());
        assert!(
            composer_ligne("repas", "2026-03-12", "Déjeuner", "", "10", "", "", "", "").is_err()
        );
        let l = composer_ligne(
            "repas",
            "2026-03-12",
            "Déjeuner",
            "24,00",
            "10",
            "",
            "",
            "",
            "",
        )
        .unwrap();
        assert_eq!(
            (l.montant_ttc_centimes, l.tva_bp),
            (Some(2_400), Some(1_000))
        );
        assert!(composer_ligne(
            "repas",
            "2026-03-12",
            "Déjeuner",
            "24",
            "40",
            "",
            "",
            "",
            ""
        )
        .is_err());
        assert!(composer_ligne(
            "repas",
            "2026-03-12",
            "Déjeuner",
            "24",
            "",
            "",
            "",
            "",
            "pas-un-uuid"
        )
        .is_err());
    }

    #[test]
    fn ligne_kilometrique_exige_trajet_distance_et_puissance_et_ignore_le_montant() {
        assert!(composer_ligne(
            "kilometrique",
            "2026-03-12",
            "Visite",
            "",
            "",
            "",
            "30",
            "5",
            ""
        )
        .is_err());
        assert!(composer_ligne(
            "kilometrique",
            "2026-03-12",
            "Visite",
            "",
            "",
            "Rouen-Caen",
            "0",
            "5",
            ""
        )
        .is_err());
        let l = composer_ligne(
            "kilometrique",
            "2026-03-12",
            "Visite",
            "999",
            "",
            "Rouen-Caen",
            "120",
            "5",
            "",
        )
        .unwrap();
        assert_eq!(
            (l.distance_km, l.cv_fiscaux, l.montant_ttc_centimes),
            (Some(120), Some(5), None)
        );
    }

    #[test]
    fn note_sans_ligne_refusee_avant_envoi() {
        assert!(composer_note("Colloque", vec![]).is_err());
        assert!(composer_note(" ", vec![LigneNoteFraisBody::default()]).is_err());
    }

    #[test]
    fn gestes_selon_l_etat_et_le_role() {
        let aucun = DroitsNotes::default();
        assert_eq!(
            actions_note(&note("brouillon"), true, aucun),
            vec!["soumettre", "annuler"]
        );
        assert!(actions_note(&note("brouillon"), false, aucun).is_empty());
        let valideur = DroitsNotes {
            valideur: true,
            ..aucun
        };
        assert_eq!(
            actions_note(&note("soumise"), false, valideur),
            vec!["valider", "renvoyer", "refuser", "annuler"]
        );
        // On ne propose jamais de valider sa propre note.
        assert_eq!(
            actions_note(&note("soumise"), true, valideur),
            vec!["annuler"]
        );
        let mut n = note("soumise");
        n.etape_attendue = Some("direction".into());
        assert!(!actions_note(&n, false, valideur).contains(&"valider"));
        assert!(actions_note(
            &n,
            false,
            DroitsNotes {
                direction: true,
                ..aucun
            }
        )
        .contains(&"valider"));
        let comptable = DroitsNotes {
            comptable: true,
            ..aucun
        };
        assert_eq!(
            actions_note(&note("validee"), false, comptable),
            vec!["comptabiliser", "annuler"]
        );
        assert!(actions_note(&note("comptabilisee"), false, comptable).is_empty());
        assert_eq!(
            actions_note(
                &note("comptabilisee"),
                false,
                DroitsNotes {
                    regleur: true,
                    ..aucun
                }
            ),
            vec!["regler"]
        );
        assert!(actions_note(
            &note("payee"),
            false,
            DroitsNotes {
                regleur: true,
                comptable: true,
                valideur: true,
                direction: true
            }
        )
        .is_empty());
    }

    #[test]
    fn motif_pour_refuser_renvoyer_annuler() {
        assert!(motif_requis("refuser") && motif_requis("renvoyer") && motif_requis("annuler"));
        assert!(!motif_requis("valider") && !motif_requis("soumettre"));
    }

    #[test]
    fn bareme_lisible() {
        let b = BaremeKmDto {
            id: Uuid::nil(),
            annee: 2026,
            cv_min: 5,
            cv_max: 5,
            d1_max_km: 5000,
            d2_max_km: 20000,
            tranche1_milli: 636,
            tranche2_milli: 357,
            tranche2_forfait_centimes: 139_500,
            tranche3_milli: 427,
            a_confirmer: true,
        };
        let p = phrase_bareme(&b);
        assert!(p.contains("5 CV") && p.contains("0,636 €/km") && p.contains("à confirmer"));
    }

    fn ligne(id: u128, nature: &str, justificatif: Option<Uuid>) -> LigneNoteFraisDto {
        LigneNoteFraisDto {
            id: Uuid::from_u128(id),
            ordre: 1,
            date_depense: NaiveDate::from_ymd_opt(2026, 3, 12).unwrap(),
            nature: nature.into(),
            libelle: "Ligne".into(),
            montant_ht_centimes: 2_000,
            tva_bp: 2_000,
            montant_tva_centimes: 400,
            montant_ttc_centimes: 2_400,
            compte_numero: "625600".into(),
            trajet: (nature == "kilometrique").then(|| "Rouen - Caen".to_string()),
            distance_km: (nature == "kilometrique").then_some(120),
            cv_fiscaux: (nature == "kilometrique").then_some(5),
            cumul_avant_km: None,
            justificatif_objet_id: justificatif,
        }
    }

    #[test]
    fn la_piece_se_pose_sur_la_bonne_ligne_et_les_autres_restent() {
        let deja = Uuid::from_u128(90);
        let neuf = Uuid::from_u128(91);
        let l = vec![
            ligne(1, "repas", Some(deja)),
            ligne(2, "transport", None),
            ligne(3, "kilometrique", None),
        ];
        let r = lignes_avec_justificatif(&l, Uuid::from_u128(2), neuf);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].justificatif_objet_id, Some(deja));
        assert_eq!(r[1].justificatif_objet_id, Some(neuf));
        assert_eq!(r[1].montant_ttc_centimes, Some(2_400));
        assert_eq!(r[1].tva_bp, Some(2_000));
        // Le trajet repart sans montant : le barème décide.
        assert_eq!(r[2].montant_ttc_centimes, None);
        assert_eq!(r[2].distance_km, Some(120));
        assert_eq!(r[2].cv_fiscaux, Some(5));
        assert_eq!(r[2].justificatif_objet_id, None);
    }

    #[test]
    fn la_piece_se_joint_seulement_a_une_depense_sans_justificatif_de_sa_note_ouverte() {
        let sans = ligne(1, "repas", None);
        assert!(peut_joindre_piece(&note("brouillon"), true, &sans));
        assert!(peut_joindre_piece(&note("a_completer"), true, &sans));
        assert!(!peut_joindre_piece(&note("soumise"), true, &sans));
        assert!(!peut_joindre_piece(&note("brouillon"), false, &sans));
        assert!(!peut_joindre_piece(
            &note("brouillon"),
            true,
            &ligne(2, "kilometrique", None)
        ));
        assert!(!peut_joindre_piece(
            &note("brouillon"),
            true,
            &ligne(3, "repas", Some(Uuid::nil()))
        ));
    }
}
