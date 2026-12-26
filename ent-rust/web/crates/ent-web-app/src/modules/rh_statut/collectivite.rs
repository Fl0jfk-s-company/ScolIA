//! `/web/rh/collectivite` (RH26) : habilitations, EPI et accidents de service des agents de la collectivité, export
//! mensuel des absences. Aucune donnée médicale.

use std::collections::HashMap;

use ent_types::paie_rh_listes::EngagementNommeDto;
use ent_web_ui::{Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::*;
use super::{date_saisie, exporter, nom_de, options_agents, refuser, Page};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageCollectivite() -> impl IntoView {
    view! {
        <Page titre="Agents de la collectivité" sous_titre="Habilitations, équipements, accidents de service et export des absences." actions={&["rh.collectivite.gerer"]}>
            <Contenu/>
        </Page>
    }
}

fn noms_agents(l: &[EngagementNommeDto]) -> HashMap<Uuid, String> {
    l.iter().map(|e| (e.agent_id, e.nom.clone())).collect()
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let engagements = LocalResource::new(|| async { session::client().rhs_engagements().await });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match engagements.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des agents…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| engagements.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let noms = StoredValue::new(noms_agents(&l));
                let agents = StoredValue::new(options_agents(&l));
                view! {
                    <Habilitations noms=noms agents=agents ecriture=ecriture version=version/>
                    <Equipements noms=noms agents=agents ecriture=ecriture version=version/>
                    <Accidents noms=noms agents=agents ecriture=ecriture version=version/>
                    <Export noms=noms ecriture=ecriture/>
                }.into_any()
            }
        }}
    }
}

type Noms = StoredValue<HashMap<Uuid, String>>;
type Agents = StoredValue<Vec<(String, String)>>;

#[component]
fn Habilitations(
    noms: Noms,
    agents: Agents,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rhs_habilitations().await }
    });
    let agent = RwSignal::new(String::new());
    let genre = RwSignal::new("electrique".to_string());
    let le = RwSignal::new(aujourdhui().to_string());
    let fin = RwSignal::new(String::new());
    let envoyer = move || {
        let Ok(a) = agent.get_untracked().parse::<Uuid>() else {
            return refuser(ecriture, "Choisissez l'agent.");
        };
        let Some(d) = date_saisie(le) else {
            return refuser(ecriture, "Indiquez la date d'obtention.");
        };
        let f = fin.get_untracked();
        let f_lue = lire_date(&f);
        if !f.is_empty() && f_lue.is_none() {
            return refuser(ecriture, "Date de validité invalide.");
        }
        let g = genre.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .rhs_declarer_habilitation(a, &g, d, f_lue)
                .await?;
            Ok("Habilitation enregistrée.".to_string())
        });
    };
    view! {
        <section class="rhe-section" aria-labelledby="co-hab">
            <h2 id="co-hab" class="vs-section-titre">"Habilitations"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des habilitations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune habilitation"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|h| view! {
                            <li class="rhe-ligne">
                                <strong>{noms.with_value(|n| nom_de(n, h.agent_id))}</strong>
                                <span>{libelle(&HABILITATIONS, &h.type_habilitation)}</span>
                                <span>{h.valide_jusqu_au.map(|d| format!("valide jusqu'au {}", date(d))).unwrap_or_else(|| "sans échéance".to_string())}</span>
                                {h.expiree.then(|| view! { <Badge libelle="Expirée" ton=TonEtat::Mal/> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                <div class="rhe-grille">
                    <Selection id="hab-agent" libelle="Agent" valeur=agent options={agents.get_value()}/>
                    <Selection id="hab-type" libelle="Habilitation" valeur=genre options={options(&HABILITATIONS)}/>
                    <ChampTexte id="hab-le" libelle="Obtenue le" genre="date" valeur=le/>
                    <ChampTexte id="hab-fin" libelle="Valide jusqu'au (facultatif)" genre="date" valeur=fin/>
                </div>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'habilitation"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Equipements(
    noms: Noms,
    agents: Agents,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rhs_epi().await }
    });
    let agent = RwSignal::new(String::new());
    let categorie = RwSignal::new("chaussures".to_string());
    let le = RwSignal::new(aujourdhui().to_string());
    let renouveler = RwSignal::new(String::new());
    let envoyer = move || {
        let Ok(a) = agent.get_untracked().parse::<Uuid>() else {
            return refuser(ecriture, "Choisissez l'agent.");
        };
        let Some(d) = date_saisie(le) else {
            return refuser(ecriture, "Indiquez la date de remise.");
        };
        let r = renouveler.get_untracked();
        let r_lue = lire_date(&r);
        if !r.is_empty() && r_lue.is_none() {
            return refuser(ecriture, "Date de renouvellement invalide.");
        }
        let c = categorie.get_untracked();
        ecriture.lancer(async move {
            session::client().rhs_remettre_epi(a, &c, d, r_lue).await?;
            Ok("Remise enregistrée.".to_string())
        });
    };
    view! {
        <section class="rhe-section" aria-labelledby="co-epi">
            <h2 id="co-epi" class="vs-section-titre">"Équipements de protection"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des équipements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune remise"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|p| view! {
                            <li class="rhe-ligne">
                                <strong>{noms.with_value(|n| nom_de(n, p.agent_id))}</strong>
                                <span>{format!("{}, remis le {}", libelle(&EPI, &p.categorie), date(p.remis_le))}</span>
                                {p.a_renouveler.then(|| view! { <Badge libelle="À renouveler" ton=TonEtat::Avertissement/> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                <div class="rhe-grille">
                    <Selection id="epi-agent" libelle="Agent" valeur=agent options={agents.get_value()}/>
                    <Selection id="epi-categorie" libelle="Équipement" valeur=categorie options={options(&EPI)}/>
                    <ChampTexte id="epi-le" libelle="Remis le" genre="date" valeur=le/>
                    <ChampTexte id="epi-renouveler" libelle="À renouveler le (facultatif)" genre="date" valeur=renouveler/>
                </div>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer la remise"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Accidents(
    noms: Noms,
    agents: Agents,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rhs_accidents_service().await }
    });
    let agent = RwSignal::new(String::new());
    let le = RwSignal::new(aujourdhui().to_string());
    let lieu = RwSignal::new("etablissement".to_string());
    let categorie = RwSignal::new("chute".to_string());
    let envoyer = move || {
        let Ok(a) = agent.get_untracked().parse::<Uuid>() else {
            return refuser(ecriture, "Choisissez l'agent.");
        };
        let Some(d) = date_saisie(le) else {
            return refuser(ecriture, "Indiquez la date de l'accident.");
        };
        let (l, c) = (lieu.get_untracked(), categorie.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .rhs_declarer_accident_service(a, d, &l, &c)
                .await?;
            Ok("Accident enregistré.".to_string())
        });
    };
    view! {
        <section class="rhe-section" aria-labelledby="co-acc">
            <h2 id="co-acc" class="vs-section-titre">"Accidents de service"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des accidents…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun accident enregistré"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|a| {
                            let id = a.id;
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{noms.with_value(|n| nom_de(n, a.agent_id))}</strong>
                                    <span>{format!("{} du {}, {}", libelle(&CATEGORIES_ACCIDENT, &a.categorie), date(a.survenu_le), libelle(&LIEUX, &a.lieu))}</span>
                                    {match a.transmis_collectivite_le {
                                        Some(d) => view! { <span class="texte-attenue">{format!("Transmis le {}", date(d))}</span> }.into_any(),
                                        None => view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().rhs_transmettre_accident(id).await?;
                                                    Ok("Transmission notée.".to_string())
                                                });
                                            })>"Noter comme transmis aujourd'hui"</Bouton>
                                        }.into_any(),
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form class="rhe-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
                <div class="rhe-grille">
                    <Selection id="acc-agent" libelle="Agent" valeur=agent options={agents.get_value()}/>
                    <ChampTexte id="acc-le" libelle="Survenu le" genre="date" valeur=le/>
                    <Selection id="acc-lieu" libelle="Lieu" valeur=lieu options={options(&LIEUX)}/>
                    <Selection id="acc-categorie" libelle="Catégorie" valeur=categorie options={options(&CATEGORIES_ACCIDENT)}/>
                </div>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer l'accident"</Bouton>
            </form>
        </section>
    }
}

/// Lecture journalisée : à la demande seulement. Le fichier porte les noms plutôt que les identifiants.
#[component]
fn Export(noms: Noms, ecriture: Ecriture) -> impl IntoView {
    let mois = RwSignal::new(aujourdhui().format("%Y-%m").to_string());
    view! {
        <section class="rhe-section" aria-labelledby="co-export">
            <h2 id="co-export" class="vs-section-titre">"Absences à transmettre à la collectivité"</h2>
            <p class="texte-attenue">"Natures codées, jamais médicales. L'export est enregistré."</p>
            <div class="rhe-actions">
                <ChampTexte id="ex-mois" libelle="Mois" genre="month" valeur=mois/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some(m) = lire_mois(&mois.get_untracked()) else {
                        return refuser(ecriture, "Indiquez le mois.");
                    };
                    ecriture.lancer(async move {
                        let r = session::client().rhs_export_collectivite(m).await?;
                        let n = r.lignes.len();
                        let lignes: Vec<Vec<String>> = r.lignes.iter().map(|l| vec![
                            noms.with_value(|x| nom_de(x, l.agent_id)),
                            l.nature_code.replace('_', " "),
                            date(l.du),
                            date(l.au),
                        ]).collect();
                        exporter(ecriture, &format!("absences-collectivite-{}.csv", m.format("%Y-%m")), &csv(&["Agent", "Nature", "Du", "Au"], &lignes));
                        Ok(format!("Export du mois : {n} ligne(s)."))
                    });
                })>"Exporter (CSV)"</Bouton>
            </div>
        </section>
    }
}
