//! Mise en page du **procès-verbal d'installation** (socle 6, lot P16, PRS-116) : qui prend ses fonctions, à quel titre, quel jour.
//! Ni adresse, ni date de naissance, ni rémunération.

use ent_pdf::{rendre_document, Bloc, Contenu, Gabarit, Meta, Signature};

use crate::documents::{DemandeRendu, ErreurRendu};
use crate::personnels_etat_service_pdf::{habillage, une};

pub(crate) fn rendre(d: &DemandeRendu<'_>) -> Result<Vec<u8>, ErreurRendu> {
    let (agent, installe) = (une(d, "agent"), une(d, "installe_le"));
    if agent.is_empty() || installe.is_empty() {
        return Err(ErreurRendu::Impossible(
            "agent ou date absents du procès-verbal d'installation".into(),
        ));
    }
    let champs = [
        ("Nom et prénom", agent),
        ("Fonction", une(d, "fonction")),
        ("Engagement", une(d, "nature")),
        ("Début prévu", une(d, "du")),
        ("Fin prévue", une(d, "au")),
        ("Prise de fonctions", installe),
    ];
    let blocs = vec![
        Bloc::Paragraphe(format!(
            "Le {installe}, {agent} a pris ses fonctions dans l'établissement {}.",
            d.entite_raison_sociale
        )),
        Bloc::Champs(
            champs
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(l, v)| (l.to_string(), v.to_string()))
                .collect(),
        ),
        Bloc::Paragraphe(
            "Le présent procès-verbal est établi pour servir et valoir ce que de droit.".into(),
        ),
    ];
    Ok(rendre_document(
        Meta {
            titre: "Procès-verbal d'installation".into(),
            auteur: d.entite_raison_sociale.to_string(),
            creation: None,
        },
        &habillage(d),
        &Contenu {
            gabarit: Gabarit::Contrat,
            titre: "Procès-verbal d'installation".into(),
            reference: Some(format!("N° {}", d.numero_affiche)),
            blocs,
            signatures: vec![
                Signature {
                    qualite: "L'agent".into(),
                    nom: Some(agent.to_string()),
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
