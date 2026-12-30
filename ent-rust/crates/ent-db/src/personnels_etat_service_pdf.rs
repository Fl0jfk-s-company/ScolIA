//! Mise en page de l'**état de service** d'un enseignant (socle 6, lot P8) : obligation, composantes, cours, écart, deux
//! signatures. Les données viennent de la version figée ; aucune n'est interprétée. Ni grade, ni montant (R-P11).

use ent_pdf::{
    rendre_document, Align, Bloc, Colonne, Contenu, Couleur, Gabarit, Habillage, Ligne, Meta,
    Signature, Style, Tableau,
};

use crate::documents::{DemandeRendu, ErreurRendu};

/// Lignes numérotées d'une même famille : `cours.000`, `cours.001`…
fn toutes<'a>(d: &'a DemandeRendu<'_>, famille: &str) -> Vec<&'a str> {
    d.donnees
        .iter()
        .filter(|x| {
            x.cle
                .strip_prefix(famille)
                .is_some_and(|r| r.starts_with('.'))
        })
        .map(|x| x.valeur.as_str())
        .collect()
}

pub(crate) fn une<'a>(d: &'a DemandeRendu<'_>, cle: &str) -> &'a str {
    d.donnees
        .iter()
        .find(|x| x.cle == cle)
        .map_or("", |x| x.valeur.as_str())
}

fn tableau(entetes: &[(&str, f32)], lignes: Vec<Vec<String>>) -> Bloc {
    let dernier = entetes.len().saturating_sub(1);
    let mut t = Tableau::new(
        entetes
            .iter()
            .enumerate()
            .map(|(i, (l, p))| {
                Colonne::new(
                    l,
                    *p,
                    if i == dernier {
                        Align::Droite
                    } else {
                        Align::Gauche
                    },
                )
            })
            .collect(),
    );
    t.lignes = lignes.into_iter().map(Ligne::new).collect();
    Bloc::Tableau(t)
}

/// Habillage de l'établissement ; à défaut, la charte simple au nom de l'entité.
pub(crate) fn habillage(d: &DemandeRendu<'_>) -> Habillage {
    let mut h = match d.habillage {
        Some(h) => h.clone(),
        None => {
            let mut h = Habillage::simple(d.entite_raison_sociale);
            h.style = Style::depuis_code(d.style);
            h.couleur = d.couleur_principale.and_then(Couleur::depuis_hex);
            h.mentions_pied = d.mentions_pied.unwrap_or("").to_string();
            h
        }
    };
    h.etablissement = d.entite_raison_sociale.to_string();
    h
}

pub(crate) fn rendre(d: &DemandeRendu<'_>) -> Result<Vec<u8>, ErreurRendu> {
    if une(d, "agent").is_empty() || une(d, "annee").is_empty() || une(d, "obligation").is_empty() {
        return Err(ErreurRendu::Impossible(
            "agent, année ou obligation absents de l'état de service".into(),
        ));
    }
    let h = habillage(d);

    let colonnes = |v: &str| v.split('|').map(str::to_string).collect::<Vec<_>>();
    let mut blocs = vec![Bloc::Champs(vec![
        ("Enseignant".into(), une(d, "agent").into()),
        ("Année scolaire".into(), une(d, "annee").into()),
        (
            "Obligation hebdomadaire".into(),
            une(d, "obligation").into(),
        ),
    ])];
    let composantes = toutes(d, "composante");
    if !composantes.is_empty() {
        blocs.push(Bloc::SousTitre(
            "Décharges, pondérations et compléments".into(),
        ));
        blocs.push(tableau(
            &[("Nature", 2.0), ("Motif", 3.0), ("Heures", 1.0)],
            composantes.into_iter().map(colonnes).collect(),
        ));
    }
    blocs.push(Bloc::SousTitre("Cours confiés".into()));
    let cours = toutes(d, "cours");
    if cours.is_empty() {
        blocs.push(Bloc::Paragraphe(
            "Aucun cours à la date de cet état.".into(),
        ));
    } else {
        blocs.push(tableau(
            &[("Classe ou groupe et matière", 5.0), ("Heures", 1.0)],
            cours.into_iter().map(colonnes).collect(),
        ));
    }
    let totaux = [
        ("Service dû dans l'établissement", "du_ici", false),
        ("Heures de cours", "attribuees", false),
        ("Heures comptées, pondérations comprises", "comptees", false),
        ("Écart", "ecart", true),
        (
            "Heures supplémentaires de l'année, par semaine",
            "heures_sup",
            true,
        ),
    ];
    blocs.push(Bloc::Totaux(
        totaux
            .iter()
            .filter(|(_, c, _)| !une(d, c).is_empty())
            .map(|(l, c, g)| (l.to_string(), une(d, c).to_string(), *g))
            .collect(),
    ));
    blocs.push(Bloc::Paragraphe(
        "La signature atteste la lecture de cet état. L'enseignant peut y joindre des réserves : elles sont conservées avec \
         le document et n'empêchent pas la signature."
            .into(),
    ));

    Ok(rendre_document(
        Meta {
            titre: "État de service".into(),
            auteur: d.entite_raison_sociale.to_string(),
            creation: None,
        },
        &h,
        &Contenu {
            gabarit: Gabarit::Contrat,
            titre: "État de service".into(),
            reference: Some(format!("N° {}", d.numero_affiche)),
            blocs,
            signatures: vec![
                Signature {
                    qualite: "L'enseignant".into(),
                    nom: Some(une(d, "agent").to_string()),
                },
                Signature {
                    qualite: "La direction".into(),
                    nom: None,
                },
            ],
            ..Contenu::default()
        },
    ))
}
