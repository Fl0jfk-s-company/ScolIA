//! Courriers postaux d'absence et numéros faux (socle 12, AS-129 et AS-159). La vie scolaire prépare, une personne
//! habilitée décide, la lettre s'imprime puis se note « postée ». Le serveur décide des droits (`assiduite.suivre`,
//! `assiduite.signaler`) ; la lettre ne dit jamais le motif.

use ent_types::assiduite::{CourrierAFaireDto, NumeroFauxDto};
use ent_web_ui::{Badge, Bouton, Confirmation, EtatVide, Squelette, Taille, TonEtat, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_heure_paris;

fn libelle_nature(n: &str) -> &'static str {
    match n {
        "relance_absence" => "Relance d'absence",
        "avis_absence" => "Avis d'absence",
        _ => "Autre courrier",
    }
}

#[component]
pub fn CourriersEtNumeros() -> impl IntoView {
    view! {
        <Courriers/>
        <NumerosFaux/>
    }
}

#[component]
fn Courriers() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().courriers_a_faire().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="asd-pauses" aria-label="Courriers postaux">
            <h2 class="vs-section-titre">"Courriers postaux"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des courriers…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun courrier en attente" message="Un courrier se prépare depuis la file « Sans réponse »."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| view! { <LigneCourrier c=c ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneCourrier(c: CourrierAFaireDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let decide = c.statut == "valide";
    let confirmer = RwSignal::new(false);
    let abandon = RwSignal::new(false);
    let titre = format!("{} : {}", c.eleve_nom, libelle_nature(&c.nature));
    let detail = format!("Préparé le {}", date_heure_paris(c.prepare_le));
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{titre}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            <Badge libelle=if decide { "Décidé" } else { "À décider" } ton=if decide { TonEtat::Info } else { TonEtat::Avertissement }/>
            {if decide {
                view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            let octets = session::client().telecharger_export(&format!("/assiduite/courriers/{id}/lettre")).await?;
                            enregistrer_telechargement("courrier.pdf", "application/pdf", &octets).map_err(ent_web_api::ApiError::Invalide)?;
                            Ok("Lettre prête : imprimez le fichier téléchargé.".to_string())
                        }))>
                        "Imprimer la lettre"
                    </Bouton>
                    <Bouton taille=Taille::Compacte en_cours=ecriture.en_cours
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().avancer_courrier(id, "poster").await?;
                            Ok("Courrier noté comme posté.".to_string())
                        }))>
                        "Noter posté"
                    </Bouton>
                }.into_any()
            } else {
                view! {
                    <Bouton taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>
                        "Décider l'envoi"
                    </Bouton>
                    <Confirmation ouvert=confirmer id=format!("courrier-valider-{id}") titre="Décider ce courrier"
                        message="La lettre pourra être imprimée et postée. Continuer ?"
                        libelle_confirmer="Décider" libelle_annuler="Retour"
                        on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().avancer_courrier(id, "valider").await?;
                            Ok("Courrier décidé : la lettre est prête à imprimer.".to_string())
                        }))/>
                }.into_any()
            }}
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| abandon.set(true))>
                "Abandonner"
            </Bouton>
            <Confirmation ouvert=abandon id=format!("courrier-abandon-{id}") titre="Abandonner ce courrier"
                message="Le courrier ne partira pas : la famille a été jointe ou le motif est arrivé."
                libelle_confirmer="Abandonner" libelle_annuler="Retour" danger=true
                on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().abandonner_courrier(id, "famille_jointe").await?;
                    Ok("Courrier abandonné.".to_string())
                }))/>
        </li>
    }
}

#[component]
fn NumerosFaux() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().numeros_faux().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="asd-pauses" aria-label="Numéros faux">
            <h2 class="vs-section-titre">"Numéros signalés faux"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des numéros…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun numéro à corriger."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|n| view! { <LigneNumero n=n ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneNumero(n: NumeroFauxDto, ecriture: Ecriture) -> impl IntoView {
    let id = n.contact_id;
    let titre = match &n.personne_nom {
        Some(p) => format!("{} (responsable : {p})", n.eleve_nom),
        None => n.eleve_nom.clone(),
    };
    let detail = format!("Signalé le {}", date_heure_paris(n.cree_le));
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{titre}</span>
                <span class="ui-liste__detail">{detail}</span>
            </div>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().cloturer_numero_faux(id).await?;
                    Ok("Numéro noté comme corrigé.".to_string())
                }))>
                "Numéro corrigé"
            </Bouton>
        </li>
    }
}
