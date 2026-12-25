//! Logique d'écran pure des enseignements externes et du contrôle du baccalauréat (socle 21, V16), sans Leptos ni
//! réseau, testée en natif.
//!
//! Aucune règle métier ici : l'état d'une moyenne, « à relancer » (J-15), « en retard », les manques du
//! baccalauréat et l'évaluation de remplacement sont calculés par le serveur. L'écran met en forme, prépare les
//! corps et refuse seulement ce que le serveur refuserait (bornes de longueur, liste fermée des canaux).

use ent_types::evaluations_v16::{
    ControleBacDto, ManqueBacDto, ModifierEnseignementExterneBody, MoyenneAttendueDto,
    MoyennesAttenduesDto, TracerRelanceBody, CANAUX_RELANCE,
};
use std::collections::HashMap;
use uuid::Uuid;

pub const MOTIF_MIN: usize = 3;
pub const MOTIF_MAX: usize = 500;
pub const MESSAGE_MIN: usize = 3;
pub const MESSAGE_MAX: usize = 2000;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "saisie" => "Moyenne saisie",
        "en_attente" => "En attente de l'organisme",
        "manquante" => "Moyenne manquante",
        _ => "État inconnu",
    }
}

pub fn libelle_canal(canal: &str) -> &'static str {
    match canal {
        "courriel" => "Courriel",
        "telephone" => "Téléphone",
        "courrier" => "Courrier",
        "autre" => "Autre",
        _ => "Canal inconnu",
    }
}

/// Canaux proposés, dans l'ordre de la liste fermée du serveur.
pub fn options_canaux() -> Vec<(String, String)> {
    CANAUX_RELANCE
        .iter()
        .map(|c| (c.to_string(), libelle_canal(c).to_string()))
        .collect()
}

/// Libellé de l'évaluation de remplacement convoquée (V4), ou la conduite à tenir quand il n'y en a pas (R-29).
pub fn libelle_remplacement(remplacement: &Option<String>) -> &'static str {
    match remplacement.as_deref() {
        None => "Aucune convoquée : à proposer",
        Some("convoque") => "Convoqué",
        Some("passe") => "Passée",
        Some("absent_justifie") => "Absent (justifié)",
        Some("absent_non_justifie") => "Absent (non justifié)",
        Some(_) => "État inconnu",
    }
}

/// Phrase lue pour une ligne : la couleur ne porte jamais seule l'information.
pub fn phrase_attendue(a: &MoyenneAttendueDto) -> String {
    let mut p = format!(
        "{} {}, {} ({}) : {}",
        a.eleve_prenom,
        a.eleve_nom,
        a.matiere,
        a.organisme_libelle.as_deref().unwrap_or(&a.organisme),
        libelle_etat(&a.etat).to_lowercase()
    );
    if a.en_retard {
        p.push_str(", en retard");
    } else if a.a_relancer {
        p.push_str(", à relancer");
    }
    p
}

/// Une ligne se relance tant que rien n'est saisi ; la décision (J-15, déjà relancée) reste celle du serveur, mais
/// l'écran ne propose pas de relancer une moyenne déjà saisie.
pub fn relancable(a: &MoyenneAttendueDto) -> bool {
    a.etat != "saisie"
}

/// Phrase d'échéance de la classe.
pub fn phrase_arret(d: &MoyennesAttenduesDto) -> String {
    match (d.date_arret, d.jours_avant_arret) {
        (None, _) => "Aucune date d'arrêt des notes n'est fixée pour cette classe.".to_string(),
        (Some(date), Some(j)) if j > 1 => {
            format!(
                "Arrêt des notes le {} (dans {j} jours).",
                date.format("%d/%m/%Y")
            )
        }
        (Some(date), Some(1)) => {
            format!("Arrêt des notes le {} (demain).", date.format("%d/%m/%Y"))
        }
        (Some(date), Some(0)) => {
            format!(
                "Arrêt des notes le {} (aujourd'hui).",
                date.format("%d/%m/%Y")
            )
        }
        (Some(date), Some(j)) => format!(
            "Arrêt des notes le {} (passé depuis {} jour(s)).",
            date.format("%d/%m/%Y"),
            -j
        ),
        (Some(date), None) => format!("Arrêt des notes le {}.", date.format("%d/%m/%Y")),
    }
}

/// Résumé des comptes du serveur.
pub fn phrase_totaux(d: &MoyennesAttenduesDto) -> String {
    if d.attendues.is_empty() {
        return "Aucun enseignement externe attendu pour cette classe et cette période."
            .to_string();
    }
    format!(
        "{} enseignement(s) attendu(s), {} manquant(s), {} à relancer.",
        d.attendues.len(),
        d.manquantes,
        d.a_relancer
    )
}

/// Corps pour tracer une relance : canal de la liste fermée, message facultatif (3 à 2 000 caractères).
pub fn corps_relance(
    periode_id: Uuid,
    canal: &str,
    message: &str,
) -> Result<TracerRelanceBody, String> {
    if !CANAUX_RELANCE.contains(&canal) {
        return Err("Choisissez le canal par lequel vous avez relancé l'organisme.".to_string());
    }
    let m = message.trim();
    let message = if m.is_empty() {
        None
    } else {
        let n = m.chars().count();
        if !(MESSAGE_MIN..=MESSAGE_MAX).contains(&n) {
            return Err(format!(
                "Le message doit faire entre {MESSAGE_MIN} et {MESSAGE_MAX} caractères."
            ));
        }
        Some(m.to_string())
    };
    Ok(TracerRelanceBody {
        periode_id,
        canal: canal.to_string(),
        message,
    })
}

/// Corps pour faire évoluer un enseignement externe (direction) : au moins un changement, un motif de 3 à
/// 500 caractères. Un champ laissé vide reste inchangé ; `effacer_referent` vide le référent.
pub fn corps_modification(
    au: &str,
    rouvrir: bool,
    organisme_libelle: &str,
    referent: &str,
    effacer_referent: bool,
    motif: &str,
) -> Result<ModifierEnseignementExterneBody, String> {
    let au_date = if au.trim().is_empty() {
        None
    } else {
        Some(
            chrono::NaiveDate::parse_from_str(au.trim(), "%Y-%m-%d")
                .map_err(|_| "La date de clôture n'est pas valide.".to_string())?,
        )
    };
    if rouvrir && au_date.is_some() {
        return Err("Rouvrir un enseignement et le clore à une date sont contradictoires.".into());
    }
    let libelle = organisme_libelle.trim();
    let referent = referent.trim();
    if effacer_referent && !referent.is_empty() {
        return Err(
            "Saisissez un référent ou cochez « Effacer le référent », pas les deux.".into(),
        );
    }
    if au_date.is_none()
        && !rouvrir
        && libelle.is_empty()
        && referent.is_empty()
        && !effacer_referent
    {
        return Err("Indiquez au moins un changement.".to_string());
    }
    let motif = motif.trim();
    let n = motif.chars().count();
    if !(MOTIF_MIN..=MOTIF_MAX).contains(&n) {
        return Err(format!(
            "Le motif doit faire entre {MOTIF_MIN} et {MOTIF_MAX} caractères."
        ));
    }
    let facultatif = |s: &str| (!s.is_empty()).then(|| s.to_string());
    Ok(ModifierEnseignementExterneBody {
        au: au_date,
        rouvrir,
        organisme_libelle: facultatif(libelle),
        referent: facultatif(referent),
        effacer_referent,
        motif: motif.to_string(),
    })
}

/// Nom d'affichage d'un élève du contrôle du baccalauréat : « Prénom Nom », ou « Élève non listé » quand la classe
/// ne le donne pas (jamais un identifiant à l'écran).
pub fn nom_eleve(noms: &HashMap<Uuid, String>, id: Uuid) -> String {
    noms.get(&id)
        .cloned()
        .unwrap_or_else(|| "Élève non listé".to_string())
}

/// Manques regroupés par élève, dans l'ordre alphabétique des noms ; au sein d'un élève, l'ordre du serveur.
pub fn manques_par_eleve(
    c: &ControleBacDto,
    noms: &HashMap<Uuid, String>,
) -> Vec<(String, Vec<ManqueBacDto>)> {
    let mut groupes: Vec<(Uuid, String, Vec<ManqueBacDto>)> = Vec::new();
    for m in &c.manques {
        match groupes.iter_mut().find(|(id, _, _)| *id == m.eleve_id) {
            Some((_, _, l)) => l.push(m.clone()),
            None => groupes.push((m.eleve_id, nom_eleve(noms, m.eleve_id), vec![m.clone()])),
        }
    }
    groupes.sort_by_key(|g| g.1.to_lowercase());
    groupes.into_iter().map(|(_, n, l)| (n, l)).collect()
}

/// Phrase du contrôle du baccalauréat.
pub fn phrase_bac(c: &ControleBacDto) -> String {
    if !c.applicable {
        return if c.niveau.is_none() {
            "Cette classe n'est ni une première ni une terminale : le contrôle ne s'applique pas."
                .to_string()
        } else {
            "Le contrôle ne s'applique qu'à la dernière période de l'année.".to_string()
        };
    }
    if c.manques.is_empty() {
        return "Tous les enseignements ont une moyenne annuelle chiffrée.".to_string();
    }
    format!(
        "{} enseignement(s) sans moyenne annuelle, dont {} sans évaluation de remplacement convoquée.",
        c.manques.len(),
        c.sans_remplacement
    )
}

pub fn libelle_niveau_bac(niveau: &Option<String>) -> &'static str {
    match niveau.as_deref() {
        Some("premiere") => "Première",
        Some("terminale") => "Terminale",
        _ => "Hors baccalauréat",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn attendue(etat: &str) -> MoyenneAttendueDto {
        MoyenneAttendueDto {
            enseignement_externe_id: id(1),
            eleve_id: id(2),
            eleve_nom: "Martin".into(),
            eleve_prenom: "Léa".into(),
            matiere_id: id(3),
            matiere: "Anglais".into(),
            organisme: "CNED".into(),
            organisme_libelle: None,
            referent: None,
            compte_moyenne_generale: true,
            etat: etat.into(),
            statut: None,
            publiee: false,
            derniere_relance_le: None,
            derniere_relance_canal: None,
            relances: 0,
            a_relancer: false,
            en_retard: false,
        }
    }

    fn manque(eleve: u128, matiere: &str, remplacement: Option<&str>) -> ManqueBacDto {
        ManqueBacDto {
            eleve_id: id(eleve),
            matiere_id: id(99),
            matiere: matiere.into(),
            facultatif: false,
            externe: false,
            remplacement: remplacement.map(str::to_string),
        }
    }

    fn bac(applicable: bool, niveau: Option<&str>, manques: Vec<ManqueBacDto>) -> ControleBacDto {
        ControleBacDto {
            periode_id: id(7),
            classe_id: id(8),
            applicable,
            niveau: niveau.map(str::to_string),
            derniere_periode: applicable,
            sans_remplacement: manques
                .iter()
                .filter(|m| !m.facultatif && m.remplacement.is_none())
                .count(),
            manques,
        }
    }

    #[test]
    fn la_phrase_dit_l_etat_sans_la_couleur() {
        let mut a = attendue("manquante");
        assert_eq!(
            phrase_attendue(&a),
            "Léa Martin, Anglais (CNED) : moyenne manquante"
        );
        a.a_relancer = true;
        assert!(phrase_attendue(&a).ends_with(", à relancer"));
        a.en_retard = true;
        assert!(phrase_attendue(&a).ends_with(", en retard"));
        a.organisme_libelle = Some("Lycée Jules Verne".into());
        assert!(phrase_attendue(&a).contains("(Lycée Jules Verne)"));
    }

    #[test]
    fn une_moyenne_saisie_ne_se_relance_pas() {
        assert!(!relancable(&attendue("saisie")));
        assert!(relancable(&attendue("en_attente")));
        assert!(relancable(&attendue("manquante")));
    }

    #[test]
    fn les_phrases_d_arret_couvrent_chaque_cas() {
        let base = |date: Option<NaiveDate>, j: Option<i64>| MoyennesAttenduesDto {
            periode_id: id(1),
            classe_id: id(2),
            date_arret: date,
            etat_classe: "ouverte".into(),
            jours_avant_arret: j,
            attendues: vec![],
            a_relancer: 0,
            manquantes: 0,
        };
        let d = NaiveDate::from_ymd_opt(2026, 12, 18);
        assert!(phrase_arret(&base(None, None)).contains("Aucune date"));
        assert!(phrase_arret(&base(d, Some(12))).contains("dans 12 jours"));
        assert!(phrase_arret(&base(d, Some(1))).contains("demain"));
        assert!(phrase_arret(&base(d, Some(0))).contains("aujourd'hui"));
        assert!(phrase_arret(&base(d, Some(-3))).contains("passé depuis 3 jour(s)"));
        assert!(phrase_arret(&base(d, Some(12))).contains("18/12/2026"));
        assert!(phrase_totaux(&base(d, None)).contains("Aucun enseignement externe"));
    }

    #[test]
    fn la_relance_exige_un_canal_de_la_liste_et_borne_le_message() {
        let p = id(5);
        assert!(corps_relance(p, "pigeon", "").is_err());
        assert!(corps_relance(p, "courriel", "ab").is_err());
        assert!(corps_relance(p, "courriel", &"x".repeat(2001)).is_err());
        let ok = corps_relance(p, "telephone", "   ").unwrap();
        assert_eq!(ok.message, None);
        assert_eq!(ok.canal, "telephone");
        let ok = corps_relance(p, "courriel", "  Bonjour  ").unwrap();
        assert_eq!(ok.message.as_deref(), Some("Bonjour"));
    }

    #[test]
    fn tous_les_canaux_du_serveur_ont_un_libelle() {
        for c in CANAUX_RELANCE {
            assert_ne!(libelle_canal(c), "Canal inconnu", "{c}");
        }
        assert_eq!(options_canaux().len(), CANAUX_RELANCE.len());
    }

    #[test]
    fn la_modification_exige_un_changement_et_un_motif() {
        assert!(corps_modification("", false, "", "", false, "Changement d'organisme").is_err());
        assert!(corps_modification("", false, "Lycée X", "", false, "ab").is_err());
        assert!(corps_modification("", false, "Lycée X", "", false, &"m".repeat(501)).is_err());
        assert!(corps_modification("31/12/2026", false, "", "", false, "Fin de suivi").is_err());
        assert!(corps_modification("2026-12-18", true, "", "", false, "Fin de suivi").is_err());
        assert!(corps_modification("", false, "", "M. Durand", true, "Fin de suivi").is_err());
        let b = corps_modification("2026-12-18", false, " ", "", false, "  Fin de suivi ").unwrap();
        assert_eq!(b.au, NaiveDate::from_ymd_opt(2026, 12, 18));
        assert_eq!(b.organisme_libelle, None);
        assert_eq!(b.motif, "Fin de suivi");
        let b = corps_modification("", true, "", "", false, "Reprise du suivi").unwrap();
        assert!(b.rouvrir && b.au.is_none());
        let b = corps_modification("", false, "", "", true, "Référent parti").unwrap();
        assert!(b.effacer_referent && b.referent.is_none());
    }

    #[test]
    fn le_bac_regroupe_par_eleve_sans_jamais_montrer_d_identifiant() {
        let mut noms = HashMap::new();
        noms.insert(id(1), "Zoé Adam".to_string());
        noms.insert(id(2), "Alice Bernard".to_string());
        let c = bac(
            true,
            Some("terminale"),
            vec![
                manque(1, "Histoire", None),
                manque(2, "Maths", Some("convoque")),
                manque(1, "Anglais", Some("passe")),
                manque(3, "Physique", None),
            ],
        );
        let g = manques_par_eleve(&c, &noms);
        let noms_g: Vec<&str> = g.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(noms_g, ["Alice Bernard", "Zoé Adam", "Élève non listé"]);
        assert_eq!(g[1].1.len(), 2);
        assert_eq!(g[1].1[0].matiere, "Histoire");
    }

    #[test]
    fn les_phrases_du_bac_disent_pourquoi_rien_n_est_controle() {
        assert!(phrase_bac(&bac(false, None, vec![])).contains("ni une première ni une terminale"));
        assert!(phrase_bac(&bac(false, Some("terminale"), vec![])).contains("dernière période"));
        assert!(
            phrase_bac(&bac(true, Some("terminale"), vec![])).contains("Tous les enseignements")
        );
        let c = bac(
            true,
            Some("premiere"),
            vec![manque(1, "A", None), manque(1, "B", Some("passe"))],
        );
        assert_eq!(
            phrase_bac(&c),
            "2 enseignement(s) sans moyenne annuelle, dont 1 sans évaluation de remplacement convoquée."
        );
        assert_eq!(libelle_niveau_bac(&Some("premiere".into())), "Première");
        assert_eq!(libelle_remplacement(&None), "Aucune convoquée : à proposer");
        assert_eq!(libelle_remplacement(&Some("convoque".into())), "Convoqué");
    }
}
