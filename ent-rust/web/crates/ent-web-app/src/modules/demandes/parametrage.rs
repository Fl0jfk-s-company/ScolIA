//! Réglage des démarches ouvertes (RH, secrétariat, services) et de leurs destinataires : `/web/demandes/parametrage`.
//! Le serveur décide de tout (droit de paramétrage, confidentialité, journal).

use ent_types::demandes::{
    AjouterDestinataireBody, FileReglee, NatureReglee, ParametrageDemandes, ReglerNatureBody,
};
use ent_types::personnels::AgentResumeDto;
use ent_web_ui::{Bouton, Case, EnTetePage, Selection, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_public(code: &str) -> &'static str {
    match code {
        "personnel" => "Personnel",
        "responsable" => "Familles",
        "eleve_majeur" => "Élèves majeurs",
        "eleve_mineur" => "Élèves mineurs",
        _ => "Autre",
    }
}

#[component]
pub fn PageParametrageDemandes() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().demandes_parametrage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let ouvrir = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().demandes_ouvrir_conseillees().await?;
            Ok("Services créés et démarches ouvertes.".to_string())
        });
    });
    view! {
        <Title text="Démarches ouvertes"/>
        <EnTetePage
            titre="Démarches ouvertes".to_string()
            sous_titre="Ce que le personnel et les familles peuvent demander, et qui le reçoit.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <div class="ui-dialogue__actions">
            <Bouton en_cours=ecriture.en_cours on_click=ouvrir>"Ouvrir les démarches conseillées"</Bouton>
        </div>
        <p class="texte-attenue">
            "Crée les services habituels et ouvre chaque démarche jamais réglée. Vos choix déjà faits ne changent pas."
        </p>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement des démarches…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Reglages p=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Reglages(p: ParametrageDemandes, ecriture: Ecriture) -> impl IntoView {
    let files = p.files.clone();
    let annuaire =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    view! {
        <section class="classe-section" aria-labelledby="regl-demarches">
            <h2 id="regl-demarches">"Démarches"</h2>
            <ul class="ui-liste">
                {p.natures.into_iter().map(|n| view! { <LigneDemarche nature=n files=files.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
        </section>
        <section class="classe-section" aria-labelledby="regl-services">
            <h2 id="regl-services">"Services et destinataires"</h2>
            {p.files.is_empty().then(|| view! { <p class="texte-attenue">"Aucun service : ouvrez les démarches conseillées."</p> })}
            {move || {
                let agents = annuaire.get().and_then(Result::ok).unwrap_or_default();
                p.files.clone().into_iter().map(|f| view! { <Service file=f agents=agents.clone() ecriture=ecriture/> }).collect_view()
            }}
        </section>
    }
}

#[component]
fn LigneDemarche(
    nature: NatureReglee,
    files: Vec<FileReglee>,
    ecriture: Ecriture,
) -> impl IntoView {
    let code = nature.code.clone();
    let actif = RwSignal::new(nature.actif);
    let publics: Vec<(String, RwSignal<bool>)> = nature
        .publics_possibles
        .iter()
        .map(|p| {
            let coche = nature.publics.contains(p) || !nature.actif && nature.publics.is_empty();
            (p.clone(), RwSignal::new(coche))
        })
        .collect();
    let file = RwSignal::new(nature.file_code.clone());
    let options: Vec<(String, String)> = files
        .iter()
        .filter(|f| !nature.confidentielle || f.confidentielle)
        .map(|f| (f.code.clone(), f.libelle.clone()))
        .collect();
    let cases = publics
        .iter()
        .map(|(p, coche)| {
            view! { <Case id=format!("pub-{code}-{p}") libelle=libelle_public(p) coche=*coche/> }
        })
        .collect_view();
    let code_envoi = code.clone();
    let enregistrer = Callback::new(move |_| {
        let code = code_envoi.clone();
        let corps = ReglerNatureBody {
            actif: actif.get_untracked(),
            publics: publics
                .iter()
                .filter(|(_, c)| c.get_untracked())
                .map(|(p, _)| p.clone())
                .collect(),
            file_code: Some(file.get_untracked()).filter(|f| !f.is_empty()),
        };
        ecriture.lancer(async move {
            session::client()
                .demandes_regler_nature(&code, &corps)
                .await?;
            Ok("Démarche enregistrée.".to_string())
        });
    });
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nature.libelle.clone()}</span>
                <Case id=format!("actif-{code}") libelle="Ouverte" coche=actif/>
                <div>{cases}</div>
                {(!options.is_empty()).then(|| view! {
                    <Selection id=format!("file-{code}") libelle="Reçue par" valeur=file options=options/>
                })}
            </div>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                libelle_accessible=format!("Enregistrer : {}", nature.libelle) on_click=enregistrer>
                "Enregistrer"
            </Bouton>
        </li>
    }
}

#[component]
fn Service(file: FileReglee, agents: Vec<AgentResumeDto>, ecriture: Ecriture) -> impl IntoView {
    let id = file.id;
    let choisi = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Choisir une personne".to_string())];
    options.extend(
        agents
            .into_iter()
            .map(|a| (a.agent_id.to_string(), a.nom_affiche)),
    );
    let ajouter = Callback::new(move |_| {
        let Ok(agent_id) = Uuid::parse_str(&choisi.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .demandes_ajouter_destinataire(id, &AjouterDestinataireBody { agent_id })
                .await?;
            Ok("Destinataire ajouté.".to_string())
        });
    });
    view! {
        <article class="classe-section">
            <h3>{file.libelle.clone()}</h3>
            <ul class="ui-liste">
                {file.destinataires.into_iter().map(|d| {
                    let regle = d.regle_id;
                    let retirer = Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().demandes_retirer_destinataire(regle).await?;
                            Ok("Destinataire retiré.".to_string())
                        });
                    });
                    view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__principal">{d.libelle.clone()}</span>
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                libelle_accessible=format!("Retirer {}", d.libelle) on_click=retirer>
                                "Retirer"
                            </Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <Selection id=format!("ajout-{id}") libelle="Ajouter une personne" valeur=choisi options=options/>
            <Bouton variante=Variante::Secondaire on_click=ajouter>"Ajouter"</Bouton>
        </article>
    }
}
