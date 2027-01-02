//! Logique d'écran pure des périodisations (sans Leptos ni réseau), testée en natif. Le serveur décide de tout (droits,
//! couverture sans trou, période commencée) ; ces fonctions préparent libellés, saisies et phrases du contrôle.

use chrono::NaiveDate;
use ent_types::referentiel_admin::NiveauDto;
use ent_types::structure_periodes::{
    CibleSaisieDto, ControlePeriodisationDto, PeriodeModifDto, PeriodeStructureDto,
    PeriodisationDto, PeriodisationSaisieDto,
};
use uuid::Uuid;

pub type ErreurChamp = (&'static str, String);

/// Modèles de découpe proposés par le serveur (`modele_periodes`), avec leur libellé.
pub const MODELES: [(&str, &str); 2] = [
    ("trimestres", "Trimestres (3)"),
    ("semestres", "Semestres (2)"),
];

/// Usages (`ent-db::structure_periodes::USAGES`).
pub const USAGES: [(&str, &str); 2] = [
    ("evaluation", "Évaluation (notes, bulletins)"),
    ("autre", "Autre usage"),
];

pub fn libelle_kind(kind: &str) -> &'static str {
    match kind {
        "trimestre" => "Trimestre",
        "semestre" => "Semestre",
        "periode" => "Période libre",
        _ => "Type inconnu",
    }
}

pub fn libelle_usage(usage: &str) -> &'static str {
    USAGES
        .iter()
        .find(|(c, _)| *c == usage)
        .map(|(_, l)| *l)
        .unwrap_or("Usage inconnu")
}

pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « du 01/09/2026 au 30/11/2026 ».
pub fn libelle_intervalle(p: &PeriodeStructureDto) -> String {
    format!(
        "du {} au {}",
        date_courte(p.date_debut),
        date_courte(p.date_fin)
    )
}

/// Dernier jour de saisie des notes : la date d'arrêt, à défaut la fin de la période.
pub fn libelle_arret(p: &PeriodeStructureDto) -> String {
    match p.date_arret_notes {
        Some(d) => date_courte(d),
        None => format!("{} (fin de période)", date_courte(p.date_fin)),
    }
}

/// Périodes dans l'ordre du serveur (`ordre`, puis début).
pub fn periodes_triees(p: &PeriodisationDto) -> Vec<PeriodeStructureDto> {
    let mut v = p.periodes.clone();
    v.sort_by_key(|x| (x.ordre, x.date_debut));
    v
}

/// Ce à quoi la périodisation s'applique : « Par défaut », niveaux nommés, nombres de MEF et de classes.
pub fn libelle_cibles(p: &PeriodisationDto, niveaux: &[NiveauDto]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if p.cibles.iter().any(|c| c.defaut) {
        parts.push("Par défaut (tout l'établissement)".to_string());
    }
    let noms: Vec<String> = p
        .cibles
        .iter()
        .filter_map(|c| c.niveau_id)
        .map(|id| {
            niveaux
                .iter()
                .find(|n| n.id == id)
                .map(|n| n.libelle.clone())
                .unwrap_or_else(|| "Niveau inconnu".to_string())
        })
        .collect();
    if !noms.is_empty() {
        parts.push(noms.join(", "));
    }
    let mef = p.cibles.iter().filter(|c| c.mef_id.is_some()).count();
    if mef > 0 {
        parts.push(format!("{mef} MEF"));
    }
    let classes = p.cibles.iter().filter(|c| c.classe_id.is_some()).count();
    if classes > 0 {
        parts.push(format!(
            "{classes} classe{}",
            if classes > 1 { "s" } else { "" }
        ));
    }
    if parts.is_empty() {
        "Aucune cible : ne s'applique à personne".to_string()
    } else {
        parts.join(" · ")
    }
}

/// Création : un modèle (trimestres ou semestres) et des cibles. Les périodes se règlent ensuite une à une.
/// Nouvelles cibles d'une périodisation : le défaut et les niveaux choisis ; les cibles par MEF ou par classe, qui ne
/// se règlent pas ici, sont gardées.
pub fn composer_cibles(
    p: &PeriodisationDto,
    par_defaut: bool,
    niveaux: &[Uuid],
) -> Vec<CibleSaisieDto> {
    let mut cibles: Vec<CibleSaisieDto> = p
        .cibles
        .iter()
        .filter(|c| c.mef_id.is_some() || c.classe_id.is_some())
        .map(|c| CibleSaisieDto {
            niveau_id: None,
            mef_id: c.mef_id,
            classe_id: c.classe_id,
            defaut: false,
        })
        .collect();
    if par_defaut {
        cibles.push(CibleSaisieDto {
            defaut: true,
            ..Default::default()
        });
    }
    cibles.extend(niveaux.iter().map(|n| CibleSaisieDto {
        niveau_id: Some(*n),
        ..Default::default()
    }));
    cibles
}

pub fn composer_creation(
    code: &str,
    libelle: &str,
    usage: &str,
    modele: &str,
    par_defaut: bool,
    niveaux: &[Uuid],
) -> Result<PeriodisationSaisieDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let code = code.trim();
    let libelle = libelle.trim();
    if code.is_empty() {
        erreurs.push(("pe-code", "Le code est obligatoire.".to_string()));
    } else if code.chars().count() > 40 {
        erreurs.push(("pe-code", "Le code est limité à 40 caractères.".to_string()));
    }
    if libelle.is_empty() {
        erreurs.push(("pe-libelle", "Le libellé est obligatoire.".to_string()));
    }
    if !MODELES.iter().any(|(c, _)| *c == modele) {
        erreurs.push(("pe-modele", "Choisissez un découpage.".to_string()));
    }
    if !USAGES.iter().any(|(c, _)| *c == usage) {
        erreurs.push(("pe-usage", "Choisissez un usage.".to_string()));
    }
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    let mut cibles: Vec<CibleSaisieDto> = Vec::new();
    if par_defaut {
        cibles.push(CibleSaisieDto {
            defaut: true,
            ..Default::default()
        });
    }
    cibles.extend(niveaux.iter().map(|n| CibleSaisieDto {
        niveau_id: Some(*n),
        ..Default::default()
    }));
    Ok(PeriodisationSaisieDto {
        code: code.to_string(),
        libelle: libelle.to_string(),
        usage: usage.to_string(),
        modele: Some(modele.to_string()),
        periodes: None,
        cibles,
    })
}

fn date_facultative(
    s: &str,
    champ: &'static str,
    nom: &str,
) -> Result<Option<NaiveDate>, ErreurChamp> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| (champ, format!("{nom} : la date n'est pas valide.")))
}

/// Modification d'une période : seuls les champs changés partent ; vider l'arrêt des notes ou la date du
/// conseil les efface. `None` si rien n'a changé.
#[allow(clippy::too_many_arguments)]
pub fn composer_modif_periode(
    actuelle: &PeriodeStructureDto,
    libelle: &str,
    debut: &str,
    fin: &str,
    arret: &str,
    conseil: &str,
    ajuster_voisines: bool,
) -> Result<Option<PeriodeModifDto>, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let libelle = libelle.trim();
    if libelle.is_empty() {
        erreurs.push(("pm-libelle", "Le libellé est obligatoire.".to_string()));
    }
    let d = date_facultative(debut, "pm-debut", "Début").unwrap_or_else(|e| {
        erreurs.push(e);
        None
    });
    let f = date_facultative(fin, "pm-fin", "Fin").unwrap_or_else(|e| {
        erreurs.push(e);
        None
    });
    let a = date_facultative(arret, "pm-arret", "Arrêt des notes").unwrap_or_else(|e| {
        erreurs.push(e);
        None
    });
    let c = date_facultative(conseil, "pm-conseil", "Conseil").unwrap_or_else(|e| {
        erreurs.push(e);
        None
    });
    if d.is_none() && erreurs.iter().all(|(k, _)| *k != "pm-debut") {
        erreurs.push(("pm-debut", "La date de début est obligatoire.".to_string()));
    }
    if f.is_none() && erreurs.iter().all(|(k, _)| *k != "pm-fin") {
        erreurs.push(("pm-fin", "La date de fin est obligatoire.".to_string()));
    }
    if let (Some(d), Some(f)) = (d, f) {
        if f < d {
            erreurs.push((
                "pm-fin",
                "La fin ne peut pas précéder le début.".to_string(),
            ));
        }
        if let Some(a) = a {
            if a < d {
                erreurs.push((
                    "pm-arret",
                    "L'arrêt des notes ne peut pas précéder le début de la période.".to_string(),
                ));
            }
        }
    }
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    let (d, f) = (d.expect("vérifié"), f.expect("vérifié"));
    let modif = PeriodeModifDto {
        libelle: (libelle != actuelle.libelle).then(|| libelle.to_string()),
        date_debut: (d != actuelle.date_debut).then_some(d),
        date_fin: (f != actuelle.date_fin).then_some(f),
        date_arret_notes: (a != actuelle.date_arret_notes).then_some(a),
        date_conseil: (c != actuelle.date_conseil).then_some(c),
        ajuster_voisines,
    };
    let rien = modif.libelle.is_none()
        && modif.date_debut.is_none()
        && modif.date_fin.is_none()
        && modif.date_arret_notes.is_none()
        && modif.date_conseil.is_none();
    Ok(if rien { None } else { Some(modif) })
}

/// Phrases du contrôle de l'année (une par anomalie) ; vide si tout est en ordre.
pub fn phrases_controle(c: &ControlePeriodisationDto) -> Vec<String> {
    let mut v = Vec::new();
    let n = c.classes_sans_periodisation.len();
    if n > 0 {
        let codes: Vec<&str> = c
            .classes_sans_periodisation
            .iter()
            .take(8)
            .map(|x| x.code.as_str())
            .collect();
        let suite = if n > 8 { ", …" } else { "" };
        v.push(format!(
            "{n} classe{} sans périodisation d'évaluation : {}{suite}.",
            if n > 1 { "s" } else { "" },
            codes.join(", ")
        ));
    }
    for p in &c.periodisations_incompletes {
        v.push(format!(
            "Périodisation {} incomplète : {}",
            p.code, p.raison
        ));
    }
    let s = c.periodisations_sans_cible.len();
    if s > 0 {
        v.push(format!(
            "{s} périodisation{} d'évaluation sans cible : elle{} ne s'applique à personne.",
            if s > 1 { "s" } else { "" },
            if s > 1 { "s" } else { "" }
        ));
    }
    v
}

pub fn resume_periodisations(n: usize) -> String {
    match n {
        0 => "Aucune périodisation.".to_string(),
        1 => "1 périodisation.".to_string(),
        n => format!("{n} périodisations."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::structure_periodes::{
        CiblePeriodisationDto, ClasseSansPeriodisationDto, PeriodisationIncompleteDto,
    };

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn periode() -> PeriodeStructureDto {
        PeriodeStructureDto {
            id: Uuid::nil(),
            periodisation_id: Uuid::nil(),
            code: "T1".into(),
            libelle: "Trimestre 1".into(),
            kind: "trimestre".into(),
            ordre: 1,
            date_debut: d(9, 1),
            date_fin: d(11, 30),
            date_arret_notes: None,
            date_conseil: None,
        }
    }

    fn periodisation() -> PeriodisationDto {
        PeriodisationDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            code: "TRI".into(),
            libelle: "Trimestres".into(),
            usage: "evaluation".into(),
            origine: "manuelle".into(),
            archivee: false,
            cibles: vec![],
            periodes: vec![],
        }
    }

    fn cible() -> CiblePeriodisationDto {
        CiblePeriodisationDto {
            id: Uuid::nil(),
            niveau_id: None,
            mef_id: None,
            classe_id: None,
            defaut: false,
        }
    }

    #[test]
    fn les_libelles_couvrent_les_valeurs_du_serveur() {
        assert_eq!(libelle_kind("semestre"), "Semestre");
        assert_eq!(libelle_kind("?"), "Type inconnu");
        assert_eq!(libelle_usage("autre"), "Autre usage");
        assert_eq!(libelle_usage("?"), "Usage inconnu");
    }

    #[test]
    fn l_arret_des_notes_tombe_sur_la_fin_de_periode_par_defaut() {
        let mut p = periode();
        assert_eq!(libelle_intervalle(&p), "du 01/09/2026 au 30/11/2026");
        assert_eq!(libelle_arret(&p), "30/11/2026 (fin de période)");
        p.date_arret_notes = Some(d(11, 20));
        assert_eq!(libelle_arret(&p), "20/11/2026");
    }

    #[test]
    fn les_cibles_sont_dites_en_clair() {
        let niveau = NiveauDto {
            id: Uuid::from_u128(1),
            code: "6E".into(),
            libelle: "Sixième".into(),
            libelle_court: None,
            ordre: 1,
            cycle: None,
            source: "x".into(),
            actif: true,
        };
        let mut p = periodisation();
        assert!(libelle_cibles(&p, &[]).starts_with("Aucune cible"));
        p.cibles = vec![
            CiblePeriodisationDto {
                defaut: true,
                ..cible()
            },
            CiblePeriodisationDto {
                niveau_id: Some(niveau.id),
                ..cible()
            },
            CiblePeriodisationDto {
                classe_id: Some(Uuid::nil()),
                ..cible()
            },
            CiblePeriodisationDto {
                classe_id: Some(Uuid::nil()),
                ..cible()
            },
        ];
        assert_eq!(
            libelle_cibles(&p, &[niveau]),
            "Par défaut (tout l'établissement) · Sixième · 2 classes"
        );
    }

    #[test]
    fn la_creation_demande_code_libelle_et_decoupage() {
        let e = composer_creation(" ", "", "evaluation", "", false, &[]).unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["pe-code", "pe-libelle", "pe-modele"]);
        let n = Uuid::from_u128(7);
        let s = composer_creation(
            " TRI ",
            " Trimestres ",
            "evaluation",
            "trimestres",
            true,
            &[n],
        )
        .unwrap();
        assert_eq!(s.code, "TRI");
        assert_eq!(s.modele.as_deref(), Some("trimestres"));
        assert!(s.periodes.is_none());
        assert_eq!(s.cibles.len(), 2);
        assert!(s.cibles[0].defaut && s.cibles[1].niveau_id == Some(n));
    }

    #[test]
    fn la_modification_n_envoie_que_ce_qui_change() {
        let p = periode();
        let rien =
            composer_modif_periode(&p, "Trimestre 1", "2026-09-01", "2026-11-30", "", "", true)
                .unwrap();
        assert!(rien.is_none());
        let m =
            composer_modif_periode(&p, "T1", "2026-09-01", "2026-12-04", "2026-12-01", "", true)
                .unwrap()
                .unwrap();
        assert_eq!(m.libelle.as_deref(), Some("T1"));
        assert!(m.date_debut.is_none());
        assert_eq!(m.date_fin, Some(d(12, 4)));
        assert_eq!(m.date_arret_notes, Some(Some(d(12, 1))));
        assert!(m.date_conseil.is_none());
    }

    #[test]
    fn vider_l_arret_l_efface_et_le_corps_le_dit() {
        let mut p = periode();
        p.date_arret_notes = Some(d(11, 20));
        let m =
            composer_modif_periode(&p, "Trimestre 1", "2026-09-01", "2026-11-30", "", "", false)
                .unwrap()
                .unwrap();
        assert_eq!(m.date_arret_notes, Some(None));
        let json = serde_json::to_value(&m).unwrap();
        assert!(json["date_arret_notes"].is_null() && json.get("date_arret_notes").is_some());
        assert!(json.get("date_conseil").is_none() && json.get("libelle").is_none());
        assert_eq!(json["ajuster_voisines"], false);
    }

    #[test]
    fn les_dates_incoherentes_sont_refusees_sur_le_bon_champ() {
        let p = periode();
        let e = composer_modif_periode(&p, "", "2026-12-01", "2026-11-01", "2026-08-01", "x", true)
            .unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert!(champs.contains(&"pm-libelle") && champs.contains(&"pm-fin"));
        assert!(champs.contains(&"pm-arret") && champs.contains(&"pm-conseil"));
        assert!(composer_modif_periode(&p, "T", "", "2026-11-01", "", "", true).is_err());
    }

    #[test]
    fn le_controle_dit_une_phrase_par_anomalie() {
        let ok = ControlePeriodisationDto {
            annee_id: Uuid::nil(),
            classes_sans_periodisation: vec![],
            periodisations_incompletes: vec![],
            periodisations_sans_cible: vec![],
            ok: true,
        };
        assert!(phrases_controle(&ok).is_empty());
        let ko = ControlePeriodisationDto {
            classes_sans_periodisation: vec![ClasseSansPeriodisationDto {
                classe_id: Uuid::nil(),
                code: "6A".into(),
            }],
            periodisations_incompletes: vec![PeriodisationIncompleteDto {
                periodisation_id: Uuid::nil(),
                code: "SEM".into(),
                raison: "trou entre S1 et S2".into(),
            }],
            periodisations_sans_cible: vec![Uuid::nil(), Uuid::nil()],
            ok: false,
            ..ok
        };
        let v = phrases_controle(&ko);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0], "1 classe sans périodisation d'évaluation : 6A.");
        assert!(v[1].contains("SEM") && v[2].starts_with("2 périodisations"));
    }

    #[test]
    fn le_resume_accorde() {
        assert_eq!(resume_periodisations(0), "Aucune périodisation.");
        assert_eq!(resume_periodisations(1), "1 périodisation.");
        assert_eq!(resume_periodisations(3), "3 périodisations.");
    }
}
