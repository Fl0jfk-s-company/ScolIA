//! Espace famille : `/web/mes-recus`. Les reçus, quittances et pièces d'annulation des seuls comptes dont la personne est
//! payeuse (le serveur filtre ; un autre payeur du même élève ne voit pas les vôtres).

use ent_web_ui::{EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::CarteRecu;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_MES_RECUS: &str = "/web/mes-recus";

#[component]
pub fn PageMesRecus() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().mes_recus().await });
    view! {
        <Title text="Mes reçus"/>
        <EnTetePage titre="Mes reçus et quittances".to_string()
            sous_titre="Les paiements reçus sur vos comptes, avec leur reçu ou leur quittance.".to_string()/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des reçus…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun reçu" message="Aucun paiement n'a encore été enregistré sur vos comptes."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <section class="pile carte">
                    {l.into_iter().map(|r| view! { <CarteRecu r=r/> }).collect_view()}
                </section>
            }.into_any(),
        }}
    }
}
