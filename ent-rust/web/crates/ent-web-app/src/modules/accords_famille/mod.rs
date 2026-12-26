//! Autorisations à signer (socle 18), côté famille et élève : `/web/autorisations`. Dont l'autorisation annuelle de
//! sortie d'internat, sans laquelle aucune sortie ne peut être demandée.

mod modele;
pub mod reglages;
pub mod suivi;

use ent_web_api::{AccordsDuSujet, ApiError, MonAccordFamille};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, Confirmation, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{choix_initial, decisions, etat};

#[component]
pub fn PageAutorisationsFamille() -> impl IntoView {
    let liste: LocalResource<Result<Vec<AccordsDuSujet>, ApiError>> =
        LocalResource::new(|| async { session::client().mes_accords().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Autorisations à signer"/>
        <EnTetePage titre="Autorisations à signer".to_string()
            sous_titre="Votre réponse reste la vôtre : l'autre responsable ne la voit pas.".to_string()/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des autorisations…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet écran est réservé aux familles et aux élèves."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let sujets: Vec<_> = l.into_iter().filter(|s| !s.accords.is_empty()).collect();
                if sujets.is_empty() {
                    view! { <EtatVide titre="Aucune autorisation" message="L'établissement ne vous en demande aucune pour le moment."/> }.into_any()
                } else {
                    sujets.into_iter().map(|s| view! {
                        <section class="pile">
                            <h2 class="vs-section-titre">{if s.eleve_id.is_some() { s.prenom.clone() } else { "Pour moi".to_string() }}</h2>
                            {s.accords.into_iter().map(|a| view! { <CarteAccord eleve_id=s.eleve_id accord=a ecriture=ecriture/> }).collect_view()}
                        </section>
                    }).collect_view().into_any()
                }
            }
        }}
    }
}

#[component]
fn CarteAccord(
    eleve_id: Option<Uuid>,
    accord: MonAccordFamille,
    ecriture: Ecriture,
) -> impl IntoView {
    let base = format!(
        "accord-{}-{}",
        eleve_id.map_or_else(|| "moi".to_string(), |e| e.simple().to_string()),
        accord.objet_code
    );
    let choix: Vec<RwSignal<String>> = accord
        .usages
        .iter()
        .map(|u| RwSignal::new(choix_initial(u.ma_decision, u.a_renouveler).to_string()))
        .collect();
    let ouvert = RwSignal::new(false);
    let manque = RwSignal::new(false);
    let lus = {
        let choix = choix.clone();
        move || choix.iter().map(|c| c.get_untracked()).collect::<Vec<_>>()
    };
    let a_envoyer = {
        let accord = accord.clone();
        let lus = lus.clone();
        move || decisions(&accord, &lus())
    };
    let verifier = {
        let a_envoyer = a_envoyer.clone();
        move |_| {
            let ok = a_envoyer().is_some();
            manque.set(!ok);
            ouvert.set(ok);
        }
    };
    let enregistrer = {
        let code = accord.objet_code.clone();
        Callback::new(move |_| {
            let Some(usages) = a_envoyer() else {
                return;
            };
            let code = code.clone();
            ecriture.lancer(async move {
                session::client()
                    .decider_accord(&code, eleve_id, &usages)
                    .await?;
                Ok("Votre réponse est enregistrée.".to_string())
            });
        })
    };
    let statut = etat(&accord);
    let ton = if statut == "Répondu" {
        TonEtat::Ok
    } else {
        TonEtat::Avertissement
    };
    let champs = accord
        .usages
        .iter()
        .zip(choix)
        .enumerate()
        .map(|(i, (u, valeur))| {
            let options = vec![
                (String::new(), "Choisir…".to_string()),
                ("oui".to_string(), "J'autorise".to_string()),
                ("non".to_string(), "Je refuse".to_string()),
            ];
            view! { <Selection id=format!("{base}-{i}") libelle=u.libelle.clone() valeur=valeur options=options requis=true/> }
        })
        .collect_view();
    view! {
        <article class="pile carte">
            <h3>{accord.libelle.clone()}</h3>
            <p><Badge libelle=statut ton=ton/></p>
            {(!accord.texte.is_empty()).then(|| view! { <p class="msg__corps">{accord.texte.clone()}</p> })}
            {champs}
            {move || manque.get().then(|| view! { <p class="ui-champ__erreur" role="alert">"Répondez à chaque ligne."</p> })}
            <div class="abs-carte__actions">
                <Bouton on_click=Callback::new(verifier)>"Signer ma réponse"</Bouton>
            </div>
            <Confirmation ouvert=ouvert id=format!("{base}-confirmer") titre="Signer votre réponse ?"
                message="Elle est datée et conservée. Vous pourrez la changer ici."
                libelle_confirmer="Signer" libelle_annuler="Relire" on_confirmer=enregistrer/>
        </article>
    }
}
