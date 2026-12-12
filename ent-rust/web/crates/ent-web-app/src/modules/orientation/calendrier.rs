//! Calendrier daté et sourcé : dix-huit dates nationales et académiques (R-OR2), chacune avec sa source.

use chrono::NaiveDate;
use ent_web_api::DateCalendrierOri;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::date_fr;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Calendrier(annee: Uuid, autres: Vec<(String, String)>) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().ori_calendrier(annee).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let source_reprise = RwSignal::new(autres.first().map(|(v, _)| v.clone()).unwrap_or_default());
    let a_des_autres = !autres.is_empty();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-cal">
            <h2 id="ori-cal" class="vs-section-titre">"Dates de l'année"</h2>
            <Alerte niveau=Niveau::Info titre="Chaque date porte sa source. Une date reprise ou non relue reste « à vérifier » : le calendrier national change chaque année."/>
            {a_des_autres.then(|| view! {
                <div class="fgc-formulaire">
                    <Selection id="ori-cal-source" libelle="Reprendre depuis l'année" valeur=source_reprise options=autres.clone()/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Ok(depuis) = source_reprise.get_untracked().parse::<Uuid>() else { return };
                            ecriture.lancer(async move {
                                session::client().ori_reprendre_calendrier(annee, depuis).await?;
                                Ok("Dates reprises, décalées d'un an et marquées à vérifier.".to_string())
                            });
                        })>"Reprendre les dates"</Bouton>
                    </div>
                </div>
            })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=6 libelle="Chargement du calendrier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <Dates annee=annee dates=l ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Dates(annee: Uuid, dates: Vec<DateCalendrierOri>, ecriture: Ecriture) -> impl IntoView {
    let mut groupe = String::new();
    let mut vues = Vec::new();
    for d in dates {
        if d.groupe != groupe {
            groupe = d.groupe.clone();
            vues.push(view! { <h3 class="vs-sous-titre">{d.groupe.clone()}</h3> }.into_any());
        }
        vues.push(view! { <Ligne annee=annee date=d ecriture=ecriture/> }.into_any());
    }
    vues.into_iter().collect_view()
}

#[component]
fn Ligne(annee: Uuid, date: DateCalendrierOri, ecriture: Ecriture) -> impl IntoView {
    let le = RwSignal::new(date.le.map(|d| d.to_string()).unwrap_or_default());
    let source = RwSignal::new(date.source.clone().unwrap_or_default());
    let a_verifier = RwSignal::new(date.a_verifier);
    let erreur = RwSignal::new(None::<String>);
    let nature = date.nature.clone();
    let pose = date.le.is_some();
    let nature_retrait = nature.clone();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = le.get_untracked().trim().parse::<NaiveDate>() else {
            erreur.set(Some("Date au format AAAA-MM-JJ.".to_string()));
            return;
        };
        erreur.set(None);
        let (s, v, n) = (
            source.get_untracked(),
            a_verifier.get_untracked(),
            nature.clone(),
        );
        ecriture.lancer(async move {
            session::client()
                .ori_poser_date(annee, &n, d, s.trim(), v)
                .await?;
            Ok("Date enregistrée.".to_string())
        });
    };
    let id = format!("ori-{}", date.nature);
    view! {
        <details>
            <summary>
                {date.libelle.clone()} " : "
                {date.le.map_or_else(|| "non fixée".to_string(), date_fr)} " "
                {if !pose { view! { <Badge libelle="À saisir" ton=TonEtat::Neutre/> }.into_any() }
                 else if date.a_verifier { view! { <Badge libelle="À vérifier" ton=TonEtat::Avertissement/> }.into_any() }
                 else { view! { <Badge libelle="Sourcée" ton=TonEtat::Ok/> }.into_any() }}
            </summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("{id}-le") libelle="Date" valeur=le aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id=format!("{id}-source") libelle="Source" valeur=source aide="Texte officiel, note de service ou page consultée." requis=true/>
                <Case id=format!("{id}-verif") libelle="À vérifier (source non relue)" coche=a_verifier/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                    {pose.then(|| {
                        let n = nature_retrait.clone();
                        view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let n = n.clone();
                                ecriture.lancer(async move {
                                    session::client().ori_retirer_date(annee, &n).await?;
                                    Ok("Date retirée.".to_string())
                                });
                            })>"Retirer la date"</Bouton>
                        }
                    })}
                </div>
            </form>
        </details>
    }
}
