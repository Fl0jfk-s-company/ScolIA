//! Documents RH d'un agent : téléversement d'un fichier (socle 7, domaine « rh »). Le document téléversé est ensuite proposé
//! dans la liste du rattachement au dossier d'embauche. Aucune règle ici : le serveur contrôle le droit, le type réel du
//! fichier (par signature binaire), la taille et le plafond de documents par agent.

use ent_web_ui::{Bouton, ChampTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::fichiers::{lire_piece_choisie, Lecture, PieceChoisie};
use super::modele::controler_titre_document;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

#[component]
pub fn Televersement(salarie: Uuid, ecriture: Ecriture) -> impl IntoView {
    let titre = RwSignal::new(String::new());
    let piece = RwSignal::new(None::<PieceChoisie>);
    let erreur = RwSignal::new(None::<String>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        spawn_local(async move {
            match lire_piece_choisie(&input).await {
                Lecture::Aucun => piece.set(None),
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    piece.set(Some(f));
                }
                Lecture::Refuse(m) => {
                    input.set_value("");
                    piece.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = match controler_titre_document(&titre.get_untracked()) {
            Ok(t) => t,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        let Some(f) = piece.get_untracked() else {
            erreur.set(Some("Choisissez d'abord un fichier.".to_string()));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .rh_televerser_document(salarie, &t, &f.nom, &f.mime, &f.octets)
                .await?;
            // Le formulaire n'est vidé qu'une fois le document accepté : un refus du serveur laisse la saisie.
            titre.set(String::new());
            piece.set(None);
            if let Some(input) = champ.get_untracked() {
                input.set_value("");
            }
            Ok("Document téléversé : il est maintenant proposé au rattachement.".to_string())
        });
    };
    view! {
        <form class="rhe-formulaire" on:submit=envoyer novalidate=true aria-label="Téléverser un document RH">
            <strong>"Téléverser un document RH"</strong>
            <ChampTexte id="doc-titre" libelle="Intitulé du document" valeur=titre requis=true/>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="doc-fichier">"Fichier"</label>
                <input
                    id="doc-fichier"
                    class="ui-champ__controle"
                    type="file"
                    node_ref=champ
                    aria-describedby="doc-fichier-aide"
                    on:change=choisir
                />
                <p id="doc-fichier-aide" class="ui-champ__aide">
                    "PDF ou image, 10 Mo au maximum. Le contenu est contrôlé par le serveur ; le document reste réservé à la gestion RH."
                </p>
            </div>
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <div class="rhe-actions">
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Téléverser le document"</Bouton>
            </div>
        </form>
    }
}
