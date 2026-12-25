//! Trombinoscope : grille de portraits (cinq par rangée) sous l'habillage de l'établissement.

use crate::doc::{Align, Document, Meta, MARGE_D, MARGE_G};
use crate::habillage::{Couleur, Habillage};
use crate::image::lire_image;
use crate::Police;

/// Une case : un nom et, si la personne a une photo affichable, ses octets (JPEG ou PNG).
#[derive(Debug, Clone)]
pub struct Portrait {
    pub nom: String,
    pub photo: Option<Vec<u8>>,
}

const PAR_RANGEE: usize = 5;
const HAUTEUR_PHOTO: f32 = 92.0;
const HAUTEUR_CASE: f32 = 128.0;

/// Une photo illisible est traitée comme une photo absente : la liste reste complète.
pub fn rendre_trombinoscope(
    meta: Meta,
    habillage: &Habillage,
    titre: &str,
    portraits: &[Portrait],
) -> Vec<u8> {
    let mut d = Document::habille(meta, habillage);
    d.sous_titre(titre);
    d.espace(6.0);
    let largeur = (MARGE_D - MARGE_G) / PAR_RANGEE as f32;
    for rangee in portraits.chunks(PAR_RANGEE) {
        d.assurer(HAUTEUR_CASE);
        let haut = d.y;
        for (i, p) in rangee.iter().enumerate() {
            let x = MARGE_G + largeur * i as f32;
            match p.photo.as_deref().and_then(|o| lire_image(o).ok()) {
                Some(j) => {
                    let (l, h) = (j.largeur as f32, j.hauteur as f32);
                    let k = ((largeur - 10.0) / l).min(HAUTEUR_PHOTO / h);
                    let (l, h) = (l * k, h * k);
                    d.images.push(j.into());
                    let idx = d.images.len() - 1;
                    let page = d.pages.len() - 1;
                    d.poser_image_page(page, idx, x + (largeur - l) / 2.0, haut - h, l, h);
                }
                None => {
                    d.y = haut - HAUTEUR_PHOTO / 2.0;
                    d.colonne(
                        "Sans photo",
                        x,
                        x + largeur,
                        Police::Helvetica,
                        8.0,
                        Align::Centre,
                        Couleur::gris(0.55),
                    );
                }
            }
            d.y = haut - HAUTEUR_PHOTO - 4.0;
            d.colonne(
                &p.nom,
                x + 2.0,
                x + largeur - 2.0,
                Police::Helvetica,
                8.5,
                Align::Centre,
                Couleur::NOIR,
            );
        }
        d.y = haut - HAUTEUR_CASE;
    }
    d.octets()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_classe_entiere_tient_et_une_photo_illisible_ne_bloque_pas() {
        let portraits: Vec<Portrait> = (0..36)
            .map(|i| Portrait {
                nom: format!("Élève {i} NOM-TRÈS-LONG Prénom-Composé"),
                photo: (i % 2 == 0).then(|| b"pas une image".to_vec()),
            })
            .collect();
        let pdf = rendre_trombinoscope(
            Meta {
                titre: "Trombinoscope".into(),
                auteur: "Collège".into(),
                creation: None,
            },
            &Habillage::simple("Collège"),
            "Classe 3C",
            &portraits,
        );
        assert!(pdf.starts_with(b"%PDF"));
    }
}
