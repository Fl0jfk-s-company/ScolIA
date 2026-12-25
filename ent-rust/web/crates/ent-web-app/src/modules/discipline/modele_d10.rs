//! Logique d'écran pure de la vigilance et du pilotage de la discipline (socle 13, lot D10), sans Leptos ni réseau,
//! testée en natif.
//!
//! Aucune règle métier ici : les seuils, les raisons d'une alerte, la fenêtre de comptage, le secret statistique
//! (case de 1 à 4 masquée) et les droits sont calculés et décidés par le serveur. L'écran dit les états en mots simples,
//! prépare les corps, borne ce que le serveur refuserait de toute façon et n'affiche jamais un chiffre masqué.

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::discipline_d10::{
    ReglerVigilanceBody, TracerSignalementBody, CLOTURES, DESTINATAIRES, FENETRE_MAX, FENETRE_MIN,
    INDICATEURS, OBJETS_SIGNALEMENT, REFERENCE_MAX, SENSIBILITES, SEUIL_MAX, SEUIL_MIN,
    SUIVI_DEFAUT_JOURS, SUIVI_MAX_JOURS,
};
use uuid::Uuid;

fn libelle_de(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn libelle_indicateur(code: &str) -> String {
    libelle_de(&INDICATEURS, code)
}

pub fn libelle_sensibilite(code: &str) -> String {
    libelle_de(&SENSIBILITES, code)
}

pub fn libelle_cloture(code: &str) -> String {
    libelle_de(&CLOTURES, code)
}

pub fn libelle_destinataire(code: &str) -> String {
    libelle_de(&DESTINATAIRES, code)
}

pub fn libelle_objet_signalement(code: &str) -> String {
    libelle_de(&OBJETS_SIGNALEMENT, code)
}

/// Options `(valeur, libellé)` d'une liste fermée pour une `Selection`.
pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle_etat_alerte(code: &str) -> String {
    match code {
        "ouverte" => "Ouverte",
        "prise_en_charge" => "Prise en charge",
        "close" => "Close",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Ton d'un état d'alerte : `avertissement` (à prendre), `info` (en cours), `ok` (close).
pub fn ton_etat_alerte(code: &str) -> &'static str {
    match code {
        "ouverte" => "avertissement",
        "prise_en_charge" => "info",
        "close" => "ok",
        _ => "neutre",
    }
}

/// Un geste n'est proposé que si l'état le permet (le serveur refuse de toute façon les autres).
pub fn peut_prendre_en_charge(etat: &str) -> bool {
    etat == "ouverte"
}

pub fn peut_clore(etat: &str) -> bool {
    etat != "close"
}

/// Nature d'un fait compté par une alerte, en mots simples.
pub fn libelle_fait(objet_type: &str) -> String {
    match objet_type {
        "punition" => "Punition",
        "exclusion_cours" => "Exclusion de cours",
        "observation" => "Observation négative",
        "retenue_affectation" => "Retenue manquée",
        "implique" => "Incident (auteur présumé)",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Une alerte n'est jamais une sanction : phrase d'avertissement affichée avec chaque alerte (R-DS14).
pub const AVERTISSEMENT_ALERTE: &str =
    "Une alerte n'est pas une sanction : elle invite un adulte à regarder la situation. Elle n'est visible ni de la \
     famille ni de l'élève.";

/// Texte d'une case sous secret statistique : une case masquée ne montre aucun chiffre (§21.4).
pub fn texte_case(n: Option<i64>) -> String {
    n.map_or_else(|| "masqué".to_string(), |v| v.to_string())
}

pub const EXPLICATION_SECRET: &str =
    "Les cases de 1 à 4 sont masquées pour qu'aucun élève ne puisse être reconnu. Un zéro, ou cinq et plus, s'affichent.";

/// Lit un entier saisi : espaces ignorés, rien d'autre que des chiffres.
fn entier(texte: &str) -> Option<i64> {
    let t = texte.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) || t.len() > 6 {
        return None;
    }
    t.parse().ok()
}

/// Corps de réglage d'une règle, après contrôle des bornes du serveur.
pub fn corps_regle(
    indicateur: &str,
    seuil: &str,
    fenetre: &str,
    actif: bool,
) -> Result<ReglerVigilanceBody, &'static str> {
    if !INDICATEURS.iter().any(|(c, _)| *c == indicateur) {
        return Err("Indicateur inconnu.");
    }
    let s = entier(seuil).ok_or("Le seuil est un nombre entier.")?;
    let f = entier(fenetre).ok_or("La fenêtre est un nombre de jours entier.")?;
    let (s, f) = (
        i16::try_from(s).map_err(|_| "Seuil hors bornes.")?,
        i16::try_from(f).map_err(|_| "Fenêtre hors bornes.")?,
    );
    if !(SEUIL_MIN..=SEUIL_MAX).contains(&s) {
        return Err("Le seuil va de 2 à 20 faits.");
    }
    if !(FENETRE_MIN..=FENETRE_MAX).contains(&f) {
        return Err("La fenêtre va de 7 à 120 jours.");
    }
    Ok(ReglerVigilanceBody {
        indicateur: indicateur.to_string(),
        seuil: s,
        fenetre_jours: f,
        actif,
    })
}

/// Durée d'un suivi : vide = défaut du serveur (30 jours), sinon de 1 à 90.
pub fn jours_suivi(texte: &str) -> Result<Option<i64>, &'static str> {
    if texte.trim().is_empty() {
        return Ok(None);
    }
    let j = entier(texte).ok_or("La durée est un nombre de jours entier.")?;
    if !(1..=SUIVI_MAX_JOURS).contains(&j) {
        return Err("Un suivi dure de 1 à 90 jours.");
    }
    Ok(Some(j))
}

/// Sections de la page « Vigilance » offertes selon le moteur de droits (`a` répond à « a-t-il cette action ? »).
/// Une section réservée n'est pas proposée sans le droit ; le serveur reste juge de chaque lecture.
pub fn sections_vigilance(a: impl Fn(&str) -> bool) -> Vec<(&'static str, &'static str)> {
    let mut v = Vec::new();
    if a("discipline.incidents.traiter") {
        v.push(("tableau", "Tableau de bord"));
    }
    if a("discipline.alertes.lire") {
        v.push(("alertes", "Alertes"));
    }
    if a("discipline.observer") {
        v.push(("suivis", "Élèves suivis"));
    }
    if a("discipline.parametrer") {
        v.push(("regles", "Règles"));
    }
    v
}

pub fn aide_suivi() -> String {
    format!("Vide : {SUIVI_DEFAUT_JOURS} jours. Au plus {SUIVI_MAX_JOURS} jours.")
}

/// Jours restants d'un suivi, sans jamais afficher un nombre négatif.
pub fn jours_restants(fin: NaiveDate, aujourdhui: NaiveDate) -> i64 {
    (fin - aujourdhui).num_days().max(0)
}

/// Phrase de ce qui est arrivé depuis le début du suivi : comptes et date du dernier fait, jamais un texte.
pub fn phrase_suivi(punitions: i64, incidents: i64, dernier: Option<NaiveDate>) -> String {
    if punitions == 0 && incidents == 0 {
        return "Rien à signaler depuis le début du suivi.".to_string();
    }
    let pluriel = |n: i64, un: &str, plusieurs: &str| {
        if n > 1 {
            format!("{n} {plusieurs}")
        } else {
            format!("{n} {un}")
        }
    };
    let mut morceaux = Vec::new();
    if punitions > 0 {
        morceaux.push(pluriel(punitions, "punition", "punitions"));
    }
    if incidents > 0 {
        morceaux.push(pluriel(incidents, "incident", "incidents"));
    }
    let base = format!("Depuis le début du suivi : {}", morceaux.join(" et "));
    match dernier {
        Some(d) => format!("{base} (dernier fait le {}).", d.format("%d/%m/%Y")),
        None => format!("{base}."),
    }
}

/// Corps de trace d'un signalement externe (ScolIA n'envoie rien). La date n'est jamais future ; la référence est une
/// ligne sans texte, bornée.
pub fn corps_signalement(
    destinataire: &str,
    objet: &str,
    objet_id: Option<Uuid>,
    signale_le: &str,
    reference: &str,
    aujourdhui: NaiveDate,
) -> Result<TracerSignalementBody, &'static str> {
    if !DESTINATAIRES.iter().any(|(c, _)| *c == destinataire) {
        return Err("Choisissez à qui le signalement a été fait.");
    }
    if !OBJETS_SIGNALEMENT.iter().any(|(c, _)| *c == objet) {
        return Err("Choisissez l'objet du signalement.");
    }
    if objet != "aucun" && objet_id.is_none() {
        return Err(
            "Choisissez l'incident ou la situation concerné, ou « Sans objet dans ScolIA ».",
        );
    }
    let date = NaiveDate::parse_from_str(signale_le.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date du signalement.")?;
    if date > aujourdhui {
        return Err("La date du signalement ne peut pas être dans le futur.");
    }
    if (aujourdhui - date).num_days() > 365 {
        return Err("Un signalement se trace au plus un an après les faits.");
    }
    let reference = reference.trim();
    if reference.chars().count() > REFERENCE_MAX {
        return Err("La référence est trop longue (80 caractères).");
    }
    if reference.contains('\n') || reference.contains('\r') {
        return Err("La référence tient sur une seule ligne.");
    }
    Ok(TracerSignalementBody {
        destinataire: destinataire.to_string(),
        objet: objet.to_string(),
        objet_id: if objet == "aucun" { None } else { objet_id },
        signale_le: date,
        reference: (!reference.is_empty()).then(|| reference.to_string()),
    })
}

pub fn libelle_sursis(code: &str) -> String {
    match code {
        "aucun" => "Sans sursis",
        "total" => "Sursis total",
        "partiel" => "Sursis partiel",
        autre => return autre.to_string(),
    }
    .to_string()
}

/// Les cinq dernières années scolaires, de la plus récente à la plus ancienne : `(valeur, libellé)`.
pub fn annees_proposees(jour: NaiveDate) -> Vec<(String, String)> {
    let a = annee_de_rentree(jour);
    (0..5)
        .map(|i| (a - i, a - i))
        .map(|(v, l)| (v.to_string(), libelle_annee(l)))
        .collect()
}

/// Période par défaut des indicateurs : de la rentrée d'une année scolaire à `jour` (jamais dans le futur).
pub fn periode_depuis_la_rentree(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    let debut = NaiveDate::from_ymd_opt(annee_de_rentree(jour), 9, 1).unwrap_or(jour);
    (debut, jour)
}

/// Contrôle local d'une période `AAAA-MM-JJ` avant l'appel (le serveur borne aussi) : début ≤ fin.
pub fn periode_saisie(du: &str, au: &str) -> Result<(String, String), &'static str> {
    let lire = |t: &str| NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok();
    let (d, a) = (
        lire(du).ok_or("Indiquez la date de début.")?,
        lire(au).ok_or("Indiquez la date de fin.")?,
    );
    if d > a {
        return Err("La date de début suit la date de fin.");
    }
    Ok((
        d.format("%Y-%m-%d").to_string(),
        a.format("%Y-%m-%d").to_string(),
    ))
}

/// Une série entièrement masquée (ou vide) ne dit rien : l'écran le précise au lieu d'un tableau de « masqué ».
pub fn serie_toute_masquee(cases: &[Option<i64>]) -> bool {
    !cases.is_empty() && cases.iter().all(Option::is_none)
}

/// Année scolaire proposée par défaut : celle qui a commencé le 1er septembre le plus récent. Hypothèse d'écran ;
/// le serveur reste juge (`annee` absent = année en cours de l'établissement).
pub fn annee_de_rentree(jour: NaiveDate) -> i32 {
    use chrono::Datelike;
    if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    }
}

pub fn libelle_annee(annee: i32) -> String {
    format!("{annee}-{}", annee + 1)
}

/// Noms des élèves lus sur leurs fiches (au plus [`NOMS_MAX`] par écran). Un nom absent (fiche protégée, refusée ou
/// introuvable) s'affiche « Élève » : jamais un identifiant, jamais un nom deviné.
#[derive(Clone, Debug, Default)]
pub struct NomsEleves(HashMap<Uuid, String>);

pub const NOMS_MAX: usize = 40;

impl NomsEleves {
    pub fn poser(&mut self, id: Uuid, nom: String) {
        self.0.insert(id, nom);
    }

    pub fn nom(&self, id: Uuid) -> String {
        self.0
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "Élève".to_string())
    }
}

/// Identifiants distincts, dans l'ordre d'apparition, bornés à [`NOMS_MAX`].
pub fn identifiants_distincts(ids: impl IntoIterator<Item = Uuid>) -> Vec<Uuid> {
    let mut vus = Vec::new();
    for id in ids {
        if !vus.contains(&id) {
            vus.push(id);
        }
        if vus.len() == NOMS_MAX {
            break;
        }
    }
    vus
}

pub fn lien_eleve(id: Uuid) -> String {
    format!("/web/eleves/{id}")
}

/// Synthèse de la vie scolaire d'un élève pour le conseil de classe.
pub fn lien_synthese(id: Uuid) -> String {
    format!("/web/discipline/eleves/{id}/synthese")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn libelles_et_codes_inconnus() {
        assert_eq!(libelle_indicateur("punitions"), "Punitions");
        assert_eq!(libelle_indicateur("inconnu"), "inconnu");
        assert_eq!(libelle_cloture("sans_suite"), "Sans suite");
        assert_eq!(
            libelle_destinataire("procureur"),
            "Procureur de la République"
        );
        assert_eq!(libelle_etat_alerte("prise_en_charge"), "Prise en charge");
        assert_eq!(libelle_fait("retenue_affectation"), "Retenue manquée");
    }

    #[test]
    fn gestes_selon_l_etat() {
        assert!(peut_prendre_en_charge("ouverte"));
        assert!(!peut_prendre_en_charge("prise_en_charge"));
        assert!(peut_clore("ouverte") && peut_clore("prise_en_charge"));
        assert!(!peut_clore("close"));
        assert_eq!(ton_etat_alerte("ouverte"), "avertissement");
    }

    #[test]
    fn une_case_masquee_ne_montre_aucun_chiffre() {
        assert_eq!(texte_case(None), "masqué");
        assert_eq!(texte_case(Some(0)), "0");
        assert_eq!(texte_case(Some(12)), "12");
    }

    #[test]
    fn regle_bornee_comme_le_serveur() {
        let ok = corps_regle("punitions", " 3 ", "15", true).unwrap();
        assert_eq!((ok.seuil, ok.fenetre_jours, ok.actif), (3, 15, true));
        assert!(corps_regle("punitions", "1", "15", true).is_err());
        assert!(corps_regle("punitions", "21", "15", true).is_err());
        assert!(corps_regle("punitions", "3", "6", true).is_err());
        assert!(corps_regle("punitions", "3", "121", true).is_err());
        assert!(corps_regle("punitions", "-3", "15", true).is_err());
        assert!(corps_regle("punitions", "trois", "15", true).is_err());
        assert!(corps_regle("moyenne", "3", "15", true).is_err());
        assert!(corps_regle("punitions", "99999999999", "15", true).is_err());
    }

    #[test]
    fn duree_de_suivi() {
        assert_eq!(jours_suivi(""), Ok(None));
        assert_eq!(jours_suivi(" 45 "), Ok(Some(45)));
        assert_eq!(jours_suivi("90"), Ok(Some(90)));
        assert!(jours_suivi("91").is_err());
        assert!(jours_suivi("0").is_err());
        assert!(jours_suivi("-1").is_err());
        assert!(jours_suivi("deux").is_err());
    }

    #[test]
    fn sections_selon_les_droits() {
        assert!(sections_vigilance(|_| false).is_empty());
        let tout = sections_vigilance(|_| true);
        assert_eq!(
            tout.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
            ["tableau", "alertes", "suivis", "regles"]
        );
        let cpe =
            sections_vigilance(|a| a == "discipline.alertes.lire" || a == "discipline.observer");
        assert_eq!(
            cpe.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
            ["alertes", "suivis"]
        );
    }

    #[test]
    fn jours_restants_jamais_negatifs() {
        assert_eq!(jours_restants(jour(2026, 12, 10), jour(2026, 12, 6)), 4);
        assert_eq!(jours_restants(jour(2026, 12, 1), jour(2026, 12, 6)), 0);
    }

    #[test]
    fn phrase_de_suivi_sans_texte_des_faits() {
        assert_eq!(
            phrase_suivi(0, 0, None),
            "Rien à signaler depuis le début du suivi."
        );
        assert_eq!(
            phrase_suivi(2, 1, Some(jour(2026, 12, 3))),
            "Depuis le début du suivi : 2 punitions et 1 incident (dernier fait le 03/12/2026)."
        );
        assert_eq!(
            phrase_suivi(1, 0, None),
            "Depuis le début du suivi : 1 punition."
        );
    }

    #[test]
    fn signalement_externe_borne() {
        let auj = jour(2026, 12, 6);
        let id = Some(Uuid::nil());
        let ok =
            corps_signalement("procureur", "incident", id, "2026-12-01", " PV 12 ", auj).unwrap();
        assert_eq!(ok.reference.as_deref(), Some("PV 12"));
        assert_eq!(ok.objet_id, id);
        // « aucun » n'emporte pas d'identifiant, même si l'écran en gardait un.
        let aucun = corps_signalement("police", "aucun", id, "2026-12-06", "", auj).unwrap();
        assert_eq!((aucun.objet_id, aucun.reference), (None, None));
        assert!(corps_signalement("procureur", "incident", None, "2026-12-01", "", auj).is_err());
        assert!(corps_signalement("procureur", "aucun", None, "2026-12-07", "", auj).is_err());
        assert!(corps_signalement("procureur", "aucun", None, "2025-12-05", "", auj).is_err());
        assert!(corps_signalement("procureur", "aucun", None, "2025-12-06", "", auj).is_ok());
        assert!(corps_signalement("procureur", "aucun", None, "2026-12-01", "a\nb", auj).is_err());
        assert!(corps_signalement(
            "procureur",
            "aucun",
            None,
            "2026-12-01",
            &"x".repeat(81),
            auj
        )
        .is_err());
        assert!(corps_signalement("inconnu", "aucun", None, "2026-12-01", "", auj).is_err());
        assert!(corps_signalement("procureur", "aucun", None, "hier", "", auj).is_err());
    }

    #[test]
    fn noms_distincts_bornes_et_repli() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        assert_eq!(identifiants_distincts([a, b, a, b, a]), vec![a, b]);
        assert_eq!(
            identifiants_distincts((0..100u128).map(Uuid::from_u128)).len(),
            NOMS_MAX
        );
        let mut n = NomsEleves::default();
        n.poser(a, "Léa Martin".into());
        assert_eq!(n.nom(a), "Léa Martin");
        assert_eq!(n.nom(b), "Élève");
    }

    #[test]
    fn periodes_et_annees() {
        let j = jour(2026, 12, 6);
        assert_eq!(periode_depuis_la_rentree(j), (jour(2026, 9, 1), j));
        assert_eq!(
            periode_depuis_la_rentree(jour(2027, 3, 2)).0,
            jour(2026, 9, 1)
        );
        let a = annees_proposees(j);
        assert_eq!(a.len(), 5);
        assert_eq!(a[0], ("2026".to_string(), "2026-2027".to_string()));
        assert_eq!(a[4].0, "2022");
        assert_eq!(
            periode_saisie("2026-09-01", " 2026-12-06 "),
            Ok(("2026-09-01".to_string(), "2026-12-06".to_string()))
        );
        assert!(periode_saisie("2026-12-06", "2026-09-01").is_err());
        assert!(periode_saisie("", "2026-09-01").is_err());
        assert!(periode_saisie("2026-09-01", "demain").is_err());
    }

    #[test]
    fn serie_masquee() {
        assert!(!serie_toute_masquee(&[]));
        assert!(serie_toute_masquee(&[None, None]));
        assert!(!serie_toute_masquee(&[None, Some(0)]));
        assert_eq!(libelle_sursis("partiel"), "Sursis partiel");
    }

    #[test]
    fn annee_scolaire() {
        assert_eq!(annee_de_rentree(jour(2026, 9, 1)), 2026);
        assert_eq!(annee_de_rentree(jour(2027, 6, 30)), 2026);
        assert_eq!(libelle_annee(2026), "2026-2027");
    }
}
