//! En-tête d'un export `sts_emp` (établissement et année), commun aux lecteurs de la structure et
//! des agents : c'est lui qui permet de refuser le fichier d'une autre école ou d'une autre année.
//!
//! Formes acceptées : élément `UAJ` ou `UAI` portant un texte ou un attribut `CODE`, élément
//! `ANNEE_SCOLAIRE` portant un texte ou un attribut `ANNEE`, ou les mêmes en attributs de la racine.
//! Un texte fait d'espaces est ignoré.

use roxmltree::{Document, Node};

use crate::siecle::{millesime, nom_est};

fn non_vide(v: &str) -> Option<String> {
    Some(v.trim().to_string()).filter(|v| !v.is_empty())
}

fn attribut(n: &Node, nom: &str) -> Option<String> {
    n.attributes()
        .find(|a| a.name().eq_ignore_ascii_case(nom))
        .and_then(|a| non_vide(a.value()))
}

/// Valeurs portées par les éléments `noms`, hors fiches d'individus et services.
fn valeurs<'a>(
    doc: &'a Document,
    noms: &'a [&'a str],
    attribut_nom: &'a str,
) -> impl Iterator<Item = String> + 'a {
    doc.descendants()
        .filter(|n| n.is_element() && noms.iter().any(|x| nom_est(n, x)))
        .filter(|n| {
            !n.ancestors()
                .any(|a| nom_est(&a, "INDIVIDU") || nom_est(&a, "SERVICE"))
        })
        .filter_map(move |n| {
            n.text()
                .and_then(non_vide)
                .or_else(|| attribut(&n, attribut_nom))
        })
}

/// (UAI en majuscules, millésime) ; `None` quand le fichier ne le dit pas lisiblement.
pub(crate) fn lire_entete(doc: &Document) -> (Option<String>, Option<i32>) {
    let racine = doc.root_element();
    let uai = valeurs(doc, &["UAJ", "UAI"], "CODE")
        .next()
        .or_else(|| attribut(&racine, "UAJ"))
        .or_else(|| attribut(&racine, "UAI"))
        .map(|u| u.to_uppercase());
    let annee = valeurs(doc, &["ANNEE_SCOLAIRE"], "ANNEE")
        .find_map(|a| millesime(&a))
        .or_else(|| attribut(&racine, "ANNEE_SCOLAIRE").and_then(|a| millesime(&a)));
    (uai, annee)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lu(xml: &str) -> (Option<String>, Option<i32>) {
        lire_entete(&Document::parse(xml).unwrap())
    }

    #[test]
    fn formes_texte_et_attribut() {
        let attendu = (Some("0123456A".to_string()), Some(2026));
        for xml in [
            "<STS_EDT><PARAMETRES><UAJ>0123456a</UAJ><ANNEE_SCOLAIRE>2026-2027</ANNEE_SCOLAIRE></PARAMETRES></STS_EDT>",
            "<STS_EDT><PARAMETRES><UAI>0123456A</UAI><ANNEE_SCOLAIRE>2026</ANNEE_SCOLAIRE></PARAMETRES></STS_EDT>",
            "<STS_EDT><PARAMETRES>\n <UAJ CODE=\"0123456a\">\n  <SIGLE>CLG</SIGLE>\n </UAJ>\n <ANNEE_SCOLAIRE ANNEE=\"2026\">\n  <DATE_DEBUT>2026-09-01</DATE_DEBUT>\n </ANNEE_SCOLAIRE></PARAMETRES></STS_EDT>",
        ] {
            assert_eq!(lu(xml), attendu, "{xml}");
        }
    }

    #[test]
    fn absent_ou_vide() {
        assert_eq!(lu("<STS_EDT><UAJ>  </UAJ></STS_EDT>"), (None, None));
    }
}
