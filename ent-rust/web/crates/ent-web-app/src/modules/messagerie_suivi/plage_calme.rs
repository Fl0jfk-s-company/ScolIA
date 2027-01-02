//! Plage calme de la messagerie (`/web/parametres/messagerie`, D24) : pendant la plage, les messages
//! sont retenus puis remis à la fin ; la direction règle les heures et le week-end. Un réglage qui
//! protège moins que le défaut national (20 h à 7 h, week-end compris) demande un motif, conservé au
//! journal par le serveur. Le droit de régler (`notifications.gerer`) est jugé par le serveur : sans lui,
//! le formulaire est absent et la page se limite à la lecture.

use ent_web_api::ReglagePlageCalme;
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use super::matrice::SectionMatrice;
use super::modele::{heures_debut, heures_fin, phrase_plage, preparer_plage, SaisiePlage};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PagePlageCalme() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().reglage_plage_calme().await });
    view! {
        <Title text="Messages remis plus tard le soir et le week-end"/>
        <EnTetePage
            surtitre="Paramètres".to_string()
            titre="Messages remis plus tard le soir et le week-end".to_string()
            sous_titre="Les heures pendant lesquelles un message du personnel attend avant d'être visible par la famille ou l'élève. Les heures calmes des alertes (e-mail, SMS, mobile) se règlent dans « Réglages de l'établissement ».".to_string()
        />
        {move || match reglage.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du réglage…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }
                    .into_any()
            }
            Some(Ok(r)) => view! { <Formulaire initial=r recharger=Callback::new(move |_| reglage.refetch())/> }.into_any(),
        }}
        <SectionMatrice/>
    }
}

#[component]
fn Formulaire(initial: ReglagePlageCalme, recharger: Callback<()>) -> impl IntoView {
    let droits = use_droits_moteur();
    let peut_regler = Memo::new(move |_| droits.with(|d| d.a("notifications.gerer")));
    let depart = SaisiePlage::depuis(&initial);
    let actif = RwSignal::new(depart.actif);
    let debut = RwSignal::new(depart.debut);
    let fin = RwSignal::new(depart.fin);
    let weekend = RwSignal::new(depart.weekend);
    let motif = RwSignal::new(depart.motif);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let en_vigueur = phrase_plage(&initial);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let envoyer = move || {
        let saisie = SaisiePlage {
            actif: actif.get_untracked(),
            debut: debut.get_untracked(),
            fin: fin.get_untracked(),
            weekend: weekend.get_untracked(),
            motif: motif.get_untracked(),
        };
        match preparer_plage(&saisie) {
            Err(m) => erreur.set(Some(m)),
            Ok(r) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .definir_plage_calme(&r)
                        .await
                        .map(|_| "Plage calme enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        <section aria-labelledby="plage-en-vigueur">
            <h2 id="plage-en-vigueur">"En vigueur"</h2>
            <p>{en_vigueur}</p>
        </section>
        <Show
            when=move || peut_regler.get()
            fallback=|| view! {
                <p class="msg-suivi-info">"Seules les personnes habilitées à régler les notifications modifient ce réglage."</p>
            }
        >
            <form
                class="msg-suivi-formulaire"
                on:submit=move |ev| {
                    ev.prevent_default();
                    envoyer();
                }
            >
                <h2>"Modifier"</h2>
                <Case id="plage-actif" libelle="Retenir les messages pendant la plage calme" coche=actif desactive=occupe/>
                <Selection id="plage-debut" libelle="La plage commence à" valeur=debut options=heures_debut() desactive=occupe/>
                <Selection id="plage-fin" libelle="La plage se termine à" valeur=fin options=heures_fin() desactive=occupe/>
                <Case id="plage-weekend" libelle="Inclure le week-end (du vendredi soir au lundi matin)" coche=weekend desactive=occupe/>
                <ChampTexte
                    id="plage-motif"
                    libelle="Motif"
                    valeur=motif
                    aide="Obligatoire si la plage est désactivée, plus courte que 20 h à 7 h ou sans week-end."
                    desactive=occupe
                />
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="msg-suivi-actions">
                    <Bouton soumettre=true en_cours=occupe>"Enregistrer"</Bouton>
                </div>
            </form>
        </Show>
    }
}
