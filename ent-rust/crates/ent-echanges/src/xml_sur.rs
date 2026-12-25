//! Contrôle de forme d'un XML reçu, avant toute analyse.
//!
//! `roxmltree` est récursif et ne borne pas la profondeur : quelques mégaoctets de balises
//! ouvertes épuisent la pile et arrêtent le processus, donc tout le serveur. Ce balayage linéaire,
//! sans récursion, refuse le fichier avant qu'il n'atteigne l'analyseur. Il ne valide pas le XML
//! (c'est le travail de l'analyseur) ; il ne fait que borner ce qui lui est donné.

/// Imbrication maximale admise (les exports SIECLE et STS-web en ont moins de dix).
pub const PROFONDEUR_MAX: usize = 64;
/// Nombre maximal d'attributs d'une balise.
pub const ATTRIBUTS_MAX: usize = 64;
/// Nombre maximal de déclarations `xmlns` dans tout le document. L'analyseur recopie les espaces
/// de noms hérités à chaque élément qui en déclare : sans borne, un petit fichier l'occupe des
/// minutes.
pub const ESPACES_DE_NOMS_MAX: usize = 16;
/// Nombre maximal de sections `CDATA` dans une même valeur. L'analyseur recopie le texte déjà lu
/// à chaque section accolée : sans borne, le coût croît comme le carré de la taille du fichier.
pub const CDATA_ACCOLES_MAX: usize = 16;

/// `Err` : motif de refus, sans rien citer du contenu. Les commentaires, sections `CDATA`,
/// instructions de traitement et valeurs entre guillemets ne comptent pas.
pub fn verifier_forme(xml: &str) -> Result<(), &'static str> {
    let o = xml.as_bytes();
    let mut i = 0;
    let mut profondeur = 0usize;
    let mut espaces_de_noms = 0usize;
    let mut cdata_accoles = 0usize;
    while i < o.len() {
        if o[i] != b'<' {
            i += 1;
            continue;
        }
        let reste = &o[i..];
        // Seul du texte simple laisse deux sections accolées dans la même valeur.
        if !reste.starts_with(b"<![CDATA[") {
            cdata_accoles = 0;
        }
        if reste.starts_with(b"<!--") {
            i = apres(o, i + 4, b"-->");
        } else if reste.starts_with(b"<![CDATA[") {
            cdata_accoles += 1;
            if cdata_accoles > CDATA_ACCOLES_MAX {
                return Err("trop de sections CDATA accolées");
            }
            i = apres(o, i + 9, b"]]>");
        } else if reste.starts_with(b"<?") {
            i = apres(o, i + 2, b"?>");
        } else if reste.starts_with(b"<!") {
            return Err("déclaration de type de document (DTD) refusée");
        } else if reste.starts_with(b"</") {
            profondeur = profondeur.saturating_sub(1);
            i = apres(o, i + 2, b">");
        } else {
            let mut j = i + 1;
            let mut guillemet = None;
            let mut attributs = 0usize;
            while j < o.len() {
                match (guillemet, o[j]) {
                    (Some(g), c) if c == g => guillemet = None,
                    (Some(_), _) => {}
                    (None, c @ (b'"' | b'\'')) => guillemet = Some(c),
                    (None, b'=') => {
                        attributs += 1;
                        if declare_espace_de_noms(&o[i..j]) {
                            espaces_de_noms += 1;
                            if espaces_de_noms > ESPACES_DE_NOMS_MAX {
                                return Err("trop de déclarations d'espaces de noms");
                            }
                        }
                    }
                    (None, b'>') => break,
                    (None, _) => {}
                }
                j += 1;
            }
            if attributs > ATTRIBUTS_MAX {
                return Err("balise portant trop d'attributs");
            }
            // `<a/>` n'ouvre aucun niveau.
            if o.get(j.wrapping_sub(1)) != Some(&b'/') {
                profondeur += 1;
                if profondeur > PROFONDEUR_MAX {
                    return Err("balises trop imbriquées");
                }
            }
            i = j + 1;
        }
    }
    Ok(())
}

/// `avant` s'arrête juste avant un `=` : le nom de l'attribut est-il `xmlns` ou `xmlns:…` ?
fn declare_espace_de_noms(avant: &[u8]) -> bool {
    let nom = avant.trim_ascii_end();
    let debut = nom
        .iter()
        .rposition(|c| c.is_ascii_whitespace() || matches!(c, b'"' | b'\'' | b'<' | b'/'))
        .map_or(0, |p| p + 1);
    let nom = &nom[debut..];
    nom == b"xmlns" || nom.starts_with(b"xmlns:")
}

/// Position qui suit la prochaine occurrence de `fin`, ou la fin du texte.
fn apres(o: &[u8], depuis: usize, fin: &[u8]) -> usize {
    o.get(depuis..)
        .and_then(|r| r.windows(fin.len()).position(|f| f == fin))
        .map_or(o.len(), |p| depuis + p + fin.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imbrique(n: usize) -> String {
        format!("{}{}", "<a>".repeat(n), "</a>".repeat(n))
    }

    #[test]
    fn profondeur_bornee() {
        assert_eq!(verifier_forme(&imbrique(PROFONDEUR_MAX)), Ok(()));
        assert!(verifier_forme(&imbrique(PROFONDEUR_MAX + 1)).is_err());
        // Le cas d'attaque : des millions de balises jamais fermées.
        assert!(verifier_forme(&"<a>".repeat(2_000_000)).is_err());
        // Des frères et des balises vides ne s'empilent pas.
        assert_eq!(verifier_forme(&"<a></a><b/>".repeat(1_000)), Ok(()));
        assert_eq!(verifier_forme(&"<b x=\"1\" />".repeat(1_000)), Ok(()));
    }

    #[test]
    fn faux_balisage_ignore_mais_ne_masque_rien() {
        let bruit = "<a>".repeat(100);
        for x in [
            format!("<r><!-- {bruit} --></r>"),
            format!("<r><![CDATA[{bruit}]]></r>"),
            format!("<?xml version=\"1.0\"?><?pi {bruit}?><r/>"),
            format!("<r v=\"{bruit}\" w='>'/>"),
        ] {
            assert_eq!(verifier_forme(&x), Ok(()), "{x}");
        }
        // Un « /> » ou un « <!-- » entre guillemets ne cache pas la suite.
        let cache = format!("<r v=\"<!--\">{}", imbrique(PROFONDEUR_MAX));
        assert!(verifier_forme(&cache).is_err());
        let cache = format!("{}{}", "<a v='/'>".repeat(PROFONDEUR_MAX + 1), "");
        assert!(verifier_forme(&cache).is_err());
    }

    #[test]
    fn espaces_de_noms_bornes_sur_tout_le_document() {
        let n = |k: usize| "<b xmlns=''/>".repeat(k);
        assert_eq!(
            verifier_forme(&format!("<r>{}</r>", n(ESPACES_DE_NOMS_MAX))),
            Ok(())
        );
        assert!(verifier_forme(&format!("<r>{}</r>", n(ESPACES_DE_NOMS_MAX + 1))).is_err());
        // Le cas d'attaque : des déclarations héritées, puis des milliers de redéclarations.
        let niveau: String = (0..64).map(|i| format!(" xmlns:p{i}='u'")).collect();
        let attaque = format!("{}{}", format!("<a{niveau}>").repeat(63), n(5_000));
        assert!(verifier_forme(&attaque).is_err());
        // Variantes d'écriture ; un nom qui contient « xmlns » sans en être un ne compte pas.
        for d in [" xmlns = 'u'", "\n\txmlns:q\n=\"u\""] {
            let x = format!(
                "<r>{}</r>",
                format!("<b{d}/>").repeat(ESPACES_DE_NOMS_MAX + 1)
            );
            assert!(verifier_forme(&x).is_err(), "{d:?}");
        }
        assert_eq!(
            verifier_forme(&"<b axmlns='u' xmlnsa='u'/>".repeat(100)),
            Ok(())
        );
    }

    #[test]
    fn sections_cdata_accolees_bornees() {
        let n = |k: usize| "x<![CDATA[a]]>".repeat(k);
        assert_eq!(
            verifier_forme(&format!("<r>{}</r>", n(CDATA_ACCOLES_MAX))),
            Ok(())
        );
        assert!(verifier_forme(&format!("<r>{}</r>", n(CDATA_ACCOLES_MAX + 1))).is_err());
        // Une section par valeur : aucun plafond sur le document.
        assert_eq!(
            verifier_forme(&format!("<r>{}</r>", "<v><![CDATA[a]]></v>".repeat(1_000))),
            Ok(())
        );
    }

    #[test]
    fn attributs_bornes_et_dtd_refusee() {
        let balise = |n: usize| {
            let a: String = (0..n).map(|i| format!(" a{i}=\"=\"")).collect();
            format!("<r{a}/>")
        };
        assert_eq!(verifier_forme(&balise(ATTRIBUTS_MAX)), Ok(()));
        assert!(verifier_forme(&balise(ATTRIBUTS_MAX + 1)).is_err());
        assert!(verifier_forme("<!DOCTYPE x [<!ENTITY a \"b\">]><x/>").is_err());
    }
}
