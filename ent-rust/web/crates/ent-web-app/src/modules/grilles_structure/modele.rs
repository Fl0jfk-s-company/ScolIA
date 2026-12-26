//! Logique d'écran pure des grilles horaires versionnées (sans Leptos ni réseau), testée en natif. Le serveur décide de
//! tout (date d'effet, version commencée, coupure) ; ces fonctions préparent libellés, saisies et contrôles de forme.

use chrono::{NaiveDate, NaiveTime};
use ent_types::structure_periodes::{
    CibleGrilleDto, CreneauSaisieDto, GrilleModifDto, GrilleSaisieDto, GrilleStructureDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub type ErreurChamp = (&'static str, String);

/// Natures de créneau (`ent-db::structure_grilles::NATURES`), avec leur libellé.
pub const NATURES: [(&str, &str); 4] = [
    ("cours", "Cours"),
    ("recreation", "Récréation"),
    ("pause_meridienne", "Pause méridienne"),
    ("etude", "Étude"),
];

/// Jours ISO (1 = lundi … 7 = dimanche).
pub const JOURS: [(i16, &str); 7] = [
    (1, "lundi"),
    (2, "mardi"),
    (3, "mercredi"),
    (4, "jeudi"),
    (5, "vendredi"),
    (6, "samedi"),
    (7, "dimanche"),
];

pub fn libelle_nature(code: &str) -> &'static str {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Nature inconnue")
}

/// « 08:00 » (les secondes ne s'affichent pas).
pub fn heure_courte(t: NaiveTime) -> String {
    t.format("%H:%M").to_string()
}

/// Lit une heure saisie (« 08:00 » ou « 08:00:00 »).
pub fn lire_heure(s: &str) -> Option<NaiveTime> {
    let t = s.trim();
    NaiveTime::parse_from_str(t, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M:%S"))
        .ok()
}

pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Jours d'application : « Tous les jours » ou « lundi, mardi ».
pub fn libelle_jours(jours: &Option<Vec<i16>>) -> String {
    match jours {
        None => "Tous les jours".to_string(),
        Some(v) if v.is_empty() => "Tous les jours".to_string(),
        Some(v) => {
            let mut v = v.clone();
            v.sort_unstable();
            v.dedup();
            v.iter()
                .map(|j| {
                    JOURS
                        .iter()
                        .find(|(n, _)| n == j)
                        .map(|(_, l)| *l)
                        .unwrap_or("?")
                })
                .collect::<Vec<_>>()
                .join(", ")
        }
    }
}

/// Une version : « À venir », « En vigueur » ou « Terminée » (date du jour fournie, jamais lue ici).
pub fn etat_version(g: &GrilleStructureDto, aujourd_hui: NaiveDate) -> (String, TonEtat) {
    if g.valable_au.is_some_and(|f| f < aujourd_hui) {
        ("Terminée".to_string(), TonEtat::Neutre)
    } else if g.valable_du > aujourd_hui {
        (
            format!("À venir le {}", date_courte(g.valable_du)),
            TonEtat::Info,
        )
    } else {
        ("En vigueur".to_string(), TonEtat::Ok)
    }
}

/// « depuis le 01/09/2026 », « du 01/09/2026 au 31/12/2026 ».
pub fn libelle_validite(g: &GrilleStructureDto) -> String {
    match g.valable_au {
        Some(f) => format!("du {} au {}", date_courte(g.valable_du), date_courte(f)),
        None => format!("depuis le {}", date_courte(g.valable_du)),
    }
}

/// Une version peut être remplacée ou supprimée tant qu'elle n'a pas commencé (le serveur le contrôle aussi).
pub fn modifiable(g: &GrilleStructureDto) -> bool {
    !g.commencee
}

/// Versions groupées par code de grille : codes triés, versions de la plus récente à la plus ancienne.
pub fn grouper_versions(grilles: &[GrilleStructureDto]) -> Vec<(String, Vec<GrilleStructureDto>)> {
    let mut codes: Vec<String> = grilles.iter().map(|g| g.code.clone()).collect();
    codes.sort();
    codes.dedup();
    codes
        .into_iter()
        .map(|c| {
            let mut v: Vec<GrilleStructureDto> =
                grilles.iter().filter(|g| g.code == c).cloned().collect();
            v.sort_by_key(|g| std::cmp::Reverse(g.valable_du));
            (c, v)
        })
        .collect()
}

pub fn resume_grilles(n: usize) -> String {
    match n {
        0 => "Aucune grille.".to_string(),
        1 => "1 grille.".to_string(),
        n => format!("{n} grilles."),
    }
}

/// Une ligne de l'éditeur de créneaux (texte brut, validé à l'envoi).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LigneCreneau {
    pub code: String,
    pub libelle: String,
    pub debut: String,
    pub fin: String,
    pub nature: String,
}

impl LigneCreneau {
    /// Créneau ajouté après un autre : il commence à la fin du précédent et dure la séance réglée par
    /// l'établissement. Sans heure de fin lisible, la ligne reste vide.
    pub fn a_la_suite(fin_precedente: &str, duree_min: i64) -> Self {
        let mut ligne = Self::vide();
        if let Some(debut) = lire_heure(fin_precedente) {
            let (fin, jour_suivant) =
                debut.overflowing_add_signed(chrono::Duration::minutes(duree_min));
            if jour_suivant == 0 {
                ligne.debut = heure_courte(debut);
                ligne.fin = heure_courte(fin);
            }
        }
        ligne
    }

    pub fn vide() -> Self {
        Self {
            nature: "cours".to_string(),
            ..Default::default()
        }
    }
}

/// Lignes d'une version existante, pour préremplir une nouvelle version ou un remplacement.
pub fn lignes_de(g: &GrilleStructureDto) -> Vec<LigneCreneau> {
    let mut c = g.creneaux.clone();
    c.sort_by_key(|x| (x.ordre, x.heure_debut));
    c.into_iter()
        .map(|x| LigneCreneau {
            code: x.code,
            libelle: x.libelle,
            debut: heure_courte(x.heure_debut),
            fin: heure_courte(x.heure_fin),
            nature: x.nature,
        })
        .collect()
}

/// Créneaux saisis : forme, heures lisibles, début avant fin, aucun chevauchement, au moins un cours.
/// Les erreurs portent le champ de la première ligne fautive (`gc-ligne-N`) ou `gc-creneaux`.
pub fn composer_creneaux(
    lignes: &[LigneCreneau],
) -> Result<Vec<CreneauSaisieDto>, Vec<ErreurChamp>> {
    if lignes.is_empty() {
        return Err(vec![(
            "gc-creneaux",
            "Ajoutez au moins un créneau.".to_string(),
        )]);
    }
    let mut out: Vec<CreneauSaisieDto> = Vec::new();
    let mut erreurs: Vec<ErreurChamp> = Vec::new();
    for l in lignes {
        let (code, libelle) = (l.code.trim(), l.libelle.trim());
        if code.is_empty() || libelle.is_empty() {
            erreurs.push((
                "gc-creneaux",
                "Chaque créneau a un code et un libellé.".to_string(),
            ));
            break;
        }
        let (Some(d), Some(f)) = (lire_heure(&l.debut), lire_heure(&l.fin)) else {
            erreurs.push((
                "gc-creneaux",
                format!("Créneau {code} : les heures ne sont pas valides (format 08:00)."),
            ));
            break;
        };
        if d >= f {
            erreurs.push((
                "gc-creneaux",
                format!("Créneau {code} : le début doit précéder la fin."),
            ));
            break;
        }
        if !NATURES.iter().any(|(c, _)| *c == l.nature) {
            erreurs.push((
                "gc-creneaux",
                format!("Créneau {code} : la nature n'est pas valide."),
            ));
            break;
        }
        if out.iter().any(|c| c.code == code) {
            erreurs.push((
                "gc-creneaux",
                format!("Le code {code} est utilisé deux fois."),
            ));
            break;
        }
        out.push(CreneauSaisieDto {
            code: code.to_string(),
            libelle: libelle.to_string(),
            heure_debut: d,
            heure_fin: f,
            nature: l.nature.clone(),
        });
    }
    if erreurs.is_empty() {
        let mut tries = out.clone();
        tries.sort_by_key(|c| c.heure_debut);
        if let Some(w) = tries.windows(2).find(|w| w[1].heure_debut < w[0].heure_fin) {
            erreurs.push((
                "gc-creneaux",
                format!(
                    "Les créneaux {} et {} se chevauchent.",
                    w[0].code, w[1].code
                ),
            ));
        } else if !tries.iter().any(|c| c.nature == "cours") {
            erreurs.push((
                "gc-creneaux",
                "Au moins un créneau doit être un cours.".to_string(),
            ));
        }
    }
    if erreurs.is_empty() {
        Ok(tries_ordonnes(out))
    } else {
        Err(erreurs)
    }
}

fn tries_ordonnes(mut v: Vec<CreneauSaisieDto>) -> Vec<CreneauSaisieDto> {
    v.sort_by_key(|c| c.heure_debut);
    v
}

/// Cible saisie : site, niveau (identifiants ou vide) et jours cochés. Tout vide = tout l'établissement.
pub fn composer_cible(site: &str, niveau: &str, jours: &[i16]) -> Vec<CibleGrilleDto> {
    let site_id = site.parse::<Uuid>().ok();
    let niveau_id = niveau.parse::<Uuid>().ok();
    let mut j: Vec<i16> = jours.to_vec();
    j.sort_unstable();
    j.dedup();
    let jours = if j.is_empty() || j.len() == 7 {
        None
    } else {
        Some(j)
    };
    if site_id.is_none() && niveau_id.is_none() && jours.is_none() {
        return Vec::new();
    }
    vec![CibleGrilleDto {
        site_id,
        niveau_id,
        jours,
    }]
}

fn coupure_facultative(s: &str) -> Result<Option<NaiveTime>, ErreurChamp> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    lire_heure(t).map(Some).ok_or((
        "gc-coupure",
        "La coupure n'est pas une heure valide (08:00).".to_string(),
    ))
}

fn motif_facultatif(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Nouvelle version d'une grille (`POST /structure/grilles`) : date d'effet aujourd'hui ou plus tard.
#[allow(clippy::too_many_arguments)]
pub fn composer_version(
    code: &str,
    libelle: &str,
    valable_du: &str,
    coupure: &str,
    motif: &str,
    lignes: &[LigneCreneau],
    cibles: Vec<CibleGrilleDto>,
    aujourd_hui: NaiveDate,
) -> Result<GrilleSaisieDto, Vec<ErreurChamp>> {
    let mut erreurs: Vec<ErreurChamp> = Vec::new();
    let code = code.trim();
    if code.is_empty() {
        erreurs.push((
            "gc-code",
            "Le code de la grille est obligatoire.".to_string(),
        ));
    }
    if libelle.trim().is_empty() {
        erreurs.push(("gc-libelle", "Le libellé est obligatoire.".to_string()));
    }
    let date = match NaiveDate::parse_from_str(valable_du.trim(), "%Y-%m-%d") {
        Ok(d) if d >= aujourd_hui => Some(d),
        Ok(_) => {
            erreurs.push((
                "gc-du",
                "La date d'effet ne peut pas être passée : le passé ne se réécrit pas.".to_string(),
            ));
            None
        }
        Err(_) => {
            erreurs.push(("gc-du", "La date d'effet n'est pas valide.".to_string()));
            None
        }
    };
    let coupure = coupure_facultative(coupure).unwrap_or_else(|e| {
        erreurs.push(e);
        None
    });
    let creneaux = composer_creneaux(lignes).unwrap_or_else(|e| {
        erreurs.extend(e);
        Vec::new()
    });
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(GrilleSaisieDto {
        code: code.to_string(),
        libelle: libelle.trim().to_string(),
        valable_du: date.expect("vérifié"),
        coupure_demi_journee: coupure,
        motif: motif_facultatif(motif),
        creneaux,
        cibles,
    })
}

/// Remplacement d'une version qui n'a pas commencé (`PUT /structure/grilles/{id}`).
pub fn composer_remplacement(
    libelle: &str,
    coupure: &str,
    motif: &str,
    lignes: &[LigneCreneau],
    cibles: Vec<CibleGrilleDto>,
) -> Result<GrilleModifDto, Vec<ErreurChamp>> {
    let mut erreurs: Vec<ErreurChamp> = Vec::new();
    if libelle.trim().is_empty() {
        erreurs.push(("gc-libelle", "Le libellé est obligatoire.".to_string()));
    }
    let coupure = coupure_facultative(coupure).unwrap_or_else(|e| {
        erreurs.push(e);
        None
    });
    let creneaux = composer_creneaux(lignes).unwrap_or_else(|e| {
        erreurs.extend(e);
        Vec::new()
    });
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(GrilleModifDto {
        libelle: libelle.trim().to_string(),
        coupure_demi_journee: coupure,
        motif: motif_facultatif(motif),
        creneaux,
        cibles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::structure_periodes::CreneauGrilleStructureDto;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    fn l(code: &str, debut: &str, fin: &str, nature: &str) -> LigneCreneau {
        LigneCreneau {
            code: code.into(),
            libelle: code.into(),
            debut: debut.into(),
            fin: fin.into(),
            nature: nature.into(),
        }
    }

    fn grille(
        code: &str,
        du: NaiveDate,
        au: Option<NaiveDate>,
        commencee: bool,
    ) -> GrilleStructureDto {
        GrilleStructureDto {
            id: Uuid::nil(),
            code: code.into(),
            libelle: code.into(),
            valable_du: du,
            valable_au: au,
            coupure_demi_journee: t(12, 30),
            motif: None,
            origine: "manuelle".into(),
            commencee,
            cibles: vec![],
            creneaux: vec![CreneauGrilleStructureDto {
                id: Uuid::nil(),
                code: "M1".into(),
                libelle: "M1".into(),
                heure_debut: t(8, 0),
                heure_fin: t(8, 55),
                nature: "cours".into(),
                ordre: 1,
            }],
        }
    }

    #[test]
    fn les_heures_se_lisent_avec_ou_sans_secondes() {
        assert_eq!(lire_heure("08:05"), Some(t(8, 5)));
        assert_eq!(lire_heure(" 08:05:00 "), Some(t(8, 5)));
        assert_eq!(lire_heure("8h"), None);
        assert_eq!(heure_courte(t(8, 5)), "08:05");
    }

    #[test]
    fn les_jours_se_disent_en_clair() {
        assert_eq!(libelle_jours(&None), "Tous les jours");
        assert_eq!(libelle_jours(&Some(vec![])), "Tous les jours");
        assert_eq!(libelle_jours(&Some(vec![3, 1, 1])), "lundi, mercredi");
    }

    #[test]
    fn l_etat_d_une_version_suit_la_date_du_jour() {
        let auj = d(10, 1);
        assert_eq!(
            etat_version(&grille("A", d(9, 1), None, true), auj).0,
            "En vigueur"
        );
        assert_eq!(
            etat_version(&grille("A", d(9, 1), Some(d(9, 30)), true), auj).0,
            "Terminée"
        );
        assert_eq!(
            etat_version(&grille("A", d(11, 2), None, false), auj).0,
            "À venir le 02/11/2026"
        );
        assert_eq!(
            libelle_validite(&grille("A", d(9, 1), None, true)),
            "depuis le 01/09/2026"
        );
        assert_eq!(
            libelle_validite(&grille("A", d(9, 1), Some(d(12, 31)), true)),
            "du 01/09/2026 au 31/12/2026"
        );
        assert!(modifiable(&grille("A", d(11, 2), None, false)));
        assert!(!modifiable(&grille("A", d(9, 1), None, true)));
    }

    #[test]
    fn les_versions_se_groupent_par_code_la_plus_recente_d_abord() {
        let g = vec![
            grille("B", d(9, 1), None, true),
            grille("A", d(9, 1), Some(d(12, 31)), true),
            grille("A", d(1, 5), None, false),
        ];
        let v = grouper_versions(&g);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].0, "A");
        assert_eq!(v[0].1[0].valable_du, d(9, 1));
        assert_eq!(v[0].1[1].valable_du, d(1, 5));
        assert_eq!(resume_grilles(2), "2 grilles.");
    }

    #[test]
    fn les_creneaux_sont_controles_et_ordonnes() {
        let ok = composer_creneaux(&[
            l("M2", "09:00", "09:55", "cours"),
            l("M1", "08:00", "08:55", "cours"),
            l("R", "08:55", "09:00", "recreation"),
        ])
        .unwrap();
        assert_eq!(
            ok.iter().map(|c| c.code.as_str()).collect::<Vec<_>>(),
            vec!["M1", "R", "M2"]
        );
        assert!(composer_creneaux(&[]).is_err());
        let chevauche = composer_creneaux(&[
            l("A", "08:00", "09:00", "cours"),
            l("B", "08:30", "09:30", "cours"),
        ]);
        assert!(chevauche.unwrap_err()[0].1.contains("se chevauchent"));
        assert!(composer_creneaux(&[l("A", "09:00", "08:00", "cours")]).is_err());
        assert!(composer_creneaux(&[l("A", "08:00", "x", "cours")]).is_err());
        assert!(composer_creneaux(&[l("A", "08:00", "09:00", "sieste")]).is_err());
        assert!(composer_creneaux(&[
            l("A", "08:00", "09:00", "cours"),
            l("A", "10:00", "11:00", "cours")
        ])
        .is_err());
        assert!(
            composer_creneaux(&[l("A", "08:00", "09:00", "recreation")]).unwrap_err()[0]
                .1
                .contains("cours")
        );
    }

    #[test]
    fn la_cible_vide_veut_dire_tout_l_etablissement() {
        assert!(composer_cible("", "", &[]).is_empty());
        assert!(composer_cible("", "", &[1, 2, 3, 4, 5, 6, 7]).is_empty());
        let c = composer_cible("", "", &[3, 1]);
        assert_eq!(c[0].jours, Some(vec![1, 3]));
        let s = Uuid::from_u128(5);
        assert_eq!(composer_cible(&s.to_string(), "", &[])[0].site_id, Some(s));
    }

    #[test]
    fn la_nouvelle_version_refuse_le_passe_et_garde_la_forme_du_serveur() {
        let lignes = vec![l("M1", "08:00", "08:55", "cours")];
        let auj = d(10, 1);
        let e = composer_version("", "", "2026-09-01", "99", "", &lignes, vec![], auj).unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["gc-code", "gc-libelle", "gc-du", "gc-coupure"]);
        let s = composer_version(
            " PRIMAIRE ",
            " Grille ",
            "2026-10-01",
            "12:30",
            " rentrée ",
            &lignes,
            vec![],
            auj,
        )
        .unwrap();
        assert_eq!(s.code, "PRIMAIRE");
        assert_eq!(s.valable_du, auj);
        assert_eq!(s.coupure_demi_journee, Some(t(12, 30)));
        assert_eq!(s.motif.as_deref(), Some("rentrée"));
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["creneaux"][0]["heure_debut"], "08:00:00");
        assert_eq!(json["valable_du"], "2026-10-01");
    }

    #[test]
    fn le_remplacement_ne_porte_ni_code_ni_date() {
        let lignes = vec![l("M1", "08:00", "08:55", "cours")];
        let m = composer_remplacement("Grille", "", "", &lignes, vec![]).unwrap();
        assert!(m.coupure_demi_journee.is_none() && m.motif.is_none());
        assert!(composer_remplacement(" ", "", "", &lignes, vec![]).is_err());
    }

    #[test]
    fn les_lignes_d_une_version_preremplissent_l_editeur() {
        let g = grille("A", d(9, 1), None, true);
        let lignes = lignes_de(&g);
        assert_eq!(lignes[0], l("M1", "08:00", "08:55", "cours"));
        assert_eq!(LigneCreneau::vide().nature, "cours");
        assert_eq!(libelle_nature("pause_meridienne"), "Pause méridienne");
    }

    #[test]
    fn creneau_a_la_suite_du_precedent() {
        let l = LigneCreneau::a_la_suite("08:55", 55);
        assert_eq!((l.debut.as_str(), l.fin.as_str()), ("08:55", "09:50"));
        assert_eq!(LigneCreneau::a_la_suite("", 55), LigneCreneau::vide());
        assert_eq!(LigneCreneau::a_la_suite("23:30", 55), LigneCreneau::vide());
    }
}
