//! **Journal de l'assistant** (socle 30, lot CH5c) : qui a demandé quoi, avec quelle décision et quelle mesure, pour la direction
//! (`ia.journal.lire`), et synthèse des retours « utile / pas utile » par fonction.
//!
//! Règles d'écran : le journal ne contient **jamais** le texte d'une question ou d'une réponse (le serveur ne le garde pas) et
//! l'écran le dit ; aucune identité dans la synthèse des retours ; rien n'est gardé dans le navigateur ; aucune page n'est bloquée
//! côté client sur un droit (le serveur répond 403, `ErreurChargement` l'affiche).

use ent_web_api::ia_types::{CoutsIaDto, LigneJournalIaDto, SyntheseRetoursIaDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    composer_filtres, decision_lisible, euros, jetons_lisibles, libelle_tache, mode_lisible,
    page_suivante_possible, part_utile, JOURNAL_PAGE, TACHES_FILTRABLES,
};
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

#[component]
pub fn PageJournalIa() -> impl IntoView {
    let synthese = LocalResource::new(|| async { session::client().ia_retours_synthese().await });
    let couts = LocalResource::new(|| async { session::client().ia_couts().await });
    view! {
        <Title text="Journal de l'assistant"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Journal de l'assistant".to_string()
            sous_titre="Chaque demande faite à l'assistant laisse une ligne : quel profil, quelle fonction, quelle décision. Le texte des questions et des réponses n'est jamais conservé.".to_string()
        />
        <Alerte niveau=Niveau::Info titre="Le journal ne contient aucun contenu : ni question, ni réponse, ni donnée d'élève.".to_string()/>
        {move || match couts.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des coûts…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| couts.refetch())/> }.into_any(),
            Some(Ok(c)) => view! { <TableauCouts couts=c/> }.into_any(),
        }}
        <JournalListe/>
        {move || match synthese.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des retours…"/> }.into_any(),
            Some(Err(_)) => ().into_any(),
            Some(Ok(l)) => view! { <SyntheseRetours lignes=l/> }.into_any(),
        }}
    }
}

#[component]
fn TableauCouts(couts: CoutsIaDto) -> impl IntoView {
    let CoutsIaDto {
        lignes,
        total_estime_centimes,
        plafond_mensuel_centimes,
        simule,
    } = couts;
    let plafond = u32::try_from(plafond_mensuel_centimes).unwrap_or(0);
    let total = u32::try_from(total_estime_centimes).unwrap_or(u32::MAX);
    view! {
        <section class="classe-section ia-section" aria-labelledby="ia-couts">
            <h2 id="ia-couts">"Coûts du mois"</h2>
            {simule.then(|| view! { <Alerte niveau=Niveau::Avertissement titre="Modèle simulé : ces chiffres viennent des essais, rien n'est facturé.".to_string()/> })}
            <p>{format!("Coût estimé : {} sur un plafond de {}. La facture du fournisseur fait foi.", euros(total), euros(plafond))}</p>
            {if lignes.is_empty() {
                view! { <EtatVide titre="Aucune demande ce mois-ci" message="Le tableau se remplit à la première demande."/> }.into_any()
            } else {
                view! {
                    <table class="ia-journal-tableau">
                        <caption class="ui-sr">"Coûts du mois par fonction de l'assistant"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Fonction"</th>
                                <th scope="col">"Demandes au modèle"</th>
                                <th scope="col">"Coût estimé"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {lignes.into_iter().map(|l| view! {
                                <tr>
                                    <th scope="row">{libelle_tache(&l.tache_code)}</th>
                                    <td>{l.demandes}</td>
                                    <td>{euros(u32::try_from(l.cout_estime_centimes).unwrap_or(u32::MAX))}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn JournalListe() -> impl IntoView {
    let lignes = RwSignal::new(Vec::<LigneJournalIaDto>::new());
    let derniere_page = RwSignal::new(0usize);
    let initial = RwSignal::new(true);
    let reprise = RwSignal::new(0u32);
    let filtres = RwSignal::new(String::new());
    let charge = LocalResource::new(move || {
        let _ = reprise.get();
        let choisis = filtres.get();
        let avant = lignes.with_untracked(|l| l.last().map(|x| x.created_at));
        async move {
            session::client()
                .ia_journal(JOURNAL_PAGE as i64, avant, &choisis)
                .await
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(page)) = charge.get() {
            derniere_page.set(page.len());
            lignes.update(|l| l.extend(page));
            initial.set(false);
        }
    });
    view! {
        <section class="classe-section ia-section ia-journal" aria-labelledby="ia-journal">
            <h2 id="ia-journal">"Demandes récentes"</h2>
            <FiltresJournal on_appliquer=Callback::new(move |f: String| {
                lignes.update(Vec::clear);
                initial.set(true);
                filtres.set(f);
                reprise.update(|v| *v += 1);
            })/>
            {move || match charge.get() {
                None if initial.get() => view! { <Squelette lignes=4 libelle="Chargement du journal…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charge.refetch())/>
                }.into_any(),
                _ => ().into_any(),
            }}
            {move || {
                if lignes.with(Vec::is_empty) {
                    return if initial.get() {
                        ().into_any()
                    } else {
                        view! { <EtatVide titre="Aucune demande" message="Aucune demande ne correspond."/> }.into_any()
                    };
                }
                view! {
                    <table class="ia-journal-tableau">
                        <caption class="ui-sr">"Journal de l'assistant, du plus récent au plus ancien"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Date"</th>
                                <th scope="col">"Profil"</th>
                                <th scope="col">"Fonction"</th>
                                <th scope="col">"Mode"</th>
                                <th scope="col">"Décision"</th>
                                <th scope="col">"Mesure"</th>
                            </tr>
                        </thead>
                        <tbody>
                            <For
                                each=move || lignes.get()
                                key=|l| l.id
                                children=|l| {
                                    let ton = match l.decision.as_str() {
                                        "repondu" => TonEtat::Ok,
                                        "partiel" | "indisponible" => TonEtat::Avertissement,
                                        "refuse" => TonEtat::Mal,
                                        _ => TonEtat::Neutre,
                                    };
                                    view! {
                                        <tr>
                                            <td>{a_paris(l.created_at).format("%d/%m/%Y %H:%M").to_string()}</td>
                                            <td>{l.profil.clone()}</td>
                                            <td>{libelle_tache(&l.tache_code)}</td>
                                            <td>{mode_lisible(&l.mode)}</td>
                                            <td><Badge libelle=decision_lisible(&l.decision) ton=ton/></td>
                                            <td>{jetons_lisibles(l.jetons_entree, l.jetons_sortie)}</td>
                                        </tr>
                                    }
                                }
                            />
                        </tbody>
                    </table>
                }.into_any()
            }}
            {move || page_suivante_possible(derniere_page.get()).then(|| view! {
                <Bouton variante=Variante::Secondaire
                    en_cours=Signal::derive(move || charge.get().is_none())
                    on_click=Callback::new(move |_| reprise.update(|v| *v += 1))>
                    "Charger la suite"
                </Bouton>
            })}
        </section>
    }
}

/// AST-237 : filtres par personne, fonction, période, refus et alertes.
#[component]
fn FiltresJournal(on_appliquer: Callback<String>) -> impl IntoView {
    let personne = RwSignal::new(None::<(Uuid, String)>);
    let tache = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let refus = RwSignal::new(false);
    let alertes = RwSignal::new(false);
    let appliquer = move |_| {
        on_appliquer.run(composer_filtres(
            personne.get_untracked().map(|p| p.0),
            &tache.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            refus.get_untracked(),
            alertes.get_untracked(),
        ));
    };
    let mut taches = vec![(String::new(), "Toutes les fonctions".to_string())];
    taches.extend(
        TACHES_FILTRABLES
            .iter()
            .map(|c| (c.to_string(), libelle_tache(c))),
    );
    view! {
        <details class="ia-filtres">
            <summary>"Filtrer le journal"</summary>
            <RecherchePersonnel id="ia-f-personne" libelle="Personne" action="Choisir"
                on_choisir=Callback::new(move |v: (Uuid, String)| personne.set(Some(v)))/>
            {move || personne.get().map(|(_, nom)| view! {
                <p>{format!("Demandes de {nom}. ")}
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| personne.set(None))>"Retirer"</Bouton></p>
            })}
            <Selection id="ia-f-tache" libelle="Fonction" valeur=tache options=taches/>
            <ChampTexte id="ia-f-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="ia-f-au" libelle="Au (inclus)" valeur=au genre="date"/>
            <Case id="ia-f-refus" libelle="Refus seulement" coche=refus/>
            <Case id="ia-f-alertes" libelle="Alertes seulement" coche=alertes/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(appliquer)>"Appliquer"</Bouton>
        </details>
    }
}

#[component]
fn SyntheseRetours(lignes: Vec<SyntheseRetoursIaDto>) -> impl IntoView {
    view! {
        <section class="classe-section ia-section" aria-labelledby="ia-retours">
            <h2 id="ia-retours">"Retours des utilisateurs"</h2>
            <p class="ia-mention">"Comptes par fonction, sans identité ni contenu. Les retours « sensible » sont à examiner."</p>
            {if lignes.is_empty() {
                view! { <EtatVide titre="Aucun retour" message="Personne n'a encore jugé une réponse de l'assistant."/> }.into_any()
            } else {
                view! {
                    <table class="ia-journal-tableau">
                        <caption class="ui-sr">"Retours par fonction de l'assistant"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Fonction"</th>
                                <th scope="col">"Utile"</th>
                                <th scope="col">"Pas utile"</th>
                                <th scope="col">"Part utile"</th>
                                <th scope="col">"Sensible"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {lignes.into_iter().map(|r| view! {
                                <tr>
                                    <th scope="row">{libelle_tache(&r.tache_code)}</th>
                                    <td>{r.utiles}</td>
                                    <td>{r.pas_utiles}</td>
                                    <td>{part_utile(r.utiles, r.pas_utiles).map_or("—".to_string(), |p| format!("{p} %"))}</td>
                                    <td>{r.sensibles}</td>
                                </tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
        </section>
    }
}
