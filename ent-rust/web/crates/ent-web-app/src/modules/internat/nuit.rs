//! **La nuit en un coup d'œil** (socle 41, lots I3, I4 et I5) : sorties courtes encore attendues, faits de liaison avec le
//! jour, événements déclarés. Page `/web/internat/nuit`, lecture seule.
//!
//! Routes d'`ent-api` utilisées, inchangées : `/internat/nuits/{nuit}/sorties-du-soir`, `/liaison`, `/evenements`. Chaque
//! bloc dit sa propre erreur sans masquer les autres (un acteur sans droit de lecture sur les événements voit encore les
//! sorties). Le serveur rend l'accusé minimal d'un événement hors de la portée de l'acteur : l'écran n'en montre que ça.

use chrono::NaiveDate;
use ent_types::internat_vie::LiaisonGesteDto;
use ent_web_ui::{Badge, Bouton, EnTetePage, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele_commun::nuit_en_cours;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

use super::confirme::BoutonConfirme;
use super::modele_demandes::{
    libelle_niveau_evenement, libelle_type_sortie, nom_eleve, nom_participant, quand,
    texte_liaison, titre_evenement, ton_niveau_evenement,
};

#[component]
pub fn PageNuitInternat() -> impl IntoView {
    // La nuit est posée après l'hydratation : aucune date dans le HTML rendu côté serveur.
    let nuit = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| nuit.set(Some(nuit_en_cours(chrono::Local::now().naive_local()))));
    view! {
        <Title text="Internat : la nuit"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="La nuit en un coup d'œil".to_string()
            sous_titre="Sorties attendues, liaison avec la vie scolaire de jour, événements déclarés.".to_string()
        />
        {move || match nuit.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(n) => view! {
                <p class="texte-attenue">{format!("Nuit du {}", date_longue(n))}</p>
                <BlocSorties nuit=n/>
                <BlocLiaison nuit=n/>
                <BlocEvenements nuit=n/>
            }.into_any(),
        }}
    }
}

#[component]
fn BlocSorties(nuit: NaiveDate) -> impl IntoView {
    let r = LocalResource::new(move || async move {
        session::client().internat_sorties_du_soir(nuit).await
    });
    view! {
        <section class="classe-section" aria-labelledby="nu-sor">
            <h2 id="nu-sor">"Sorties courtes de la nuit"</h2>
            <p class="texte-attenue">"Ces élèves restent attendus : pointez-les « en activité » avec leur retour."</p>
            {move || match r.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des sorties…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune sortie courte cette nuit."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|s| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{nom_eleve(&s.prenom, &s.nom, s.protege)}</span>
                                    <span class="ui-liste__detail">{libelle_type_sortie(&s.type_code)}</span>
                                    <span class="ui-liste__detail">{format!("Retour attendu : {}", quand(s.fin_ajustee))}</span>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn BlocLiaison(nuit: NaiveDate) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let r = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_liaison_nuit(nuit).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="nu-lia">
            <h2 id="nu-lia">"Liaison avec le jour"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match r.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la liaison…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun fait de liaison cette nuit."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|f| {
                            let texte = texte_liaison(&f);
                            let fait_id = f.id;
                            let geste = move |code: &'static str, libelle: &'static str| {
                                let g = LiaisonGesteDto { geste: code.to_string(), motif_code: None };
                                ecriture.lancer(async move {
                                    session::client().internat_geste_liaison(fait_id, &g).await?;
                                    Ok(format!("Fait mis à jour : {libelle}."))
                                });
                            };
                            let a_revoir = f.a_revoir;
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom_eleve(&f.prenom, &f.nom, f.protege)}</span>
                                        <span class="ui-liste__detail">{texte}</span>
                                        {f.a_revoir.then(|| view! { <span class="ui-liste__detail"><Badge libelle="À revoir"/></span> })}
                                        {f.signale_pp.then(|| view! { <span class="ui-liste__detail"><Badge libelle="Signalé au professeur principal"/></span> })}
                                        {f.masque.then(|| view! { <span class="ui-liste__detail">"Masqué par le CPE."</span> })}
                                    </div>
                                    <div class="ui-liste__actions" role="group" aria-label="Gestes sur ce fait">
                                        <Bouton variante=Variante::Secondaire
                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                            on_click=Callback::new(move |_| if a_revoir { geste("lever_a_revoir", "plus à revoir") } else { geste("a_revoir", "à revoir") })>
                                            {if a_revoir { "Retirer « à revoir »" } else { "Marquer à revoir" }}
                                        </Bouton>
                                        <Bouton variante=Variante::Secondaire
                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                            on_click=Callback::new(move |_| geste("signaler_pp", "signalé au professeur principal"))>
                                            "Signaler au professeur principal"
                                        </Bouton>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn BlocEvenements(nuit: NaiveDate) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let r = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_evenements_nuit(nuit).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="nu-eve">
            <h2 id="nu-eve">"Événements de la nuit"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match r.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des événements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun événement déclaré cette nuit."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|e| {
                            let titre = titre_evenement(&e);
                            let niveau = libelle_niveau_evenement(&e.niveau);
                            let ton = ton_niveau_evenement(&e.niveau);
                            let heure = quand(e.a);
                            let id = e.id;
                            let minimal = e.accuse_minimal;
                            let deja_transmis = e.transmis_13_le.is_some();
                            let deja_demandee = e.intervention_demandee_le.is_some();
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{titre}</span>
                                        <span class="ui-liste__detail">{heure}</span>
                                        <span class="ui-liste__detail"><Badge libelle=niveau ton=ton/></span>
                                        {e.transmis_13_le.map(|t| view! {
                                            <span class="ui-liste__detail">{format!("Transmis le {}", quand(t))}</span>
                                        })}
                                        {e.intervention_demandee_le.map(|t| view! {
                                            <span class="ui-liste__detail">{format!("Intervention demandée à {}", quand(t))}</span>
                                        })}
                                        {e.participants.iter().map(|p| view! {
                                            <span class="ui-liste__detail">{nom_participant(p)}</span>
                                        }).collect_view()}
                                        {e.complements.iter().map(|c| view! {
                                            <span class="ui-liste__detail">{c.texte.clone()}</span>
                                        }).collect_view()}
                                        {e.avertissement.clone().map(|a| view! { <span class="ui-liste__detail">{a}</span> })}
                                    </div>
                                    {(!minimal).then(|| view! {
                                        <div class="ui-liste__actions" role="group" aria-label="Suites de l'événement">
                                            {(!deja_transmis).then(|| view! {
                                                <BoutonConfirme id=format!("nu-tr-{id}") libelle="Transmettre" titre="Transmettre l'événement"
                                                    message="L'événement sera transmis à la vie scolaire de jour. Continuer ?"
                                                    desactive=Signal::derive(move || ecriture.en_cours.get())
                                                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                        session::client().internat_transmettre_evenement(id).await?;
                                                        Ok("Événement transmis.".to_string())
                                                    }))/>
                                            })}
                                            <BoutonConfirme id=format!("nu-fa-{id}") libelle="Prévenir la famille" titre="Prévenir la famille"
                                                message="Les titulaires recevront un avis sans détail ni nom d'un autre élève. Continuer ?"
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().internat_prevenir_famille(id).await?;
                                                    Ok("Famille prévenue.".to_string())
                                                }))/>
                                            {(!deja_demandee).then(|| view! {
                                                <BoutonConfirme id=format!("nu-iv-{id}") libelle="Demander une intervention" titre="Demander une intervention"
                                                    message="Une intervention sera demandée pour cet événement. Continuer ?" danger=true
                                                    desactive=Signal::derive(move || ecriture.en_cours.get())
                                                    on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                                                        session::client().internat_demander_intervention(id).await?;
                                                        Ok("Intervention demandée.".to_string())
                                                    }))/>
                                            })}
                                        </div>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
