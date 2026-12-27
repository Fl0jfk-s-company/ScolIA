//! Suivi des mesures en classe (socle 35, IN3) : `/web/inclusion/suivi-mesures`, pour la gestion (direction et
//! référent). Versions que personne n'a lues, application sur 30 jours, signalements des familles à traiter.
//! Aucun nom de professeur ni classement. Le serveur juge les droits.

use ent_web_ui::{Badge, Bouton, EnTetePage, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::suivi_modele::{libelle_origine, options_reponses};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

#[component]
pub fn PageSuiviMesures() -> impl IntoView {
    let non_lues = LocalResource::new(|| async { session::client().inclusion_non_lues().await });
    let synthese =
        LocalResource::new(|| async { session::client().inclusion_synthese_application().await });
    let signalements =
        LocalResource::new(|| async { session::client().inclusion_signalements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| signalements.refetch()));
    view! {
        <Title text="Suivi des mesures"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Suivi des mesures".to_string()
            sous_titre="Ce que les professeurs ont lu et appliqué, et les difficultés signalées par les familles.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <h2 class="vs-section-titre">"Signalements à traiter"</h2>
        {move || match signalements.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| signalements.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun signalement en attente."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|s| {
                let id = s.id;
                let reponse = RwSignal::new("corrigee".to_string());
                view! {
                    <div class="jvs-ligne">
                        <p>
                            <strong>{format!("{} {}", s.prenom, s.nom)}</strong> " : " {s.libelle.clone()}
                        </p>
                        <p class="texte-attenue">
                            {format!("Signalé par {} le {}", libelle_origine(&s.origine), date_heure_paris(s.signale_le))}
                        </p>
                        <Selection id=format!("inc-rep-{id}") libelle="Réponse" valeur=reponse options=options_reponses()/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let r = reponse.get_untracked();
                            ecriture.lancer(async move {
                                session::client().inclusion_traiter_signalement(id, &r).await?;
                                Ok("Réponse enregistrée.".to_string())
                            });
                        })>"Répondre"</Bouton>
                    </div>
                }
            }).collect_view().into_any(),
        }}
        <h2 class="vs-section-titre">"Mesures pas encore lues"</h2>
        {move || match non_lues.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| non_lues.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Toutes les mesures en vigueur ont été lues au moins une fois."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|v| view! {
                        <li class="jvs-ligne">
                            <strong>{format!("{} {}", v.prenom, v.nom)}</strong>
                            {format!(" : en vigueur depuis le {}, {} jour(s) ", date_longue(v.en_vigueur_du), v.jours)}
                            {v.a_relancer.then(|| view! { <Badge libelle="À relancer" ton=TonEtat::Avertissement/> })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <h2 class="vs-section-titre">"Application sur 30 jours"</h2>
        {move || match synthese.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| synthese.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune application notée sur les 30 derniers jours."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <table class="ui-tableau">
                    <caption class="visuellement-cache">"Application des mesures par élève sur 30 jours"</caption>
                    <thead><tr>
                        <th scope="col">"Élève"</th><th scope="col">"Mesure"</th>
                        <th scope="col">"Appliquée"</th><th scope="col">"Impossible"</th>
                    </tr></thead>
                    <tbody>
                        {l.into_iter().map(|s| view! {
                            <tr>
                                <th scope="row">{format!("{} {}", s.prenom, s.nom)}</th>
                                <td>{s.libelle}</td><td>{s.appliquees}</td><td>{s.impossibles}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}
