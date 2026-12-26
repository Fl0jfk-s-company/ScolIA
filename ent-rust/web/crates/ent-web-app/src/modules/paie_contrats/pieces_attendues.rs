//! Pièces attendues par type de contrat (`rh.parametrer`, socle 49) : pour chaque nature de pièce, « non demandée »,
//! « facultative » ou « obligatoire ». L'enregistrement remplace la liste du type ; le serveur contrôle le droit, le type et
//! les natures (liste fermée, ni pièce médicale ni pièce disciplinaire) et trace le réglage.

use ent_web_ui::{Bouton, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele::{
    choix_piece_attendue, libelle_piece, libelle_type, phrase_pieces_attendues,
    pieces_depuis_choix, CHOIX_PIECE_ATTENDUE, NATURES_PIECE, TYPES_CONTRAT,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use ent_web_api::ApiError;

#[component]
pub fn PiecesAttendues() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let type_contrat = RwSignal::new("cdi".to_string());
    let types: Vec<(String, String)> = TYPES_CONTRAT
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let courantes = LocalResource::new(move || {
        let (t, _) = (type_contrat.get(), version.get());
        async move { session::client().rh_pieces_attendues(&t).await }
    });
    view! {
        <section class="rhe-section" aria-labelledby="pa-titre">
            <h2 id="pa-titre" class="vs-section-titre">"Pièces attendues par type de contrat"</h2>
            <p class="texte-attenue">
                "Ce réglage décide quand le dossier d'embauche d'un salarié est « complet » : seules les pièces obligatoires comptent. L'enregistrement remplace la liste du type de contrat choisi et reste tracé."
            </p>
            <RetourEcriture ecriture=ecriture/>
            <Selection id="pa-type" libelle="Type de contrat" valeur=type_contrat options=types/>
            {move || match courantes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des pièces attendues…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| courantes.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <Reglage type_contrat=type_contrat courantes=l ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Reglage(
    type_contrat: RwSignal<String>,
    courantes: Vec<ent_types::paie_rh::PieceAttendueDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let resume = phrase_pieces_attendues(&courantes);
    let options: Vec<(String, String)> = CHOIX_PIECE_ATTENDUE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let choix: Vec<(String, RwSignal<String>)> = NATURES_PIECE
        .iter()
        .map(|(nature, _)| {
            (
                nature.to_string(),
                RwSignal::new(choix_piece_attendue(&courantes, nature).to_string()),
            )
        })
        .collect();
    let pour_envoi = choix.clone();
    let enregistrer = Callback::new(move |_| {
        let t = type_contrat.get_untracked();
        let saisie: Vec<(String, String)> = pour_envoi
            .iter()
            .map(|(n, s)| (n.clone(), s.get_untracked()))
            .collect();
        ecriture.lancer(async move {
            let pieces = pieces_depuis_choix(&t, &saisie).map_err(ApiError::Invalide)?;
            session::client().rh_parametrer_pieces(&t, &pieces).await?;
            Ok(format!(
                "Pièces attendues enregistrées pour {}.",
                libelle_type(&t)
            ))
        });
    });
    view! {
        <p><strong>{move || libelle_type(&type_contrat.get())}</strong>" : "{resume}</p>
        {if choix.is_empty() { view! { <EtatVide titre="Aucune nature" message="Aucune nature de pièce n'est proposée."/> }.into_any() } else {
            view! {
                <div class="rhe-grille">
                    {choix.into_iter().map(|(nature, valeur)| {
                        view! { <Selection id=format!("pa-{nature}") libelle=libelle_piece(&nature) valeur=valeur options=options.clone()/> }
                    }).collect_view()}
                </div>
            }.into_any()
        }}
        <div class="rhe-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer les pièces attendues"</Bouton>
        </div>
    }
}
