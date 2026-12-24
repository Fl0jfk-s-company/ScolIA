//! Contacts d'urgence des parents, pour les encadrants : affichés seulement à la demande (l'accès est
//! journalisé par le serveur), jamais conservés ; le serveur refuse tout autre profil.

use ent_types::voyages::SortieDetailDto;
use ent_web_api::ContactsSortieDto;
use ent_web_ui::Bouton;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;

#[component]
pub fn ContactsUrgence(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let visible = matches!(d.sortie.etat.as_str(), "prete" | "en_cours")
        && (d.acces.porteur || d.acces.encadrant);
    visible.then(move || {
        let contacts = RwSignal::new(None::<ContactsSortieDto>);
        let en_cours = RwSignal::new(false);
        let afficher = Callback::new(move |_| {
            en_cours.set(true);
            ecriture.erreur.set(None);
            spawn_local(async move {
                match session::client().voyage_contacts_urgence(id).await {
                    Ok(c) => {
                        let _ = contacts.try_set(Some(c));
                    }
                    Err(e) => ecriture.erreur.set(Some(message_echec(e))),
                }
                let _ = en_cours.try_set(false);
            });
        });
        view! {
            <section aria-labelledby="voy-urgence">
                <h2 id="voy-urgence" class="vs-section-titre">"Contacts d'urgence"</h2>
                <p class="texte-attenue">"Réservé aux encadrants. Chaque consultation est enregistrée."</p>
                <Bouton en_cours=en_cours on_click=afficher>"Afficher les contacts"</Bouton>
                {move || contacts.get().map(|c| view! {
                    <ul class="voy-liste voy-liste--simple">
                        {c.fiches.into_iter().map(|f| view! {
                            <li class="voy-ligne">
                                <strong>{format!("{} {}", f.nom, f.prenom)}</strong>
                                {f.classe.map(|c| format!(" ({c})"))}
                                {f.consigne_direction.map(|m| view! { <p>{m}</p> })}
                                {f.joignables.is_empty().then(|| view! { <p>"Aucun contact : appelez l'établissement."</p> })}
                                <ul>
                                    {f.joignables.into_iter().map(|j| view! {
                                        <li>
                                            {format!("{} — {}", j.nom, j.relation)}
                                            {[j.telephone, j.telephone_2].into_iter().flatten().map(|t| view! {
                                                " " <a href=format!("tel:{t}")>{t.clone()}</a>
                                            }).collect_view()}
                                        </li>
                                    }).collect_view()}
                                </ul>
                            </li>
                        }).collect_view()}
                    </ul>
                })}
            </section>
        }
    })
}
