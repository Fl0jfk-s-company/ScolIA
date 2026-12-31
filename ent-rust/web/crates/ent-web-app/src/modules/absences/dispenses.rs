//! AS8 : la famille (et l'élève majeur) voit les dispenses de présence et en demande une. La demande ne dispense de rien
//! tant que la vie scolaire n'a pas décidé ; le serveur décide des droits.

use chrono::NaiveDate;
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn jj(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn etat_demande(e: &str) -> &'static str {
    match e {
        "en_attente" => "en attente de décision",
        "accordee" => "accordée",
        "refusee" => "refusée",
        _ => "close",
    }
}

#[component]
pub fn SectionDispenses(eleve_id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        version.track();
        async move {
            let c = session::client();
            let dispenses = c.dispenses_presence_famille(eleve_id).await?;
            let demandes = c.demandes_dispense_presence(Some(eleve_id)).await?;
            let cibles = c.dispenses_cibles(eleve_id).await?;
            Ok::<_, ent_web_api::ApiError>((dispenses, demandes, cibles))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <section class="abs-section" aria-labelledby="abs-disp">
            <h2 id="abs-disp" class="vs-section-titre">"Dispenses de présence"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des dispenses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((dispenses, demandes, cibles))) => {
                    let cibles = StoredValue::new(cibles);
                    view! {
                        <ul class="jvs-liste">
                            {dispenses.into_iter().map(|d| {
                                let presence = if d.presence_requise { "présent, dispensé de pratique" } else { "n'a pas à venir" };
                                view! { <li class="jvs-ligne">{format!("{} du {} au {} : {presence}", d.cible.unwrap_or_default(), jj(d.debut), jj(d.fin))}</li> }
                            }).collect_view()}
                            {demandes.into_iter().map(|d| view! {
                                <li class="jvs-ligne">{format!("Demande {} du {} au {} : {}", d.cible.unwrap_or_default(), jj(d.debut), jj(d.fin), etat_demande(&d.etat))}</li>
                            }).collect_view()}
                        </ul>
                        <Demander eleve_id=eleve_id cibles=cibles ecriture=ecriture/>
                    }.into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Demander(
    eleve_id: Uuid,
    cibles: StoredValue<Vec<ent_web_api::CibleDispensePresence>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let choix = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let intitule = RwSignal::new(String::new());
    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(cibles.with_value(|c| {
            c.iter()
                .map(|x| (x.id.to_string(), x.libelle.clone()))
                .collect::<Vec<_>>()
        }))
        .collect();
    let envoyer = move |_| {
        let cible = Uuid::parse_str(&choix.get_untracked())
            .ok()
            .and_then(|id| cibles.with_value(|c| c.iter().find(|x| x.id == id).cloned()));
        let (Some(cible), Ok(debut), Ok(fin)) = (
            cible,
            NaiveDate::parse_from_str(&du.get_untracked(), "%Y-%m-%d"),
            NaiveDate::parse_from_str(&au.get_untracked(), "%Y-%m-%d"),
        ) else {
            ecriture.erreur.set(Some(
                "Choisissez la matière ou le cours et les deux dates.".into(),
            ));
            return;
        };
        let texte = intitule.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            let texte = (!texte.is_empty()).then_some(texte);
            session::client()
                .dispense_presence_demander(eleve_id, &cible, debut, fin, texte.as_deref())
                .await
                .map(|_| "Demande envoyée à la vie scolaire.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Demander une dispense"</summary>
            <Selection id="abs-disp-cible".to_string() libelle="Matière ou cours".to_string() valeur=choix options=options/>
            <ChampTexte id="abs-disp-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="abs-disp-au" libelle="Au" valeur=au genre="date"/>
            <ChampTexte id="abs-disp-intitule" libelle="Précision (80 caractères, sans information médicale)" valeur=intitule/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Envoyer la demande"</Bouton>
        </details>
    }
}
