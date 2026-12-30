//! Registre des faits graves que le chef d'établissement transmet à l'autorité académique (« Faits établissement »),
//! avec la trace de l'envoi. L'ENT ne transmet rien lui-même : il rappelle ce qui reste à envoyer.

use ent_types::prevention::{FaitGraveDto, NouveauFaitGraveBody, TransmissionFaitBody};
use ent_web_api::SourceFaitApi;
use ent_web_ui::{
    Badge, Bouton, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;

use super::modele::{date_fr, date_requise, libelle, options, CATEGORIES};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub(super) fn FaitsGraves() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().prevention_faits_graves().await }
    });
    let categorie = RwSignal::new("violence_physique".to_string());
    let date = RwSignal::new(String::new());
    let resume = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        resume.set(String::new());
        version.update(|v| *v += 1);
    }));
    let noter = move || {
        let date_faits = match date_requise(&date.get_untracked(), "la date des faits") {
            Ok(d) => d,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let b = NouveauFaitGraveBody {
            categorie: categorie.get_untracked(),
            date_faits,
            resume: resume.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().prevention_noter_fait(&b).await?;
            Ok("Fait noté : il reste à le transmettre.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="pv-faits">
            <h2 id="pv-faits" class="vs-section-titre">"Faits graves à transmettre"</h2>
            <p class="texte-attenue">"Transmettez sans délai chaque fait grave par l'application « Faits établissement » du ministère, puis notez ici la date et la référence."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun fait noté" message="Rien n'a été noté."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|f| view! { <CarteFait f=f version=version/> }).collect_view().into_any(),
            }}
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); noter(); }>
                <Selection id="pv-categorie" libelle="Nature du fait" valeur=categorie options=options(&CATEGORIES)/>
                <ChampTexte id="pv-date-faits" libelle="Date des faits (JJ/MM/AAAA)" valeur=date/>
                <ZoneTexte id="pv-resume" libelle="Résumé factuel, sans nom d'élève (1 000 caractères au plus)" valeur=resume/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Noter le fait"</Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
            <Sources version=version/>
            <TypesAVerifier version=version/>
        </section>
    }
}

/// Incidents et situations récents sans fait noté : rappel, avec création en un geste.
#[component]
fn Sources(version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().prevention_sources_faits().await }
    });
    view! {
        {move || match liste.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <h3>"À vérifier : incidents et situations récents"</h3>
                <p class="texte-attenue">"Notez le fait s'il est grave ; le résumé ne contient pas de nom d'élève."</p>
                {l.into_iter().map(|s| view! { <UneSource source=s version=version/> }).collect_view()}
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn UneSource(source: SourceFaitApi, version: RwSignal<u32>) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let categorie = RwSignal::new(
        if source.source_type == "situation" {
            "harcelement"
        } else {
            "violence_physique"
        }
        .to_string(),
    );
    let resume = RwSignal::new(String::new());
    let id = source.source_id;
    let titre = format!("{} : {}", date_fr(source.date_faits), source.libelle);
    let envoi = StoredValue::new(source);
    view! {
        <form class="pile" on:submit=move |ev| {
            ev.prevent_default();
            let (s, c, r) = (envoi.get_value(), categorie.get_untracked(), resume.get_untracked());
            ecriture.lancer(async move {
                session::client().prevention_noter_depuis_source(&s, &c, &r).await?;
                Ok("Fait noté : il reste à le transmettre.".to_string())
            });
        }>
            <h4>{titre}</h4>
            <Selection id=format!("pv-src-c-{id}") libelle="Nature du fait" valeur=categorie options=options(&CATEGORIES)/>
            <ZoneTexte id=format!("pv-src-r-{id}") libelle="Résumé factuel" valeur=resume/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter ce fait"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </form>
    }
}

/// Réglage : quels types d'incident sont proposés à la vérification.
#[component]
fn TypesAVerifier(version: RwSignal<u32>) -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().prevention_types_incident().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        version.update(|v| *v += 1);
    }));
    view! {
        <details>
            <summary>"Types d'incident à vérifier"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                Some(Ok(l)) => l.into_iter().map(|t| {
                    let id = t.id;
                    let nouveau = !t.a_verifier;
                    view! {
                        <p>
                            {t.libelle}" : "{if t.a_verifier { "proposé " } else { "ignoré " }}
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().prevention_regler_type_incident(id, nouveau).await?;
                                    Ok("Réglage enregistré.".to_string())
                                });
                            })>{if t.a_verifier { "Ne plus proposer" } else { "Proposer" }}</Bouton>
                        </p>
                    }
                }).collect_view().into_any(),
                _ => ().into_any(),
            }}
        </details>
    }
}

#[component]
fn CarteFait(f: FaitGraveDto, version: RwSignal<u32>) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let id = f.id;
    let transmettre = move || {
        let transmis_le = match date_requise(&date.get_untracked(), "la date d'envoi") {
            Ok(d) => d,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let r = reference.get_untracked().trim().to_string();
        let b = TransmissionFaitBody {
            transmis_le,
            reference: (!r.is_empty()).then_some(r),
        };
        ecriture.lancer(async move {
            session::client()
                .prevention_transmettre_fait(id, &b)
                .await?;
            Ok("Transmission notée.".to_string())
        });
    };
    let titre = format!(
        "{} du {}",
        libelle(&CATEGORIES, &f.categorie),
        date_fr(f.date_faits)
    );
    view! {
        <article class="pile" aria-label=titre.clone()>
            <h3>{titre.clone()}</h3>
            <p>{f.resume.clone()}</p>
            {match f.transmis_le {
                Some(d) => view! {
                    <p><Badge libelle=format!("Transmis le {}", date_fr(d)) ton=TonEtat::Ok/>
                    {f.reference.clone().map(|r| format!(" référence {r}"))}</p>
                }.into_any(),
                None => view! {
                    <p><Badge libelle="À transmettre".to_string() ton=TonEtat::Mal/></p>
                    <form class="pile" on:submit=move |ev| { ev.prevent_default(); transmettre(); }>
                        <ChampTexte id=format!("pv-envoi-{id}") libelle="Date d'envoi (JJ/MM/AAAA)" valeur=date/>
                        <ChampTexte id=format!("pv-ref-{id}") libelle="Référence (facultative)" valeur=reference/>
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter la transmission"</Bouton>
                    </form>
                    <RetourEcriture ecriture=ecriture/>
                }.into_any(),
            }}
        </article>
    }
}
