//! Mon agenda dans mon calendrier (socle 19, lot AG10) : créer un lien secret (montré une seule fois) et le révoquer.
//! Même mécanisme que l'abonnement de l'emploi du temps ; le flux porte les événements et les rendez-vous, sans motif.

use ent_types::agenda::AbonnementAgenda;
use ent_web_ui::{Alerte, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::edt_abonnements::adresse_complete;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageAbonnementAgenda() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().agenda_abonnements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    // Le lien n'est montré qu'une fois : il vit seulement dans ce signal.
    let lien = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let creer = Callback::new(move |_| {
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().agenda_creer_abonnement().await {
                Ok(c) => {
                    // Lue dans le navigateur au clic, jamais pendant le rendu serveur.
                    let origine = window().location().origin().unwrap_or_default();
                    lien.set(Some(adresse_complete(&origine, &c.chemin)));
                    liste.refetch();
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <Title text="Mon agenda dans mon calendrier"/>
        <EnTetePage
            surtitre="Agenda".to_string()
            titre="Mon agenda dans mon calendrier".to_string()
            sous_titre="Un lien secret à ajouter à Apple Calendrier, Google Agenda ou Outlook : événements et rendez-vous.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || lien.get().map(|l| view! {
            <Alerte niveau=Niveau::Succes titre="Votre lien est créé. Copiez-le maintenant : il ne sera plus affiché.".to_string()>
                <p><input class="edtd-lien" type="text" readonly=true aria-label="Lien d'abonnement" prop:value=l/></p>
            </Alerte>
        })}
        <p class="texte-attenue">
            "Le lien donne accès à votre agenda sans mot de passe : ne le partagez pas. Vous pouvez le révoquer à tout moment. "
            "Un calendrier se met à jour avec du retard : pour un changement de dernière minute, fiez-vous aux notifications. "
            "Les cours ont leur propre lien (emploi du temps)."
        </p>
        <Bouton on_click=creer>"Créer un lien d'abonnement"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos abonnements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun abonnement" message="Créez un lien pour l'ajouter à votre calendrier."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="edtd-liste">
                    {l.into_iter().map(|a| view! { <LigneAbonnement abonnement=a ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneAbonnement(abonnement: AbonnementAgenda, ecriture: Ecriture) -> impl IntoView {
    let id = abonnement.id;
    view! {
        <li class="edtd-carte">
            <p class="edtd-carte__titre">"Mon agenda"</p>
            <p class="texte-attenue">{format!("Créé le {} · expire le {}", abonnement.cree_le.format("%d/%m/%Y"), abonnement.expire_le.format("%d/%m/%Y"))}</p>
            {abonnement.dernier_acces_le.map(|d| view! { <p class="texte-attenue">{format!("Dernière lecture : {}", d.format("%d/%m/%Y"))}</p> })}
            <Bouton
                variante=Variante::Danger
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().agenda_revoquer_abonnement(id).await?;
                        Ok("Lien révoqué : le calendrier ne recevra plus rien.".to_string())
                    });
                })
            >
                "Révoquer"
            </Bouton>
        </li>
    }
}
