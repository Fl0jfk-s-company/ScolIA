//! Mise en page : pages A4, en-tête et pied répétés, « Page n sur N », paragraphes,
//! tableaux à en-tête répété, images JPEG et PNG, QR code vectoriel.

use crate::afm::{largeur, Police};
use crate::ecrit::{chaine_texte, nb, Ecrivain};
use crate::fonte::{Mode, Moteur};
use crate::habillage::{Couleur, Pose, Style};
use crate::image_incorporee::Image;
use crate::jpeg::Jpeg;
use crate::qr::Qr;
use crate::PdfErreur;

pub const LARGEUR: f32 = 595.0;
pub const HAUTEUR: f32 = 842.0;
pub const MARGE_G: f32 = 56.0;
pub const MARGE_D: f32 = 539.0;
const BAS: f32 = 64.0;
const HAUT_SANS_EN_TETE: f32 = 786.0;
const HAUT_AVEC_EN_TETE: f32 = 748.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Gauche,
    Centre,
    Droite,
}

/// Date de création (UTC) écrite dans les métadonnées ; absente = rendu déterministe sans date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateHeure {
    pub an: u16,
    pub mois: u8,
    pub jour: u8,
    pub heure: u8,
    pub minute: u8,
    pub seconde: u8,
}

#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub titre: String,
    pub auteur: String,
    pub creation: Option<DateHeure>,
}

#[derive(Debug, Clone)]
pub struct Colonne {
    pub titre: String,
    /// Largeur relative (les poids sont normalisés sur la largeur utile).
    pub poids: f32,
    pub align: Align,
}

impl Colonne {
    pub fn new(titre: &str, poids: f32, align: Align) -> Colonne {
        Colonne {
            titre: titre.into(),
            poids,
            align,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Ligne {
    pub cellules: Vec<String>,
    pub gras: bool,
}

impl Ligne {
    pub fn new<S: Into<String>>(cellules: Vec<S>) -> Ligne {
        Ligne {
            cellules: cellules.into_iter().map(Into::into).collect(),
            gras: false,
        }
    }
    pub fn grasse<S: Into<String>>(cellules: Vec<S>) -> Ligne {
        Ligne {
            cellules: cellules.into_iter().map(Into::into).collect(),
            gras: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tableau {
    pub colonnes: Vec<Colonne>,
    pub lignes: Vec<Ligne>,
    pub taille: f32,
}

impl Tableau {
    pub fn new(colonnes: Vec<Colonne>) -> Tableau {
        Tableau {
            colonnes,
            lignes: Vec::new(),
            taille: 9.5,
        }
    }
}

pub(crate) struct Page {
    pub(crate) contenu: Vec<u8>,
    pub(crate) images: Vec<usize>,
}

pub struct Document {
    meta: Meta,
    pub(crate) moteur: Moteur,
    en_tete: Option<String>,
    logo: Option<usize>,
    pub(crate) pied: String,
    pub(crate) pages: Vec<Page>,
    pub(crate) images: Vec<Image>,
    pub(crate) y: f32,
    pub(crate) pose: Option<Pose>,
    /// Première page de chaque document d'un fichier groupé : en-tête complet et pagination propre.
    pub(crate) sections: Vec<usize>,
    /// Pied propre à une section (clé : sa première page) ; sinon celui du document.
    pub(crate) pieds_sections: std::collections::BTreeMap<usize, String>,
    /// Document à l'échelle (gabarit à découper) : ni en-tête, ni pied, et le lecteur PDF ne doit pas ajuster à la page.
    pub(crate) taille_reelle: bool,
}

/// Coupe un texte WinAnsi aux mots pour tenir dans `max` points ; un mot trop long est tranché.
pub fn couper(police: Police, taille: f32, texte: &[u8], max: f32) -> Vec<Vec<u8>> {
    couper_avec(texte, b' ', b'\n', max, |t| largeur(police, t, taille))
}

/// Coupe générique : `mesure` donne la largeur d'une suite d'éléments.
pub(crate) fn couper_avec<T: Copy + PartialEq>(
    texte: &[T],
    espace: T,
    saut: T,
    max: f32,
    mesure: impl Fn(&[T]) -> f32,
) -> Vec<Vec<T>> {
    let mut lignes: Vec<Vec<T>> = Vec::new();
    for para in texte.split(|&b| b == saut) {
        let mut courant: Vec<T> = Vec::new();
        for mot in para.split(|&b| b == espace).filter(|m| !m.is_empty()) {
            let mut mot: &[T] = mot;
            while mesure(mot) > max && mot.len() > 1 {
                // Plus grand préfixe qui tient.
                let mut k = 1;
                while k < mot.len() && mesure(&mot[..k + 1]) <= max {
                    k += 1;
                }
                if !courant.is_empty() {
                    lignes.push(std::mem::take(&mut courant));
                }
                lignes.push(mot[..k].to_vec());
                mot = &mot[k..];
            }
            if mot.is_empty() {
                continue;
            }
            let mut essai = courant.clone();
            if !essai.is_empty() {
                essai.push(espace);
            }
            essai.extend_from_slice(mot);
            if !courant.is_empty() && mesure(&essai) > max {
                lignes.push(std::mem::take(&mut courant));
                courant = mot.to_vec();
            } else {
                courant = essai;
            }
        }
        lignes.push(courant);
    }
    while lignes.len() > 1 && lignes.last().is_some_and(|l| l.is_empty()) {
        lignes.pop();
    }
    lignes
}

impl Document {
    pub fn new(meta: Meta) -> Document {
        Document {
            meta,
            moteur: Moteur::new(Mode::Incorpore),
            en_tete: None,
            logo: None,
            pied: String::new(),
            pages: vec![Page {
                contenu: Vec::new(),
                images: Vec::new(),
            }],
            images: Vec::new(),
            y: HAUT_SANS_EN_TETE,
            pose: None,
            sections: vec![0],
            pieds_sections: std::collections::BTreeMap::new(),
            taille_reelle: false,
        }
    }

    /// Repli : polices standard Helvetica/Times en WinAnsi au lieu de la police incorporée
    /// (à appeler avant tout contenu). Les caractères hors table y sont translittérés.
    pub fn avec_polices_standard(mut self) -> Document {
        self.moteur = Moteur::new(Mode::Standard);
        self
    }

    /// Avertissements accumulés (caractères absents de la police, etc.), sans données nominatives.
    pub fn avertissements(&self) -> &[String] {
        self.moteur.avertissements()
    }

    /// Texte d'en-tête répété sur chaque page (à définir avant le contenu).
    pub fn avec_en_tete(mut self, texte: &str) -> Document {
        self.en_tete = Some(texte.to_string());
        self.y = HAUT_AVEC_EN_TETE;
        self
    }

    /// Logo JPEG répété en en-tête (à définir avant le contenu).
    pub fn avec_logo(mut self, jpeg: &[u8]) -> Result<Document, PdfErreur> {
        self.images.push(Jpeg::lire(jpeg)?.into());
        self.logo = Some(self.images.len() - 1);
        self.y = HAUT_AVEC_EN_TETE;
        Ok(self)
    }

    /// Texte de pied de page (à gauche) ; « Page n sur N » est toujours à droite.
    pub fn avec_pied(mut self, texte: &str) -> Document {
        self.pied = texte.to_string();
        self
    }

    fn haut(&self) -> f32 {
        if let Some(p) = &self.pose {
            return p.haut(self.sections.contains(&(self.pages.len() - 1)));
        }
        if self.en_tete.is_some() || self.logo.is_some() {
            HAUT_AVEC_EN_TETE
        } else {
            HAUT_SANS_EN_TETE
        }
    }

    pub(crate) fn page(&mut self) -> &mut Page {
        self.pages.last_mut().unwrap()
    }

    pub(crate) fn nouvelle_page(&mut self) {
        self.pages.push(Page {
            contenu: Vec::new(),
            images: Vec::new(),
        });
        self.y = self.haut();
    }

    /// Passe à la page suivante si `h` points ne tiennent plus.
    pub(crate) fn assurer(&mut self, h: f32) {
        if self.y - h < BAS && self.y < self.haut() {
            self.nouvelle_page();
        }
    }

    /// Nouveau document dans le même fichier, avec son propre pied (bulletins imprimés en un seul fichier).
    pub fn nouvelle_section_avec_pied(&mut self, pied: &str) {
        self.pieds_sections.insert(self.pages.len(), pied.to_string());
        self.nouvelle_section();
    }

    /// Pied de la page `i` : celui de sa section.
    pub(crate) fn pied_de_page(&self, i: usize) -> String {
        self.pieds_sections.range(..=i).next_back().map_or_else(|| self.pied.clone(), |(_, p)| p.clone())
    }

    /// Ouvre un nouveau document dans le même fichier (impression groupée).
    pub(crate) fn nouvelle_section(&mut self) {
        self.sections.push(self.pages.len());
        self.pages.push(Page {
            contenu: Vec::new(),
            images: Vec::new(),
        });
        self.y = self.haut();
    }

    pub fn saut_de_page(&mut self) {
        if self.y < self.haut() {
            self.nouvelle_page();
        }
    }

    pub fn espace(&mut self, h: f32) {
        self.y -= h;
    }

    /// Écrit un texte sur la page courante.
    pub(crate) fn ecrire_texte(
        &mut self,
        x: f32,
        base: f32,
        police: Police,
        taille: f32,
        t: &[char],
    ) {
        let page = self.pages.last_mut().unwrap();
        self.moteur
            .emettre(&mut page.contenu, x, base, police, taille, t);
    }

    pub(crate) fn x_aligne(
        &self,
        police: Police,
        taille: f32,
        t: &[char],
        align: Align,
        x0: f32,
        x1: f32,
    ) -> f32 {
        let l = self.moteur.largeur(police, t, taille);
        match align {
            Align::Gauche => x0,
            Align::Centre => x0 + ((x1 - x0) - l) / 2.0,
            Align::Droite => x1 - l,
        }
    }

    pub(crate) fn couper_txt(
        &self,
        police: Police,
        taille: f32,
        t: &[char],
        max: f32,
    ) -> Vec<Vec<char>> {
        couper_avec(t, ' ', '\n', max, |x| {
            self.moteur.largeur(police, x, taille)
        })
    }

    /// Paragraphe avec retour à la ligne automatique et saut de page.
    pub fn texte(&mut self, texte: &str, police: Police, taille: f32, align: Align) {
        let t = self.moteur.preparer(texte);
        let lignes = self.couper_txt(police, taille, &t, MARGE_D - MARGE_G);
        let inter = taille * 1.3;
        for l in lignes {
            self.assurer(inter);
            let x = self.x_aligne(police, taille, &l, align, MARGE_G, MARGE_D);
            let base = self.y - taille;
            self.ecrire_texte(x, base, police, taille, &l);
            self.y -= inter;
        }
    }

    pub fn titre(&mut self, texte: &str) {
        if self.pose.is_some() {
            return self.titre_habille(texte);
        }
        self.assurer(40.0);
        self.texte(texte, Police::HelveticaGras, 17.0, Align::Gauche);
        self.y -= 4.0;
    }

    pub fn sous_titre(&mut self, texte: &str) {
        if self.pose.is_some() {
            return self.sous_titre_habille(texte);
        }
        self.y -= 6.0;
        self.assurer(40.0);
        self.texte(texte, Police::HelveticaGras, 12.0, Align::Gauche);
        self.y -= 2.0;
    }

    pub fn paragraphe(&mut self, texte: &str) {
        self.texte(texte, Police::Helvetica, 10.5, Align::Gauche);
    }

    /// Libellé à gauche (coupé aux mots), valeur alignée à droite sur la première ligne.
    pub fn ligne_droite(&mut self, gauche: &str, droite: &str, gras: bool) {
        let police = if gras {
            Police::HelveticaGras
        } else {
            Police::Helvetica
        };
        let t = 10.5;
        let d = self.moteur.preparer(droite);
        let ld = self.moteur.largeur(police, &d, t);
        let max = (MARGE_D - MARGE_G) - ld - 12.0;
        let g = self.moteur.preparer(gauche);
        let lignes = self.couper_txt(police, t, &g, max.max(60.0));
        let inter = t * 1.3;
        for (i, l) in lignes.iter().enumerate() {
            self.assurer(inter);
            let base = self.y - t;
            let dx = if i == 0 { 0.0 } else { 12.0 };
            self.ecrire_texte(MARGE_G + dx, base, police, t, l);
            if i == 0 {
                self.ecrire_texte(MARGE_D - ld, base, police, t, &d);
            }
            self.y -= inter;
        }
    }

    /// Filet horizontal sur toute la largeur utile.
    pub fn filet(&mut self) {
        self.assurer(6.0);
        let y = self.y - 3.0;
        if self.pose.is_some() {
            let accent = self.accent().teinte(0.55);
            self.trait_libre(MARGE_G, y, MARGE_D, y, 0.6, accent, false);
            self.y -= 8.0;
            return;
        }
        let c = format!(
            "0.5 w 0.6 G {} {} m {} {} l S 0 G\n",
            nb(MARGE_G),
            nb(y),
            nb(MARGE_D),
            nb(y)
        );
        self.page().contenu.extend_from_slice(c.as_bytes());
        self.y -= 8.0;
    }

    fn poser_image(&mut self, idx: usize, x: f32, y: f32, w: f32, h: f32) {
        let derniere = self.pages.len() - 1;
        self.poser_image_page(derniere, idx, x, y, w, h);
    }

    pub(crate) fn poser_image_page(
        &mut self,
        page: usize,
        idx: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) {
        let p = &mut self.pages[page];
        if !p.images.contains(&idx) {
            p.images.push(idx);
        }
        let c = format!(
            "q {} 0 0 {} {} {} cm /Im{} Do Q\n",
            nb(w),
            nb(h),
            nb(x),
            nb(y),
            idx + 1
        );
        p.contenu.extend_from_slice(c.as_bytes());
    }

    /// Image JPEG en ligne, de largeur `largeur_pt` (hauteur proportionnelle).
    pub fn image(&mut self, jpeg: &[u8], largeur_pt: f32, align: Align) -> Result<(), PdfErreur> {
        let j = Jpeg::lire(jpeg)?;
        let (w, h) = (largeur_pt, largeur_pt * j.hauteur as f32 / j.largeur as f32);
        self.images.push(j.into());
        let idx = self.images.len() - 1;
        self.assurer(h + 6.0);
        let x = match align {
            Align::Gauche => MARGE_G,
            Align::Centre => MARGE_G + ((MARGE_D - MARGE_G) - w) / 2.0,
            Align::Droite => MARGE_D - w,
        };
        let y = self.y - h;
        self.poser_image(idx, x, y, w, h);
        self.y = y - 6.0;
        Ok(())
    }

    /// Des images côte à côte, chacune sous sa légende et contenue dans `boite` (largeur, hauteur).
    pub fn images_legendees(&mut self, images: &[(&str, &Image)], boite: (f32, f32)) {
        let (l, h) = boite;
        self.assurer(h + 24.0);
        let haut = self.y;
        for (k, (legende, image)) in images.iter().enumerate() {
            let x = MARGE_G + k as f32 * (l + 24.0);
            let echelle = (l / image.largeur as f32).min(h / image.hauteur as f32);
            let (w, hi) = (image.largeur as f32 * echelle, image.hauteur as f32 * echelle);
            let texte = self.moteur.preparer(legende);
            let mut c = Vec::new();
            self.moteur.emettre(&mut c, x, haut - 10.0, Police::Helvetica, 9.0, &texte);
            if let Some(p) = self.pages.last_mut() {
                p.contenu.extend_from_slice(&c);
            }
            self.images.push((*image).clone());
            let idx = self.images.len() - 1;
            self.poser_image(idx, x, haut - 16.0 - hi, w, hi);
        }
        self.y = haut - 16.0 - h - 8.0;
    }

    /// QR code vectoriel carré de `cote` points (zone de silence de 4 modules comprise).
    pub fn qr(&mut self, donnees: &str, cote: f32, align: Align) -> Result<(), PdfErreur> {
        let q = Qr::encoder(donnees.as_bytes())?;
        self.assurer(cote + 6.0);
        let x = match align {
            Align::Gauche => MARGE_G,
            Align::Centre => MARGE_G + ((MARGE_D - MARGE_G) - cote) / 2.0,
            Align::Droite => MARGE_D - cote,
        };
        let y = self.y - cote;
        Self::dessiner_qr(&mut self.page().contenu, &q, x, y, cote);
        self.y = y - 6.0;
        Ok(())
    }

    /// QR à une position absolue (coin bas gauche), sans toucher au curseur.
    pub fn qr_absolu(&mut self, donnees: &str, x: f32, y: f32, cote: f32) -> Result<(), PdfErreur> {
        let q = Qr::encoder(donnees.as_bytes())?;
        Self::dessiner_qr(&mut self.page().contenu, &q, x, y, cote);
        Ok(())
    }

    fn dessiner_qr(page: &mut Vec<u8>, q: &Qr, x: f32, y: f32, cote: f32) {
        let n = q.taille();
        let m = cote / (n as f32 + 8.0);
        let mut c = String::new();
        c.push_str(&format!(
            "q 1 g {} {} {} {} re f 0 g\n",
            nb(x),
            nb(y),
            nb(cote),
            nb(cote)
        ));
        for r in 0..n {
            for k in 0..n {
                if q.module(k, r) {
                    let px = x + (k as f32 + 4.0) * m;
                    let py = y + cote - (r as f32 + 5.0) * m;
                    c.push_str(&format!("{} {} {} {} re\n", nb(px), nb(py), nb(m), nb(m)));
                }
            }
        }
        c.push_str("f Q\n");
        page.extend_from_slice(c.as_bytes());
    }

    #[allow(clippy::too_many_arguments)]
    fn rangee(
        &mut self,
        cols: &[Colonne],
        larg: &[f32],
        taille: f32,
        cellules: &[Vec<Vec<char>>],
        debut: usize,
        k: usize,
        police: Police,
        fond: bool,
    ) {
        const PAD: f32 = 4.0;
        let inter = taille * 1.25;
        let h = k as f32 * inter + 2.0 * PAD;
        let top = self.y;
        let mut x = MARGE_G;
        let mut c = Vec::new();
        let style = self.style();
        let accent = self.accent();
        for (i, col) in cols.iter().enumerate() {
            if let Some(s) = style {
                // Document habillé : filets horizontaux, en-tête aux couleurs du style.
                if fond {
                    let teinte = match s {
                        Style::Contemporain => Some(accent),
                        Style::Classique => Some(accent.teinte(0.10)),
                        Style::Epure => None,
                    };
                    if let Some(t) = teinte {
                        let r = format!(
                            "q {} {} {} {} {} re f Q\n",
                            t.remplissage(),
                            nb(x),
                            nb(top - h),
                            nb(larg[i]),
                            nb(h)
                        );
                        c.extend_from_slice(r.as_bytes());
                    }
                }
                let (ep, coul) = match (s, fond) {
                    (Style::Epure, true) => (1.0, Couleur::NOIR),
                    (Style::Classique, _) => (0.5, accent.teinte(0.45)),
                    _ => (0.4, Couleur::gris(0.75)),
                };
                let r = format!(
                    "q {} w {} {} {} m {} {} l S Q\n",
                    nb(ep),
                    coul.trait_(),
                    nb(x),
                    nb(top - h),
                    nb(x + larg[i]),
                    nb(top - h)
                );
                c.extend_from_slice(r.as_bytes());
            } else if fond {
                let r = format!(
                    "0.9 g {} {} {} {} re f 0 g\n",
                    nb(x),
                    nb(top - h),
                    nb(larg[i]),
                    nb(h)
                );
                c.extend_from_slice(r.as_bytes());
            }
            if style.is_none() {
                let r = format!(
                    "0.5 w 0.4 G {} {} {} {} re S 0 G\n",
                    nb(x),
                    nb(top - h),
                    nb(larg[i]),
                    nb(h)
                );
                c.extend_from_slice(r.as_bytes());
            }
            let blanc = fond && style == Some(Style::Contemporain);
            if blanc {
                c.extend_from_slice(b"1 g\n");
            }
            for (j, l) in cellules[i].iter().skip(debut).take(k).enumerate() {
                let lx = self.x_aligne(police, taille, l, col.align, x + PAD, x + larg[i] - PAD);
                let base = top - PAD - taille - j as f32 * inter - (inter - taille) / 2.0 + 1.0;
                self.moteur.emettre(&mut c, lx, base, police, taille, l);
            }
            if blanc {
                c.extend_from_slice(b"0 g\n");
            }
            x += larg[i];
        }
        self.page().contenu.extend_from_slice(&c);
        self.y = top - h;
    }

    /// Tableau : en-tête répété à chaque page, cellules sur plusieurs lignes, bordures.
    /// Une rangée plus haute qu'une page est coupée ligne à ligne.
    pub fn tableau(&mut self, t: &Tableau) {
        const PAD: f32 = 4.0;
        let n = t.colonnes.len();
        if n == 0 {
            return;
        }
        let util = MARGE_D - MARGE_G;
        let somme: f32 = t.colonnes.iter().map(|c| c.poids).sum::<f32>().max(0.001);
        let larg: Vec<f32> = t.colonnes.iter().map(|c| util * c.poids / somme).collect();
        let inter = t.taille * 1.25;
        let decouper =
            |this: &mut Document, cellules: &[String], police: Police| -> Vec<Vec<Vec<char>>> {
                (0..n)
                    .map(|i| {
                        let txt = cellules.get(i).map(String::as_str).unwrap_or("");
                        let prep = this.moteur.preparer(txt);
                        this.couper_txt(police, t.taille, &prep, larg[i] - 2.0 * PAD)
                    })
                    .collect()
            };
        let titres: Vec<String> = t.colonnes.iter().map(|c| c.titre.clone()).collect();
        let entete = decouper(self, &titres, Police::HelveticaGras);
        let k_entete = entete.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let h_entete = k_entete as f32 * inter + 2.0 * PAD;
        let corps_max = self.haut() - BAS;
        let mut page_entete: Option<usize> = None;

        self.assurer(h_entete + inter + 2.0 * PAD);
        if t.lignes.is_empty() {
            self.rangee(
                &t.colonnes,
                &larg,
                t.taille,
                &entete,
                0,
                k_entete,
                Police::HelveticaGras,
                true,
            );
            self.y -= 8.0;
            return;
        }
        for ligne in &t.lignes {
            let police = if ligne.gras {
                Police::HelveticaGras
            } else {
                Police::Helvetica
            };
            let cellules = decouper(self, &ligne.cellules, police);
            let total = cellules.iter().map(Vec::len).max().unwrap_or(1).max(1);
            let mut fait = 0;
            while fait < total {
                let courante = self.pages.len() - 1;
                let besoin_entete = page_entete != Some(courante);
                let dispo = self.y - BAS - if besoin_entete { h_entete } else { 0.0 };
                let reste = total - fait;
                let h_reste = reste as f32 * inter + 2.0 * PAD;
                let en_haut = self.y >= self.haut() - 0.01;
                let k;
                if h_reste <= dispo {
                    k = reste;
                } else if fait == 0 && !en_haut && h_reste <= corps_max - h_entete {
                    self.nouvelle_page();
                    continue;
                } else {
                    let possible = ((dispo - 2.0 * PAD) / inter).floor();
                    if possible >= 1.0 {
                        k = (possible as usize).min(reste);
                    } else if !en_haut {
                        self.nouvelle_page();
                        continue;
                    } else {
                        k = 1;
                    }
                }
                if besoin_entete {
                    self.rangee(
                        &t.colonnes,
                        &larg,
                        t.taille,
                        &entete,
                        0,
                        k_entete,
                        Police::HelveticaGras,
                        true,
                    );
                    page_entete = Some(courante);
                }
                self.rangee(
                    &t.colonnes,
                    &larg,
                    t.taille,
                    &cellules,
                    fait,
                    k,
                    police,
                    false,
                );
                fait += k;
                if fait < total {
                    self.nouvelle_page();
                }
            }
        }
        self.y -= 8.0;
    }

    fn ecrire_info(&self, e: &mut Ecrivain) -> usize {
        let mut d = b"<< /Title ".to_vec();
        d.extend_from_slice(&chaine_texte(&self.meta.titre));
        d.extend_from_slice(b" /Author ");
        d.extend_from_slice(&chaine_texte(&self.meta.auteur));
        d.extend_from_slice(b" /Producer (ent-pdf)");
        if let Some(t) = self.meta.creation {
            d.extend_from_slice(
                format!(
                    " /CreationDate (D:{:04}{:02}{:02}{:02}{:02}{:02}Z)",
                    t.an, t.mois, t.jour, t.heure, t.minute, t.seconde
                )
                .as_bytes(),
            );
        }
        d.extend_from_slice(b" >>");
        e.objet(&d)
    }

    /// Assemble le fichier PDF.
    pub fn octets(self) -> Vec<u8> {
        self.octets_avec_avertissements().0
    }

    /// Assemble le fichier PDF et rend les avertissements ; ils sont aussi écrits sur la
    /// sortie d'erreur (un caractère jamais rendu en « ? » sans trace).
    pub fn octets_avec_avertissements(mut self) -> (Vec<u8>, Vec<String>) {
        let n = self.pages.len();
        let en_tete = self.en_tete.clone().map(|t| self.moteur.preparer(&t));
        // Habillage de chaque page : en-tête, filets, pied, numérotation.
        for i in 0..n {
            if self.taille_reelle {
                continue;
            }
            if self.pose.is_some() {
                self.habiller_page(i, n);
                continue;
            }
            let mut c: Vec<u8> = Vec::new();
            if self.en_tete.is_some() || self.logo.is_some() {
                let mut x = MARGE_G;
                let haut = HAUTEUR - 30.0;
                if let Some(l) = self.logo {
                    let (lj, hj) = (self.images[l].largeur as f32, self.images[l].hauteur as f32);
                    let mut w = 34.0 * lj / hj;
                    if w > 120.0 {
                        w = 120.0;
                    }
                    let h = w * hj / lj;
                    self.poser_image_page(i, l, x, haut - h, w, h);
                    x += w + 12.0;
                }
                if let Some(t) = &en_tete {
                    self.moteur
                        .emettre(&mut c, x, haut - 22.0, Police::HelveticaGras, 11.0, t);
                }
                let f = format!(
                    "0.5 w 0.6 G {} {} m {} {} l S 0 G\n",
                    nb(MARGE_G),
                    nb(HAUTEUR - 72.0),
                    nb(MARGE_D),
                    nb(HAUTEUR - 72.0)
                );
                c.extend_from_slice(f.as_bytes());
            }
            let f = format!(
                "0.5 w 0.6 G {} 50 m {} 50 l S 0 G\n",
                nb(MARGE_G),
                nb(MARGE_D)
            );
            c.extend_from_slice(f.as_bytes());
            let pied = self.pied_de_page(i);
            let pied = self.moteur.preparer(&pied);
            self.moteur
                .emettre(&mut c, MARGE_G, 36.0, Police::Helvetica, 8.0, &pied);
            let debut = self.sections.iter().rev().find(|&&d| d <= i).copied().unwrap_or(0);
            let fin = self.sections.iter().find(|&&d| d > i).copied().unwrap_or(n);
            let num = self.moteur.preparer(&format!("Page {} sur {}", i - debut + 1, fin - debut));
            let x = MARGE_D - self.moteur.largeur(Police::Helvetica, &num, 8.0);
            self.moteur
                .emettre(&mut c, x, 36.0, Police::Helvetica, 8.0, &num);
            self.pages[i].contenu.extend_from_slice(&c);
        }

        let mut e = Ecrivain::nouveau();
        // 1 catalogue, 2 pages, 3 info, polices, puis images, puis (page, flux) par page.
        let n_images = self.images.len();
        let id_images = 4 + self.moteur.nb_objets_polices();
        let premiere_page = id_images + n_images;
        if self.taille_reelle {
            e.objet(b"<< /Type /Catalog /Pages 2 0 R /ViewerPreferences << /PrintScaling /None >> >>");
        } else {
            e.objet(b"<< /Type /Catalog /Pages 2 0 R >>");
        }
        let kids: String = (0..n)
            .map(|i| format!("{} 0 R ", premiere_page + 2 * i))
            .collect();
        e.objet(format!("<< /Type /Pages /Kids [ {kids}] /Count {n} >>").as_bytes());
        self.ecrire_info(&mut e);
        let polices = self.moteur.ecrire_polices(&mut e);
        let ressources_polices: String = polices
            .iter()
            .map(|(nom, id)| format!("/{nom} {id} 0 R "))
            .collect();
        for j in &self.images {
            let cs = if j.composantes == 1 {
                "/DeviceGray"
            } else {
                "/DeviceRGB"
            };
            let filtre = if j.filtre.is_empty() {
                String::new()
            } else {
                format!(" /Filter /{}", j.filtre)
            };
            e.flux(
                &format!(
                    "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {cs} /BitsPerComponent 8{filtre}",
                    j.largeur, j.hauteur
                ),
                &j.donnees,
            );
        }
        for (i, p) in self.pages.iter().enumerate() {
            let xobj: String = if p.images.is_empty() {
                String::new()
            } else {
                let l: String = p
                    .images
                    .iter()
                    .map(|k| format!("/Im{} {} 0 R ", k + 1, id_images + k))
                    .collect();
                format!(" /XObject << {l}>>")
            };
            e.objet(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << {ressources_polices}>>{xobj} >> /Contents {} 0 R >>",
                    LARGEUR as u32,
                    HAUTEUR as u32,
                    premiere_page + 2 * i + 1
                )
                .as_bytes(),
            );
            e.flux("", &p.contenu);
        }
        let avertissements = self.moteur.avertissements().to_vec();
        for a in &avertissements {
            eprintln!("ent-pdf : {a}");
        }
        (e.terminer(1, 3), avertissements)
    }
}
