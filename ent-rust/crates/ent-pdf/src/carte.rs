//! Cartes d'élève au format carte bancaire (85,6 × 54 mm), huit par page A4, à découper sur le filet.

use crate::code128;
use crate::doc::{Align, Document, Meta};
use crate::habillage::{Couleur, Habillage, Style};
use crate::image::lire_image;
use crate::Police;

/// Ce qu'une carte imprime. Sans photo affichable, la case le dit ; sans badge, pas de code-barres.
#[derive(Debug, Clone, Default)]
pub struct CarteEleve {
    pub nom: String,
    pub prenom: String,
    pub naissance: Option<String>,
    pub classe: String,
    pub photo: Option<Vec<u8>>,
    pub badge: Option<String>,
}

const LARGEUR_CARTE: f32 = 242.65;
const HAUTEUR_CARTE: f32 = 153.07;
const PAR_PAGE: usize = 8;
const GAUCHE: f32 = (595.0 - 2.0 * LARGEUR_CARTE) / 2.0;
const HAUT: f32 = 790.0;
const BANDE: f32 = 34.0;
/// En dessous, un lecteur courant ne sépare plus les barres : seul le numéro est imprimé.
const MODULE_MINI: f32 = 0.6;

pub fn rendre_cartes(
    meta: Meta,
    habillage: &Habillage,
    annee: &str,
    cartes: &[CarteEleve],
) -> Vec<u8> {
    let mut d = Document::new(meta);
    let logo = habillage
        .logo
        .as_deref()
        .and_then(|o| lire_image(o).ok())
        .map(|j| {
            let taille = (j.largeur as f32, j.hauteur as f32);
            d.images.push(j.into());
            (d.images.len() - 1, taille)
        });
    for (n, page) in cartes.chunks(PAR_PAGE).enumerate() {
        if n > 0 {
            d.saut_de_page();
        }
        for (i, c) in page.iter().enumerate() {
            let x = GAUCHE + LARGEUR_CARTE * (i % 2) as f32;
            let y = HAUT - HAUTEUR_CARTE * (i / 2 + 1) as f32;
            carte(&mut d, habillage, annee, c, logo, x, y);
        }
        // Le curseur descend pour que le saut de page suivant prenne effet.
        d.descendre_a(HAUT - HAUTEUR_CARTE * 4.0);
    }
    d.octets()
}

/// La plus grande taille (jusqu'à `taille`) à laquelle le texte tient sur `largeur`.
fn ajuster(d: &Document, texte: &str, police: Police, taille: f32, largeur: f32) -> f32 {
    let t: Vec<char> = texte.chars().collect();
    let l = d.moteur.largeur(police, &t, taille);
    if l <= largeur {
        taille
    } else {
        (taille * largeur / l * 0.98).max(5.0)
    }
}

#[allow(clippy::too_many_arguments)]
fn ligne(
    d: &mut Document,
    texte: &str,
    x0: f32,
    x1: f32,
    base: f32,
    police: Police,
    taille: f32,
    couleur: Couleur,
) {
    let taille = ajuster(d, texte, police, taille, x1 - x0);
    d.texte_a(texte, x0, x1, base, police, taille, Align::Gauche, couleur);
}

fn carte(
    d: &mut Document,
    h: &Habillage,
    annee: &str,
    c: &CarteEleve,
    logo: Option<(usize, (f32, f32))>,
    x: f32,
    y: f32,
) {
    let (droite, haut) = (x + LARGEUR_CARTE, y + HAUTEUR_CARTE);
    let accent = h.accent();
    let encre = if h.style == Style::Epure {
        d.trait_libre(x, haut - BANDE, droite, haut - BANDE, 1.0, accent, false);
        Couleur::NOIR
    } else {
        d.fond(x, haut - BANDE, LARGEUR_CARTE, BANDE, accent);
        Couleur::BLANC
    };
    let mut texte_x = x + 8.0;
    if let Some((idx, (l, ht))) = logo {
        let k = (40.0 / l).min(24.0 / ht);
        let (l, ht) = (l * k, ht * k);
        d.fond(x + 6.0, haut - BANDE + 3.0, l + 4.0, 28.0, Couleur::BLANC);
        let page = d.pages.len() - 1;
        d.poser_image_page(page, idx, x + 8.0, haut - BANDE / 2.0 - ht / 2.0, l, ht);
        texte_x = x + l + 16.0;
    }
    let fin = droite - 8.0;
    ligne(
        d,
        &h.etablissement,
        texte_x,
        fin,
        haut - 14.0,
        Police::HelveticaGras,
        9.5,
        encre,
    );
    let surtitre = format!("Carte d'élève {annee}");
    ligne(
        d,
        &surtitre,
        texte_x,
        fin,
        haut - 27.0,
        Police::Helvetica,
        8.0,
        encre,
    );

    let (px, py, pl, ph) = (x + 8.0, y + 31.0, 62.0, haut - BANDE - 8.0 - (y + 31.0));
    match c.photo.as_deref().and_then(|o| lire_image(o).ok()) {
        Some(j) => {
            let (l, ht) = (j.largeur as f32, j.hauteur as f32);
            let k = (pl / l).min(ph / ht);
            let (l, ht) = (l * k, ht * k);
            d.images.push(j.into());
            let idx = d.images.len() - 1;
            let page = d.pages.len() - 1;
            d.poser_image_page(page, idx, px + (pl - l) / 2.0, py + (ph - ht) / 2.0, l, ht);
        }
        None => {
            d.fond(px, py, pl, ph, Couleur::gris(0.93));
            let gris = Couleur::gris(0.45);
            d.texte_a(
                "Sans photo",
                px,
                px + pl,
                py + ph / 2.0,
                Police::Helvetica,
                7.0,
                Align::Centre,
                gris,
            );
        }
    }

    let tx = px + pl + 8.0;
    let nom = c.nom.to_uppercase();
    ligne(
        d,
        &nom,
        tx,
        fin,
        haut - BANDE - 17.0,
        Police::HelveticaGras,
        12.0,
        Couleur::NOIR,
    );
    ligne(
        d,
        &c.prenom,
        tx,
        fin,
        haut - BANDE - 31.0,
        Police::Helvetica,
        11.0,
        Couleur::NOIR,
    );
    if let Some(n) = &c.naissance {
        let t = format!("Né(e) le {n}");
        ligne(
            d,
            &t,
            tx,
            fin,
            haut - BANDE - 46.0,
            Police::Helvetica,
            8.0,
            Couleur::NOIR,
        );
    }
    let classe = format!("Classe {}", c.classe);
    ligne(
        d,
        &classe,
        tx,
        fin,
        haut - BANDE - 58.0,
        Police::HelveticaGras,
        9.0,
        Couleur::NOIR,
    );

    if let Some(badge) = c.badge.as_deref().map(str::trim).filter(|b| !b.is_empty()) {
        if let Some(largeurs) = code128::largeurs(badge) {
            barres(d, &largeurs, tx - 4.0, fin + 4.0, y + 16.0, 22.0);
        }
        let n = format!("Badge {badge}");
        ligne(
            d,
            &n,
            tx,
            fin,
            y + 7.0,
            Police::Helvetica,
            7.0,
            Couleur::NOIR,
        );
    }

    // Filet de découpe.
    let gris = Couleur::gris(0.6);
    for (x0, y0, x1, y1) in [
        (x, y, droite, y),
        (x, haut, droite, haut),
        (x, y, x, haut),
        (droite, y, droite, haut),
    ] {
        d.trait_libre(x0, y0, x1, y1, 0.4, gris, true);
    }
}

/// Barres noires centrées entre `x0` et `x1`, avec dix modules de blanc de chaque côté.
fn barres(d: &mut Document, largeurs: &[u8], x0: f32, x1: f32, y: f32, hauteur: f32) {
    let modules: u32 = largeurs.iter().map(|&l| u32::from(l)).sum();
    let module = ((x1 - x0) / (modules + 20) as f32).min(1.1);
    if module < MODULE_MINI {
        return;
    }
    let mut x = x0 + ((x1 - x0) - module * modules as f32) / 2.0;
    for (i, &l) in largeurs.iter().enumerate() {
        let large = module * f32::from(l);
        if i % 2 == 0 {
            d.fond(x, y, large, hauteur, Couleur::NOIR);
        }
        x += large;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huit_cartes_par_page_avec_ou_sans_badge() {
        let cartes: Vec<CarteEleve> = (0..9)
            .map(|i| CarteEleve {
                nom: "Nom-Composé-Extrêmement-Long-De-Famille".into(),
                prenom: format!("Prénom {i}"),
                classe: "3C".into(),
                badge: (i % 2 == 0).then(|| format!("B{i:05}")),
                ..CarteEleve::default()
            })
            .collect();
        let pdf = rendre_cartes(
            Meta::default(),
            &Habillage::simple("Collège"),
            "2026-2027",
            &cartes,
        );
        assert!(pdf.starts_with(b"%PDF"));
        assert!(String::from_utf8_lossy(&pdf).contains("/Count 2 >>"));
    }
}
