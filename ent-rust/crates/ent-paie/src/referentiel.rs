//! Instantané du référentiel (national, convention, employeur) **à une date** : ce que le moteur lit, et ce qu'un bulletin garde
//! pour être rejoué à l'identique (R-RH51). Les valeurs viennent de RH11 (saisies, sourcées, validées) ; ce module n'en contient aucune.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Une valeur du référentiel et l'identifiant de la version dont elle vient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Valeur {
    pub valeur: i64,
    /// Identifiant de la ligne de référentiel (uuid en texte) : sert à rejouer et à justifier chaque ligne du bulletin.
    pub version: String,
}

/// Instantané : `(code, clé)` → valeur en vigueur à la date du calcul.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Referentiel {
    valeurs: BTreeMap<(String, String), Valeur>,
}

impl Referentiel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ajoute (ou remplace) une valeur. `cle` est vide pour un paramètre sans dimension.
    pub fn inserer(&mut self, code: &str, cle: &str, valeur: i64, version: &str) {
        self.valeurs.insert(
            (code.to_string(), cle.to_string()),
            Valeur {
                valeur,
                version: version.to_string(),
            },
        );
    }

    /// Retire une valeur (instantané construit à la main, tests).
    pub fn retirer(&mut self, code: &str, cle: &str) {
        self.valeurs.remove(&(code.to_string(), cle.to_string()));
    }

    pub fn get(&self, code: &str, cle: &str) -> Option<&Valeur> {
        self.valeurs.get(&(code.to_string(), cle.to_string()))
    }

    /// Les clés connues d'un code, triées (pour les paliers : ancienneté, grille neutre).
    pub fn cles(&self, code: &str) -> Vec<String> {
        self.valeurs
            .keys()
            .filter(|(c, _)| c == code)
            .map(|(_, k)| k.clone())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.valeurs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.valeurs.is_empty()
    }
}

/// Une valeur lue pendant un calcul, avec sa version : la trace du bulletin.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReferenceUtilisee {
    pub code: String,
    pub cle: String,
    pub valeur: i64,
    pub version: String,
}

/// Lecteur qui note ce qui est lu et ce qui manque : un seul passage rend **toutes** les valeurs absentes (RHP-286 :
/// « rubrique sans paramètre valide à la date »), pas seulement la première.
pub(crate) struct Lecteur<'a> {
    referentiel: &'a Referentiel,
    utilisees: RefCell<BTreeSet<ReferenceUtilisee>>,
    manquantes: RefCell<BTreeSet<(String, String)>>,
}

impl<'a> Lecteur<'a> {
    pub(crate) fn new(referentiel: &'a Referentiel) -> Self {
        Self {
            referentiel,
            utilisees: RefCell::new(BTreeSet::new()),
            manquantes: RefCell::new(BTreeSet::new()),
        }
    }

    /// Valeur requise : 0 si absente (et notée), le calcul se poursuit pour recenser tout ce qui manque, puis échoue.
    pub(crate) fn val(&self, code: &str, cle: &str) -> i64 {
        match self.referentiel.get(code, cle) {
            Some(v) => {
                self.utilisees.borrow_mut().insert(ReferenceUtilisee {
                    code: code.to_string(),
                    cle: cle.to_string(),
                    valeur: v.valeur,
                    version: v.version.clone(),
                });
                v.valeur
            }
            None => {
                self.manquantes
                    .borrow_mut()
                    .insert((code.to_string(), cle.to_string()));
                0
            }
        }
    }

    pub(crate) fn cles(&self, code: &str) -> Vec<String> {
        self.referentiel.cles(code)
    }

    pub(crate) fn termine(self) -> Result<Vec<ReferenceUtilisee>, Vec<(String, String)>> {
        let manquantes = self.manquantes.into_inner();
        if manquantes.is_empty() {
            Ok(self.utilisees.into_inner().into_iter().collect())
        } else {
            Err(manquantes.into_iter().collect())
        }
    }
}
