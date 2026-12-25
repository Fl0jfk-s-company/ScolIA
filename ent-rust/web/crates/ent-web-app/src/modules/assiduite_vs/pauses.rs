//! Pause des relances d'absence d'un élève : deuil, hospitalisation, accord avec la famille. Date de fin
//! obligatoire et raison courte. Une pause terminée reste affichée sept jours, pour que la vie scolaire
//! la prolonge ou la lève. Le serveur décide des droits (`assiduite.suivre`).

use chrono::NaiveDate;
use ent_types::assiduite::PauseRelanceDto;
use ent_web_ui::{Badge, Bouton, ChampTexte, Squelette, Taille, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Avec un élève : ses pauses et le formulaire. Sans élève : toutes les pauses à voir.
#[component]
pub fn PausesRelance(#[prop(optional)] eleve_id: Option<Uuid>) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().pauses_relance(eleve_id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="asd-pauses" aria-label="Relances suspendues">
            <h2 class="vs-section-titre">"Relances suspendues"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des pauses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucune : les relances suivent le rythme de l'établissement."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|p| view! { <LignePause pause=p ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {eleve_id.map(|id| view! { <FormulairePause eleve_id=id ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn LignePause(pause: PauseRelanceDto, ecriture: Ecriture) -> impl IntoView {
    let id = pause.id;
    let lever = move |_| {
        ecriture.lancer(async move {
            session::client().lever_pause_relance(id).await?;
            Ok("Pause levée : les relances reprennent.".to_string())
        });
    };
    let fin = pause.jusqu_au.format("%d/%m/%Y").to_string();
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{} — jusqu'au {fin}", pause.eleve_nom)}</span>
                <span class="ui-liste__detail">{pause.motif}</span>
            </div>
            {pause.terminee.then(|| view! { <Badge libelle="Pause terminée" ton=TonEtat::Avertissement/> })}
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(lever)>
                "Lever"
            </Bouton>
        </li>
    }
}

#[component]
fn FormulairePause(eleve_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let fin = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked().trim().to_string();
        let Ok(date) = NaiveDate::parse_from_str(&fin.get_untracked(), "%Y-%m-%d") else {
            erreur.set(Some("Indiquez la date de fin de la pause.".into()));
            return;
        };
        if m.is_empty() {
            erreur.set(Some("Indiquez la raison en quelques mots.".into()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .poser_pause_relance(eleve_id, date, &m)
                .await?;
            Ok("Relances suspendues.".to_string())
        });
    };
    view! {
        <form on:submit=soumettre novalidate=true>
            <ChampTexte id="pause-fin" libelle="Suspendre jusqu'au" valeur=fin genre="date" requis=true/>
            <ChampTexte id="pause-motif" libelle="Raison (visible de la vie scolaire)" valeur=motif requis=true/>
            {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Suspendre les relances"
            </Bouton>
            <p class="texte-attenue">"Une nouvelle pause remplace la précédente : c'est ainsi qu'on la prolonge."</p>
        </form>
    }
}
