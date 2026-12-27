//! Extraction du XML d'un **Factur-X** (PDF/A-3 avec une facture CII incorporée) — socle 48, CG21.
//!
//! On ne cherche que le flux d'un fichier incorporé (`/Type /EmbeddedFile`) qui ressemble à une facture CII : jamais d'exécution, jamais
//! d'objet suivi, aucune action du PDF. Un flux de fichier incorporé n'est jamais dans un flux d'objets : il se lit directement.
//! Bornes : au plus [`CANDIDATS_MAX`] fichiers incorporés examinés, flux compressé ≤ [`FLUX_MAX`], XML décompressé ≤ [`XML_MAX`]
//! (une bombe de décompression est coupée au plafond). Filtre admis : aucun ou `FlateDecode` seul. Tout autre cas donne `None` : la
//! facture se lit alors par son texte, comme un PDF ordinaire. Même réponse si le PDF porte deux factures CII différentes (une révision
//! qui en remplace une autre, ou un piège) : rien ne dit laquelle vaut, on ne devine pas.

use crate::inflate;

pub const XML_MAX: usize = 2 * 1024 * 1024;
pub const FLUX_MAX: usize = 3 * 1024 * 1024;
pub const CANDIDATS_MAX: usize = 8;

fn trouver(h: &[u8], aiguille: &[u8], depuis: usize) -> Option<usize> {
    if depuis >= h.len() || aiguille.is_empty() {
        return None;
    }
    h[depuis..].windows(aiguille.len()).position(|w| w == aiguille).map(|p| p + depuis)
}

fn trouver_arriere(h: &[u8], aiguille: &[u8], avant: usize, portee: usize) -> Option<usize> {
    let debut = avant.saturating_sub(portee);
    h[debut..avant.min(h.len())].windows(aiguille.len()).rposition(|w| w == aiguille).map(|p| p + debut)
}

fn ressemble_cii(xml: &[u8]) -> bool {
    let tete = String::from_utf8_lossy(&xml[..xml.len().min(4096)]);
    tete.trim_start_matches('\u{feff}').trim_start().starts_with('<') && tete.contains("CrossIndustryInvoice")
}

/// Le XML CII incorporé au PDF, s'il y en a un lisible.
pub fn xml_incorpore(pdf: &[u8]) -> Option<Vec<u8>> {
    let mut depuis = 0;
    let mut examines = 0;
    let mut trouve: Option<Vec<u8>> = None;
    while let Some(p) = trouver(pdf, b"/EmbeddedFile", depuis) {
        depuis = p + b"/EmbeddedFile".len();
        // `/EmbeddedFiles` (arbre de noms) n'est pas un flux : on ne retient que `/Type /EmbeddedFile` suivi d'un non-« s ».
        if pdf.get(depuis) == Some(&b's') {
            continue;
        }
        examines += 1;
        if examines > CANDIDATS_MAX {
            break;
        }
        let Some(obj) = trouver_arriere(pdf, b"obj", p, 4000) else { continue };
        let Some(flux) = trouver(pdf, b"stream", p) else { continue };
        if flux - obj > 8000 {
            continue;
        }
        let dict = &pdf[obj..flux];
        let mut debut = flux + b"stream".len();
        if pdf.get(debut) == Some(&b'\r') {
            debut += 1;
        }
        if pdf.get(debut) == Some(&b'\n') {
            debut += 1;
        }
        let Some(fin) = trouver(pdf, b"endstream", debut) else { continue };
        let donnees = &pdf[debut..fin];
        if donnees.is_empty() || donnees.len() > FLUX_MAX {
            continue;
        }
        let a_filtre = trouver(dict, b"/Filter", 0).is_some();
        let xml = if a_filtre {
            if trouver(dict, b"/FlateDecode", 0).is_none() || trouver(dict, b"/DecodeParms", 0).is_some() {
                continue;
            }
            // Le retour à la ligne avant `endstream` reste : `zlib` s'arrête seul, et la somme de contrôle peut finir par cet octet.
            match inflate::zlib(donnees, XML_MAX) {
                Ok(x) => x,
                Err(_) => continue,
            }
        } else if donnees.len() <= XML_MAX {
            donnees.trim_ascii_end().to_vec()
        } else {
            continue;
        };
        if ressemble_cii(&xml) {
            match &trouve {
                Some(deja) if *deja != xml => return None,
                _ => trouve = Some(xml),
            }
        }
    }
    trouve
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0"?><rsm:CrossIndustryInvoice xmlns:rsm="urn:x"><rsm:ExchangedDocument/></rsm:CrossIndustryInvoice>"#;

    fn pdf_avec(dict_extra: &str, flux: &[u8]) -> Vec<u8> {
        let mut p = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Names << /EmbeddedFiles 3 0 R >> >>\nendobj\n".to_vec();
        p.extend_from_slice(format!("5 0 obj\n<< /Type /EmbeddedFile /Subtype /text#2Fxml {dict_extra} /Length {} >>\nstream\n", flux.len()).as_bytes());
        p.extend_from_slice(flux);
        p.extend_from_slice(b"\nendstream\nendobj\n%%EOF\n");
        p
    }

    #[test]
    fn xml_en_clair_et_compresse() {
        assert_eq!(xml_incorpore(&pdf_avec("", XML.as_bytes())).as_deref(), Some(XML.as_bytes()));
        let z = inflate::fixtures::zlib_stocke(XML.as_bytes());
        assert_eq!(xml_incorpore(&pdf_avec("/Filter /FlateDecode", &z)).as_deref(), Some(XML.as_bytes()));
    }

    #[test]
    fn autres_cas_donnent_rien() {
        // Pas de fichier incorporé, autre contenu, autre filtre, flux corrompu.
        assert!(xml_incorpore(b"%PDF-1.7\n1 0 obj\n<< >>\nendobj\n").is_none());
        assert!(xml_incorpore(&pdf_avec("", b"<html>Invoice</html>")).is_none());
        assert!(xml_incorpore(&pdf_avec("/Filter /ASCII85Decode", XML.as_bytes())).is_none());
        assert!(xml_incorpore(&pdf_avec("/Filter /FlateDecode", b"pas du zlib")).is_none());
        assert!(xml_incorpore(&pdf_avec("/Filter /FlateDecode /DecodeParms << /Predictor 12 >>", &inflate::fixtures::zlib_stocke(XML.as_bytes()))).is_none());
    }

    #[test]
    fn bombe_et_xml_trop_gros_coupes() {
        let gros = vec![b' '; XML_MAX + 10];
        assert!(xml_incorpore(&pdf_avec("", &gros)).is_none());
        let z = inflate::fixtures::zlib_stocke(&[b'<'; XML_MAX + 10]);
        assert!(xml_incorpore(&pdf_avec("/Filter /FlateDecode", &z)).is_none());
    }

    /// Une somme de contrôle qui finit par un retour à la ligne (un fichier sur cent environ) ne fait pas perdre le XML.
    #[test]
    fn somme_de_controle_finissant_par_un_retour_a_la_ligne() {
        let (xml, z) = (0..600)
            .map(|i| format!("{XML}<!--{}-->", "!".repeat(i)))
            .map(|x| (x.clone(), inflate::fixtures::zlib_stocke(x.as_bytes())))
            .find(|(_, z)| z.last() == Some(&b'\n'))
            .unwrap();
        assert_eq!(xml_incorpore(&pdf_avec("/Filter /FlateDecode", &z)).as_deref(), Some(xml.as_bytes()));
    }

    #[test]
    fn deux_factures_differentes_on_ne_devine_pas() {
        let mut p = pdf_avec("", XML.as_bytes());
        p.extend_from_slice(&pdf_avec("", XML.as_bytes()));
        assert!(xml_incorpore(&p).is_some(), "deux copies identiques");
        p.extend_from_slice(&pdf_avec("", XML.replace("urn:x", "urn:y").as_bytes()));
        assert!(xml_incorpore(&p).is_none());
    }

    #[test]
    fn candidats_bornes() {
        let mut p = Vec::new();
        for _ in 0..(CANDIDATS_MAX + 2) {
            p.extend_from_slice(&pdf_avec("", b"autre"));
        }
        p.extend_from_slice(&pdf_avec("", XML.as_bytes()));
        assert!(xml_incorpore(&p).is_none(), "le XML au-delà du huitième fichier incorporé n'est pas cherché");
    }
}
