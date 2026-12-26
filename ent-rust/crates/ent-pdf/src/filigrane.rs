//! **Filigrane nominatif** posé sur chaque page d'un PDF produit par ce moteur, par mise à jour incrémentale (socle 7,
//! lot D16) : « Consulté par … le … », en diagonale et à demi transparent. Le fichier d'origine n'est pas modifié. Un PDF
//! d'une autre forme est **refusé** : l'appelant ne le montre alors pas sans filigrane.

use crate::ecrit::{litterale, nb};
use crate::signatures::{dernier, entier_apres, trouver, ErreurSignatures};
use crate::{encoder_winansi, HAUTEUR, LARGEUR};

pub fn filigraner(pdf: &[u8], texte: &str) -> Result<Vec<u8>, ErreurSignatures> {
    let err = ErreurSignatures;
    if !pdf.starts_with(b"%PDF-") {
        return Err(err("ce n'est pas un PDF"));
    }
    let sx = dernier(pdf, b"startxref").ok_or(err("startxref absent"))?;
    let prev = entier_apres(pdf, b"startxref", sx).ok_or(err("startxref illisible"))?;
    let tr = dernier(&pdf[..sx], b"trailer").ok_or(err("trailer absent"))?;
    let trailer = &pdf[tr..sx];
    if trouver(trailer, b"/Encrypt", 0).is_some() {
        return Err(err("PDF chiffré"));
    }
    let mut taille = entier_apres(trailer, b"/Size", 0).ok_or(err("/Size absent"))?;
    let racine = entier_apres(trailer, b"/Root", 0).ok_or(err("/Root absent"))?;
    let info = entier_apres(trailer, b"/Info", 0);
    // La dernière définition d'un objet est la bonne (mises à jour successives).
    let corps_objet = |n: usize| -> Option<&[u8]> {
        let marque = format!("\n{n} 0 obj\n");
        let d = dernier(pdf, marque.as_bytes())? + marque.len();
        let f = trouver(pdf, b"\nendobj", d)?;
        Some(&pdf[d..f])
    };
    let cat = corps_objet(racine).ok_or(err("catalogue introuvable"))?;
    let pages_id = entier_apres(cat, b"/Pages", 0).ok_or(err("/Pages absent"))?;
    let pages = corps_objet(pages_id).ok_or(err("arbre de pages introuvable"))?;
    let k0 = trouver(pages, b"/Kids [", 0).ok_or(err("/Kids absent"))? + b"/Kids [".len();
    let k1 = trouver(pages, b"]", k0).ok_or(err("/Kids illisible"))?;
    let kids = std::str::from_utf8(&pages[k0..k1]).map_err(|_| err("/Kids illisible"))?;
    let ids: Vec<usize> = kids
        .split_whitespace()
        .collect::<Vec<_>>()
        .chunks(3)
        .map(|c| {
            c.first()
                .and_then(|x| x.parse().ok())
                .ok_or(err("/Kids illisible"))
        })
        .collect::<Result<_, _>>()?;
    if ids.is_empty() {
        return Err(err("aucune page"));
    }

    let id_police = taille;
    let id_flux = taille + 1;
    let id_ouverture = taille + 2;
    taille += 3;

    // Trois répétitions à 45°, pour qu'aucune découpe d'une partie de page ne l'efface.
    // Le contenu d'origine est isolé entre `q` et `Q` : une transformation laissée ouverte ne déplace pas la marque.
    let mut c: Vec<u8> = b"Q q /GSW gs 0.45 g\n".to_vec();
    let octets = encoder_winansi(texte);
    for y in [HAUTEUR * 0.08, HAUTEUR * 0.33, HAUTEUR * 0.58] {
        c.extend_from_slice(
            format!(
                "BT /FW 18 Tf 0.707 0.707 -0.707 0.707 {} {} Tm ",
                nb(LARGEUR * 0.14),
                nb(y)
            )
            .as_bytes(),
        );
        litterale(&octets, &mut c);
        c.extend_from_slice(b" Tj ET\n");
    }
    c.extend_from_slice(b"Q\n");

    let mut sortie = pdf.to_vec();
    if !sortie.ends_with(b"\n") {
        sortie.push(b'\n');
    }
    let mut offsets: Vec<(usize, usize)> = Vec::new();
    let mut objet = |sortie: &mut Vec<u8>, n: usize, corps: &[u8]| {
        offsets.push((n, sortie.len()));
        sortie.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        sortie.extend_from_slice(corps);
        sortie.extend_from_slice(b"\nendobj\n");
    };
    objet(
        &mut sortie,
        id_police,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
    );
    let mut flux = format!("<< /Length {} >>\nstream\n", c.len()).into_bytes();
    flux.extend_from_slice(&c);
    flux.extend_from_slice(b"\nendstream");
    objet(&mut sortie, id_flux, &flux);
    objet(
        &mut sortie,
        id_ouverture,
        b"<< /Length 1 >>\nstream\nq\nendstream",
    );
    for id in ids {
        let page = std::str::from_utf8(corps_objet(id).ok_or(err("page introuvable"))?)
            .map_err(|_| err("page illisible"))?;
        let c0 = page.find("/Contents ").ok_or(err("page sans contenu"))? + "/Contents ".len();
        let reste = &page[c0..];
        let (ancien, fin) = if let Some(t) = reste.strip_prefix('[') {
            let f = t.find(']').ok_or(err("contenu illisible"))?;
            (t[..f].trim().to_string(), c0 + f + 2)
        } else {
            let f = reste.find(" R").ok_or(err("contenu illisible"))? + 2;
            (reste[..f].to_string(), c0 + f)
        };
        let neuve = format!("{}[ {id_ouverture} 0 R {ancien} {id_flux} 0 R ]{}", &page[..c0], &page[fin..]);
        if !neuve.contains("/Resources <<") || !neuve.contains("/Font <<") {
            return Err(err("ressources de page inattendues"));
        }
        let neuve = neuve
            .replacen("/Font <<", &format!("/Font << /FW {id_police} 0 R "), 1)
            .replacen(
                "/Resources <<",
                "/Resources << /ExtGState << /GSW << /ca 0.3 >> >>",
                1,
            );
        objet(&mut sortie, id, neuve.as_bytes());
    }
    let xref = sortie.len();
    offsets.sort();
    sortie.extend_from_slice(b"xref\n");
    for (n, o) in &offsets {
        sortie.extend_from_slice(format!("{n} 1\n{o:010} 00000 n \n").as_bytes());
    }
    let info_txt = info.map(|i| format!(" /Info {i} 0 R")).unwrap_or_default();
    sortie.extend_from_slice(
        format!("trailer\n<< /Size {taille} /Root {racine} 0 R{info_txt} /Prev {prev} >>\nstartxref\n{xref}\n%%EOF\n")
            .as_bytes(),
    );
    Ok(sortie)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ajouter_page_signatures, Document, Meta};

    #[test]
    fn chaque_page_porte_le_nom_et_l_original_reste_intact() {
        let mut d = Document::new(Meta::default());
        d.titre("Convocation");
        d.saut_de_page();
        d.paragraphe("Seconde page.");
        let base = ajouter_page_signatures(&d.octets(), "Signatures", &["Vu".into()]).unwrap();
        let f = filigraner(&base, "Consulté par Camille Martin le 26/12/2026").unwrap();
        assert!(f.starts_with(&base));
        let pages = f.windows(9).filter(|w| w == b"/ca 0.3 >").count();
        assert_eq!(pages, 3);
        assert!(filigraner(b"hello", "x").is_err());
    }
}
