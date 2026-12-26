//! Masques nominatifs des boîtes à téléphones : deux feuilles A4 par classe (gauche, droite), imprimées à 100 %.
//! Toutes les cotes sont en millimètres, l'origine en haut à gauche de la page. La géométrie reprend celle de
//! l'intranet (bloc 36 × 26 cm, 4 colonnes de 12 encoches, remplissage de haut en bas puis colonne suivante).

use crate::normalise::nfc;
use crate::{Align, Couleur, Document, Meta, Police, HAUTEUR, LARGEUR};

const PT_PAR_MM: f32 = 72.0 / 25.4;
const PAGE_L: f32 = 210.0;
const PAGE_H: f32 = 297.0;
/// Ce qu'on découpe est un peu plus grand que l'encoche de mousse, pour passer le téléphone sans gêne.
const JEU_L: f32 = 2.0;
const JEU_H: f32 = 3.0;
const TAILLE_MAX_PT: f32 = 11.0;
const TAILLE_MIN_PT: f32 = 6.0;

/// Dimensions du bac (millimètres entiers), réglables par l'établissement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeleBac {
    pub colonnes: u32,
    pub rangees: u32,
    pub encoche_largeur: u32,
    pub encoche_hauteur: u32,
    pub ecart_horizontal: u32,
    pub ecart_vertical: u32,
    pub bloc_largeur: u32,
    pub bloc_hauteur: u32,
}

impl Default for ModeleBac {
    fn default() -> Self {
        ModeleBac {
            colonnes: 4,
            rangees: 12,
            encoche_largeur: 80,
            encoche_hauteur: 10,
            ecart_horizontal: 8,
            ecart_vertical: 10,
            bloc_largeur: 360,
            bloc_hauteur: 260,
        }
    }
}

impl ModeleBac {
    pub fn capacite(&self) -> usize {
        (self.colonnes * self.rangees) as usize
    }

    fn marge_cote(&self) -> f32 {
        (self.bloc_largeur as f32
            - (self.colonnes * self.encoche_largeur) as f32
            - (self.colonnes.saturating_sub(1) * self.ecart_horizontal) as f32)
            / 2.0
    }

    fn marge_haute(&self) -> f32 {
        (self.bloc_hauteur as f32
            - (self.rangees * self.encoche_hauteur) as f32
            - (self.rangees.saturating_sub(1) * self.ecart_vertical) as f32)
            / 2.0
    }

    /// Coin haut gauche et taille de la zone découpée de chaque feuille (la moitié du bloc, centrée).
    fn decoupe(&self) -> (f32, f32, f32, f32) {
        let (l, h) = (self.bloc_largeur as f32 / 2.0, self.bloc_hauteur as f32);
        ((PAGE_L - l) / 2.0, (PAGE_H - h) / 2.0, l, h)
    }

    /// Refus en clair d'un modèle qui ne s'imprimerait pas correctement sur deux feuilles A4.
    pub fn verifier(&self) -> Result<(), &'static str> {
        if self.colonnes < 2
            || !self.colonnes.is_multiple_of(2)
            || self.rangees == 0
            || self.colonnes > 12
            || self.rangees > 40
        {
            return Err("Il faut un nombre pair de colonnes (une moitié par feuille) et au moins une rangée.");
        }
        if self.encoche_largeur < 40
            || self.encoche_hauteur < 5
            || self.ecart_horizontal < 2
            || self.ecart_vertical < 6
        {
            return Err("Encoches ou écarts trop petits pour écrire les noms.");
        }
        if self.bloc_largeur > 400 || self.bloc_hauteur > 263 {
            return Err("La moitié du bloc ne tient pas sur une feuille A4 (40 cm de large et 26,3 cm de haut au plus).");
        }
        if self.marge_cote() < 1.0 || self.marge_haute() < 8.0 {
            return Err("Les encoches ne tiennent pas dans le bloc.");
        }
        Ok(())
    }
}

/// Coin haut gauche d'une encoche sur sa feuille.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    /// 0 = feuille gauche, 1 = feuille droite.
    pub feuille: u8,
    pub x: f32,
    pub y: f32,
}

/// Encoche d'un rang (0 à capacité - 1) : chaque colonne de haut en bas, puis la suivante.
pub fn position_encoche(rang: usize, m: &ModeleBac) -> Option<Position> {
    if rang >= m.capacite() {
        return None;
    }
    let colonne = (rang / m.rangees as usize) as u32;
    let rangee = (rang % m.rangees as usize) as u32;
    let feuille = u8::from(colonne >= m.colonnes / 2);
    let (dx, dy, dl, _) = m.decoupe();
    let x = m.marge_cote() + (colonne * (m.encoche_largeur + m.ecart_horizontal)) as f32;
    Some(Position {
        feuille,
        x: dx + x - f32::from(feuille) * dl,
        y: dy + m.marge_haute() + (rangee * (m.encoche_hauteur + m.ecart_vertical)) as f32,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Etiquette {
    pub lignes: Vec<String>,
    pub taille: f32,
    pub raccourcie: bool,
}

/// « NOM Prénom » sur une ligne de 11 à 6 pt ; au-delà deux lignes à 6 pt ; en dernier recours coupé par « … ».
/// `mesure` rend la largeur en millimètres d'un texte à une taille donnée.
pub fn ajuster_etiquette(
    nom: &str,
    prenom: &str,
    max: f32,
    mesure: &mut dyn FnMut(&str, f32) -> f32,
) -> Etiquette {
    let texte = format!("{} {}", nom.to_uppercase(), prenom)
        .trim()
        .to_string();
    let mut taille = TAILLE_MAX_PT;
    while taille >= TAILLE_MIN_PT {
        if mesure(&texte, taille) <= max {
            return Etiquette {
                lignes: vec![texte],
                taille,
                raccourcie: false,
            };
        }
        taille -= 0.25;
    }
    // Coupe après une espace ou un trait d'union, au plus équilibré.
    let mut meilleure: Option<(f32, [String; 2])> = None;
    for (i, c) in texte.char_indices() {
        if c != ' ' && c != '-' {
            continue;
        }
        let paire = [
            texte[..i + 1].trim().to_string(),
            texte[i + 1..].trim().to_string(),
        ];
        let large = mesure(&paire[0], TAILLE_MIN_PT).max(mesure(&paire[1], TAILLE_MIN_PT));
        if meilleure.as_ref().is_none_or(|(l, _)| large < *l) {
            meilleure = Some((large, paire));
        }
    }
    let brutes = meilleure.map_or_else(|| vec![texte.clone()], |(_, p)| p.to_vec());
    let mut raccourcie = false;
    let lignes = brutes
        .into_iter()
        .map(|l| {
            if mesure(&l, TAILLE_MIN_PT) <= max {
                return l;
            }
            raccourcie = true;
            let mut court: Vec<char> = l.chars().collect();
            loop {
                court.pop();
                let essai = format!("{}…", court.iter().collect::<String>().trim_end());
                if court.len() <= 1 || mesure(&essai, TAILLE_MIN_PT) <= max {
                    return essai;
                }
            }
        })
        .collect();
    Etiquette {
        lignes,
        taille: TAILLE_MIN_PT,
        raccourcie,
    }
}

/// Une classe à imprimer : les élèves dans l'ordre des encoches ; `None` = encoche « Réservé » (nom non écrit).
pub struct ClasseMasque {
    pub classe: String,
    pub eleves: Vec<Option<(String, String)>>,
    /// Imprimer aussi les feuilles 3 et 4 d'un second bac quand la classe dépasse la capacité.
    pub second_bac: bool,
}

pub struct RenduMasques {
    pub octets: Vec<u8>,
    pub pages: usize,
    /// (classe, « Nom Prénom ») écrits sur deux lignes, coupés, ou dont un caractère a été remplacé.
    pub retouches: Vec<(String, String)>,
}

fn x_pt(mm: f32) -> f32 {
    mm * PT_PAR_MM
}

fn y_pt(mm: f32) -> f32 {
    HAUTEUR - mm * PT_PAR_MM
}

fn tracer(d: &mut Document, commandes: String) {
    d.page().contenu.extend_from_slice(commandes.as_bytes());
}

fn rectangle(d: &mut Document, x: f32, y: f32, l: f32, h: f32, gris: f32, pointille: bool) {
    let tirets = if pointille { "[5 3] 0 d " } else { "" };
    tracer(
        d,
        format!(
            "q {tirets}0.57 w {gris:.2} G {:.2} {:.2} {:.2} {:.2} re S Q\n",
            x_pt(x),
            y_pt(y + h),
            x_pt(l),
            x_pt(h)
        ),
    );
}

/// Flèche vers le bas, tracée (indépendante de la police).
fn fleche(d: &mut Document, x: f32, milieu: f32) {
    let (haut, bas) = (milieu - 1.7, milieu + 1.7);
    tracer(
        d,
        format!(
            "q 0.85 w {:.2} {:.2} m {:.2} {:.2} l S {:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l f Q\n",
            x_pt(x),
            y_pt(haut),
            x_pt(x),
            y_pt(bas - 0.8),
            x_pt(x - 0.9),
            y_pt(bas - 1.3),
            x_pt(x + 0.9),
            y_pt(bas - 1.3),
            x_pt(x),
            y_pt(bas)
        ),
    );
}

fn centre(d: &mut Document, texte: &str, y: f32, taille: f32, couleur: Couleur) {
    d.texte_a(
        texte,
        0.0,
        LARGEUR,
        y_pt(y),
        Police::HelveticaGras,
        taille,
        Align::Centre,
        couleur,
    );
}

fn habiller(
    d: &mut Document,
    m: &ModeleBac,
    c: &ClasseMasque,
    feuille: usize,
    total: usize,
    sans_place: usize,
    edite: &str,
) {
    let (x, y, l, h) = m.decoupe();
    let cote = if feuille.is_multiple_of(2) { "gauche" } else { "droite" };
    rectangle(d, x, y, l, h, 0.0, true);
    centre(d, edite, 5.5, 8.0, Couleur::NOIR);
    let titre = format!(
        "Classe {} — Feuille {}/{total} ({cote})",
        c.classe,
        feuille + 1
    );
    centre(d, &titre, 11.0, 13.0, Couleur::NOIR);
    if sans_place > 0 {
        let rouge = Couleur::depuis_hex("#B40000").unwrap_or(Couleur::NOIR);
        let t = format!("ATTENTION : {sans_place} élève(s) sans encoche sur ce masque.");
        centre(d, &t, 15.5, 9.0, rouge);
    }
    // Dans la zone découpée, au-dessus des premiers noms : la feuille reste identifiable après découpe.
    centre(
        d,
        &format!("Classe {} — {cote} ({}/{total})", c.classe, feuille + 1),
        y + 4.0,
        10.0,
        Couleur::NOIR,
    );
    let (debut, base) = ((PAGE_L - 100.0) / 2.0, y + h + 5.5);
    for (x0, y0, x1, y1) in [
        (debut, base, debut + 100.0, base),
        (debut, base - 1.5, debut, base + 1.5),
        (debut + 100.0, base - 1.5, debut + 100.0, base + 1.5),
    ] {
        d.trait_libre(
            x_pt(x0),
            y_pt(y0),
            x_pt(x1),
            y_pt(y1),
            0.57,
            Couleur::NOIR,
            false,
        );
    }
    centre(
        d,
        "Imprimer à 100 % (taille réelle). Ce trait doit mesurer exactement 10 cm.",
        base + 5.0,
        8.0,
        Couleur::NOIR,
    );
}

/// `edite` : la mention datée de la marge haute. Une classe vide n'a pas de page (à signaler par l'appelant).
pub fn rendre_masques(
    meta: Meta,
    m: &ModeleBac,
    classes: &[ClasseMasque],
    edite: &str,
) -> Result<RenduMasques, &'static str> {
    m.verifier()?;
    let mut d = Document::new(meta);
    d.taille_reelle = true;
    let capacite = m.capacite();
    let max = m.encoche_largeur as f32 - 22.0;
    let (mut pages, mut retouches) = (0usize, Vec::new());
    for c in classes.iter().filter(|c| !c.eleves.is_empty()) {
        let bacs = if c.second_bac {
            c.eleves.len().div_ceil(capacite).clamp(1, 2)
        } else {
            1
        };
        let sans_place = c.eleves.len().saturating_sub(bacs * capacite);
        for feuille in 0..bacs * 2 {
            if pages > 0 {
                d.nouvelle_page();
            }
            pages += 1;
            habiller(&mut d, m, c, feuille, bacs * 2, sans_place, edite);
            for rang in 0..capacite {
                let Some(p) = position_encoche(rang, m) else {
                    continue;
                };
                if usize::from(p.feuille) != feuille % 2 {
                    continue;
                }
                let eleve = c.eleves.get(feuille / 2 * capacite + rang);
                // Attribuée : pointillés noirs à évider. Libre : trait gris continu, à laisser fermé.
                rectangle(
                    &mut d,
                    p.x - JEU_L / 2.0,
                    p.y - JEU_H / 2.0,
                    m.encoche_largeur as f32 + JEU_L,
                    m.encoche_hauteur as f32 + JEU_H,
                    if eleve.is_some() { 0.0 } else { 0.75 },
                    eleve.is_some(),
                );
                let Some(eleve) = eleve else { continue };
                let (nom, prenom) = match eleve {
                    Some((n, p)) => (n.as_str(), p.as_str()),
                    None => ("", "Réservé"),
                };
                let e = ajuster_etiquette(nom, prenom, max, &mut |t, taille| {
                    let t = d.moteur.preparer(t);
                    d.moteur.largeur(Police::HelveticaGras, &t, taille) / PT_PAR_MM
                });
                let entier = format!("{} {prenom}", nom.to_uppercase())
                    .trim()
                    .to_string();
                if e.lignes.len() > 1 || e.raccourcie || d.moteur.preparer(&entier) != nfc(&entier)
                {
                    retouches.push((c.classe.clone(), format!("{nom} {prenom}")));
                }
                let milieu_x = p.x + m.encoche_largeur as f32 / 2.0;
                let milieu_y = p.y - 5.0;
                let interligne = e.taille * 1.15 / PT_PAR_MM;
                let mut largeur = 0.0f32;
                for (i, ligne) in e.lignes.iter().enumerate() {
                    let t = d.moteur.preparer(ligne);
                    let w = d.moteur.largeur(Police::HelveticaGras, &t, e.taille) / PT_PAR_MM;
                    largeur = largeur.max(w);
                    let decalage = (i as f32 - (e.lignes.len() as f32 - 1.0) / 2.0) * interligne;
                    let base = milieu_y + decalage + e.taille * 0.35 / PT_PAR_MM;
                    d.texte_a(
                        ligne,
                        x_pt(milieu_x - w / 2.0),
                        x_pt(milieu_x + w / 2.0),
                        y_pt(base),
                        Police::HelveticaGras,
                        e.taille,
                        Align::Gauche,
                        Couleur::NOIR,
                    );
                }
                fleche(&mut d, milieu_x - largeur / 2.0 - 3.0, milieu_y);
                fleche(&mut d, milieu_x + largeur / 2.0 + 3.0, milieu_y);
            }
        }
    }
    Ok(RenduMasques {
        octets: d.octets(),
        pages,
        retouches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::releve;

    fn meta() -> Meta {
        Meta {
            titre: "Masques".into(),
            auteur: "Établissement".into(),
            creation: None,
        }
    }

    fn proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    /// Mêmes valeurs que `app/lib/masques/masques.test.ts` de l'intranet (converties en mm).
    #[test]
    fn les_48_encoches_aux_cotes_du_bac() {
        let m = ModeleBac::default();
        m.verifier().unwrap();
        let (dx, dy, dl, dh) = m.decoupe();
        proche(dx, 15.0);
        proche(dy, 18.5);
        for (rang, feuille, x, y) in [
            (0, 0, 8.0, 15.0),
            (11, 0, 8.0, 235.0),
            (12, 0, 96.0, 15.0),
            (23, 0, 96.0, 235.0),
            (24, 1, 4.0, 15.0),
            (47, 1, 92.0, 235.0),
        ] {
            let p = position_encoche(rang, &m).unwrap();
            assert_eq!(p.feuille, feuille, "rang {rang}");
            proche(p.x - dx, x);
            proche(p.y - dy, y);
        }
        let dernier = position_encoche(47, &m).unwrap();
        proche(dh - (dernier.y - dy + 10.0), 15.0);
        proche(dl - (dernier.x - dx + 80.0), 8.0);
        assert_eq!(position_encoche(48, &m), None);
    }

    #[test]
    fn l_ouverture_est_centree_et_reste_dans_la_feuille() {
        let m = ModeleBac::default();
        let (dx, _, dl, _) = m.decoupe();
        for rang in 0..m.capacite() {
            let p = position_encoche(rang, &m).unwrap();
            let x = p.x - JEU_L / 2.0;
            proche(x + (80.0 + JEU_L) / 2.0, p.x + 40.0);
            assert!(x > dx && x + 80.0 + JEU_L < dx + dl, "rang {rang}");
        }
    }

    #[test]
    fn un_nom_long_retrecit_puis_passe_sur_deux_lignes_puis_est_coupe() {
        let mut mesure = |t: &str, taille: f32| t.chars().count() as f32 * taille * 0.2;
        assert_eq!(
            ajuster_etiquette("Roy", "Ana", 58.0, &mut mesure).taille,
            11.0
        );
        let moyen = ajuster_etiquette(&"A".repeat(25), "Bob", 58.0, &mut mesure);
        assert!(moyen.taille < 11.0 && moyen.taille >= 6.0 && moyen.lignes.len() == 1);
        let long = ajuster_etiquette(&"A".repeat(40), &"B".repeat(20), 58.0, &mut mesure);
        assert_eq!(
            (long.lignes.len(), long.taille, long.raccourcie),
            (2, 6.0, false)
        );
        let enorme = ajuster_etiquette(&"A".repeat(90), "Bob", 58.0, &mut mesure);
        assert!(enorme.raccourcie && enorme.lignes[0].ends_with('…'));
        assert!(enorme.lignes.iter().all(|l| mesure(l, 6.0) <= 58.0));
    }

    #[test]
    fn deux_pages_par_classe_a_taille_reelle() {
        let eleves: Vec<_> = (0..50)
            .map(|i| Some((format!("Nom{i}"), "Zoé".to_string())))
            .collect();
        let classes = [
            ClasseMasque {
                classe: "3A".into(),
                eleves: eleves.clone(),
                second_bac: false,
            },
            ClasseMasque {
                classe: "3B".into(),
                eleves: vec![None, Some(("Œuvrard".into(), "Łucja".into()))],
                second_bac: false,
            },
            ClasseMasque {
                classe: "VIDE".into(),
                eleves: vec![],
                second_bac: false,
            },
        ];
        let r = rendre_masques(
            meta(),
            &ModeleBac::default(),
            &classes,
            "Édité le 26/12/2026",
        )
        .unwrap();
        assert_eq!(r.pages, 4);
        let pages = releve::texte_des_pages(&r.octets);
        assert!(pages[0].contains("2 élève(s) sans encoche"), "{}", pages[0]);
        assert!(String::from_utf8_lossy(&r.octets).contains("/PrintScaling /None"));
        // Lettres d'autres langues : la police incorporée les écrit, rien à signaler.
        assert!(r.retouches.is_empty(), "{:?}", r.retouches);
        let second = [ClasseMasque {
            classe: "3A".into(),
            eleves,
            second_bac: true,
        }];
        assert_eq!(
            rendre_masques(meta(), &ModeleBac::default(), &second, "")
                .unwrap()
                .pages,
            4
        );
    }

    #[test]
    fn un_nom_non_latin_est_signale() {
        let classes = [ClasseMasque {
            classe: "3A".into(),
            eleves: vec![Some(("王".into(), "伟".into()))],
            second_bac: false,
        }];
        let r = rendre_masques(meta(), &ModeleBac::default(), &classes, "").unwrap();
        assert_eq!(r.retouches.len(), 1);
    }

    #[test]
    fn un_modele_impossible_est_refuse() {
        let d = ModeleBac::default();
        for faux in [
            ModeleBac { colonnes: 3, ..d },
            ModeleBac {
                bloc_largeur: 420,
                ..d
            },
            ModeleBac {
                bloc_hauteur: 280,
                ..d
            },
            ModeleBac { rangees: 20, ..d },
            ModeleBac {
                encoche_largeur: 90,
                ..d
            },
        ] {
            assert!(faux.verifier().is_err(), "{faux:?}");
            assert!(rendre_masques(meta(), &faux, &[], "").is_err());
        }
    }
}
