//! « Appeler la famille » et « Qui recevra » sur la fiche élève (socle 4, lot A11). Rien n'est chargé sans demande :
//! la consultation peut être tracée par le serveur. Le serveur calcule l'ordre, les règles et les droits.

use ent_types::dossier_destinataires::{ContactOrdonneDto, JoignablesDto};
use ent_web_ui::{Alerte, Bouton, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Lien d'appel : chiffres et `+` seulement.
fn lien_tel(numero: &str) -> String {
    let n: String = numero
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    format!("tel:{n}")
}

fn libelle_groupe(groupe: &str) -> &'static str {
    match groupe {
        "foyer_du_jour" => "Foyer du jour",
        "titulaire" => "Titulaire de l'autorité parentale",
        "contact_urgence" => "Contact d'urgence",
        _ => "Autre responsable",
    }
}

#[component]
pub fn JoindreFamille(eleve_id: Uuid) -> impl IntoView {
    view! {
        <section class="classe-section" aria-labelledby="fiche-joindre">
            <h2 id="fiche-joindre">"Joindre la famille"</h2>
            <Appeler eleve_id=eleve_id/>
            <Apercu eleve_id=eleve_id/>
        </section>
    }
}

#[component]
fn Appeler(eleve_id: Uuid) -> impl IntoView {
    let motif = RwSignal::new(None::<&'static str>);
    let liste = LocalResource::new(move || {
        let motif = motif.get();
        async move {
            match motif {
                Some(m) => session::client().joignables(eleve_id, m).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <div class="ui-dialogue__actions">
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| motif.set(Some("urgence")))>
                "Appeler la famille (urgence)"
            </Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| motif.set(Some("absence")))>
                "Appeler pour une absence"
            </Bouton>
        </div>
        <div aria-live="polite">
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des numéros…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(j))) => view! { <Ordre j=j/> }.into_any(),
            }}
        </div>
    }
}

#[component]
fn Ordre(j: JoignablesDto) -> impl IntoView {
    let vide = j.contacts.is_empty();
    view! {
        {j.eleve_majeur.then(|| view! {
            <p class="texte-attenue">"Élève majeur : vérifiez ce qu'il autorise avant d'informer ses parents, hors urgence."</p>
        })}
        {(!j.foyer_du_jour_connu).then(|| view! {
            <p class="texte-attenue">"Résidence de l'élève non renseignée : l'ordre ne tient pas compte du foyer du jour."</p>
        })}
        {(!j.a_ne_pas_appeler.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Erreur titre="Ne pas appeler">
                <ul>{j.a_ne_pas_appeler.into_iter().map(|e| view! { <li>{format!("{} : {}", e.nom, e.raison)}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        {j.responsables_fermes.then(|| view! { <p class="texte-attenue">"Les responsables ne sont pas ouverts à votre profil."</p> })}
        {j.contacts_urgence_fermes.then(|| view! { <p class="texte-attenue">"Les contacts d'urgence ne sont pas ouverts à votre profil."</p> })}
        {vide.then(|| view! { <p>"Personne à appeler d'après le dossier : prévenez le secrétariat ou la direction."</p> })}
        <ol class="ui-liste">
            {j.contacts.into_iter().map(|c| view! { <Contact c=c/> }).collect_view()}
        </ol>
    }
}

#[component]
fn Contact(c: ContactOrdonneDto) -> impl IntoView {
    let mut details = vec![c.relation.clone(), libelle_groupe(&c.groupe).to_string()];
    if let Some(l) = &c.langue {
        details.push(format!("langue : {l}"));
    }
    let numeros: Vec<String> = [c.telephone, c.telephone_2].into_iter().flatten().collect();
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{}. {}", c.rang, c.nom)}</span>
                <span class="ui-liste__detail">{details.join(" · ")}</span>
                {c.mentions.into_iter().map(|m| view! { <span class="ui-liste__detail">{m}</span> }).collect_view()}
                {(!c.plages.is_empty()).then(|| view! {
                    <span class="ui-liste__detail">{format!("Joignable : {}", c.plages.join(" ; "))}</span>
                })}
            </div>
            {numeros.into_iter().map(|n| view! { <a href=lien_tel(&n)>{n.clone()}</a> }).collect_view()}
        </li>
    }
}

#[component]
fn Apercu(eleve_id: Uuid) -> impl IntoView {
    let nature = RwSignal::new("information".to_string());
    let demande = RwSignal::new(None::<String>);
    let apercu = LocalResource::new(move || {
        let nature = demande.get();
        async move {
            match nature {
                Some(n) => session::client()
                    .apercu_destinataires(eleve_id, &n)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let options = vec![
        (
            "information".to_string(),
            "Information générale".to_string(),
        ),
        ("bulletin".to_string(), "Bulletin ou livret".to_string()),
        (
            "vie_scolaire".to_string(),
            "Absence ou sanction".to_string(),
        ),
    ];
    view! {
        <details>
            <summary>"Qui recevra un envoi ?"</summary>
            <Selection id="apercu-nature" libelle="Nature de l'envoi" valeur=nature options=options/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(Some(nature.get_untracked())))>
                "Voir les destinataires"
            </Bouton>
            <div aria-live="polite">
                {move || match apercu.get() {
                    None => view! { <Squelette lignes=3 libelle="Calcul des destinataires…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| apercu.refetch())/> }.into_any(),
                    Some(Ok(None)) => ().into_any(),
                    Some(Ok(Some(a))) => view! {
                        <p class="texte-attenue">{a.regle.clone()}</p>
                        {(a.sans_coordonnee > 0).then(|| view! {
                            <p>{format!("{} destinataire(s) sans e-mail ni téléphone : prévoir un courrier.", a.sans_coordonnee)}</p>
                        })}
                        <ul class="ui-liste">
                            {a.destinataires.into_iter().map(|d| {
                                let etat = if d.retenu { "Recevra" } else { "Ne recevra pas" };
                                let coordonnees: Vec<String> = [d.email, d.telephone].into_iter().flatten().collect();
                                view! {
                                    <li class="ui-liste__element">
                                        <div class="ui-liste__principal">
                                            <span class="ui-liste__titre">{format!("{} ({})", d.nom, d.lien)}</span>
                                            <span class="ui-liste__detail">{format!("{etat} : {}", d.raison)}</span>
                                            <span class="ui-liste__detail">{coordonnees.join(" · ")}</span>
                                        </div>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </div>
        </details>
    }
}
