//! Plan d'orientation de l'année : niveaux, objectifs, demi-journées prévues, publication, reprise et couverture (R-OR8).

use ent_web_api::{CouvertureOri, PlanNiveauOri, PlanOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{date_fr, libelle_ecart};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Plan(annee: Uuid, autres: Vec<(String, String)>) -> impl IntoView {
    let plan = LocalResource::new(move || async move { session::client().ori_plan(annee).await });
    let couverture =
        LocalResource::new(move || async move { session::client().ori_couverture(annee).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        plan.refetch();
        couverture.refetch();
    }));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-plan">
            <h2 id="ori-plan" class="vs-section-titre">"Plan d'orientation de l'année"</h2>
            <Alerte niveau=Niveau::Info titre="Pour chaque niveau : les objectifs et le nombre de demi-journées d'orientation prévues (4 par défaut). La couverture compare avec les activités publiées."/>
            {move || match plan.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement du plan…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <Contenu annee=annee plan=p autres=autres.clone() ecriture=ecriture/> }.into_any(),
            }}
        </section>
        <section class="fgc-section" aria-labelledby="ori-couv">
            <h2 id="ori-couv" class="vs-section-titre">"Couverture des demi-journées"</h2>
            {move || match couverture.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| couverture.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun niveau" message="Ajoutez des niveaux au plan pour suivre la couverture."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <LigneCouverture c=c/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneCouverture(c: CouvertureOri) -> impl IntoView {
    let ton = if c.ecart >= 0 {
        TonEtat::Ok
    } else {
        TonEtat::Avertissement
    };
    view! {
        <p>
            <strong>{c.niveau_libelle.clone()}</strong> " : "
            {c.planifiees} " demi-journée(s) planifiée(s) sur " {c.prevues} " prévue(s), " {c.activites} " activité(s) "
            <Badge libelle=libelle_ecart(c.ecart) ton=ton/>
        </p>
    }
}

#[component]
fn Contenu(
    annee: Uuid,
    plan: PlanOri,
    autres: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let niveaux = LocalResource::new(|| async { session::client().niveaux().await });
    let (version, publie) = (plan.version, plan.etat == "publie");
    let deja: Vec<Uuid> = plan.niveaux.iter().map(|n| n.niveau_id).collect();
    let source = RwSignal::new(autres.first().map(|(v, _)| v.clone()).unwrap_or_default());
    let vide = plan.niveaux.is_empty();
    view! {
        <p>
            {if publie { view! { <Badge libelle="Plan publié" ton=TonEtat::Ok/> }.into_any() }
             else { view! { <Badge libelle="Brouillon" ton=TonEtat::Neutre/> }.into_any() }}
            {plan.publie_le.map(|d| view! { " le " {date_fr(d.date_naive())} })}
        </p>
        {plan.niveaux.into_iter().map(|n| view! { <LigneNiveau annee=annee n=n ecriture=ecriture/> }).collect_view()}
        <details>
            <summary>"Ajouter un niveau au plan"</summary>
            {move || match niveaux.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des niveaux…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| niveaux.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let options: Vec<(String, String)> =
                        l.iter().filter(|n| n.actif && !deja.contains(&n.id)).map(|n| (n.id.to_string(), n.libelle.clone())).collect();
                    if options.is_empty() {
                        view! { <p>"Tous les niveaux actifs sont déjà dans le plan."</p> }.into_any()
                    } else {
                        view! { <AjoutNiveau annee=annee options=options ecriture=ecriture/> }.into_any()
                    }
                }
            }}
        </details>
        <div class="fgc-actions">
            {(vide && !autres.is_empty()).then(|| view! {
                <Selection id="ori-plan-source" libelle="Reprendre le plan de l'année" valeur=source options=autres.clone()/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(s) = source.get_untracked().parse::<Uuid>() else { return };
                    ecriture.lancer(async move {
                        session::client().ori_plan_reprendre(annee, s).await?;
                        Ok("Plan repris : objectifs et demi-journées par niveau.".to_string())
                    });
                })>"Reprendre ce plan"</Bouton>
            })}
            {(!publie && !vide).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_plan_publier(annee, version).await?;
                        Ok("Plan publié.".to_string())
                    });
                })>"Publier le plan"</Bouton>
            })}
        </div>
    }
}

#[component]
fn AjoutNiveau(annee: Uuid, options: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let niveau = RwSignal::new(options.first().map(|(v, _)| v.clone()).unwrap_or_default());
    let demi = RwSignal::new("4".to_string());
    let objectifs = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(n), Ok(d)) = (
            niveau.get_untracked().parse::<Uuid>(),
            demi.get_untracked().trim().parse::<i16>(),
        ) else {
            erreur.set(Some(
                "Choisissez un niveau et un nombre de demi-journées entier.".to_string(),
            ));
            return;
        };
        erreur.set(None);
        let o = objectifs.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .ori_plan_niveau_ecrire(annee, n, Some(o.trim()).filter(|x| !x.is_empty()), d)
                .await?;
            Ok("Niveau ajouté au plan.".to_string())
        });
    };
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="ori-plan-niveau" libelle="Niveau" valeur=niveau options=options requis=true/>
            <ChampTexte id="ori-plan-demi" libelle="Demi-journées prévues" valeur=demi genre="number" requis=true/>
            <ZoneTexte id="ori-plan-obj" libelle="Objectifs du niveau" valeur=objectifs/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn LigneNiveau(annee: Uuid, n: PlanNiveauOri, ecriture: Ecriture) -> impl IntoView {
    let niveau = n.niveau_id;
    let demi = RwSignal::new(n.demi_journees_prevues.to_string());
    let objectifs = RwSignal::new(n.objectifs.clone().unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = demi.get_untracked().trim().parse::<i16>() else {
            erreur.set(Some("Nombre de demi-journées entier.".to_string()));
            return;
        };
        erreur.set(None);
        let o = objectifs.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .ori_plan_niveau_ecrire(annee, niveau, Some(o.trim()).filter(|x| !x.is_empty()), d)
                .await?;
            Ok("Niveau enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>{n.niveau_libelle.clone()} " : " {n.demi_journees_prevues} " demi-journée(s) prévue(s)"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id=format!("ori-pn-{niveau}-demi") libelle="Demi-journées prévues" valeur=demi genre="number" requis=true/>
                <ZoneTexte id=format!("ori-pn-{niveau}-obj") libelle="Objectifs" valeur=objectifs/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_plan_niveau_retirer(annee, niveau).await?;
                            Ok("Niveau retiré du plan.".to_string())
                        });
                    })>"Retirer du plan"</Bouton>
                </div>
            </form>
        </details>
    }
}
