//! Simulateur d'effectifs et de moyens : `/web/pilotage/simulateur` (`pilotage.lire`, écriture avec
//! `pilotage.parametrer`). Le calcul, les droits sur l'argent et le figement du départ sont ceux du serveur.
//! Aucun nom d'élève ni de professeur.

mod comparaison;
mod hypotheses;
pub mod modele;
mod resultat;

use ent_types::simulateur::{CreerScenarioBody, SimScenarioResume};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageSimulateur() -> impl IntoView {
    let ctx = session::use_session();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Simulateur d'effectifs et de moyens"/>
        <EnTetePage
            surtitre="Pilotage".to_string()
            titre="Simulateur d'effectifs et de moyens".to_string()
            sous_titre="Trois à cinq ans, par niveau : élèves, divisions, heures.".to_string()
        />
        <Alerte niveau=Niveau::Info titre="Projection à partir de vos hypothèses, pas une prévision"/>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().a_etablissement("pilotage.lire") => {
                view! { <AccesRefuse message="Le simulateur est réservé à qui pilote l'établissement."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Scenarios/> }.into_any(),
        }}
    }
}

#[component]
fn Scenarios() -> impl IntoView {
    let choisi = RwSignal::new(None::<Uuid>);
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async move { session::client().simulateur_scenarios().await }
    });
    let changer = Callback::new(move |id: Option<Uuid>| {
        choisi.set(id);
        version.update(|v| *v += 1);
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des scénarios…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Choix liste=l choisi=choisi changer=changer/> }.into_any(),
        }}
    }
}

#[component]
fn Choix(
    liste: Vec<SimScenarioResume>,
    choisi: RwSignal<Option<Uuid>>,
    changer: Callback<Option<Uuid>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecrit = Signal::derive(move || moteur.get().a_etablissement("pilotage.parametrer"));
    // Le scénario choisi, sinon la référence, sinon le premier.
    let courant = choisi
        .get_untracked()
        .filter(|c| liste.iter().any(|s| s.id == *c))
        .or_else(|| {
            liste
                .iter()
                .find(|s| s.reference && !s.archive)
                .or_else(|| liste.iter().find(|s| !s.archive))
                .map(|s| s.id)
        });
    let selection = RwSignal::new(courant.map(|c| c.to_string()).unwrap_or_default());
    Effect::new(move |_| {
        let id = selection.get().parse::<Uuid>().ok();
        if choisi.get_untracked() != id {
            choisi.set(id);
        }
    });
    let options: Vec<(String, String)> = liste
        .iter()
        .map(|s| {
            let marque = if s.archive {
                " (archivé)"
            } else if s.reference {
                " (référence)"
            } else {
                ""
            };
            (
                s.id.to_string(),
                format!("{} · départ {}{marque}", s.libelle, s.annee_libelle),
            )
        })
        .collect();
    let vide = options.is_empty();
    let resumes = StoredValue::new(liste);
    view! {
        {if vide {
            view! { <EtatVide titre="Aucun scénario" message="Commencez par « Si rien ne change », puis faites varier les hypothèses."/> }.into_any()
        } else {
            view! { <Selection id="sim-scenario" libelle="Scénario" valeur=selection options=options/> }.into_any()
        }}
        {move || ecrit.get().then(|| view! { <Creation premier=vide changer=changer/> })}
        {move || choisi.get().map(|id| view! { <resultat::Scenario id=id changer=changer/> })}
        {(resumes.with_value(Vec::len) > 1).then(|| view! { <comparaison::Comparer liste=resumes.get_value()/> })}
    }
}

#[component]
fn Creation(premier: bool, changer: Callback<Option<Uuid>>) -> impl IntoView {
    let libelle = RwSignal::new(if premier {
        "Si rien ne change".to_string()
    } else {
        String::new()
    });
    let horizon = RwSignal::new("5".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let creer = move |_| {
        let b = CreerScenarioBody {
            libelle: libelle.get_untracked().trim().to_string(),
            annee_id: None,
            horizon: horizon.get_untracked().parse().ok(),
        };
        ecriture.lancer(async move {
            let s = session::client().simulateur_creer(&b).await?;
            changer.run(Some(s.resume.id));
            Ok("Scénario créé.".to_string())
        });
    };
    view! {
        <details open=premier>
            <summary>"Nouveau scénario"</summary>
            <ChampTexte id="sim-nom" libelle="Nom du scénario" valeur=libelle/>
            <Selection id="sim-horizon" libelle="Horizon" valeur=horizon
                options=vec![
                    ("3".to_string(), "3 ans".to_string()),
                    ("4".to_string(), "4 ans".to_string()),
                    ("5".to_string(), "5 ans".to_string()),
                ]/>
            <div class="ui-barre-action">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Créer à partir de l'année courante"</Bouton>
            </div>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}
