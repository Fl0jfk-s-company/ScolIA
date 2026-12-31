//! « Mon matériel » (RSM-136, R-M6) : ce qui m'est prêté, ou prêté à mes enfants, et pour quand le rendre.

use ent_web_ui::{EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::ligne_mon_pret;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageMonMateriel() -> impl IntoView {
    let prets = LocalResource::new(|| async { session::client().materiel_mon_materiel().await });
    view! {
        <Title text="Mon matériel"/>
        <EnTetePage
            surtitre="Matériel".to_string()
            titre="Mon matériel".to_string()
            sous_titre="Ce qui m'est prêté, ou prêté à mes enfants, et la date de retour.".to_string()
        />
        {move || match prets.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du matériel prêté…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| prets.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun matériel prêté" message="Ce qui vous sera prêté apparaîtra ici avec sa date de retour."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|p| view! { <li class="voy-ligne"><span>{ligne_mon_pret(&p)}</span></li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
