//! Case « Ne pas afficher l'anniversaire » de la fiche d'un élève (`eleves.scolarite.gerer`).

use ent_web_ui::{Case, Squelette};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn RetraitAnniversaire(eleve_id: Uuid) -> impl IntoView {
    let etat = LocalResource::new(move || async move {
        session::client()
            .retrait_anniversaire("eleves", eleve_id, None)
            .await
    });
    view! {
        {move || match etat.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            Some(Ok(r)) => view! { <Reglage eleve_id=eleve_id initial=r.retire/> }.into_any(),
        }}
    }
}

#[component]
fn Reglage(eleve_id: Uuid, initial: bool) -> impl IntoView {
    let coche = RwSignal::new(initial);
    let enregistre = StoredValue::new(initial);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    Effect::new(move |_| {
        let voulu = coche.get();
        if voulu == enregistre.get_value() {
            return;
        }
        enregistre.set_value(voulu);
        ecriture.lancer(async move {
            match session::client()
                .retrait_anniversaire("eleves", eleve_id, Some(voulu))
                .await
            {
                Ok(_) => Ok("Choix enregistré.".to_string()),
                Err(e) => {
                    // Échec : la case revient à ce que le serveur a gardé.
                    enregistre.set_value(!voulu);
                    coche.set(!voulu);
                    Err(e)
                }
            }
        });
    });
    view! {
        <Case id="fiche-anniversaire" libelle="Ne pas afficher l'anniversaire" coche=coche desactive=ecriture.en_cours/>
        <RetourEcriture ecriture=ecriture/>
    }
}
