//! Réglage des demandes : démarches ouvertes et publics, services et membres.

use ent_types::demandes::{
    AjoutMembreDto, NatureReglageDto, ReglageNatureDto, ReglageRegistreDto, ReglagesDemandesDto,
    ServiceDto,
};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::libelle_public;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageReglagesDemandes() -> impl IntoView {
    let reglages = LocalResource::new(|| async { session::client().demandes_reglages().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglages.refetch()));
    view! {
        <Title text="Réglage des demandes"/>
        <EnTetePage
            titre="Réglage des demandes".to_string()
            sous_titre="Les démarches proposées, qui peut les faire et quel service les reçoit.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || match reglages.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglages.refetch())/>
            }.into_any(),
            Some(Ok(r)) => view! { <Reglages r=r ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Reglages(r: ReglagesDemandesDto, ecriture: Ecriture) -> impl IntoView {
    let ReglagesDemandesDto {
        natures,
        services,
        agents,
        registre,
    } = r;
    let nom_visible = RwSignal::new(registre.nom_visible);
    let conservation = RwSignal::new(registre.conservation_mois.to_string());
    // (durée demandée, fiches qui seraient effacées) tant que la confirmation est attendue.
    let a_confirmer = RwSignal::new(None::<(u32, u32)>);
    let enregistrer_registre = move |conservation_mois: u32, effacement_confirme: bool| {
        let r = ReglageRegistreDto {
            nom_visible: nom_visible.get_untracked(),
            conservation_mois,
            effacement_confirme,
        };
        ecriture.lancer(async move {
            session::client()
                .demandes_regler_registre(&r)
                .await
                .map(|_| "Réglage du registre enregistré.".to_string())
        });
    };
    let choix_services: Vec<(String, String)> = services
        .iter()
        .map(|s| (s.code.clone(), s.libelle.clone()))
        .collect();
    let choix_agents: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisissez une personne".to_string()))
            .chain(agents.into_iter().map(|a| (a.id.to_string(), a.nom)))
            .collect();
    let nouveau = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="reg-demarches" class="classe-section">
            <h2 id="reg-demarches">"Démarches"</h2>
            <ul class="ui-liste" aria-label="Démarches">
                {natures.into_iter().map(|n| view! { <LigneNature n=n services=choix_services.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
        </section>
        <section aria-labelledby="reg-registre" class="classe-section">
            <h2 id="reg-registre">"Registre santé et sécurité"</h2>
            <label class="ui-case">
                <input type="checkbox" prop:checked=move || nom_visible.get() on:change=move |ev| nom_visible.set(event_target_checked(&ev))/>
                <span>"Afficher le nom de l'agent à tout le personnel (la direction et le service le voient toujours)"</span>
            </label>
            <ChampTexte id="reg-conservation" libelle="Conservation d'une fiche close, en mois (12 à 240)" valeur=conservation/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let Ok(mois) = conservation.get_untracked().trim().parse::<u32>() else { return };
                leptos::task::spawn_local(async move {
                    match session::client().demandes_effet_conservation(mois).await {
                        Ok(e) if e.fiches > 0 => a_confirmer.set(Some((mois, e.fiches))),
                        // Sans effet, ou durée refusée : le serveur répond à l'enregistrement.
                        _ => {
                            a_confirmer.set(None);
                            enregistrer_registre(mois, false);
                        }
                    }
                });
            })>"Enregistrer le réglage du registre"</Bouton>
            {move || a_confirmer.get().map(|(mois, fiches)| view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("Avec {mois} mois, {fiches} fiche(s) ancienne(s) seront effacées définitivement.")/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    a_confirmer.set(None);
                    enregistrer_registre(mois, true);
                })>"Confirmer l'effacement"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_confirmer.set(None))>"Annuler"</Bouton>
            })}
        </section>
        <section aria-labelledby="reg-services" class="classe-section">
            <h2 id="reg-services">"Services"</h2>
            <ul class="ui-liste" aria-label="Services">
                {services.into_iter().map(|s| view! { <LigneService s=s agents=choix_agents.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
            <ChampTexte id="reg-nouveau" libelle="Nouveau service" valeur=nouveau/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let libelle = nouveau.get_untracked();
                if libelle.trim().is_empty() {
                    ecriture.manque("Indiquez un libellé.");
                    return;
                }
                ecriture.lancer(async move {
                    session::client().demandes_creer_service(libelle).await.map(|_| "Service créé.".to_string())
                });
            })>"Créer le service"</Bouton>
        </section>
    }
}

#[component]
fn LigneNature(
    n: NatureReglageDto,
    services: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let actif = RwSignal::new(n.actif);
    let service = RwSignal::new(n.file_code.clone());
    let publics: Vec<(String, RwSignal<bool>)> = n
        .publics_possibles
        .iter()
        .map(|p| (p.clone(), RwSignal::new(n.publics.contains(p))))
        .collect();
    let cases = publics.clone();
    let publics = StoredValue::new(publics);
    let code = n.code.clone();
    let libelle = n.libelle.clone();
    let accessible = format!("Enregistrer : {libelle}");
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <label class="ui-case">
                    <input type="checkbox" prop:checked=move || actif.get() on:change=move |ev| actif.set(event_target_checked(&ev))/>
                    <span class="ui-liste__titre">{libelle}</span>
                </label>
                <div>
                    {cases.into_iter().map(|(p, v)| view! {
                        <label class="ui-case">
                            <input type="checkbox" prop:checked=move || v.get() on:change=move |ev| v.set(event_target_checked(&ev))/>
                            <span>{libelle_public(&p)}</span>
                        </label>
                    }).collect_view()}
                </div>
                <Selection id=format!("reg-service-{}", n.code) libelle="Reçue par" valeur=service options=services/>
            </div>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=accessible
                on_click=Callback::new(move |_| {
                    let r = ReglageNatureDto {
                        actif: actif.get_untracked(),
                        publics: publics.get_value().into_iter().filter(|(_, v)| v.get_untracked()).map(|(p, _)| p).collect(),
                        file_code: service.get_untracked(),
                    };
                    let code = code.clone();
                    ecriture.lancer(async move {
                        session::client().demandes_regler_nature(&code, &r).await.map(|_| "Démarche enregistrée.".to_string())
                    });
                })>"Enregistrer"</Bouton>
        </li>
    }
}

#[component]
fn LigneService(s: ServiceDto, agents: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let choisi = RwSignal::new(String::new());
    let responsable = RwSignal::new(false);
    let id = s.id;
    let membres = if s.membres.is_empty() {
        "Personne pour le moment : les demandes vont au service de repli.".to_string()
    } else {
        s.membres.join(", ")
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{s.libelle.clone()}</span>
                <span class="ui-liste__detail">{membres}</span>
                <ul>
                    {s.regles.into_iter().map(|r| {
                        let rid = r.id;
                        let texte = if r.responsable { format!("{} (responsable)", r.libelle) } else { r.libelle.clone() };
                        let accessible = format!("Retirer {texte}");
                        view! {
                            <li>
                                <span>{texte}</span>
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=accessible
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().demandes_retirer_regle(rid).await.map(|_| "Membre retiré.".to_string())
                                    }))>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <Selection id=format!("reg-agent-{id}") libelle="Ajouter un membre" valeur=choisi options=agents/>
                <label class="ui-case">
                    <input type="checkbox" prop:checked=move || responsable.get() on:change=move |ev| responsable.set(event_target_checked(&ev))/>
                    <span>"Responsable du service"</span>
                </label>
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| {
                    let Ok(agent_id) = choisi.get_untracked().parse::<Uuid>() else { return };
                    let m = AjoutMembreDto { agent_id, responsable: responsable.get_untracked() };
                    ecriture.lancer(async move {
                        session::client().demandes_ajouter_membre(id, &m).await.map(|_| "Membre ajouté.".to_string())
                    });
                })>"Ajouter"</Bouton>
            </div>
        </li>
    }
}
