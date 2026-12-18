//! Registre du courrier (socle 7, lots D10 et D12) : `/web/documents/courrier`. Tout le personnel voit « Mon courrier »
//! (les arrivées qui lui sont affectées) ; tenir le registre (enregistrer, affecter, classer, rechercher) exige
//! `documents.courrier.gerer`. Le serveur reste l'autorité : droits, courriers « très sensibles » réservés à la
//! direction et à la personne affectée, ordre des suites (à traiter, traité, classé), recommandés.

pub mod modele;

use ent_types::documents_courrier::{AffectationCourrierBody, CourrierDto, SuiteCourrier};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    composer_arrivee, composer_depart, detail_depart, filtre, libelle_affectation, libelle_sens,
    libelle_sensibilite, libelle_suite, peut_affecter, peut_classer, peut_traiter, titre_ligne,
    ton_suite, trier, ErreurChamp, SaisieFormArrivee, SaisieFormDepart, MODES, SENSIBILITES,
};

fn opts_sensibilite() -> Vec<(String, String)> {
    SENSIBILITES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn opts_mode() -> Vec<(String, String)> {
    MODES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

fn options(liste: &[(&str, &str)], premier: &str) -> Vec<(String, String)> {
    std::iter::once((String::new(), premier.to_string()))
        .chain(liste.iter().map(|(c, l)| (c.to_string(), l.to_string())))
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Geste {
    Traiter,
    Classer,
    MAffecter,
}

#[component]
pub fn PageRegistreCourrier() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Registre du courrier"/>
        <EnTetePage
            surtitre="Documents".to_string()
            titre="Registre du courrier".to_string()
            sous_titre="Courriers arrivés et départs : numéro, affectation, suite, recommandés.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(moi)) => view! { <Registre moi=moi.user_id/> }.into_any(),
        }}
    }
}

#[component]
fn Registre(moi: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let (sens, suite, texte) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    // Le filtre n'est lu qu'au clic sur « Rechercher » : pas de requête à chaque frappe.
    let applique = RwSignal::new(filtre("", "", ""));
    let mon = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().mon_courrier().await }
    });
    let retard = LocalResource::new(move || {
        let _ = version.get();
        let gerer = moteur.get().peut_gerer_courrier();
        async move {
            if gerer {
                session::client().courriers_en_retard().await
            } else {
                Ok(Vec::new())
            }
        }
    });
    let registre = LocalResource::new(move || {
        let _ = version.get();
        let f = applique.get();
        let gerer = moteur.get().peut_gerer_courrier();
        async move {
            if gerer {
                session::client().courriers(&f).await
            } else {
                Ok(Vec::new())
            }
        }
    });
    let ouvert_arrivee = RwSignal::new(false);
    let ouvert_depart = RwSignal::new(false);
    let geste = Callback::new(move |(id, g, c): (Uuid, Geste, CourrierDto)| {
        let _ = c;
        ecriture.lancer(async move {
            match g {
                Geste::Traiter => {
                    session::client()
                        .changer_suite_courrier(id, SuiteCourrier::Traite)
                        .await?;
                    Ok("Courrier marqué traité.".to_string())
                }
                Geste::Classer => {
                    session::client()
                        .changer_suite_courrier(id, SuiteCourrier::Classe)
                        .await?;
                    Ok("Courrier classé.".to_string())
                }
                Geste::MAffecter => {
                    session::client()
                        .affecter_courrier(
                            id,
                            &AffectationCourrierBody {
                                user_id: Some(moi),
                                service: None,
                            },
                        )
                        .await?;
                    Ok("Courrier affecté à vous.".to_string())
                }
            }
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().peut_gerer_courrier().then(|| view! {
            <div class="ui-barre-action" role="region" aria-label="Enregistrer un courrier">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert_arrivee.set(true))>"Enregistrer un courrier arrivé"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert_depart.set(true))>"Enregistrer un départ"</Bouton>
            </div>
            {move || match retard.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <Alerte niveau=Niveau::Avertissement titre=format!("{} courrier(s) à traiter depuis plus de 8 jours", l.len())>
                        <ul>{l.iter().map(|c| view! { <li>{titre_ligne(c)}</li> }).collect_view()}</ul>
                    </Alerte>
                }.into_any(),
                _ => ().into_any(),
            }}
        })}
        <section aria-labelledby="cr-mon">
            <h2 id="cr-mon" class="vs-section-titre">"Mon courrier à traiter"</h2>
            {move || match mon.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de votre courrier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mon.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à traiter" message="Aucun courrier ne vous est affecté pour le moment."/> }.into_any(),
                Some(Ok(l)) => view! { <ListeCourriers courriers=l moi=moi gerer=moteur.get().peut_gerer_courrier() geste=geste/> }.into_any(),
            }}
        </section>
        {move || moteur.get().peut_gerer_courrier().then(|| view! {
            <section aria-labelledby="cr-registre">
                <h2 id="cr-registre" class="vs-section-titre">"Registre"</h2>
                <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| {
                    ev.prevent_default();
                    applique.set(filtre(&sens.get_untracked(), &suite.get_untracked(), &texte.get_untracked()));
                }>
                    <Selection id="cr-f-sens" libelle="Sens" valeur=sens options=options(&[("arrivee", "Arrivées"), ("depart", "Départs")], "Tous")/>
                    <Selection id="cr-f-suite" libelle="Suite" valeur=suite options=options(&[("a_traiter", "À traiter"), ("traite", "Traités"), ("classe", "Classés")], "Toutes")/>
                    <ChampTexte id="cr-f-texte" libelle="Numéro, correspondant ou objet" valeur=texte genre="search"/>
                    <Bouton soumettre=true>"Rechercher"</Bouton>
                </form>
                {move || match registre.get() {
                    None => view! { <Squelette lignes=4 libelle="Chargement du registre…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun courrier" message="Aucun courrier ne correspond."/> }.into_any(),
                    Some(Ok(l)) => view! { <ListeCourriers courriers=trier(l) moi=moi gerer=true geste=geste/> }.into_any(),
                }}
            </section>
            <DialogueArrivee ouvert=ouvert_arrivee ecriture=ecriture moi=moi/>
            <DialogueDepart ouvert=ouvert_depart ecriture=ecriture/>
        })}
    }
}

#[component]
fn ListeCourriers(
    courriers: Vec<CourrierDto>,
    moi: Uuid,
    gerer: bool,
    geste: Callback<(Uuid, Geste, CourrierDto)>,
) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {courriers.into_iter().map(|c| {
                let mien = c.affecte_a_user_id == Some(moi);
                let traiter = peut_traiter(&c) && (gerer || mien);
                let classer = peut_classer(&c) && (gerer || mien);
                let affecter = gerer && peut_affecter(&c) && !mien;
                let (id, c_t, c_c, c_a) = (c.id, c.clone(), c.clone(), c.clone());
                let titre = titre_ligne(&c);
                let detail = detail_depart(&c);
                let dates = format!(
                    "{} — {} — {}",
                    libelle_sens(&c.sens),
                    c.date_courrier.format("%d/%m/%Y"),
                    libelle_sensibilite(&c.sensibilite)
                );
                let qui = (c.sens == "arrivee").then(|| libelle_affectation(&c, Some(moi)));
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{titre.clone()}</span>
                            <span class="texte-attenue">{dates}</span>
                            {detail.map(|d| view! { <span class="texte-attenue">{d}</span> })}
                            {qui.map(|q| view! { <span class="texte-attenue">{format!("Affecté à : {q}")}</span> })}
                        </div>
                        <Badge libelle=libelle_suite(&c.suite) ton=ton_suite(&c.suite)/>
                        {(c.sensibilite == "C3").then(|| view! { <Badge libelle="Très sensible" ton=TonEtat::Mal/> })}
                        {traiter.then(|| view! {
                            <Bouton variante=Variante::Primaire libelle_accessible=format!("Marquer traité : {titre}")
                                on_click=Callback::new(move |_| geste.run((id, Geste::Traiter, c_t.clone())))>"Marquer traité"</Bouton>
                        })}
                        {classer.then(|| view! {
                            <Bouton variante=Variante::Secondaire libelle_accessible=format!("Classer : {}", titre_ligne(&c_c))
                                on_click=Callback::new(move |_| geste.run((id, Geste::Classer, c_c.clone())))>"Classer"</Bouton>
                        })}
                        {affecter.then(|| view! {
                            <Bouton variante=Variante::Discret libelle_accessible=format!("M'affecter : {}", titre_ligne(&c_a))
                                on_click=Callback::new(move |_| geste.run((id, Geste::MAffecter, c_a.clone())))>"Me l'affecter"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn DialogueArrivee(ouvert: RwSignal<bool>, ecriture: Ecriture, moi: Uuid) -> impl IntoView {
    let (date, correspondant, objet, sensibilite, service) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new("C1".to_string()),
        RwSignal::new(String::new()),
    );
    let a_moi = RwSignal::new(false);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisieFormArrivee {
            date: date.get_untracked(),
            correspondant: correspondant.get_untracked(),
            objet: objet.get_untracked(),
            sensibilite: sensibilite.get_untracked(),
            service: service.get_untracked(),
            a_moi: a_moi.get_untracked(),
        };
        match composer_arrivee(&saisie, Some(moi)) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    let c = session::client()
                        .enregistrer_courrier_arrive(&corps)
                        .await?;
                    Ok(format!("Courrier enregistré sous le numéro {}.", c.numero))
                });
                ouvert.set(false);
                correspondant.set(String::new());
                objet.set(String::new());
                date.set(String::new());
                service.set(String::new());
                a_moi.set(false);
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Enregistrer un courrier arrivé" id="dlg-courrier-arrivee">
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                <ChampTexte id="cr-correspondant" libelle="Correspondant (expéditeur)" valeur=correspondant requis=true erreur=erreur_de(erreurs, "cr-correspondant")/>
                <ChampTexte id="cr-objet" libelle="Objet (en quelques mots, jamais le contenu)" valeur=objet requis=true erreur=erreur_de(erreurs, "cr-objet")/>
                <Selection id="cr-sensibilite" libelle="Sensibilité" valeur=sensibilite options=opts_sensibilite() requis=true erreur=erreur_de(erreurs, "cr-sensibilite")/>
                <ChampTexte id="cr-date" libelle="Date de réception (facultatif, aujourd'hui par défaut)" valeur=date genre="date" erreur=erreur_de(erreurs, "cr-date")/>
                <ChampTexte id="cr-service" libelle="Service destinataire (facultatif)" valeur=service erreur=erreur_de(erreurs, "cr-service")/>
                <ent_web_ui::Case id="cr-a-moi" libelle="Me l'affecter (obligatoire pour un courrier très sensible, réservé à la direction)" coche=a_moi/>
                {move || erreur_de(erreurs, "cr-a-moi").get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueDepart(ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let (date, correspondant, objet, sensibilite, mode, numero) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new("C2".to_string()),
        RwSignal::new("lettre".to_string()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisieFormDepart {
            date: date.get_untracked(),
            correspondant: correspondant.get_untracked(),
            objet: objet.get_untracked(),
            sensibilite: sensibilite.get_untracked(),
            mode: mode.get_untracked(),
            recommande_numero: numero.get_untracked(),
        };
        match composer_depart(&saisie) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    let c = session::client().enregistrer_courrier_parti(&corps).await?;
                    Ok(format!("Départ enregistré sous le numéro {}.", c.numero))
                });
                ouvert.set(false);
                correspondant.set(String::new());
                objet.set(String::new());
                date.set(String::new());
                numero.set(String::new());
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Enregistrer un courrier parti" id="dlg-courrier-depart">
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                <ChampTexte id="cr-correspondant-d" libelle="Destinataire" valeur=correspondant requis=true erreur=erreur_de(erreurs, "cr-correspondant")/>
                <ChampTexte id="cr-objet-d" libelle="Objet (en quelques mots, jamais le contenu)" valeur=objet requis=true erreur=erreur_de(erreurs, "cr-objet")/>
                <Selection id="cr-sensibilite-d" libelle="Sensibilité" valeur=sensibilite options=opts_sensibilite() requis=true erreur=erreur_de(erreurs, "cr-sensibilite")/>
                <Selection id="cr-mode" libelle="Mode d'envoi" valeur=mode options=opts_mode() requis=true erreur=erreur_de(erreurs, "cr-mode")/>
                {move || (mode.get() == "recommande_ar").then(|| view! {
                    <ChampTexte id="cr-recommande" libelle="Numéro du recommandé" valeur=numero requis=true erreur=erreur_de(erreurs, "cr-recommande")/>
                })}
                <ChampTexte id="cr-date-d" libelle="Date d'envoi (facultatif, aujourd'hui par défaut)" valeur=date genre="date" erreur=erreur_de(erreurs, "cr-date")/>
                <div class="ra-actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
