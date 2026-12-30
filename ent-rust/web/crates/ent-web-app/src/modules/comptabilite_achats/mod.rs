//! Comptabilité, achats (socle 48, écrans CG-W1 et CG-W2) : `/web/comptabilite/fournisseurs` (fiches, IBAN avec contre-appel et
//! second valideur, vigilance, blocage) et `/web/comptabilite/achats` (mes demandes, file du valideur, commandes, réceptions,
//! reliquats). L'écran n'ajoute aucune règle : droits `fournisseurs.*` et `achats.*`, séparation des tâches, seuils, carence d'IBAN et
//! disponible budgétaire sont ceux du serveur. **Aucun IBAN complet n'est jamais affiché** (masque seulement) ; aucun nom d'élève
//! ni de famille (R-CG21).

mod achats;
mod catalogue;
mod contrats;
mod enveloppes;
mod fournisseurs;
pub(crate) mod modele;
mod public;
mod receptions;

pub use achats::PageAchats;
pub use catalogue::{PageCatalogueAchats, ADRESSE_CATALOGUE_ACHATS};
pub use contrats::{PageContrats, ADRESSE_CONTRATS};
pub use fournisseurs::PageFournisseurs;

use leptos::prelude::*;

use crate::noyau::ecriture::Ecriture;

/// Motif saisi puis action : le bouton reste inactif tant que le motif manque (le serveur le refuserait de toute façon).
#[component]
pub(crate) fn ActionMotif(
    #[prop(into)] id: String,
    #[prop(into)] libelle_bouton: String,
    #[prop(into)] libelle_motif: String,
    ecriture: Ecriture,
    action: Callback<String>,
) -> impl IntoView {
    use ent_web_ui::{Bouton, ChampTexte, Variante};
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let champ = id.clone();
    view! {
        <details>
            <summary>{libelle_bouton.clone()}</summary>
            <ChampTexte id=champ libelle=libelle_motif valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match modele::motif_obligatoire(&motif.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(m) => {
                        erreur.set(None);
                        action.run(m);
                    }
                }
            })>{libelle_bouton}</Bouton>
        </details>
    }
}
