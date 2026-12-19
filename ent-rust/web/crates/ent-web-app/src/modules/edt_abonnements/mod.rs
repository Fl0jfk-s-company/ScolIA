//! Abonnements à l'emploi du temps dans un agenda (socle 10, T9, EDT-116) : créer un lien secret, le copier une seule fois,
//! révoquer. Routes `/edt/abonnements…`. Le serveur décide des droits ; le lien n'est jamais redonné après sa création.
//! Rappel affiché : un agenda se rafraîchit avec retard, il ne remplace pas les notifications de dernière minute.

use ent_web_api::AbonnementApi;
use ent_web_ui::{Alerte, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Adresse complète à donner à l'agenda (le serveur ne renvoie qu'un chemin relatif).
pub fn adresse_complete(origine: &str, chemin: &str) -> String {
    format!("{}{}", origine.trim_end_matches('/'), chemin)
}

#[component]
pub fn PageAbonnementsEdt() -> impl IntoView {
    let ctx = session::use_session();
    view! {
        <Title text="Mon emploi du temps dans mon agenda"/>
        <EnTetePage
            titre="Mon emploi du temps dans mon agenda".to_string()
            sous_titre="Un lien secret à ajouter à Apple Calendrier, Google Agenda ou Outlook.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(moi)) => view! { <Abonnements eleve=moi.eleve_id/> }.into_any(),
        }}
    }
}

#[component]
fn Abonnements(eleve: Option<Uuid>) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().edt_abonnements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    // Le lien n'est montré qu'une fois : il vit seulement dans ce signal, jamais stocké.
    let lien = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let creer = Callback::new(move |_| {
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().edt_creer_abonnement(eleve).await {
                Ok(c) => {
                    let origine = web_sys_origine();
                    lien.set(Some(adresse_complete(&origine, &c.chemin)));
                    liste.refetch();
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || lien.get().map(|l| view! {
            <Alerte niveau=Niveau::Succes titre="Votre lien est créé. Copiez-le maintenant : il ne sera plus affiché.".to_string()>
                <p><input class="edtd-lien" type="text" readonly=true aria-label="Lien d'abonnement" prop:value=l/></p>
            </Alerte>
        })}
        <p class="texte-attenue">
            "Le lien donne accès à votre emploi du temps sans mot de passe : ne le partagez pas. Vous pouvez le révoquer à tout moment. "
            "Un agenda se met à jour avec du retard : pour un changement de dernière minute, fiez-vous aux notifications."
        </p>
        <Bouton on_click=creer>"Créer un lien d'abonnement"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos abonnements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun abonnement" message="Créez un lien pour l'ajouter à votre agenda."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="edtd-liste">
                    {l.into_iter().map(|a| view! { <LigneAbonnement abonnement=a ecriture=ecriture/> }).collect_view()}
                </ul>
            }
            .into_any(),
        }}
    }
}

#[component]
fn LigneAbonnement(abonnement: AbonnementApi, ecriture: Ecriture) -> impl IntoView {
    let id = abonnement.id;
    let cible = if abonnement.cible == "eleve" {
        "Emploi du temps d'un élève"
    } else {
        "Mon emploi du temps"
    };
    view! {
        <li class="edtd-carte">
            <p class="edtd-carte__titre">{cible}</p>
            <p class="texte-attenue">{format!("Créé le {} · expire le {}", abonnement.cree_le.format("%d/%m/%Y"), abonnement.expire_le.format("%d/%m/%Y"))}</p>
            {abonnement.dernier_acces_le.map(|d| view! { <p class="texte-attenue">{format!("Dernière lecture : {}", d.format("%d/%m/%Y"))}</p> })}
            <Bouton
                variante=Variante::Danger
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().edt_revoquer_abonnement(id).await?;
                        Ok("Lien révoqué : l'agenda ne recevra plus rien.".to_string())
                    });
                })
            >
                "Révoquer"
            </Bouton>
        </li>
    }
}

/// Origine de la page (`https://…`), lue dans le navigateur au clic (jamais pendant le rendu serveur).
fn web_sys_origine() -> String {
    window().location().origin().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_sans_double_barre() {
        assert_eq!(
            adresse_complete("https://ent.example/", "/edt/abonnements/flux/x.ics"),
            "https://ent.example/edt/abonnements/flux/x.ics"
        );
        assert_eq!(
            adresse_complete("", "/edt/abonnements/flux/x.ics"),
            "/edt/abonnements/flux/x.ics"
        );
    }
}
