//! Récapitulatif à l'employeur, apprentis sans employeur, réclamations et exports.

use ent_web_api::{ApiError, ReclamationCfaApi};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::telecharger;
use crate::modules::apprentissage_suivi::date_saisie;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_phrase};

#[component]
pub fn Recaps(contrat: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(move || async move { session::client().cfa_recaps(contrat).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let lundi = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <h3>"Récapitulatif d'assiduité à l'employeur"</h3>
        <p class="texte-attenue">"Sans motif. L'apprenti le voit avant validation ; seules les semaines validées sont ouvertes à l'employeur par son lien."</p>
        <RetourEcriture ecriture=ecr/>
        <ChampTexte id="rc-l" libelle="Semaine du lundi" valeur=lundi aide="AAAA-MM-JJ"/>
        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
        <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
            match date_saisie(&lundi.get_untracked()) {
                Ok(d) => {
                    erreur.set(None);
                    ecr.lancer(async move {
                        session::client().cfa_recap_preparer(contrat, d).await?;
                        Ok("Récapitulatif préparé.".to_string())
                    });
                }
                Err(e) => erreur.set(Some(e)),
            }
        })>"Préparer la semaine"</Bouton></div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Récapitulatif réservé au suivi des contrats."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|r| {
                let id = r.id;
                let n = r.lignes.len();
                view! {
                    <article class="pile carte">
                        <p>{format!("Semaine du {} au {} : {}.", r.du, r.au, if n == 0 { "aucune absence".to_string() } else { format!("{n} demi-journée(s) avec absence") })}</p>
                        <ul>{r.lignes.into_iter().map(|x| view! { <li>{format!("{} {} : {} min, {}", x.jour,
                            if x.periode == "matin" { "matin" } else { "après-midi" }, x.minutes_manquees,
                            if x.justifiee { "justifiée" } else { "non justifiée" })}</li> }).collect_view()}</ul>
                        {r.signalement.map(|s| view! { <Alerte niveau=Niveau::Avertissement titre="Erreur signalée par l'apprenti"><p>{s}</p></Alerte> })}
                        {match r.valide_le {
                            Some(v) => view! { <p>{format!("Validé le {}.", date_heure_phrase(v))}</p> }.into_any(),
                            None => view! {
                                <p class="texte-attenue">{format!("Validable à partir du {}.", date_heure_phrase(r.validable_le))}</p>
                                <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer(async move {
                                    session::client().cfa_recap_valider(id).await?;
                                    Ok("Récapitulatif validé.".to_string())
                                }))>"Valider"</Bouton></div>
                            }.into_any(),
                        }}
                    </article>
                }
            }).collect_view().into_any(),
        }}
    }
}

#[component]
pub fn SansEmployeur() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().cfa_sans_employeur().await });
    view! {
        <section class="fgc-section" aria-labelledby="cfa-se">
            <h2 id="cfa-se" class="vs-section-titre">"Apprentis sans employeur"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Liste réservée au suivi des contrats."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun apprenti en attente d'employeur."</p> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|a| { let maintien = a.maintien_jusqu_au.map(|d| format!(", en formation jusqu'au {d}")).unwrap_or_default();
                    view! { <li>{format!("{} {} — depuis le {}{maintien}", a.prenom, a.nom, a.depuis)}</li> } }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}

#[component]
pub fn Reclamations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().cfa_reclamations().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let origine = RwSignal::new("apprenti".to_string());
    let objet = RwSignal::new(String::new());
    let options = [
        ("apprenti", "Apprenti"),
        ("employeur", "Employeur"),
        ("famille", "Famille"),
        ("autre", "Autre"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .to_vec();
    view! {
        <section class="fgc-section" aria-labelledby="cfa-re">
            <h2 id="cfa-re" class="vs-section-titre">"Réclamations"</h2>
            <RetourEcriture ecriture=ecr/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Registre réservé au suivi des contrats."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|r| view! { <UneReclamation reclamation=r ecriture=ecr/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Enregistrer une réclamation"</summary>
                <Selection id="re-o" libelle="Origine" valeur=origine options=options.clone()/>
                <ChampTexte id="re-t" libelle="Objet" valeur=objet/>
                <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                    let (o, t) = (origine.get_untracked(), objet.get_untracked());
                    ecr.lancer_unique("La réclamation a peut-être été enregistrée : vérifiez avant de recommencer.", async move {
                        session::client().cfa_reclamation_creer(aujourdhui(), &o, t.trim()).await?;
                        Ok("Réclamation enregistrée.".to_string())
                    });
                })>"Enregistrer"</Bouton></div>
            </details>
        </section>
    }
}

#[component]
fn UneReclamation(reclamation: ReclamationCfaApi, ecriture: Ecriture) -> impl IntoView {
    let id = reclamation.id;
    let reponse = RwSignal::new(reclamation.traitement.clone().unwrap_or_default());
    let traiter = move |clore: bool| {
        let t = reponse.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .cfa_reclamation_traiter(id, t.trim(), clore.then(aujourdhui))
                .await?;
            Ok(if clore {
                "Réclamation close."
            } else {
                "Réponse enregistrée."
            }
            .to_string())
        });
    };
    view! {
        <article class="pile carte">
            <p>{format!("{} ({}) : {}", reclamation.recue_le, reclamation.origine, reclamation.objet)}</p>
            {match reclamation.close_le {
                Some(c) => view! { <p>{format!("Close le {c} : {}", reclamation.traitement.unwrap_or_default())}</p> }.into_any(),
                None => view! {
                    <ChampTexte id=format!("re-r-{id}") libelle="Réponse apportée" valeur=reponse/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| traiter(false))>"Enregistrer"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| traiter(true))>"Clore"</Bouton>
                    </div>
                }.into_any(),
            }}
        </article>
    }
}

#[component]
pub fn Exports() -> impl IntoView {
    let ecr = Ecriture::nouveau(Callback::new(|_| ()));
    let annee = RwSignal::new(aujourdhui().format("%Y").to_string());
    let erreur = RwSignal::new(None::<String>);
    let exporter = move |genre: &'static str| {
        let Ok(a) = annee.get_untracked().trim().parse::<i32>() else {
            return erreur.set(Some("Année attendue, par exemple 2026.".to_string()));
        };
        erreur.set(None);
        telecharger(ecr, format!("{genre}-{a}.csv"), "text/csv", async move {
            session::client().cfa_export(genre, a).await
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="cfa-ex">
            <h2 id="cfa-ex" class="vs-section-titre">"Fichiers de travail SIFA et bilan pédagogique et financier"</h2>
            <p class="texte-attenue">"À vérifier puis déclarer par vos soins : rien n'est envoyé."</p>
            <RetourEcriture ecriture=ecr/>
            <ChampTexte id="ex-a" libelle="Année" valeur=annee inputmode="numeric"/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter("sifa"))>"SIFA (au 31 décembre)"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exporter("bpf"))>"Bilan pédagogique et financier"</Bouton>
            </div>
        </section>
    }
}
