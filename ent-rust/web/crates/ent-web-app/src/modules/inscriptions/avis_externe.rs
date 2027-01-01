//! `/web/avis-externe` (public) : le tiers répond par son lien personnel, sans compte. Il ne voit que le strict
//! nécessaire (INS-54, R-I23).

use ent_web_api::{ClientAccueilPublic, JetonAvisExterneBody, ReponseAvisExterneBody};
use ent_web_ui::{Alerte, Bouton, Niveau, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;
use uuid::Uuid;

#[component]
pub fn PageAvisExterne() -> impl IntoView {
    let requete = use_query_map();
    let acces = RwSignal::new(None::<Option<(ClientAccueilPublic, Uuid, String)>>);
    Effect::new(move |_| {
        let lire = |c: &str| requete.with(|q| q.get(c));
        let etab = lire("etab").and_then(|e| e.trim().parse::<Uuid>().ok());
        let id = lire("d").and_then(|e| e.trim().parse::<Uuid>().ok());
        let client = ClientAccueilPublic {
            base: String::new(),
            etab,
        };
        acces.set(Some(id.zip(lire("t")).map(|(id, t)| (client, id, t))));
    });
    view! {
        <Title text="Votre avis"/>
        <main id="contenu" class="page page--etroite">
            <h1>"Votre avis sur une candidature"</h1>
            {move || match acces.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(None) => view! { <Alerte niveau=Niveau::Erreur titre="Ce lien est incomplet."/> }.into_any(),
                Some(Some((c, id, jeton))) => view! { <Reponse client=c id=id jeton=jeton/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Reponse(client: ClientAccueilPublic, id: Uuid, jeton: String) -> impl IntoView {
    let client = StoredValue::new(client);
    let jeton = StoredValue::new(jeton);
    let demande = LocalResource::new(move || {
        let c = client.get_value();
        let b = JetonAvisExterneBody {
            id,
            jeton: jeton.get_value(),
        };
        async move { c.consulter_avis_externe(&b).await }
    });
    let sens = RwSignal::new("favorable".to_string());
    let texte = RwSignal::new(String::new());
    let envoyee = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let b = ReponseAvisExterneBody {
            id,
            jeton: jeton.get_value(),
            sens: sens.get_untracked(),
            texte: texte.get_untracked(),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = client.get_value().repondre_avis_externe(&b).await;
            en_cours.set(false);
            match r {
                Ok(()) => envoyee.set(true),
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        });
    });
    view! {
        {move || if envoyee.get() {
            view! { <Alerte niveau=Niveau::Succes titre="Merci, votre avis est transmis à l'établissement."/> }.into_any()
        } else {
            match demande.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                Some(Ok(d)) => view! {
                    <p>{format!("{} vous demande un avis sur la candidature de {} {}.", d.etablissement, d.eleve_prenom, d.eleve_nom)}</p>
                    {d.niveau_vise.map(|n| view! { <p>{format!("Niveau demandé : {n}")}</p> })}
                    <p><strong>{d.question}</strong></p>
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                        <Selection id="ax-sens" libelle="Votre avis" valeur=sens options=vec![
                            ("favorable".to_string(), "Favorable".to_string()),
                            ("reserve".to_string(), "Réservé".to_string()),
                            ("defavorable".to_string(), "Défavorable".to_string()),
                            ("sans_avis".to_string(), "Sans avis".to_string()),
                        ]/>
                        <ZoneTexte id="ax-texte" libelle="Commentaire (facultatif)" valeur=texte/>
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Envoyer mon avis"</Bouton>
                    </form>
                }.into_any(),
            }
        }}
    }
}
