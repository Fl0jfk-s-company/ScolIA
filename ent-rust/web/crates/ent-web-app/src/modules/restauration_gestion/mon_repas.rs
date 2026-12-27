//! « Mon repas au self » (lot R7) : un personnel réserve ou annule son repas, avant l'heure limite jugée par le
//! serveur.

use chrono::{Duration, NaiveDate};
use ent_web_ui::{Badge, Bouton, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::restauration::menus::{lundi_de, ChoixSemaine};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

#[component]
pub fn PageMonRepas() -> impl IntoView {
    let lundi = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| lundi.set(Some(lundi_de(aujourdhui()))));
    let repas = LocalResource::new(move || {
        let l = lundi.get();
        async move {
            match l {
                Some(l) => session::client()
                    .repas_mon_repas(l, l + Duration::days(6))
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| repas.refetch()));
    view! {
        <Title text="Mon repas au self"/>
        <EnTetePage surtitre="Restauration".to_string() titre="Mon repas au self".to_string()
            sous_titre="Réservez ou annulez vos repas avant l'heure limite.".to_string()/>
        <ChoixSemaine lundi=lundi/>
        <RetourEcriture ecriture=ecriture/>
        {move || match repas.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| repas.refetch())/> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! {
                <EtatVide titre="Aucun repas proposé" message="L'établissement n'ouvre pas la réservation au personnel, ou aucun service cette semaine."/>
            }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="ui-liste">
                    {l.into_iter().map(|r| {
                        let (jour, activite, reservation) = (r.jour, r.activite_id, r.reservation_id);
                        view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{format!("{} · {}", date_longue(jour), r.service)}</span>
                                    {r.servi.then(|| view! { <Badge libelle="Pris".to_string() ton=TonEtat::Ok/> })}
                                    {(reservation.is_some() && !r.servi).then(|| view! { <Badge libelle="Réservé".to_string() ton=TonEtat::Ok/> })}
                                    {r.peut_reserver.then(|| view! {
                                        <Bouton on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().repas_mon_repas_reserver(activite, jour).await?;
                                            Ok("Repas réservé.".to_string())
                                        }))>"Réserver"</Bouton>
                                    })}
                                    {reservation.filter(|_| r.peut_annuler).map(|id| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().repas_mon_repas_annuler(id).await?;
                                            Ok("Repas annulé.".to_string())
                                        }))>"Annuler"</Bouton>
                                    })}
                                </div>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
