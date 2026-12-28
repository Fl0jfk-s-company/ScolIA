//! **Mise en sûreté** (`/web/surete`, socle 14, AC4) : déclencher une alerte (réelle ou exercice), suivre qui est à
//! l'abri, pointer, lever.

use ent_types::accueil::{AlerteDto, AlerteSaisieDto};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, EnTetePage, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::eleve::ChoixEleve;
use super::modele::{libelle, ALERTES};
use crate::noyau::confirmer_passkey::ConfirmerParPasskey;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageSurete() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // L'alerte que je viens de déclencher, tant que je n'ai pas confirmé ni choisi « Plus tard ».
    let lancee = RwSignal::new(None::<Uuid>);
    let ouverte = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().alerte_ouverte().await }
    });
    view! {
        <Title text="Mise en sûreté"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Mise en sûreté".to_string()
            sous_titre="Alerte en cours, personnes à l'abri et élèves à retrouver.".to_string()
        />
        <p class="fin-rangee"><a href="/web/surete/registre">"Registre de sécurité et rappels d'exercice"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match ouverte.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ouverte.refetch())/> }.into_any(),
            Some(Ok(None)) => view! { <Declencher ecriture=ecriture lancee=lancee/> }.into_any(),
            Some(Ok(Some(a))) => view! { <EnCours a=a ecriture=ecriture lancee=lancee/> }.into_any(),
        }}
    }
}

#[component]
fn Declencher(ecriture: Ecriture, lancee: RwSignal<Option<Uuid>>) -> impl IntoView {
    let genre = RwSignal::new("incendie".to_string());
    let exercice = RwSignal::new(true);
    let confirmer = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let b = AlerteSaisieDto {
            kind: genre.get_untracked(),
            exercice: exercice.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().declencher_alerte(&b).await.map(|a| {
                lancee.set(Some(a.id));
                "Alerte déclenchée.".to_string()
            })
        });
    });
    view! {
        <section aria-labelledby="sur-declencher">
            <h2 id="sur-declencher" class="vs-section-titre">"Déclencher"</h2>
            <div class="dis-ligne">
                <Selection id="sur-kind" libelle="Nature" valeur=genre
                    options={ALERTES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <Case id="sur-exercice" libelle="Ceci est un exercice" coche=exercice/>
            </div>
            <div class="dis-actions">
                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| confirmer.set(true))>
                    {move || if exercice.get() { "Déclencher un exercice" } else { "Déclencher une alerte réelle" }}
                </Bouton>
            </div>
            <Confirmation ouvert=confirmer id="sur-confirmer" titre="Déclencher l'alerte ?"
                message="Vérifiez la nature et la case « exercice » avant de confirmer."
                libelle_confirmer="Déclencher" danger=true on_confirmer=envoyer/>
        </section>
    }
}

#[component]
fn EnCours(a: AlerteDto, ecriture: Ecriture, lancee: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = a.id;
    // Le pointage recharge les seuls comptages ; la levée, elle, recharge la page entière.
    let version = RwSignal::new(0u32);
    let pointage = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let presents = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let p = session::client().presents_alerte().await?;
            let noms = if p.a_chercher.is_empty() {
                Vec::new()
            } else {
                let ids: Vec<Uuid> = p.a_chercher.iter().copied().take(200).collect();
                session::client().messagerie_libelles_eleves(&ids).await?
            };
            Ok::<_, ent_web_api::ApiError>((p, noms))
        }
    });
    let lever_ouvert = RwSignal::new(false);
    let lever = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .lever_alerte(id)
                .await
                .map(|_| "Alerte levée.".to_string())
        })
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let pointer = move |statut: &'static str| {
        let Some((e, nom)) = eleve.get_untracked() else {
            pointage
                .erreur
                .set(Some("Choisissez l'élève à pointer.".into()));
            return;
        };
        pointage.lancer(async move {
            session::client().pointer_alerte(e, statut).await?;
            Ok(format!("{nom} pointé."))
        });
    };
    view! {
        <Alerte niveau=Niveau::Erreur titre=format!("{}{}", libelle(&ALERTES, &a.kind), if a.exercice { " (exercice)" } else { "" })>
            {format!("Déclenchée le {}.", a.declenchee_le.with_timezone(&chrono::Local).format("%d/%m à %H:%M"))}
        </Alerte>
        {(lancee.get_untracked() == Some(id)).then(|| view! { <ConfirmerAuteur id=id lancee=lancee/> })}
        {move || match presents.get() {
            None => view! { <Squelette lignes=4 libelle="Comptage des présents…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| presents.refetch())/> }.into_any(),
            Some(Ok((p, noms))) => view! {
                <p>{format!(
                    "{} élève(s) en classe, {} interne(s), {} visiteur(s), {} à l'abri, {} à chercher.",
                    p.eleves_en_classe, p.internes, p.visiteurs, p.en_securite, p.a_chercher.len()
                )}</p>
                // Au-delà de 200, ou hors de la portée du lecteur, les noms manquent : le dire, jamais raccourcir en silence.
                {(noms.len() < p.a_chercher.len()).then(|| view! {
                    <p role="status"><strong>{format!(
                        "{} élève(s) à chercher ne sont pas nommés ci-dessous : demandez la liste complète à la vie scolaire.",
                        p.a_chercher.len() - noms.len()
                    )}</strong></p>
                })}
                <ul aria-label="Élèves à chercher">
                    {noms.into_iter().map(|n| view! { <li>{n.label}</li> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| presents.refetch())>"Actualiser"</Bouton>
        </div>
        <section aria-labelledby="sur-pointer">
            <h2 id="sur-pointer" class="vs-section-titre">"Pointer un élève"</h2>
            <RetourEcriture ecriture=pointage/>
            <ChoixEleve id="sur-eleve" choisi=eleve/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| pointer("en_securite"))>"À l'abri"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| pointer("manquant"))>"Manquant"</Bouton>
            </div>
        </section>
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lever_ouvert.set(true))>"Lever l'alerte"</Bouton>
        </div>
        <Confirmation ouvert=lever_ouvert id="sur-lever" titre="Lever l'alerte ?"
            message="La levée met fin au pointage de cette alerte." libelle_confirmer="Lever" on_confirmer=lever/>
    }
}

/// Après l'envoi, jamais avant : « c'est bien moi ». Facultatif, l'alerte est déjà partie quoi qu'il arrive.
#[component]
fn ConfirmerAuteur(id: Uuid, lancee: RwSignal<Option<Uuid>>) -> impl IntoView {
    let preuve = RwSignal::new(String::new());
    let en_cours = RwSignal::new(false);
    let ferme = RwSignal::new(false);
    // Message annoncé : confirmation faite, ou échec (l'encart reste alors ouvert).
    let message = RwSignal::new(None::<String>);
    let confirmee = RwSignal::new(false);
    let confirmer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if en_cours.get_untracked() || preuve.get_untracked().is_empty() {
            return;
        }
        en_cours.set(true);
        message.set(None);
        let saisie = preuve.get_untracked();
        spawn_local(async move {
            match session::client().confirmer_alerte(id, &saisie).await {
                Ok(()) => {
                    let _ = confirmee.try_set(true);
                    let _ = lancee.try_set(None);
                    let _ = message.try_set(Some("Confirmé : c'est bien vous.".into()));
                }
                Err(_) => {
                    let _ =
                        message.try_set(Some("Non confirmé : l'alerte est bien partie.".into()));
                }
            }
            let _ = preuve.try_set(String::new());
            let _ = en_cours.try_set(false);
        });
    };
    let plus_tard = Callback::new(move |_| {
        ferme.set(true);
        lancee.set(None);
    });
    view! {
        <div aria-live="polite">
            {move || message.get().map(|m| view! { <p><strong>{m}</strong></p> })}
        </div>
        <Show when=move || !ferme.get() && !confirmee.get()>
            <section aria-labelledby="sur-confirmer-auteur">
                <h2 id="sur-confirmer-auteur" class="vs-section-titre">"Confirmer que c'est bien vous"</h2>
                <p>"Facultatif : l'alerte est déjà partie."</p>
                <form on:submit=confirmer novalidate>
                    <ChampTexte id="sur-confirmer-mdp" libelle="Mot de passe actuel" valeur=preuve genre="password"
                        autocomplete="current-password"/>
                    <ConfirmerParPasskey champ=preuve/>
                    <div class="dis-actions">
                        <Bouton soumettre=true variante=Variante::Secondaire en_cours=en_cours>"Confirmer"</Bouton>
                        <Bouton variante=Variante::Discret on_click=plus_tard>"Plus tard"</Bouton>
                    </div>
                </form>
            </section>
        </Show>
    }
}
