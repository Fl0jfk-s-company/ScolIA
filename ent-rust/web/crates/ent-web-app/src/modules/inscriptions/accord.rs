//! Accord du second responsable, sans compte : la page du lien envoyé par e-mail.
//!
//! La personne voit seulement l'établissement et le prénom de l'enfant. Elle demande un code, envoyé
//! à l'adresse déjà connue du dossier, puis donne ou refuse son accord. La réponse est la même dans
//! les deux cas : rien ne dit ce qu'a répondu l'autre responsable.

use ent_web_api::types_inscriptions_pieces::{AccordPublicDto, ReponseAccordBody};
use ent_web_api::ClientPreinscription;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

use super::modele::{code_saisi, lien_accord, phrase_etat_accord};

#[component]
pub fn PageAccord() -> impl IntoView {
    let requete = use_query_map();
    let lien = Memo::new(move |_| requete.with(|q| lien_accord(q.get("d"), q.get("t"))));
    view! {
        <Title text="Accord du responsable"/>
        <main id="contenu" class="page page--etroite">
            <EnTetePage titre="Votre accord pour l'inscription"/>
            {move || match lien.get() {
                None => view! { <EtatVide titre="Lien incomplet" message="Ouvrez le lien reçu par e-mail en entier."/> }.into_any(),
                Some((demande, jeton)) => view! { <Demande demande=demande jeton=jeton/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Demande(demande: Uuid, jeton: String) -> impl IntoView {
    let jeton = StoredValue::new(jeton);
    // Lu dans le navigateur seulement : le jeton ne part pas au rendu serveur.
    let accord = LocalResource::new(move || async move {
        ClientPreinscription::new("")
            .accord_consulter(demande, &jeton.get_value())
            .await
    });
    view! {
        {move || match accord.get() {
            None => view! { <Squelette lignes=3 libelle="Lecture de la demande…"/> }.into_any(),
            Some(r) => match r {
                Err(e) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                Ok(a) => view! { <Reponse demande=demande jeton=jeton accord=a/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Reponse(demande: Uuid, jeton: StoredValue<String>, accord: AccordPublicDto) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let envoye = RwSignal::new(None::<String>);
    let fini = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    // Un refus se confirme : la personne ne le donne pas d'un clic par erreur.
    let refus_a_confirmer = RwSignal::new(false);

    let demander_code = Callback::new(move |_| {
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            let r = ClientPreinscription::new("")
                .accord_code(demande, &jeton.get_value())
                .await;
            en_cours.set(false);
            match r {
                Ok(m) => envoye.set(Some(m.message)),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });
    let repondre = Callback::new(move |reponse: &'static str| {
        let Some(c) = code_saisi(&code.get_untracked()) else {
            return erreur.set(Some(
                "Saisissez le code à six chiffres reçu par e-mail.".into(),
            ));
        };
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            let b = ReponseAccordBody {
                jeton: jeton.get_value(),
                code: c,
                reponse: reponse.into(),
            };
            let r = ClientPreinscription::new("")
                .accord_repondre(demande, &b)
                .await;
            en_cours.set(false);
            match r {
                Ok(m) => fini.set(Some(m.message)),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });

    if let Some(phrase) = phrase_etat_accord(&accord.etat) {
        return view! { <p>{phrase}</p> }.into_any();
    }
    let presentation = format!(
        "{} vous demande votre accord pour l'{} de {}.",
        accord.etablissement, accord.objet, accord.enfant_prenom
    );
    view! {
        <p>{presentation}</p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || match (fini.get(), envoye.get()) {
            (Some(m), _) => view! { <Alerte niveau=Niveau::Succes titre=m/> }.into_any(),
            (None, None) => view! {
                <p>"Pour répondre, demandez un code : il part à l'adresse e-mail que l'établissement connaît."</p>
                <Bouton variante=Variante::Primaire en_cours=en_cours on_click=demander_code>"Recevoir le code"</Bouton>
            }.into_any(),
            (None, Some(m)) => view! {
                <p role="status">{m}</p>
                <ChampTexte id="accord-code" libelle="Code reçu par e-mail (6 chiffres)" valeur=code autocomplete="one-time-code"/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Primaire en_cours=en_cours on_click=Callback::new(move |_| repondre.run("donne"))>"Je donne mon accord"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(move |_| {
                        if refus_a_confirmer.get_untracked() {
                            repondre.run("refuse");
                        } else {
                            refus_a_confirmer.set(true);
                        }
                    })>
                        {move || if refus_a_confirmer.get() { "Confirmer mon refus" } else { "Je ne donne pas mon accord" }}
                    </Bouton>
                    <Bouton variante=Variante::Discret en_cours=en_cours on_click=demander_code>"Renvoyer un code"</Bouton>
                </div>
            }.into_any(),
        }}
    }.into_any()
}
