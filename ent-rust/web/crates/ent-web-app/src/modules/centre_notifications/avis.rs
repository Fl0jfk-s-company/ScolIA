//! « Ce que j'ai reçu » (socle 8, lots N8 et N14), miroir des écrans mobiles : l'avis et son état pour moi, le geste
//! « J'ai pris connaissance » et « Pourquoi ai-je reçu cela ? ». Sans avis, la section n'apparaît pas.

use ent_web_api::AvisRecu;
use ent_web_ui::{Badge, Bouton, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{avis_a_accuser_dabord, etat_avis, phrase_pourquoi};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn MesAvis() -> impl IntoView {
    let avis = LocalResource::new(|| async { session::client().mes_avis().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| avis.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match avis.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="cn-jour" aria-labelledby="cn-avis">
                    <h2 id="cn-avis">"Avis de l'établissement"</h2>
                    <ul class="qualite-liste">
                        {avis_a_accuser_dabord(l).into_iter().map(|a| view! { <CarteAvis avis=a ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            // Les notifications restent lisibles si les avis ne répondent pas.
            _ => ().into_any(),
        }}
    }
}

#[component]
fn CarteAvis(avis: AvisRecu, ecriture: Ecriture) -> impl IntoView {
    let id: Uuid = avis.avis_id;
    let demande = RwSignal::new(false);
    let raison = LocalResource::new(move || {
        let voulu = demande.get();
        async move {
            if voulu {
                Some(session::client().pourquoi_avis(id).await)
            } else {
                None
            }
        }
    });
    let a_accuser = avis.accuse_attendu && !avis.annule;
    let accessible = format!("J'ai pris connaissance : {}", avis.libelle);
    let pourquoi_accessible = format!("Pourquoi ai-je reçu : {}", avis.libelle);
    view! {
        <li class="qualite-carte">
            <p class="qualite-carte__entete">
                <strong>{avis.libelle.clone()}</strong>
                {a_accuser.then(|| view! { <Badge libelle="À confirmer".to_string() ton=TonEtat::Info/> })}
            </p>
            <p class="msg-suivi-eleve">
                {etat_avis(&avis)}
                {avis.remis_le.map(|d| format!(" · {}", date_heure_paris(d)))}
            </p>
            {a_accuser.then(|| view! {
                <Bouton en_cours=ecriture.en_cours libelle_accessible=accessible
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().accuser_avis(id).await?;
                        Ok("Prise de connaissance enregistrée.".to_string())
                    }))>"J'ai pris connaissance"</Bouton>
            })}
            <Bouton variante=Variante::Discret libelle_accessible=pourquoi_accessible
                on_click=Callback::new(move |_| demande.set(true))>"Pourquoi ai-je reçu cela ?"</Bouton>
            {move || match raison.get().flatten() {
                Some(Ok(p)) => view! { <p role="status">{phrase_pourquoi(&p)}</p> }.into_any(),
                Some(Err(_)) => view! { <p role="alert">"La raison n'a pas pu être chargée."</p> }.into_any(),
                None => ().into_any(),
            }}
        </li>
    }
}
