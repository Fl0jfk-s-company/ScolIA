//! Agents de la collectivité (socle 49, lot RH26) : `/web/rh/collectivite`. Habilitations qui expirent, EPI à renouveler,
//! accidents de service à transmettre, export mensuel des absences au format demandé par la collectivité. Aucune paie, aucune
//! donnée médicale : un accident n'est qu'un fait. Le serveur reste l'autorité (droit `rh.collectivite.gerer`).

mod declarations;
pub mod modele;

use ent_web_ui::{AccesRefuse, Badge, Bouton, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::phrases_rh::{mois_en_lettres, mois_precedent, mois_suivant, premier_du_mois};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use declarations::Declarations;
use modele::{
    fenetre_expiration, libelle_epi, libelle_habilitation, phrase_accident, phrase_epi,
    phrase_export, phrase_habilitation, phrase_transmission, ton_habilitation,
};

#[component]
pub fn PageCollectivite() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Agents de la collectivité"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Agents de la collectivité".to_string()
            sous_titre="Habilitations, équipements de protection, accidents de service et export mensuel vers la collectivité.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_gerer_collectivite_rh() {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui suit les agents de la collectivité."/> }.into_any()
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let mois = RwSignal::new(premier_du_mois(aujourdhui()));
    let habilitations = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let au = aujourdhui();
            session::client()
                .rh_habilitations(au, Some(fenetre_expiration(au)))
                .await
        }
    });
    let epi = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_epi_agents(aujourdhui(), true).await }
    });
    let accidents = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_accidents_service(true).await }
    });
    // Lecture journalisée côté serveur : elle ne part que sur un geste explicite, jamais au chargement.
    let nb_lignes = RwSignal::new(None::<(chrono::NaiveDate, usize)>);
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="col-hab">
            <h2 id="col-hab" class="vs-section-titre">"Habilitations expirées ou qui expirent dans trois mois"</h2>
            {move || match habilitations.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des habilitations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| habilitations.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à renouveler" message="Aucune habilitation n'expire prochainement."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|h| {
                            let ton = ton_habilitation(&h);
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_habilitation(&h.type_habilitation)}</strong>
                                    <span>{phrase_habilitation(&h)}</span>
                                    <Badge libelle=if h.expiree { "Expirée" } else { "Valide" } ton=ton/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="col-epi">
            <h2 id="col-epi" class="vs-section-titre">"Équipements de protection à renouveler"</h2>
            {move || match epi.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des équipements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| epi.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à renouveler" message="Aucun équipement n'est à renouveler."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|e| view! {
                            <li class="rhe-ligne">
                                <strong>{libelle_epi(&e.categorie)}</strong>
                                <span>{phrase_epi(&e)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="col-acc">
            <h2 id="col-acc" class="vs-section-titre">"Accidents de service à transmettre"</h2>
            {move || match accidents.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des accidents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accidents.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Tout est transmis" message="Aucun accident de service en attente de transmission."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|a| {
                            let id = a.id;
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{phrase_accident(&a)}</strong>
                                    <span class="texte-attenue">{phrase_transmission(&a)}</span>
                                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().rh_transmettre_accident(id, aujourdhui()).await?;
                                            Ok("Accident marqué transmis à la collectivité.".to_string())
                                        });
                                    })>"Marquer transmis aujourd'hui"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <Declarations ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="col-exp">
            <h2 id="col-exp" class="vs-section-titre">"Export mensuel des absences"</h2>
            <div class="rhe-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_precedent(*m)))>"Mois précédent"</Bouton>
                <strong>{move || mois_en_lettres(mois.get())}</strong>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| mois.update(|m| *m = mois_suivant(*m)))>"Mois suivant"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let m = mois.get_untracked();
                    ecriture.lancer(async move {
                        let x = session::client().rh_export_collectivite(m).await?;
                        let n = x.lignes.len();
                        nb_lignes.set(Some((m, n)));
                        Ok(phrase_export(n))
                    });
                })>"Préparer l'export du mois"</Bouton>
            </div>
            {move || nb_lignes.get().filter(|(m, _)| *m == mois.get()).map(|(_, n)| view! { <p>{phrase_export(n)}</p> })}
        </section>
    }
}
