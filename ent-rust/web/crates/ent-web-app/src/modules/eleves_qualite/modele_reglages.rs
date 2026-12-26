//! Logique d'écran pure des réglages des champs de la fiche (ELV-26) : libellés et calcul de ce qui
//! change. Les bornes (ce qui peut être ouvert à la famille, quelle source peut faire foi…) sont
//! celles du serveur, dont le message s'affiche en cas de refus.

use ent_types::propositions::{ChampParametreDto, ModifierChampBody};

pub const SAISIES_FAMILLE: [(&str, &str); 3] = [
    ("non", "La famille ne peut rien"),
    ("proposer", "La famille propose, le secrétariat décide"),
    ("modifier", "La famille modifie"),
];

pub const SOURCES_FOI: [(&str, &str); 5] = [
    ("scolia", "L'établissement (ScolIA)"),
    ("siecle", "SIECLE"),
    ("onde", "ONDE"),
    ("reprise", "Reprise de l'ancien logiciel"),
    ("famille", "La famille"),
];

pub const MODIFICATIONS: [(&str, &str); 3] = [
    ("libre", "Le secrétariat modifie directement"),
    ("par_proposition", "Par proposition seulement"),
    ("interdite", "Interdite : corriger dans la source"),
];

pub const MOMENTS: [(&str, &str); 4] = [
    ("creation", "À la création"),
    ("inscription", "À l'inscription"),
    ("export_bee", "Pour l'export BEE"),
    ("export_gar", "Pour l'export GAR"),
];

pub const SOURCES_AUTO: [(&str, &str); 3] = [
    ("import", "Import"),
    ("educonnect", "ÉduConnect"),
    ("systeme", "Système"),
];

/// Ce que l'écran a saisi pour un champ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaisieReglage {
    pub visible: bool,
    pub obligatoire_a: Vec<String>,
    pub saisie_famille: String,
    pub source: String,
    pub modification: String,
    pub verrouille: bool,
}

/// Seules les valeurs qui diffèrent sont envoyées ; `None` s'il n'y a rien à envoyer.
pub fn changements(avant: &ChampParametreDto, s: &SaisieReglage) -> Option<ModifierChampBody> {
    let mut obligatoire = s.obligatoire_a.clone();
    let mut actuel = avant.obligatoire_a.clone();
    obligatoire.sort();
    actuel.sort();
    let texte = |a: &str, b: &str| (a != b).then(|| b.to_string());
    let b = ModifierChampBody {
        visible: (avant.visible != s.visible).then_some(s.visible),
        obligatoire_a: (obligatoire != actuel).then(|| s.obligatoire_a.clone()),
        saisie_famille: texte(&avant.saisie_famille, &s.saisie_famille),
        source_qui_fait_foi: texte(&avant.source_qui_fait_foi, &s.source),
        modification_locale: texte(&avant.modification_locale, &s.modification),
        verrouille: (avant.verrouille != s.verrouille).then_some(s.verrouille),
    };
    (b != ModifierChampBody::default()).then_some(b)
}

/// Règles automatiques à activer ou retirer : (source, active).
pub fn regles_a_changer(avant: &[String], voulues: &[String]) -> Vec<(String, bool)> {
    SOURCES_AUTO
        .iter()
        .filter_map(|(c, _)| {
            let etait = avant.iter().any(|x| x == c);
            let veut = voulues.iter().any(|x| x == c);
            (etait != veut).then(|| (c.to_string(), veut))
        })
        .collect()
}

pub fn libelle_profil(profil: Option<&str>, proposes: &[(String, String)]) -> String {
    match profil {
        None => "Aucun profil appliqué : réglages par défaut.".into(),
        Some("personnalise") => "Réglages personnalisés.".into(),
        Some(p) => {
            let l = proposes
                .iter()
                .find(|(c, _)| c == p)
                .map_or(p, |(_, l)| l.as_str());
            format!("Profil appliqué : {l}.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn champ() -> ChampParametreDto {
        ChampParametreDto {
            code: "nom_usage".into(),
            libelle: "Nom d'usage".into(),
            visible: true,
            obligatoire_a: vec!["creation".into()],
            saisie_famille: "non".into(),
            source_qui_fait_foi: "scolia".into(),
            modification_locale: "libre".into(),
            verrouille: false,
            regle: false,
            regles_auto: vec!["import".into()],
        }
    }

    #[test]
    fn seul_ce_qui_change_est_envoye() {
        let c = champ();
        let mut s = SaisieReglage {
            visible: true,
            obligatoire_a: vec!["creation".into()],
            saisie_famille: "non".into(),
            source: "scolia".into(),
            modification: "libre".into(),
            verrouille: false,
        };
        assert!(changements(&c, &s).is_none());
        s.saisie_famille = "proposer".into();
        let b = changements(&c, &s).unwrap();
        assert_eq!(b.saisie_famille.as_deref(), Some("proposer"));
        assert_eq!(b.visible, None);
        assert_eq!(
            regles_a_changer(&c.regles_auto, &["systeme".into()]),
            vec![("import".to_string(), false), ("systeme".to_string(), true)]
        );
    }
}
