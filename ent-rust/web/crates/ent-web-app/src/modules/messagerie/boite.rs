//! Boîte de réception : liste des conversations, filtres, recherche côté client.

use ent_web_api::FilBoite;
use ent_web_ui::{
    Badge, Bouton, EnTetePage, EtatVide, LienBouton, OptionSegment, Recherche, Segmente, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::actions_protection::BandeauRestriction;
use super::complements::BandeauCharte;
use super::export::ExportMesEchanges;
use super::modele::{
    dossiers, en_local, est_non_lu, filtrer, libelle_date_court, libelle_nombre,
    libelle_non_lus_fil, Filtres, Vue,
};
use super::{suivre_le_flux, NOUVEAU};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Garde-fou de « tout charger » : 100 pages de 50 conversations.
const PAGES_MAX: usize = 100;

#[component]
pub fn PageMessages() -> impl IntoView {
    let droits = use_droits();
    let moi = session::use_session().moi;
    let eleve = move || {
        moi.get()
            .and_then(Result::ok)
            .is_some_and(|m| m.role == "eleve")
    };
    let moteur = use_droits_moteur();
    let vue = RwSignal::new(Vue::Actifs.cle().to_string());
    let recherche = RwSignal::new(String::new());
    let dossier = RwSignal::new(String::new());
    // Les archivés ne sont renvoyés par le serveur que sur demande (personnel).
    let archives = Memo::new(move |_| Vue::depuis(&vue.get()) == Vue::Archives);
    // Le personnel reçoit la boîte par pages : « plus anciennes » en ajoute une, sans en perdre au rafraîchissement.
    let pages = RwSignal::new(1usize);
    let fils = LocalResource::new(move || {
        let avec_archives = archives.get();
        let voulues = pages.get();
        async move {
            let client = session::client();
            let (mut liste, mut suivant) = client.boite_messages_page(avec_archives, None).await?;
            for _ in 1..voulues {
                let Some(curseur) = suivant.take() else { break };
                let (page, apres) = client
                    .boite_messages_page(avec_archives, Some(&curseur))
                    .await?;
                liste.extend(page);
                suivant = apres;
            }
            Ok::<_, ent_web_api::ApiError>((liste, suivant.is_some()))
        }
    });
    suivre_le_flux(Callback::new(move |_| fils.refetch()));

    view! {
        <Title text="Messages"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Messages".to_string()
            sous_titre="Vos conversations avec l'établissement.".to_string()
        >
            <Bouton
                variante=Variante::Secondaire
                libelle_accessible="Actualiser la liste des conversations"
                on_click=Callback::new(move |_| fils.refetch())
            >
                "Actualiser"
            </Bouton>
            <LienBouton href=NOUVEAU>"Nouveau message"</LienBouton>
        </EnTetePage>

        <BandeauRestriction/>

        <Show when=move || droits.get().messagerie_personnel>
            <nav class="msg-suivi-liens" aria-label="Suivi de la messagerie">
                <a href=navigation::MESSAGES_BOITES>"Boîtes de service"</a>
                <a href="/web/messages/outils">"Mes envois et mon absence"</a>
                <Show when=move || moteur.with(|d| d.a("messagerie.message_tel.saisir"))>
                    <a href="/web/messages/telephone">"Message téléphonique"</a>
                </Show>
                <a href="/web/messages/mot-classe">"Mot à une classe"</a>
                <a href="/web/messages/a-signer">"Signatures attendues"</a>
                <a href="/web/messages/groupe">"Écrire à plusieurs familles"</a>
                <Show when=move || droits.get().direction>
                    <a href="/web/messages/signalements">"Signalements"</a>
                    <a href=navigation::MESSAGES_MODERATION>"Protection et modération"</a>
                    <a href="/web/messages/protection">"Protection et conservation"</a>
                </Show>
                <LienVigilance/>
                <a href=navigation::MESSAGES_NON_TRAITES>"Messages sans réponse"</a>
                <Show when=move || moteur.with(|d| d.a("remise.interdire"))>
                    <a href=navigation::MESSAGES_LIENS>"Liens à vérifier"</a>
                </Show>
                <Show when=move || moteur.with(|d| d.a("notifications.gerer"))>
                    <a href=navigation::MESSAGERIE_PLAGE_CALME>"Plage calme"</a>
                </Show>
            </nav>
        </Show>

        <Show when=move || !droits.get().messagerie_personnel>
            <nav class="msg-suivi-liens" aria-label="Carnet">
                <a href="/web/messages/a-signer">"Mots à signer"</a>
            </nav>
        </Show>

        <BandeauCharte/>

        <nav class="msg-suivi-liens" aria-label="Mes messages">
            <Show when=eleve>
                <a href="/web/messages/me-confier">"Parler à quelqu'un en privé"</a>
            </Show>
            <a href="/web/messages/brouillons">"Brouillons"</a>
        </nav>

        <form class="msg-outils" role="search" aria-label="Filtrer les conversations" on:submit=|ev| ev.prevent_default()>
            <Recherche
                id="msg-recherche"
                libelle="Rechercher une conversation"
                placeholder="Objet, élève ou dossier"
                valeur=recherche
            />
            {move || {
                let personnel = droits.get().messagerie_personnel;
                let mut options = vec![
                    OptionSegment::new(Vue::Actifs.cle(), "Toutes"),
                    OptionSegment::new(Vue::NonLus.cle(), "Non lues"),
                ];
                if personnel {
                    options.push(OptionSegment::new(Vue::Archives.cle(), "Archivées"));
                }
                view! { <Segmente nom="msg-vue" legende="Afficher" options=options valeur=vue/> }
            }}
            {move || {
                let liste = fils.get().and_then(Result::ok).map(|(l, _)| l).unwrap_or_default();
                let ds = dossiers(&liste);
                (droits.get().messagerie_personnel && !ds.is_empty())
                    .then(|| {
                        let mut options = vec![(String::new(), "Tous les dossiers".to_string())];
                        options.extend(ds.into_iter().map(|d| (d.clone(), d)));
                        view! { <Selection id="msg-dossier" libelle="Dossier" valeur=dossier options=options/> }
                    })
            }}
        </form>

        {move || match fils.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des conversations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fils.refetch())/>
            }
                .into_any(),
            Some(Ok((liste, encore))) => view! {
                <ListeFils fils=liste vue=vue recherche=recherche dossier=dossier/>
                {encore.then(|| view! {
                    <p class="texte-attenue">"Seules les conversations les plus récentes sont affichées ; la recherche porte sur elles."</p>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pages.update(|p| *p += 1))>
                        "Voir les plus anciennes"
                    </Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| pages.set(PAGES_MAX))>
                        "Tout charger pour chercher"
                    </Bouton>
                })}
            }
                .into_any(),
        }}

        <ExportMesEchanges/>
    }
}

#[component]
fn ListeFils(
    fils: Vec<FilBoite>,
    vue: RwSignal<String>,
    recherche: RwSignal<String>,
    dossier: RwSignal<String>,
) -> impl IntoView {
    let droits = use_droits();
    let aucun_fil = fils.is_empty();
    let fils = StoredValue::new(fils);
    let visibles = Memo::new(move |_| {
        let filtres = Filtres {
            vue: Vue::depuis(&vue.get()),
            recherche: recherche.get(),
            dossier: dossier.get(),
            avec_archives: !droits.get().messagerie_personnel,
        };
        fils.with_value(|l| filtrer(l, &filtres))
    });

    view! {
        <p class="ui-sr" role="status" aria-live="polite" aria-atomic="true">
            {move || libelle_nombre(visibles.with(Vec::len))}
        </p>
        {move || {
            if visibles.with(Vec::is_empty) {
                let (titre, message) = if aucun_fil {
                    ("Aucune conversation", "Vous n'avez pas encore de message. Écrivez le premier.")
                } else if !recherche.with(|r| r.trim().is_empty()) || !dossier.with(String::is_empty) {
                    ("Aucun résultat", "Aucune conversation ne correspond à cette recherche.")
                } else {
                    match Vue::depuis(&vue.get()) {
                        Vue::NonLus => ("Tout est lu", "Aucune conversation ne contient de message non lu."),
                        Vue::Archives => ("Aucune archive", "Aucune conversation archivée."),
                        Vue::Actifs => ("Aucune conversation", "Vous n'avez pas de conversation en cours."),
                    }
                };
                view! {
                    <EtatVide titre=titre message=message>
                        <LienBouton href=NOUVEAU variante=Variante::Secondaire>"Nouveau message"</LienBouton>
                    </EtatVide>
                }
                    .into_any()
            } else {
                view! {
                    <ul class="msg-liste" aria-label="Conversations">
                        <For
                            each=move || visibles.get()
                            key=|f| (f.id, f.nb_non_lus, f.last_message_at.clone(), f.archive, f.priorite.clone(), f.dossier.clone())
                            children=|f| view! { <LigneFil fil=f/> }
                        />
                    </ul>
                }
                    .into_any()
            }
        }}
    }
}

#[component]
fn LigneFil(fil: FilBoite) -> impl IntoView {
    // Priorité et dossier sont des repères internes du personnel : la famille ne les voit pas.
    let personnel = use_droits().get_untracked().messagerie_personnel;
    let non_lu = est_non_lu(&fil);
    let date = en_local(&fil.last_message_at)
        .map(|d| libelle_date_court(d, aujourdhui()))
        .unwrap_or_default();
    let href = format!("{}/{}", navigation::MESSAGES, fil.id);
    let eleve = fil.eleve_label.clone().unwrap_or_default();
    view! {
        <li class="msg-ligne" class:msg-ligne--non-lu=non_lu>
            <a class="msg-ligne__lien" href=href>
                <span class="msg-ligne__principal">
                    <span class="msg-ligne__sujet">{fil.sujet.clone()}</span>
                    <span class="msg-ligne__detail">
                        {eleve}
                        {fil.dossier.clone().filter(|_| personnel).map(|d| format!(" · dossier {d}"))}
                    </span>
                </span>
                <span class="msg-ligne__meta">
                    <time class="msg-ligne__date" datetime=fil.last_message_at.clone()>{date}</time>
                    <span class="msg-ligne__badges">
                        {(personnel && fil.est_prioritaire()).then(|| view! { <Badge libelle="Prioritaire" ton=TonEtat::Avertissement/> })}
                        {fil.archive.then(|| view! { <Badge libelle="Archivée"/> })}
                        {non_lu.then(|| view! { <Badge libelle=libelle_non_lus_fil(fil.nb_non_lus) ton=TonEtat::Info/> })}
                    </span>
                </span>
            </a>
        </li>
    }
}

/// Un référent de vigilance qui n'est pas la direction : le lien n'apparaît que si le serveur lui ouvre les signaux.
#[component]
fn LienVigilance() -> impl IntoView {
    let droits = use_droits();
    let referent = LocalResource::new(move || {
        let d = droits.get();
        async move {
            d.messagerie_personnel
                && !d.direction
                && session::client().vigilance_ouverte().await == Ok(true)
        }
    });
    view! {
        <Show when=move || referent.get() == Some(true)>
            <a href="/web/messages/protection">"Vigilance"</a>
        </Show>
    }
}
