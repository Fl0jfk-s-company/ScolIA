//! Modèle **pur** des réglages de la restauration (socle 40, lot R1) : libellés, validations, états de
//! formulaire, regroupements. Aucun appel réseau, aucune règle métier : le serveur décide (droit
//! `repas.gerer`, délai de pose d'un non-repas, cause « fermeture » refusée) ; l'écran affiche et
//! n'envoie que des valeurs d'une liste fermée.

use chrono::{Duration, NaiveDate, NaiveTime};
use ent_web_api::restauration::{
    ActiviteRepasDto, FormuleRepasDto, FormuleRepasSaisie, HorairesServiceSaisie,
    LigneDroitRepasDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Formules que le serveur accepte, dans l'ordre d'affichage.
pub const FORMULES: [&str; 3] = ["forfait", "reservation", "ticket"];

/// Causes qu'un membre du personnel peut poser (copie de `CauseNonRepas::TOUTES` sans « fermeture »,
/// qui vient du calendrier et que le serveur refuse à la saisie manuelle).
pub const CAUSES_NON_REPAS: [&str; 12] = [
    "exclusion",
    "sortie_scolaire",
    "voyage",
    "stage",
    "internat_absent",
    "absence_justifiee",
    "absence_annoncee",
    "panier_famille",
    "annulation_famille",
    "decision_etablissement",
    "rendez_vous",
    "autre",
];

/// Nombre de jours montrés dans le calendrier des droits d'un élève.
pub const JOURS_DROITS: i64 = 14;

/// Nombre maximal d'élèves proposés après une recherche (le serveur borne aussi).
pub const MAX_RESULTATS_ELEVES: usize = 8;

/// Jours d'ouverture, dans l'ordre de la semaine.
pub const JOURS_SEMAINE: [(&str, &str); 7] = [
    ("lun", "Lundi"),
    ("mar", "Mardi"),
    ("mer", "Mercredi"),
    ("jeu", "Jeudi"),
    ("ven", "Vendredi"),
    ("sam", "Samedi"),
    ("dim", "Dimanche"),
];

pub fn libelle_formule(code: &str) -> &'static str {
    match code {
        "forfait" => "Forfait",
        "reservation" => "Réservation",
        "ticket" => "Ticket",
        _ => "Formule inconnue",
    }
}

pub fn libelle_cause_non_repas(code: &str) -> &'static str {
    match code {
        "fermeture" => "Service fermé",
        "exclusion" => "Exclusion",
        "sortie_scolaire" => "Sortie scolaire",
        "voyage" => "Voyage",
        "stage" => "Stage",
        "internat_absent" => "Absence à l'internat",
        "absence_justifiee" => "Absence justifiée",
        "absence_annoncee" => "Absence annoncée",
        "panier_famille" | "panier_fourni" => "Repas fourni par la famille",
        "annulation_famille" => "Annulé par la famille",
        "decision_etablissement" => "Décision de l'établissement",
        "rendez_vous" => "Rendez-vous",
        "autre" => "Autre cause",
        _ => "Cause inconnue",
    }
}

pub fn libelle_statut_droit(code: &str) -> &'static str {
    match code {
        "du" => "Repas dû",
        "non_du" => "Repas non dû",
        "hors_droit" => "Hors droit",
        "rien" => "Aucun repas",
        _ => "Statut inconnu",
    }
}

pub fn ton_statut_droit(code: &str) -> TonEtat {
    match code {
        "du" => TonEtat::Ok,
        "non_du" => TonEtat::Avertissement,
        "hors_droit" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn options_formules() -> Vec<(String, String)> {
    FORMULES
        .iter()
        .map(|c| ((*c).to_string(), libelle_formule(c).to_string()))
        .collect()
}

pub fn options_causes_non_repas() -> Vec<(String, String)> {
    CAUSES_NON_REPAS
        .iter()
        .map(|c| ((*c).to_string(), libelle_cause_non_repas(c).to_string()))
        .collect()
}

/// Services (activités) sous forme d'options de liste, dans l'ordre reçu.
pub fn options_services(activites: &[ActiviteRepasDto]) -> Vec<(String, String)> {
    activites
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect()
}

/// Libellé d'un service, ou « Service inconnu » (jamais un identifiant à l'écran).
pub fn libelle_service(id: Uuid, activites: &[ActiviteRepasDto]) -> String {
    activites
        .iter()
        .find(|a| a.id == id)
        .map_or_else(|| "Service inconnu".to_string(), |a| a.libelle.clone())
}

/// Libellé d'un point de service : le serveur le fournit, on borne seulement la saisie.
pub fn valider_libelle_point(saisie: &str) -> Result<String, &'static str> {
    let l = saisie.trim();
    if l.is_empty() {
        return Err("Saisissez le nom du point de service.");
    }
    if l.chars().count() > 80 {
        return Err("Le nom d'un point de service est limité à 80 caractères.");
    }
    Ok(l.to_string())
}

/// Libellé d'un repas ou d'une activité à créer.
pub fn valider_libelle_activite(saisie: &str) -> Result<String, &'static str> {
    let l = saisie.trim();
    if l.is_empty() {
        return Err("Saisissez le nom du repas ou de l'activité.");
    }
    if l.chars().count() > 80 {
        return Err("Le nom est limité à 80 caractères.");
    }
    Ok(l.to_string())
}

/// Code interne tiré du nom (« Étude du soir » → « ETUDE-DU-SOIR »), distinct de ceux qui existent : le serveur exige un
/// code unique par établissement et l'écran n'a pas à le faire saisir.
pub fn code_activite(libelle: &str, existantes: &[ActiviteRepasDto]) -> String {
    let mut base = String::new();
    for c in libelle.trim().chars() {
        let c = match c.to_lowercase().next().unwrap_or(c) {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            autre => autre,
        };
        if c.is_ascii_alphanumeric() {
            base.push(c.to_ascii_uppercase());
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    base.truncate(30);
    let base = base.trim_end_matches('-').to_string();
    let base = if base.is_empty() {
        "SERVICE".to_string()
    } else {
        base
    };
    let pris = |c: &str| existantes.iter().any(|a| a.code.eq_ignore_ascii_case(c));
    if !pris(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|c| !pris(c))
        .unwrap_or(base)
}

/// « HH:MM » saisi (champ `time` natif) vers « HH:MM:SS » pour le serveur ; vide = aucune heure.
pub fn heure_optionnelle(saisie: &str) -> Result<Option<String>, &'static str> {
    let s = saisie.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let h = NaiveTime::parse_from_str(s, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(s, "%H:%M:%S"))
        .map_err(|_| "Heure illisible : utilisez le format HH:MM.")?;
    Ok(Some(h.format("%H:%M:%S").to_string()))
}

/// Valeur d'un champ `time` à partir d'une heure du serveur (« 08:30:00 » devient « 08:30 »).
pub fn heure_pour_champ(h: Option<&str>) -> String {
    h.map(|h| h.get(..5).unwrap_or(h).to_string())
        .unwrap_or_default()
}

/// Horaires d'un service : début et fin vont ensemble, la fin suit le début, au moins un jour ouvert.
pub fn valider_horaires(
    debut: &str,
    fin: &str,
    jours: [bool; 7],
) -> Result<HorairesServiceSaisie, &'static str> {
    let d = heure_optionnelle(debut)?;
    let f = heure_optionnelle(fin)?;
    match (&d, &f) {
        (Some(d), Some(f)) if f <= d => return Err("L'heure de fin doit suivre l'heure de début."),
        (Some(_), None) | (None, Some(_)) => {
            return Err("L'heure de début et l'heure de fin vont ensemble.")
        }
        _ => {}
    }
    if !jours.iter().any(|j| *j) {
        return Err("Choisissez au moins un jour d'ouverture.");
    }
    Ok(HorairesServiceSaisie {
        debut: d,
        fin: f,
        lun: jours[0],
        mar: jours[1],
        mer: jours[2],
        jeu: jours[3],
        ven: jours[4],
        sam: jours[5],
        dim: jours[6],
    })
}

/// Champs d'un formulaire de formule (déjà lus des signaux).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChampsFormule {
    pub service: String,
    pub code: String,
    pub dp: bool,
    pub internes: bool,
    pub externes: bool,
    pub commensaux: bool,
    pub heure_reservation: String,
    pub veille: bool,
    pub heure_annulation: String,
    pub annulation_forfait: bool,
}

/// Contrôle local avant envoi ; le serveur reste juge (droit, unicité d'un code par service).
pub fn valider_formule(c: &ChampsFormule) -> Result<FormuleRepasSaisie, &'static str> {
    let activite_id = Uuid::parse_str(c.service.trim()).map_err(|_| "Choisissez un service.")?;
    if !FORMULES.contains(&c.code.as_str()) {
        return Err("Choisissez une formule.");
    }
    if !(c.dp || c.internes || c.externes || c.commensaux) {
        return Err("Ouvrez la formule à au moins une catégorie d'élèves ou de convives.");
    }
    Ok(FormuleRepasSaisie {
        activite_id,
        code: c.code.clone(),
        ouverte_dp: c.dp,
        ouverte_internes: c.internes,
        ouverte_externes: c.externes,
        ouverte_commensaux: c.commensaux,
        heure_limite_reservation: heure_optionnelle(&c.heure_reservation)?,
        veille: c.veille,
        heure_limite_annulation: heure_optionnelle(&c.heure_annulation)?,
        annulation_forfait_permise: c.annulation_forfait,
    })
}

/// Phrase d'une formule pour la liste : à qui elle est ouverte et ses heures limites.
pub fn resume_formule(f: &FormuleRepasDto) -> String {
    let mut ouvertes = Vec::new();
    if f.ouverte_dp {
        ouvertes.push("demi-pensionnaires");
    }
    if f.ouverte_internes {
        ouvertes.push("internes");
    }
    if f.ouverte_externes {
        ouvertes.push("externes");
    }
    if f.ouverte_commensaux {
        ouvertes.push("commensaux");
    }
    let mut p = if ouvertes.is_empty() {
        "Ouverte à personne".to_string()
    } else {
        format!("Ouverte aux {}", ouvertes.join(", "))
    };
    if let Some(h) = &f.heure_limite_reservation {
        p.push_str(&format!(
            ". Réservation jusqu'à {}{}",
            heure_pour_champ(Some(h)),
            if f.veille {
                " la veille"
            } else {
                " le jour même"
            }
        ));
    }
    if let Some(h) = &f.heure_limite_annulation {
        p.push_str(&format!(
            ". Annulation jusqu'à {}",
            heure_pour_champ(Some(h))
        ));
    }
    if f.annulation_forfait_permise {
        p.push_str(". Annulation du forfait permise");
    }
    p.push('.');
    p
}

/// Fenêtre du calendrier des droits : du jour (inclus) sur [`JOURS_DROITS`] jours.
pub fn fenetre_droits(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    (jour, jour + Duration::days(JOURS_DROITS - 1))
}

/// Lignes du calendrier regroupées par jour, dans l'ordre chronologique puis par service.
pub fn droits_par_jour(
    lignes: &[LigneDroitRepasDto],
    activites: &[ActiviteRepasDto],
) -> Vec<(NaiveDate, Vec<LigneDroitRepasDto>)> {
    let mut tri: Vec<LigneDroitRepasDto> = lignes.to_vec();
    let rang = |id: Uuid| {
        activites
            .iter()
            .position(|a| a.id == id)
            .unwrap_or(usize::MAX)
    };
    tri.sort_by_key(|l| (l.jour, rang(l.activite_id)));
    let mut groupes: Vec<(NaiveDate, Vec<LigneDroitRepasDto>)> = Vec::new();
    for l in tri {
        match groupes.last_mut() {
            Some((j, v)) if *j == l.jour => v.push(l),
            _ => groupes.push((l.jour, vec![l])),
        }
    }
    groupes
}

/// Cause principale d'une ligne, en clair, ou rien.
pub fn cause_de_ligne(l: &LigneDroitRepasDto) -> Option<&'static str> {
    l.cause.as_deref().map(libelle_cause_non_repas)
}

/// Contrôle local d'un non-repas : élève, service, jour et cause d'une liste fermée.
pub fn valider_non_repas(
    eleve: Option<Uuid>,
    service: &str,
    jour: Option<NaiveDate>,
    cause: &str,
) -> Result<(Uuid, Uuid, NaiveDate, String), &'static str> {
    let eleve = eleve.ok_or("Choisissez d'abord un élève.")?;
    let service = Uuid::parse_str(service.trim()).map_err(|_| "Choisissez un service.")?;
    let jour = jour.ok_or("Choisissez le jour du non-repas.")?;
    if !CAUSES_NON_REPAS.contains(&cause) {
        return Err("Choisissez une cause dans la liste.");
    }
    Ok((eleve, service, jour, cause.to_string()))
}

/// Terme de recherche d'élève : au moins deux caractères utiles, borné.
pub fn valider_recherche(saisie: &str) -> Result<String, &'static str> {
    let q = saisie.trim();
    if q.chars().count() < 2 {
        return Err("Saisissez au moins deux caractères du nom.");
    }
    if q.chars().count() > 60 {
        return Err("La recherche est limitée à 60 caractères.");
    }
    Ok(q.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_d_activite_sans_accent_et_distinct() {
        assert_eq!(code_activite(" Étude du soir ", &[]), "ETUDE-DU-SOIR");
        assert_eq!(code_activite("!!!", &[]), "SERVICE");
        let existante = ActiviteRepasDto {
            id: Uuid::nil(),
            code: "GARDERIE".into(),
            libelle: "Garderie".into(),
            kind: "garderie".into(),
            actif: true,
        };
        assert_eq!(code_activite("Garderie", &[existante]), "GARDERIE-2");
    }

    fn act(id: u128, l: &str) -> ActiviteRepasDto {
        ActiviteRepasDto {
            id: Uuid::from_u128(id),
            code: l.to_lowercase(),
            libelle: l.to_string(),
            kind: "midi".into(),
            actif: true,
        }
    }

    fn ligne(jour: u32, id: u128, statut: &str) -> LigneDroitRepasDto {
        LigneDroitRepasDto {
            jour: NaiveDate::from_ymd_opt(2026, 12, jour).unwrap(),
            activite_id: Uuid::from_u128(id),
            statut: statut.into(),
            cause: None,
            causes: vec![],
            explication: String::new(),
        }
    }

    #[test]
    fn la_fermeture_ne_se_pose_pas_a_la_main() {
        assert!(!CAUSES_NON_REPAS.contains(&"fermeture"));
        assert_eq!(CAUSES_NON_REPAS.len(), 12);
        for c in CAUSES_NON_REPAS {
            assert_ne!(libelle_cause_non_repas(c), "Cause inconnue", "{c}");
        }
    }

    #[test]
    fn libelles_de_formules_et_statuts() {
        for f in FORMULES {
            assert_ne!(libelle_formule(f), "Formule inconnue");
        }
        assert_eq!(libelle_statut_droit("non_du"), "Repas non dû");
        assert_eq!(libelle_statut_droit("zzz"), "Statut inconnu");
        assert_eq!(ton_statut_droit("hors_droit"), TonEtat::Mal);
    }

    #[test]
    fn point_de_service_borne() {
        assert!(valider_libelle_point("   ").is_err());
        assert!(valider_libelle_point(&"x".repeat(81)).is_err());
        assert_eq!(
            valider_libelle_point("  Self principal ").unwrap(),
            "Self principal"
        );
    }

    #[test]
    fn heures_vers_le_serveur() {
        assert_eq!(heure_optionnelle("").unwrap(), None);
        assert_eq!(
            heure_optionnelle("08:30").unwrap().as_deref(),
            Some("08:30:00")
        );
        assert_eq!(
            heure_optionnelle("08:30:15").unwrap().as_deref(),
            Some("08:30:15")
        );
        assert!(heure_optionnelle("25:00").is_err());
        assert_eq!(heure_pour_champ(Some("08:30:00")), "08:30");
        assert_eq!(heure_pour_champ(None), "");
    }

    #[test]
    fn horaires_coherents() {
        let semaine = [true, true, true, true, true, false, false];
        let h = valider_horaires("11:30", "13:30", semaine).unwrap();
        assert_eq!(h.debut.as_deref(), Some("11:30:00"));
        assert!(h.ven && !h.sam);
        assert!(valider_horaires("11:30", "", semaine).is_err());
        assert!(valider_horaires("13:30", "11:30", semaine).is_err());
        assert!(valider_horaires("11:30", "11:30", semaine).is_err());
        assert!(valider_horaires("11:30", "13:30", [false; 7]).is_err());
        // Sans horaires : le service garde ses jours, sans plage.
        let sans = valider_horaires("", "", semaine).unwrap();
        assert!(sans.debut.is_none() && sans.fin.is_none());
    }

    fn champs() -> ChampsFormule {
        ChampsFormule {
            service: Uuid::from_u128(7).to_string(),
            code: "forfait".into(),
            dp: true,
            internes: false,
            externes: false,
            commensaux: false,
            heure_reservation: String::new(),
            veille: false,
            heure_annulation: "07:45".into(),
            annulation_forfait: true,
        }
    }

    #[test]
    fn formule_validee_avant_envoi() {
        let f = valider_formule(&champs()).unwrap();
        assert_eq!(f.activite_id, Uuid::from_u128(7));
        assert_eq!(f.heure_limite_annulation.as_deref(), Some("07:45:00"));
        assert!(f.heure_limite_reservation.is_none());
        let mut c = champs();
        c.service = "pas-un-id".into();
        assert!(valider_formule(&c).is_err());
        let mut c = champs();
        c.code = "gratuit".into();
        assert!(valider_formule(&c).is_err());
        let mut c = champs();
        c.dp = false;
        assert!(valider_formule(&c).is_err());
        let mut c = champs();
        c.heure_annulation = "abc".into();
        assert!(valider_formule(&c).is_err());
    }

    #[test]
    fn resume_de_formule() {
        let f = FormuleRepasDto {
            id: Uuid::from_u128(1),
            activite_id: Uuid::from_u128(2),
            code: "reservation".into(),
            ouverte_dp: true,
            ouverte_internes: true,
            ouverte_externes: false,
            ouverte_commensaux: false,
            heure_limite_reservation: Some("08:00:00".into()),
            veille: true,
            heure_limite_annulation: None,
            annulation_forfait_permise: false,
        };
        assert_eq!(
            resume_formule(&f),
            "Ouverte aux demi-pensionnaires, internes. Réservation jusqu'à 08:00 la veille."
        );
    }

    #[test]
    fn droits_groupes_par_jour_et_service() {
        let acts = vec![act(1, "Midi"), act(2, "Soir")];
        let lignes = vec![
            ligne(3, 2, "du"),
            ligne(2, 2, "rien"),
            ligne(3, 1, "non_du"),
            ligne(2, 1, "du"),
        ];
        let g = droits_par_jour(&lignes, &acts);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].0.format("%d").to_string(), "02");
        assert_eq!(g[0].1[0].activite_id, Uuid::from_u128(1));
        assert_eq!(g[1].1[0].statut, "non_du");
        assert!(droits_par_jour(&[], &acts).is_empty());
        assert_eq!(
            libelle_service(Uuid::from_u128(9), &acts),
            "Service inconnu"
        );
    }

    #[test]
    fn fenetre_de_quatorze_jours() {
        let j = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let (du, au) = fenetre_droits(j);
        assert_eq!(du, j);
        assert_eq!((au - du).num_days(), JOURS_DROITS - 1);
    }

    #[test]
    fn non_repas_controle() {
        let e = Some(Uuid::from_u128(1));
        let s = Uuid::from_u128(2).to_string();
        let j = NaiveDate::from_ymd_opt(2026, 12, 7);
        assert!(valider_non_repas(e, &s, j, "stage").is_ok());
        assert!(valider_non_repas(None, &s, j, "stage").is_err());
        assert!(valider_non_repas(e, "x", j, "stage").is_err());
        assert!(valider_non_repas(e, &s, None, "stage").is_err());
        assert!(valider_non_repas(e, &s, j, "fermeture").is_err());
        assert!(valider_non_repas(e, &s, j, "inventee").is_err());
    }

    #[test]
    fn recherche_bornee() {
        assert!(valider_recherche("a").is_err());
        assert!(valider_recherche(&"a".repeat(61)).is_err());
        assert_eq!(valider_recherche(" Mar ").unwrap(), "Mar");
    }
}
