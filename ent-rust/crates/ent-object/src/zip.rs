//! Archive ZIP minimale, **sans compression** (méthode « stored ») : les pièces d'un dossier sont des PDF
//! et des images, déjà compressés. Noms en UTF-8, pas de ZIP64 : l'appelant borne la taille totale.

use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes256;
use hmac::{Hmac, Mac};
use sha1::Sha1;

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

/// Archive **chiffrée** au format WinZip AE-2 (AES-256, méthode « stored »), lisible par 7-Zip, WinRAR ou Keka avec le mot
/// de passe. Les noms de fichiers restent en clair (format ZIP). `sels` : 16 octets aléatoires par entrée, fournis par
/// l'appelant. Le mot de passe doit être **aléatoire et long** : le format n'étire la clé que 1 000 fois.
pub fn ecrire_chiffre(
    entrees: &[(String, Vec<u8>)],
    mot_de_passe: &str,
    sels: &[[u8; 16]],
) -> Option<Vec<u8>> {
    let total: usize = entrees
        .iter()
        .map(|(n, o)| o.len() + 2 * n.len() + 200)
        .sum();
    if entrees.len() > usize::from(u16::MAX)
        || total > TAILLE_MAX
        || sels.len() < entrees.len()
        || mot_de_passe.is_empty()
    {
        return None;
    }
    // Bit 0 : entrée chiffrée ; 0x0800 : noms en UTF-8.
    const DRAPEAUX: u16 = 0x0801;
    // Champ supplémentaire AES : version AE-2, éditeur « AE », force 3 (256 bits), méthode réelle 0 (stored).
    const EXTRA: [u8; 11] = [0x01, 0x99, 7, 0, 2, 0, b'A', b'E', 3, 0, 0];
    let mut out = Vec::with_capacity(total);
    let mut central = Vec::new();
    for ((nom, octets), sel) in entrees.iter().zip(sels) {
        let decalage = out.len() as u32;
        let mut cles = [0u8; 66];
        pbkdf2_sha1(mot_de_passe.as_bytes(), sel, 1000, &mut cles);
        let mut chiffre = octets.clone();
        ctr_le(&cles[..32], &mut chiffre);
        let code = hmac_sha1(&cles[32..64], &chiffre);
        let taille_chiffree = (16 + 2 + chiffre.len() + 10) as u32;
        let mut commun = Vec::with_capacity(26);
        for v in [51u16, DRAPEAUX, 99, 0, 0x0021] {
            commun.extend_from_slice(&v.to_le_bytes());
        }
        // AE-2 : somme de contrôle à zéro, l'intégrité est portée par le code d'authentification.
        for v in [0u32, taille_chiffree, octets.len() as u32] {
            commun.extend_from_slice(&v.to_le_bytes());
        }
        commun.extend_from_slice(&u16::try_from(nom.len()).ok()?.to_le_bytes());
        commun.extend_from_slice(&(EXTRA.len() as u16).to_le_bytes());

        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&commun);
        out.extend_from_slice(nom.as_bytes());
        out.extend_from_slice(&EXTRA);
        out.extend_from_slice(sel);
        out.extend_from_slice(&cles[64..66]);
        out.extend_from_slice(&chiffre);
        out.extend_from_slice(&code[..10]);

        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&51u16.to_le_bytes());
        central.extend_from_slice(&commun);
        central.extend_from_slice(&[0; 10]);
        central.extend_from_slice(&decalage.to_le_bytes());
        central.extend_from_slice(nom.as_bytes());
        central.extend_from_slice(&EXTRA);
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

fn hmac_sha1(cle: &[u8], donnees: &[u8]) -> [u8; 20] {
    let mut m =
        <Hmac<Sha1> as Mac>::new_from_slice(cle).expect("HMAC accepte toute longueur de clé");
    m.update(donnees);
    m.finalize().into_bytes().into()
}

fn pbkdf2_sha1(mot: &[u8], sel: &[u8], tours: u32, sortie: &mut [u8]) {
    for (i, bloc) in sortie.chunks_mut(20).enumerate() {
        let mut graine = sel.to_vec();
        graine.extend_from_slice(&(i as u32 + 1).to_be_bytes());
        let mut u = hmac_sha1(mot, &graine);
        let mut t = u;
        for _ in 1..tours {
            u = hmac_sha1(mot, &u);
            t.iter_mut().zip(u).for_each(|(a, b)| *a ^= b);
        }
        bloc.copy_from_slice(&t[..bloc.len()]);
    }
}

/// AES-256 en mode compteur, compteur petit-boutiste commençant à 1 (convention WinZip). Symétrique.
fn ctr_le(cle: &[u8], donnees: &mut [u8]) {
    let aes = Aes256::new_from_slice(cle).expect("clé de 32 octets");
    for (i, bloc) in donnees.chunks_mut(16).enumerate() {
        let mut compteur = aes::Block::clone_from_slice(&(i as u128 + 1).to_le_bytes());
        aes.encrypt_block(&mut compteur);
        bloc.iter_mut().zip(compteur).for_each(|(a, b)| *a ^= b);
    }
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

    #[test]
    fn pbkdf2_vecteur_rfc_6070() {
        let mut s = [0u8; 20];
        pbkdf2_sha1(b"password", b"salt", 2, &mut s);
        assert_eq!(s[..4], [0xea, 0x6c, 0x01, 0x4d]);
    }

    #[test]
    fn archive_chiffree_ne_montre_pas_le_contenu() {
        let e = vec![(
            "eleves.jsonl".to_string(),
            b"{\"nom\":\"MARTIN\"}".repeat(10),
        )];
        let z = ecrire_chiffre(&e, "mot-de-passe-long-aleatoire", &[[7; 16]]).unwrap();
        assert!(!z.windows(6).any(|w| w == b"MARTIN"));
        assert_eq!(u16::from_le_bytes([z[8], z[9]]), 99, "méthode AES");
        // Déchiffrement avec le même mot de passe : on retrouve le contenu.
        let debut = 30 + e[0].0.len() + 11 + 16 + 2;
        let mut clair = z[debut..debut + e[0].1.len()].to_vec();
        let mut cles = [0u8; 66];
        pbkdf2_sha1(b"mot-de-passe-long-aleatoire", &[7; 16], 1000, &mut cles);
        ctr_le(&cles[..32], &mut clair);
        assert_eq!(clair, e[0].1);
        assert!(ecrire_chiffre(&e, "", &[[7; 16]]).is_none());
        if let Ok(chemin) = std::env::var("ENT_TEST_ZIP_CHIFFRE") {
            std::fs::write(chemin, &z).unwrap();
        }
    }
}
