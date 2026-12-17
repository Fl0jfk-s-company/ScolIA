//! Rapports collectifs RH (socle 49, lot RH9) : `/web/rh/rapports`. Effectifs et seuils d'obligation, masse salariale prévue,
//! comparaison de rémunérations. **Agrégats seulement** : aucun nom, aucun salaire individuel, et tout effectif sous le seuil de
//! diffusion arrive masqué du serveur (R-RH25). La comparaison de rémunérations est une lecture journalisée.
//! Le serveur reste l'autorité (droit `rh.rapports`).

pub mod modele;

use ent_web_ui::{AccesRefuse, Alerte, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::phrases_rh::{
    date_courte, mois_en_lettres, mois_precedent, mois_suivant, phrase_effectif, phrase_montant,
    premier_du_mois,
};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{libelle_categorie, phrase_seuil, phrase_total, un_an_avant};

#[component]
pub fn PageRapportsRh() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Rapports RH"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Rapports collectifs".to_string()
            sous_titre="Effectifs, seuils, masse salariale prévue et comparaison de rémunérations, en agrégats seulement.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_lire_rapports_rh() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui consulte les rapports collectifs RH."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let mois = RwSignal::new(premier_du_mois(aujourdhui()));
    let comparaison_demandee = RwSignal::new(false);
    let effectifs = LocalResource::new(move || async move {
        let au = aujourdhui();
        session::client()
            .rh_rapport_effectifs(au, un_an_avant(au))
            .await
    });
    let masse = LocalResource::new(move || {
        let m = mois.get();
        async move { session::client().rh_masse_salariale(m).await }
    });
    let comparaison = LocalResource::new(move || {
        let demandee = comparaison_demandee.get();
        async move {
            if demandee {
                session::client()
                    .rh_comparaison_remunerations(aujourdhui())
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <Alerte
            niveau=Niveau::Info
            titre="Secret statistique : tout effectif de moins de cinq personnes est masqué, et un total qui permettrait de le retrouver l'est aussi."
        />
        <section class="rhe-section" aria-labelledby="rap-eff">
            <h2 id="rap-eff" class="vs-section-titre">"Effectifs"</h2>
            {move || match effectifs.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des effectifs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| effectifs.refetch())/> }.into_any(),
                Some(Ok(r)) => view! {
                    <p>{format!("Au {} : {}", date_courte(r.au), phrase_total(r.total, r.total_masque))}</p>
                    <ul class="rhe-liste">
                        {r.par_type_contrat.into_iter().map(|c| view! {
                            <li class="rhe-ligne">
                                <strong>{libelle_categorie(&c.categorie)}</strong>
                                <span>{phrase_effectif(c.effectif, c.masque)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                    <p class="texte-attenue">{format!(
                        "Sur l'année écoulée : entrées {}, sorties {}.",
                        phrase_effectif(r.entrees, r.entrees.is_none()),
                        phrase_effectif(r.sorties, r.sorties.is_none()),
                    )}</p>
                    <h3 class="vs-section-titre">"Seuils d'obligation"</h3>
                    <ul class="rhe-liste">
                        {r.seuils.iter().map(|s| view! { <li class="rhe-ligne">{phrase_seuil(s)}</li> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rap-masse">
            <h2 id="rap-masse" class="vs-section-titre">"Masse salariale prévue"</h2>
            <div class="rhe-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_precedent(*m)))>"Mois précédent"</Bouton>
                <strong>{move || mois_en_lettres(mois.get())}</strong>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_suivant(*m)))>"Mois suivant"</Bouton>
            </div>
            {move || match masse.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la masse salariale…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| masse.refetch())/> }.into_any(),
                Some(Ok(m)) if m.categories.is_empty() => view! { <EtatVide titre="Aucune donnée" message="Aucune rémunération prévue pour ce mois."/> }.into_any(),
                Some(Ok(m)) => view! {
                    <p>{format!("Total de base : {}", phrase_montant(m.total_base_centimes, m.total_masque))}</p>
                    <ul class="rhe-liste">
                        {m.categories.into_iter().map(|c| view! {
                            <li class="rhe-ligne">
                                <strong>{libelle_categorie(&c.categorie)}</strong>
                                <span>{phrase_effectif(c.effectif, c.masque)}</span>
                                <span>{phrase_montant(c.masse_base_centimes, c.masque)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rap-comp">
            <h2 id="rap-comp" class="vs-section-titre">"Comparaison de rémunérations"</h2>
            <p class="texte-attenue">"Cette lecture est enregistrée dans le journal. Rien n'est nominatif."</p>
            {move || if comparaison_demandee.get() {
                match comparaison.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement de la comparaison…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comparaison.refetch())/> }.into_any(),
                    Some(Ok(None)) => ().into_any(),
                    Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucune donnée" message="Aucune rémunération à comparer."/> }.into_any(),
                    Some(Ok(Some(l))) => view! {
                        <ul class="rhe-liste">
                            {l.into_iter().map(|c| view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_categorie(&c.categorie)}</strong>
                                    <span>{phrase_effectif(c.effectif, c.masque)}</span>
                                    <span>{format!(
                                        "minimum {} · médiane {} · maximum {}",
                                        phrase_montant(c.minimum_centimes, c.masque),
                                        phrase_montant(c.mediane_centimes, c.masque),
                                        phrase_montant(c.maximum_centimes, c.masque),
                                    )}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }
            } else {
                view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| comparaison_demandee.set(true))>"Afficher la comparaison"</Bouton>
                }.into_any()
            }}
        </section>
    }
}
