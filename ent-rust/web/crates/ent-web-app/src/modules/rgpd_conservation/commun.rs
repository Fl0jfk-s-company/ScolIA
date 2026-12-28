//! Petits morceaux communs aux écrans de fin de conservation.

use ent_web_api::conservation_types::PieceJointeReq;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::modele::{motif, piece_jointe, Avancement};
use crate::modules::evaluations_cohabitation::fichiers::lire_fichiers;
use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::ecriture::Ecriture;

/// Étapes numérotées ; l'état est écrit en toutes lettres (jamais la couleur seule).
pub(super) fn liste_etapes<S: Into<String>>(etapes: Vec<(S, Avancement)>) -> impl IntoView {
    view! {
        <ol class="rgpd-grille">
            {etapes.into_iter().map(|(libelle, a)| {
                let courante = (a == Avancement::Maintenant).then_some("step");
                let libelle: String = libelle.into();
                view! {
                    <li aria-current=courante>
                        <strong>{libelle}</strong>" : "{a.libelle()}
                    </li>
                }
            }).collect_view()}
        </ol>
    }
}

/// Mot de passe (ou passkey) demandé avant un geste sensible.
#[component]
pub(super) fn MotDePasse(#[prop(into)] id: String, champ: RwSignal<String>) -> impl IntoView {
    view! {
        <ChampTexte id=id libelle="Votre mot de passe" valeur=champ genre="password"
            autocomplete="current-password"/>
        <ConfirmerParPasskey champ=champ/>
    }
}

/// Fichier joint (PDF ou image, 10 Mo au plus).
#[component]
pub(super) fn ChampPiece(
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    piece: RwSignal<Option<PieceJointeReq>>,
) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let pour = id.clone();
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for=pour>{libelle}</label>
            <input id=id class="ui-champ__controle" type="file"
                accept="application/pdf,image/png,image/jpeg,image/webp"
                on:change=move |ev| {
                    let entree = event_target::<web_sys::HtmlInputElement>(&ev);
                    piece.set(None);
                    erreur.set(None);
                    spawn_local(async move {
                        match lire_fichiers(&entree).await.into_iter().next() {
                            Some(Ok((nom, octets))) => match piece_jointe(&nom, &octets) {
                                Ok(p) => {
                                    let _ = piece.try_set(Some(p));
                                }
                                Err(m) => {
                                    let _ = erreur.try_set(Some(m));
                                }
                            },
                            Some(Err((_, raison))) => {
                                let _ = erreur.try_set(Some(format!("Fichier refusé : {raison}.")));
                            }
                            None => {}
                        }
                    });
                }/>
        </div>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
    }
}

/// Un geste secondaire, replié, qui demande un motif.
#[component]
pub(super) fn GesteAvecMotif(
    #[prop(into)] id: String,
    /// Titre replié et libellé du bouton.
    #[prop(into)]
    titre: String,
    ecriture: Ecriture,
    on_valider: Callback<String>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let bouton = titre.clone();
    view! {
        <details>
            <summary>{titre}</summary>
            <form class="rgpd-formulaire" novalidate on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                match motif(&texte.get_untracked()) {
                    Ok(m) => on_valider.run(m),
                    Err(m) => ecriture.erreur.set(Some(m)),
                }
            }>
                <ZoneTexte id=id libelle="Pourquoi" valeur=texte requis=true/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>
                        {bouton}
                    </Bouton>
                </div>
            </form>
        </details>
    }
}
