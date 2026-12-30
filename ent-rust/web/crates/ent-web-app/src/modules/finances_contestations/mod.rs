//! Questions des familles sur leurs pièces (socle 24, F7) : `/web/comptabilite/contestations`.

use ent_web_api::types_finances::{ContestationDto, ReponseContestationBody};
use ent_web_ui::{AccesRefuse, Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_CONTESTATIONS: &str = "/web/comptabilite/contestations";

#[component]
pub fn PageContestations() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Questions des familles"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Questions des familles".to_string()
            sous_titre="Ce que les familles contestent ou ne comprennent pas sur leurs factures.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Liste/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().contestations().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune question" message="Les familles n'ont rien demandé."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="pile">{l.into_iter().map(|c| view! { <Question c=c ecriture=ecriture/> }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Question(c: ContestationDto, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let id = c.id;
    let champ = format!("rep-{}", id.simple());
    let pour = champ.clone();
    view! {
        <li class="carte">
            <p><strong>{format!("{} : {}", c.foyer, c.numero)}</strong>{(!c.ligne.is_empty()).then(|| format!(", ligne « {} »", c.ligne))}</p>
            <p>{c.message}</p>
            {match c.reponse {
                Some(r) => view! { <p>{format!("Répondu : {r}")}</p> }.into_any(),
                None => view! {
                    <form class="pile" novalidate=true on:submit=move |ev| {
                        ev.prevent_default();
                        let b = ReponseContestationBody { reponse: texte.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().repondre_contestation(id, &b).await?;
                            Ok("Réponse envoyée.".to_string())
                        });
                    }>
                        <label class="ui-champ__libelle" for=pour>"Réponse à la famille"</label>
                        <textarea id=champ class="ui-champ__controle" maxlength="1000" prop:value=move || texte.get()
                            on:input=move |e| texte.set(event_target_value(&e))></textarea>
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Répondre"</Bouton>
                    </form>
                }.into_any(),
            }}
        </li>
    }
}
