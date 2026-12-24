//! Liste des conversations et des salons, nouveau message à un collègue, nouveau salon, réglages.

use ent_web_api::{CollegueAnnuaire, ConversationCollegue, ReglageCollegues};
use ent_web_ui::{
    Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::{Script, Title};
use leptos_router::hooks::use_navigate;
use uuid::Uuid;

use super::{relire_toutes_les, ActiverNotifications};
use crate::noyau::droits::Role;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub(crate) const BASE: &str = "/web/collegues";

#[component]
pub fn PageCollegues() -> impl IntoView {
    let conversations =
        LocalResource::new(|| async { session::client().collegues_conversations().await });
    relire_toutes_les(30, Callback::new(move |_| conversations.refetch()));
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    let reglage = LocalResource::new(|| async { session::client().collegues_reglage().await });
    let ctx = session::use_session();
    let direction = move || {
        ctx.moi
            .get()
            .and_then(Result::ok)
            .is_some_and(|m| matches!(Role::depuis(&m.role), Some(Role::Admin | Role::Direction)))
    };
    view! {
        <Title text="Messagerie entre collègues"/>
        <Script src="/web/push.js"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Entre collègues".to_string()
            sous_titre="Conversations à deux et salons du personnel. Les familles et les élèves n'y ont aucun accès.".to_string()
        />
        <div class="msg-badges">
            <LienBouton href="/web/messages" variante=Variante::Secondaire>"Messages avec les familles"</LienBouton>
            <ActiverNotifications/>
        </div>
        <section aria-labelledby="col-liste" class="msg-section">
            <h2 id="col-liste" class="msg-reponse__titre">"Conversations et salons"</h2>
            {move || match conversations.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des conversations…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| conversations.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune conversation"/> }.into_any(),
                Some(Ok(l)) => view! { <ul class="msg-liste">{l.into_iter().map(ligne).collect_view()}</ul> }.into_any(),
            }}
        </section>
        {move || annuaire.get().and_then(Result::ok).map(|a| view! { <Nouveaux annuaire=a/> })}
        {move || reglage.get().and_then(Result::ok).filter(|_| direction()).map(|r| view! {
            <Reglages initial=r recharger=Callback::new(move |_| reglage.refetch())/>
        })}
    }
}

fn ligne(c: ConversationCollegue) -> impl IntoView {
    let non_lus = match c.non_lus {
        0 => String::new(),
        1 => " (1 non lu)".to_string(),
        n => format!(" ({n} non lus)"),
    };
    let genre = if c.nature == "salon" { "Salon : " } else { "" };
    view! {
        <li class="msg-ligne" class:msg-ligne--non-lu=c.non_lus != 0>
            <a class="msg-ligne__lien" href=format!("{BASE}/{}", c.id)>
                <span class="msg-ligne__principal">
                    <span class="msg-ligne__sujet">{format!("{genre}{}{non_lus}", c.nom)}</span>
                    <span class="msg-ligne__detail">{c.dernier_extrait.unwrap_or_default()}</span>
                </span>
            </a>
        </li>
    }
}

#[component]
fn Nouveaux(annuaire: Vec<CollegueAnnuaire>) -> impl IntoView {
    let aller = use_navigate();
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let choix = RwSignal::new(String::new());
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir un collègue".to_string()))
            .chain(
                annuaire
                    .iter()
                    .map(|c| (c.user_id.to_string(), c.nom.clone())),
            )
            .collect();
    let nom = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let filtre = RwSignal::new(String::new());
    let coches: Vec<(Uuid, String, RwSignal<bool>)> = annuaire
        .into_iter()
        .map(|c| (c.user_id, c.nom, RwSignal::new(false)))
        .collect();
    let pour_salon: Vec<(Uuid, RwSignal<bool>)> = coches.iter().map(|(u, _, s)| (*u, *s)).collect();
    let aller_direct = aller.clone();
    let ecrire = move || {
        let Ok(u) = choix.get_untracked().parse::<Uuid>() else {
            ecriture.erreur.set(Some("Choisissez un collègue.".into()));
            return;
        };
        let aller = aller_direct.clone();
        ecriture.lancer(async move {
            let c = session::client().collegues_ouvrir(u).await?;
            aller(&format!("{BASE}/{}", c.id), Default::default());
            Ok("Conversation ouverte.".to_string())
        });
    };
    let creer = move || {
        let n = nom.get_untracked().trim().to_string();
        if n.is_empty() {
            ecriture.erreur.set(Some("Donnez un nom au salon.".into()));
            return;
        }
        let visibilite = if ouvert.get_untracked() {
            "tous"
        } else {
            "prive"
        };
        let membres: Vec<Uuid> = pour_salon
            .iter()
            .filter(|(_, s)| s.get_untracked())
            .map(|(u, _)| *u)
            .collect();
        let aller = aller.clone();
        ecriture.lancer(async move {
            let c = session::client()
                .collegues_creer_salon(&n, visibilite, &membres)
                .await?;
            aller(&format!("{BASE}/{}", c.id), Default::default());
            Ok("Salon créé.".to_string())
        });
    };
    view! {
        {move || ecriture.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
        <form class="msg-nouveau carte" on:submit=move |ev| { ev.prevent_default(); ecrire(); }>
            <h2 class="msg-reponse__titre">"Écrire à un collègue"</h2>
            <Selection id="col-destinataire" libelle="Collègue" valeur=choix options=options desactive=occupe/>
            <div class="msg-nouveau__actions"><Bouton soumettre=true en_cours=occupe>"Ouvrir la conversation"</Bouton></div>
        </form>
        <form class="msg-nouveau carte" on:submit=move |ev| { ev.prevent_default(); creer(); }>
            <h2 class="msg-reponse__titre">"Créer un salon"</h2>
            <ChampTexte id="col-salon-nom" libelle="Nom du salon" valeur=nom desactive=occupe/>
            <Case id="col-salon-ouvert" libelle="Ouvert à tout le personnel (sinon : seulement les personnes cochées)" coche=ouvert desactive=occupe/>
            <details>
                <summary>"Choisir les membres"</summary>
                <ChampTexte id="col-membres-filtre" libelle="Chercher un nom" valeur=filtre/>
                {coches.into_iter().map(|(u, n, s)| {
                    let cherche = n.to_lowercase();
                    let absent = move || !cherche.contains(&filtre.get().trim().to_lowercase());
                    view! {
                        <div hidden=absent>
                            <Case id=format!("col-membre-{u}") libelle=n coche=s desactive=occupe/>
                        </div>
                    }
                }).collect_view()}
            </details>
            <div class="msg-nouveau__actions"><Bouton soumettre=true en_cours=occupe>"Créer le salon"</Bouton></div>
        </form>
    }
}

/// Réglages de l'établissement ; le serveur n'accepte l'enregistrement que de la direction.
#[component]
fn Reglages(initial: ReglageCollegues, recharger: Callback<()>) -> impl IntoView {
    let libres = RwSignal::new(initial.salons_libres);
    let secours = RwSignal::new(initial.email_secours);
    let delai = RwSignal::new(initial.email_delai_minutes.to_string());
    let mois = RwSignal::new(initial.conservation_mois.to_string());
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let enregistrer = move || {
        let Ok(minutes) = delai.get_untracked().trim().parse::<i32>() else {
            ecriture
                .erreur
                .set(Some("Le délai est un nombre de minutes.".into()));
            return;
        };
        let Ok(conservation_mois) = mois.get_untracked().trim().parse::<i32>() else {
            ecriture.erreur.set(Some(
                "La durée de conservation est un nombre de mois.".into(),
            ));
            return;
        };
        let r = ReglageCollegues {
            conservation_mois,
            salons_libres: libres.get_untracked(),
            email_secours: secours.get_untracked(),
            email_delai_minutes: minutes,
        };
        ecriture.lancer(async move {
            session::client()
                .collegues_definir_reglage(&r)
                .await
                .map(|_| "Réglages enregistrés.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Réglages de l'établissement (direction)"</summary>
            <form on:submit=move |ev| { ev.prevent_default(); enregistrer(); }>
                <Case id="col-salons-libres" libelle="Tout le personnel peut créer un salon" coche=libres desactive=occupe/>
                <Case id="col-email-secours" libelle="Envoyer un e-mail quand un message reste non lu (toute la messagerie)" coche=secours desactive=occupe/>
                <ChampTexte id="col-email-delai" libelle="Après combien de minutes" valeur=delai inputmode="numeric" desactive=occupe/>
                <ChampTexte id="col-conservation" libelle="Effacer les messages entre collègues après (mois)" valeur=mois inputmode="numeric" desactive=occupe/>
                {move || ecriture.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
                <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
            </form>
        </details>
    }
}
