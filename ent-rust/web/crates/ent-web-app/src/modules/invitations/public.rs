//! `/web/evenement/{nom}` : invitation publiée et réponse sans compte. Page publique, hors coquille.

use ent_web_api::types_invitations::*;
use ent_web_api::ClientAccueilPublic;
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use uuid::Uuid;

use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageInvitationPublique() -> impl IntoView {
    let parametres = use_params_map();
    let requete = use_query_map();
    // Lu dans le navigateur seulement : le serveur rend le squelette.
    let contexte = RwSignal::new(None::<(ClientAccueilPublic, String)>);
    Effect::new(move |_| {
        let etab = requete
            .with(|q| q.get("etab"))
            .and_then(|e| e.trim().parse::<Uuid>().ok());
        let slug = parametres.with(|p| p.get("slug")).unwrap_or_default();
        contexte.set(Some((
            ClientAccueilPublic {
                base: String::new(),
                etab,
            },
            slug,
        )));
    });
    view! {
        <Title text="Invitation"/>
        <main class="page-publique pile">
            {move || match contexte.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de l'invitation…"/> }.into_any(),
                Some((client, slug)) => view! { <Invitation client=client slug=slug/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Invitation(client: ClientAccueilPublic, slug: String) -> impl IntoView {
    let source = StoredValue::new((client, slug));
    let invitation = LocalResource::new(move || {
        let (client, slug) = source.get_value();
        async move { client.invitation(&slug).await }
    });
    view! {
        {move || match invitation.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'invitation…"/> }.into_any(),
            Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
            Some(Ok(i)) => {
                let (client, slug) = source.get_value();
                view! {
                    <h1>{i.titre.clone()}</h1>
                    <p>{format!("{} {}", date_heure_paris(i.debut), i.lieu)}</p>
                    {i.introduction.lines().map(|l| view! { <p>{l.to_string()}</p> }).collect_view()}
                    {i.cloture_le.filter(|_| i.ouvert).map(|c| view! {
                        <p>{format!("Réponse attendue avant le {}.", date_heure_paris(c))}</p>
                    })}
                    {if !i.ouvert {
                        view! { <Alerte niveau=Niveau::Info titre="Les réponses sont closes."/> }.into_any()
                    } else {
                        view! { <Reponse client=client slug=slug invitation=i/> }.into_any()
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Reponse(client: ClientAccueilPublic, slug: String, invitation: InvPubliqueDto) -> impl IntoView {
    let t = || RwSignal::new(String::new());
    let (prenom, nom, naissance, email, site_web) = (t(), t(), t(), t(), t());
    let presence = RwSignal::new(true);
    let personnes = RwSignal::new("1".to_string());
    let retour = RwSignal::new(None::<(bool, String)>);
    let en_cours = RwSignal::new(false);
    let cible = StoredValue::new((client, slug));
    let envoyer = Callback::new(move |_| {
        let b = InvRepondreBody {
            prenom: prenom.get_untracked(),
            nom: nom.get_untracked(),
            naissance: naissance.get_untracked().parse().ok(),
            email: email.get_untracked(),
            presence: presence.get_untracked(),
            personnes: personnes.get_untracked().parse().unwrap_or(1),
            site_web: site_web.get_untracked(),
        };
        let (client, slug) = cible.get_value();
        en_cours.set(true);
        spawn_local(async move {
            let r = client.repondre_invitation(&slug, &b).await;
            en_cours.set(false);
            retour.set(Some(match r {
                Ok(a) => (true, a.message),
                Err(e) => (false, e.message_utilisateur()),
            }));
        });
    });
    let choix: Vec<(String, String)> = (1..=invitation.personnes_max)
        .map(|n| (n.to_string(), format!("{n} personne(s)")))
        .collect();
    let choix = StoredValue::new(choix);
    view! {
        <h2>"Votre réponse"</h2>
        {invitation.complet.then(|| view! {
            <Alerte niveau=Niveau::Info titre="Toutes les places sont prises : seules les réponses négatives sont enregistrées."/>
        })}
        {invitation.liste_obligatoire.then(|| view! {
            <p>"Indiquez le prénom et le nom de la personne invitée (par exemple l'élève). La date de naissance ne sert qu'en cas d'homonymes."</p>
        })}
        <ChampTexte id="inv-prenom" libelle="Prénom de la personne invitée" valeur=prenom/>
        <ChampTexte id="inv-nom" libelle="Nom de la personne invitée" valeur=nom/>
        <ChampTexte id="inv-naissance" libelle="Date de naissance" valeur=naissance genre="date"/>
        <ChampTexte id="inv-email" libelle="Votre adresse e-mail" valeur=email genre="email" autocomplete="email" requis=true/>
        <Case id="inv-presence" libelle="Je viendrai" coche=presence/>
        {move || presence.get().then(|| view! {
            <Selection id="inv-personnes" libelle="Nombre de personnes présentes" valeur=personnes options=choix.get_value()/>
        })}
        <div hidden=true aria-hidden="true">
            <ChampTexte id="inv-site" libelle="Ne pas remplir" valeur=site_web autocomplete="off"/>
        </div>
        {move || retour.get().map(|(ok, texte)| view! {
            <Alerte niveau=if ok { Niveau::Succes } else { Niveau::Erreur } titre=texte/>
        })}
        <Bouton on_click=envoyer en_cours=en_cours>"Envoyer ma réponse"</Bouton>
    }
}
