//! Réglage « Traduire les messages des familles » (I-015) : case, langues, contrat, analyse d'impact et conditions
//! manquantes en clair. Coupé par défaut : le serveur refuse tant qu'une condition manque.

use ent_types::traduction::{ReglageTraductionBody, ReglageTraductionDto, LANGUES_TRADUCTION};
use ent_web_api::ia_types::ReglerFournisseurIaBody;
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Squelette, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn SectionTraduction() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().reglage_traduction().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    view! {
        <section class="classe-section ia-section" aria-labelledby="ia-traduction">
            <h2 id="ia-traduction">"Traduire les messages des familles"</h2>
            <p>"Aide à la lecture : le message d'origine fait foi et reste visible. Jamais un document, un mot à signer, ni un message qui parle de santé."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match reglage.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la traduction…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/>
                }.into_any(),
                Some(Ok(r)) => view! { <Formulaire r=r ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Formulaire(r: ReglageTraductionDto, ecriture: Ecriture) -> impl IntoView {
    let actif = RwSignal::new(r.actif);
    let automatique = RwSignal::new(r.automatique);
    let non_latin = RwSignal::new(r.non_latin);
    let langues = StoredValue::new(
        LANGUES_TRADUCTION
            .iter()
            .filter(|(c, _)| *c != "fr")
            .map(|(c, n)| {
                (
                    (*c).to_string(),
                    (*n).to_string(),
                    RwSignal::new(r.langues.iter().any(|l| l == c)),
                )
            })
            .collect::<Vec<_>>(),
    );
    let contrat = RwSignal::new(String::new());
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let enregistrer = move |_| {
        let b = ReglageTraductionBody {
            actif: actif.get_untracked(),
            automatique: automatique.get_untracked(),
            non_latin: non_latin.get_untracked(),
            langues: langues.with_value(|l| {
                l.iter()
                    .filter(|(_, _, s)| s.get_untracked())
                    .map(|(c, _, _)| c.clone())
                    .collect()
            }),
        };
        ecriture.lancer(async move {
            session::client()
                .regler_traduction(&b)
                .await
                .map(|_| "Réglage enregistré.".to_string())
        });
    };
    let enregistrer_contrat = move |_| {
        let b = ReglerFournisseurIaBody {
            actif: true,
            reference_contrat: Some(contrat.get_untracked().trim().to_string()),
        };
        ecriture.lancer(async move {
            session::client()
                .ia_regler_fournisseur(&b)
                .await
                .map(|_| "Contrat enregistré.".to_string())
        });
    };
    let attester = move |oui: bool| {
        ecriture.lancer(async move {
            session::client().attester_aipd(oui).await.map(|_| {
                if oui {
                    "Analyse d'impact attestée."
                } else {
                    "Attestation retirée."
                }
                .to_string()
            })
        });
    };
    let manques = r.manques.clone();
    let signalees = r.signalees;
    view! {
        {if manques.is_empty() {
            view! { <Alerte niveau=Niveau::Info titre="Toutes les conditions sont réunies.".to_string()/> }.into_any()
        } else {
            view! {
                <Alerte niveau=Niveau::Avertissement titre="Rien ne part tant qu'il manque :">
                    <ul>{manques.into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
                </Alerte>
            }.into_any()
        }}
        {(signalees > 0).then(|| view! { <p>{format!("Traductions signalées fausses : {signalees}.")}</p> })}
        <Case id="trad-actif" libelle="Traduire les messages des familles" coche=actif desactive=occupe/>
        <Case id="trad-auto" libelle="Traduire d'office les 5 derniers messages à l'ouverture d'un fil" coche=automatique desactive=occupe/>
        <Case id="trad-non-latin" libelle="Traduire aussi les réponses en écriture non latine (les noms n'y sont pas masqués)" coche=non_latin desactive=occupe/>
        <fieldset class="qualite-choix">
            <legend>"Langues proposées"</legend>
            {langues
                .get_value()
                .into_iter()
                .map(|(c, n, s)| view! { <Case id=format!("trad-langue-{c}") libelle=n coche=s desactive=occupe/> })
                .collect_view()}
        </fieldset>
        <Bouton variante=Variante::Primaire en_cours=occupe on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
        <ChampTexte id="trad-contrat" libelle="Référence du contrat signé avec le fournisseur" valeur=contrat
            aide="Sans réutilisation des données, hébergement européen. Le fournisseur doit être branché." desactive=occupe/>
        // Une référence vide effacerait celle qui est enregistrée, que l'écran ne montre pas.
        <Bouton variante=Variante::Secondaire en_cours=occupe
            desactive=Signal::derive(move || contrat.get().trim().is_empty())
            on_click=Callback::new(enregistrer_contrat)>"Enregistrer le contrat"</Bouton>
        <p>"L'analyse d'impact est attestée par la personne chargée de la protection des données."</p>
        <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| attester(true))>"J'atteste que l'analyse d'impact est faite"</Bouton>
        <Bouton variante=Variante::Discret en_cours=occupe on_click=Callback::new(move |_| attester(false))>"Retirer l'attestation"</Bouton>
    }
}
