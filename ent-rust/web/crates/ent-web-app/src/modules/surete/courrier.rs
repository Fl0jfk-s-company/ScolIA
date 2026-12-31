//! Socle 14, AS6 (suite) : rattacher un visiteur à une personne connue, vérifier les homonymes d'une personne refusée,
//! tenir les livraisons, sur la page des visiteurs.

use ent_types::accueil::*;
use ent_web_ui::{Bouton, ChampTexte, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// Recherche d'une personne connue (trois lettres), puis choix dans la liste.
#[component]
fn ChoixPersonne(
    id: String,
    choisir: Callback<PersonneConnueDto>,
    #[prop(optional)] personnel: bool,
) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let trouves = RwSignal::new(None::<Vec<PersonneConnueDto>>);
    let chercher = move |_| {
        let texte = q.get_untracked();
        leptos::task::spawn_local(async move {
            let l = session::client()
                .personnes_connues(&texte)
                .await
                .unwrap_or_default();
            trouves.try_set(Some(
                l.into_iter()
                    .filter(|p| !personnel || p.qualite == "Personnel")
                    .collect(),
            ));
        });
    };
    view! {
        <ChampTexte id=id libelle="Nom (trois lettres au moins)" valeur=q/>
        <Bouton variante=Variante::Discret on_click=Callback::new(chercher)>"Chercher"</Bouton>
        {move || trouves.get().map(|l| if l.is_empty() {
            view! { <p>"Personne ne correspond."</p> }.into_any()
        } else {
            view! { <ul>{l.into_iter().map(|p| {
                let libelle = format!("{} · {}", p.nom, p.qualite);
                view! { <li><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    trouves.set(None);
                    choisir.run(p.clone());
                })>{libelle}</Bouton></li> }
            }).collect_view()}</ul> }.into_any()
        })}
    }
}

#[component]
pub fn Rattacher(visite: Uuid, ecriture: Ecriture) -> impl IntoView {
    let choisir = Callback::new(move |p: PersonneConnueDto| {
        ecriture.lancer(async move {
            session::client()
                .rattacher_visiteur(visite, p.user_id)
                .await?;
            Ok(format!("Visiteur rattaché à {}.", p.nom))
        });
    });
    view! {
        <details>
            <summary>"Rattacher à une personne connue"</summary>
            <ChoixPersonne id=format!("rat-{visite}") choisir=choisir/>
        </details>
    }
}

/// Visiteurs qui portent le nom d'une personne refusée : l'accueil vérifie et tranche.
#[component]
pub fn Rapprochements(version: RwSignal<u32>) -> impl IntoView {
    let locale = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| locale.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = (version.get(), locale.get());
        async move { session::client().rapprochements().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="acc-verif">
                <h2 id="acc-verif" class="vs-section-titre">"À vérifier"</h2>
                <ul class="dis-personnes">{l.into_iter().map(|r| {
                    let id = r.id;
                    let trancher = move |meme: bool| ecriture.lancer(async move {
                        session::client().decider_rapprochement(id, meme).await?;
                        Ok(if meme { "Direction prévenue." } else { "Homonyme noté." }.to_string())
                    });
                    view! {
                        <li class="dis-personne">
                            <p><strong>{r.visiteur}</strong>" porte le nom d'une personne à qui l'accès est refusé."</p>
                            <p class="dis-texte">{r.consigne}</p>
                            <div class="dis-actions">
                                <Bouton variante=Variante::Danger on_click=Callback::new(move |_| trancher(true))>"C'est cette personne"</Bouton>
                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| trancher(false))>"Homonyme"</Bouton>
                            </div>
                        </li>
                    }
                }).collect_view()}</ul>
            </section>
        })}
    }
}

#[component]
pub fn Livraisons() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().livraisons().await }
    });
    let transporteur = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let service = RwSignal::new(String::new());
    let destinataire = RwSignal::new(None::<PersonneConnueDto>);
    let enregistrer = move |_| {
        let b = LivraisonSaisieDto {
            transporteur: transporteur.get_untracked(),
            description: description.get_untracked(),
            destinataire_user_id: destinataire.get_untracked().map(|p| p.user_id),
            service: Some(service.get_untracked()).filter(|s| !s.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().recevoir_livraison(&b).await?;
            for s in [transporteur, description, service] {
                s.try_set(String::new());
            }
            destinataire.try_set(None);
            Ok("Livraison notée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="acc-liv">
            <h2 id="acc-liv" class="vs-section-titre">"Livraisons"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || liste.get().and_then(Result::ok).map(|l| if l.is_empty() {
                view! { <p>"Aucun colis en attente."</p> }.into_any()
            } else {
                view! { <ul class="dis-personnes">{l.into_iter().map(|x| {
                    let id = x.id;
                    let par = RwSignal::new(String::new());
                    let retirer = move |_| {
                        let nom = par.get_untracked();
                        ecriture.lancer(async move {
                            session::client().retirer_livraison(id, &nom).await?;
                            Ok("Retrait noté.".to_string())
                        });
                    };
                    view! {
                        <li class="dis-personne">
                            <p><strong>{x.destinataire}</strong>{format!(" · {} · {}", x.transporteur, x.description)}</p>
                            {match x.retiree_le {
                                Some(t) => view! { <p class="texte-attenue">{format!(
                                    "Retiré le {}{}",
                                    t.with_timezone(&chrono::Local).format("%d/%m à %H:%M"),
                                    x.retrait_nom.map(|n| format!(" par {n}")).unwrap_or_default()
                                )}</p> }.into_any(),
                                None => view! {
                                    <ChampTexte id=format!("liv-{id}") libelle="Retiré par (facultatif)" valeur=par/>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retiré"</Bouton>
                                }.into_any(),
                            }}
                        </li>
                    }
                }).collect_view()}</ul> }.into_any()
            })}
            <details>
                <summary>"Noter une livraison"</summary>
                <ChampTexte id="liv-transporteur" libelle="Transporteur" valeur=transporteur/>
                <ChampTexte id="liv-description" libelle="Colis (sans nom d'élève)" valeur=description/>
                {move || destinataire.get().map(|p| view! { <p role="status">{format!("Pour : {}", p.nom)}</p> })}
                <ChoixPersonne id="liv-dest".to_string() personnel=true choisir=Callback::new(move |p| destinataire.set(Some(p)))/>
                <ChampTexte id="liv-service" libelle="Ou service destinataire" valeur=service/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                </div>
            </details>
        </section>
    }
}
