//! Bouton qui demande une confirmation avant un geste lourd (socle 41). Annuler est le choix par défaut : le focus y arrive
//! à l'ouverture. Le geste ne part qu'après « Confirmer » ; le serveur reste juge.

use ent_web_ui::{Bouton, Confirmation, Variante};
use leptos::prelude::*;

#[component]
pub fn BoutonConfirme(
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    #[prop(into)] titre: String,
    #[prop(into)] message: String,
    #[prop(optional)] danger: bool,
    #[prop(optional, into)] desactive: Signal<bool>,
    on_confirmer: Callback<()>,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let libelle_confirmer = libelle.clone();
    view! {
        <Bouton
            variante=if danger { Variante::Danger } else { Variante::Secondaire }
            desactive=desactive
            on_click=Callback::new(move |_| ouvert.set(true))>
            {libelle}
        </Bouton>
        <Confirmation ouvert=ouvert id=id titre=titre message=message libelle_confirmer=libelle_confirmer
            danger=danger on_confirmer=on_confirmer/>
    }
}
