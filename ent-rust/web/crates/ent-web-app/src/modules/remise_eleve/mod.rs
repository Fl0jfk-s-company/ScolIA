//! **Remettre un élève** (`/web/accueil-remise`, socle 4 lot A5, socle 27 AC2) : l'accueil choisit
//! l'élève, voit qui peut le prendre (ni adresse, ni téléphone, ni motif d'interdiction), vérifie la
//! pièce d'identité et enregistre. Le serveur revérifie tout ; un refus est tracé.

pub mod modele;

use ent_types::accueil::{PersonnesAutoriseesDto, RemiseSaisieDto};
use ent_web_ui::{
    Alerte, Bouton, Case, Dialogue, EnTetePage, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::fiche_secours::BoutonFicheSecours;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};
use modele::{bloquee, demande, libelle_motif, message_refus, options_motifs};

#[component]
pub fn PageRemiseEleve() -> impl IntoView {
    let moteur = use_droits_moteur();
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Remettre un élève"/>
        <EnTetePage titre="Remettre un élève".to_string()
            sous_titre="Uniquement à une personne autorisée, pièce d'identité vérifiée.".to_string()/>
        <p><a href="/web/cartes-retrait">"Cartes de retrait"</a></p>
        <BoutonFicheSecours/>
        <RechercheEleve id="remise-eleve" libelle="Élève"
            on_choisir=Callback::new(move |v| eleve.set(Some(v)))/>
        {move || eleve.get().map(|(id, nom)| view! {
            <Remise eleve=id nom=nom apres=Callback::new(move |_| version.update(|v| *v += 1))/>
        })}
        <Show when=move || moteur.with(|d| d.a("accueil.registre"))>
            <Registre version=version/>
        </Show>
    }
}

#[component]
fn Remise(eleve: Uuid, nom: String, apres: Callback<()>) -> impl IntoView {
    let lu = LocalResource::new(move || async move {
        session::client().fam_personnes_autorisees(eleve).await
    });
    view! {
        <section class="classe-section" aria-labelledby="remise-titre">
            <h2 id="remise-titre">{format!("Qui peut prendre {nom} aujourd'hui")}</h2>
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des personnes autorisées…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(p)) => view! { <Formulaire p=p apres=apres/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Formulaire(p: PersonnesAutoriseesDto, apres: Callback<()>) -> impl IntoView {
    let eleve = p.eleve_id;
    let personne = RwSignal::new(String::new());
    let motif = RwSignal::new("fin_de_journee".to_string());
    let piece = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let succes = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let a_confirmer = RwSignal::new(None::<RemiseSaisieDto>);
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, a_confirmer);
    let sans_cible = bloquee(&p);
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(p.autorisees.iter().map(|x| {
        let relation = x
            .relation
            .clone()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();
        (
            x.personne_id.to_string(),
            format!("{} {}{relation}", x.prenom, x.nom),
        )
    }));
    let noms = StoredValue::new(options.clone());
    let interdites: Vec<String> = p
        .interdites
        .iter()
        .map(|x| format!("{} {}", x.prenom, x.nom))
        .collect();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        succes.set(None);
        match demande(
            eleve,
            &personne.get_untracked(),
            &motif.get_untracked(),
            piece.get_untracked(),
        ) {
            Ok(d) => a_confirmer.set(Some(d)),
            Err(m) => erreur.set(Some(m)),
        }
    };
    let confirmer = move |_: ()| {
        let Some(body) = a_confirmer.get_untracked() else {
            return;
        };
        a_confirmer.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().fam_remettre(&body).await;
            en_cours.set(false);
            match r {
                Ok(d) => {
                    succes.set(Some(format!(
                        "Remise enregistrée à {}.",
                        date_heure_paris(d.a)
                    )));
                    personne.set(String::new());
                    piece.set(false);
                    apres.run(());
                }
                Err(e) => {
                    erreur.set(Some(message_refus(&e).unwrap_or_else(|| message_echec(e))));
                    apres.run(());
                }
            }
        });
    };
    view! {
        {(!interdites.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Erreur titre="Ne pas remettre à ces personnes">
                <ul>{interdites.into_iter().map(|n| view! { <li>{n}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || succes.get().map(|m| view! { <Alerte niveau=Niveau::Succes titre=m/> })}
        {if sans_cible {
            view! {
                <Alerte niveau=Niveau::Erreur titre="Aucune remise possible">
                    <p>"Une interdiction est en vigueur sans personne identifiée. Prévenez la direction."</p>
                </Alerte>
            }.into_any()
        } else if options.len() == 1 {
            view! { <p class="texte-attenue">"Aucune personne autorisée n'est enregistrée. Prévenez la direction."</p> }.into_any()
        } else {
            view! {
                <form class="pile" on:submit=envoyer novalidate>
                    <Selection id="remise-personne" libelle="Personne présente" valeur=personne options=options/>
                    <Selection id="remise-motif" libelle="Motif" valeur=motif
                        options=options_motifs()/>
                    <Case id="remise-piece" libelle="J'ai vu la pièce d'identité de la personne" coche=piece/>
                    <Bouton soumettre=true en_cours=en_cours>"Vérifier puis remettre"</Bouton>
                </form>
            }.into_any()
        }}
        <Dialogue ouvert=ouvert titre="Confirmer la remise" id="remise-confirmation">
            {move || a_confirmer.get().map(|d| {
                let id = d.personne_id.to_string();
                let qui = noms.with_value(|n| {
                    n.iter().find(|(i, _)| *i == id).map(|(_, l)| l.clone()).unwrap_or_default()
                });
                view! {
                    <p>{format!("Remettre l'élève à {qui}, motif : {}.", libelle_motif(&d.motif))}</p>
                    {(d.motif != "fin_de_journee").then(|| view! {
                        <p>"L'appel enregistrera une sortie anticipée, pas une absence."</p>
                    })}
                }
            })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton on_click=Callback::new(confirmer)>"Remettre l'élève"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Registre du jour : sans nom (le serveur ne rend que des identifiants), avec lien vers le dossier.
#[component]
fn Registre(version: RwSignal<u32>) -> impl IntoView {
    let lu = LocalResource::new(move || {
        let _ = version.get();
        let jour = aujourdhui();
        async move { session::client().fam_remises(jour, jour).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="remise-registre">
            <h2 id="remise-registre">"Remises d'aujourd'hui"</h2>
            {move || match lu.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du registre…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune remise aujourd'hui."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|r| {
                            let issue = if r.issue == "remis" { "Remis" } else { "Refusé" };
                            let relation = r.relation.map(|x| format!(" à {x}")).unwrap_or_default();
                            let ligne = format!(
                                "{} · {issue}{relation} · {}",
                                date_heure_paris(r.a),
                                libelle_motif(&r.motif)
                            );
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__principal">{ligne}</span>
                                    <a href=format!("/web/eleves/{}/dossier", r.eleve_id)>"Voir l'élève"</a>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
