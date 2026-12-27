//! Tableau de l'école (socle 50) : appels du jour par classe et élèves dont les absences sans motif légitime
//! atteignent le seuil. Droits et portée « ma classe » : serveur.

use chrono::NaiveDate;
use ent_web_api::TableauEcolesApi;
use ent_web_ui::{Badge, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele_tableau::{libelle_etat, resume_retards, ton_etat};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::{APPEL_ECOLE, MOT_CLASSE, PHOTOS_CLASSE};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageTableauEcole() -> impl IntoView {
    let jour = RwSignal::new(aujourdhui().to_string());
    let tableau = LocalResource::new(move || {
        let j = NaiveDate::parse_from_str(&jour.get(), "%Y-%m-%d").unwrap_or_else(|_| aujourdhui());
        async move { session::client().tableau_ecoles(j).await }
    });
    view! {
        <Title text="Tableau de l'école"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Tableau de l'école".to_string()
            sous_titre="Les appels du jour par classe et les élèves au seuil d'absences.".to_string()
        />
        <div class="ui-barre-filtres">
            <ChampTexte id="tb-jour" libelle="Jour" valeur=jour genre="date"/>
        </div>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du tableau…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) if t.ecoles.is_empty() => view! { <EtatVide titre="Aucune école" message="Aucun site de l'établissement n'est déclaré comme école."/> }.into_any(),
            Some(Ok(t)) => view! { <Ecoles tableau=t/> }.into_any(),
        }}
    }
}

#[component]
fn Ecoles(tableau: TableauEcolesApi) -> impl IntoView {
    tableau
        .ecoles
        .into_iter()
        .map(|e| {
            let retards = resume_retards(&e.classes);
            view! {
                <section class="ui-carte">
                    <h2 class="ui-titre-section">{e.nom.clone()}</h2>
                    {match &e.sans_classe {
                        Some(motif) => view! { <p><Badge libelle=motif.clone() ton=TonEtat::Neutre/></p> }.into_any(),
                        None => view! { <p>{retards}</p> }.into_any(),
                    }}
                    <div class="ui-tableau-cadre">
                        <table class="ui-tableau">
                            <caption class="texte-attenue">"Appels du jour et effectif, par classe"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Classe"</th>
                                    <th scope="col">"Élèves"</th>
                                    <th scope="col">"Matin"</th>
                                    <th scope="col">"Après-midi"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {e.classes.iter().map(|c| view! {
                                    <tr>
                                        <th scope="row">{c.libelle.clone()}</th>
                                        <td>{c.effectif}</td>
                                        <td><Badge libelle=libelle_etat(&c.matin) ton=ton_etat(&c.matin)/></td>
                                        <td><Badge libelle=libelle_etat(&c.apres_midi) ton=ton_etat(&c.apres_midi)/></td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                    <p>
                        <a href=APPEL_ECOLE>"Faire ou reprendre un appel"</a>
                        " · "<a href=MOT_CLASSE>"Mot aux familles d'une classe"</a>
                        " · "<a href=PHOTOS_CLASSE>"Photos de classe"</a>
                    </p>
                    <h3>{format!("Au seuil de {} demi-journées (du {} au {})", e.seuil, e.periode_du.format("%d/%m"), e.periode_au.format("%d/%m/%Y"))}</h3>
                    {if e.alertes.is_empty() {
                        view! { <p>"Aucun élève n'atteint le seuil."</p> }.into_any()
                    } else {
                        view! {
                            <ul>
                                {e.alertes.iter().map(|a| view! {
                                    <li>{format!("{} {} ({}) : {} demi-journées sans motif légitime", a.nom.to_uppercase(), a.prenom, a.classe, a.demi_journees)}</li>
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </section>
            }
        })
        .collect_view()
}
