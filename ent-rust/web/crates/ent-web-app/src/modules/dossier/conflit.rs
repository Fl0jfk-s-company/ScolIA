//! Conflit d'intérêts (R-A18) : un agent se déclare, la direction déclare pour un autre, voit les
//! déclarations et les accès, et lève. Le serveur décide des droits et restreint l'accès.

use std::collections::HashMap;

use ent_types::dossier::{ConflitInteretBody, ConflitInteretDto};
use ent_web_ui::{Bouton, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

const NATURES: [(&str, &str); 4] = [
    ("ex_conjoint", "Ex-conjoint d'un responsable"),
    ("ancien_foyer", "Ancien foyer commun"),
    ("proche", "Proche de la famille"),
    ("autre", "Autre lien"),
];

pub fn libelle_nature(code: &str) -> &str {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| *l)
}

#[component]
pub fn ConflitInteret(eleve_id: Uuid) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let nature = RwSignal::new("proche".to_string());
    let agent = RwSignal::new(String::new());
    let gerer = Memo::new(move |_| moteur.with(|d| d.a("responsables.protege.gerer")));
    let lire = Memo::new(move |_| moteur.with(|d| d.a("responsables.protege.lire")));
    // L'annuaire nomme les agents des déclarations ; sans droit de le lire, la liste reste vide.
    let agents = LocalResource::new(move || {
        let utile = gerer.get() || lire.get();
        async move {
            if !utile {
                return Vec::new();
            }
            session::client()
                .annuaire_personnel("", "actif,prevu,suspendu,parti")
                .await
                .unwrap_or_default()
        }
    });
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let utile = lire.get();
        async move {
            if !utile {
                return Vec::new();
            }
            session::client()
                .conflits_interet()
                .await
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.eleve_id == eleve_id)
                .collect::<Vec<ConflitInteretDto>>()
        }
    });
    let natures: Vec<(String, String)> = NATURES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section class="classe-section" aria-labelledby="fiche-conflit">
            <h2 id="fiche-conflit">"Conflit d'intérêts"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || {
                let noms: HashMap<Uuid, String> = agents
                    .get()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|a| a.user_id.map(|u| (u, a.nom_affiche)))
                    .collect();
                liste.get().filter(|l| !l.is_empty()).map(|l| view! {
                    <ul class="ui-liste" aria-label="Déclarations et accès sur cet élève">
                        {l.into_iter().map(|c| {
                            let nom = noms.get(&c.user_id).cloned().unwrap_or_else(|| "Agent".to_string());
                            let mut detail = c.nature.as_deref().map_or_else(
                                || "Lien détecté, non déclaré".to_string(),
                                |n| libelle_nature(n).to_string(),
                            );
                            if c.acces_30j > 0 {
                                detail.push_str(&format!(" · {} accès au dossier en 30 jours", c.acces_30j));
                            }
                            let id = c.declaration_id;
                            let acces = format!("Lever la déclaration de {nom}");
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom}</span>
                                        <span class="ui-liste__detail">{detail}</span>
                                    </div>
                                    {id.filter(|_| gerer.get_untracked()).map(|id| view! {
                                        <Bouton variante=Variante::Discret libelle_accessible=acces
                                            en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().lever_conflit_interet(id).await?;
                                                    Ok("Déclaration levée.".to_string())
                                                });
                                            })>"Lever"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                })
            }}
            <details>
                <summary>"Déclarer un conflit d'intérêts"</summary>
                <p class="texte-attenue">
                    "Un lien personnel avec cet élève ou sa famille restreint l'accès de la personne déclarée à ce dossier. Seule la direction peut lever une déclaration."
                </p>
                {move || gerer.get().then(|| {
                    let mut options = vec![(String::new(), "Moi-même".to_string())];
                    options.extend(agents.get().unwrap_or_default().into_iter()
                        .filter_map(|a| a.user_id.map(|u| (u.to_string(), a.nom_affiche))));
                    view! { <Selection id="conflit-agent" libelle="Personne concernée" valeur=agent options=options/> }
                })}
                <Selection id="conflit-nature" libelle="Nature du lien" valeur=nature options=natures.clone()/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let demande = ConflitInteretBody {
                        agent_user_id: agent.get_untracked().parse().ok(),
                        nature: nature.get_untracked(),
                    };
                    ecriture.lancer(async move {
                        session::client().declarer_conflit_interet(eleve_id, &demande).await?;
                        Ok("Conflit d'intérêts déclaré.".to_string())
                    });
                })>"Déclarer"</Bouton>
            </details>
        </section>
    }
}
