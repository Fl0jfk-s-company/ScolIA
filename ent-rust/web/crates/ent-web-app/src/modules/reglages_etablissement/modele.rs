//! Logique d'écran pure des réglages de l'établissement : préparation des saisies et libellés.

use ent_types::reglages::{
    ParametreDto, ProfilDisciplineDto, ProfilDto, ProfilSaisieDto, SemaineDto,
};
use serde_json::{json, Value};

pub const JOURS: [(&str, &str); 7] = [
    ("lun", "Lundi"),
    ("mar", "Mardi"),
    ("mer", "Mercredi"),
    ("jeu", "Jeudi"),
    ("ven", "Vendredi"),
    ("sam", "Samedi"),
    ("dim", "Dimanche"),
];

pub const DEGRES: [(&str, &str); 3] = [
    ("premier", "Premier degré"),
    ("second", "Second degré"),
    ("post_bac", "Post-bac"),
];

pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(v, l)| (v.to_string(), l.to_string()))
        .collect()
}

pub fn options_secteur() -> Vec<(String, String)> {
    options(&[
        ("public", "Public"),
        ("prive_sous_contrat", "Privé sous contrat"),
        ("prive_hors_contrat", "Privé hors contrat"),
    ])
}

pub fn options_contrat() -> Vec<(String, String)> {
    options(&[
        ("", "Non précisé"),
        ("association", "Contrat d'association"),
        ("simple", "Contrat simple"),
    ])
}

/// Semaine supposée tant que rien n'est saisi (celle du serveur).
pub fn semaine_par_defaut() -> SemaineDto {
    let jour = |j: &str, dj: &[&str]| {
        (
            j.to_string(),
            dj.iter().map(|d| d.to_string()).collect::<Vec<_>>(),
        )
    };
    let plein = ["matin", "apres_midi"];
    [
        jour("lun", &plein),
        jour("mar", &plein),
        jour("mer", &["matin"]),
        jour("jeu", &plein),
        jour("ven", &plein),
    ]
    .into_iter()
    .collect()
}

/// Demi-journées cochées, dans l'ordre de [`JOURS`] (matin, après-midi).
pub fn cases_semaine(s: &SemaineDto) -> [(bool, bool); 7] {
    JOURS.map(|(j, _)| {
        let a = |d: &str| s.get(j).is_some_and(|l| l.iter().any(|x| x == d));
        (a("matin"), a("apres_midi"))
    })
}

pub fn semaine_des_cases(cases: [(bool, bool); 7]) -> SemaineDto {
    JOURS
        .iter()
        .zip(cases)
        .filter_map(|((j, _), (matin, apres_midi))| {
            let mut l = Vec::new();
            if matin {
                l.push("matin".to_string());
            }
            if apres_midi {
                l.push("apres_midi".to_string());
            }
            (!l.is_empty()).then(|| (j.to_string(), l))
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaisieFiche {
    pub nom_officiel: String,
    pub nom_usage: String,
    pub uai: String,
    pub secteur: String,
    pub contrat_type: String,
    pub degres: [bool; 3],
    pub adresse: String,
    pub telephone: String,
    pub courriel: String,
    pub departement: String,
    pub academie: String,
    pub zone: String,
    pub alsace_moselle: bool,
    pub tutelle: String,
    pub semaine: [(bool, bool); 7],
}

impl SaisieFiche {
    pub fn depuis(p: Option<&ProfilDto>) -> Self {
        let Some(p) = p else {
            return Self {
                secteur: "public".into(),
                semaine: cases_semaine(&semaine_par_defaut()),
                ..Self::default()
            };
        };
        let t = |o: &Option<String>| o.clone().unwrap_or_default();
        Self {
            nom_officiel: p.nom_officiel.clone(),
            nom_usage: t(&p.nom_usage),
            uai: t(&p.uai),
            secteur: p.secteur.clone(),
            contrat_type: t(&p.contrat_type),
            degres: DEGRES.map(|(d, _)| p.degres.iter().any(|x| x == d)),
            adresse: t(&p.adresse),
            telephone: t(&p.telephone),
            courriel: t(&p.courriel_contact),
            departement: t(&p.departement_code),
            academie: t(&p.academie_code),
            zone: t(&p.zone_calendrier),
            alsace_moselle: p.regime_local.as_deref() == Some("alsace_moselle"),
            tutelle: t(&p.tutelle_libelle),
            semaine: cases_semaine(&p.jours_ouvres),
        }
    }
}

/// Saisie envoyée au serveur ; les champs non affichés (logo, types) sont repris de la fiche lue.
pub fn preparer_fiche(s: &SaisieFiche, lue: Option<&ProfilDto>) -> Result<ProfilSaisieDto, String> {
    let net = |v: &str| {
        let v = v.trim();
        (!v.is_empty()).then(|| v.to_string())
    };
    let Some(nom_officiel) = net(&s.nom_officiel) else {
        return Err("Indiquez le nom officiel de l'établissement.".into());
    };
    let semaine = semaine_des_cases(s.semaine);
    if semaine.is_empty() {
        return Err("Cochez au moins une demi-journée de classe.".into());
    }
    let courriel = net(&s.courriel);
    if courriel.as_deref().is_some_and(|c| !c.contains('@')) {
        return Err("L'adresse de courriel n'est pas valide.".into());
    }
    let contrat = (s.secteur == "prive_sous_contrat")
        .then(|| net(&s.contrat_type))
        .flatten();
    Ok(ProfilSaisieDto {
        nom_officiel,
        nom_usage: net(&s.nom_usage),
        logo_document_id: lue.and_then(|p| p.logo_document_id),
        uai: net(&s.uai),
        secteur: s.secteur.clone(),
        contrat_type: contrat,
        degres: DEGRES
            .iter()
            .zip(s.degres)
            .filter(|(_, c)| *c)
            .map(|((d, _), _)| d.to_string())
            .collect(),
        types: lue.map(|p| p.types.clone()).unwrap_or_default(),
        academie_code: net(&s.academie),
        departement_code: net(&s.departement),
        zone_calendrier: net(&s.zone),
        regime_local: s.alsace_moselle.then(|| "alsace_moselle".to_string()),
        tutelle_libelle: net(&s.tutelle),
        adresse: net(&s.adresse),
        telephone: net(&s.telephone),
        courriel_contact: courriel,
        jours_ouvres: Some(semaine),
        version_attendue: lue.map(|p| p.version),
    })
}

/// Rubrique d'un paramètre d'après le début de sa clé.
pub fn rubrique(cle: &str) -> &'static str {
    match cle.split('.').next().unwrap_or_default() {
        "structure" | "salles" => "Journée et salles",
        "edt" => "Emploi du temps",
        "voyages" => "Sorties et voyages",
        "repas" | "restauration" => "Restauration",
        "cdi" => "CDI",
        "finances" | "paiements" | "comptabilite" => "Facturation et comptabilité",
        "pilotage" => "Pilotage",
        "notifications" => "Alertes (e-mail, SMS, mobile)",
        "messagerie" => "Messagerie",
        "echanges" => "Imports",
        "suivi" => "Suivi social et protection",
        "internat" => "Internat",
        "appel" => "Appel",
        "sorties" | "accueil" => "Sorties des élèves",
        "assiduite" | "absences" => "Absences",
        "signatures" => "Signatures",
        "publications" => "Publications",
        "discipline" => "Discipline",
        "inscriptions" => "Inscriptions",
        "dossier" => "Dossier élève",
        "personnels" => "Personnels",
        "rendezvous" | "rencontres" => "Rendez-vous",
        "retards" => "Retards",
        "dispense" => "Dispenses",
        "evaluations" => "Notes et bulletins",
        "conseils" => "Conseils de classe",
        "afaire" => "Délais laissés aux familles",
        "formulaires" => "Formulaires",
        "anniversaires" => "Anniversaires",
        "masques" => "Masques des boîtes à téléphones",
        _ => "Autres",
    }
}

/// Paramètres regroupés par rubrique, dans l'ordre de première apparition.
pub fn par_rubrique(liste: &[ParametreDto]) -> Vec<(&'static str, Vec<ParametreDto>)> {
    let mut sortie: Vec<(&'static str, Vec<ParametreDto>)> = Vec::new();
    for p in liste {
        let r = rubrique(&p.cle);
        match sortie.iter_mut().find(|(x, _)| *x == r) {
            Some((_, l)) => l.push(p.clone()),
            None => sortie.push((r, vec![p.clone()])),
        }
    }
    sortie
}

/// Texte de recherche : sans accents ni majuscules.
fn simplifie(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            '’' => '\'',
            autre => autre,
        })
        .collect()
}

/// La recherche porte sur le libellé et le nom du groupe ; tous les mots doivent s'y trouver.
pub fn correspond(recherche: &str, cle: &str, libelle: &str) -> bool {
    let texte = simplifie(&format!("{} {libelle}", rubrique(cle)));
    simplifie(recherche)
        .split_whitespace()
        .all(|mot| texte.contains(mot))
}

/// Texte d'une valeur pour un champ ou pour la mention « par défaut ».
pub fn texte_valeur(v: &Value) -> String {
    match v {
        Value::Bool(true) => "oui".into(),
        Value::Bool(false) => "non".into(),
        Value::String(s) => s.clone(),
        autre => autre.to_string(),
    }
}

/// Les montants sont rangés en centimes mais se lisent et se saisissent en euros.
fn en_euros(p: &ParametreDto) -> bool {
    p.cle.ends_with("_centimes")
}

fn euros(centimes: i64) -> String {
    match centimes % 100 {
        0 => (centimes / 100).to_string(),
        reste => format!("{},{reste:02}", centimes / 100),
    }
}

/// « 150 » ou « 149,50 » → centimes.
fn centimes(texte: &str) -> Option<i64> {
    let t = texte.trim().replace(',', ".");
    let (entier, decimales) = t.split_once('.').unwrap_or((&t, ""));
    if decimales.len() > 2 || !decimales.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let e: i64 = entier.parse().ok().filter(|e| *e >= 0)?;
    let d: i64 = format!("{decimales:0<2}").parse().ok()?;
    e.checked_mul(100)?.checked_add(d)
}

/// Texte d'une valeur de ce paramètre, dans l'unité affichée.
pub fn texte_de(p: &ParametreDto, v: &Value) -> String {
    match v.as_i64() {
        Some(n) if en_euros(p) => euros(n),
        _ => texte_valeur(v),
    }
}

pub fn mention_defaut(p: &ParametreDto) -> String {
    let bornes = match (p.min, p.max) {
        (Some(a), Some(b)) if en_euros(p) => format!(" De {} à {} €.", euros(a), euros(b)),
        (Some(a), Some(b)) => format!(" De {a} à {b}."),
        _ => String::new(),
    };
    let unite = if en_euros(p) { " €" } else { "" };
    format!(
        "Valeur de départ : {}{unite}.{bornes}",
        texte_de(p, &p.defaut)
    )
}

/// Valeur JSON à envoyer depuis la saisie (champ texte ou case).
pub fn valeur_saisie(p: &ParametreDto, texte: &str, coche: bool) -> Result<Value, String> {
    match p.type_param.as_str() {
        "booleen" => Ok(json!(coche)),
        "heure" => {
            let t = texte.trim();
            chrono::NaiveTime::parse_from_str(t, "%H:%M")
                .map(|_| json!(t))
                .map_err(|_| format!("{} : indiquez une heure.", p.libelle))
        }
        _ => {
            let n: i64 = if en_euros(p) {
                centimes(texte)
                    .ok_or_else(|| format!("{} : indiquez un montant en euros.", p.libelle))?
            } else {
                texte
                    .trim()
                    .parse()
                    .map_err(|_| format!("{} : indiquez un nombre entier.", p.libelle))?
            };
            if p.min.is_some_and(|m| n < m) || p.max.is_some_and(|m| n > m) {
                return Err(format!("{} : valeur hors limites.", p.libelle));
            }
            Ok(json!(n))
        }
    }
}

pub fn options_cadre() -> Vec<(String, String)> {
    options(&[
        ("eple", "Établissement public (code de l'éducation)"),
        (
            "prive_sous_contrat",
            "Privé sous contrat (règlement intérieur)",
        ),
        ("prive_hors_contrat", "Privé hors contrat"),
        ("premier_degre", "Premier degré"),
    ])
}

/// Saisie du profil disciplinaire ; les bornes sont celles que le serveur impose.
pub fn preparer_discipline(
    cadre: &str,
    defense: &str,
    jours_mode: &str,
    convocation: &str,
    alerte: &str,
    conseil: bool,
    recours: bool,
) -> Result<ProfilDisciplineDto, String> {
    let entier = |t: &str, min: i16, max: i16, quoi: &str| {
        t.trim()
            .parse::<i16>()
            .ok()
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| format!("{quoi} : un nombre de {min} à {max}."))
    };
    Ok(ProfilDisciplineDto {
        cadre: cadre.to_string(),
        delai_defense_jours: entier(defense, 2, 15, "Délai de défense")?,
        jours_mode: jours_mode.to_string(),
        delai_convocation_jours: entier(convocation, 5, 60, "Délai de convocation")?,
        // Le public n'a pas de conseil consultatif.
        conseil_consultatif: conseil && cadre != "eple",
        recours_interne: recours,
        exclusion_cours_alerte_minutes: entier(alerte, 5, 30, "Alerte de non-arrivée")?,
    })
}

pub fn preparer_dpo(nom: &str, contact: &str) -> Result<(String, String), String> {
    let (nom, contact) = (nom.trim(), contact.trim());
    if nom.is_empty() {
        return Err("Indiquez le nom du délégué (ou de l'organisme).".into());
    }
    if contact.chars().count() < 3 {
        return Err("Indiquez comment le joindre (courriel ou téléphone).".into());
    }
    Ok((nom.to_string(), contact.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(type_param: &str) -> ParametreDto {
        ParametreDto {
            cle: "edt.x".into(),
            libelle: "X".into(),
            type_param: type_param.into(),
            min: Some(0),
            max: Some(15),
            defaut: json!(2),
            valeur: json!(2),
            personnalise: false,
            version: 0,
            modifie_le: None,
        }
    }

    #[test]
    fn chaque_groupe_a_un_nom_et_la_recherche_ignore_les_accents() {
        for cle in [
            "restauration.x",
            "cdi.x",
            "finances.x",
            "paiements.x",
            "comptabilite.x",
            "pilotage.x",
            "notifications.x",
            "echanges.x",
        ] {
            assert_ne!(rubrique(cle), "Autres", "{cle}");
        }
        assert!(correspond(
            "reserver RESTAUR",
            "restauration.x",
            "Rappeler de réserver les repas"
        ));
        assert!(!correspond("internat", "cdi.x", "Prêts"));
        assert!(correspond("  ", "cdi.x", "Prêts"));
    }

    #[test]
    fn fiche_jamais_saisie_propose_la_semaine_habituelle() {
        let s = SaisieFiche::depuis(None);
        assert_eq!(semaine_des_cases(s.semaine), semaine_par_defaut());
    }

    #[test]
    fn fiche_sans_nom_ou_sans_jour_est_refusee() {
        let mut s = SaisieFiche::depuis(None);
        assert!(preparer_fiche(&s, None).is_err());
        s.nom_officiel = "Lycée".into();
        s.semaine = [(false, false); 7];
        assert!(preparer_fiche(&s, None).is_err());
    }

    #[test]
    fn contrat_oublie_hors_prive_sous_contrat_et_samedi_matin_garde() {
        let mut s = SaisieFiche::depuis(None);
        s.nom_officiel = " Lycée ".into();
        s.contrat_type = "association".into();
        s.semaine[5] = (true, false);
        let e = preparer_fiche(&s, None).unwrap();
        assert_eq!(e.nom_officiel, "Lycée");
        assert_eq!(e.contrat_type, None);
        assert_eq!(e.jours_ouvres.unwrap()["sam"], vec!["matin".to_string()]);
        assert_eq!(e.version_attendue, None);
    }

    #[test]
    fn profil_discipline_borne_et_sans_conseil_consultatif_dans_le_public() {
        let p = preparer_discipline("eple", "2", "ouvrables", "5", "10", true, false).unwrap();
        assert!(!p.conseil_consultatif);
        assert!(preparer_discipline("eple", "1", "ouvrables", "5", "10", false, false).is_err());
    }

    #[test]
    fn valeurs_de_parametre_bornees_et_typees() {
        assert_eq!(valeur_saisie(&param("entier"), " 3 ", false), Ok(json!(3)));
        assert!(valeur_saisie(&param("entier"), "16", false).is_err());
        assert!(valeur_saisie(&param("heure"), "25:00", false).is_err());
        assert_eq!(valeur_saisie(&param("booleen"), "", true), Ok(json!(true)));
    }

    #[test]
    fn montants_saisis_en_euros() {
        assert_eq!(super::centimes("150"), Some(15_000));
        assert_eq!(super::centimes("149,5"), Some(14_950));
        assert_eq!(super::centimes("-1"), None);
        assert_eq!(super::centimes("1,234"), None);
        assert_eq!(super::euros(14_950), "149,50");
        assert_eq!(super::euros(15_000), "150");
    }
}
