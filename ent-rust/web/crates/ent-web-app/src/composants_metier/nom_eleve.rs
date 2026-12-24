//! « Prénom Nom » d'un élève à partir de son identifiant (`GET /eleves/{id}`). Le serveur décide de ce qui est visible :
//! sans réponse, le libellé neutre « Élève » s'affiche.

use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::session;

#[component]
pub fn NomEleve(eleve: Uuid) -> impl IntoView {
    let fiche =
        LocalResource::new(move || async move { session::client().fiche_eleve(eleve).await });
    view! {
        {move || match fiche.get() {
            Some(Ok(f)) => format!("{} {}", f.prenom, f.nom),
            _ => "Élève".to_string(),
        }}
    }
}
