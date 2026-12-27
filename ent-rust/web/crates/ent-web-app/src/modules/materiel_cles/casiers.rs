//! Gestion des casiers : série, attribution à l'unité ou par classe, libération avec état des lieux.

use ent_types::materiel_cles::{
    AttributionSaisieDto, CasierDto, CasierEtatDto, CasiersSaisieDto, LiberationSaisieDto,
    TableauCasiersDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;

use super::modele::{ligne_casier, options, CONSTATS};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;

const PUBLICS: [(&str, &str); 2] = [("eleve", "Élèves"), ("personnel", "Personnels")];
const FERMETURES: [(&str, &str); 3] = [
    ("cle", "Clé"),
    ("code", "Code"),
    ("cadenas", "Cadenas personnel"),
];

#[component]
pub fn Gestion(t: TableauCasiersDto, ecriture: Ecriture) -> impl IntoView {
    let prefixe = RwSignal::new(String::new());
    let (de, a) = (
        RwSignal::new("1".to_string()),
        RwSignal::new("20".to_string()),
    );
    let lieu = RwSignal::new(String::new());
    let public = RwSignal::new("eleve".to_string());
    let fermeture = RwSignal::new("cadenas".to_string());
    let classe = RwSignal::new(
        t.classes
            .first()
            .map(|c| c.id.to_string())
            .unwrap_or_default(),
    );
    let classes: Vec<(String, String)> = t
        .classes
        .iter()
        .map(|c| (c.id.to_string(), c.libelle.clone()))
        .collect();
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="casiers-gestion">
            <h2 id="casiers-gestion" class="vs-section-titre">"Casiers"</h2>
            {(!classes.is_empty()).then(|| view! {
                <Selection id="cas-classe" libelle="Attribuer aux élèves d'une classe sans casier" valeur=classe options=classes/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(id) = classe.get_untracked().parse::<uuid::Uuid>() else { return };
                    ecriture.lancer(async move {
                        let r = session::client().casiers_attribuer_classe(id).await?;
                        Ok(format!("{} casier(s) attribué(s), {} élève(s) sans casier faute de place.", r.faits, r.restants))
                    })
                })>"Attribuer à la classe"</Bouton>
            })}
            {t.casiers.is_empty().then(|| view! { <p class="texte-attenue">"Aucun casier."</p> })}
            <ul class="voy-liste voy-liste--simple">
                {t.casiers.into_iter().map(|c| view! { <Ligne c=c ecriture=ecriture/> }).collect_view()}
            </ul>
            <details>
                <summary>"Ajouter une série de casiers"</summary>
                <ChampTexte id="cas-prefixe" libelle="Préfixe (ex. A-)" valeur=prefixe/>
                <ChampTexte id="cas-de" libelle="Du numéro" valeur=de genre="number"/>
                <ChampTexte id="cas-a" libelle="Au numéro" valeur=a genre="number"/>
                <ChampTexte id="cas-lieu" libelle="Emplacement" valeur=lieu/>
                <Selection id="cas-public" libelle="Pour" valeur=public options=options(&PUBLICS)/>
                <Selection id="cas-fermeture" libelle="Fermeture" valeur=fermeture options=options(&FERMETURES)/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match (de.get_untracked().parse(), a.get_untracked().parse()) {
                        (Ok(d), Ok(f)) => {
                            erreur.set(None);
                            let s = CasiersSaisieDto {
                                prefixe: prefixe.get_untracked(),
                                de: d,
                                a: f,
                                lieu_libelle: Some(lieu.get_untracked()).filter(|x| !x.trim().is_empty()),
                                public: public.get_untracked(),
                                fermeture: fermeture.get_untracked(),
                            };
                            ecriture.lancer(async move {
                                let r = session::client().casiers_creer(&s).await?;
                                Ok(format!("{} casier(s) ajouté(s).", r.faits))
                            })
                        }
                        _ => erreur.set(Some("Les numéros sont des nombres entiers.".into())),
                    }
                })>"Ajouter"</Bouton>
            </details>
        </section>
    }
}

#[component]
fn Ligne(c: CasierDto, ecriture: Ecriture) -> impl IntoView {
    let texte = ligne_casier(&c);
    let (id, version, etat, attribution, public) = (
        c.id,
        c.version,
        c.etat.clone(),
        c.attribution_id,
        c.public.clone(),
    );
    let code_a_changer = c.code_a_changer;
    let q = RwSignal::new(String::new());
    let constat = RwSignal::new("bon".to_string());
    let observation = RwSignal::new(String::new());
    let public_q = public.clone();
    let trouves = LocalResource::new(move || {
        let (t, p) = (q.get(), public_q.clone());
        async move {
            if t.trim().chars().count() < 2 {
                Ok(Vec::new())
            } else {
                session::client().casiers_personnes(&p, &t).await
            }
        }
    });
    let eleve = public == "eleve";
    let changer_etat = move |etat: &'static str, code_change: bool, message: &'static str| {
        Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client()
                    .casiers_etat(
                        id,
                        &CasierEtatDto {
                            etat: etat.into(),
                            code_change,
                            version,
                        },
                    )
                    .await?;
                Ok(message.to_string())
            })
        })
    };
    let etat_courant: &'static str = if etat == "actif" {
        "actif"
    } else {
        "hors_service"
    };
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            <details>
                <summary>"Gérer"</summary>
                {match attribution {
                    Some(att) => view! {
                        <Selection id=format!("cas-constat-{id}") libelle="État des lieux de sortie" valeur=constat options=options(&CONSTATS)/>
                        <ChampTexte id=format!("cas-obs-{id}") libelle="Observation (obligatoire si abîmé ou dégradé)" valeur=observation/>
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let s = LiberationSaisieDto {
                                constat: constat.get_untracked(),
                                observation: Some(observation.get_untracked()).filter(|x| !x.trim().is_empty()),
                            };
                            ecriture.lancer(async move {
                                session::client().casiers_liberer(att, &s).await?;
                                Ok("Casier libéré.".to_string())
                            })
                        })>"Libérer"</Bouton>
                    }.into_any(),
                    None => view! {
                        <ChampTexte id=format!("cas-q-{id}") libelle="Attribuer à (nom, 2 lettres au moins)" valeur=q/>
                        {move || trouves.get().and_then(Result::ok).map(|l| l.into_iter().map(|(personne, nom)| view! {
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let s = AttributionSaisieDto {
                                    eleve_id: eleve.then_some(personne),
                                    user_id: (!eleve).then_some(personne),
                                    constat: None,
                                    observation: None,
                                };
                                ecriture.lancer(async move {
                                    session::client().casiers_attribuer(id, &s).await?;
                                    Ok("Casier attribué.".to_string())
                                })
                            })>{nom}</Bouton>
                        }).collect_view())}
                    }.into_any(),
                }}
                {code_a_changer.then(|| view! {
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=changer_etat(etat_courant, true, "Changement de code noté.")>"Le code a été changé"</Bouton>
                })}
                {if etat_courant == "actif" {
                    view! { <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=changer_etat("hors_service", false, "Casier hors service.")>"Mettre hors service"</Bouton> }.into_any()
                } else {
                    view! { <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=changer_etat("actif", false, "Casier remis en service.")>"Remettre en service"</Bouton> }.into_any()
                }}
            </details>
        </li>
    }
}
