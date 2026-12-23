//! Lecteur de l'export XML de STS-web (`sts_emp_<UAI>_<année>.xml`, FX-03, lot X6) — **logique pure**.
//!
//! Ne lit que ce qu'il faut pour **préparer l'annuaire des agents** : identifiant STS, type,
//! civilité, nom d'usage ou patronymique, prénom. Les services, divisions et groupes ne sont
//! pas lus dans cette première part. **Jamais lus ni conservés** : NUMEN, date de naissance,
//! grade, adresse (minimisation).
//!
//! Statut `Experimental` : lecteur écrit sans fichier réel (D-14), tolérant sur la forme mais qui
//! ne devine pas le sens : une valeur non reconnue est signalée, jamais inventée. Même sécurité
//! XML que [`crate::siecle`] (DTD refusée, nombre de nœuds borné).

use std::collections::HashSet;

use crate::siecle::{analyser, champ, millesime, nom_est, premier_texte, ErreurSiecle};

pub use crate::siecle::{controler_uai, decoder_xml, RefusIdentite};

/// Nombre maximal d'individus repris (borne de l'écran et du serveur).
pub const INDIVIDUS_MAX: usize = 3000;
pub const AVERTISSEMENTS_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndividuSts {
    /// Identifiant interne STS (`ID`).
    pub id_sts: String,
    /// Type d'individu STS tel que dans le fichier (`TYPE`), s'il y en a un.
    pub type_individu: Option<String>,
    /// `m`, `mme` ou absent (valeurs de la fiche personne de ScolIA).
    pub civilite: Option<String>,
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvertissementSts {
    pub code: &'static str,
    pub message: String,
    pub id_sts: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RapportSts {
    pub uai: Option<String>,
    pub annee: Option<i32>,
    pub nb_individus_lus: usize,
    pub nb_sans_nom: usize,
    pub nb_doublons_ignores: usize,
    pub nb_homonymes_dans_le_fichier: usize,
    /// Répartition par type STS (libellé tel que dans le fichier), triée.
    pub par_type: Vec<(String, usize)>,
    pub nb_avertissements: usize,
    pub avertissements: Vec<AvertissementSts>,
    pub notes: Vec<String>,
}

impl RapportSts {
    fn avertir(&mut self, code: &'static str, message: String, id: Option<&str>) {
        self.nb_avertissements += 1;
        if self.avertissements.len() < AVERTISSEMENTS_MAX {
            self.avertissements.push(AvertissementSts {
                code,
                message,
                id_sts: id.map(str::to_string),
            });
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LectureSts {
    pub individus: Vec<IndividuSts>,
    pub rapport: RapportSts,
}

fn civilite(code: &str) -> Option<String> {
    // Hypothèse [H] : 1 monsieur, 2 madame, 3 mademoiselle.
    match code.trim().to_uppercase().as_str() {
        "1" | "M" | "M." => Some("m".into()),
        "2" | "3" | "MME" | "MLLE" => Some("mme".into()),
        _ => None,
    }
}

fn cle_nom(nom: &str, prenom: &Option<String>) -> String {
    format!(
        "{}|{}",
        nom.trim().to_lowercase(),
        prenom.as_deref().unwrap_or("").trim().to_lowercase()
    )
}

/// Lit les individus d'un export STS-web.
pub fn lire(contenu: &str) -> Result<LectureSts, ErreurSiecle> {
    let doc = analyser(contenu)?;
    let mut rapport = RapportSts {
        uai: premier_texte(&doc, "UAI").map(|u| u.to_uppercase()),
        annee: premier_texte(&doc, "ANNEE_SCOLAIRE").and_then(|a| millesime(&a)),
        ..Default::default()
    };
    rapport.notes.push(
        "Lecteur expérimental : le schéma n'a pas encore été confirmé sur des fichiers réels. \
         Seuls l'identité et le type des individus sont lus ; services, divisions et groupes \
         ne le sont pas encore. Date de naissance, NUMEN et grade ne sont jamais lus."
            .into(),
    );
    let noeuds: Vec<_> = doc
        .descendants()
        .filter(|n| nom_est(n, "INDIVIDU"))
        .collect();
    if noeuds.is_empty() {
        return Err(ErreurSiecle::FichierInattendu(
            "aucun individu trouvé : ce fichier est-il bien l'export emploi du temps de STS-web (sts_emp_….xml) ?"
                .into(),
        ));
    }
    if noeuds.len() > INDIVIDUS_MAX {
        return Err(ErreurSiecle::FichierInattendu(format!(
            "trop d'individus ({INDIVIDUS_MAX} au plus par import)"
        )));
    }
    let mut individus = Vec::new();
    let mut vus = HashSet::new();
    let mut types: std::collections::BTreeMap<String, usize> = Default::default();
    for n in noeuds {
        rapport.nb_individus_lus += 1;
        let Some(id) = champ(&n, "ID") else {
            rapport.avertir(
                "sans_identifiant",
                "un individu n'a pas d'identifiant STS : ignoré".into(),
                None,
            );
            continue;
        };
        if !vus.insert(id.clone()) {
            rapport.nb_doublons_ignores += 1;
            rapport.avertir(
                "doublon_fichier",
                "identifiant STS présent plusieurs fois : première occurrence reprise".into(),
                Some(&id),
            );
            continue;
        }
        let nom = champ(&n, "NOM_USAGE")
            .or_else(|| champ(&n, "NOM_PATRONYMIQUE"))
            .or_else(|| champ(&n, "NOM"));
        let Some(nom) = nom else {
            rapport.nb_sans_nom += 1;
            rapport.avertir("sans_nom", "individu sans nom : ignoré".into(), Some(&id));
            continue;
        };
        let type_individu = champ(&n, "TYPE");
        *types
            .entry(
                type_individu
                    .clone()
                    .unwrap_or_else(|| "non indiqué".into()),
            )
            .or_default() += 1;
        let civ_lue = champ(&n, "CIVILITE");
        let civ = civ_lue.as_deref().and_then(civilite);
        if civ_lue.is_some() && civ.is_none() {
            rapport.avertir(
                "civilite_inconnue",
                "civilité non reconnue : non reprise".into(),
                Some(&id),
            );
        }
        individus.push(IndividuSts {
            id_sts: id,
            type_individu,
            civilite: civ,
            nom,
            prenom: champ(&n, "PRENOM"),
        });
    }
    // Homonymes dans le fichier : deux individus de même nom et prénom ne sont jamais fusionnés
    // ni créés automatiquement (R-X7) ; ils seront « à trancher ».
    let mut compte: std::collections::HashMap<String, usize> = Default::default();
    for i in &individus {
        *compte.entry(cle_nom(&i.nom, &i.prenom)).or_default() += 1;
    }
    rapport.nb_homonymes_dans_le_fichier = individus
        .iter()
        .filter(|i| compte[&cle_nom(&i.nom, &i.prenom)] > 1)
        .count();
    if rapport.nb_homonymes_dans_le_fichier > 0 {
        rapport.avertir(
            "homonymes",
            format!(
                "{} individu(s) ont un homonyme dans le fichier : aucun ne sera créé automatiquement",
                rapport.nb_homonymes_dans_le_fichier
            ),
            None,
        );
    }
    rapport.par_type = types.into_iter().collect();
    Ok(LectureSts { individus, rapport })
}

/// Indique si l'individu a un homonyme dans la liste (à ne pas créer automatiquement).
pub fn homonymes(individus: &[IndividuSts]) -> HashSet<String> {
    let mut compte: std::collections::HashMap<String, usize> = Default::default();
    for i in individus {
        *compte.entry(cle_nom(&i.nom, &i.prenom)).or_default() += 1;
    }
    individus
        .iter()
        .filter(|i| compte[&cle_nom(&i.nom, &i.prenom)] > 1)
        .map(|i| i.id_sts.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<STS_EDT><PARAMETRES><UAI>0123456a</UAI><ANNEE_SCOLAIRE>2026</ANNEE_SCOLAIRE></PARAMETRES>
<DONNEES><INDIVIDUS>
<INDIVIDU ID="10" TYPE="epp"><CIVILITE>2</CIVILITE><NOM_USAGE>Durand</NOM_USAGE><NOM_PATRONYMIQUE>Petit</NOM_PATRONYMIQUE><PRENOM>Claire</PRENOM><DATE_NAISSANCE>1970-01-01</DATE_NAISSANCE><NUMEN>SECRETNUMEN</NUMEN></INDIVIDU>
<INDIVIDU ID="11" TYPE="epp"><CIVILITE>1</CIVILITE><NOM_PATRONYMIQUE>Martin</NOM_PATRONYMIQUE><PRENOM>Paul</PRENOM></INDIVIDU>
<INDIVIDU ID="12"><NOM_USAGE>Martin</NOM_USAGE><PRENOM>Paul</PRENOM><CIVILITE>9</CIVILITE></INDIVIDU>
<INDIVIDU ID="13"><PRENOM>Sans</PRENOM></INDIVIDU>
<INDIVIDU ID="10"><NOM_USAGE>Doublon</NOM_USAGE></INDIVIDU>
<INDIVIDU><NOM_USAGE>SansId</NOM_USAGE></INDIVIDU>
</INDIVIDUS></DONNEES></STS_EDT>"#;

    #[test]
    fn lecture_et_rapport() {
        let l = lire(X).unwrap();
        assert_eq!(l.rapport.uai.as_deref(), Some("0123456A"));
        assert_eq!(l.rapport.annee, Some(2026));
        assert_eq!(l.rapport.nb_individus_lus, 6);
        assert_eq!(l.individus.len(), 3);
        assert_eq!(
            l.individus[0].nom, "Durand",
            "nom d'usage avant patronymique"
        );
        assert_eq!(l.individus[0].civilite.as_deref(), Some("mme"));
        assert_eq!(l.individus[1].civilite.as_deref(), Some("m"));
        assert_eq!(l.individus[2].civilite, None);
        assert_eq!(l.rapport.nb_sans_nom, 1);
        assert_eq!(l.rapport.nb_doublons_ignores, 1);
        assert_eq!(l.rapport.nb_homonymes_dans_le_fichier, 2);
        assert!(l.rapport.par_type.contains(&("epp".to_string(), 2)));
    }

    #[test]
    fn donnees_sensibles_jamais_reprises() {
        let l = lire(X).unwrap();
        let dump = format!("{l:?}");
        assert!(!dump.contains("SECRETNUMEN") && !dump.contains("1970"));
    }

    #[test]
    fn homonymes_identifies() {
        let l = lire(X).unwrap();
        let h = homonymes(&l.individus);
        assert!(h.contains("11") && h.contains("12") && !h.contains("10"));
    }

    #[test]
    fn fichier_inattendu_ou_invalide() {
        assert!(matches!(
            lire("<a/>"),
            Err(ErreurSiecle::FichierInattendu(_))
        ));
        assert!(matches!(
            lire("<a><b></a>"),
            Err(ErreurSiecle::XmlInvalide(_))
        ));
        let piege = r#"<?xml version="1.0"?><!DOCTYPE x [<!ENTITY a "b">]><INDIVIDU ID="1"/>"#;
        assert!(matches!(lire(piege), Err(ErreurSiecle::XmlInvalide(_))));
    }
}
