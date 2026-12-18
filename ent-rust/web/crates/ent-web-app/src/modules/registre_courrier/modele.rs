//! Logique d'écran pure du registre du courrier (sans Leptos ni réseau), testée en natif. Le serveur décide de tout
//! (droits, visibilité des courriers C3, ordre des suites) ; ces fonctions préparent libellés, saisies et filtres.

use chrono::NaiveDate;
use ent_types::documents_courrier::{
    CourrierDto, FiltreCourrier, ModeEnvoi, SaisieArrivee, SaisieDepart,
};
use ent_web_ui::TonEtat;

/// Erreur de champ : identifiant du champ et message.
pub type ErreurChamp = (&'static str, String);

pub const SENSIBILITES: [(&str, &str); 3] = [
    ("C1", "Courant"),
    ("C2", "Sensible"),
    ("C3", "Très sensible (direction seulement)"),
];

pub const MODES: [(&str, &str); 4] = [
    ("lettre", "Lettre simple"),
    ("recommande_ar", "Recommandé avec accusé de réception"),
    ("remise", "Remise en main propre"),
    ("electronique", "Envoi électronique"),
];

pub fn libelle_sens(s: &str) -> &'static str {
    match s {
        "arrivee" => "Arrivée",
        "depart" => "Départ",
        _ => "Courrier",
    }
}

pub fn libelle_suite(s: &str) -> &'static str {
    match s {
        "a_traiter" => "À traiter",
        "traite" => "Traité",
        "classe" => "Classé",
        _ => "Inconnu",
    }
}

pub fn ton_suite(s: &str) -> TonEtat {
    match s {
        "a_traiter" => TonEtat::Avertissement,
        "traite" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_mode(m: &str) -> &'static str {
    MODES
        .iter()
        .find(|(c, _)| *c == m)
        .map(|(_, l)| *l)
        .unwrap_or("Envoi")
}

pub fn libelle_sensibilite(s: &str) -> &'static str {
    SENSIBILITES
        .iter()
        .find(|(c, _)| *c == s)
        .map(|(_, l)| *l)
        .unwrap_or("Inconnue")
}

/// Le courrier peut-il encore être traité ? (arrivée « à traiter » seulement).
pub fn peut_traiter(c: &CourrierDto) -> bool {
    c.sens == "arrivee" && c.suite == "a_traiter"
}

/// Le courrier peut-il être classé ? (arrivée non encore classée).
pub fn peut_classer(c: &CourrierDto) -> bool {
    c.sens == "arrivee" && c.suite != "classe"
}

/// Une affectation se change tant que l'arrivée est « à traiter ».
pub fn peut_affecter(c: &CourrierDto) -> bool {
    peut_traiter(c)
}

/// Qui a le courrier : service, personne ou personne et service.
pub fn libelle_affectation(c: &CourrierDto, moi: Option<uuid::Uuid>) -> String {
    let personne = c.affecte_a_user_id.map(|u| {
        if Some(u) == moi {
            "vous".to_string()
        } else {
            "une personne désignée".to_string()
        }
    });
    match (personne, c.service.as_deref()) {
        (Some(p), Some(s)) => format!("{s} ({p})"),
        (Some(p), None) => p,
        (None, Some(s)) => s.to_string(),
        (None, None) => "Non affecté".to_string(),
    }
}

/// Phrase de synthèse d'une ligne : « A-2026-0001 · Rectorat · Convocation ».
pub fn titre_ligne(c: &CourrierDto) -> String {
    format!("{} · {} · {}", c.numero, c.correspondant, c.objet)
}

/// Complément d'un départ : mode d'envoi, numéro de recommandé, avis de réception.
pub fn detail_depart(c: &CourrierDto) -> Option<String> {
    let mode = c.envoi_mode.as_deref()?;
    let mut t = libelle_mode(mode).to_string();
    if let Some(n) = &c.recommande_numero {
        t.push_str(&format!(" n° {n}"));
        t.push_str(match c.ar_recu_le {
            Some(_) => " — avis de réception reçu",
            None => " — avis de réception attendu",
        });
    }
    Some(t)
}

/// Les arrivées à traiter d'abord (les plus anciennes en tête), puis le reste du plus récent au plus ancien.
pub fn trier(mut v: Vec<CourrierDto>) -> Vec<CourrierDto> {
    v.sort_by(|a, b| {
        let (ta, tb) = (peut_traiter(a), peut_traiter(b));
        tb.cmp(&ta).then_with(|| {
            if ta && tb {
                a.date_courrier
                    .cmp(&b.date_courrier)
                    .then_with(|| a.numero.cmp(&b.numero))
            } else {
                b.date_courrier
                    .cmp(&a.date_courrier)
                    .then_with(|| b.numero.cmp(&a.numero))
            }
        })
    });
    v
}

/// Filtre de recherche à partir des champs de l'écran (valeurs vides ignorées).
pub fn filtre(sens: &str, suite: &str, texte: &str) -> FiltreCourrier {
    let option = |v: &str| {
        let v = v.trim();
        (!v.is_empty()).then(|| v.to_string())
    };
    FiltreCourrier {
        sens: option(sens),
        suite: option(suite),
        du: None,
        au: None,
        texte: option(texte),
    }
}

/// Champs saisis dans le formulaire d'un courrier arrivé.
pub struct SaisieFormArrivee {
    pub date: String,
    pub correspondant: String,
    pub objet: String,
    pub sensibilite: String,
    pub service: String,
    pub a_moi: bool,
}

fn date_facultative(v: &str) -> Result<Option<NaiveDate>, String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date invalide.".to_string())
}

fn texte_requis(
    id: &'static str,
    v: &str,
    max: usize,
    libelle: &str,
    e: &mut Vec<ErreurChamp>,
) -> String {
    let t = v.trim();
    if t.is_empty() {
        e.push((id, format!("{libelle} : à renseigner.")));
    } else if t.chars().count() > max {
        e.push((id, format!("{libelle} : {max} caractères au plus.")));
    }
    t.to_string()
}

/// Corps de l'enregistrement d'un courrier arrivé. Un courrier « très sensible » doit être affecté à une personne :
/// le serveur ne l'accepte qu'à la direction ; l'écran propose « à moi » (la direction qui l'enregistre le garde).
pub fn composer_arrivee(
    s: &SaisieFormArrivee,
    moi: Option<uuid::Uuid>,
) -> Result<SaisieArrivee, Vec<ErreurChamp>> {
    let mut e = Vec::new();
    let correspondant = texte_requis(
        "cr-correspondant",
        &s.correspondant,
        200,
        "Correspondant",
        &mut e,
    );
    let objet = texte_requis("cr-objet", &s.objet, 300, "Objet", &mut e);
    if !SENSIBILITES.iter().any(|(c, _)| *c == s.sensibilite) {
        e.push(("cr-sensibilite", "Sensibilité : à choisir.".into()));
    }
    let date = date_facultative(&s.date).unwrap_or_else(|m| {
        e.push(("cr-date", m));
        None
    });
    let service = {
        let t = s.service.trim();
        if t.chars().count() > 80 {
            e.push(("cr-service", "Service : 80 caractères au plus.".into()));
        }
        (!t.is_empty()).then(|| t.to_string())
    };
    let affecte_a = if s.a_moi { moi } else { None };
    if s.sensibilite == "C3" && affecte_a.is_none() {
        e.push((
            "cr-a-moi",
            "Un courrier très sensible se réserve à la direction : cochez « Me l'affecter » (réservé à la direction)."
                .into(),
        ));
    }
    if !e.is_empty() {
        return Err(e);
    }
    Ok(SaisieArrivee {
        date,
        correspondant,
        objet,
        sensibilite: s.sensibilite.clone(),
        document_id: None,
        affecte_a,
        service,
    })
}

/// Champs saisis dans le formulaire d'un courrier parti.
pub struct SaisieFormDepart {
    pub date: String,
    pub correspondant: String,
    pub objet: String,
    pub sensibilite: String,
    pub mode: String,
    pub recommande_numero: String,
}

fn mode_depuis(code: &str) -> Option<ModeEnvoi> {
    match code {
        "lettre" => Some(ModeEnvoi::Lettre),
        "recommande_ar" => Some(ModeEnvoi::RecommandeAr),
        "remise" => Some(ModeEnvoi::Remise),
        "electronique" => Some(ModeEnvoi::Electronique),
        _ => None,
    }
}

/// Corps de l'enregistrement d'un départ : un recommandé exige son numéro, les autres modes n'en portent pas.
pub fn composer_depart(s: &SaisieFormDepart) -> Result<SaisieDepart, Vec<ErreurChamp>> {
    let mut e = Vec::new();
    let correspondant = texte_requis(
        "cr-correspondant",
        &s.correspondant,
        200,
        "Destinataire",
        &mut e,
    );
    let objet = texte_requis("cr-objet", &s.objet, 300, "Objet", &mut e);
    if !SENSIBILITES.iter().any(|(c, _)| *c == s.sensibilite) {
        e.push(("cr-sensibilite", "Sensibilité : à choisir.".into()));
    }
    let date = date_facultative(&s.date).unwrap_or_else(|m| {
        e.push(("cr-date", m));
        None
    });
    let mode = mode_depuis(&s.mode);
    if mode.is_none() {
        e.push(("cr-mode", "Mode d'envoi : à choisir.".into()));
    }
    let numero = s.recommande_numero.trim();
    let recommande_numero = match mode {
        Some(ModeEnvoi::RecommandeAr) => {
            let ok = (4..=40).contains(&numero.chars().count())
                && numero
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-');
            if !ok {
                e.push((
                    "cr-recommande",
                    "Numéro de recommandé : 4 à 40 caractères (lettres, chiffres, espace, tiret)."
                        .into(),
                ));
            }
            Some(numero.to_string())
        }
        _ => None,
    };
    if !e.is_empty() {
        return Err(e);
    }
    Ok(SaisieDepart {
        date,
        correspondant,
        objet,
        sensibilite: s.sensibilite.clone(),
        document_id: None,
        mode: mode.unwrap_or(ModeEnvoi::Lettre),
        recommande_numero,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn courrier(sens: &str, suite: &str, jour: u32, numero: &str) -> CourrierDto {
        CourrierDto {
            id: Uuid::from_u128(1),
            sens: sens.into(),
            numero: numero.into(),
            date_courrier: NaiveDate::from_ymd_opt(2026, 12, jour).unwrap(),
            correspondant: "Rectorat".into(),
            objet: "Convocation".into(),
            sensibilite: "C1".into(),
            document_id: None,
            affecte_a_user_id: None,
            service: None,
            suite: suite.into(),
            traite_le: None,
            envoi_mode: None,
            recommande_numero: None,
            ar_document_id: None,
            ar_recu_le: None,
        }
    }

    fn form_arrivee() -> SaisieFormArrivee {
        SaisieFormArrivee {
            date: String::new(),
            correspondant: " Rectorat ".into(),
            objet: "Convocation".into(),
            sensibilite: "C1".into(),
            service: String::new(),
            a_moi: false,
        }
    }

    #[test]
    fn les_actions_suivent_l_etat() {
        let a = courrier("arrivee", "a_traiter", 1, "A-2026-0001");
        assert!(peut_traiter(&a) && peut_classer(&a) && peut_affecter(&a));
        let t = courrier("arrivee", "traite", 1, "A-2026-0002");
        assert!(!peut_traiter(&t) && peut_classer(&t) && !peut_affecter(&t));
        let k = courrier("arrivee", "classe", 1, "A-2026-0003");
        assert!(!peut_classer(&k));
        let d = courrier("depart", "classe", 1, "D-2026-0001");
        assert!(!peut_traiter(&d) && !peut_classer(&d) && !peut_affecter(&d));
    }

    #[test]
    fn tri_a_traiter_d_abord_les_plus_anciens() {
        let v = trier(vec![
            courrier("depart", "classe", 9, "D-2026-0001"),
            courrier("arrivee", "a_traiter", 5, "A-2026-0005"),
            courrier("arrivee", "a_traiter", 2, "A-2026-0002"),
            courrier("arrivee", "classe", 8, "A-2026-0008"),
        ]);
        let n: Vec<_> = v.iter().map(|c| c.numero.as_str()).collect();
        assert_eq!(
            n,
            ["A-2026-0002", "A-2026-0005", "D-2026-0001", "A-2026-0008"]
        );
    }

    #[test]
    fn affectation_lisible() {
        let moi = Uuid::from_u128(2);
        let mut c = courrier("arrivee", "a_traiter", 1, "A-2026-0001");
        assert_eq!(libelle_affectation(&c, Some(moi)), "Non affecté");
        c.service = Some("Vie scolaire".into());
        assert_eq!(libelle_affectation(&c, Some(moi)), "Vie scolaire");
        c.affecte_a_user_id = Some(moi);
        assert_eq!(libelle_affectation(&c, Some(moi)), "Vie scolaire (vous)");
        assert_eq!(
            libelle_affectation(&c, None),
            "Vie scolaire (une personne désignée)"
        );
    }

    #[test]
    fn detail_du_recommande() {
        let mut d = courrier("depart", "classe", 1, "D-2026-0001");
        assert_eq!(detail_depart(&d), None);
        d.envoi_mode = Some("recommande_ar".into());
        d.recommande_numero = Some("1A 234".into());
        assert_eq!(
            detail_depart(&d).unwrap(),
            "Recommandé avec accusé de réception n° 1A 234 — avis de réception attendu"
        );
        d.ar_recu_le = NaiveDate::from_ymd_opt(2026, 12, 3);
        assert!(detail_depart(&d)
            .unwrap()
            .ends_with("avis de réception reçu"));
    }

    #[test]
    fn filtre_ignore_les_champs_vides() {
        let f = filtre("", " a_traiter ", "  ");
        assert_eq!(f.sens, None);
        assert_eq!(f.suite.as_deref(), Some("a_traiter"));
        assert_eq!(f.texte, None);
    }

    #[test]
    fn arrivee_valide_est_nettoyee() {
        let s = composer_arrivee(&form_arrivee(), None).unwrap();
        assert_eq!(s.correspondant, "Rectorat");
        assert_eq!(s.affecte_a, None);
        assert_eq!(s.date, None);
    }

    #[test]
    fn arrivee_refuse_les_champs_vides_et_les_dates_invalides() {
        let mut f = form_arrivee();
        f.correspondant = "  ".into();
        f.objet = "x".repeat(301);
        f.date = "demain".into();
        f.sensibilite = String::new();
        let e = composer_arrivee(&f, None).unwrap_err();
        let champs: Vec<_> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(
            champs,
            ["cr-correspondant", "cr-objet", "cr-sensibilite", "cr-date"]
        );
    }

    #[test]
    fn courrier_tres_sensible_exige_une_affectation_a_soi() {
        let mut f = form_arrivee();
        f.sensibilite = "C3".into();
        let e = composer_arrivee(&f, Some(Uuid::from_u128(3))).unwrap_err();
        assert_eq!(e[0].0, "cr-a-moi");
        f.a_moi = true;
        let moi = Uuid::from_u128(4);
        assert_eq!(
            composer_arrivee(&f, Some(moi)).unwrap().affecte_a,
            Some(moi)
        );
    }

    #[test]
    fn depart_recommande_exige_son_numero() {
        let mut f = SaisieFormDepart {
            date: String::new(),
            correspondant: "Famille Dupont".into(),
            objet: "Mise en demeure".into(),
            sensibilite: "C2".into(),
            mode: "recommande_ar".into(),
            recommande_numero: "ab".into(),
        };
        assert_eq!(composer_depart(&f).unwrap_err()[0].0, "cr-recommande");
        f.recommande_numero = " 1A 234 567 8901 ".into();
        let s = composer_depart(&f).unwrap();
        assert_eq!(s.recommande_numero.as_deref(), Some("1A 234 567 8901"));
        // Hors recommandé, aucun numéro n'est envoyé.
        f.mode = "lettre".into();
        assert_eq!(composer_depart(&f).unwrap().recommande_numero, None);
        f.mode = "inconnu".into();
        assert_eq!(composer_depart(&f).unwrap_err()[0].0, "cr-mode");
    }
}
