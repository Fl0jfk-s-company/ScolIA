//! Logique d'écran pure des inaptitudes à l'EPS (socle 34, S4, écrans SW4) : libellés, contrôles de saisie avant
//! envoi, regroupement. **Le serveur décide** (cercle de soins, non-rétroactivité, avis au-delà de trois mois,
//! chevauchement, qui lit quoi) ; les contrôles d'ici ne servent qu'à éviter un aller-retour inutile et reprennent
//! les messages de la règle (D312-4, R312-2, R312-3). Jamais de diagnostic ni de texte libre : incapacités d'une
//! liste fermée, copiée du serveur (`INCAPACITES` d'`ent-db`) et gardée alignée par un test de contrat côté CI.

use chrono::{Datelike, Duration, NaiveDate};
use ent_web_api::{InaptitudeEps, SaisieInaptitude};
use ent_web_ui::TonEtat;
use uuid::Uuid;

/// Natures d'une inaptitude : (code, libellé).
pub const NATURES: [(&str, &str); 2] = [
    ("totale", "Totale : aucune pratique"),
    ("partielle", "Partielle : certaines activités seulement"),
];

/// Incapacités fonctionnelles (liste fermée du serveur) : (code, libellé).
pub const INCAPACITES: [(&str, &str); 12] = [
    ("course", "Course"),
    ("saut", "Saut"),
    ("lancer", "Lancer"),
    ("port_de_charge", "Port de charge"),
    ("effort_prolonge", "Effort prolongé"),
    ("effort_intense", "Effort intense"),
    ("contact", "Contact"),
    ("natation", "Natation"),
    ("sport_collectif", "Sport collectif"),
    ("gymnastique", "Gymnastique"),
    ("station_debout_prolongee", "Station debout prolongée"),
    (
        "exposition_chaleur_froid",
        "Exposition à la chaleur ou au froid",
    ),
];

/// Un certificat remis il y a plus de sept jours n'est plus « remis à la date » (règle du serveur).
pub const REMISE_TOLERANCE_JOURS: i64 = 7;

/// Au-delà de trois mois, l'avis du médecin scolaire est demandé (R312-3) : seuil dit à l'écran, décidé par le serveur.
pub const AVIS_MOIS: u32 = 3;

fn libelle_dans(liste: &[(&str, &str)], code: &str, defaut: &'static str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| defaut.to_string())
}

pub fn libelle_nature(code: &str) -> String {
    match code {
        "totale" => "Totale".to_string(),
        "partielle" => "Partielle".to_string(),
        _ => "Nature inconnue".to_string(),
    }
}

pub fn libelle_incapacite(code: &str) -> String {
    libelle_dans(&INCAPACITES, code, "Incapacité inconnue")
}

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "a_venir" => "À venir",
        "en_cours" => "En cours",
        "terminee" => "Terminée",
        "levee" => "Levée",
        _ => "État inconnu",
    }
}

pub fn ton_etat(code: &str) -> TonEtat {
    match code {
        "en_cours" => TonEtat::Avertissement,
        "a_venir" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn options_natures() -> Vec<(String, String)> {
    NATURES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// « Prénom Nom » ; un lecteur qui ne reçoit pas le nom voit « Élève ».
pub fn nom_eleve(i: &InaptitudeEps) -> String {
    let nom = format!(
        "{} {}",
        i.prenom.as_deref().unwrap_or(""),
        i.nom.as_deref().unwrap_or("")
    );
    let nom = nom.trim();
    if nom.is_empty() {
        "Élève".to_string()
    } else {
        nom.to_string()
    }
}

/// « 12/09/2026 » : le jour est celui de l'établissement, donné par le serveur ; aucune conversion de fuseau.
pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn periode(i: &InaptitudeEps) -> String {
    format!("du {} au {}", date_courte(i.du), date_courte(i.au))
}

/// Incapacités en toutes lettres ; vide pour une inaptitude totale ; « non communiquées » pour la direction.
pub fn incapacites_texte(i: &InaptitudeEps) -> Option<String> {
    match (&i.incapacites, i.nature.as_str()) {
        (None, _) => Some("Incapacités non communiquées (vue d'organisation).".to_string()),
        (Some(l), "partielle") if !l.is_empty() => Some(
            l.iter()
                .map(|c| libelle_incapacite(c))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        _ => None,
    }
}

/// Phrase lue par un lecteur d'écran : tout y est dit en mots.
pub fn phrase(i: &InaptitudeEps) -> String {
    format!(
        "{}, inaptitude {} en EPS, {}, {}",
        nom_eleve(i),
        libelle_nature(&i.nature).to_lowercase(),
        periode(i),
        libelle_etat(&i.etat).to_lowercase()
    )
}

/// Le cercle de soins peut lever (le serveur revérifie) : seulement ce qui court ou va courir.
pub fn peut_lever(i: &InaptitudeEps) -> bool {
    i.lecture == "cercle" && matches!(i.etat.as_str(), "a_venir" | "en_cours")
}

/// Avis du médecin demandé et pas encore donné (champs réservés au cercle).
pub fn avis_en_attente(i: &InaptitudeEps) -> bool {
    i.avis_demande == Some(true) && i.avis_donne != Some(true)
}

pub fn a_regulariser(i: &InaptitudeEps) -> bool {
    i.a_regulariser == Some(true)
}

/// Sections de la liste de l'année : en cours, à venir, puis terminées ou levées.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sections {
    pub en_cours: Vec<InaptitudeEps>,
    pub a_venir: Vec<InaptitudeEps>,
    pub passees: Vec<InaptitudeEps>,
}

pub fn regrouper(liste: Vec<InaptitudeEps>) -> Sections {
    let mut s = Sections::default();
    for i in liste {
        match i.etat.as_str() {
            "en_cours" => s.en_cours.push(i),
            "a_venir" => s.a_venir.push(i),
            _ => s.passees.push(i),
        }
    }
    s
}

/// Fin de l'année scolaire (31 août) qui contient `jour` (R312-2) : hypothèse d'écran ; le serveur utilise l'année
/// de l'établissement et refuse au besoin.
pub fn fin_annee_scolaire(jour: NaiveDate) -> NaiveDate {
    let annee = if jour.month() >= 9 {
        jour.year() + 1
    } else {
        jour.year()
    };
    NaiveDate::from_ymd_opt(annee, 8, 31).unwrap_or(jour)
}

pub fn lire_date(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Ce que le formulaire contient (texte brut des champs).
#[derive(Clone, Debug, Default)]
pub struct Brouillon {
    pub eleve: Option<Uuid>,
    pub nature: String,
    /// Codes cochés.
    pub coches: Vec<String>,
    pub du: String,
    pub au: String,
    /// Vide = aujourd'hui.
    pub remise: String,
    pub remplace_id: Option<Uuid>,
}

/// Contrôles avant envoi (messages d'aide ; le serveur reste juge).
pub fn valider_saisie(b: &Brouillon, jour: NaiveDate) -> Result<SaisieInaptitude, String> {
    let eleve = b.eleve.ok_or("Choisissez l'élève.")?;
    let nature = b.nature.as_str();
    if !NATURES.iter().any(|(c, _)| *c == nature) {
        return Err("Choisissez la nature : totale ou partielle.".into());
    }
    let incapacites: Vec<String> = INCAPACITES
        .iter()
        .filter(|(c, _)| b.coches.iter().any(|x| x == c))
        .map(|(c, _)| c.to_string())
        .collect();
    if nature == "partielle" && incapacites.is_empty() {
        return Err("Une inaptitude partielle nomme au moins une incapacité.".into());
    }
    if nature == "totale" && !incapacites.is_empty() {
        return Err("Une inaptitude totale ne nomme aucune incapacité : décochez-les ou choisissez « Partielle ».".into());
    }
    let du = lire_date(&b.du).ok_or("Indiquez le premier jour (date du certificat).")?;
    let au = lire_date(&b.au).ok_or("Indiquez le dernier jour.")?;
    if au < du {
        return Err("Le dernier jour ne précède pas le premier.".into());
    }
    if au > fin_annee_scolaire(du) {
        return Err(format!(
            "Une inaptitude ne dépasse pas la fin de l'année scolaire ({}).",
            date_courte(fin_annee_scolaire(du))
        ));
    }
    let remise = if b.remise.trim().is_empty() {
        None
    } else {
        let r = lire_date(&b.remise).ok_or("Date de remise illisible.")?;
        if r > jour {
            return Err("La remise du certificat n'est pas dans le futur.".into());
        }
        if r < jour - Duration::days(REMISE_TOLERANCE_JOURS) {
            return Err(format!(
                "La remise date de plus de {REMISE_TOLERANCE_JOURS} jours : l'inaptitude s'applique à partir de la remise, \
                 elle n'est pas rétroactive. Laissez vide pour aujourd'hui."
            ));
        }
        Some(r)
    };
    Ok(SaisieInaptitude {
        eleve_id: eleve,
        nature: nature.to_string(),
        incapacites,
        du,
        au,
        remise_le: remise,
        remplace_id: b.remplace_id,
    })
}

/// Durée de plus de trois mois ? (information avant l'envoi : l'avis du médecin sera demandé.)
pub fn depasse_trois_mois(du: NaiveDate, au: NaiveDate) -> bool {
    du.checked_add_months(chrono::Months::new(AVIS_MOIS))
        .is_some_and(|limite| au > limite)
}

/// Message de confirmation après enregistrement : dit la période écartée et l'avis demandé.
pub fn message_enregistrement(periode_passee_ecartee: bool, avis_demande: bool) -> String {
    let mut m = String::from("Inaptitude enregistrée.");
    if periode_passee_ecartee {
        m.push_str(
            " La période antérieure à la remise du certificat est écartée (non rétroactive).",
        );
    }
    if avis_demande {
        m.push_str(" Plus de trois mois : l'avis du médecin scolaire est demandé.");
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 10).unwrap()
    }

    fn insc(nature: &str, etat: &str) -> InaptitudeEps {
        InaptitudeEps {
            id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            nom: Some("Martin".into()),
            prenom: Some("Léa".into()),
            classe: Some("4A".into()),
            matiere: "eps".into(),
            nature: nature.into(),
            incapacites: Some(vec!["course".into(), "saut".into()]),
            du: jour(),
            au: NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            etat: etat.into(),
            lecture: "cercle".into(),
            remise_le: Some(jour()),
            origine: Some("certificat".into()),
            a_regulariser: Some(false),
            avis_demande: Some(false),
            avis_donne: Some(false),
        }
    }

    fn eleve() -> Option<Uuid> {
        Some(Uuid::from_u128(1))
    }

    fn v(
        eleve: Option<Uuid>,
        nature: &str,
        coches: &[&str],
        du: &str,
        au: &str,
        remise: &str,
        remplace_id: Option<Uuid>,
    ) -> Result<SaisieInaptitude, String> {
        valider_saisie(
            &Brouillon {
                eleve,
                nature: nature.into(),
                coches: coches.iter().map(|c| c.to_string()).collect(),
                du: du.into(),
                au: au.into(),
                remise: remise.into(),
                remplace_id,
            },
            jour(),
        )
    }

    #[test]
    fn liste_d_incapacites_sans_nom_de_maladie() {
        for (c, l) in INCAPACITES {
            assert!(!c.is_empty() && !l.is_empty());
            for interdit in ["asthme", "diabète", "épilepsie", "cardiaque"] {
                assert!(!l.to_lowercase().contains(interdit), "{l}");
            }
        }
        assert_eq!(INCAPACITES.len(), 12);
    }

    #[test]
    fn fin_d_annee_scolaire() {
        assert_eq!(
            fin_annee_scolaire(jour()),
            NaiveDate::from_ymd_opt(2027, 8, 31).unwrap()
        );
        assert_eq!(
            fin_annee_scolaire(NaiveDate::from_ymd_opt(2027, 3, 1).unwrap()),
            NaiveDate::from_ymd_opt(2027, 8, 31).unwrap()
        );
    }

    #[test]
    fn saisie_partielle_exige_une_incapacite() {
        let r = v(
            eleve(),
            "partielle",
            &[],
            "2026-11-10",
            "2026-12-18",
            "",
            None,
        );
        assert!(r.unwrap_err().contains("au moins une incapacité"));
        let ok = v(
            eleve(),
            "partielle",
            &["saut", "course"],
            "2026-11-10",
            "2026-12-18",
            "",
            None,
        )
        .unwrap();
        // L'ordre est celui de la liste fermée, jamais celui des clics.
        assert_eq!(
            ok.incapacites,
            vec!["course".to_string(), "saut".to_string()]
        );
        assert_eq!(ok.remise_le, None);
    }

    #[test]
    fn saisie_totale_sans_incapacite() {
        let r = v(
            eleve(),
            "totale",
            &["course"],
            "2026-11-10",
            "2026-12-18",
            "",
            None,
        );
        assert!(r.unwrap_err().contains("ne nomme aucune"));
        assert!(v(eleve(), "totale", &[], "2026-11-10", "2026-12-18", "", None).is_ok());
    }

    #[test]
    fn saisie_refuse_les_dates_incoherentes() {
        let f = |du: &str, au: &str, r: &str| v(eleve(), "totale", &[], du, au, r, None);
        assert!(f("2026-12-18", "2026-11-10", "")
            .unwrap_err()
            .contains("ne précède pas"));
        assert!(f("2026-11-10", "2027-09-01", "")
            .unwrap_err()
            .contains("fin de l'année scolaire"));
        assert!(f("2026-11-10", "2026-12-18", "2026-11-11")
            .unwrap_err()
            .contains("futur"));
        assert!(f("2026-11-10", "2026-12-18", "2026-10-01")
            .unwrap_err()
            .contains("rétroactive"));
        assert!(f("2026-11-10", "2026-12-18", "2026-11-05")
            .unwrap()
            .remise_le
            .is_some());
        assert!(f("", "2026-12-18", "").is_err());
    }

    #[test]
    fn saisie_sans_eleve_ni_nature() {
        assert!(v(None, "totale", &[], "2026-11-10", "2026-12-18", "", None).is_err());
        assert!(v(eleve(), "", &[], "2026-11-10", "2026-12-18", "", None).is_err());
    }

    #[test]
    fn remplacement_transmis() {
        let id = Uuid::from_u128(9);
        let s = v(
            eleve(),
            "totale",
            &[],
            "2026-11-10",
            "2026-12-18",
            "",
            Some(id),
        )
        .unwrap();
        assert_eq!(s.remplace_id, Some(id));
    }

    #[test]
    fn avis_au_dela_de_trois_mois() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 10).unwrap();
        assert!(!depasse_trois_mois(
            d,
            NaiveDate::from_ymd_opt(2027, 2, 10).unwrap()
        ));
        assert!(depasse_trois_mois(
            d,
            NaiveDate::from_ymd_opt(2027, 2, 11).unwrap()
        ));
    }

    #[test]
    fn regroupement_par_etat() {
        let s = regrouper(vec![
            insc("totale", "terminee"),
            insc("totale", "en_cours"),
            insc("partielle", "a_venir"),
            insc("totale", "levee"),
        ]);
        assert_eq!(
            (s.en_cours.len(), s.a_venir.len(), s.passees.len()),
            (1, 1, 2)
        );
    }

    #[test]
    fn lever_seulement_par_le_cercle_et_ce_qui_court() {
        assert!(peut_lever(&insc("totale", "en_cours")));
        assert!(peut_lever(&insc("totale", "a_venir")));
        assert!(!peut_lever(&insc("totale", "terminee")));
        assert!(!peut_lever(&insc("totale", "levee")));
        let mut prof = insc("totale", "en_cours");
        prof.lecture = "professeur".into();
        assert!(!peut_lever(&prof));
    }

    #[test]
    fn avis_et_regularisation() {
        let mut i = insc("totale", "en_cours");
        assert!(!avis_en_attente(&i));
        i.avis_demande = Some(true);
        assert!(avis_en_attente(&i));
        i.avis_donne = Some(true);
        assert!(!avis_en_attente(&i));
        i.a_regulariser = Some(true);
        assert!(a_regulariser(&i));
        // Un lecteur sans ces champs (professeur, direction) n'en déduit rien.
        i.avis_demande = None;
        i.a_regulariser = None;
        assert!(!avis_en_attente(&i) && !a_regulariser(&i));
    }

    #[test]
    fn la_direction_ne_voit_pas_les_incapacites() {
        let mut i = insc("partielle", "en_cours");
        i.incapacites = None;
        assert!(incapacites_texte(&i).unwrap().contains("non communiquées"));
        let mut c = insc("partielle", "en_cours");
        c.incapacites = Some(vec!["natation".into()]);
        assert_eq!(incapacites_texte(&c).unwrap(), "Natation");
        // Totale : rien à lister.
        let mut t = insc("totale", "en_cours");
        t.incapacites = Some(vec![]);
        assert_eq!(incapacites_texte(&t), None);
    }

    #[test]
    fn phrase_complete_pour_lecteur_d_ecran() {
        let p = phrase(&insc("totale", "en_cours"));
        assert!(
            p.contains("Léa Martin") && p.contains("totale") && p.contains("en cours"),
            "{p}"
        );
        let mut anonyme = insc("totale", "en_cours");
        anonyme.nom = None;
        anonyme.prenom = None;
        assert_eq!(nom_eleve(&anonyme), "Élève");
    }

    #[test]
    fn message_dit_ce_qui_a_ete_ecarte() {
        assert_eq!(
            message_enregistrement(false, false),
            "Inaptitude enregistrée."
        );
        let m = message_enregistrement(true, true);
        assert!(m.contains("non rétroactive") && m.contains("avis du médecin"));
    }
}
