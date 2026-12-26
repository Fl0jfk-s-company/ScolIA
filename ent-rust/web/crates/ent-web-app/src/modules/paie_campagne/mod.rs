//! Campagne de fin d'année de la paie (socle 49, lot RH21) : `/web/paie/campagne`. Les six étapes datées, l'alerte sur les
//! paramètres nationaux sans valeur validée, les notes de version (rédigées par une personne, signées par une autre).
//! Le serveur reste l'autorité (droit `rh.parametrer`, preuve obligatoire, double regard).

pub mod modele;

use chrono::Datelike;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    libelle_etape, libelle_niveau, phrase_echeance, phrase_manquants, phrase_signature, ton_niveau,
};

#[component]
pub fn PageCampagnePaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Campagne de fin d'année"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Campagne de fin d'année".to_string()
            sous_titre="Préparer le 1er janvier : paramètres, norme DSN, avenants, notes de version et revue.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_parametrer_paie() {
            view! { <Campagne/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui paramètre la paie."/> }.into_any()
        }}
    }
}

#[component]
fn Campagne() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let annee = RwSignal::new(aujourdhui().year() + 1);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let campagne = LocalResource::new(move || {
        let _ = version.get();
        let a = annee.get();
        async move { session::client().paie_campagne(a).await }
    });
    let notes = LocalResource::new(move || {
        let _ = version.get();
        let a = annee.get();
        async move { session::client().paie_notes_version(a).await }
    });
    let etape = RwSignal::new(None::<String>);
    let preuve = RwSignal::new(String::new());
    let titre = RwSignal::new(String::new());
    let contenu = RwSignal::new(String::new());
    let a_signer = RwSignal::new(None::<uuid::Uuid>);
    let confirmer_signature = RwSignal::new(false);
    let signer = Callback::new(move |_| {
        if let Some(id) = a_signer.get_untracked() {
            ecriture.lancer(async move {
                session::client().paie_note_signer(id).await?;
                Ok("Note signée.".to_string())
            });
        }
    });
    // Changer d'année ferme le panneau « Marquer faite » : sa preuve visait l'année quittée.
    let changer_annee = move |pas: i32| {
        etape.set(None);
        preuve.set(String::new());
        annee.update(|a| *a += pas);
    };
    let faite = Callback::new(move |_| {
        if let Some(code) = etape.get_untracked() {
            let (a, p) = (annee.get_untracked(), preuve.get_untracked());
            ecriture.lancer(async move {
                session::client()
                    .paie_campagne_etape_faite(a, &code, p.trim())
                    .await?;
                etape.set(None);
                preuve.set(String::new());
                Ok("Étape marquée faite.".to_string())
            });
        }
    });
    let rediger = Callback::new(move |_| {
        let (a, t, c) = (
            annee.get_untracked(),
            titre.get_untracked(),
            contenu.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .paie_note_rediger(a, t.trim(), c.trim())
                .await?;
            titre.set(String::new());
            contenu.set(String::new());
            Ok("Note enregistrée, en attente de signature.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Confirmation
            ouvert=confirmer_signature
            id="rhc-confirmer-signature"
            titre="Signer cette note ?"
            message="La signature est définitive : relisez la note avant de signer."
            libelle_confirmer="Signer la note"
            on_confirmer=signer
        />
        <div class="rhe-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| changer_annee(-1))>"Année précédente"</Bouton>
            <strong>{move || format!("Campagne du 1er janvier {}", annee.get())}</strong>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| changer_annee(1))>"Année suivante"</Bouton>
        </div>
        {move || etape.get().map(|code| view! {
            <section class="rhe-preuve" aria-label="Marquer faite">
                <strong>{libelle_etape(&code)}</strong>
                <ChampTexte id="rhc-preuve" libelle="Preuve (référence du contrôle ou du compte rendu)" valeur=preuve requis=true/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=faite>"Marquer faite"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| etape.set(None))>"Annuler"</Bouton>
                </div>
            </section>
        })}
        <section class="rhe-section" aria-labelledby="rhc-etapes">
            <h2 id="rhc-etapes" class="vs-section-titre">"Étapes"</h2>
            {move || match campagne.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la campagne…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagne.refetch())/> }.into_any(),
                Some(Ok(c)) => view! {
                    {phrase_manquants(c.parametres_manquants.len(), c.annee).map(|p| view! {
                        <p class=if c.alerte_parametres { "texte-erreur" } else { "texte-attenue" }>{p}</p>
                    })}
                    <ul class="rhe-liste">
                        {c.etapes.into_iter().map(|e| {
                            let code = e.code.clone();
                            let a_faire = e.faite_le.is_none();
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_etape(&e.code)}</strong>
                                    <span>{phrase_echeance(e.echeance, e.faite_le)}</span>
                                    <Badge libelle=libelle_niveau(&e.niveau) ton=ton_niveau(&e.niveau)/>
                                    {a_faire.then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| etape.set(Some(code.clone())))>"Marquer faite"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rhc-notes">
            <h2 id="rhc-notes" class="vs-section-titre">"Notes de version"</h2>
            {move || match notes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des notes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| notes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune note" message="Rédigez la note des changements réglementaires de l'année."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|n| {
                            let id = n.id;
                            let signee = n.signe_le.is_some();
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{n.titre.clone()}</strong>
                                    <span>{n.contenu.clone()}</span>
                                    <Badge libelle=if signee { "Signée" } else { "À signer" } ton=if signee { TonEtat::Ok } else { TonEtat::Avertissement }/>
                                    <span class="texte-attenue">{phrase_signature(n.signe_le)}</span>
                                    {(!signee).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            a_signer.set(Some(id));
                                            confirmer_signature.set(true);
                                        })>"Signer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <section class="rhe-preuve" aria-label="Rédiger une note">
                <ChampTexte id="rhc-titre" libelle="Titre" valeur=titre requis=true/>
                <ZoneTexte id="rhc-contenu" libelle="Contenu (10 à 2000 caractères)" valeur=contenu requis=true/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=rediger>"Enregistrer la note"</Bouton>
                </div>
            </section>
        </section>
    }
}
