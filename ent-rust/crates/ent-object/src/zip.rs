//! Archive ZIP minimale, **sans compression** (méthode « stored ») : les pièces d'un dossier sont des PDF
//! et des images, déjà compressés. Noms en UTF-8, pas de ZIP64 : l'appelant borne la taille totale.

fn crc32(octets: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &o in octets {
        c ^= u32::from(o);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(c & 1));
        }
    }
    !c
}

/// Au-delà, les champs 32 bits du format ne suffisent plus.
pub const TAILLE_MAX: usize = 1 << 30;

/// `None` si l'archive dépasserait les limites du format (65 535 entrées, [`TAILLE_MAX`]).
pub fn ecrire(entrees: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    let total: usize = entrees.iter().map(|(n, o)| o.len() + 2 * n.len() + 100).sum();
    if entrees.len() > usize::from(u16::MAX) || total > TAILLE_MAX {
        return None;
    }
    // 0x0800 : noms en UTF-8. Date fixe au 1er janvier 1980 (la plus ancienne du format).
    const DRAPEAUX: u16 = 0x0800;
    const DATE: u16 = 0x0021;
    let mut out = Vec::with_capacity(total);
    let mut central = Vec::new();
    for (nom, octets) in entrees {
        let decalage = out.len() as u32;
        let (crc, taille) = (crc32(octets), octets.len() as u32);
        let mut commun = Vec::with_capacity(26);
        for v in [20u16, DRAPEAUX, 0, 0, DATE] {
            commun.extend_from_slice(&v.to_le_bytes());
        }
        for v in [crc, taille, taille] {
            commun.extend_from_slice(&v.to_le_bytes());
        }
        commun.extend_from_slice(&u16::try_from(nom.len()).ok()?.to_le_bytes());
        commun.extend_from_slice(&0u16.to_le_bytes());

        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&commun);
        out.extend_from_slice(nom.as_bytes());
        out.extend_from_slice(octets);

        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&commun);
        // Commentaire, disque, attributs internes, attributs externes.
        central.extend_from_slice(&[0; 10]);
        central.extend_from_slice(&decalage.to_le_bytes());
        central.extend_from_slice(nom.as_bytes());
    }
    let (debut, taille) = (out.len() as u32, central.len() as u32);
    let n = entrees.len() as u16;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&taille.to_le_bytes());
    out.extend_from_slice(&debut.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somme_de_controle_de_reference() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn archive_de_deux_fichiers() {
        let z = ecrire(&[("a.txt".into(), b"bonjour".to_vec()), ("é/b".into(), Vec::new())]).unwrap();
        assert_eq!(&z[..4], b"PK\x03\x04");
        let fin = &z[z.len() - 22..];
        assert_eq!(&fin[..4], b"PK\x05\x06");
        assert_eq!(u16::from_le_bytes([fin[10], fin[11]]), 2);
        let debut = u32::from_le_bytes([fin[16], fin[17], fin[18], fin[19]]) as usize;
        assert_eq!(&z[debut..debut + 4], b"PK\x01\x02");
    }
}
