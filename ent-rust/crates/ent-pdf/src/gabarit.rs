//! Les **gabarits** : l'ordre des blocs d'un document (attestation, lettre, convocation…). Un document n'apporte que
//! son texte et ses champs ([`Contenu`]) ; le style et l'identité viennent de l'[`Habillage`]. Aucun texte n'est
//! interprété (ni balise ni variable) : ce qui vient des données reste du texte.

use crate::afm::Police;
use crate::doc::{Align, Document, Meta, Tableau, LARGEUR, MARGE_D, MARGE_G};
use crate::habillage::{Couleur, Habillage, Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gabarit {
    Attestation,
    /// Lettre : adresse placée pour une enveloppe à fenêtre.
    #[default]
    Lettre,
    Convocation,
    Formulaire,
    Contrat,
    /// Relevé, facture, tableau.
    Releve,
    Liste,
}

/// Un bloc du corps d'un document.
#[derive(Debug, Clone)]
pub enum Bloc {
    Paragraphe(String),
    SousTitre(String),
    /// Libellé et valeur, alignés.
    Champs(Vec<(String, String)>),
    /// Liste à puces.
    Liste(Vec<String>),
    Tableau(Tableau),
    /// Information à ne pas manquer (date, lieu, montant).
    Encadre(String),
    /// Cases à cocher, vides.
    Cases(Vec<String>),
    /// Lignes pointillées à remplir à la main.
    LignesVides(usize),
    /// Partie à découper et rapporter.
    Coupon {
        titre: String,
        lignes: Vec<String>,
    },
    /// Totaux : libellé à gauche, montant à droite ; `true` = en évidence.
    Totaux(Vec<(String, String, bool)>),
    SautDePage,
    /// QR de vérification d'authenticité, avec son explication.
    Qr {
        donnees: String,
        legende: String,
    },
}

/// Une signature : plusieurs signatures se placent en colonnes.
#[derive(Debug, Clone, Default)]
pub struct Signature {
    /// « La cheffe d'établissement », « Le responsable légal »…
    pub qualite: String,
    pub nom: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Contenu {
    pub gabarit: Gabarit,
    pub titre: String,
    /// Numéro ou référence du document.
    pub reference: Option<String>,
    /// « Paris, le 12 mars 2027 ».
    pub lieu_date: Option<String>,
    /// Nom puis lignes d'adresse (lettre et convocation).
    pub destinataire: Vec<String>,
    pub objet: Option<String>,
    /// Personne concernée : « Élève », « Classe »…
    pub concerne: Vec<(String, String)>,
    pub blocs: Vec<Bloc>,
    pub signatures: Vec<Signature>,
    /// Petite mention finale (voies de recours, texte réglable de l'établissement).
    pub mention: Option<String>,
}

const GRIS: Couleur = Couleur::gris(0.38);
const CORPS: f32 = 10.5;
/// Fenêtre d'enveloppe DL : le bloc adresse commence à 45 mm du haut.
const FENETRE_HAUT: f32 = 715.0;

/// Met un contenu en page avec l'habillage de l'établissement.
pub fn rendre_document(meta: Meta, habillage: &Habillage, c: &Contenu) -> Vec<u8> {
    let mut d = Document::habille(meta, habillage);
    composer(&mut d, habillage, c);
    d.octets()
}

/// Plusieurs documents dans un seul fichier à imprimer, chacun commençant sur sa page, avec son en-tête.
pub fn rendre_documents(meta: Meta, habillage: &Habillage, contenus: &[Contenu]) -> Vec<u8> {
    let mut d = Document::habille(meta, habillage);
    for (i, c) in contenus.iter().enumerate() {
        if i > 0 {
            d.nouvelle_section();
        }
        composer(&mut d, habillage, c);
    }
    d.octets()
}

fn composer(d: &mut Document, h: &Habillage, c: &Contenu) {
    let courrier = matches!(c.gabarit, Gabarit::Lettre | Gabarit::Convocation);
    if courrier && !c.destinataire.is_empty() {
        adresse(d, h, c);
    } else if let Some(l) = &c.lieu_date {
        if !matches!(c.gabarit, Gabarit::Attestation | Gabarit::Contrat) {
            d.colonne(
                l,
                MARGE_G,
                MARGE_D,
                Police::Helvetica,
                9.5,
                Align::Droite,
                GRIS,
            );
            d.espace(4.0);
        }
    }

    if matches!(c.gabarit, Gabarit::Attestation | Gabarit::Contrat) {
        titre_centre(d, h, &c.titre);
        if let Some(r) = &c.reference {
            d.colonne(
                r,
                MARGE_G,
                MARGE_D,
                Police::Helvetica,
                9.0,
                Align::Centre,
                GRIS,
            );
        }
        d.espace(18.0);
    } else if c.gabarit == Gabarit::Lettre {
        // Une lettre n'a pas de grand titre : son objet en tient lieu.
        let objet = c.objet.as_deref().unwrap_or(&c.titre);
        if let Some(r) = &c.reference {
            d.colonne(
                &format!("Réf. {r}"),
                MARGE_G,
                MARGE_D,
                Police::Helvetica,
                9.0,
                Align::Gauche,
                GRIS,
            );
        }
        d.colonne(
            &format!("Objet : {objet}"),
            MARGE_G,
            MARGE_D,
            Police::HelveticaGras,
            CORPS,
            Align::Gauche,
            d.accent(),
        );
        d.espace(12.0);
    } else {
        d.titre(&c.titre);
        if let Some(r) = &c.reference {
            d.colonne(
                &format!("Réf. {r}"),
                MARGE_G,
                MARGE_D,
                Police::Helvetica,
                9.0,
                Align::Gauche,
                GRIS,
            );
        }
        if let Some(o) = &c.objet {
            d.colonne(
                &format!("Objet : {o}"),
                MARGE_G,
                MARGE_D,
                Police::HelveticaGras,
                CORPS,
                Align::Gauche,
                Couleur::NOIR,
            );
        }
        d.espace(8.0);
    }

    if !c.concerne.is_empty() {
        champs(d, &c.concerne);
        d.espace(10.0);
    }
    // Le coupon à découper vient toujours en dernier, après les signatures.
    let coupon_final = |b: &&Bloc| matches!(b, Bloc::Coupon { .. });
    for b in c.blocs.iter().filter(|b| !coupon_final(b)) {
        bloc(d, b);
    }

    let signe_a_droite = matches!(c.gabarit, Gabarit::Attestation | Gabarit::Contrat);
    if signe_a_droite {
        if let Some(l) = &c.lieu_date {
            d.espace(14.0);
            d.reserver(90.0);
            d.colonne(
                l,
                MARGE_G,
                MARGE_D,
                Police::Helvetica,
                CORPS,
                Align::Droite,
                Couleur::NOIR,
            );
        }
    }
    signatures(d, c);
    if let Some(m) = &c.mention {
        d.espace(12.0);
        d.colonne(
            m,
            MARGE_G,
            MARGE_D,
            Police::Helvetica,
            8.5,
            Align::Gauche,
            GRIS,
        );
    }
    for b in c.blocs.iter().filter(coupon_final) {
        bloc(d, b);
    }
}

fn titre_centre(d: &mut Document, h: &Habillage, titre: &str) {
    d.espace(10.0);
    d.reserver(60.0);
    let accent = d.accent();
    if h.style == Style::Classique {
        d.titre(titre);
        return;
    }
    let taille = if h.style == Style::Contemporain {
        19.0
    } else {
        16.0
    };
    d.colonne(
        titre,
        MARGE_G,
        MARGE_D,
        Police::HelveticaGras,
        taille,
        Align::Centre,
        accent,
    );
    if h.style == Style::Contemporain {
        let m = LARGEUR / 2.0;
        let y = d.position() - 4.0;
        d.fond(m - 24.0, y, 48.0, 3.0, accent);
        d.espace(8.0);
    }
    d.espace(8.0);
}

/// Bloc adresse dans la fenêtre de l'enveloppe, lieu et date en dessous.
fn adresse(d: &mut Document, h: &Habillage, c: &Contenu) {
    let (x0, x1) = if h.fenetre_gauche {
        (MARGE_G, MARGE_G + 230.0)
    } else {
        (316.0, MARGE_D)
    };
    d.descendre_a(FENETRE_HAUT);
    for (i, l) in c.destinataire.iter().enumerate() {
        let police = if i == 0 {
            Police::HelveticaGras
        } else {
            Police::Helvetica
        };
        d.colonne(l, x0, x1, police, CORPS, Align::Gauche, Couleur::NOIR);
    }
    // Sous la fenêtre (90 mm du haut) : le reste de la lettre ne doit pas y apparaître.
    d.espace(14.0);
    d.descendre_a(FENETRE_HAUT - 110.0);
    if let Some(l) = &c.lieu_date {
        d.colonne(
            l,
            316.0,
            MARGE_D,
            Police::Helvetica,
            CORPS,
            Align::Gauche,
            Couleur::NOIR,
        );
        d.espace(10.0);
    }
}

fn champs(d: &mut Document, lignes: &[(String, String)]) {
    const COL: f32 = 180.0;
    let classique = d.style() == Some(Style::Classique);
    let contemporain = d.style() == Some(Style::Contemporain);
    let accent = d.accent();
    for (k, v) in lignes {
        d.reserver(20.0);
        let haut = d.position();
        if contemporain {
            d.fond(MARGE_G, haut - 17.0, COL - 8.0, 17.0, accent.teinte(0.10));
        }
        d.espace(3.0);
        let police = if classique {
            Police::Times
        } else {
            Police::Helvetica
        };
        d.texte_a(
            k,
            MARGE_G + 6.0,
            MARGE_G + COL - 12.0,
            haut - 12.0,
            police,
            9.5,
            Align::Gauche,
            GRIS,
        );
        d.colonne(
            v,
            MARGE_G + COL,
            MARGE_D,
            Police::HelveticaGras,
            CORPS,
            Align::Gauche,
            Couleur::NOIR,
        );
        d.descendre_a(haut - 17.0);
        if !contemporain {
            let y = d.position() - 1.0;
            d.trait_libre(MARGE_G, y, MARGE_D, y, 0.3, Couleur::gris(0.75), false);
        }
        d.espace(3.0);
    }
}

fn bloc(d: &mut Document, b: &Bloc) {
    match b {
        Bloc::Paragraphe(t) => {
            d.colonne(
                t,
                MARGE_G,
                MARGE_D,
                Police::Helvetica,
                CORPS,
                Align::Gauche,
                Couleur::NOIR,
            );
            d.espace(7.0);
        }
        Bloc::SousTitre(t) => d.sous_titre(t),
        Bloc::Champs(l) => {
            champs(d, l);
            d.espace(8.0);
        }
        Bloc::Liste(l) => {
            for t in l {
                d.reserver(16.0);
                let y = d.position() - 7.5;
                let accent = d.accent();
                d.fond(MARGE_G + 6.0, y, 3.5, 3.5, accent);
                d.colonne(
                    t,
                    MARGE_G + 18.0,
                    MARGE_D,
                    Police::Helvetica,
                    CORPS,
                    Align::Gauche,
                    Couleur::NOIR,
                );
                d.espace(2.0);
            }
            d.espace(6.0);
        }
        Bloc::Tableau(t) => d.tableau(t),
        Bloc::Encadre(t) => encadre(d, t),
        Bloc::Cases(l) => {
            for t in l {
                d.reserver(18.0);
                let y = d.position();
                let n = Couleur::gris(0.25);
                let (x, b) = (MARGE_G + 2.0, y - 11.0);
                d.trait_libre(x, b, x + 9.0, b, 0.8, n, false);
                d.trait_libre(x, b + 9.0, x + 9.0, b + 9.0, 0.8, n, false);
                d.trait_libre(x, b, x, b + 9.0, 0.8, n, false);
                d.trait_libre(x + 9.0, b, x + 9.0, b + 9.0, 0.8, n, false);
                d.colonne(
                    t,
                    MARGE_G + 20.0,
                    MARGE_D,
                    Police::Helvetica,
                    CORPS,
                    Align::Gauche,
                    Couleur::NOIR,
                );
                d.espace(4.0);
            }
            d.espace(4.0);
        }
        Bloc::LignesVides(n) => {
            for _ in 0..*n {
                d.reserver(22.0);
                d.espace(20.0);
                let y = d.position();
                d.trait_libre(MARGE_G, y, MARGE_D, y, 0.6, Couleur::gris(0.55), true);
            }
            d.espace(10.0);
        }
        Bloc::Coupon { titre, lignes } => coupon(d, titre, lignes),
        Bloc::Totaux(l) => totaux(d, l),
        Bloc::SautDePage => d.saut_de_page(),
        Bloc::Qr { donnees, legende } => {
            d.espace(8.0);
            d.reserver(112.0);
            d.colonne(
                legende,
                MARGE_G,
                MARGE_D,
                Police::Helvetica,
                8.5,
                Align::Gauche,
                GRIS,
            );
            // Une adresse trop longue pour un QR reste lisible dans la légende.
            let _ = d.qr(donnees, 84.0, Align::Gauche);
        }
    }
}

fn encadre(d: &mut Document, texte: &str) {
    let accent = d.accent();
    let largeur = MARGE_D - MARGE_G - 24.0;
    let prepare = d.moteur.preparer(texte);
    let n = d
        .couper_txt(Police::HelveticaGras, CORPS, &prepare, largeur)
        .len() as f32;
    let h = n * CORPS * 1.35 + 16.0;
    d.espace(2.0);
    d.reserver(h);
    let haut = d.position();
    match d.style() {
        Some(Style::Epure) => {
            let c = Couleur::NOIR;
            d.trait_libre(MARGE_G, haut, MARGE_D, haut, 0.8, c, false);
            d.trait_libre(MARGE_G, haut - h, MARGE_D, haut - h, 0.8, c, false);
        }
        _ => {
            d.fond(MARGE_G, haut - h, MARGE_D - MARGE_G, h, accent.teinte(0.09));
            d.fond(MARGE_G, haut - h, 3.0, h, accent);
        }
    }
    d.espace(8.0);
    d.colonne(
        texte,
        MARGE_G + 12.0,
        MARGE_D - 12.0,
        Police::HelveticaGras,
        CORPS,
        Align::Gauche,
        Couleur::NOIR,
    );
    d.descendre_a(haut - h);
    d.espace(10.0);
}

fn coupon(d: &mut Document, titre: &str, lignes: &[String]) {
    d.reserver(70.0 + lignes.len() as f32 * 24.0);
    d.espace(14.0);
    let y = d.position();
    d.trait_libre(
        MARGE_G - 20.0,
        y,
        MARGE_D + 20.0,
        y,
        0.7,
        Couleur::gris(0.4),
        true,
    );
    d.texte_a(
        "à découper et à rapporter",
        MARGE_G,
        MARGE_D,
        y - 10.0,
        Police::Helvetica,
        7.5,
        Align::Centre,
        GRIS,
    );
    d.espace(18.0);
    d.colonne(
        titre,
        MARGE_G,
        MARGE_D,
        Police::HelveticaGras,
        CORPS,
        Align::Gauche,
        Couleur::NOIR,
    );
    for l in lignes {
        d.reserver(24.0);
        d.espace(8.0);
        d.colonne(
            l,
            MARGE_G,
            MARGE_D,
            Police::Helvetica,
            10.0,
            Align::Gauche,
            Couleur::NOIR,
        );
        let y = d.position() - 4.0;
        d.trait_libre(MARGE_G, y, MARGE_D, y, 0.5, Couleur::gris(0.55), true);
        d.espace(4.0);
    }
}

fn totaux(d: &mut Document, lignes: &[(String, String, bool)]) {
    const X0: f32 = 290.0;
    let accent = d.accent();
    for (libelle, montant, fort) in lignes {
        d.reserver(20.0);
        let haut = d.position();
        let (police, couleur) = if *fort {
            if d.style() != Some(Style::Epure) {
                d.fond(X0, haut - 19.0, MARGE_D - X0, 19.0, accent.teinte(0.10));
            } else {
                d.trait_libre(X0, haut, MARGE_D, haut, 1.0, Couleur::NOIR, false);
            }
            (Police::HelveticaGras, accent)
        } else {
            (Police::Helvetica, Couleur::NOIR)
        };
        let base = haut - 13.0;
        d.texte_a(
            libelle,
            X0 + 8.0,
            MARGE_D - 8.0,
            base,
            police,
            CORPS,
            Align::Gauche,
            couleur,
        );
        d.texte_a(
            montant,
            X0,
            MARGE_D - 8.0,
            base,
            police,
            CORPS,
            Align::Droite,
            couleur,
        );
        d.espace(19.0);
    }
    d.espace(8.0);
}

/// Signatures en colonnes, par rangées de trois (la seule signature d'un courrier se place à droite).
fn signatures(d: &mut Document, c: &Contenu) {
    if c.signatures.is_empty() {
        return;
    }
    let n = c.signatures.len().min(3);
    let utile = MARGE_D - MARGE_G;
    d.espace(16.0);
    for rangee in c.signatures.chunks(3) {
        d.reserver(86.0);
        let haut = d.position();
        let mut bas = haut;
        for (i, s) in rangee.iter().enumerate() {
            let (x0, x1) = if n == 1 {
                (316.0, MARGE_D)
            } else {
                let l = utile / n as f32;
                (MARGE_G + l * i as f32, MARGE_G + l * (i + 1) as f32 - 14.0)
            };
            d.y = haut;
            d.colonne(
                &s.qualite,
                x0,
                x1,
                Police::HelveticaGras,
                10.0,
                Align::Gauche,
                Couleur::NOIR,
            );
            if let Some(nom) = &s.nom {
                d.colonne(
                    nom,
                    x0,
                    x1,
                    Police::Helvetica,
                    10.0,
                    Align::Gauche,
                    Couleur::NOIR,
                );
            }
            bas = bas.min(d.position());
        }
        // Place pour signer à la main.
        d.y = bas - 46.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Colonne, Ligne};
    use crate::releve::{texte, verifier_structure};

    fn habillage(style: Style) -> Habillage {
        Habillage {
            style,
            couleur: Couleur::depuis_hex("#0F5E4A"),
            coordonnees: vec![
                "12 rue des Écoles, 75005 Paris".into(),
                "01 02 03 04 05 — accueil@college.example".into(),
            ],
            mentions_pied: "OGEC Saint-Exemple — SIRET 000 000 000 00000 — UAI 0000000A".into(),
            ..Habillage::simple("Collège Saint-Exemple")
        }
    }

    fn contenu(gabarit: Gabarit) -> Contenu {
        let mut t = Tableau::new(vec![
            Colonne::new("Date", 1.0, Align::Gauche),
            Colonne::new("Motif", 3.0, Align::Gauche),
        ]);
        t.lignes
            .push(Ligne::new(vec!["03/03/2027", "Absence non justifiée"]));
        Contenu {
            gabarit,
            titre: "Convocation à la commission éducative".into(),
            reference: Some("2027-SCO-000012".into()),
            lieu_date: Some("Paris, le 12 mars 2027".into()),
            destinataire: vec![
                "Madame et Monsieur Exemple".into(),
                "3 allée des Tilleuls".into(),
                "75005 Paris".into(),
            ],
            objet: Some("commission éducative".into()),
            concerne: vec![
                ("Élève".into(), "Lina EXEMPLE".into()),
                ("Classe".into(), "4e B".into()),
            ],
            blocs: vec![
                Bloc::Paragraphe("Madame, Monsieur, nous vous invitons à la commission.".into()),
                Bloc::Encadre("Jeudi 18 mars 2027 à 17 h 30, salle du conseil.".into()),
                Bloc::SousTitre("Faits".into()),
                Bloc::Tableau(t),
                Bloc::Liste(vec!["Carnet de correspondance".into()]),
                Bloc::Cases(vec!["Je serai présent".into(), "Je serai absent".into()]),
                Bloc::Totaux(vec![("Total".into(), "70,00 EUR".into(), true)]),
                Bloc::LignesVides(2),
                Bloc::Coupon {
                    titre: "Accusé de réception".into(),
                    lignes: vec!["Nom et signature".into()],
                },
            ],
            signatures: vec![Signature {
                qualite: "La cheffe d'établissement".into(),
                nom: Some("Claire Exemple".into()),
            }],
            mention: Some("Vous pouvez vous faire accompagner.".into()),
        }
    }

    #[test]
    fn les_trois_styles_et_tous_les_gabarits_se_lisent() {
        for style in [Style::Classique, Style::Contemporain, Style::Epure] {
            for g in [
                Gabarit::Attestation,
                Gabarit::Lettre,
                Gabarit::Convocation,
                Gabarit::Formulaire,
                Gabarit::Contrat,
                Gabarit::Releve,
                Gabarit::Liste,
            ] {
                let pdf = rendre_document(Meta::default(), &habillage(style), &contenu(g));
                verifier_structure(&pdf);
                let t = texte(&pdf);
                for attendu in [
                    "Collège Saint-Exemple",
                    "Lina EXEMPLE",
                    "salle du conseil",
                    "Absence non justifiée",
                    "70,00 EUR",
                    "Claire Exemple",
                    "UAI 0000000A",
                    "Page 1 sur",
                ] {
                    assert!(
                        t.contains(attendu),
                        "{style:?} {g:?} : « {attendu} » absent : {t}"
                    );
                }
            }
        }
    }

    #[test]
    fn toutes_les_signatures_sont_imprimees() {
        let mut c = contenu(Gabarit::Contrat);
        c.signatures = (1..=7)
            .map(|i| Signature {
                qualite: format!("Signataire numéro {i}"),
                nom: None,
            })
            .collect();
        let t = texte(&rendre_document(
            Meta::default(),
            &habillage(Style::Contemporain),
            &c,
        ));
        for i in 1..=7 {
            assert!(t.contains(&format!("Signataire numéro {i}")), "{i} : {t}");
        }
    }

    #[test]
    fn styles_depuis_leur_code_et_couleurs() {
        for s in [Style::Classique, Style::Contemporain, Style::Epure] {
            assert_eq!(Style::depuis_code(s.code()), s);
        }
        assert_eq!(Style::depuis_code("institutionnelle"), Style::Classique);
        assert!(Couleur::depuis_hex("#1F3A93").is_some());
        assert!(Couleur::depuis_hex("1F3A93").is_none());
        assert!(Couleur::depuis_hex("#zzzzzz").is_none());
        assert_eq!(habillage(Style::Epure).accent(), Couleur::NOIR);
    }

    /// Aperçus à regarder à l'œil : `ENT_PDF_SORTIE=/dossier cargo test -p ent-pdf apercus_styles`.
    #[test]
    fn apercus_styles() {
        let Ok(dossier) = std::env::var("ENT_PDF_SORTIE") else {
            return;
        };
        let logo = std::env::var("ENT_PDF_LOGO")
            .ok()
            .and_then(|p| std::fs::read(p).ok());
        for style in [Style::Classique, Style::Contemporain, Style::Epure] {
            let mut h = habillage(style);
            h.logo.clone_from(&logo);
            for (nom, g) in [
                ("lettre", Gabarit::Lettre),
                ("convocation", Gabarit::Convocation),
                ("attestation", Gabarit::Attestation),
            ] {
                let pdf = rendre_document(Meta::default(), &h, &contenu(g));
                std::fs::write(format!("{dossier}/{}-{nom}.pdf", style.code()), pdf).unwrap();
            }
        }
    }
}
