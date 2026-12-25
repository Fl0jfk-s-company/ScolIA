//! Responsables visés par une interdiction (`/web/parametres/responsables-interdits`) : par défaut, rien ne leur est
//! montré. La direction peut leur laisser les notes et les bulletins, avec un motif. Le serveur juge le droit
//! (`remise.interdire`) et applique la règle ; l'écran ne fait que la dire et la relayer.

use ent_web_api::{ReglageResponsableInterditBody, ReglageResponsableInterditDto};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{phrase_reglage_interdit, preparer_reglage_interdit};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageResponsablesInterdits() -> impl IntoView {
    let reglage =
        LocalResource::new(|| async { session::client().reglage_responsable_interdit().await });
    let recharger = Callback::new(move |_| reglage.refetch());
    view! {
        <Title text="Responsables visés par une interdiction"/>
        <EnTetePage
            surtitre="Paramètres".to_string()
            titre="Responsables visés par une interdiction".to_string()
            sous_titre="Ce que peut encore lire un parent visé par une interdiction de remise, de visite, de contact ou de communication.".to_string()
        />
        {move || match reglage.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du réglage…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(r)) => view! { <Formulaire initial=r recharger=recharger/> }.into_any(),
        }}
    }
}

#[component]
fn Formulaire(initial: ReglageResponsableInterditDto, recharger: Callback<()>) -> impl IntoView {
    let en_vigueur = phrase_reglage_interdit(&initial);
    let ouvert = RwSignal::new(initial.lit_scolarite);
    let motif = RwSignal::new(initial.motif.unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let envoyer =
        move || match preparer_reglage_interdit(ouvert.get_untracked(), &motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(corps) => {
                erreur.set(None);
                ecriture.lancer(async move { enregistrer(corps).await });
            }
        };
    view! {
        <section aria-labelledby="interdits-en-vigueur">
            <h2 id="interdits-en-vigueur">"En vigueur"</h2>
            <p>{en_vigueur}</p>
            <p>"Dans tous les cas, il garde ses propres factures et ses demandes sur ses données personnelles. Il ne voit jamais les coordonnées de l'autre parent, l'emploi du temps, les absences, l'internat, les sorties ni les documents de l'enfant, et ne signe rien. Représentant légal d'un mineur, il reste convoqué à une procédure disciplinaire, sauf interdiction de communication ou ordonnance de protection. La messagerie et les annonces lui sont fermées aussi. Pour rouvrir une rubrique à un seul parent, passez par la fiche de l'élève, tableau des responsables."</p>
        </section>
        <form
            class="msg-suivi-formulaire"
            on:submit=move |ev| {
                ev.prevent_default();
                envoyer();
            }
        >
            <h2>"Modifier"</h2>
            <Case
                id="interdits-notes"
                libelle="Laisser les notes et les bulletins au titulaire de l'autorité parentale"
                coche=ouvert
                desactive=occupe
            />
            <p>"Sans effet sous interdiction de communication ou ordonnance de protection : rien n'est alors montré."</p>
            <ChampTexte
                id="interdits-motif"
                libelle="Motif"
                valeur=motif
                aide="Obligatoire pour ouvrir les notes. Conservé avec le réglage ; ne citez aucune famille."
                desactive=occupe
            />
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="msg-suivi-actions">
                <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
            </div>
        </form>
    }
}

async fn enregistrer(
    corps: ReglageResponsableInterditBody,
) -> Result<String, ent_web_api::ApiError> {
    session::client()
        .definir_reglage_responsable_interdit(&corps)
        .await
        .map(|_| "Réglage enregistré.".to_string())
}
