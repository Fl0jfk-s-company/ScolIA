//! Identifiants d'un élève (ELV-07, ELV-41) : confirmer, contester, révoquer, déclarer un badge
//! perdu. La liste vient du serveur ; la révocation est confirmée avec ce qu'elle change.

use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, Dialogue, Niveau, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_identite::{gestes_possibles, motif_identifiant, peut_ecrire, Geste};
use crate::modules::eleves::modele::{
    libelle_statut_identifiant, libelle_systeme, ton_statut_identifiant,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[derive(Clone)]
struct Cible {
    id: Uuid,
    geste: Geste,
    nom: String,
}

#[component]
pub fn Identifiants(eleve: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().eleve_identifiants(eleve).await }
    });
    let ouvert = RwSignal::new(false);
    let cible = RwSignal::new(None::<Cible>);
    let motif = RwSignal::new(String::new());
    let nouveau_badge = RwSignal::new(String::new());
    let badge_ouvert = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        ouvert.set(false);
        version.update(|v| *v += 1);
    }));
    let droits = move || {
        let m = moteur.get();
        (m.a("eleves.identifiants.gerer"), m.a("eleves.badge.gerer"))
    };
    let choisir = Callback::new(move |c: Cible| {
        motif.set(String::new());
        erreur.set(None);
        ecriture.erreur.set(None);
        cible.set(Some(c));
        ouvert.set(true);
    });
    let executer = Callback::new(move |_| {
        let Some(c) = cible.get_untracked() else {
            return;
        };
        let texte = match motif_identifiant(c.geste, &motif.get_untracked()) {
            Ok(t) => t,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let client = session::client();
            match c.geste {
                Geste::Confirmer => {
                    client
                        .confirmer_identifiant_eleve(eleve, c.id, "verification_manuelle")
                        .await?;
                    Ok("Identifiant confirmé.".to_string())
                }
                Geste::Contester => {
                    client
                        .contester_identifiant_eleve(eleve, c.id, &texte)
                        .await?;
                    Ok("Identifiant contesté.".to_string())
                }
                Geste::Revoquer => {
                    client
                        .revoquer_identifiant_eleve(eleve, c.id, &texte)
                        .await?;
                    Ok("Identifiant révoqué.".to_string())
                }
            }
        });
    });
    let perdu = Callback::new(move |_| {
        badge_ouvert.set(false);
        let n = nouveau_badge.get_untracked().trim().to_string();
        let n = (!n.is_empty()).then_some(n);
        ecriture.lancer(async move {
            let r = session::client()
                .declarer_badge_perdu_eleve(eleve, n)
                .await?;
            nouveau_badge.set(String::new());
            Ok(match r {
                Some(r) if r.collision => "Ancien badge révoqué. Le nouveau numéro est déjà porté par un autre élève : il est enregistré comme contesté.".to_string(),
                Some(_) => "Ancien badge révoqué, nouveau badge actif.".to_string(),
                None => "Badge révoqué.".to_string(),
            })
        });
    });
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    view! {
        <section class="classe-section" aria-labelledby="g-identifiants">
            <h2 id="g-identifiants">"Identifiants et badge"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des identifiants…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <p class="texte-attenue">"La liste des identifiants n'est pas ouverte avec vos droits."</p>
                }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun identifiant enregistré."</p> }.into_any(),
                Some(Ok(l)) => {
                    let (gerer, badge) = droits();
                    view! {
                        <ul class="ui-liste">
                            {l.into_iter().map(|i| {
                                let nom = format!("{} {}", libelle_systeme(&i.systeme), i.valeur);
                                let gestes = if peut_ecrire(&i.systeme, gerer, badge) {
                                    gestes_possibles(&i.statut)
                                } else {
                                    Vec::new()
                                };
                                let id = i.id;
                                view! {
                                    <li class="ui-liste__element">
                                        <span class="ui-liste__titre">{nom.clone()}</span>
                                        <Badge libelle=libelle_statut_identifiant(&i.statut) ton=ton_statut_identifiant(&i.statut)/>
                                        {i.motif.clone().map(|m| view! { <span class="ui-liste__detail">{m}</span> })}
                                        {gestes.into_iter().map(|g| {
                                            let c = Cible { id, geste: g, nom: nom.clone() };
                                            let accessible = format!("{} : {}", g.libelle(), nom);
                                            view! {
                                                <Bouton variante=Variante::Discret libelle_accessible=accessible desactive=occupe
                                                    on_click=Callback::new(move |_| choisir.run(c.clone()))>
                                                    {g.libelle()}
                                                </Bouton>
                                            }
                                        }).collect_view()}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <form class="pile" novalidate on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                badge_ouvert.set(true);
            }>
                <ChampTexte id="bd-nouveau" libelle="Nouveau numéro de badge (facultatif)" valeur=nouveau_badge autocomplete="off"/>
                <Bouton variante=Variante::Danger soumettre=true en_cours=occupe>"Déclarer le badge perdu"</Bouton>
            </form>
            <Confirmation
                ouvert=badge_ouvert
                id="bd-confirmer"
                titre="Déclarer le badge perdu ?"
                message="L'ancien badge est révoqué tout de suite et définitivement (portail, cantine). Si un nouveau numéro est saisi, il est actif aussitôt."
                libelle_confirmer="Déclarer perdu"
                danger=true
                on_confirmer=perdu
            />
            <Dialogue ouvert=ouvert titre="Changer le statut d'un identifiant" id="id-geste">
                {move || cible.get().map(|c| view! {
                    <p><strong>{format!("{} : {}", c.geste.libelle(), c.nom)}</strong></p>
                    <p>{c.geste.explication()}</p>
                    {c.geste.motif_requis().then(|| view! {
                        <ZoneTexte id="id-geste-motif" libelle="Motif" valeur=motif requis=true/>
                    })}
                })}
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton en_cours=occupe on_click=executer>"Confirmer"</Bouton>
                </div>
            </Dialogue>
        </section>
    }
}
