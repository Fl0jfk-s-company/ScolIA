//! Suivi des documents (socle 7, DCT-126, `/web/documents/suivi`) : ce qui attend et ce qui bloque, chaque ligne menant
//! à l'écran où agir. Le serveur ne rend à chacun que les blocs de ses droits.

use ent_web_ui::{AccesRefuse, EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::{IDENTITE_DOCUMENTS, PIECES_DEMANDEES, SIGNATURES};
use crate::noyau::session;

/// Droits qui ouvrent au moins un bloc du tableau.
pub const DROITS: [&str; 4] = [
    "documents.pieces.demander",
    "documents.pieces.controler",
    "documents.signatures.gerer",
    "documents.modeles.parametrer",
];

/// Libellé et écran d'action d'un bloc. Un code inconnu (serveur plus récent) n'est pas affiché.
fn bloc(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "pieces_a_controler" => ("Pièces à contrôler", PIECES_DEMANDEES),
        "pieces_en_analyse" => ("Pièces en attente d'analyse antivirus", PIECES_DEMANDEES),
        "pieces_ecartees" => ("Fichiers écartés à l'analyse (30 jours)", PIECES_DEMANDEES),
        "demandes_en_retard" => ("Demandes de pièces en retard", PIECES_DEMANDEES),
        "signatures_bientot" => ("Signatures à échéance dans la semaine", SIGNATURES),
        "signatures_sans_suite" => ("Signatures refusées ou échues (30 jours)", SIGNATURES),
        "identite_incomplete" => (
            "Identité des documents incomplète (adresse, numéro UAI)",
            IDENTITE_DOCUMENTS,
        ),
        _ => return None,
    })
}

#[component]
pub fn PageSuiviDocuments() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Suivi des documents"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Suivi des documents".to_string()
            sous_titre="Ce qui attend et ce qui bloque.".to_string()
        />
        {move || {
            let m = moteur.get();
            if DROITS.iter().any(|d| m.a(d)) {
                view! { <Tableau/> }.into_any()
            } else {
                view! { <AccesRefuse message="Ce suivi est réservé au personnel qui gère les documents."/> }.into_any()
            }
        }}
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let lignes =
        LocalResource::new(move || async move { session::client().documents_bord().await });
    view! {
        {move || match lignes.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lignes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien en attente" message="Aucune pièce, signature ou réglage ne demande d'action."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="pile">
                    {l.into_iter().filter_map(|x| {
                        let (libelle, ecran) = bloc(&x.code)?;
                        let texte = if x.code == "identite_incomplete" {
                            libelle.to_string()
                        } else {
                            format!("{libelle} : {}", x.nombre)
                        };
                        Some(view! { <li class="carte"><a href=ecran>{texte}</a></li> })
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_bloc_du_serveur_a_son_libelle_et_son_ecran() {
        for code in [
            "pieces_a_controler",
            "pieces_en_analyse",
            "pieces_ecartees",
            "demandes_en_retard",
            "signatures_bientot",
            "signatures_sans_suite",
            "identite_incomplete",
        ] {
            assert!(bloc(code).is_some(), "{code}");
        }
        assert!(bloc("inconnu").is_none());
    }
}
