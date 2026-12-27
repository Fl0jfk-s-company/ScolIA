//! Planche d'étiquettes d'adresse : A4, 3 colonnes de 8 (70 × 37 mm, format courant du commerce).

use crate::afm::Police;
use crate::doc::{Align, Document, Meta};

const COLONNES: usize = 3;
const RANGEES: usize = 8;
const LARGEUR_CASE: f32 = 198.3;
const HAUTEUR_CASE: f32 = 105.2;
const MARGE: f32 = 10.0;
const CORPS: f32 = 9.0;
const INTERLIGNE: f32 = 11.0;

/// Une étiquette par bloc, chaque bloc étant une liste de lignes (nom, puis adresse). Une ligne trop longue est coupée,
/// et ce qui dépasse la case n'est pas écrit.
pub fn etiquettes(meta: Meta, blocs: &[Vec<String>]) -> Vec<u8> {
    let mut d = Document::new(meta);
    for (i, bloc) in blocs.iter().enumerate() {
        let place = i % (COLONNES * RANGEES);
        if i > 0 && place == 0 {
            d.nouvelle_section();
        }
        let x = (place % COLONNES) as f32 * LARGEUR_CASE + MARGE;
        let haut = 842.0 - (place / COLONNES) as f32 * HAUTEUR_CASE;
        let mut y = haut - MARGE - CORPS;
        for ligne in bloc {
            let source: Vec<char> = ligne.chars().collect();
            for t in d.couper_txt(
                Police::Helvetica,
                CORPS,
                &source,
                LARGEUR_CASE - 2.0 * MARGE,
            ) {
                if y < haut - HAUTEUR_CASE + MARGE {
                    break;
                }
                let gauche = d.x_aligne(
                    Police::Helvetica,
                    CORPS,
                    &t,
                    Align::Gauche,
                    x,
                    x + LARGEUR_CASE,
                );
                d.ecrire_texte(gauche, y, Police::Helvetica, CORPS, &t);
                y -= INTERLIGNE;
            }
        }
    }
    d.octets()
}
