//! Paniers-repas d'une sortie : un panier par personne, calcul depuis les participants, aperçu du message exact
//! puis envoi confirmé à la cuisine (commande, puis avenants). L'écran n'ajoute aucune règle ; un profil sans
//! droit sur la commande ne voit rien.

use ent_types::voyages::{ParticipantDto, SortieDetailDto};
use ent_web_api::{ApercuRepasDto, ApiError, RepasDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele_cuisine::{
    choix_actuel, demande, libelle_statut_avis, non_calcule, resume, Personne, VARIANTES,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Cuisine(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let visible = !matches!(d.sortie.etat.as_str(), "refusee" | "close")
        && (d.acces.porteur || d.acces.modifier);
    visible.then(move || {
        let d = StoredValue::new(d);
        let repas = LocalResource::new(move || async move { session::client().voyage_repas(id).await });
        let participants = LocalResource::new(move || async move { session::client().voyage_participants(id).await });
        view! {
            <section aria-labelledby="voy-repas">
                <h2 id="voy-repas" class="vs-section-titre">"Paniers-repas"</h2>
                {move || match (repas.get(), participants.get()) {
                    (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Chargement des paniers-repas…"/> }.into_any(),
                    (Some(Err(ApiError::Interdit(_) | ApiError::Introuvable(_))), _) => ().into_any(),
                    (Some(Err(e)), _) | (_, Some(Err(e))) => view! {
                        <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { repas.refetch(); participants.refetch(); })/>
                    }.into_any(),
                    (Some(Ok(r)), Some(Ok(p))) => view! { <Contenu d=d.get_value() r=r participants=p ecriture=ecriture/> }.into_any(),
                }}
            </section>
        }
    })
}

#[component]
fn Contenu(
    d: SortieDetailDto,
    r: RepasDto,
    participants: Vec<ParticipantDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = d.sortie.id;
    let commande = r.commande.clone();
    let statut = commande
        .as_ref()
        .map(|c| c.statut.clone())
        .unwrap_or_default();
    let rev = commande.as_ref().map(|c| c.rev);
    let modifiable = d.sortie.etat != "annulee" && statut != "annulee";
    let mut personnes: Vec<Personne> = participants
        .into_iter()
        .filter(|p| matches!(p.etat.as_str(), "inscrit" | "pret" | "bloque" | "parti"))
        .map(|p| Personne {
            participant_id: Some(p.id),
            encadrant_id: None,
            nom: format!("{} {}", p.nom, p.prenom),
        })
        .collect();
    personnes.extend(d.encadrants.iter().map(|e| Personne {
        participant_id: None,
        encadrant_id: Some(e.id),
        nom: format!(
            "{} {} (adulte)",
            e.nom,
            e.prenom.clone().unwrap_or_default()
        ),
    }));
    let en_attente = personnes
        .iter()
        .filter(|p| non_calcule(p, &r.attributions, &r.sans_panier, commande.is_some()))
        .count();
    let lignes: Vec<(Personne, RwSignal<String>)> = personnes
        .into_iter()
        .map(|mut p| {
            let c = choix_actuel(&p, &r.attributions, &r.sans_panier);
            if non_calcule(&p, &r.attributions, &r.sans_panier, commande.is_some()) {
                p.nom.push_str(" (pas encore calculé)");
            }
            (p, RwSignal::new(c))
        })
        .collect();
    let sans_panier = lignes
        .iter()
        .filter(|(_, c)| c.get_untracked() == super::modele_cuisine::SANS)
        .count();
    let heure = RwSignal::new(
        commande
            .as_ref()
            .and_then(|c| c.livraison_heure.clone())
            .map(|h| h.chars().take(5).collect::<String>())
            .unwrap_or_default(),
    );
    let lieu = RwSignal::new(
        commande
            .as_ref()
            .and_then(|c| c.livraison_lieu.clone())
            .unwrap_or_default(),
    );
    let options: Vec<(String, String)> = VARIANTES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let choix = StoredValue::new(lignes.clone());
    let autres = modifiable.then(
        || view! { <super::autres_repas::AutresRepas d=d.clone() r=r.clone() ecriture=ecriture/> },
    );
    let calculer = Callback::new(move |_| {
        let choix: Vec<(Personne, String)> = choix.with_value(|l| {
            l.iter()
                .map(|(p, c)| (p.clone(), c.get_untracked()))
                .collect()
        });
        let saisie = demande(rev, &heure.get_untracked(), &lieu.get_untracked(), &choix);
        ecriture.lancer(async move {
            session::client()
                .voyage_repas_calculer(id, saisie)
                .await
                .map(|_| "Commande calculée : relisez-la avant de l'envoyer.".to_string())
        });
    });
    let apercu = RwSignal::new(None::<ApercuRepasDto>);
    let motif = RwSignal::new(String::new());
    let voir = Callback::new(move |_| {
        ecriture.erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().voyage_repas_apercu(id).await {
                Ok(a) => {
                    let _ = apercu.try_set(Some(a));
                }
                Err(e) => ecriture
                    .erreur
                    .set(Some(crate::noyau::ecriture::message_echec(e))),
            }
        });
    });
    let a_envoyer = modifiable && rev.is_some() && (statut == "brouillon" || r.a_transmettre);
    view! {
        {(statut == "annulee").then(|| view! { <Alerte niveau=Niveau::Info titre="La commande de repas est annulée."/> })}
        {r.propositions.iter().map(|p| view! { <Alerte niveau=Niveau::Avertissement titre=p.clone()/> }).collect_view()}
        {(!r.attributions.is_empty()).then(|| view! {
            <ul class="voy-liste voy-liste--simple">
                {resume(&r.attributions).into_iter().map(|l| view! { <li class="voy-ligne">{l}</li> }).collect_view()}
            </ul>
        })}
        {(!r.avis.is_empty()).then(|| view! {
            <ul class="voy-liste voy-liste--simple">
                {r.avis.iter().map(|a| {
                    let nature = match a.type_.as_str() { "commande" => "Commande".to_string(), "annulation" => "Annulation".to_string(), _ => format!("Avenant n° {}", a.numero) };
                    view! { <li class="voy-ligne">{format!("{nature} : {}", libelle_statut_avis(&a.statut))}</li> }
                }).collect_view()}
            </ul>
        })}
        {(!r.boite_configuree).then(|| view! { <BoiteCuisine direction=d.acces.autoriser ecriture=ecriture/> })}
        {modifiable.then(|| view! {
            {(sans_panier > 0).then(|| view! { <p class="texte-attenue">{format!("{sans_panier} personne(s) sans panier.")}</p> })}
            {(en_attente > 0).then(|| view! { <Alerte niveau=Niveau::Avertissement titre=format!("{en_attente} personne(s) pas encore comptée(s) dans la commande : relancez le calcul.")/> })}
            <details>
                <summary>"Un panier par personne"</summary>
                <p class="texte-attenue">"Vos choix sont enregistrés quand vous lancez le calcul."</p>
                <ul class="voy-liste voy-liste--simple">
                    {lignes.into_iter().enumerate().map(|(i, (p, c))| view! {
                        <li class="voy-ligne">
                            <Selection id=format!("voy-repas-{i}") libelle=p.nom valeur=c options=options.clone()/>
                        </li>
                    }).collect_view()}
                </ul>
            </details>
            <ChampTexte id="voy-repas-heure" libelle="Heure de livraison" valeur=heure genre="time"/>
            <ChampTexte id="voy-repas-lieu" libelle="Lieu de livraison" valeur=lieu/>
            <Bouton en_cours=ecriture.en_cours on_click=calculer>"Calculer depuis les participants"</Bouton>
        })}
        {autres}
        {a_envoyer.then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=voir>"Voir le message à la cuisine"</Bouton>
        })}
        {move || apercu.get().filter(|_| a_envoyer).map(|a| {
            let avenant = a.avenant;
            view! {
                <p><strong>{a.objet}</strong></p>
                <pre style="white-space: pre-wrap">{a.corps}</pre>
                {avenant.then(|| view! { <ChampTexte id="voy-repas-motif" libelle="Motif de la modification" valeur=motif/> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some(rev) = rev else { return };
                    let m = motif.get_untracked();
                    if avenant && m.trim().is_empty() {
                        ecriture.erreur.set(Some("Indiquez le motif de la modification.".into()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().voyage_repas_envoyer(id, rev, avenant.then_some(m)).await.map(|_| "Envoi à la cuisine confirmé.".to_string())
                    });
                })>"Confirmer l'envoi"</Bouton>
            }
        })}
    }
}

#[component]
fn BoiteCuisine(direction: bool, ecriture: Ecriture) -> impl IntoView {
    if !direction {
        return view! { <p class="texte-attenue">"La direction doit régler l'adresse de la cuisine : sans elle, rien ne part."</p> }.into_any();
    }
    let boite = RwSignal::new(String::new());
    view! {
        <ChampTexte id="voy-repas-boite" libelle="Adresse de la cuisine" valeur=boite genre="email"/>
        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let b = boite.get_untracked();
            ecriture.lancer(async move {
                session::client().voyages_boite_restauration(&b).await.map(|_| "Adresse de la cuisine enregistrée.".to_string())
            });
        })>"Enregistrer l'adresse"</Bouton>
    }
    .into_any()
}
