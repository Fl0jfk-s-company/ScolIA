//! Quatrième document : les masques nominatifs des boîtes à téléphones. Une liste vide de classes cochées
//! vaut « toutes » ; l'aperçu n'imprime ni ne journalise rien.

use ent_types::masques::MasqueClasseDto;
use ent_web_api::Imprime;
use ent_web_ui::{Alerte, Bouton, Case, Niveau, Squelette, Variante};
use leptos::prelude::*;

use super::modele::nombre_pages;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

#[component]
pub fn Masques() -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <section class="classe-section" aria-labelledby="im-masques">
            <h2 id="im-masques">"Masques des boîtes à téléphones"</h2>
            <p class="texte-attenue">"Deux feuilles A4 par classe : chaque nom est écrit au-dessus de son encoche."</p>
            {move || if ouvert.get() {
                view! { <Choix/> }.into_any()
            } else {
                view! {
                    <div class="ui-barre-action">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Préparer les masques"</Bouton>
                    </div>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Choix() -> impl IntoView {
    let apercu = LocalResource::new(|| async move { session::client().masques_apercu(&[]).await });
    view! {
        {move || match apercu.get() {
            None => view! { <Squelette lignes=4 libelle="Lecture des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
            Some(Ok(a)) => view! { <Classes capacite=a.capacite classes=a.classes/> }.into_any(),
        }}
    }
}

#[component]
fn Classes(capacite: u32, classes: Vec<MasqueClasseDto>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let toutes = StoredValue::new(classes.clone());
    let cases: Vec<(String, RwSignal<bool>)> = classes
        .iter()
        .map(|c| (c.classe.clone(), RwSignal::new(false)))
        .collect();
    let cochees = StoredValue::new(cases.clone());
    let second_bac = RwSignal::new(false);
    let lien = RwSignal::new(None::<Imprime>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    // Aucune case cochée = toutes les classes.
    let choisies = move || -> Vec<String> {
        cochees.with_value(|l| {
            l.iter()
                .filter(|(_, c)| c.get())
                .map(|(n, _)| n.clone())
                .collect()
        })
    };
    // Changer le choix périme le PDF déjà prêt.
    Effect::new(move |_| {
        choisies();
        second_bac.track();
        lien.set(None);
    });
    let pages = move || toutes.with_value(|t| nombre_pages(t, &choisies(), second_bac.get()));
    let produire = move |_| {
        lien.set(None);
        let c = choisies();
        let s = second_bac.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().masques_pdf(&c, s).await?;
            lien.set(Some(r));
            Ok("Document prêt.".to_string())
        });
    };
    view! {
        <fieldset class="pile">
            <legend>"Classes (aucune case cochée : toutes)"</legend>
            {cases.into_iter().enumerate().map(|(i, (nom, coche))| view! {
                <Case id=format!("im-masque-{i}") libelle=nom coche=coche/>
            }).collect_view()}
        </fieldset>
        <Case id="im-second-bac" libelle="Second bac pour les classes qui débordent" coche=second_bac/>
        <div class="ui-tableau-defile">
            <table class="ui-tableau">
                <caption>{format!("Aperçu : {capacite} encoches par bac")}</caption>
                <thead>
                    <tr><th scope="col">"Classe"</th><th scope="col">"Élèves"</th><th scope="col">"Encoches libres"</th><th scope="col">"À vérifier"</th></tr>
                </thead>
                <tbody>
                    {move || {
                        let c = choisies();
                        toutes.get_value().into_iter()
                            .filter(|x| c.is_empty() || c.contains(&x.classe))
                            .map(|x| {
                                let mut alertes = Vec::new();
                                if !x.sans_encoche.is_empty() {
                                    alertes.push(format!("Sans encoche : {}", x.sans_encoche.join(", ")));
                                }
                                if !x.retouches.is_empty() {
                                    alertes.push(format!("Noms à relire : {}", x.retouches.join(", ")));
                                }
                                if x.non_nommes > 0 {
                                    alertes.push(format!("{} élève(s) « Réservé » (nom non écrit)", x.non_nommes));
                                }
                                view! {
                                    <tr><th scope="row">{x.classe}</th><td>{x.effectif}</td><td>{x.vides}</td><td>{alertes.join(" · ")}</td></tr>
                                }
                            })
                            .collect_view()
                    }}
                </tbody>
            </table>
        </div>
        <div class="ui-barre-action">
            <Bouton en_cours=ecriture.en_cours desactive=Signal::derive(move || pages() == 0) on_click=Callback::new(produire)>
                {move || format!("Préparer le PDF ({} pages)", pages())}
            </Bouton>
        </div>
        <RetourEcriture ecriture=ecriture/>
        {move || lien.get().map(|r| view! {
            <p>
                <a class="ui-btn ui-btn--secondaire" href=format!("data:application/pdf;base64,{}", r.pdf_base64) download=r.nom.clone()>
                    "Télécharger le PDF"
                </a>
            </p>
        })}
        <Alerte niveau=Niveau::Info titre="Avant d'imprimer">
            <ol>
                <li>"Carton ou papier épais, A4 portrait, recto seul, taille réelle (100 %) : jamais « Ajuster à la page »."</li>
                <li>"Essayez une seule classe : le trait en bas de page doit mesurer 10 cm, la zone en pointillés 18 × 26 cm."</li>
                <li>"Découpez le contour en pointillés ; la classe et le côté restent écrits en haut."</li>
                <li>"Évidez au cutter les rectangles en pointillés, ceux qui ont un nom."</li>
                <li>"Laissez fermés les rectangles gris sans nom."</li>
                <li>"Posez les feuilles côte à côte : gauche (1/2), droite (2/2). Noms par ordre alphabétique, colonne par colonne, de haut en bas."</li>
            </ol>
        </Alerte>
        {move || moteur.get().peut_gerer_referentiel().then(|| view! {
            <details>
                <summary>"Dimensions du bac"</summary>
                <p>
                    "Colonnes, rangées et cotes des encoches se règlent dans les "
                    <a href=navigation::REGLAGES_ETABLISSEMENT>"réglages de l'établissement"</a>
                    ", rubrique « Masques des boîtes à téléphones »."
                </p>
            </details>
        })}
    }
}
