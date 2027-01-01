//! Sous-catégories de l'établissement et badges d'accès (désactivation demandée puis faite dans le système d'accès).

use ent_types::materiel::{ClassementSaisieDto, SousCategorieSaisieDto};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{libelle_categorie, CATEGORIES};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

#[component]
pub fn Classement(inventaire: RwSignal<u32>) -> impl IntoView {
    let familles =
        LocalResource::new(|| async { session::client().materiel_sous_categories().await });
    let biens = LocalResource::new(move || {
        let _ = inventaire.get();
        async { session::client().materiel_classement().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        familles.refetch();
        biens.refetch();
    }));
    let famille = RwSignal::new(CATEGORIES[0].0.to_string());
    let nom = RwSignal::new(String::new());
    let etiquette = RwSignal::new(String::new());
    let choix = RwSignal::new(String::new());
    let badge = RwSignal::new(false);
    let options: Vec<(String, String)> = CATEGORIES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <section aria-labelledby="mat-classement">
            <h2 id="mat-classement" class="vs-section-titre">"Sous-catégories et badges"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Selection id="mat-sc-famille" libelle="Famille" valeur=famille options=options/>
            <ChampTexte id="mat-sc-nom" libelle="Nouvelle sous-catégorie (ex. tablette)" valeur=nom/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let s = SousCategorieSaisieDto { categorie: famille.get_untracked(), libelle: nom.get_untracked().trim().to_string() };
                if s.libelle.is_empty() {
                    return;
                }
                nom.set(String::new());
                ecriture.lancer(async move {
                    session::client().materiel_sous_categorie_creer(&s).await?;
                    Ok("Sous-catégorie ajoutée.".to_string())
                })
            })>"Ajouter"</Bouton>
            {move || familles.get().and_then(Result::ok).map(|l| view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|c| {
                        let id = c.id;
                        view! {
                            <li class="voy-ligne">
                                <span>{format!("{} · {}", libelle_categorie(&c.categorie), c.libelle)}</span>
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().materiel_sous_categorie_retirer(id).await?;
                                        Ok("Sous-catégorie retirée.".to_string())
                                    })
                                })>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            <h3>"Classer un bien"</h3>
            <ChampTexte id="mat-cl-etiquette" libelle="Étiquette du bien" valeur=etiquette/>
            {move || {
                let mut o = vec![(String::new(), "Aucune".to_string())];
                o.extend(familles.get().and_then(Result::ok).unwrap_or_default().into_iter()
                    .map(|c| (c.id.to_string(), format!("{} · {}", libelle_categorie(&c.categorie), c.libelle))));
                view! { <Selection id="mat-cl-choix" libelle="Sous-catégorie" valeur=choix options=o/> }
            }}
            <Case id="mat-cl-badge" libelle="C'est un badge d'accès" coche=badge/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let s = ClassementSaisieDto {
                    etiquette: etiquette.get_untracked().trim().to_string(),
                    sous_categorie_id: Uuid::parse_str(&choix.get_untracked()).ok(),
                    badge: badge.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client().materiel_classer(&s).await?;
                    Ok("Bien classé.".to_string())
                })
            })>"Enregistrer"</Bouton>
            {move || biens.get().and_then(Result::ok).map(|l| view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|b| {
                        let id = b.bien_id;
                        let etat = if b.a_desactiver {
                            " · désactivation à faire"
                        } else if b.desactive {
                            " · désactivé"
                        } else {
                            ""
                        };
                        let texte = format!("{} · {}{}{}{etat}", b.etiquette, b.libelle,
                            b.sous_categorie.map(|s| format!(" · {s}")).unwrap_or_default(),
                            if b.badge { " · badge" } else { "" });
                        let agir = move |faite: bool, message: &'static str| Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().materiel_badge_desactivation(id, faite).await?;
                                Ok(message.to_string())
                            })
                        });
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                {(b.badge && b.a_desactiver).then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=agir(true, "Désactivation notée.")>"Désactivation faite"</Bouton>
                                })}
                                {(b.badge && !b.a_desactiver).then(|| view! {
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=agir(false, "Désactivation demandée.")>"Demander la désactivation"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
}
