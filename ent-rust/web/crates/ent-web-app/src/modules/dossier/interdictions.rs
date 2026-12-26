//! Interdictions de remise ou de contact d'un élève : affichage, pose et levée.
//!
//! Le serveur décide qui les voit et qui les pose (action `remise.interdire`), coupe les accès du
//! responsable visé et garde la trace : rien n'est effacé, une interdiction se lève avec un motif.

use ent_web_api::{InterdictionDto, ResponsableDto};
use ent_web_ui::{
    use_notifications, Alerte, Bouton, Case, ChampTexte, Dialogue, Niveau, Selection, Taille,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::{
    corps_interdiction, libelle_objet_interdiction, nom_personne, valider_motif,
    SaisieInterdiction, FONDEMENTS_INTERDICTION, OBJETS_INTERDICTION,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::{navigation, reconnexion, session};

fn message_echec(e: ent_web_api::ApiError) -> String {
    match e {
        ent_web_api::ApiError::NonConnecte => {
            reconnexion::signaler_session_perdue();
            reconnexion::MESSAGE_SESSION_EXPIREE.into()
        }
        autre => autre.message_utilisateur(),
    }
}

#[component]
pub fn Interdictions(
    eleve_id: Uuid,
    liste: Vec<InterdictionDto>,
    responsables: Vec<ResponsableDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let peut_poser = Memo::new(move |_| moteur.with(|d| d.a("remise.interdire")));
    let poser = RwSignal::new(false);
    let a_lever = RwSignal::new(None::<(Uuid, String)>);
    let personnes: Vec<(String, String)> = responsables
        .iter()
        .map(|r| (r.personne.id.to_string(), nom_personne(&r.personne)))
        .collect();

    let bloc = (!liste.is_empty()).then(|| {
        view! {
            <Alerte niveau=Niveau::Erreur titre="Interdictions en cours">
                <ul>{liste.into_iter().map(|i| {
                    let periode = match i.au {
                        Some(au) => format!("du {} au {}", i.du.format("%d/%m/%Y"), au.format("%d/%m/%Y")),
                        None => format!("depuis le {}", i.du.format("%d/%m/%Y")),
                    };
                    let nature = if i.bloquante { "" } else { " (signalement à vérifier, non bloquant)" };
                    let objets = i.objet.iter().map(|o| libelle_objet_interdiction(o).to_string()).collect::<Vec<_>>().join(", ");
                    let id = i.id;
                    let nom = StoredValue::new(i.personne_libelle.clone());
                    view! {
                        <li>
                            <strong>{i.personne_libelle}</strong>
                            {format!(" : {objets}, {periode}{nature}. ")}
                            {i.consigne}
                            <Show when=move || peut_poser.get()>
                                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| a_lever.set(Some((id, nom.get_value()))))>"Lever"</Bouton>
                            </Show>
                        </li>
                    }
                }).collect_view()}</ul>
                <p>"Un responsable visé par une interdiction ne lit rien dans son espace, sauf ce que la direction lui rouvre dans le tableau des responsables."</p>
                <Show when=move || peut_poser.get()>
                    <a href=navigation::RESPONSABLES_INTERDITS>"Règle générale pour tous les parents visés"</a>
                </Show>
            </Alerte>
        }
    });
    view! {
        {bloc}
        <Show when=move || peut_poser.get()>
            <p><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| poser.set(true))>"Poser une interdiction"</Bouton></p>
        </Show>
        <DialoguePoser ouvert=poser eleve_id=eleve_id personnes=personnes recharger=recharger/>
        <DialogueLever cible=a_lever recharger=recharger/>
    }
}

#[component]
fn DialoguePoser(
    ouvert: RwSignal<bool>,
    eleve_id: Uuid,
    personnes: Vec<(String, String)>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let personne = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let cases: Vec<(&'static str, &'static str, RwSignal<bool>)> = OBJETS_INTERDICTION
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(*c == "remise")))
        .collect();
    let cases_saisie = StoredValue::new(cases.clone());
    let fondement = RwSignal::new(String::new());
    let consigne = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let saisie = SaisieInterdiction {
            personne: personne.get_untracked(),
            nom_libre: nom.get_untracked(),
            objets: cases_saisie.with_value(|c| {
                c.iter()
                    .filter(|(_, _, s)| s.get_untracked())
                    .map(|(code, _, _)| *code)
                    .collect()
            }),
            fondement: fondement.get_untracked(),
            consigne: consigne.get_untracked(),
            motif: motif.get_untracked(),
            du: du.get_untracked(),
            au: au.get_untracked(),
        };
        let b = match corps_interdiction(&saisie) {
            Ok(b) => b,
            Err(e) => return erreur.set(Some(e)),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().poser_interdiction(eleve_id, &b).await;
            en_cours.set(false);
            match r {
                Ok(_) => {
                    notifications.succes("Interdiction enregistrée.".to_string());
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let mut choix = vec![(
        String::new(),
        "Une autre personne (nom ci-dessous)".to_string(),
    )];
    choix.extend(personnes);
    let fondements: Vec<(String, String)> = std::iter::once((String::new(), "Choisir".to_string()))
        .chain(
            FONDEMENTS_INTERDICTION
                .iter()
                .map(|(c, l)| (c.to_string(), l.to_string())),
        )
        .collect();
    view! {
        <Dialogue ouvert=ouvert titre="Poser une interdiction" id="fiche-interdiction">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                <p>"Elle s'applique dès l'enregistrement : la personne visée perd ses accès et l'accueil voit la consigne."</p>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Selection id="interdiction-personne" libelle="Personne visée" valeur=personne options=choix/>
                <Show when=move || personne.with(String::is_empty)>
                    <ChampTexte id="interdiction-nom" libelle="Nom de la personne" valeur=nom autocomplete="off"/>
                </Show>
                <fieldset>
                    <legend>"Ce qui est interdit"</legend>
                    {cases.into_iter().map(|(code, libelle, s)| view! { <Case id=format!("interdiction-{code}") libelle=libelle coche=s/> }).collect_view()}
                </fieldset>
                <Selection id="interdiction-fondement" libelle="Fondement" valeur=fondement options=fondements requis=true/>
                <ZoneTexte id="interdiction-consigne" libelle="Consigne pour l'accueil" valeur=consigne requis=true
                    aide="Ce que doit faire la personne qui voit arriver celle qui est visée. 300 caractères au plus."/>
                <ZoneTexte id="interdiction-motif" libelle="Motif (facultatif)" valeur=motif
                    aide="Visible du seul personnel habilité ; jamais transmis aux familles."/>
                <ChampTexte id="interdiction-du" libelle="À partir du (vide : aujourd'hui)" valeur=du genre="date"/>
                <ChampTexte id="interdiction-au" libelle="Jusqu'au (vide : sans fin prévue)" valeur=au genre="date"/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Danger soumettre=true en_cours=en_cours>"Poser l'interdiction"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueLever(
    cible: RwSignal<Option<(Uuid, String)>>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let ouvert = RwSignal::new(false);
    crate::noyau::dialogue::lier_ouverture(ouvert, cible);
    // Fermer au clavier oublie la cible, sinon le même bouton ne rouvrirait pas.
    Effect::new(move |avant: Option<bool>| {
        let maintenant = ouvert.get();
        if avant == Some(true) && !maintenant {
            cible.set(None);
        }
        maintenant
    });
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let Some((id, _)) = cible.get_untracked() else {
            return;
        };
        let m = match valider_motif(&motif.get_untracked()) {
            Ok(m) => m,
            Err(e) => return erreur.set(Some(e)),
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = session::client().lever_interdiction(id, m).await;
            en_cours.set(false);
            match r {
                Ok(()) => {
                    notifications.succes("Interdiction levée. La trace est conservée.".to_string());
                    motif.set(String::new());
                    ouvert.set(false);
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    view! {
        <Dialogue ouvert=ouvert titre="Lever l'interdiction" id="fiche-lever-interdiction">
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                <p>{move || cible.get().map(|(_, n)| format!("L'interdiction visant {n} cessera de s'appliquer."))}</p>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <ZoneTexte id="lever-motif" libelle="Motif de la levée" valeur=motif requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                    <Bouton variante=Variante::Danger soumettre=true en_cours=en_cours>"Lever l'interdiction"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
