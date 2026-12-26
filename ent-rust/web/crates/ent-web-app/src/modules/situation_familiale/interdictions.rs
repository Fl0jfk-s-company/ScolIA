//! Interdictions de remise, de communication, de visite ou de contact : poser et lever.

use ent_types::dossier::{ContactUrgenceDto, InterdictionBody, InterdictionDto, ResponsableDto};
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, Confirmation, Dialogue, Niveau, Selection, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    interdiction, libelle, nom_responsable, options, SaisieInterdiction, FONDEMENTS_INTERDICTION,
    OBJETS,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn Interdictions(
    eleve: Uuid,
    responsables: Vec<ResponsableDto>,
    contacts: Vec<ContactUrgenceDto>,
    liste: Vec<InterdictionDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let moteur = use_droits_moteur();
    let a_lever = RwSignal::new(None::<(Uuid, String)>);
    let d_lever = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(d_lever, a_lever);
    let mut personnes: Vec<(String, String)> = Vec::new();
    for r in &responsables {
        personnes.push((
            r.personne.id.to_string(),
            format!("{} ({})", nom_responsable(r), r.lien),
        ));
    }
    for c in &contacts {
        let id = c.personne.id.to_string();
        if !personnes.iter().any(|(i, _)| *i == id) {
            let nom = format!(
                "{} {}",
                c.personne.prenom.clone().unwrap_or_default(),
                c.personne.nom.to_uppercase()
            );
            personnes.push((id, format!("{} (contact)", nom.trim())));
        }
    }
    let personnes = StoredValue::new(personnes);
    view! {
        <section class="classe-section" aria-labelledby="sf-interdits">
            <h2 id="sf-interdits">"Interdictions"</h2>
            <RetourEcriture ecriture=ecriture/>
            {if liste.is_empty() {
                view! { <p class="texte-attenue">"Aucune interdiction en cours visible."</p> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {liste.into_iter().map(|i| {
                            let quoi = i.objet.iter().map(|o| libelle(&OBJETS, o).to_string()).collect::<Vec<_>>().join(", ");
                            let periode = match i.au {
                                Some(au) => format!("du {} au {}", i.du.format("%d/%m/%Y"), au.format("%d/%m/%Y")),
                                None => format!("depuis le {}", i.du.format("%d/%m/%Y")),
                            };
                            let id = i.id;
                            let qui = i.personne_libelle.clone();
                            let acces = format!("Lever l'interdiction visant {qui}");
                            let fondement = i.fondement.clone().map(|f| libelle(&FONDEMENTS_INTERDICTION, &f).to_string());
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} : {quoi}", i.personne_libelle)}</span>
                                        <span class="ui-liste__detail">{format!("{periode}. {}", i.consigne)}</span>
                                        {fondement.map(|f| view! { <span class="ui-liste__detail">{f}</span> })}
                                    </div>
                                    <Show when=move || moteur.with(|d| d.a("remise.interdire"))>
                                        <Bouton variante=Variante::Discret libelle_accessible=acces.clone()
                                            on_click={let q = qui.clone(); Callback::new(move |_| a_lever.set(Some((id, q.clone()))))}>
                                            "Lever"
                                        </Bouton>
                                    </Show>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            <Show when=move || moteur.with(|d| d.a("remise.interdire"))>
                <Poser eleve=eleve personnes=personnes.get_value() ecriture=ecriture/>
            </Show>
            <Dialogue ouvert=d_lever titre="Lever une interdiction" id="sf-lever">
                {move || a_lever.get().map(|(id, qui)| view! {
                    <Levee id=id qui=qui ouvert=d_lever ecriture=ecriture/>
                })}
            </Dialogue>
        </section>
    }
}

#[component]
fn Levee(id: Uuid, qui: String, ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked().trim().to_string();
        if m.chars().count() < 3 {
            return erreur.set(Some("Indiquez pourquoi l'interdiction est levée.".into()));
        }
        ouvert.set(false);
        ecriture.lancer(async move {
            session::client().fam_lever_interdiction(id, m).await?;
            Ok("Interdiction levée.".to_string())
        });
    };
    view! {
        <form class="pile" on:submit=envoyer novalidate>
            <p>{format!("L'accueil, les sorties et les envois ne bloqueront plus {qui}.")}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ZoneTexte id="sf-lever-motif" libelle="Motif de la levée" valeur=motif requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger soumettre=true>"Lever l'interdiction"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Poser(eleve: Uuid, personnes: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let personne = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let fondement = RwSignal::new(String::new());
    let consigne = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let cases: Vec<(String, String, RwSignal<bool>)> = OBJETS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string(), RwSignal::new(false)))
        .collect();
    let choix = StoredValue::new(cases.clone());
    let erreur = RwSignal::new(None::<String>);
    let pret = RwSignal::new(None::<InterdictionBody>);
    let confirmation = RwSignal::new(false);
    let preparer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let saisie = SaisieInterdiction {
            personne: personne.get_untracked(),
            nom: nom.get_untracked(),
            objets: choix.with_value(|c| {
                c.iter()
                    .filter(|(_, _, s)| s.get_untracked())
                    .map(|(code, _, _)| code.clone())
                    .collect()
            }),
            fondement: fondement.get_untracked(),
            consigne: consigne.get_untracked(),
            motif: motif.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
        };
        match interdiction(&saisie) {
            Ok(b) => {
                pret.set(Some(b));
                confirmation.set(true);
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    let confirmer = Callback::new(move |_| {
        confirmation.set(false);
        let Some(body) = pret.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .fam_poser_interdiction(eleve, &body)
                .await?;
            Ok("Interdiction enregistrée.".to_string())
        });
    });
    let mut liste = vec![(String::new(), "Une autre personne (à nommer)".to_string())];
    liste.extend(personnes);
    view! {
        <h3>"Poser une interdiction"</h3>
        <form class="pile" on:submit=preparer novalidate>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Selection id="int-personne" libelle="Personne visée" valeur=personne options=liste/>
            <Show when=move || personne.with(String::is_empty)>
                <ChampTexte id="int-nom" libelle="Nom de la personne" valeur=nom autocomplete="off"/>
            </Show>
            <fieldset class="pile">
                <legend>"Ce qui est interdit"</legend>
                {cases.into_iter().map(|(code, l, coche)| view! {
                    <Case id=format!("int-{code}") libelle=l coche=coche/>
                }).collect_view()}
            </fieldset>
            <Selection id="int-fondement" libelle="Fondement" valeur=fondement options=options("Choisir…", &FONDEMENTS_INTERDICTION)/>
            <ZoneTexte id="int-consigne" libelle="Consigne pour l'accueil" valeur=consigne requis=true
                aide="Ce que l'accueil doit faire. Sans motif."/>
            <ZoneTexte id="int-motif" libelle="Motif (réservé au personnel habilité)" valeur=motif/>
            <ChampTexte id="int-du" libelle="À partir du (aujourd'hui par défaut)" valeur=du genre="date"/>
            <ChampTexte id="int-au" libelle="Jusqu'au (sans fin par défaut)" valeur=au genre="date"/>
            <Bouton soumettre=true>"Vérifier puis enregistrer"</Bouton>
        </form>
        <Confirmation ouvert=confirmation id="int-confirmer" titre="Poser cette interdiction ?"
            message="Elle s'applique tout de suite à la remise de l'élève et aux sorties. Une interdiction de communication coupe aussi ce que la personne lit dans son espace."
            libelle_confirmer="Poser l'interdiction" libelle_annuler="Retour" danger=true on_confirmer=confirmer/>
    }
}
