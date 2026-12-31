//! Planches à découper : étiquettes de livres (Code 128) et cartes d'emprunteur (QR), A4, 3 colonnes de 8.

use crate::afm::Police;
use crate::code128;
use crate::doc::{Align, Document, Meta};
use crate::habillage::Couleur;
use crate::qr::{Qr, QrErreur};

const COLONNES: usize = 3;
const RANGEES: usize = 8;
const LARGEUR_CASE: f32 = 198.3;
const HAUTEUR_CASE: f32 = 105.2;
const MARGE: f32 = 8.0;
const CORPS: f32 = 8.0;

/// Une étiquette : au plus deux lignes de texte, puis le code (imprimé en barres et en clair).
pub struct EtiquetteCode {
    pub lignes: Vec<String>,
    pub code: String,
}

/// Une carte : au plus trois lignes de texte et le contenu du QR.
pub struct CarteQr {
    pub lignes: Vec<String>,
    pub contenu: String,
}

/// Coin haut gauche de la case `i`, en ouvrant une page quand la précédente est pleine.
fn case(d: &mut Document, i: usize) -> (f32, f32) {
    let place = i % (COLONNES * RANGEES);
    if i > 0 && place == 0 {
        d.nouvelle_section();
    }
    ((place % COLONNES) as f32 * LARGEUR_CASE, 842.0 - (place / COLONNES) as f32 * HAUTEUR_CASE)
}

/// Écrit la première ligne typographique de `ligne` qui tient dans la largeur ; le reste n'est pas écrit.
fn ligne(d: &mut Document, ligne: &str, x: f32, y: f32, largeur: f32) {
    let source: Vec<char> = ligne.chars().collect();
    if let Some(t) = d.couper_txt(Police::Helvetica, CORPS, &source, largeur).into_iter().next() {
        let gauche = d.x_aligne(Police::Helvetica, CORPS, &t, Align::Gauche, x, x + largeur);
        d.ecrire_texte(gauche, y, Police::Helvetica, CORPS, &t);
    }
}

pub fn planche_codes_barres(meta: Meta, etiquettes: &[EtiquetteCode]) -> Vec<u8> {
    let mut d = Document::new(meta);
    for (i, e) in etiquettes.iter().enumerate() {
        let (x, haut) = case(&mut d, i);
        let (gauche, utile) = (x + MARGE, LARGEUR_CASE - 2.0 * MARGE);
        let mut y = haut - MARGE - CORPS;
        for l in e.lignes.iter().take(2) {
            ligne(&mut d, l, gauche, y, utile);
            y -= 10.0;
        }
        if let Some(largeurs) = code128::largeurs(&e.code) {
            let modules: u32 = largeurs.iter().map(|&l| u32::from(l)).sum();
            // Dix modules blancs de chaque côté : sans eux un lecteur ne trouve pas le début.
            let module = (utile / (modules + 20) as f32).min(1.2);
            let mut bx = gauche + (utile - module * modules as f32) / 2.0;
            for (j, &l) in largeurs.iter().enumerate() {
                let large = module * f32::from(l);
                if j % 2 == 0 {
                    d.fond(bx, haut - HAUTEUR_CASE + 24.0, large, 34.0, Couleur::NOIR);
                }
                bx += large;
            }
        }
        ligne(&mut d, &e.code, gauche, haut - HAUTEUR_CASE + 13.0, utile);
    }
    d.octets()
}

pub fn planche_cartes_qr(meta: Meta, cartes: &[CarteQr]) -> Result<Vec<u8>, QrErreur> {
    const COTE: f32 = 82.0;
    let mut d = Document::new(meta);
    for (i, c) in cartes.iter().enumerate() {
        let (x, haut) = case(&mut d, i);
        let qr = Qr::encoder(c.contenu.as_bytes())?;
        let n = qr.taille();
        let module = COTE / (n + 4) as f32;
        let (qx, qy) = (x + MARGE, haut - (HAUTEUR_CASE - COTE) / 2.0);
        for l in 0..n {
            for col in 0..n {
                if qr.module(col, l) {
                    d.fond(qx + (col + 2) as f32 * module, qy - (l + 3) as f32 * module, module, module, Couleur::NOIR);
                }
            }
        }
        let tx = x + MARGE + COTE + 4.0;
        let mut y = haut - 30.0;
        for l in c.lignes.iter().take(3) {
            ligne(&mut d, l, tx, y, LARGEUR_CASE - COTE - 2.0 * MARGE - 4.0);
            y -= 12.0;
        }
    }
    Ok(d.octets())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_planches_ouvrent_une_page_toutes_les_24_cases() {
        let meta = || Meta { titre: "t".into(), auteur: "a".into(), creation: None };
        let e: Vec<EtiquetteCode> = (0..25).map(|i| EtiquetteCode { lignes: vec!["Titre".into()], code: format!("CDI{i:08}") }).collect();
        let pdf = planche_codes_barres(meta(), &e);
        assert!(pdf.starts_with(b"%PDF"));
        let pages = |p: &[u8]| String::from_utf8_lossy(p).matches("/Type /Page\n").count() + String::from_utf8_lossy(p).matches("/Type /Page ").count();
        assert_eq!(pages(&pdf), 2);
        let c = [CarteQr { lignes: vec!["Nom".into()], contenu: "a".repeat(64) }];
        assert!(planche_cartes_qr(meta(), &c).unwrap().starts_with(b"%PDF"));
    }
}
