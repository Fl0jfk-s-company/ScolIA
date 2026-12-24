//! Recherche d'un agent par le personnel (`GET /personnels/annuaire`) : champ, résultats et choix. Seuls les agents
//! qui ont un compte de connexion se choisissent (les actes de discipline désignent des comptes). Le serveur décide de
//! ce qui est visible ; l'écran affiche le résultat.

use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::ecriture::message_echec;
use crate::noyau::session;

/// Champ de recherche (2 caractères au moins) puis liste de boutons ; `on_choisir` reçoit le compte (`user_id`) et le
/// nom de l'agent choisi.
#[component]
pub fn RecherchePersonnel(
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    /// Début du libellé accessible des boutons : « Choisir Claire Durand ».
    #[prop(default = "Choisir".into(), into)]
    action: String,
    on_choisir: Callback<(Uuid, String)>,
) -> impl IntoView {
    let requete = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let resultats = RwSignal::new(None::<Vec<(Uuid, String, Option<String>)>>);
    let en_cours = RwSignal::new(false);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() {
            return;
        }
        let texte = requete.get_untracked();
        if texte.trim().chars().count() < 2 {
            erreur.set(Some("Saisissez au moins 2 caractères.".into()));
            return;
        }
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client().annuaire_personnel(&texte, "actif").await {
                Ok(l) => resultats.set(Some(
                    l.into_iter()
                        .filter_map(|a| a.user_id.map(|u| (u, a.nom_affiche, a.fonction_libelle)))
                        .collect(),
                )),
                Err(e) => {
                    resultats.set(None);
                    erreur.set(Some(message_echec(e)));
                }
            }
            en_cours.set(false);
        });
    };
    view! {
        <form role="search" on:submit=chercher novalidate>
            <ChampTexte
                id=id
                libelle=libelle
                valeur=requete
                genre="search"
                erreur=Signal::derive(move || erreur.get())
                autocomplete="off"
            />
            <Bouton soumettre=true en_cours=en_cours>"Rechercher"</Bouton>
        </form>
        {move || {
            resultats
                .get()
                .map(|liste| {
                    if liste.is_empty() {
                        view! { <p class="texte-attenue" role="status">"Aucun agent avec un compte ne correspond."</p> }.into_any()
                    } else {
                        let action = action.clone();
                        view! {
                            <ul class="jvs-liste" aria-label="Agents trouvés">
                                {liste
                                    .into_iter()
                                    .map(|(user, nom, fonction)| {
                                        let libelle = match fonction {
                                            Some(f) if !f.is_empty() => format!("{nom} · {f}"),
                                            _ => nom.clone(),
                                        };
                                        let accessible = format!("{action} {libelle}");
                                        view! {
                                            <li>
                                                <Bouton
                                                    variante=Variante::Secondaire
                                                    libelle_accessible=accessible
                                                    on_click=Callback::new(move |_| on_choisir.run((user, nom.clone())))
                                                >
                                                    {libelle}
                                                </Bouton>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        }
                        .into_any()
                    }
                })
        }}
    }
}
