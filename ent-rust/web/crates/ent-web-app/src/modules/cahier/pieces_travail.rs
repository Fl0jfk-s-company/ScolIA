//! L31 ET8 : pièces jointes d'un travail du cahier, côté professeur (liste, ajout, retrait). Le serveur contrôle le
//! contenu et les droits ; l'ouverture passe par un lien court (`ouvrir_piece`).

use ent_web_api::cahier_types::PieceCahierDto;
use ent_web_api::depot_fichier;
use ent_web_ui::{Alerte, Bouton, Niveau, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::fichiers::{lire_fichier_choisi, Lecture};
use super::modele::libelle_taille;
use super::ouvrir_piece;
use crate::noyau::ecriture::message_echec;
use crate::noyau::session;

#[component]
pub(crate) fn PiecesDuTravail(travail: Uuid, pieces: Vec<PieceCahierDto>) -> impl IntoView {
    let pieces = RwSignal::new(pieces);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let champ = NodeRef::<leptos::html::Input>::new();
    let identifiant = format!("cdt-piece-{travail}");
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Aucun => {}
                Lecture::Refuse(m) => erreur.set(Some(m)),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    en_cours.set(true);
                    let corps = depot_fichier(&f.nom, &f.mime, &f.octets);
                    match session::client()
                        .cdt_travail_piece_ajouter(travail, &corps)
                        .await
                    {
                        Ok(t) => pieces.set(t.pieces),
                        Err(e) => erreur.set(Some(message_echec(e))),
                    }
                    en_cours.set(false);
                }
            }
            input.set_value("");
        });
    };
    let retirer = move |piece: Uuid| {
        if en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            match session::client()
                .cdt_travail_piece_retirer(travail, piece)
                .await
            {
                Ok(t) => pieces.set(t.pieces),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };
    view! {
        <div class="ui-champ">
            <label class="ui-champ__libelle" for=identifiant.clone()>"Joindre un fichier (10 Mo au maximum)"</label>
            <input id=identifiant.clone() class="ui-champ__controle" type="file" node_ref=champ
                disabled=move || en_cours.get() on:change=choisir/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ul class="cdt-liste" aria-label="Fichiers joints">
                {move || pieces.get().into_iter().map(|p| {
                    let id = p.id;
                    let ouvrir = format!("Télécharger {}", p.nom);
                    let enlever = format!("Retirer {}", p.nom);
                    view! {
                        <li class="cdt-travail__detail">
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=ouvrir
                                on_click=Callback::new(move |_| ouvrir_piece(id, erreur))>
                                {format!("{} ({})", p.nom, libelle_taille(p.taille_octets))}
                            </Bouton>
                            " "
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=enlever
                                on_click=Callback::new(move |_| retirer(id))>
                                "Retirer"
                            </Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </div>
    }
}
