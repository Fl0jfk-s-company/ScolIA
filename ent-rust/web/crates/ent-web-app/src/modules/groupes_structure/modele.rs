//! Logique d'écran pure des groupes (sans Leptos ni réseau), testée en natif. Le serveur décide de tout (droits,
//! composition, effet d'une fermeture) ; ces fonctions préparent libellés, filtres et saisies.

use chrono::NaiveDate;
use ent_types::structure_groupes::{GroupeDto, GroupeFermeDto};
use ent_web_ui::TonEtat;

pub type ErreurChamp = (&'static str, String);

/// Valeurs fermées du serveur (`ent-db::structure_groupes::NATURES`), avec leur libellé.
pub const NATURES: [(&str, &str); 4] = [
    ("enseignement", "Enseignement"),
    ("dispositif", "Dispositif"),
    ("activite", "Activité"),
    ("liste", "Liste"),
];

pub fn libelle_nature(code: &str) -> &'static str {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Nature inconnue")
}

pub fn groupe_ferme(g: &GroupeDto) -> bool {
    g.ferme_le.is_some()
}

pub fn etat_groupe(g: &GroupeDto) -> (String, TonEtat) {
    match g.ferme_le {
        Some(d) => (
            format!("Fermé le {}", d.format("%d/%m/%Y")),
            TonEtat::Neutre,
        ),
        None => ("Ouvert".to_string(), TonEtat::Ok),
    }
}

/// « 18 élèves », « 18 élèves sur 20 » ; la capacité n'est dite que si elle est fixée.
pub fn libelle_effectif(g: &GroupeDto) -> String {
    let n = format!(
        "{} élève{}",
        g.effectif,
        if g.effectif > 1 { "s" } else { "" }
    );
    match g.capacite {
        Some(c) => format!("{n} sur {c}"),
        None => n,
    }
}

/// Vrai si la capacité est atteinte ou dépassée (n'est dit que si elle est fixée).
pub fn capacite_atteinte(g: &GroupeDto) -> bool {
    g.capacite
        .is_some_and(|c| c > 0 && g.effectif >= i64::from(c))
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

/// Filtre local sur code et libellé, trié par code.
pub fn filtrer_groupes(
    groupes: &[GroupeDto],
    texte: &str,
    a_verifier_seulement: bool,
) -> Vec<GroupeDto> {
    let t = sans_accent(texte.trim());
    let mut v: Vec<GroupeDto> = groupes
        .iter()
        .filter(|g| !a_verifier_seulement || g.nature_a_verifier)
        .filter(|g| {
            t.is_empty()
                || sans_accent(&g.code).contains(&t)
                || sans_accent(&g.libelle).contains(&t)
        })
        .cloned()
        .collect();
    v.sort_by_key(|g| sans_accent(&g.code));
    v
}

pub fn resume_groupes(affiches: usize, total: usize) -> String {
    match (affiches, total) {
        (0, _) => "Aucun groupe.".to_string(),
        (a, t) if a == t => format!("{a} groupe{}.", if a > 1 { "s" } else { "" }),
        (a, t) => format!(
            "{a} groupe{} affiché{} sur {t}.",
            if a > 1 { "s" } else { "" },
            if a > 1 { "s" } else { "" }
        ),
    }
}

/// Date de fermeture (dernier jour inclus) : facultative (le serveur prend aujourd'hui), jamais avant l'ouverture.
pub fn composer_fermeture(
    saisie: &str,
    ouvert_le: NaiveDate,
) -> Result<Option<NaiveDate>, Vec<ErreurChamp>> {
    let t = saisie.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let d = NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map_err(|_| vec![("gf-date", "La date n'est pas valide.".to_string())])?;
    if d < ouvert_le {
        return Err(vec![(
            "gf-date",
            format!(
                "Le groupe est ouvert depuis le {} : la fermeture ne peut pas être antérieure.",
                ouvert_le.format("%d/%m/%Y")
            ),
        )]);
    }
    Ok(Some(d))
}

/// Ce que la fermeture touche, en nombres seulement (aucun nom d'élève ni identifiant).
pub fn phrase_apercu(a: &GroupeFermeDto) -> Vec<String> {
    let mut v = Vec::new();
    let pluriel = |n: i64| if n > 1 { "s" } else { "" };
    if a.membres_clos > 0 {
        v.push(format!(
            "{} appartenance{} d'élève{} close{}.",
            a.membres_clos,
            pluriel(a.membres_clos),
            pluriel(a.membres_clos),
            pluriel(a.membres_clos)
        ));
    }
    if a.affectations_futures_annulees > 0 {
        v.push(format!(
            "{} affectation{} future{} annulée{}.",
            a.affectations_futures_annulees,
            pluriel(a.affectations_futures_annulees),
            pluriel(a.affectations_futures_annulees),
            pluriel(a.affectations_futures_annulees)
        ));
    }
    if a.responsables_clos > 0 {
        v.push(format!(
            "{} responsable{} du groupe déchargé{}.",
            a.responsables_clos,
            pluriel(a.responsables_clos),
            pluriel(a.responsables_clos)
        ));
    }
    if !a.cours_fermes.is_empty() {
        let n = a.cours_fermes.len() as i64;
        v.push(format!("{n} cours fermé{} avec le groupe.", pluriel(n)));
    }
    if a.creneaux_touches > 0 {
        let n = a.creneaux_touches;
        v.push(format!(
            "{n} créneau{} d'emploi du temps à reprendre.",
            if n > 1 { "x" } else { "" }
        ));
    }
    if v.is_empty() {
        v.push("La fermeture ne touche rien d'autre que le groupe.".to_string());
    }
    v
}

pub fn message_fermeture(a: &GroupeFermeDto) -> String {
    match a.creneaux_touches {
        0 => "Groupe fermé.".to_string(),
        n => format!(
            "Groupe fermé. {n} créneau(x) d'emploi du temps le visent encore : à reprendre."
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn groupe(code: &str, libelle: &str) -> GroupeDto {
        GroupeDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            code: code.into(),
            libelle: libelle.into(),
            nature: "enseignement".into(),
            nature_a_verifier: false,
            offre_id: None,
            capacite: None,
            capacite_bloquante: false,
            ouvre_droits: true,
            ouvert_le: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            ferme_le: None,
            classes: vec![],
            effectif: 0,
        }
    }

    fn ferme() -> GroupeFermeDto {
        GroupeFermeDto {
            groupe: groupe("G", "G"),
            membres_clos: 0,
            affectations_futures_annulees: 0,
            responsables_clos: 0,
            cours_fermes: vec![],
            creneaux_touches: 0,
        }
    }

    #[test]
    fn les_natures_couvrent_les_valeurs_du_serveur() {
        assert_eq!(libelle_nature("activite"), "Activité");
        assert_eq!(libelle_nature("?"), "Nature inconnue");
        assert_eq!(NATURES.len(), 4);
    }

    #[test]
    fn l_effectif_dit_la_capacite_seulement_si_fixee() {
        let mut g = groupe("LV2", "Espagnol");
        g.effectif = 1;
        assert_eq!(libelle_effectif(&g), "1 élève");
        g.effectif = 20;
        g.capacite = Some(20);
        assert_eq!(libelle_effectif(&g), "20 élèves sur 20");
        assert!(capacite_atteinte(&g));
        g.capacite = None;
        assert!(!capacite_atteinte(&g));
    }

    #[test]
    fn l_etat_dit_la_date_de_fermeture() {
        let mut g = groupe("A", "A");
        assert_eq!(etat_groupe(&g).0, "Ouvert");
        g.ferme_le = NaiveDate::from_ymd_opt(2027, 2, 3);
        assert_eq!(etat_groupe(&g).0, "Fermé le 03/02/2027");
        assert!(groupe_ferme(&g));
    }

    #[test]
    fn le_filtre_ignore_accents_et_trie_par_code() {
        let tout = vec![groupe("B2", "Éveil"), groupe("A1", "Latin")];
        assert_eq!(filtrer_groupes(&tout, "eveil", false).len(), 1);
        assert_eq!(filtrer_groupes(&tout, "", false)[0].code, "A1");
        let mut v = groupe("C", "C");
        v.nature_a_verifier = true;
        assert_eq!(filtrer_groupes(&[v, groupe("D", "D")], "", true).len(), 1);
    }

    #[test]
    fn la_date_de_fermeture_est_facultative_mais_jamais_anterieure_a_l_ouverture() {
        let ouvert = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        assert_eq!(composer_fermeture("  ", ouvert).unwrap(), None);
        assert!(composer_fermeture("01/10/2026", ouvert).is_err());
        assert!(composer_fermeture("2026-08-31", ouvert).is_err());
        assert_eq!(
            composer_fermeture("2026-10-01", ouvert).unwrap(),
            NaiveDate::from_ymd_opt(2026, 10, 1)
        );
    }

    #[test]
    fn l_apercu_ne_dit_que_des_nombres() {
        assert_eq!(
            phrase_apercu(&ferme()),
            vec!["La fermeture ne touche rien d'autre que le groupe."]
        );
        let a = GroupeFermeDto {
            membres_clos: 12,
            affectations_futures_annulees: 1,
            cours_fermes: vec![Uuid::nil(), Uuid::nil()],
            creneaux_touches: 3,
            ..ferme()
        };
        let p = phrase_apercu(&a);
        assert_eq!(p.len(), 4);
        assert!(p[0].starts_with("12 appartenances"));
        assert!(p[1].starts_with("1 affectation future annulée"));
        assert!(p[2].starts_with("2 cours fermés"));
        assert!(p[3].starts_with("3 créneaux"));
        assert!(message_fermeture(&a).contains('3'));
    }
}
