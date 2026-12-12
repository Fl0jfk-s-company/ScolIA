//! Référentiel annuel de la fiche Avenir : champs et échelle de l'avis du chef d'établissement, saisis depuis le texte de l'année.

use ent_web_api::{AvisChefOri, ChampAvenirOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::code_depuis_libelle;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Referentiel(annee: Uuid, autres: Vec<(String, String)>) -> impl IntoView {
    let champs =
        LocalResource::new(move || async move { session::client().ori_champs_avenir(annee).await });
    let avis =
        LocalResource::new(move || async move { session::client().ori_avis_chef(annee).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        champs.refetch();
        avis.refetch();
    }));
    let source = RwSignal::new(autres.first().map(|(v, _)| v.clone()).unwrap_or_default());
    let a_des_autres = !autres.is_empty();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Alerte niveau=Niveau::Info titre="Les champs et les libellés de l'avis viennent du texte de l'année : saisissez-les ou reprenez ceux de l'année précédente, puis relisez-les."/>
        {a_des_autres.then(|| view! {
            <div class="fgc-formulaire">
                <Selection id="ori-ref-source" libelle="Reprendre depuis l'année" valeur=source options=autres.clone()/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Ok(depuis) = source.get_untracked().parse::<Uuid>() else { return };
                        ecriture.lancer(async move {
                            session::client().ori_reprendre_referentiel(annee, depuis).await?;
                            Ok("Référentiel repris, à vérifier.".to_string())
                        });
                    })>"Reprendre le référentiel"</Bouton>
                </div>
            </div>
        })}
        <section class="fgc-section" aria-labelledby="ori-champs">
            <h2 id="ori-champs" class="vs-section-titre">"Champs de la fiche Avenir"</h2>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_preregler_champs(annee).await?;
                        Ok("Quatre champs proposés, à vérifier.".to_string())
                    });
                })>"Proposer les quatre champs connus"</Bouton>
            </div>
            {move || match champs.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| champs.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun champ" message="Saisissez les champs de l'année."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|c| view! { <Champ c=c annee=annee ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <NouveauChamp annee=annee ecriture=ecriture/>
        </section>
        <section class="fgc-section" aria-labelledby="ori-avis">
            <h2 id="ori-avis" class="vs-section-titre">"Échelle de l'avis du chef d'établissement"</h2>
            {move || match avis.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun avis" message="Saisissez l'échelle de l'avis de l'année."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|a| view! { <Avis a=a annee=annee ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <NouvelAvis annee=annee ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Champ(c: ChampAvenirOri, annee: Uuid, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let verifie = c.clone();
    view! {
        <p>
            <strong>{c.libelle.clone()}</strong> " : " {c.longueur_max} " caractères au plus "
            {c.a_verifier.then(|| view! { <Badge libelle="À vérifier" ton=TonEtat::Avertissement/> })}
            " "
            {c.a_verifier.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let c = verifie.clone();
                    ecriture.lancer(async move {
                        session::client().ori_modifier_champ(annee, &c, c.longueur_max, false).await?;
                        Ok("Champ relu.".to_string())
                    });
                })>"Marquer comme relu"</Bouton>
            })}
            " "
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_retirer_champ(annee, id).await?;
                    Ok("Champ retiré.".to_string())
                });
            })>"Retirer"</Bouton>
        </p>
    }
}

#[component]
fn NouveauChamp(annee: Uuid, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let longueur = RwSignal::new("1000".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(n) = longueur.get_untracked().trim().parse::<i16>() else {
            erreur.set(Some("Longueur : nombre entier.".to_string()));
            return;
        };
        erreur.set(None);
        let l = libelle.get_untracked();
        let code = code_depuis_libelle(&l);
        ecriture.lancer(async move {
            session::client()
                .ori_creer_champ(annee, &code, l.trim(), n, 100)
                .await?;
            Ok("Champ ajouté.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Nouveau champ"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ori-champ-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="ori-champ-long" libelle="Longueur maximale (caractères)" valeur=longueur genre="number" requis=true/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter le champ"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Avis(a: AvisChefOri, annee: Uuid, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    view! {
        <p>
            {a.rang} ". " <strong>{a.libelle.clone()}</strong> " "
            {a.exige_relecture.then(|| view! { <Badge libelle="Relu un à un" ton=TonEtat::Info/> })}
            {a.a_verifier.then(|| view! { " " <Badge libelle="À vérifier" ton=TonEtat::Avertissement/> })}
            " "
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_retirer_avis(annee, id).await?;
                    Ok("Avis retiré.".to_string())
                });
            })>"Retirer"</Bouton>
        </p>
    }
}

#[component]
fn NouvelAvis(annee: Uuid, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let rang = RwSignal::new("1".to_string());
    let relecture = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(r) = rang.get_untracked().trim().parse::<i16>() else {
            erreur.set(Some("Rang : nombre entier de 1 à 20.".to_string()));
            return;
        };
        erreur.set(None);
        let (l, x) = (libelle.get_untracked(), relecture.get_untracked());
        let code = code_depuis_libelle(&l);
        ecriture.lancer(async move {
            session::client()
                .ori_creer_avis(annee, &code, l.trim(), r, x)
                .await?;
            Ok("Avis ajouté.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Nouvel avis"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ori-avis-libelle" libelle="Libellé exact de l'avis" valeur=libelle requis=true/>
                <ChampTexte id="ori-avis-rang" libelle="Rang (1 = le plus favorable)" valeur=rang genre="number" requis=true/>
                <Case id="ori-avis-relecture" libelle="Relu un à un avant validation (avis réservé ou défavorable)" coche=relecture/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter l'avis"</Bouton>
                </div>
            </form>
        </details>
    }
}
