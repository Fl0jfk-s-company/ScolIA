//! Logique d'écran pure du calendrier de l'année (sans Leptos ni réseau), testée en natif. Le serveur décide de tout
//! (droits, effets, chevauchements, ce qu'une fermeture touche) ; ces fonctions préparent libellés, filtres et saisies.

use chrono::NaiveDate;
use ent_types::structure_calendrier::{
    ApercuFermetureDto, CibleEvenementDto, EvenementCalendrierDto, EvenementSaisieDto,
    FermetureModifDto, FermetureSaisieDto, LeverFermetureDto, RapportAdoptionDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub type ErreurChamp = (&'static str, String);

/// Types d'événement (`ent-db::structure_calendrier::TYPES_EVENEMENT`), avec leur libellé. La fermeture
/// exceptionnelle a son propre formulaire (aperçu puis confirmation) : elle n'est pas proposée à la création simple.
pub const TYPES: [(&str, &str); 14] = [
    ("vacances", "Vacances"),
    ("ferie", "Jour férié"),
    ("pont", "Pont"),
    ("fermeture", "Fermeture"),
    ("fermeture_exceptionnelle", "Fermeture exceptionnelle"),
    ("journee_banalisee", "Journée banalisée"),
    ("journee_pedagogique", "Journée pédagogique"),
    ("rattrapage", "Rattrapage"),
    ("examen", "Examen"),
    ("stage", "Stage"),
    ("periode_entreprise", "Période en entreprise"),
    ("rentree", "Rentrée"),
    ("pre_rentree", "Pré-rentrée"),
    ("evenement", "Autre événement"),
];

/// Effets (`EFFETS`).
pub const EFFETS: [(&str, &str); 5] = [
    ("sans_cours", "Pas de cours"),
    ("sans_eleves", "Pas d'élèves (personnels présents)"),
    ("accueil_seulement", "Accueil des élèves seulement"),
    ("cours_modifies", "Cours modifiés"),
    ("informatif", "Informatif"),
];

/// Services d'une fermeture (`SERVICES_FERMETURE`).
pub const SERVICES_FERMETURE: [(&str, &str); 6] = [
    ("cours", "Cours"),
    ("accueil_eleves", "Accueil des élèves"),
    ("restauration", "Restauration"),
    ("internat", "Internat"),
    ("transports", "Transports"),
    ("administration", "Administration"),
];

/// Jours de référence d'un rattrapage (`JOURS`).
pub const JOURS_REFERENCE: [(&str, &str); 7] = [
    ("lun", "lundi"),
    ("mar", "mardi"),
    ("mer", "mercredi"),
    ("jeu", "jeudi"),
    ("ven", "vendredi"),
    ("sam", "samedi"),
    ("dim", "dimanche"),
];

fn libelle_de(liste: &[(&str, &'static str)], code: &str, inconnu: &'static str) -> &'static str {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or(inconnu)
}

pub fn libelle_type(code: &str) -> &'static str {
    libelle_de(&TYPES, code, "Type inconnu")
}

pub fn libelle_effet(code: &str) -> &'static str {
    libelle_de(&EFFETS, code, "Effet inconnu")
}

pub fn libelle_service(code: &str) -> &'static str {
    libelle_de(&SERVICES_FERMETURE, code, "Service inconnu")
}

pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn libelle_demi(d: &str) -> &'static str {
    match d {
        "matin" => "matin",
        "apres_midi" => "après-midi",
        _ => "?",
    }
}

/// « du 20/12/2026 (après-midi) au 03/01/2027 (matin) » ; un seul jour : « le 11/11/2026 ».
pub fn libelle_periode(e: &EvenementCalendrierDto) -> String {
    if e.du == e.au && e.du_demi.is_none() && e.au_demi.is_none() {
        return format!("le {}", date_courte(e.du));
    }
    let du = match e.du_demi.as_deref() {
        Some(d) => format!("{} ({})", date_courte(e.du), libelle_demi(d)),
        None => date_courte(e.du),
    };
    let au = match e.au_demi.as_deref() {
        Some(d) => format!("{} ({})", date_courte(e.au), libelle_demi(d)),
        None => date_courte(e.au),
    };
    format!("du {du} au {au}")
}

/// À qui l'événement est annoncé : « Familles et personnels », « Personnels », « Non publié ».
pub fn libelle_publication(e: &EvenementCalendrierDto) -> &'static str {
    match (e.publie_familles, e.publie_personnels) {
        (true, true) => "Familles et personnels",
        (true, false) => "Familles",
        (false, true) => "Personnels",
        (false, false) => "Non publié",
    }
}

pub fn est_fermeture_exceptionnelle(e: &EvenementCalendrierDto) -> bool {
    e.type_evenement == "fermeture_exceptionnelle"
}

pub fn est_annule(e: &EvenementCalendrierDto) -> bool {
    e.annule_le.is_some()
}

/// État affiché : annulé (avec le motif), ou le caractère conditionnel d'une fermeture.
pub fn etat_evenement(e: &EvenementCalendrierDto) -> Option<(String, TonEtat)> {
    if est_annule(e) {
        let motif = e
            .annule_motif
            .as_deref()
            .filter(|m| !m.trim().is_empty())
            .map(|m| format!(" : {m}"))
            .unwrap_or_default();
        return Some((format!("Annulé{motif}"), TonEtat::Neutre));
    }
    if e.conditionnelle {
        return Some((
            "Fermeture conditionnelle".to_string(),
            TonEtat::Avertissement,
        ));
    }
    None
}

/// Cibles dites en clair : seulement leur nombre (les noms viennent d'autres listes, jamais d'identifiants affichés).
pub fn libelle_portee(e: &EvenementCalendrierDto) -> String {
    match e.cibles.len() {
        0 => "Tout l'établissement".to_string(),
        1 => "1 cible".to_string(),
        n => format!("{n} cibles"),
    }
}

fn sans_accent(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            x => x,
        })
        .collect()
}

/// Filtre local (type et texte sans accents), trié par date de début puis de fin.
pub fn filtrer_evenements(
    evenements: &[EvenementCalendrierDto],
    texte: &str,
    type_evenement: &str,
) -> Vec<EvenementCalendrierDto> {
    let t = sans_accent(texte.trim());
    let mut v: Vec<EvenementCalendrierDto> = evenements
        .iter()
        .filter(|e| type_evenement.is_empty() || e.type_evenement == type_evenement)
        .filter(|e| t.is_empty() || sans_accent(&e.libelle).contains(&t))
        .cloned()
        .collect();
    v.sort_by_key(|e| (e.du, e.au));
    v
}

pub fn resume_evenements(affiches: usize, total: usize) -> String {
    let pluriel = |n: usize| if n > 1 { "s" } else { "" };
    match (affiches, total) {
        (0, _) => "Aucun événement.".to_string(),
        (a, t) if a == t => format!("{a} événement{}.", pluriel(a)),
        (a, t) => format!("{a} événement{} affiché{} sur {t}.", pluriel(a), pluriel(a)),
    }
}

fn lire_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn facultatif(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Dates d'un intervalle, avec les demi-journées facultatives : fin après début ; un même jour qui commence l'après-midi
/// et finit le matin n'existe pas. Les erreurs portent les champs `<prefixe>-du` et `<prefixe>-au`.
fn controler_intervalle(
    prefixe: &'static [&'static str; 2],
    du: &str,
    au: &str,
    du_demi: &str,
    au_demi: &str,
    erreurs: &mut Vec<ErreurChamp>,
) -> Option<(NaiveDate, NaiveDate)> {
    let d = lire_date(du);
    let a = lire_date(au);
    if d.is_none() {
        erreurs.push((prefixe[0], "La date de début n'est pas valide.".to_string()));
    }
    if a.is_none() {
        erreurs.push((prefixe[1], "La date de fin n'est pas valide.".to_string()));
    }
    let (d, a) = (d?, a?);
    if a < d {
        erreurs.push((
            prefixe[1],
            "La fin ne peut pas précéder le début.".to_string(),
        ));
        return None;
    }
    if d == a && du_demi == "apres_midi" && au_demi == "matin" {
        erreurs.push((
            prefixe[1],
            "Un même jour ne peut pas commencer l'après-midi et finir le matin.".to_string(),
        ));
        return None;
    }
    Some((d, a))
}

/// Annonce proposée à l'ouverture : (familles, personnels seulement). « Aux personnels » veut dire aux personnels
/// **seulement** (R-S19) : le serveur refuse les deux à la fois, et ce que l'on annonce aux familles, les personnels
/// le voient aussi.
pub const DIFFUSION_INITIALE: (bool, bool) = (true, false);

/// Création d'un événement. L'effet vide laisse le serveur prendre celui du type ; un rattrapage dit le jour dont il
/// suit l'emploi du temps ; la fermeture exceptionnelle passe par son formulaire.
#[allow(clippy::too_many_arguments)]
pub fn composer_evenement(
    annee_id: Uuid,
    type_evenement: &str,
    libelle: &str,
    du: &str,
    au: &str,
    du_demi: &str,
    au_demi: &str,
    effet: &str,
    jour_reference: &str,
    publie_familles: bool,
    publie_personnels: bool,
    motif: &str,
) -> Result<EvenementSaisieDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    if !TYPES.iter().any(|(c, _)| *c == type_evenement)
        || type_evenement == "fermeture_exceptionnelle"
    {
        erreurs.push((
            "ev-type",
            "Choisissez un type (une fermeture exceptionnelle se déclare à part).".to_string(),
        ));
    }
    let libelle = libelle.trim();
    if libelle.is_empty() {
        erreurs.push(("ev-libelle", "Le libellé est obligatoire.".to_string()));
    }
    if !effet.is_empty() && !EFFETS.iter().any(|(c, _)| *c == effet) {
        erreurs.push(("ev-effet", "Cet effet n'existe pas.".to_string()));
    }
    if type_evenement == "rattrapage" && !JOURS_REFERENCE.iter().any(|(c, _)| *c == jour_reference)
    {
        erreurs.push((
            "ev-jour-ref",
            "Un rattrapage suit l'emploi du temps d'un jour : choisissez-le.".to_string(),
        ));
    }
    let dates = controler_intervalle(&["ev-du", "ev-au"], du, au, du_demi, au_demi, &mut erreurs);
    let Some((d, a)) = dates else {
        return Err(erreurs);
    };
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(EvenementSaisieDto {
        annee_id,
        type_evenement: type_evenement.to_string(),
        libelle: libelle.to_string(),
        du: d,
        au: a,
        du_demi: facultatif(du_demi),
        au_demi: facultatif(au_demi),
        effet: facultatif(effet),
        cibles: Vec::new(),
        publie_familles,
        publie_personnels,
        motif: facultatif(motif),
        jour_reference: (type_evenement == "rattrapage").then(|| jour_reference.to_string()),
    })
}

/// Cibles d'un événement d'après les niveaux et classes cochés ; rien de coché = tout l'établissement.
pub fn cibles_choisies(niveaux: &[Uuid], classes: &[Uuid]) -> Vec<CibleEvenementDto> {
    let vide = CibleEvenementDto {
        site_id: None,
        niveau_id: None,
        classe_id: None,
        groupe_id: None,
        service: None,
    };
    niveaux
        .iter()
        .map(|id| CibleEvenementDto {
            niveau_id: Some(*id),
            ..vide.clone()
        })
        .chain(classes.iter().map(|id| CibleEvenementDto {
            classe_id: Some(*id),
            ..vide.clone()
        }))
        .collect()
}

/// Motif obligatoire (annulation, levée).
pub fn composer_motif(motif: &str, champ: &'static str) -> Result<String, Vec<ErreurChamp>> {
    let m = motif.trim();
    if m.is_empty() {
        Err(vec![(champ, "Le motif est obligatoire.".to_string())])
    } else {
        Ok(m.to_string())
    }
}

/// Déclaration d'une fermeture exceptionnelle (réservée à la direction et à l'administrateur par le serveur).
/// `services` vide : le serveur prend tous les services, sauf restauration et internat si des internes sont présents.
#[allow(clippy::too_many_arguments)]
pub fn composer_fermeture(
    libelle: &str,
    du: &str,
    au: &str,
    du_demi: &str,
    au_demi: &str,
    services: &[String],
    internes_presents: bool,
    motif: &str,
    publie_familles: bool,
    publie_personnels: bool,
    apercu: bool,
) -> Result<FermetureSaisieDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let dates = controler_intervalle(&["fe-du", "fe-au"], du, au, du_demi, au_demi, &mut erreurs);
    let motif = motif.trim();
    if motif.is_empty() {
        erreurs.push(("fe-motif", "Le motif est obligatoire.".to_string()));
    }
    if let Some(s) = services
        .iter()
        .find(|s| !SERVICES_FERMETURE.iter().any(|(c, _)| c == &s.as_str()))
    {
        erreurs.push(("fe-services", format!("Le service {s} n'existe pas.")));
    }
    let Some((d, a)) = dates else {
        return Err(erreurs);
    };
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(FermetureSaisieDto {
        apercu,
        libelle: facultatif(libelle),
        du: d,
        au: a,
        du_demi: facultatif(du_demi),
        au_demi: facultatif(au_demi),
        services_touches: (!services.is_empty()).then(|| services.to_vec()),
        internes_presents,
        cibles: Vec::<CibleEvenementDto>::new(),
        motif: motif.to_string(),
        publie_familles,
        publie_personnels,
    })
}

/// Prolongation ou raccourcissement : la nouvelle dernière date, jamais avant le début ; le motif est obligatoire.
pub fn composer_prolongation(
    e: &EvenementCalendrierDto,
    au: &str,
    motif: &str,
) -> Result<FermetureModifDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let nouvelle = lire_date(au);
    match nouvelle {
        None => erreurs.push(("fp-au", "La date n'est pas valide.".to_string())),
        Some(n) if n < e.du => erreurs.push((
            "fp-au",
            format!(
                "La fermeture commence le {} : la fin ne peut pas la précéder.",
                date_courte(e.du)
            ),
        )),
        Some(n) if n == e.au => erreurs.push(("fp-au", "La date est inchangée.".to_string())),
        Some(_) => {}
    }
    let m = motif.trim();
    if m.is_empty() {
        erreurs.push(("fp-motif", "Le motif est obligatoire.".to_string()));
    }
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(FermetureModifDto {
        au: nouvelle,
        motif: m.to_string(),
        version_attendue: Some(e.version),
    })
}

/// Levée d'une fermeture : motif obligatoire, date de levée facultative (le serveur prend aujourd'hui).
pub fn composer_levee(
    motif: &str,
    a_partir_du: &str,
) -> Result<LeverFermetureDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let m = motif.trim();
    if m.is_empty() {
        erreurs.push(("fl-motif", "Le motif est obligatoire.".to_string()));
    }
    let t = a_partir_du.trim();
    let d = if t.is_empty() {
        None
    } else {
        let d = lire_date(t);
        if d.is_none() {
            erreurs.push(("fl-date", "La date n'est pas valide.".to_string()));
        }
        d
    };
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(LeverFermetureDto {
        motif: m.to_string(),
        a_partir_du: d,
    })
}

/// Ce que la fermeture touche, en phrases : services, jours de cours, chevauchements, socles à prévenir,
/// avertissements et ce que le serveur ne sait pas calculer. Aucun nom ni identifiant.
pub fn phrases_apercu_fermeture(a: &ApercuFermetureDto) -> Vec<String> {
    let mut v = Vec::new();
    v.push(format!(
        "Du {} au {} : {}.",
        date_courte(a.du),
        date_courte(a.au),
        libelle_effet(&a.effet).to_lowercase()
    ));
    if !a.services_touches.is_empty() {
        let l: Vec<&str> = a
            .services_touches
            .iter()
            .map(|s| libelle_service(s))
            .collect();
        v.push(format!("Services fermés : {}.", l.join(", ")));
    }
    if !a.services_maintenus.is_empty() {
        let l: Vec<&str> = a
            .services_maintenus
            .iter()
            .map(|s| libelle_service(s))
            .collect();
        v.push(format!("Services maintenus : {}.", l.join(", ")));
    }
    let n = a.jours_cours_touches.len();
    if n > 0 {
        v.push(format!(
            "{n} jour{} de cours supprimé{}.",
            if n > 1 { "s" } else { "" },
            if n > 1 { "s" } else { "" }
        ));
    }
    let c = a.chevauchements.len();
    if c > 0 {
        v.push(format!(
            "{c} événement{} déjà prévu{} sur ces dates.",
            if c > 1 { "s" } else { "" },
            if c > 1 { "s" } else { "" }
        ));
    }
    if !a.socles_a_prevenir.is_empty() {
        v.push(format!(
            "À prévenir : socle {}.",
            a.socles_a_prevenir.join(", ")
        ));
    }
    v.extend(a.avertissements.iter().cloned());
    v.extend(
        a.non_calculable
            .iter()
            .map(|n| format!("Non calculé : {n}")),
    );
    v
}

/// Rapport d'adoption du calendrier officiel, en phrases.
pub fn phrases_adoption(r: &RapportAdoptionDto) -> Vec<String> {
    let mut v = Vec::new();
    if !r.officiel_disponible {
        v.push(
            "Aucun calendrier officiel n'est disponible pour cette zone et cette année : saisissez les vacances à la main."
                .to_string(),
        );
        v.extend(r.avertissements.iter().cloned());
        return v;
    }
    if let Some(z) = &r.zone {
        v.push(format!("Zone {z}."));
    }
    let entete = v.len();
    let pluriel = |n: usize| if n > 1 { "s" } else { "" };
    if !r.ajoutes.is_empty() {
        let n = r.ajoutes.len();
        v.push(format!("{n} période{} de vacances à ajouter.", pluriel(n)));
    }
    if !r.feries_ajoutes.is_empty() {
        let n = r.feries_ajoutes.len();
        v.push(format!(
            "{n} jour{} férié{} à ajouter.",
            pluriel(n),
            pluriel(n)
        ));
    }
    for d in &r.differences {
        v.push(format!(
            "{} : {} → {} (version {}).",
            d.libelle,
            format_args!(
                "du {} au {}",
                date_courte(d.du_actuel),
                date_courte(d.au_actuel)
            ),
            format_args!(
                "du {} au {}",
                date_courte(d.du_officiel),
                date_courte(d.au_officiel)
            ),
            d.version_officielle
        ));
    }
    if r.inchanges > 0 {
        v.push(format!("{} déjà à jour.", r.inchanges));
    }
    if !r.ponts_possibles.is_empty() {
        let n = r.ponts_possibles.len();
        v.push(format!(
            "{n} pont{} possible{} à examiner.",
            pluriel(n),
            pluriel(n)
        ));
    }
    v.extend(r.avertissements.iter().cloned());
    if v.len() == entete {
        v.push("Le calendrier est déjà à jour.".to_string());
    }
    v
}

/// Il y a des différences à accepter avant d'écrire.
pub fn differences_a_accepter(r: &RapportAdoptionDto) -> bool {
    !r.differences.is_empty() && !r.differences_acceptees
}

pub fn message_fermeture(ecrit: bool) -> &'static str {
    if ecrit {
        "Fermeture déclarée : les services concernés sont prévenus."
    } else {
        "Aperçu de la fermeture."
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use ent_types::structure_calendrier::{
        ChevauchementDto, DifferenceAdoptionDto, LigneAdoptionDto, PontPossibleDto,
    };

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn evenement(
        type_evenement: &str,
        libelle: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> EvenementCalendrierDto {
        EvenementCalendrierDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            type_evenement: type_evenement.into(),
            libelle: libelle.into(),
            du,
            au,
            du_demi: None,
            au_demi: None,
            effet: "sans_cours".into(),
            origine: "manuelle".into(),
            publie_familles: true,
            publie_personnels: false,
            motif: None,
            jour_reference: None,
            services_touches: vec![],
            conditionnelle: false,
            levee_prevue_le: None,
            internes_presents: false,
            version: 3,
            annule_le: None,
            annule_motif: None,
            cibles: vec![],
        }
    }

    fn apercu() -> ApercuFermetureDto {
        ApercuFermetureDto {
            du: d(12, 1),
            au: d(12, 3),
            effet: "sans_cours".into(),
            services_touches: vec![],
            services_maintenus: vec![],
            jours_cours_touches: vec![],
            chevauchements: vec![],
            socles_a_prevenir: vec![],
            avertissements: vec![],
            non_calculable: vec![],
        }
    }

    #[test]
    fn un_evenement_cree_sans_toucher_aux_cases_n_est_annonce_que_d_une_facon() {
        let (familles, personnels) = DIFFUSION_INITIALE;
        let s = composer_evenement(
            Uuid::nil(),
            "vacances",
            "Pont",
            "2026-05-15",
            "2026-05-15",
            "",
            "",
            "",
            "",
            familles,
            personnels,
            "",
        )
        .expect("saisie acceptée");
        assert!(s.publie_familles && !s.publie_personnels);
    }

    #[test]
    fn les_libelles_couvrent_les_valeurs_du_serveur() {
        assert_eq!(TYPES.len(), 14);
        assert_eq!(libelle_type("pre_rentree"), "Pré-rentrée");
        assert_eq!(libelle_type("?"), "Type inconnu");
        assert_eq!(
            libelle_effet("accueil_seulement"),
            "Accueil des élèves seulement"
        );
        assert_eq!(libelle_service("internat"), "Internat");
        assert_eq!(libelle_service("?"), "Service inconnu");
    }

    #[test]
    fn la_periode_dit_les_demi_journees() {
        let mut e = evenement("ferie", "Armistice", d(11, 11), d(11, 11));
        assert_eq!(libelle_periode(&e), "le 11/11/2026");
        e.au = d(11, 13);
        assert_eq!(libelle_periode(&e), "du 11/11/2026 au 13/11/2026");
        e.du_demi = Some("apres_midi".into());
        e.au_demi = Some("matin".into());
        assert_eq!(
            libelle_periode(&e),
            "du 11/11/2026 (après-midi) au 13/11/2026 (matin)"
        );
    }

    #[test]
    fn la_publication_et_l_etat_se_disent() {
        let mut e = evenement("vacances", "Toussaint", d(10, 19), d(11, 2));
        assert_eq!(libelle_publication(&e), "Familles");
        e.publie_personnels = true;
        assert_eq!(libelle_publication(&e), "Familles et personnels");
        assert!(etat_evenement(&e).is_none());
        e.conditionnelle = true;
        assert_eq!(etat_evenement(&e).unwrap().0, "Fermeture conditionnelle");
        e.annule_le = Some(Utc.with_ymd_and_hms(2026, 10, 1, 8, 0, 0).unwrap());
        e.annule_motif = Some("Erreur de saisie".into());
        assert_eq!(etat_evenement(&e).unwrap().0, "Annulé : Erreur de saisie");
        assert!(est_annule(&e));
        assert_eq!(libelle_portee(&e), "Tout l'établissement");
    }

    #[test]
    fn le_filtre_ignore_accents_et_trie_par_date() {
        let tout = vec![
            evenement("vacances", "Vacances d'été", d(7, 4), d(8, 31)),
            evenement("ferie", "Armistice", d(11, 11), d(11, 11)),
            evenement("vacances", "Toussaint", d(10, 19), d(11, 2)),
        ];
        let v = filtrer_evenements(&tout, "", "vacances");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].libelle, "Vacances d'été");
        assert_eq!(filtrer_evenements(&tout, "ete", "").len(), 1);
        assert_eq!(filtrer_evenements(&tout, "", "")[2].libelle, "Armistice");
        assert_eq!(resume_evenements(2, 3), "2 événements affichés sur 3.");
        assert_eq!(resume_evenements(1, 1), "1 événement.");
        assert_eq!(resume_evenements(0, 3), "Aucun événement.");
    }

    #[test]
    fn la_creation_controle_type_libelle_et_dates() {
        let a = Uuid::from_u128(1);
        let e = composer_evenement(
            a,
            "fermeture_exceptionnelle",
            " ",
            "x",
            "2026-11-01",
            "",
            "",
            "",
            "",
            false,
            false,
            "",
        )
        .unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["ev-type", "ev-libelle", "ev-du"]);
        let e = composer_evenement(
            a,
            "vacances",
            "Noël",
            "2026-12-20",
            "2026-12-01",
            "",
            "",
            "",
            "",
            true,
            true,
            "",
        )
        .unwrap_err();
        assert_eq!(e[0].0, "ev-au");
        let e = composer_evenement(
            a,
            "vacances",
            "X",
            "2026-12-01",
            "2026-12-01",
            "apres_midi",
            "matin",
            "",
            "",
            true,
            true,
            "",
        )
        .unwrap_err();
        assert!(e[0].1.contains("même jour"));
        let e = composer_evenement(
            a,
            "rattrapage",
            "Samedi",
            "2026-12-05",
            "2026-12-05",
            "",
            "",
            "",
            "",
            true,
            true,
            "",
        )
        .unwrap_err();
        assert_eq!(e[0].0, "ev-jour-ref");
    }

    #[test]
    fn la_creation_reussie_laisse_l_effet_au_serveur_et_garde_la_forme() {
        let a = Uuid::from_u128(1);
        let s = composer_evenement(
            a,
            "vacances",
            " Noël ",
            "2026-12-20",
            "2027-01-03",
            "apres_midi",
            "",
            "",
            "",
            true,
            false,
            " ",
        )
        .unwrap();
        assert_eq!(s.libelle, "Noël");
        assert!(s.effet.is_none() && s.motif.is_none() && s.jour_reference.is_none());
        assert_eq!(s.du_demi.as_deref(), Some("apres_midi"));
        assert!(s.au_demi.is_none());
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["type"], "vacances");
        assert_eq!(json["du"], "2026-12-20");
        assert_eq!(json["cibles"], serde_json::json!([]));
        let r = composer_evenement(
            a,
            "rattrapage",
            "Samedi",
            "2026-12-05",
            "2026-12-05",
            "",
            "",
            "cours_modifies",
            "lun",
            true,
            true,
            "",
        )
        .unwrap();
        assert_eq!(r.jour_reference.as_deref(), Some("lun"));
        assert_eq!(r.effet.as_deref(), Some("cours_modifies"));
    }

    #[test]
    fn le_motif_est_obligatoire() {
        assert!(composer_motif("  ", "ea-motif").is_err());
        assert_eq!(composer_motif(" Erreur ", "ea-motif").unwrap(), "Erreur");
    }

    #[test]
    fn la_fermeture_demande_motif_dates_et_services_connus() {
        let e = composer_fermeture(
            "",
            "2026-12-03",
            "2026-12-01",
            "",
            "",
            &["cours".into(), "piscine".into()],
            false,
            " ",
            true,
            false,
            true,
        )
        .unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["fe-au", "fe-motif", "fe-services"]);
        let s = composer_fermeture(
            " Neige ",
            "2026-12-01",
            "2026-12-03",
            "",
            "",
            &[],
            true,
            " Alerte météo ",
            true,
            true,
            true,
        )
        .unwrap();
        assert!(s.apercu && s.services_touches.is_none() && s.internes_presents);
        assert_eq!(s.libelle.as_deref(), Some("Neige"));
        assert_eq!(s.motif, "Alerte météo");
        let s = composer_fermeture(
            "",
            "2026-12-01",
            "2026-12-03",
            "",
            "",
            &["cours".into()],
            false,
            "x",
            true,
            false,
            false,
        )
        .unwrap();
        assert!(!s.apercu);
        assert_eq!(s.services_touches, Some(vec!["cours".to_string()]));
        let json = serde_json::to_value(&s).unwrap();
        assert!(json["libelle"].is_null() && json["cibles"].as_array().unwrap().is_empty());
    }

    #[test]
    fn la_prolongation_garde_la_version_et_refuse_l_inchange() {
        let e = evenement("fermeture_exceptionnelle", "Neige", d(12, 1), d(12, 3));
        assert!(composer_prolongation(&e, "2026-12-03", "x").is_err());
        assert!(composer_prolongation(&e, "2026-11-30", "x").is_err());
        assert!(composer_prolongation(&e, "2026-12-05", " ").is_err());
        let m = composer_prolongation(&e, "2026-12-05", " Verglas ").unwrap();
        assert_eq!(m.au, Some(d(12, 5)));
        assert_eq!(m.motif, "Verglas");
        assert_eq!(m.version_attendue, Some(3));
    }

    #[test]
    fn la_levee_a_un_motif_et_une_date_facultative() {
        assert!(composer_levee("", "").is_err());
        assert!(composer_levee("Reprise", "demain").is_err());
        let l = composer_levee(" Reprise ", "").unwrap();
        assert_eq!((l.motif.as_str(), l.a_partir_du), ("Reprise", None));
        assert_eq!(
            composer_levee("R", "2026-12-02").unwrap().a_partir_du,
            Some(d(12, 2))
        );
    }

    #[test]
    fn l_apercu_de_fermeture_ne_dit_que_des_nombres_et_des_services() {
        let mut a = apercu();
        assert_eq!(
            phrases_apercu_fermeture(&a),
            vec!["Du 01/12/2026 au 03/12/2026 : pas de cours."]
        );
        a.services_touches = vec!["cours".into(), "transports".into()];
        a.services_maintenus = vec!["internat".into()];
        a.jours_cours_touches = vec![d(12, 1), d(12, 2)];
        a.chevauchements = vec![ChevauchementDto {
            id: Uuid::nil(),
            type_evenement: "examen".into(),
            libelle: "Brevet blanc".into(),
            du: d(12, 2),
            au: d(12, 2),
            effet: "informatif".into(),
        }];
        a.socles_a_prevenir = vec!["40".into(), "41".into()];
        a.avertissements = vec!["Des internes sont présents.".into()];
        a.non_calculable = vec!["transports scolaires".into()];
        let p = phrases_apercu_fermeture(&a);
        assert_eq!(p[1], "Services fermés : Cours, Transports.");
        assert_eq!(p[2], "Services maintenus : Internat.");
        assert_eq!(p[3], "2 jours de cours supprimés.");
        assert_eq!(p[4], "1 événement déjà prévu sur ces dates.");
        assert_eq!(p[5], "À prévenir : socle 40, 41.");
        assert_eq!(p[6], "Des internes sont présents.");
        assert_eq!(p[7], "Non calculé : transports scolaires");
        assert!(!p.iter().any(|l| l.contains("Brevet blanc")));
    }

    #[test]
    fn l_adoption_dit_l_absence_de_source_et_les_differences() {
        let mut r = RapportAdoptionDto {
            annee_id: Uuid::nil(),
            zone: Some("B".into()),
            officiel_disponible: false,
            ajoutes: vec![],
            feries_ajoutes: vec![],
            differences: vec![],
            differences_acceptees: false,
            inchanges: 0,
            ponts_possibles: vec![],
            avertissements: vec![],
            ecrit: false,
        };
        assert!(phrases_adoption(&r)[0].starts_with("Aucun calendrier officiel"));
        r.officiel_disponible = true;
        assert_eq!(
            phrases_adoption(&r),
            vec!["Zone B.", "Le calendrier est déjà à jour."]
        );
        let ligne = LigneAdoptionDto {
            type_evenement: "vacances".into(),
            libelle: "Toussaint".into(),
            du: d(10, 19),
            au: d(11, 2),
            origine: "officiel".into(),
        };
        r.ajoutes = vec![ligne.clone(), ligne.clone()];
        r.feries_ajoutes = vec![ligne];
        r.differences = vec![DifferenceAdoptionDto {
            evenement_id: Uuid::nil(),
            libelle: "Noël".into(),
            du_actuel: d(12, 19),
            au_actuel: d(1, 3),
            du_officiel: d(12, 20),
            au_officiel: d(1, 4),
            version_officielle: "v2".into(),
        }];
        r.ponts_possibles = vec![PontPossibleDto {
            ferie: d(5, 14),
            libelle_ferie: "Ascension".into(),
            pont: d(5, 15),
        }];
        r.inchanges = 4;
        let p = phrases_adoption(&r);
        assert!(p.contains(&"2 périodes de vacances à ajouter.".to_string()));
        assert!(p.contains(&"1 jour férié à ajouter.".to_string()));
        assert!(p
            .iter()
            .any(|l| l.starts_with("Noël : du 19/12/2026 au 03/01/2026")));
        assert!(p.contains(&"4 déjà à jour.".to_string()));
        assert!(p.contains(&"1 pont possible à examiner.".to_string()));
        assert!(differences_a_accepter(&r));
        r.differences_acceptees = true;
        assert!(!differences_a_accepter(&r));
    }

    #[test]
    fn le_message_de_fermeture_distingue_apercu_et_declaration() {
        assert!(message_fermeture(true).starts_with("Fermeture déclarée"));
        assert_eq!(message_fermeture(false), "Aperçu de la fermeture.");
    }

    #[test]
    fn une_journee_banalisee_peut_ne_viser_qu_une_classe_ou_un_niveau() {
        let (n, c) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert!(cibles_choisies(&[], &[]).is_empty());
        let l = cibles_choisies(&[n], &[c]);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].niveau_id, l[0].classe_id), (Some(n), None));
        assert_eq!((l[1].niveau_id, l[1].classe_id), (None, Some(c)));
    }
}
