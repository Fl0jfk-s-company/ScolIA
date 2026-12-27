//! « Mon espace » du personnel (socle 6, lot P11f, PRS-08 à PRS-10) : `/web/personnels/mon-espace`. Chaque agent
//! règle sa pause de notifications, la visibilité de sa photo et ses contacts d'urgence sur sa propre fiche.
//! Le serveur reste l'autorité (propre fiche seulement, pause d'au plus un an, trois contacts au plus).

mod anniversaire;
pub mod modele;

use chrono::NaiveDate;
use ent_types::personnels::FicheAgentDto;
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::modules::visites::RappelVisites;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation::{MON_DOSSIER_ARRIVEE, MON_SERVICE};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    contact_du_rang, facultatif, mon_agent, phrase_pause, phrase_photo, premier_rang_libre,
    valider_contact, valider_pause, RANGS,
};

#[component]
pub fn PageMonEspace() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Mon espace du personnel"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Mon espace".to_string()
            sous_titre="Mes notifications, ma photo et mes contacts d'urgence.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(moi)) => view! {
                <RappelVisites/>
                <p><LienBouton href=MON_SERVICE.to_string() variante=Variante::Secondaire>"Mon service : vœux, cours à venir, état à signer"</LienBouton></p>
                <p><LienBouton href=MON_DOSSIER_ARRIVEE.to_string() variante=Variante::Secondaire>"Mon dossier : pièces à fournir, procès-verbal d'installation"</LienBouton></p>
                <MonAgent user=moi.user_id/>
            }.into_any(),
        }}
    }
}

#[component]
fn MonAgent(user: Uuid) -> impl IntoView {
    // Mon agent : l'entrée de l'annuaire rattachée à mon compte.
    let agent = LocalResource::new(move || async move {
        // L'annuaire des seuls agents en poste est ouvert à tout le personnel ; les états « suspendu » et « prévu »
        // exigent la lecture de l'organisation (direction, RH). On essaie donc d'abord le cas courant, puis on
        // élargit sans jamais transformer un refus en « Accès refusé » pour un professeur ordinaire.
        let l = session::client().annuaire_personnel("", "actif").await?;
        if let Some(id) = mon_agent(&l, user) {
            return Ok(Some(id));
        }
        match session::client()
            .annuaire_personnel("", "actif,suspendu,prevu")
            .await
        {
            Ok(l) => Ok::<_, ent_web_api::ApiError>(mon_agent(&l, user)),
            Err(ent_web_api::ApiError::Interdit(_)) => Ok(None),
            Err(e) => Err(e),
        }
    });
    view! {
        {move || match agent.get() {
            None => view! { <Squelette lignes=3 libelle="Recherche de votre fiche…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| agent.refetch())/> }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Aucune fiche d'agent" message="Votre compte n'est rattaché à aucune fiche d'agent : adressez-vous au secrétariat."/>
            }.into_any(),
            Some(Ok(Some(id))) => view! { <Fiche agent=id/> }.into_any(),
        }}
    }
}

#[component]
fn Fiche(agent: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let fiche = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().fiche_agent(agent).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match fiche.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de votre fiche…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fiche.refetch())/> }.into_any(),
            Some(Ok(f)) => view! { <Reglages fiche=f ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Reglages(fiche: FicheAgentDto, ecriture: Ecriture) -> impl IntoView {
    view! {
        <Pause jusqu_au=fiche.notifications_en_pause_jusqu_au ecriture=ecriture/>
        <Photo
            collegues=fiche.photo_visible_collegues
            eleves=fiche.photo_visible_eleves
            familles=fiche.photo_visible_familles
            ecriture=ecriture
        />
        <anniversaire::MonAnniversaire agent=fiche.agent_id/>
        <Contacts fiche=fiche ecriture=ecriture/>
    }
}

#[component]
fn Pause(jusqu_au: Option<NaiveDate>, ecriture: Ecriture) -> impl IntoView {
    let jour = aujourdhui();
    let saisie = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_pause = jusqu_au.is_some_and(|d| d > jour);
    let mettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_pause(&saisie.get_untracked(), jour) {
            Err(m) => erreur.set(Some(m)),
            Ok(d) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .definir_pause_notifications(Some(d))
                        .await?;
                    Ok("Notifications mises en pause.".to_string())
                });
            }
        }
    };
    let reprendre = move |_| {
        ecriture.lancer(async move {
            session::client().definir_pause_notifications(None).await?;
            Ok("Notifications reprises.".to_string())
        });
    };
    view! {
        <section class="moi-section" aria-labelledby="moi-pause">
            <h2 id="moi-pause" class="vs-section-titre">"Pause des notifications"</h2>
            <p role="status">{phrase_pause(jusqu_au, jour)}</p>
            <form class="moi-formulaire" on:submit=mettre novalidate=true>
                <ChampTexte id="moi-pause-date" libelle="Reprendre le" genre="date" valeur=saisie erreur=erreur
                    aide="Au plus un an. Les avis de sécurité restent envoyés."/>
                <div class="moi-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Mettre en pause"</Bouton>
                    {en_pause.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(reprendre)>"Reprendre maintenant"</Bouton>
                    })}
                </div>
            </form>
        </section>
    }
}

#[component]
fn Photo(collegues: bool, eleves: bool, familles: bool, ecriture: Ecriture) -> impl IntoView {
    let c = RwSignal::new(collegues);
    let e = RwSignal::new(eleves);
    let f = RwSignal::new(familles);
    let enregistrer = move |_| {
        let (a, b, d) = (c.get_untracked(), e.get_untracked(), f.get_untracked());
        ecriture.lancer(async move {
            session::client().definir_visibilite_photo(a, b, d).await?;
            Ok("Visibilité de la photo enregistrée.".to_string())
        });
    };
    view! {
        <section class="moi-section" aria-labelledby="moi-photo">
            <h2 id="moi-photo" class="vs-section-titre">"Ma photo"</h2>
            <p class="texte-attenue" role="status">{phrase_photo(collegues, eleves, familles)}</p>
            <div class="moi-formulaire">
                <Case id="moi-photo-collegues" libelle="Visible de mes collègues" coche=c/>
                <Case id="moi-photo-eleves" libelle="Visible des élèves" coche=e/>
                <Case id="moi-photo-familles" libelle="Visible des familles" coche=f/>
            </div>
            <div class="moi-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Contacts(fiche: FicheAgentDto, ecriture: Ecriture) -> impl IntoView {
    let contacts = fiche.contacts_urgence.clone().unwrap_or_default();
    let libre = premier_rang_libre(&contacts);
    let nom = RwSignal::new(String::new());
    let prenom = RwSignal::new(String::new());
    let lien = RwSignal::new(String::new());
    let telephone = RwSignal::new(String::new());
    let rang = RwSignal::new(libre.unwrap_or(1).to_string());
    let erreur = RwSignal::new(None::<String>);
    let a_retirer = RwSignal::new(None::<i16>);
    let ouvert = RwSignal::new(false);
    let options: Vec<(String, String)> = RANGS
        .iter()
        .map(|r| {
            let l = if contact_du_rang(&contacts, *r).is_some() {
                format!("Contact {r} (remplace l'actuel)")
            } else {
                format!("Contact {r}")
            };
            (r.to_string(), l)
        })
        .collect();
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n = nom.get_untracked();
        let t = telephone.get_untracked();
        if let Err(m) = valider_contact(&n, &t) {
            erreur.set(Some(m));
            return;
        }
        erreur.set(None);
        let ordre: i16 = rang.get_untracked().parse().unwrap_or(1);
        let p = facultatif(&prenom.get_untracked());
        let l = facultatif(&lien.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .definir_contact_urgence(ordre, n.trim(), p.as_deref(), l.as_deref(), t.trim())
                .await?;
            Ok("Contact d'urgence enregistré.".to_string())
        });
    };
    let retirer = Callback::new(move |_| {
        if let Some(o) = a_retirer.get_untracked() {
            ecriture.lancer(async move {
                session::client().retirer_contact_urgence(o).await?;
                Ok("Contact d'urgence retiré.".to_string())
            });
        }
    });
    let message = Signal::derive(move || match a_retirer.get() {
        Some(o) => format!("Retirer le contact d'urgence {o} ?"),
        None => String::new(),
    });
    view! {
        <section class="moi-section" aria-labelledby="moi-contacts">
            <h2 id="moi-contacts" class="vs-section-titre">"Mes contacts d'urgence"</h2>
            <p class="texte-attenue">"Facultatif. Seule la direction peut les consulter, et chaque consultation est tracée."</p>
            {if contacts.is_empty() {
                view! { <EtatVide titre="Aucun contact" message="Vous n'avez déclaré aucun contact d'urgence."/> }.into_any()
            } else {
                view! {
                    <ul class="moi-liste">
                        {contacts.iter().map(|c| {
                            let ordre = c.ordre;
                            let identite = match &c.prenom { Some(p) => format!("{p} {}", c.nom), None => c.nom.clone() };
                            view! {
                                <li class="moi-contact">
                                    <strong>{format!("{ordre}. {identite}")}</strong>
                                    {c.lien.clone().map(|l| view! { <span class="texte-attenue">{l}</span> })}
                                    <span>{c.telephone.clone()}</span>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        a_retirer.set(Some(ordre));
                                        ouvert.set(true);
                                    })>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            <form class="moi-formulaire" on:submit=ajouter novalidate=true>
                <Selection id="moi-rang" libelle="Rang" valeur=rang options=options/>
                <ChampTexte id="moi-nom" libelle="Nom" valeur=nom requis=true erreur=erreur/>
                <ChampTexte id="moi-prenom" libelle="Prénom" valeur=prenom/>
                <ChampTexte id="moi-lien" libelle="Lien (conjoint, parent…)" valeur=lien/>
                <ChampTexte id="moi-tel" libelle="Téléphone" genre="tel" valeur=telephone requis=true/>
                <div class="moi-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le contact"</Bouton>
                </div>
            </form>
        </section>
        <ConfirmationDetaillee
            ouvert=ouvert
            id="moi-retirer"
            titre="Retirer le contact"
            message=message
            libelle_confirmer="Retirer"
            danger=true
            on_confirmer=retirer
        />
    }
}
