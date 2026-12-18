//! **Rentrée de l'internat** (socle 41, lot I8) : capacité réelle des lits à une date et tableau de rentrée de l'année
//! (qui est logé, qui est à reconduire, qui attend son installation). Page `/web/internat/rentree`, lecture seule.
//!
//! Routes d'`ent-api` utilisées, inchangées : `/internat/rentree/capacite`, `/internat/rentree/tableau`, et l'année
//! par `/referentiel/annees-statut`. La répartition, les reconductions et la clôture d'année restent à d'autres écrans :
//! ce sont des gestes lourds qui demandent une confirmation propre.

use chrono::NaiveDate;
use ent_web_ui::{Badge, EnTetePage, LienBouton, Selection, Squelette, Statistique, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

use super::modele_demandes::{
    etat_rentree, libelle_unite, nom_eleve, resume_capacite, ton_capacite,
};

#[component]
pub fn PageRentreeInternat() -> impl IntoView {
    let jour = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| jour.set(Some(aujourdhui())));
    view! {
        <Title text="Internat : rentrée"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Rentrée de l'internat".to_string()
            sous_titre="Les lits disponibles et l'état de chaque interne : logé, à reconduire, installation à réserver.".to_string()
        />
        <p>
            <LienBouton href="/web/internat/rentree/gestes".to_string() variante=Variante::Secondaire>
                "Reconduire, répartir, clore l'année"
            </LienBouton>
        </p>
        {move || match jour.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(j) => view! { <BlocCapacite jour=j/> <BlocTableau/> }.into_any(),
        }}
    }
}

#[component]
fn BlocCapacite(jour: NaiveDate) -> impl IntoView {
    let r =
        LocalResource::new(move || async move { session::client().internat_capacite(jour).await });
    view! {
        <section class="classe-section" aria-labelledby="re-cap">
            <h2 id="re-cap">"Capacité des lits"</h2>
            <p class="texte-attenue">{format!("Au {}", date_longue(jour))}</p>
            {move || match r.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la capacité…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
                Some(Ok(c)) if c.unites.is_empty() => view! { <p class="texte-attenue">"Aucun lit n'est déclaré."</p> }.into_any(),
                Some(Ok(c)) => view! {
                    <ul class="ui-liste">
                        {c.unites.into_iter().map(|u| {
                            let ton = ton_capacite(&u);
                            let resume = resume_capacite(&u);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{libelle_unite(&u.unite)}</span>
                                        <span class="ui-liste__detail"><Badge libelle=resume ton=ton/></span>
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
fn BlocTableau() -> impl IntoView {
    let annees = LocalResource::new(move || async move { session::client().annees_statut().await });
    view! {
        <section class="classe-section" aria-labelledby="re-tab">
            <h2 id="re-tab">"Tableau de rentrée"</h2>
            {move || match annees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune année scolaire n'est déclarée."</p> }.into_any(),
                Some(Ok(l)) => {
                    let defaut = l.iter().find(|a| a.courante).or(l.first()).map(|a| a.id.to_string()).unwrap_or_default();
                    let choix = RwSignal::new(defaut);
                    let options: Vec<(String, String)> = l.iter().map(|a| (a.id.to_string(), a.libelle.clone())).collect();
                    view! {
                        <Selection id="re-annee" libelle="Année" valeur=choix options=options/>
                        {move || match Uuid::parse_str(&choix.get()) {
                            Ok(id) => view! { <TableauAnnee annee_id=id/> }.into_any(),
                            Err(_) => view! { <p class="texte-attenue">"Choisissez une année."</p> }.into_any(),
                        }}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn TableauAnnee(annee_id: Uuid) -> impl IntoView {
    let r = LocalResource::new(move || async move {
        session::client().internat_tableau_rentree(annee_id).await
    });
    view! {
        {move || match r.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du tableau…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| r.refetch())/> }.into_any(),
            Some(Ok(t)) => {
                let (internes, loges, a_reconduire, installations) = (t.internes, t.loges, t.a_reconduire, t.installations_reservees);
                view! {
                    <p class="texte-attenue">{format!("Rentrée du {}", date_longue(t.rentree))}</p>
                    <div class="ui-grille-stats">
                        <Statistique libelle="Internes" valeur=Signal::derive(move || internes.to_string())/>
                        <Statistique libelle="Logés" valeur=Signal::derive(move || loges.to_string())/>
                        <Statistique libelle="À reconduire" valeur=Signal::derive(move || a_reconduire.to_string())/>
                        <Statistique libelle="Installations réservées" valeur=Signal::derive(move || installations.to_string())/>
                    </div>
                    <ul class="ui-liste">
                        {t.lignes.into_iter().map(|l| {
                            let (etat, ton) = etat_rentree(&l);
                            let lieu = match (&l.chambre_code, l.lit_numero) {
                                (Some(c), Some(n)) => format!("Chambre {c}, lit {n}"),
                                (Some(c), None) => format!("Chambre {c}"),
                                _ => "Sans chambre".to_string(),
                            };
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom_eleve(&l.prenom, &l.nom, false)}</span>
                                        <span class="ui-liste__detail">{lieu}</span>
                                        <span class="ui-liste__detail"><Badge libelle=etat ton=ton/></span>
                                        {l.reinscrit.then(|| view! { <span class="ui-liste__detail">"Interne l'an dernier"</span> })}
                                        <span class="ui-liste__detail">{format!("{} vœu(x)", l.voeux)}</span>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}
