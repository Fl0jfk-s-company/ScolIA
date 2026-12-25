//! Logos : un JPEG est incorporé tel quel ; un PNG est décodé ici (posé sur fond blanc, réduit si besoin) puis
//! incorporé en pixels bruts. Aucune autre forme n'est acceptée.

use crate::inflate::{predicteur_png, zlib};
use crate::jpeg::Jpeg;
use crate::PdfErreur;

const COTE_MAX_SOURCE: usize = 4000;
/// Au-delà, l'image est réduite : un logo imprimé sur 5 cm n'a pas besoin de plus.
const COTE_MAX_PDF: usize = 480;

/// JPEG ou PNG (8 bits, non entrelacé).
pub fn lire_image(octets: &[u8]) -> Result<Jpeg, PdfErreur> {
    if octets.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(octets)
    } else {
        Jpeg::lire(octets)
    }
}

fn png(o: &[u8]) -> Result<Jpeg, PdfErreur> {
    let erreur = |m: &'static str| PdfErreur::Png(m);
    let (mut i, mut ihdr, mut palette, mut alpha, mut donnees) =
        (8usize, None, Vec::new(), Vec::new(), Vec::new());
    while i + 8 <= o.len() {
        let lg = u32::from_be_bytes([o[i], o[i + 1], o[i + 2], o[i + 3]]) as usize;
        let type_ = &o[i + 4..i + 8];
        let fin = (i + 8)
            .checked_add(lg)
            .filter(|&f| f + 4 <= o.len())
            .ok_or(erreur("bloc tronqué"))?;
        let corps = &o[i + 8..fin];
        match type_ {
            b"IHDR" if lg == 13 => ihdr = Some(corps.to_vec()),
            b"PLTE" => palette = corps.to_vec(),
            b"tRNS" => alpha = corps.to_vec(),
            b"IDAT" => donnees.extend_from_slice(corps),
            b"IEND" => break,
            _ => {}
        }
        i = fin + 4;
    }
    let h = ihdr.ok_or(erreur("en-tête absent"))?;
    let l = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
    let ht = u32::from_be_bytes([h[4], h[5], h[6], h[7]]) as usize;
    let (profondeur, couleur, entrelace) = (h[8], h[9], h[12]);
    if l == 0 || ht == 0 || l > COTE_MAX_SOURCE || ht > COTE_MAX_SOURCE {
        return Err(erreur("dimensions refusées (4000 px au plus)"));
    }
    if profondeur != 8 || entrelace != 0 {
        return Err(erreur("seuls les PNG 8 bits non entrelacés sont acceptés"));
    }
    let canaux = match couleur {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return Err(erreur("type de couleur inconnu")),
    };
    let brut = zlib(&donnees, (l * canaux + 1) * ht).map_err(|_| erreur("données illisibles"))?;
    let px = predicteur_png(&brut, l, canaux, 8).map_err(|_| erreur("données illisibles"))?;
    if px.len() != l * canaux * ht {
        return Err(erreur("image incomplète"));
    }
    // Tout en RVB sur fond blanc.
    let mut rvb = Vec::with_capacity(l * ht * 3);
    let sur_blanc =
        |c: u8, a: u8| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
    for p in px.chunks_exact(canaux) {
        let (r, v, b, a) = match couleur {
            0 => (p[0], p[0], p[0], 255),
            4 => (p[0], p[0], p[0], p[1]),
            2 => (p[0], p[1], p[2], 255),
            6 => (p[0], p[1], p[2], p[3]),
            _ => {
                let k = usize::from(p[0]);
                let c = palette
                    .get(k * 3..k * 3 + 3)
                    .ok_or(erreur("palette incomplète"))?;
                (c[0], c[1], c[2], alpha.get(k).copied().unwrap_or(255))
            }
        };
        rvb.extend_from_slice(&[sur_blanc(r, a), sur_blanc(v, a), sur_blanc(b, a)]);
    }
    let pas = l.max(ht).div_ceil(COTE_MAX_PDF).max(1);
    let (nl, nh) = ((l / pas).max(1), (ht / pas).max(1));
    let reduit = if pas == 1 {
        rvb
    } else {
        let mut s = Vec::with_capacity(nl * nh * 3);
        for y in 0..nh {
            for x in 0..nl {
                let mut somme = [0u32; 3];
                let mut n = 0u32;
                for yy in y * pas..((y + 1) * pas).min(ht) {
                    for xx in x * pas..((x + 1) * pas).min(l) {
                        let k = (yy * l + xx) * 3;
                        for c in 0..3 {
                            somme[c] += u32::from(rvb[k + c]);
                        }
                        n += 1;
                    }
                }
                for c in somme {
                    s.push((c / n.max(1)) as u8);
                }
            }
        }
        s
    };
    Ok(Jpeg {
        donnees: reduit,
        largeur: nl as u32,
        hauteur: nh as u32,
        composantes: 3,
        brut: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate::fixtures::zlib_stocke;

    fn png_de_test(l: u32, h: u32, couleur: u8, lignes: &[u8]) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut bloc = |t: &[u8], c: &[u8]| {
            v.extend_from_slice(&(c.len() as u32).to_be_bytes());
            v.extend_from_slice(t);
            v.extend_from_slice(c);
            v.extend_from_slice(&[0; 4]); // CRC non vérifié
        };
        let mut ihdr = l.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, couleur, 0, 0, 0]);
        bloc(b"IHDR", &ihdr);
        bloc(b"IDAT", &zlib_stocke(lignes));
        bloc(b"IEND", &[]);
        v
    }

    #[test]
    fn png_transparent_pose_sur_blanc() {
        // 2 × 1 : rouge opaque, puis noir entièrement transparent.
        let p = png_de_test(2, 1, 6, &[0, 255, 0, 0, 255, 0, 0, 0, 0]);
        let i = lire_image(&p).unwrap();
        assert!(i.brut);
        assert_eq!((i.largeur, i.hauteur), (2, 1));
        assert_eq!(i.donnees, vec![255, 0, 0, 255, 255, 255]);
    }

    #[test]
    fn png_trop_grand_est_reduit_et_les_formes_inconnues_refusees() {
        let ligne = [0u8].iter().copied().chain([128; 1000]).collect::<Vec<_>>();
        let lignes: Vec<u8> = ligne.iter().copied().cycle().take(1001 * 10).collect();
        let i = lire_image(&png_de_test(1000, 10, 0, &lignes)).unwrap();
        assert!(i.largeur <= 480 && i.donnees.len() == (i.largeur * i.hauteur * 3) as usize);
        assert!(lire_image(b"\x89PNG\r\n\x1a\n").is_err());
        assert!(lire_image(b"GIF89a......").is_err());
        assert!(lire_image(&png_de_test(5000, 1, 0, &[0])).is_err());
    }
}
