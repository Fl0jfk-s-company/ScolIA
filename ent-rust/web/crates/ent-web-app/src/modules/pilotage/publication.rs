//! « L'établissement en chiffres » et « Mon activité ». La direction compose à partir des seuls chiffres que le serveur dit publiables,
//! confirme, puis publie ; les familles lisent des chiffres figés. « Mon activité » ne montre que la sienne.

use ent_types::pilotage::PublierBody;
use ent_web_ui::{Bouton, ChampTexte, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::activite_personnels::ActivitePersonnels;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Publier(periode: Uuid) -> impl IntoView {
    let publiables =
        LocalResource::new(move || async move { session::client().pil_publiables(periode).await });
    let choisis = RwSignal::new(Vec::<String>::new());
    let titre = RwSignal::new("L'établissement en chiffres".to_string());
    let presentation = RwSignal::new(String::new());
    let confirme = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| confirme.set(false)));
    let publier = Callback::new(move |_| {
        let b = PublierBody {
            periode_id: periode,
            titre: titre.get_untracked(),
            presentation: presentation.get_untracked(),
            codes: choisis.get_untracked(),
            confirme: confirme.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().pil_publier(&b).await?;
            Ok("Page publiée. Elle est lisible par les familles et les élèves.".to_string())
        });
    });
    view! {
        <section aria-labelledby="pil-publier">
            <h2 id="pil-publier" class="vs-section-titre">"Publier « L'établissement en chiffres »"</h2>
            <p>"Seuls les chiffres non sensibles, calculés pour la période affichée et portant sur au moins dix personnes, sont proposés. Ils sont figés à la publication."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match publiables.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des chiffres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| publiables.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun chiffre publiable pour cette période : calculez d'abord un indicateur."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| {
                            let code = c.indicateur_code.clone();
                            view! { <li><label>
                                <input type="checkbox" name="pil-publier" value=code.clone() on:change=move |ev| {
                                    let coche = event_target_checked(&ev);
                                    choisis.update(|v| {
                                        v.retain(|x| x != &code);
                                        if coche { v.push(code.clone()); }
                                    });
                                }/>
                                {format!(" {} : {}", c.libelle, c.valeur)}
                            </label></li> }
                        }).collect_view()}
                    </ul>
                    <ChampTexte id="pil-pub-titre" libelle="Titre de la page" valeur=titre/>
                    <ZoneTexte id="pil-pub-texte" libelle="Mot de présentation (facultatif)" valeur=presentation/>
                    <label><input type="checkbox" name="pil-publier-confirme" prop:checked=move || confirme.get()
                        on:change=move |ev| confirme.set(event_target_checked(&ev))/>" J'ai relu : ces chiffres seront lus par les familles et les élèves."</label>
                    <Bouton en_cours=ecriture.en_cours on_click=publier>"Publier"</Bouton>
                }.into_any(),
            }}
            <p><a href="/web/etablissement-en-chiffres">"Voir les pages publiées"</a></p>
        </section>
    }
}

/// Les libellés du catalogue commencent par une minuscule : la page lue par les familles la relève.
fn majuscule(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|p| p.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

#[component]
pub fn PageEtablissementEnChiffres() -> impl IntoView {
    let moteur = use_droits_moteur();
    let pages = LocalResource::new(|| async { session::client().pil_publications().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| pages.refetch()));
    view! {
        <h1>"L'établissement en chiffres"</h1>
        <RetourEcriture ecriture=ecriture/>
        {move || match pages.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| pages.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"L'établissement n'a rien publié pour le moment."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|p| {
                let id = p.id;
                view! { <section>
                    <h2 class="vs-section-titre">{p.titre}</h2>
                    <p>{format!("Chiffres du {}, publiés le {}.", p.periode, p.publiee_le)}</p>
                    {(!p.presentation.is_empty()).then(|| view! { <p>{p.presentation.clone()}</p> })}
                    <ul class="voy-liste voy-liste--simple">
                        {p.chiffres.into_iter().map(|c| view! { <li><span>{format!("{} : ", majuscule(&c.libelle))}</span><strong>{c.valeur}</strong></li> }).collect_view()}
                    </ul>
                    {move || moteur.get().a_etablissement("pilotage.publier").then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().pil_retirer_publication(id).await?;
                                Ok("Page retirée.".to_string())
                            });
                        })>"Retirer cette page"</Bouton>
                    })}
                </section> }
            }).collect_view().into_any(),
        }}
    }
}

#[component]
pub fn PageMonActivite() -> impl IntoView {
    let activite = LocalResource::new(|| async { session::client().pil_mon_activite().await });
    view! {
        <h1>"Mon activité"</h1>
        <p>"Visible de vous seul. Ces nombres sont comptés à l'ouverture de la page et ne sont enregistrés nulle part."</p>
        {move || match activite.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activite.refetch())/> }.into_any(),
            Some(Ok(a)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    <li><span>"Appels faits"</span><strong>{format!("{} ce mois-ci, {} cette année", a.appels_mois, a.appels_annee)}</strong></li>
                    <li><span>"Séances renseignées au cahier de textes"</span><strong>{format!("{} ce mois-ci, {} cette année", a.cahier_mois, a.cahier_annee)}</strong></li>
                    <li><span>"Notes saisies"</span><strong>{format!("{} ce mois-ci, {} cette année", a.notes_mois, a.notes_annee)}</strong></li>
                </ul>
            }.into_any(),
        }}
        <ActivitePersonnels/>
    }
}
