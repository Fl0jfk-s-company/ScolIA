//! Modèles d'échéances proposés pour une année. **Aucune date nationale** : elles changent chaque année et selon
//! l'académie ; ce qui n'est pas calculable depuis les données de l'établissement est « à saisir ».

/// D'où vient la date d'un jalon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    ASaisir,
    /// Début de l'année + n jours.
    DebutAnnee(i64),
    /// Fin de la période + n jours (un jalon par période).
    FinPeriode(i64),
    /// Dernier conseil de la période + n jours.
    DernierConseil(i64),
    /// Date d'ouverture (ou de clôture) de la campagne de réinscription vers l'année suivante.
    CampagneOuverture,
    CampagneCloture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preuve {
    Aucune,
    ConseilsTousPlanifies,
    CampagneOuverte,
}

pub struct ModeleJalon {
    pub code: &'static str,
    pub libelle: &'static str,
    pub fonction: &'static str,
    pub avance: i32,
    pub source: Source,
    pub lien: &'static str,
    /// Degrés concernés ; vide = tous.
    pub degres: &'static [&'static str],
    pub prive_seulement: bool,
    pub etapes: &'static [&'static str],
    pub preuve: Preuve,
}

impl ModeleJalon {
    /// Un jalon par période (le code porte alors `:code_de_periode`).
    pub fn par_periode(&self) -> bool {
        matches!(
            self.source,
            Source::FinPeriode(_) | Source::DernierConseil(_)
        )
    }
}

const SECOND: &[&str] = &["second", "post_bac"];

#[allow(clippy::too_many_arguments)]
const fn m(
    code: &'static str,
    libelle: &'static str,
    fonction: &'static str,
    source: Source,
    lien: &'static str,
    degres: &'static [&'static str],
    etapes: &'static [&'static str],
    preuve: Preuve,
) -> ModeleJalon {
    ModeleJalon {
        code,
        libelle,
        fonction,
        avance: 14,
        source,
        lien,
        degres,
        prive_seulement: false,
        etapes,
        preuve,
    }
}

use Preuve::Aucune;
use Source::*;

pub const MODELES: &[ModeleJalon] = &[
    m(
        "rentree_preparer",
        "Préparer la rentrée et la bascule d'année",
        "direction",
        DebutAnnee(-45),
        "/web/referentiel/annees",
        &[],
        &[
            "Ouvrir la nouvelle année",
            "Monter les élèves de classe",
            "Créer les classes et les services",
        ],
        Aucune,
    ),
    m(
        "edt_verifier",
        "Vérifier les emplois du temps",
        "direction",
        DebutAnnee(-10),
        "/web/emploi-du-temps",
        &[],
        &[],
        Aucune,
    ),
    m(
        "fiches_rentree",
        "Fiches de rentrée à relancer",
        "secretariat",
        DebutAnnee(21),
        "/web/fiche-rentree/secretariat",
        &[],
        &[],
        Aucune,
    ),
    m(
        "elections_parents",
        "Élections des représentants de parents",
        "direction",
        ASaisir,
        "/web/instances",
        &[],
        &[],
        Aucune,
    ),
    m(
        "instances_premiere",
        "Première réunion des instances",
        "direction",
        ASaisir,
        "/web/instances",
        &[],
        &[],
        Aucune,
    ),
    m(
        "notes_closes",
        "Saisie des notes close",
        "direction",
        FinPeriode(-7),
        "/web/evaluations/fin-de-periode",
        SECOND,
        &[],
        Aucune,
    ),
    m(
        "conseils_planifier",
        "Conseils de classe à planifier",
        "direction",
        FinPeriode(-21),
        "/web/evaluations/pilotage",
        SECOND,
        &[],
        Preuve::ConseilsTousPlanifies,
    ),
    m(
        "bulletins_publier",
        "Bulletins à publier",
        "secretariat",
        DernierConseil(5),
        "/web/evaluations/secretariat",
        SECOND,
        &[],
        Aucune,
    ),
    m(
        "inscriptions_examens",
        "Inscriptions aux examens (DNB, bac, CAP, BTS)",
        "examens",
        ASaisir,
        "/web/examens",
        SECOND,
        &[],
        Aucune,
    ),
    m(
        "amenagements_examens",
        "Aménagements d'examens à déposer",
        "examens",
        ASaisir,
        "/web/amenagements",
        SECOND,
        &[],
        Aucune,
    ),
    m(
        "affelnet",
        "Affelnet : vœux",
        "orientation",
        ASaisir,
        "/web/orientation",
        SECOND,
        &[],
        Aucune,
    ),
    m(
        "parcoursup",
        "Parcoursup : vœux et fiches Avenir",
        "orientation",
        ASaisir,
        "/web/orientation",
        SECOND,
        &[],
        Aucune,
    ),
    m(
        "reinscriptions_ouvrir",
        "Ouvrir les réinscriptions",
        "secretariat",
        CampagneOuverture,
        "/web/inscriptions",
        &[],
        &[],
        Preuve::CampagneOuverte,
    ),
    m(
        "reinscriptions_clore",
        "Clore les réinscriptions",
        "secretariat",
        CampagneCloture,
        "/web/inscriptions",
        &[],
        &[],
        Aucune,
    ),
    m(
        "remontees_rectorat",
        "Remontées au rectorat (constat de rentrée)",
        "secretariat",
        ASaisir,
        "/web/referentiel/structure",
        &[],
        &[],
        Aucune,
    ),
    m(
        "budget_preparer",
        "Budget à préparer",
        "comptabilite",
        ASaisir,
        "/web/comptabilite/suivi",
        &[],
        &[],
        Aucune,
    ),
    m(
        "exercice_cloture",
        "Clôture de l'exercice comptable",
        "comptabilite",
        ASaisir,
        "/web/comptabilite/ecritures",
        &[],
        &[],
        Aucune,
    ),
    ModeleJalon {
        code: "tarifs_annee_suivante",
        libelle: "Tarifs de l'année suivante",
        fonction: "direction",
        avance: 30,
        source: ASaisir,
        lien: "/web/comptabilite/grilles",
        degres: &[],
        prive_seulement: true,
        etapes: &[],
        preuve: Aucune,
    },
];

/// Le modèle d'un code de jalon (`conseils_planifier:T1` désigne `conseils_planifier` et la période `T1`).
pub fn modele(code: &str) -> Option<(&'static ModeleJalon, Option<&str>)> {
    let (base, periode) = match code.split_once(':') {
        Some((b, p)) => (b, Some(p)),
        None => (code, None),
    };
    let m = MODELES.iter().find(|m| m.code == base)?;
    (m.par_periode() == periode.is_some()).then_some((m, periode))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_uniques_et_liens_presents_dans_le_routeur_web() {
        let routeur = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../web/crates/ent-web-app/src/lib.rs"
        ))
        .expect("routeur web");
        let mut codes = std::collections::HashSet::new();
        for m in MODELES {
            assert!(codes.insert(m.code), "{}", m.code);
            let chemin = m.lien.strip_prefix("/web/").expect("lien sous /web/");
            assert!(
                routeur.contains(&format!("path!(\"{chemin}\")")),
                "{} : la page {} n'existe pas",
                m.code,
                m.lien
            );
        }
    }
}
