//! Images incorporées : JPEG repris tel quel (`DCTDecode`) ; PNG décodé par l'`inflate` maison,
//! transparence composée sur blanc, réécrit en `RunLengthDecode` (aucun compresseur : une signature ou
//! un cachet est surtout blanc, le codage par plages suffit).

use crate::inflate::{predicteur_png, zlib};
use crate::jpeg::Jpeg;
use crate::piece::jpeg_nettoye;
use crate::PdfErreur;

/// Plafond de pixels d'une image incorporée (le décodage et le fichier restent petits).
pub const PIXELS_IMAGE_MAX: u64 = 2_000_000;

#[derive(Debug, Clone)]
pub struct Image {
    pub largeur: u32,
    pub hauteur: u32,
    /// 1 = niveaux de gris, 3 = couleur.
    pub composantes: u8,
    pub(crate) filtre: &'static str,
    pub(crate) donnees: Vec<u8>,
}

impl From<Jpeg> for Image {
    fn from(j: Jpeg) -> Image {
        Image {
            largeur: j.largeur,
            hauteur: j.hauteur,
            composantes: j.composantes,
            filtre: if j.brut { "" } else { "DCTDecode" },
            donnees: j.donnees,
        }
    }
}

impl Image {
    /// Lit un JPEG ou un PNG (non entrelacé, 8 bits, ou palette). Les métadonnées ne sont pas reprises.
    pub fn lire(octets: &[u8]) -> Result<Image, PdfErreur> {
        if octets.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
            return lire_png(octets);
        }
        let propre = jpeg_nettoye(octets)
            .map_err(|_| PdfErreur::Image("image illisible : PNG ou JPEG attendu"))?;
        if propre.orientation != 1 {
            return Err(PdfErreur::Image(
                "photo pivotée : enregistrez l'image droite avant de la déposer",
            ));
        }
        let j = Jpeg::lire(&propre.octets)?;
        if u64::from(j.largeur) * u64::from(j.hauteur) > PIXELS_IMAGE_MAX {
            return Err(PdfErreur::Image(
                "image trop grande : 2 millions de points au plus",
            ));
        }
        Ok(j.into())
    }
}

fn lire_png(b: &[u8]) -> Result<Image, PdfErreur> {
    const ILLISIBLE: PdfErreur = PdfErreur::Image("PNG illisible");
    let mut i = 8usize;
    let mut ihdr = None;
    let (mut palette, mut alphas, mut idat) = (Vec::new(), Vec::new(), Vec::new());
    while i + 12 <= b.len() {
        let n = u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
        let t = &b[i + 4..i + 8];
        let d = i
            .checked_add(8)
            .and_then(|x| b.get(x..x.checked_add(n)?))
            .ok_or(ILLISIBLE)?;
        match t {
            b"IHDR" if n == 13 => {
                let l = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
                let h = u32::from_be_bytes([d[4], d[5], d[6], d[7]]);
                if d[10] != 0 || d[11] != 0 || d[12] != 0 {
                    return Err(PdfErreur::Image(
                        "PNG entrelacé non pris en charge : enregistrez-le sans entrelacement",
                    ));
                }
                ihdr = Some((l, h, d[8], d[9]));
            }
            b"PLTE" => palette = d.to_vec(),
            b"tRNS" => alphas = d.to_vec(),
            b"IDAT" => idat.extend_from_slice(d),
            b"IEND" => break,
            _ => {}
        }
        i += 12 + n;
    }
    let (l, h, prof, couleur) = ihdr.ok_or(ILLISIBLE)?;
    if l == 0 || h == 0 || u64::from(l) * u64::from(h) > PIXELS_IMAGE_MAX {
        return Err(PdfErreur::Image(
            "image trop grande : 2 millions de points au plus",
        ));
    }
    let canaux: usize = match (couleur, prof) {
        (0, 8) | (3, 1 | 2 | 4 | 8) => 1,
        (2, 8) => 3,
        (4, 8) => 2,
        (6, 8) => 4,
        _ => {
            return Err(PdfErreur::Image(
                "PNG non pris en charge : enregistrez-le en 8 bits",
            ))
        }
    };
    let (l_u, h_u) = (l as usize, h as usize);
    let ligne = (l_u * canaux * usize::from(prof)).div_ceil(8);
    let brut = zlib(&idat, (ligne + 1) * h_u).map_err(|_| ILLISIBLE)?;
    if brut.len() != (ligne + 1) * h_u {
        return Err(ILLISIBLE);
    }
    let lu = predicteur_png(&brut, l_u, canaux, usize::from(prof)).map_err(|_| ILLISIBLE)?;
    let sortie_canaux: u8 = if matches!(couleur, 0 | 4) { 1 } else { 3 };
    let mut px = Vec::with_capacity(l_u * h_u * usize::from(sortie_canaux));
    let blanc = |v: u8, a: u8| {
        ((u32::from(v) * u32::from(a) + 255 * (255 - u32::from(a)) + 127) / 255) as u8
    };
    for rang in lu.chunks(ligne) {
        match couleur {
            0 => px.extend_from_slice(&rang[..l_u]),
            2 => px.extend_from_slice(&rang[..l_u * 3]),
            4 => px.extend(rang.chunks(2).take(l_u).map(|p| blanc(p[0], p[1]))),
            6 => rang
                .chunks(4)
                .take(l_u)
                .for_each(|p| px.extend([blanc(p[0], p[3]), blanc(p[1], p[3]), blanc(p[2], p[3])])),
            _ => {
                let bits = usize::from(prof);
                for x in 0..l_u {
                    let o = rang[x * bits / 8];
                    let idx = usize::from(
                        (o >> (8 - bits - (x * bits) % 8)) & ((1u16 << bits) - 1) as u8,
                    );
                    let c = palette.get(idx * 3..idx * 3 + 3).ok_or(ILLISIBLE)?;
                    let a = alphas.get(idx).copied().unwrap_or(255);
                    px.extend([blanc(c[0], a), blanc(c[1], a), blanc(c[2], a)]);
                }
            }
        }
    }
    Ok(Image {
        largeur: l,
        hauteur: h,
        composantes: sortie_canaux,
        filtre: "RunLengthDecode",
        donnees: plages(&px),
    })
}

/// Codage `RunLengthDecode` (PDF 32000, § 7.4.5).
fn plages(d: &[u8]) -> Vec<u8> {
    let repete = |i: usize| d[i..].iter().take(128).take_while(|&&x| x == d[i]).count();
    let mut o = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let n = repete(i);
        if n >= 2 {
            o.extend_from_slice(&[(257 - n) as u8, d[i]]);
            i += n;
            continue;
        }
        let debut = i;
        while i < d.len() && i - debut < 128 && repete(i) < 3 {
            i += 1;
        }
        o.push((i - debut - 1) as u8);
        o.extend_from_slice(&d[debut..i]);
    }
    o.push(128);
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inflate::fixtures::zlib_stocke;

    fn png(l: u32, h: u32, couleur: u8, lignes: &[u8]) -> Vec<u8> {
        let bloc = |t: &[u8], d: &[u8]| {
            let mut o = (d.len() as u32).to_be_bytes().to_vec();
            o.extend_from_slice(t);
            o.extend_from_slice(d);
            o.extend_from_slice(&[0; 4]); // somme de contrôle non lue ici
            o
        };
        let mut ihdr = l.to_be_bytes().to_vec();
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, couleur, 0, 0, 0]);
        let mut o = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        o.extend(bloc(b"IHDR", &ihdr));
        o.extend(bloc(b"IDAT", &zlib_stocke(lignes)));
        o.extend(bloc(b"IEND", &[]));
        o
    }

    fn decoder_plages(d: &[u8]) -> Vec<u8> {
        let mut o = Vec::new();
        let mut i = 0;
        while d[i] != 128 {
            let n = d[i] as usize;
            if n < 128 {
                o.extend_from_slice(&d[i + 1..i + 2 + n]);
                i += n + 2;
            } else {
                o.extend(std::iter::repeat(d[i + 1]).take(257 - n));
                i += 2;
            }
        }
        o
    }

    #[test]
    fn png_transparent_compose_sur_blanc() {
        // 2 × 1 RVBA : un pixel noir opaque, un pixel noir transparent.
        let i = Image::lire(&png(2, 1, 6, &[0, 0, 0, 0, 255, 0, 0, 0, 0])).unwrap();
        assert_eq!(
            (i.largeur, i.hauteur, i.composantes, i.filtre),
            (2, 1, 3, "RunLengthDecode")
        );
        assert_eq!(decoder_plages(&i.donnees), vec![0, 0, 0, 255, 255, 255]);
    }

    #[test]
    fn plages_aller_retour() {
        let d: Vec<u8> = (0..1000u32)
            .map(|i| if i < 400 { 255 } else { (i % 7) as u8 / 3 })
            .collect();
        assert_eq!(decoder_plages(&plages(&d)), d);
    }

    #[test]
    fn refus_des_contenus_non_images() {
        assert!(Image::lire(b"%PDF-1.7").is_err());
        assert!(Image::lire(&png(3000, 3000, 2, &[0])).is_err());
        assert!(Image::lire(&png(2, 2, 2, &[0, 1])).is_err());
    }
}
