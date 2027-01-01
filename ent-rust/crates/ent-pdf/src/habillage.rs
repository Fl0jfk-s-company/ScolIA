//! L'**habillage** d'un établissement : trois styles tout faits (classique, contemporain, épuré), sa couleur, son
//! logo, son en-tête et son pied. L'établissement choisit une fois ; aucun document n'est mis en page à la main.
//!
//! Un document habillé garde toute l'interface de [`Document`] (titres, paragraphes, tableaux, QR) : seuls
//! l'apparence des titres, des tableaux, des filets, de l'en-tête et du pied changent avec le style.

use crate::afm::Police;
use crate::doc::{Align, Document, Meta, HAUTEUR, LARGEUR, MARGE_D, MARGE_G};
use crate::ecrit::nb;
use crate::image::lire_image;

/// Les trois styles communs à tous les documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// Centré, filets fins, titres à empattement : courrier administratif traditionnel.
    Classique,
    /// Bandeau de couleur, blocs d'information : le choix de départ.
    #[default]
    Contemporain,
    /// Noir et blanc, peu d'encre : gros volumes d'impression.
    Epure,
}

impl Style {
    /// Depuis le code enregistré en base. « institutionnelle » (établissements publics, pas encore dessinée) et tout
    /// code inconnu sont rendus en classique.
    pub fn depuis_code(code: &str) -> Style {
        match code {
            "contemporaine" => Style::Contemporain,
            "epuree" => Style::Epure,
            _ => Style::Classique,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Style::Classique => "classique",
            Style::Contemporain => "contemporaine",
            Style::Epure => "epuree",
        }
    }

    pub fn libelle(self) -> &'static str {
        match self {
            Style::Classique => "Classique",
            Style::Contemporain => "Contemporain",
            Style::Epure => "Épuré",
        }
    }
}

/// Couleur RVB, composantes entre 0 et 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Couleur {
    pub r: f32,
    pub v: f32,
    pub b: f32,
}

impl Couleur {
    pub const NOIR: Couleur = Couleur::gris(0.0);
    pub const BLANC: Couleur = Couleur::gris(1.0);
    /// Bleu de départ quand l'établissement n'a pas choisi de couleur.
    pub const DEFAUT: Couleur = Couleur {
        r: 0.122,
        v: 0.227,
        b: 0.576,
    };

    pub const fn gris(g: f32) -> Couleur {
        Couleur { r: g, v: g, b: g }
    }

    /// `#RRGGBB`.
    pub fn depuis_hex(hex: &str) -> Option<Couleur> {
        let h = hex.trim().strip_prefix('#')?;
        if h.len() != 6 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        let c = |d: u32| ((n >> d) & 255) as f32 / 255.0;
        Some(Couleur {
            r: c(16),
            v: c(8),
            b: c(0),
        })
    }

    /// Mélange avec le blanc : `0.1` = teinte très claire.
    pub fn teinte(self, part: f32) -> Couleur {
        let m = |c: f32| 1.0 - (1.0 - c) * part;
        Couleur {
            r: m(self.r),
            v: m(self.v),
            b: m(self.b),
        }
    }

    pub(crate) fn remplissage(self) -> String {
        format!("{} {} {} rg", nb(self.r), nb(self.v), nb(self.b))
    }

    pub(crate) fn trait_(self) -> String {
        format!("{} {} {} RG", nb(self.r), nb(self.v), nb(self.b))
    }
}

/// Tout ce qui donne à un document l'allure de l'établissement.
#[derive(Debug, Clone, Default)]
pub struct Habillage {
    pub style: Style,
    /// `None` = bleu de départ. Ignorée en style épuré (noir et blanc).
    pub couleur: Option<Couleur>,
    pub etablissement: String,
    /// Adresse, téléphone, courriel : une ligne chacun.
    pub coordonnees: Vec<String>,
    /// JPEG ou PNG.
    pub logo: Option<Vec<u8>>,
    /// Mentions légales et identifiants, en pied de chaque page.
    pub mentions_pied: String,
    /// Position de la fenêtre de l'enveloppe (usage français : à droite).
    pub fenetre_gauche: bool,
}

impl Habillage {
    /// Habillage sans logo ni coordonnées, pour un établissement qui n'a encore rien réglé.
    pub fn simple(etablissement: &str) -> Habillage {
        Habillage {
            etablissement: etablissement.to_string(),
            ..Habillage::default()
        }
    }

    /// Couleur d'accent effective : le noir en style épuré.
    pub fn accent(&self) -> Couleur {
        match self.style {
            Style::Epure => Couleur::NOIR,
            _ => self.couleur.unwrap_or(Couleur::DEFAUT),
        }
    }
}

/// L'habillage posé sur un document.
pub(crate) struct Pose {
    pub h: Habillage,
    pub logo: Option<usize>,
    /// Nom et coordonnées coupés à la largeur disponible dans l'en-tête de ce style.
    pub nom: Vec<String>,
    pub coords: Vec<String>,
}

const GRIS_TEXTE: Couleur = Couleur::gris(0.38);
const BANDEAU: f32 = 92.0;
const LOGO_MAX_H: f32 = 46.0;
const LOGO_MAX_L: f32 = 130.0;
/// Au-delà, l'en-tête mangerait la page : le reste n'est pas un nom ni une adresse.
const NOM_LIGNES_MAX: usize = 3;
const COORD_LIGNES_MAX: usize = 5;

impl Pose {
    /// Taille du logo dans un cadre `max_l` × `max_h`, proportions gardées.
    fn taille_logo(images: &[crate::image_incorporee::Image], idx: usize, max_l: f32, max_h: f32) -> (f32, f32) {
        let (l, h) = (images[idx].largeur as f32, images[idx].hauteur as f32);
        let k = (max_l / l).min(max_h / h);
        (l * k, h * k)
    }

    /// Hauteur du nom et des coordonnées en style contemporain (15 et 8,5 points).
    fn bloc_contemporain(&self) -> f32 {
        16.0 + (self.nom.len().max(1) - 1) as f32 * 17.0 + self.coords.len() as f32 * 11.0
    }

    /// Le bandeau s'agrandit quand le nom ou l'adresse tiennent sur plusieurs lignes.
    pub fn bandeau(&self) -> f32 {
        BANDEAU.max(self.bloc_contemporain() + 14.0)
    }

    /// Ordonnée de départ du contenu (première page ou suivantes).
    pub fn haut(&self, premiere: bool) -> f32 {
        if !premiere {
            return 778.0;
        }
        let lignes = self.coords.len() as f32;
        let noms = (self.nom.len().max(1) - 1) as f32;
        match self.h.style {
            Style::Contemporain => HAUTEUR - self.bandeau() - 24.0,
            Style::Classique => {
                let logo = if self.logo.is_some() {
                    LOGO_MAX_H + 6.0
                } else {
                    0.0
                };
                HAUTEUR - 34.0 - logo - 16.0 - noms * 16.0 - lignes * 11.0 - 26.0
            }
            Style::Epure => {
                HAUTEUR - 36.0 - (16.0 + noms * 13.0 + lignes * 10.0).max(LOGO_MAX_H) - 24.0
            }
        }
    }
}

impl Document {
    /// Un document à l'allure de l'établissement. Un logo illisible est ignoré (le nom reste en en-tête).
    pub fn habille(meta: Meta, h: &Habillage) -> Document {
        let mut d = Document::new(meta);
        let logo = h.logo.as_deref().and_then(|j| lire_image(j).ok()).map(|j| {
            d.images.push(j.into());
            d.images.len() - 1
        });
        // Largeur laissée au texte à droite du logo (le style classique le met au-dessus).
        let taille = |max_l, max_h| logo.map(|l| Pose::taille_logo(&d.images, l, max_l, max_h).0);
        let largeur = match h.style {
            Style::Contemporain => {
                MARGE_D
                    - MARGE_G
                    - taille(LOGO_MAX_L - 12.0, BANDEAU - 40.0).map_or(0.0, |w| w + 26.0)
            }
            Style::Classique => MARGE_D - MARGE_G,
            Style::Epure => {
                MARGE_D - MARGE_G - taille(LOGO_MAX_L, LOGO_MAX_H).map_or(0.0, |w| w + 14.0)
            }
        };
        let (nom_police, nom_taille, police, corps) = match h.style {
            Style::Contemporain => (Police::HelveticaGras, 15.0, Police::Helvetica, 8.5),
            Style::Classique => (Police::TimesGras, 14.0, Police::Times, 8.5),
            Style::Epure => (Police::HelveticaGras, 11.0, Police::Helvetica, 8.0),
        };
        let nom = d.lignes_entete(
            [h.etablissement.as_str()],
            nom_police,
            nom_taille,
            largeur,
            NOM_LIGNES_MAX,
        );
        let coords = d.lignes_entete(
            h.coordonnees.iter().map(String::as_str),
            police,
            corps,
            largeur,
            COORD_LIGNES_MAX,
        );
        let pose = Pose {
            h: h.clone(),
            logo,
            nom,
            coords,
        };
        d.y = pose.haut(true);
        d.pied = h.mentions_pied.clone();
        d.pose = Some(pose);
        d
    }

    fn lignes_entete<'a>(
        &mut self,
        textes: impl IntoIterator<Item = &'a str>,
        police: Police,
        taille: f32,
        largeur: f32,
        max: usize,
    ) -> Vec<String> {
        let mut lignes = Vec::new();
        for texte in textes {
            let t = self.moteur.preparer(texte);
            lignes.extend(
                self.couper_txt(police, taille, &t, largeur)
                    .into_iter()
                    .map(|l| l.into_iter().collect::<String>())
                    .filter(|l| !l.is_empty()),
            );
        }
        lignes.truncate(max);
        lignes
    }

    /// Couleur d'accent du document (noir sans habillage).
    pub fn accent(&self) -> Couleur {
        self.pose.as_ref().map_or(Couleur::NOIR, |p| p.h.accent())
    }

    pub fn style(&self) -> Option<Style> {
        self.pose.as_ref().map(|p| p.h.style)
    }

    /// Ordonnée courante (pour placer un élément en absolu).
    pub fn position(&self) -> f32 {
        self.y
    }

    pub fn descendre_a(&mut self, y: f32) {
        self.y = self.y.min(y);
    }

    /// Passe à la page suivante si `h` points ne tiennent plus (bloc à ne pas couper).
    pub fn reserver(&mut self, h: f32) {
        self.assurer(h);
    }

    /// Rectangle plein, coin bas gauche en (`x`, `y`), sur la page courante.
    pub fn fond(&mut self, x: f32, y: f32, l: f32, h: f32, couleur: Couleur) {
        let c = format!(
            "q {} {} {} {} {} re f Q\n",
            couleur.remplissage(),
            nb(x),
            nb(y),
            nb(l),
            nb(h)
        );
        self.page().contenu.extend_from_slice(c.as_bytes());
    }

    /// Segment sur la page courante ; `pointille` pour une ligne à remplir ou à découper.
    #[allow(clippy::too_many_arguments)]
    pub fn trait_libre(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        epaisseur: f32,
        couleur: Couleur,
        pointille: bool,
    ) {
        let tirets = if pointille { "[2 2] 0 d " } else { "" };
        let c = format!(
            "q {tirets}{} w {} {} {} m {} {} l S Q\n",
            nb(epaisseur),
            couleur.trait_(),
            nb(x0),
            nb(y0),
            nb(x1),
            nb(y1)
        );
        self.page().contenu.extend_from_slice(c.as_bytes());
    }

    /// Une ligne de texte posée en absolu entre `x0` et `x1`, sans bouger le curseur.
    #[allow(clippy::too_many_arguments)]
    pub fn texte_a(
        &mut self,
        texte: &str,
        x0: f32,
        x1: f32,
        base: f32,
        police: Police,
        taille: f32,
        align: Align,
        couleur: Couleur,
    ) {
        let t = self.moteur.preparer(texte);
        let x = self.x_aligne(police, taille, &t, align, x0, x1);
        let debut = format!("q {}\n", couleur.remplissage());
        let i = self.pages.len() - 1;
        self.pages[i].contenu.extend_from_slice(debut.as_bytes());
        self.ecrire_texte(x, base, police, taille, &t);
        self.pages[i].contenu.extend_from_slice(b"Q\n");
    }

    /// Paragraphe dans une colonne `x0`..`x1`, à partir du curseur, qui descend d'autant.
    #[allow(clippy::too_many_arguments)]
    pub fn colonne(
        &mut self,
        texte: &str,
        x0: f32,
        x1: f32,
        police: Police,
        taille: f32,
        align: Align,
        couleur: Couleur,
    ) {
        let t = self.moteur.preparer(texte);
        let lignes = self.couper_txt(police, taille, &t, x1 - x0);
        let inter = taille * 1.35;
        for l in lignes {
            self.assurer(inter);
            let s: String = l.into_iter().collect();
            let base = self.y - taille;
            self.texte_a(&s, x0, x1, base, police, taille, align, couleur);
            self.y -= inter;
        }
    }

    pub(crate) fn titre_habille(&mut self, texte: &str) {
        let (style, accent) = (self.style(), self.accent());
        match style {
            Some(Style::Classique) => {
                self.assurer(52.0);
                self.colonne(
                    texte,
                    MARGE_G,
                    MARGE_D,
                    Police::TimesGras,
                    15.0,
                    Align::Centre,
                    accent,
                );
                let m = LARGEUR / 2.0;
                self.trait_libre(
                    m - 36.0,
                    self.y - 2.0,
                    m + 36.0,
                    self.y - 2.0,
                    1.2,
                    accent,
                    false,
                );
                self.y -= 16.0;
            }
            Some(Style::Contemporain) => {
                self.assurer(48.0);
                let haut = self.y;
                self.colonne(
                    texte,
                    MARGE_G + 14.0,
                    MARGE_D,
                    Police::HelveticaGras,
                    18.0,
                    Align::Gauche,
                    accent,
                );
                self.fond(MARGE_G, self.y + 3.0, 4.0, haut - self.y - 5.0, accent);
                self.y -= 12.0;
            }
            _ => {
                self.assurer(44.0);
                self.colonne(
                    texte,
                    MARGE_G,
                    MARGE_D,
                    Police::HelveticaGras,
                    15.0,
                    Align::Gauche,
                    Couleur::NOIR,
                );
                self.y -= 10.0;
            }
        }
    }

    pub(crate) fn sous_titre_habille(&mut self, texte: &str) {
        let (style, accent) = (self.style(), self.accent());
        self.y -= 8.0;
        self.assurer(44.0);
        let police = if style == Some(Style::Classique) {
            Police::TimesGras
        } else {
            Police::HelveticaGras
        };
        self.colonne(texte, MARGE_G, MARGE_D, police, 11.5, Align::Gauche, accent);
        if style != Some(Style::Contemporain) {
            let gris = Couleur::gris(0.6);
            self.trait_libre(
                MARGE_G,
                self.y + 1.0,
                MARGE_D,
                self.y + 1.0,
                0.4,
                gris,
                false,
            );
        }
        self.y -= 5.0;
    }

    /// En-tête et pied d'une page habillée (la police du moteur a besoin de tous les textes avant l'écriture).
    pub(crate) fn habiller_page(&mut self, i: usize, n: usize) {
        let Some(pose) = self.pose.take() else { return };
        let h = &pose.h;
        let accent = h.accent();
        // Le contenu déjà écrit passe au-dessus de l'habillage : on écrit dans un tampon placé devant.
        let corps = std::mem::take(&mut self.pages[i].contenu);
        let courante = self.pages.len() - 1;
        self.pages.swap(i, courante);
        let debut = self
            .sections
            .iter()
            .rev()
            .find(|&&d| d <= i)
            .copied()
            .unwrap_or(0);
        let fin = self.sections.iter().find(|&&d| d > i).copied().unwrap_or(n);
        if i == debut {
            match h.style {
                Style::Contemporain => {
                    let bandeau = pose.bandeau();
                    self.fond(0.0, HAUTEUR - bandeau, LARGEUR, bandeau, accent);
                    let mut x = MARGE_G;
                    if let Some(l) = pose.logo {
                        let (w, hl) =
                            Pose::taille_logo(&self.images, l, LOGO_MAX_L - 12.0, BANDEAU - 40.0);
                        let bas = HAUTEUR - bandeau / 2.0 - hl / 2.0;
                        self.fond(x, bas - 6.0, w + 12.0, hl + 12.0, Couleur::BLANC);
                        self.poser_image_page(courante, l, x + 6.0, bas, w, hl);
                        x += w + 26.0;
                    }
                    let mut y = HAUTEUR - bandeau / 2.0 + pose.bloc_contemporain() / 2.0 - 13.0;
                    for (k, nom) in pose.nom.iter().enumerate() {
                        if k > 0 {
                            y -= 17.0;
                        }
                        let t = Police::HelveticaGras;
                        self.texte_a(nom, x, MARGE_D, y, t, 15.0, Align::Gauche, Couleur::BLANC);
                    }
                    y -= 14.0;
                    for l in &pose.coords {
                        self.texte_a(
                            l,
                            x,
                            MARGE_D,
                            y,
                            Police::Helvetica,
                            8.5,
                            Align::Gauche,
                            accent.teinte(0.12),
                        );
                        y -= 11.0;
                    }
                }
                Style::Classique => {
                    let mut y = HAUTEUR - 30.0;
                    if let Some(l) = pose.logo {
                        let (w, hl) = Pose::taille_logo(&self.images, l, LOGO_MAX_L, LOGO_MAX_H);
                        self.poser_image_page(courante, l, (LARGEUR - w) / 2.0, y - hl, w, hl);
                        y -= LOGO_MAX_H + 6.0;
                    }
                    y -= 14.0;
                    for (k, nom) in pose.nom.iter().enumerate() {
                        if k > 0 {
                            y -= 16.0;
                        }
                        self.texte_a(
                            nom,
                            MARGE_G,
                            MARGE_D,
                            y,
                            Police::TimesGras,
                            14.0,
                            Align::Centre,
                            accent,
                        );
                    }
                    for l in &pose.coords {
                        y -= 11.0;
                        self.texte_a(
                            l,
                            MARGE_G,
                            MARGE_D,
                            y,
                            Police::Times,
                            8.5,
                            Align::Centre,
                            GRIS_TEXTE,
                        );
                    }
                    y -= 9.0;
                    self.trait_libre(MARGE_G, y, MARGE_D, y, 1.0, accent, false);
                    self.trait_libre(MARGE_G, y - 2.5, MARGE_D, y - 2.5, 0.4, accent, false);
                }
                Style::Epure => {
                    let haut = HAUTEUR - 32.0;
                    let mut x = MARGE_G;
                    if let Some(l) = pose.logo {
                        let (w, hl) = Pose::taille_logo(&self.images, l, LOGO_MAX_L, LOGO_MAX_H);
                        self.poser_image_page(courante, l, x, haut - hl, w, hl);
                        x += w + 14.0;
                    }
                    let mut y = haut - 12.0;
                    for (k, nom) in pose.nom.iter().enumerate() {
                        if k > 0 {
                            y -= 13.0;
                        }
                        self.texte_a(
                            nom,
                            x,
                            MARGE_D,
                            y,
                            Police::HelveticaGras,
                            11.0,
                            Align::Gauche,
                            Couleur::NOIR,
                        );
                    }
                    y -= 13.0;
                    for l in &pose.coords {
                        self.texte_a(
                            l,
                            x,
                            MARGE_D,
                            y,
                            Police::Helvetica,
                            8.0,
                            Align::Gauche,
                            GRIS_TEXTE,
                        );
                        y -= 10.0;
                    }
                    let noms = (pose.nom.len().max(1) - 1) as f32;
                    let lignes = pose.coords.len() as f32;
                    let bas = haut - (16.0 + noms * 13.0 + lignes * 10.0).max(LOGO_MAX_H) - 6.0;
                    self.trait_libre(MARGE_G, bas, MARGE_D, bas, 0.5, Couleur::NOIR, false);
                }
            }
        } else {
            self.texte_a(
                &h.etablissement,
                MARGE_G,
                MARGE_D,
                HAUTEUR - 40.0,
                Police::HelveticaGras,
                9.0,
                Align::Gauche,
                accent,
            );
            self.trait_libre(
                MARGE_G,
                HAUTEUR - 48.0,
                MARGE_D,
                HAUTEUR - 48.0,
                0.5,
                accent,
                false,
            );
        }
        // Pied : mentions (deux lignes au plus) et pagination.
        let couleur_filet = if h.style == Style::Contemporain {
            accent
        } else {
            Couleur::gris(0.6)
        };
        self.trait_libre(MARGE_G, 50.0, MARGE_D, 50.0, 0.6, couleur_filet, false);
        let pied = self.pied_de_page(i);
        let t = self.moteur.preparer(&pied);
        let lignes = self.couper_txt(Police::Helvetica, 7.0, &t, MARGE_D - MARGE_G - 70.0);
        for (k, l) in lignes.into_iter().take(3).enumerate() {
            let s: String = l.into_iter().collect();
            let base = 39.0 - k as f32 * 8.5;
            self.texte_a(
                &s,
                MARGE_G,
                MARGE_D,
                base,
                Police::Helvetica,
                7.0,
                Align::Gauche,
                GRIS_TEXTE,
            );
        }
        self.texte_a(
            &format!("Page {} sur {}", i - debut + 1, fin - debut),
            MARGE_G,
            MARGE_D,
            39.0,
            Police::Helvetica,
            7.5,
            Align::Droite,
            GRIS_TEXTE,
        );
        self.pages[courante].contenu.extend_from_slice(&corps);
        self.pages.swap(i, courante);
        self.pose = Some(pose);
    }
}
