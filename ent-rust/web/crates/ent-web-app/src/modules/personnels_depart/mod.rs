//! Départ guidé d'un agent (socle 6, lot P11c, PRS-30 et PRS-31) : `/web/personnels/agents/:id/depart`. Réservé à qui
//! détient `personnels.gerer` ; le serveur reste l'autorité (engagement, date, éléments qui commencent après le
//! départ, journal). L'écran planifie, montre le récapitulatif de ce que le départ touche, puis exécute ou annule.

pub mod modele;

use chrono::NaiveDate;
use ent_types::personnels_depart::DepartDto;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    bloque_execution, est_planifie, libelle_acces, libelle_motif, libelle_statut, lignes_recap,
    options_motifs, phrase_blocage, phrase_execution, ton_statut,
};

#[component]
pub fn PageDepartAgent() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    let params = use_params_map();
    let agent = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    view! {
        <Title text="Départ d'un agent"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Départ d'un agent".to_string()
            sous_titre="Planifier le dernier jour, voir ce qui reste ouvert, puis exécuter.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel de l'établissement."/> }.into_any()
            }
            Some(Ok(_)) if !moteur.get().peut_gerer_personnels() => {
                view! { <AccesRefuse message="Le départ d'un agent est réservé à la gestion des personnels."/> }.into_any()
            }
            Some(Ok(_)) => match agent() {
                Some(id) => view! { <Departs agent=id/> }.into_any(),
                None => view! { <EtatVide titre="Agent introuvable" message="L'adresse ne désigne aucun agent."/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Departs(agent: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().departs_agent(agent).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="dpa-section" aria-labelledby="dpa-liste">
            <h2 id="dpa-liste" class="vs-section-titre">"Départs"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des départs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => {
                    view! { <EtatVide titre="Aucun départ" message="Aucun départ n'est planifié pour cet agent."/> }.into_any()
                }
                Some(Ok(l)) => view! {
                    <ul class="dpa-departs">
                        {l.into_iter().map(|d| view! { <Depart depart=d ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <Planification agent=agent ecriture=ecriture/>
    }
}

#[component]
fn Depart(depart: DepartDto, ecriture: Ecriture) -> impl IntoView {
    let id = depart.id;
    let date = depart.date_depart.format("%d/%m/%Y").to_string();
    let planifie = est_planifie(&depart);
    let blocage = phrase_blocage(&depart);
    let bloque = bloque_execution(&depart);
    let confirmer = RwSignal::new(false);
    let message = phrase_execution(&date);
    let executer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client().executer_depart(id).await?;
            Ok("Départ exécuté.".to_string())
        });
    });
    let annuler = move |_| {
        ecriture.lancer(async move {
            session::client().annuler_depart(id).await?;
            Ok("Départ annulé.".to_string())
        });
    };
    view! {
        <li class="dpa-depart">
            <div class="dpa-depart__tete">
                <strong>{format!("Dernier jour : {date}")}</strong>
                <span class="texte-attenue">{libelle_motif(&depart.motif_fin)}</span>
                <Badge libelle=libelle_statut(&depart.statut) ton=ton_statut(&depart.statut)/>
            </div>
            <p class="texte-attenue">{libelle_acces(&depart.recap.acces)}</p>
            <ul class="dpa-recap">
                {lignes_recap(&depart.recap).into_iter().map(|l| view! {
                    <li>
                        <span>{l.libelle}</span>
                        <strong>{l.valeur}</strong>
                        {l.a_traiter.then(|| view! { <Badge libelle="À reprendre" ton=ent_web_ui::TonEtat::Avertissement/> })}
                    </li>
                }).collect_view()}
            </ul>
            {blocage.map(|b| view! { <Alerte niveau=Niveau::Avertissement titre=b/> })}
            {depart.recap.compte_user_id
                .filter(|_| depart.recap.conversations > 0 && !depart.recap.reengage && depart.statut != "annule" && depart.date_depart <= aujourdhui())
                .map(|partant| view! {
                    <ReprendreConversations partant=partant familles=depart.recap.conversations_familles ecriture=ecriture/>
                })}
            {planifie.then(|| view! {
                <div class="dpa-actions">
                    <Bouton
                        variante=Variante::Danger
                        desactive=bloque
                        on_click=Callback::new(move |_| confirmer.set(true))
                    >
                        "Exécuter le départ"
                    </Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(annuler)>
                        "Annuler le départ"
                    </Bouton>
                </div>
            })}
            <ConfirmationDetaillee
                ouvert=confirmer
                id=format!("dpa-exec-{id}")
                titre="Exécuter le départ"
                message=Signal::derive(move || message.clone())
                libelle_confirmer="Exécuter le départ"
                danger=true
                on_confirmer=executer
            />
        </li>
    }
}

/// Confier les conversations de la personne qui part à un collègue (réservé à la direction : le serveur décide).
/// Les fils famille et élève changent de main avec un message neutre ; les fils internes sont clos.
#[component]
fn ReprendreConversations(partant: Uuid, familles: i64, ecriture: Ecriture) -> impl IntoView {
    let demander = RwSignal::new(false);
    let annuaire =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let successeur = RwSignal::new(String::new());
    let confier = Callback::new(move |_| {
        let Ok(vers) = Uuid::parse_str(&successeur.get_untracked()) else {
            ecriture.manque("Choisissez la personne qui prend la suite.");
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .msg_confier_conversations(partant, vers)
                .await?;
            Ok("Conversations confiées.".to_string())
        });
    });
    view! {
        {move || match annuaire.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des collègues…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annuaire.refetch())/> }.into_any(),
            Some(Ok(a)) => {
                let mut options = vec![(String::new(), "Choisir un collègue".to_string())];
                options.extend(a.into_iter().filter_map(|p| {
                    p.user_id.filter(|u| *u != partant).map(|u| (u.to_string(), p.nom_affiche))
                }));
                view! {
                    <div class="dpa-actions">
                        <Selection id=format!("dpa-succ-{partant}") libelle="Confier ses conversations à" valeur=successeur options=options/>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            if !successeur.get_untracked().is_empty() {
                                demander.set(true);
                            }
                        })>"Confier les conversations"</Bouton>
                    </div>
                    <ConfirmationDetaillee
                        ouvert=demander
                        id=format!("dpa-conv-{partant}")
                        titre="Confier les conversations"
                        message=Signal::derive(move || format!(
                            "{familles} conversation(s) avec des familles ou des élèves recevront un message disant que la personne a quitté l'établissement. Les conversations internes seront closes. Ce n'est pas réversible."
                        ))
                        libelle_confirmer="Confier"
                        danger=true
                        on_confirmer=confier
                    />
                }.into_any()
            }
        }}
    }
}

#[component]
fn Planification(agent: Uuid, ecriture: Ecriture) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let motif = RwSignal::new("fin_contrat".to_string());
    let erreur_date = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(jour) = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d") else {
            erreur_date.set(Some("Indiquez le dernier jour de l'agent.".into()));
            return;
        };
        erreur_date.set(None);
        let code = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .planifier_depart(agent, jour, &code)
                .await?;
            Ok("Départ planifié : le récapitulatif est affiché ci-dessus.".to_string())
        });
    };
    view! {
        <section class="dpa-section" aria-labelledby="dpa-planifier">
            <h2 id="dpa-planifier" class="vs-section-titre">"Planifier un départ"</h2>
            <form class="dpa-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="dpa-date" libelle="Dernier jour" genre="date" valeur=date requis=true erreur=erreur_date/>
                <Selection id="dpa-motif" libelle="Motif" valeur=motif options=options_motifs() requis=true/>
                <div class="dpa-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                        "Planifier le départ"
                    </Bouton>
                </div>
            </form>
        </section>
    }
}
