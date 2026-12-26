//! « Qui peut écrire à qui » (socle 16, matrice) : sept réglages de l'établissement. Le serveur décide qui les
//! modifie et rapporte son refus.

use ent_web_api::MatriceMessagerie;
use ent_web_ui::{Alerte, Bouton, Case, Niveau, Selection, Squelette};
use leptos::prelude::*;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SectionMatrice() -> impl IntoView {
    let matrice = LocalResource::new(|| async { session::client().matrice_messagerie().await });
    view! {
        <section aria-labelledby="matrice-titre">
            <h2 id="matrice-titre">"Qui peut écrire à qui"</h2>
            {move || match matrice.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| matrice.refetch())/> }.into_any(),
                Some(Ok(m)) => view! { <FormulaireMatrice initial=m recharger=Callback::new(move |_| matrice.refetch())/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireMatrice(initial: MatriceMessagerie, recharger: Callback<()>) -> impl IntoView {
    let fam_profs = RwSignal::new(initial.familles_vers_professeurs);
    let fam_direction = RwSignal::new(initial.familles_vers_direction);
    let el_profs = RwSignal::new(initial.eleves_vers_professeurs);
    let el_el = RwSignal::new(initial.eleves_vers_eleves);
    let aesh = RwSignal::new(initial.aesh_vers_familles);
    let majeurs = RwSignal::new(initial.secretariat_vers_majeurs);
    let pieces = RwSignal::new(initial.pieces_familles);
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = MatriceMessagerie {
            familles_vers_professeurs: fam_profs.get_untracked(),
            familles_vers_direction: fam_direction.get_untracked(),
            eleves_vers_professeurs: el_profs.get_untracked(),
            eleves_vers_eleves: el_el.get_untracked(),
            aesh_vers_familles: aesh.get_untracked(),
            secretariat_vers_majeurs: majeurs.get_untracked(),
            pieces_familles: pieces.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client()
                .definir_matrice_messagerie(&m)
                .await
                .map(|_| "Réglages enregistrés.".to_string())
        });
    };
    let choix = |l: &[(&str, &str)]| {
        l.iter()
            .map(|(c, t)| (c.to_string(), t.to_string()))
            .collect::<Vec<_>>()
    };
    view! {
        <form class="msg-suivi-formulaire" on:submit=envoyer>
            <Case id="matrice-fam-profs" libelle="Les familles peuvent écrire aux professeurs de leur enfant" coche=fam_profs desactive=occupe/>
            <Case id="matrice-fam-dir" libelle="Les familles peuvent écrire directement à la direction" coche=fam_direction desactive=occupe/>
            <Case id="matrice-el-profs" libelle="Les élèves peuvent écrire à leurs professeurs" coche=el_profs desactive=occupe/>
            <Selection
                id="matrice-el-el"
                libelle="Les élèves peuvent écrire entre eux"
                valeur=el_el
                options=choix(&[("non", "Non"), ("delegues", "Délégués seulement"), ("classe", "Au sein de la classe")])
                desactive=occupe
            />
            <Selection
                id="matrice-aesh"
                libelle="Les accompagnants (AESH) et les familles"
                valeur=aesh
                options=choix(&[("non", "Aucun échange"), ("repondre", "Répondre dans une conversation ouverte"), ("ouvrir", "Ouvrir une conversation")])
                desactive=occupe
            />
            <Case id="matrice-majeurs" libelle="Le secrétariat écrit directement aux élèves majeurs" coche=majeurs desactive=occupe/>
            <Case id="matrice-pieces" libelle="Les familles peuvent joindre des pièces" coche=pieces desactive=occupe/>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="msg-suivi-actions">
                <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}
