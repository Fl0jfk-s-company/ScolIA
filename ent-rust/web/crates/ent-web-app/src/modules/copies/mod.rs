//! Copies (socle 44, lot RM5) : demander des copies, les suivre, valider, tenir la file, régler. Aucune règle ici :
//! le serveur décide des droits, des seuils, des finitions et des effacements.

use ent_types::demandes::OptionsCopiesDto;
use ent_web_api::ApiError;
use ent_web_ui::{EnTetePage, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

mod demander;
mod modele;
mod reglages;
mod suivi;

use demander::Demander;
use reglages::{Compteurs, Reglages};
use suivi::ListeCopies;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageCopies() -> impl IntoView {
    let options: LocalResource<Result<OptionsCopiesDto, ApiError>> =
        LocalResource::new(|| async { session::client().copies_options().await });
    let mes = LocalResource::new(|| async { session::client().copies_mes().await });
    let file = LocalResource::new(|| async { session::client().copies_file().await });
    let a_valider = LocalResource::new(|| async { session::client().copies_a_valider().await });
    let ouverte = RwSignal::new(None::<Uuid>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        mes.refetch();
        file.refetch();
        a_valider.refetch();
    }));
    view! {
        <Title text="Copies"/>
        <EnTetePage titre="Copies (reprographie)".to_string() sous_titre="Déposez votre fichier : la reprographie imprime, vous êtes prévenu quand c'est prêt.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match options.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| options.refetch())/> }.into_any(),
            Some(Ok(o)) => {
                let (o1, o2, o3, o4) = (o.clone(), o.clone(), o.clone(), o.clone());
                let (peut_valider, tient_file, parametre) = (o.peut_valider, !o.mes_sites.is_empty(), o.peut_parametrer);
                view! {
                    <Demander options=o1 ecriture=ecriture/>
                    <section aria-labelledby="cop-mes" class="classe-section">
                        <h2 id="cop-mes">"Mes copies"</h2>
                        {move || match mes.get() {
                            None => view! { <Squelette lignes=3 libelle="Chargement de vos copies…"/> }.into_any(),
                            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
                            Some(Ok(l)) => view! { <ListeCopies lignes=l ouverte=ouverte options=o2.clone() ecriture=ecriture/> }.into_any(),
                        }}
                    </section>
                    {peut_valider.then(|| view! {
                        <section aria-labelledby="cop-valider" class="classe-section">
                            <h2 id="cop-valider">"À valider"</h2>
                            {move || match a_valider.get() {
                                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_valider.refetch())/> }.into_any(),
                                Some(Ok(l)) => view! { <ListeCopies lignes=l ouverte=ouverte options=o3.clone() ecriture=ecriture vide="Rien à valider"/> }.into_any(),
                            }}
                        </section>
                    })}
                    {tient_file.then(|| view! {
                        <section aria-labelledby="cop-file" class="classe-section">
                            <h2 id="cop-file">"File d'impression de mon site"</h2>
                            {move || match file.get() {
                                None => view! { <Squelette lignes=3 libelle="Chargement de la file…"/> }.into_any(),
                                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }.into_any(),
                                Some(Ok(l)) => view! { <ListeCopies lignes=l ouverte=ouverte options=o4.clone() ecriture=ecriture vide="Rien à imprimer"/> }.into_any(),
                            }}
                        </section>
                    })}
                    {parametre.then(|| view! { <Reglages options=o.clone() ecriture=ecriture/> })}
                    {(parametre || peut_valider).then(|| view! { <Compteurs sites=o.sites.clone()/> })}
                }.into_any()
            }
        }}
    }
}
