//! Avis aux familles (AS5, socle 8 N11) : la direction choisit, avis par avis, si le moteur de
//! notifications prévient (avis d'absence regroupé par demi-journée, décisions, relances…) ou si
//! l'ancien circuit reste seul. Le défaut est celui du serveur ; l'envoi des SMS reste simulé.

use ent_web_api::{ApiError, NatureAvis};
use ent_web_ui::{
    use_notifications, Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Taille,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::{reconnexion, session};

/// Libellé de l'état : jamais porté par la seule couleur.
pub fn libelle_etat(n: &NatureAvis) -> &'static str {
    match (n.desactivee, n.via_brique) {
        (true, _) => "Coupé",
        (false, true) => "Nouveau moteur",
        (false, false) => "Ancien circuit",
    }
}

#[component]
pub fn PageReglagesAvis() -> impl IntoView {
    let notifications = use_notifications();
    let natures = LocalResource::new(|| async { session::client().natures_avis().await });
    let en_cours = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let regler = Callback::new(move |(code, via): (String, bool)| {
        if en_cours.get_untracked() {
            return;
        }
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            let r = session::client().regler_nature_avis(&code, via).await;
            en_cours.set(false);
            match r {
                Ok(_) => {
                    notifications.succes("Réglage enregistré.");
                    natures.refetch();
                }
                Err(ApiError::NonConnecte) => reconnexion::signaler_session_perdue(),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        });
    });
    view! {
        <Title text="Avis aux familles"/>
        <EnTetePage
            titre="Avis aux familles".to_string()
            sous_titre="Pour chaque avis : nouveau moteur (préférences, heures calmes, regroupement) ou ancien circuit. Les envois de SMS restent simulés.".to_string()
        />
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match natures.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des avis…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| natures.refetch())/>
            }
                .into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun avis à régler."/> }.into_any(),
            Some(Ok(l)) => view! {
                <table>
                    <caption>"Réglage des avis de l'établissement"</caption>
                    <thead>
                        <tr><th scope="col">"Avis"</th><th scope="col">"État"</th><th scope="col">"Action"</th></tr>
                    </thead>
                    <tbody>
                        {l.into_iter().map(|n| {
                            let etat = libelle_etat(&n);
                            let via = n.via_brique;
                            let code = n.code.clone();
                            let action = if via { "Revenir à l'ancien circuit" } else { "Passer au nouveau moteur" };
                            view! {
                                <tr>
                                    <th scope="row">{n.libelle.clone()}</th>
                                    <td><Badge libelle=etat ton=if via { TonEtat::Ok } else { TonEtat::Info }/></td>
                                    <td>
                                        {n.bascule_possible.then(|| view! { <Bouton
                                            variante=Variante::Secondaire
                                            taille=Taille::Compacte
                                            en_cours=en_cours
                                            libelle_accessible=format!("{action} : {}", n.libelle)
                                            on_click=Callback::new(move |_| regler.run((code.clone(), !via)))
                                        >
                                            {action}
                                        </Bouton> })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            }
                .into_any(),
        }}
    }
}
