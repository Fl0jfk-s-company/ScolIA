//! Recours contre une décision (INS-66) : réception, échéance, réponse motivée. Le panneau ne
//! s'affiche qu'aux personnes qui décident (le serveur refuse les autres).

use ent_web_api::{JustificationDto, RecoursBody, RecoursDto, ReponseRecoursBody};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::message_echec;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::aujourdhui;

fn texte(j: &JustificationDto) -> String {
    let mut s = format!("\u{feff}{}\n{}\n", j.titre, j.filigrane);
    for section in &j.sections {
        s.push_str(&format!("\n{}\n", section.titre.to_uppercase()));
        if section.lignes.is_empty() {
            s.push_str("  néant\n");
        }
        for l in &section.lignes {
            s.push_str(&format!("  - {l}\n"));
        }
    }
    s
}

#[component]
pub fn PanneauRecours(dossier_id: Uuid) -> impl IntoView {
    let lus =
        LocalResource::new(
            move || async move { session::client().recours_dossier(dossier_id).await },
        );
    let erreur = RwSignal::new(None::<String>);
    let recharger = Callback::new(move |_| lus.refetch());
    let recu = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let auteur = RwSignal::new(String::new());
    let objet = RwSignal::new(String::new());
    let enregistrer = Callback::new(move |_| {
        let Ok(recu_le) = recu.get_untracked().parse::<chrono::NaiveDate>() else {
            return erreur.set(Some("Indiquez la date de réception.".into()));
        };
        let b = RecoursBody {
            recu_le,
            auteur: auteur.get_untracked(),
            objet: objet.get_untracked(),
            reponse_avant: None,
        };
        spawn_local(async move {
            match session::client().enregistrer_recours(dossier_id, &b).await {
                Ok(_) => {
                    erreur.set(None);
                    auteur.set(String::new());
                    objet.set(String::new());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    view! {
        {move || match lus.get() {
            // Refusé ou indisponible : rien à montrer.
            None | Some(Err(_)) => ().into_any(),
            Some(Ok(liste)) => view! {
                <details class="pile">
                    <summary>{format!("Recours ({})", liste.len())}</summary>
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <ul class="pile">
                        {liste.into_iter().map(|r| view! { <Recours r=r recharger=recharger erreur=erreur/> }).collect_view()}
                    </ul>
                    <ChampTexte id="ins-recours-recu" libelle="Reçu le" genre="date" valeur=recu/>
                    <ChampTexte id="ins-recours-auteur" libelle="Formé par" valeur=auteur/>
                    <ChampTexte id="ins-recours-objet" libelle="Objet du recours" valeur=objet/>
                    <p><Bouton variante=Variante::Secondaire on_click=enregistrer>"Enregistrer le recours (réponse sous 30 jours)"</Bouton></p>
                    <p><Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                        spawn_local(async move {
                            match session::client().justification_dossier(dossier_id).await {
                                Ok(j) => {
                                    if let Err(m) = enregistrer_telechargement("justification.txt", "text/plain;charset=utf-8", texte(&j).as_bytes()) {
                                        erreur.set(Some(m));
                                    }
                                }
                                Err(e) => erreur.set(Some(message_echec(e))),
                            }
                        })
                    })>"Produire le dossier de justification"</Bouton></p>
                </details>
            }.into_any(),
        }}
    }
}

#[component]
fn Recours(
    r: RecoursDto,
    recharger: Callback<()>,
    erreur: RwSignal<Option<String>>,
) -> impl IntoView {
    let id = r.id;
    let reponse = RwSignal::new(String::new());
    let repondre = Callback::new(move |_| {
        let b = ReponseRecoursBody {
            reponse: reponse.get_untracked(),
        };
        spawn_local(async move {
            match session::client().repondre_recours(id, &b).await {
                Ok(_) => {
                    erreur.set(None);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let retard = r.reponse.is_none() && r.reponse_avant < aujourdhui();
    view! {
        <li class="pile">
            <p>
                <strong>{format!("{} · reçu le {}", r.auteur, r.recu_le.format("%d/%m/%Y"))}</strong>
                {if r.reponse.is_none() {
                    format!(" · réponse attendue avant le {}{}", r.reponse_avant.format("%d/%m/%Y"), if retard { " (en retard)" } else { "" })
                } else {
                    " · répondu".to_string()
                }}
            </p>
            <p>{r.objet.clone()}</p>
            {match r.reponse.clone() {
                Some(t) => view! { <p>"Réponse : "{t}</p> }.into_any(),
                None => view! {
                    <ChampTexte id=format!("ins-recours-reponse-{id}") libelle="Réponse motivée" valeur=reponse/>
                    <p><Bouton variante=Variante::Secondaire on_click=repondre>"Enregistrer la réponse"</Bouton></p>
                }.into_any(),
            }}
        </li>
    }
}
