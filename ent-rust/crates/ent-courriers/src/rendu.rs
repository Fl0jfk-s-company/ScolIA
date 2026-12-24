//! Passage d'un texte composé au moteur de documents (`ent-pdf`) : aucune mise en page ici.

use crate::{Bloc, Compose, Forme};
use ent_pdf::{Align, Colonne, Contenu, Gabarit, Ligne, Signature, Tableau};

/// Ce qui entoure le texte : destinataire, date et référence.
#[derive(Debug, Clone, Default)]
pub struct Entete {
    pub reference: Option<String>,
    pub lieu_date: Option<String>,
    /// Nom puis lignes d'adresse.
    pub destinataire: Vec<String>,
    pub signataire: Option<String>,
}

fn gabarit(f: Forme) -> Gabarit {
    match f {
        Forme::Attestation => Gabarit::Attestation,
        Forme::Lettre => Gabarit::Lettre,
        Forme::Convocation => Gabarit::Convocation,
        Forme::Formulaire => Gabarit::Formulaire,
        Forme::Contrat => Gabarit::Contrat,
        Forme::Releve => Gabarit::Releve,
        Forme::Liste => Gabarit::Liste,
    }
}

/// Largeurs relatives d'après l'intitulé : les colonnes courtes (numéro, date, case) restent étroites.
fn poids(colonne: &str) -> f32 {
    match colonne {
        "" => 0.6,
        "N°" => 0.5,
        "Date" | "Heure" | "Créneau" | "Minutes" | "Du" | "Au" | "Entrée" | "Sortie" | "Jour" => {
            1.0
        }
        "Présent" | "Absent" | "Aller" | "Retour" | "Justifiée" | "Classe" => 0.9,
        _ => 2.0,
    }
}

fn tableau(colonnes: Vec<String>, lignes: Vec<Vec<String>>) -> Tableau {
    let n = colonnes.len();
    let mut t = Tableau::new(
        colonnes
            .iter()
            .map(|c| Colonne::new(c, poids(c), Align::Gauche))
            .collect(),
    );
    t.lignes = lignes
        .into_iter()
        .map(|mut l| {
            l.resize(n, String::new());
            Ligne::new(l)
        })
        .collect();
    t
}

fn bloc(b: Bloc) -> ent_pdf::Bloc {
    use ent_pdf::Bloc as P;
    match b {
        Bloc::Paragraphe(t) => P::Paragraphe(t),
        Bloc::SousTitre(t) => P::SousTitre(t),
        Bloc::Champs(l) => P::Champs(l),
        Bloc::Liste(l) => P::Liste(l),
        Bloc::Cases(l) => P::Cases(l),
        Bloc::Encadre(t) => P::Encadre(t),
        // Un tableau vide s'écrit : mieux qu'une grille sans ligne que l'on croirait oubliée.
        Bloc::Tableau { lignes, .. } if lignes.is_empty() => P::Paragraphe("Néant.".into()),
        Bloc::Tableau { colonnes, lignes } => P::Tableau(tableau(colonnes, lignes)),
        Bloc::LignesVides(n) => P::LignesVides(n),
        Bloc::Coupon { titre, lignes } => P::Coupon { titre, lignes },
        Bloc::SautDePage => P::SautDePage,
    }
}

/// Le contenu à remettre au moteur.
pub fn contenu(c: Compose, e: Entete) -> Contenu {
    let premier = c.signatures.len() == 1;
    Contenu {
        gabarit: gabarit(c.forme),
        titre: c.titre,
        reference: e.reference,
        lieu_date: e.lieu_date,
        destinataire: e.destinataire,
        objet: c.objet,
        concerne: Vec::new(),
        blocs: c.blocs.into_iter().map(bloc).collect(),
        signatures: c
            .signatures
            .into_iter()
            .map(|qualite| Signature {
                qualite,
                nom: e.signataire.clone().filter(|_| premier),
            })
            .collect(),
        mention: None,
    }
}

/// Une pièce **déjà émise** et figée (procédure disciplinaire) : le texte est imprimé tel quel.
pub fn contenu_fige(titre: &str, texte: &str, forme: Forme, e: Entete) -> Contenu {
    let blocs = texte
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| ent_pdf::Bloc::Paragraphe(p.to_string()))
        .collect();
    Contenu {
        gabarit: gabarit(forme),
        titre: titre.to_string(),
        reference: e.reference,
        lieu_date: e.lieu_date,
        destinataire: e.destinataire,
        blocs,
        signatures: vec![Signature {
            qualite: "Le chef d'établissement".into(),
            nom: e.signataire,
        }],
        ..Contenu::default()
    }
}
