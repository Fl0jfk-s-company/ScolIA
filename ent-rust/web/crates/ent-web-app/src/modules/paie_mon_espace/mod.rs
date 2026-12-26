//! « Mon espace salarié » (socle 49, lot RH-W1) : `/web/rh/mon-espace`. Mon dossier, mes contrats et avenants,
//! mes compteurs de congés, repos et heures. Le dossier est en lecture ; seul l'IBAN (masqué) se demande ici. Aucune rémunération ni NIR n'est affiché.
//! Un agent sans fiche de salarié reçoit 404 du serveur : l'écran l'explique, ce n'est pas une panne.

pub mod modele;

use ent_types::paie_rh::{ContratDto, DossierDto, SoldeDto};
use ent_web_api::ApiError;
use ent_web_ui::{AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    libelle_etat_contrat, libelle_piece, libelle_type_contrat, phrase_date, phrase_duree,
    phrase_periode, phrase_quotite, phrase_solde, resume_dossier,
};

#[component]
pub fn PageMonEspaceSalarie() -> impl IntoView {
    let droits = use_droits();
    view! {
        <Title text="Mon espace salarié"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Mon espace salarié".to_string()
            sous_titre="Mon dossier, mes contrats et mes compteurs.".to_string()
        />
        {move || if droits.get().personnel {
            view! {
                <p><a href="/web/rh/mes-engagements">"Mes engagements et mon état de service"</a></p>
                <Contenu/>
            }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
        }}
    }
}

/// Les trois lectures sont indépendantes : une section en erreur n'empêche pas les autres.
#[component]
fn Contenu() -> impl IntoView {
    let dossier = LocalResource::new(|| async { session::client().rh_mon_dossier().await });
    let contrats = LocalResource::new(|| async { session::client().rh_mes_contrats().await });
    let compteurs = LocalResource::new(|| async { session::client().rh_mes_compteurs().await });
    view! {
        {move || match (dossier.get(), contrats.get(), compteurs.get()) {
            (Some(Err(ApiError::Introuvable(_))), _, _) => view! {
                <EtatVide titre="Aucune fiche de salarié" message="Votre compte n'est rattaché à aucune fiche de salarié : adressez-vous au secrétariat des ressources humaines."/>
            }.into_any(),
            _ => view! {
                <section class="rh-section" aria-labelledby="rh-dossier">
                    <h2 id="rh-dossier" class="vs-section-titre">"Mon dossier"</h2>
                    {move || match dossier.get() {
                        None => view! { <Squelette lignes=3 libelle="Chargement du dossier…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
                        Some(Ok(l)) => vue_dossiers(l).into_any(),
                    }}
                </section>
                <section class="rh-section" aria-labelledby="rh-contrats">
                    <h2 id="rh-contrats" class="vs-section-titre">"Mes contrats"</h2>
                    {move || match contrats.get() {
                        None => view! { <Squelette lignes=3 libelle="Chargement des contrats…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contrats.refetch())/> }.into_any(),
                        Some(Ok(l)) => vue_contrats(l).into_any(),
                    }}
                </section>
                <MonIban/>
                <crate::modules::rh_entretiens::MonSuivi/>
                <section class="rh-section" aria-labelledby="rh-compteurs">
                    <h2 id="rh-compteurs" class="vs-section-titre">"Mes compteurs"</h2>
                    {move || match compteurs.get() {
                        None => view! { <Squelette lignes=2 libelle="Chargement des compteurs…"/> }.into_any(),
                        Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| compteurs.refetch())/> }.into_any(),
                        Some(Ok(l)) => vue_compteurs(l).into_any(),
                    }}
                </section>
            }.into_any(),
        }}
    }
}

/// « Mon IBAN » : je demande, une autre personne valide ; seuls des masques sont affichés.
#[component]
fn MonIban() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ibans = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_mes_ibans().await }
    });
    view! {
        <section class="rh-section" aria-labelledby="rh-iban">
            <h2 id="rh-iban" class="vs-section-titre">"Mon IBAN"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match ibans.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'IBAN…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ibans.refetch())/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|i| {
                    let salarie = i.salarie_id;
                    let iban = RwSignal::new(String::new());
                    let mdp = RwSignal::new(String::new());
                    let demander = Callback::new(move |_| {
                        let (v, m) = (iban.get_untracked(), mdp.get_untracked());
                        mdp.set(String::new());
                        ecriture.lancer(async move {
                            session::client().rh_demander_mon_iban(salarie, &v, &m).await?;
                            Ok("Demande envoyée : votre gestionnaire doit la valider.".to_string())
                        });
                    });
                    view! {
                        <div class="rh-carte">
                            <strong>{i.employeur.clone()}</strong>
                            <span>{format!("IBAN utilisé : {}", i.iban_masque.clone().unwrap_or_else(|| "aucun, votre salaire ne peut pas être viré".into()))}</span>
                            {i.en_attente_masque.clone().map(|a| view! { <span role="status">{format!("En attente de validation : {a}")}</span> })}
                            {i.dernier_refus.clone().map(|m| view! { <span>{format!("Dernière demande refusée : {}", m.replace('_', " "))}</span> })}
                            <details>
                                <summary>"Demander un changement d'IBAN"</summary>
                                <ChampTexte id=format!("iban-{salarie}") libelle="Nouvel IBAN" valeur=iban requis=true/>
                                <ChampTexte id=format!("iban-mdp-{salarie}") libelle="Votre mot de passe" valeur=mdp genre="password" autocomplete="current-password" requis=true/>
                                <div class="rh-actions">
                                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=demander>"Envoyer la demande"</Bouton>
                                </div>
                            </details>
                        </div>
                    }
                }).collect_view().into_any(),
            }}
        </section>
    }
}

fn vue_dossiers(liste: Vec<DossierDto>) -> impl IntoView {
    if liste.is_empty() {
        return view! { <EtatVide titre="Aucun dossier" message="Aucun dossier n'est ouvert à votre nom."/> }.into_any();
    }
    view! {
        <ul class="rh-liste">
            {liste.into_iter().map(|d| {
                let titre = libelle_type_contrat(&d.type_contrat);
                let resume = resume_dossier(&d);
                let complet = d.complet;
                view! {
                    <li class="rh-carte">
                        <strong>{format!("Dossier {titre}")}</strong>
                        <span role="status" class=if complet { "rh-etat rh-etat-ok" } else { "rh-etat rh-etat-attention" }>{resume}</span>
                        {(!d.pieces.is_empty()).then(|| view! {
                            <ul class="rh-pieces">
                                {d.pieces.iter().map(|p| {
                                    let fin = p.expire_le.map(|e| format!(" (valable jusqu'au {})", phrase_date(e))).unwrap_or_default();
                                    view! { <li>{format!("{}{fin}", libelle_piece(&p.nature_piece))}</li> }
                                }).collect_view()}
                            </ul>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }.into_any()
}

fn vue_contrats(liste: Vec<ContratDto>) -> impl IntoView {
    if liste.is_empty() {
        return view! { <EtatVide titre="Aucun contrat" message="Aucun contrat n'est enregistré à votre nom."/> }.into_any();
    }
    view! {
        <ul class="rh-liste">
            {liste.into_iter().map(|c| {
                let titre = format!("{} — {}", libelle_type_contrat(&c.type_contrat), libelle_etat_contrat(&c.etat));
                let temps = match c.duree_hebdo_minutes {
                    Some(m) => format!("Quotité {} ({} par semaine)", phrase_quotite(c.quotite_effective_bps), phrase_duree(m)),
                    None => format!("Quotité {}", phrase_quotite(c.quotite_effective_bps)),
                };
                let essai = c.essai_renouvele_fin.or(c.essai_fin).map(|d| format!("Période d'essai jusqu'au {}", phrase_date(d)));
                let fin = c.fin_le.map(|d| format!("Terminé le {}", phrase_date(d)));
                view! {
                    <li class="rh-carte">
                        <strong>{titre}</strong>
                        <span>{phrase_periode(&c)}</span>
                        <span>{temps}</span>
                        {essai.map(|e| view! { <span>{e}</span> })}
                        {fin.map(|e| view! { <span>{e}</span> })}
                        {(!c.avenants.is_empty()).then(|| view! {
                            <ul class="rh-pieces" aria-label="Avenants">
                                {c.avenants.iter().map(|a| {
                                    let signe = if a.signe_le.is_some() { "signé" } else { "à signer" };
                                    view! { <li>{format!("Avenant du {} : {} ({signe})", phrase_date(a.effet_le), a.objet)}</li> }
                                }).collect_view()}
                            </ul>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }.into_any()
}

fn vue_compteurs(liste: Vec<SoldeDto>) -> impl IntoView {
    if liste.is_empty() {
        return view! { <EtatVide titre="Aucun compteur" message="Aucun compteur de congés, de repos ou d'heures n'est ouvert à votre nom."/> }.into_any();
    }
    view! {
        <ul class="rh-liste rh-compteurs">
            {liste.into_iter().map(|s| view! {
                <li class="rh-carte">
                    <span class="texte-attenue">{s.libelle.clone()}</span>
                    <strong>{phrase_solde(&s)}</strong>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}
