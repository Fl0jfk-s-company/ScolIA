//! Créances en perte (socle 25, P6, PAY-199) : `/web/comptabilite/pertes`.

use ent_web_api::types_finances::CreancePerteBody;
use ent_web_ui::{AccesRefuse, Bouton, ChampTexte, EnTetePage, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_PERTES: &str = "/web/comptabilite/pertes";

#[component]
pub fn PagePertes() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Créances en perte"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Créances en perte".to_string()
            sous_titre="Une décision de la direction : la facture n'est plus relancée ni prélevée. La dette, elle, reste.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().creances_perte().await });
    let numero = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <form class="pile" novalidate=true on:submit=move |ev| {
            ev.prevent_default();
            let b = CreancePerteBody { numero: numero.get_untracked(), motif: motif.get_untracked() };
            ecriture.lancer(async move {
                session::client().passer_en_perte(&b).await?;
                Ok("Créance passée en perte.".to_string())
            });
        }>
            <ChampTexte id="perte-numero" libelle="Numéro de la facture" valeur=numero requis=true/>
            <ChampTexte id="perte-motif" libelle="Motif" valeur=motif requis=true/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Passer en perte"</Bouton>
        </form>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune créance en perte."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>{l.into_iter().map(|c| view! {
                    <li>{format!("{} : {}, {} ({})", c.numero, euros(c.montant_centimes), c.motif, c.decide_le.format("%d/%m/%Y"))}</li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}
