//! Jour J d'une sortie : appel de départ (sortie prête), appels d'étape et constat du retour (sortie en cours).
//! L'écran n'ajoute aucune règle : le serveur contrôle le droit d'appeler, l'état de la sortie, les trousses de PAI
//! (refus affiché tel quel, avec la case « partir sans elles » pour l'assumer) et l'heure du geste. Une clé d'appel
//! est gardée tant que l'envoi n'a pas abouti : un nouvel essai après une coupure ne double pas l'appel.

use chrono::Utc;
use ent_types::voyages::{EtapeDto, ParticipantDto, SortieDetailDto};
use ent_web_ui::{Bouton, Case, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::libelle_etat_participant;
use super::modele_jour_j::{
    a_constater, composer_appel_etape, composer_depart, composer_remise, composer_retour,
    nom_complet, nouvelle_cle, partis, prets, resume_appel_etape, resume_depart, resume_retour,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

/// Section « Jour J » : n'apparaît que pour une sortie prête, en cours ou rentrée, aux personnes qui peuvent appeler.
#[component]
pub fn JourJ(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let etat = d.sortie.etat.clone();
    let obligatoire = d.sortie.nature != "facultative";
    let peut = d.acces.porteur || d.acces.encadrant || d.acces.valider || d.acces.participants;
    let visible = peut && matches!(etat.as_str(), "prete" | "en_cours" | "rentree");
    let etapes = d.etapes.clone();
    visible.then(move || {
        let liste = LocalResource::new(move || async move { session::client().voyage_participants(id).await });
        view! {
            <section aria-labelledby="voy-jour-j">
                <h2 id="voy-jour-j" class="vs-section-titre">"Jour J"</h2>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des élèves…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let (etat, etapes) = (etat.clone(), etapes.clone());
                        view! { <JourJListe id=id etat=etat obligatoire=obligatoire etapes=etapes liste=l ecriture=ecriture/> }.into_any()
                    }
                }}
            </section>
        }
    })
}

#[component]
fn JourJListe(
    id: Uuid,
    etat: String,
    obligatoire: bool,
    etapes: Vec<EtapeDto>,
    liste: Vec<ParticipantDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    view! {
        {(etat == "prete").then(|| view! { <AppelDepart id=id obligatoire=obligatoire liste=liste.clone() ecriture=ecriture/> })}
        {matches!(etat.as_str(), "en_cours" | "rentree").then(|| view! {
            <AppelsEtape id=id etapes=etapes.clone() liste=liste.clone() ecriture=ecriture/>
        })}
        {(etat == "en_cours").then(|| view! { <Retour id=id liste=liste.clone() ecriture=ecriture/> })}
    }
}

#[component]
fn AppelDepart(
    id: Uuid,
    obligatoire: bool,
    liste: Vec<ParticipantDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let attendus: Vec<(Uuid, String, RwSignal<bool>)> = prets(&liste, obligatoire)
        .into_iter()
        .map(|p| (p.id, nom_complet(p), RwSignal::new(true)))
        .collect();
    let trousses = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    if attendus.is_empty() {
        return view! {
            <EtatVide titre="Personne n'est prêt" message="L'appel de départ concerne les élèves au statut « Prêt »."/>
        }
        .into_any();
    }
    let cases = attendus.clone();
    view! {
        <h3>"Appel de départ"</h3>
        <p class="texte-attenue">"Cochez les élèves présents au départ. Les absents ne partent pas."</p>
        <ul class="voy-liste voy-liste--simple">
            {attendus.iter().enumerate().map(|(i, (_, nom, coche))| view! {
                <li class="voy-ligne"><Case id=format!("voy-dep-{i}") libelle=nom.clone() coche=*coche/></li>
            }).collect_view()}
        </ul>
        <Case id="voy-dep-trousses" libelle="Partir sans les trousses de PAI non cochées « emportée »" coche=trousses/>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        <div class="voy-actions">
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let presents: Vec<Uuid> = cases.iter().filter(|(_, _, c)| c.get_untracked()).map(|(p, _, _)| *p).collect();
                match composer_depart(&presents, trousses.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(saisie) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let r = session::client().voyage_appel_depart(id, &saisie).await?;
                            Ok(resume_depart(&r))
                        })
                    }
                }
            })>"Faire l'appel de départ"</Bouton>
        </div>
    }
    .into_any()
}

#[component]
fn AppelsEtape(
    id: Uuid,
    etapes: Vec<EtapeDto>,
    liste: Vec<ParticipantDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let attendus: Vec<(Uuid, String, RwSignal<bool>)> = partis(&liste)
        .into_iter()
        .map(|p| (p.id, nom_complet(p), RwSignal::new(true)))
        .collect();
    let etape = RwSignal::new(etapes.first().map(|e| e.id.to_string()).unwrap_or_default());
    let cle = RwSignal::new(None::<Uuid>);
    let erreur = RwSignal::new(None::<String>);
    let deja =
        LocalResource::new(move || async move { session::client().voyage_appels_etape(id).await });
    let options: Vec<(String, String)> = etapes
        .iter()
        .map(|e| {
            let lieu = e.lieu.clone().unwrap_or_else(|| e.type_etape.clone());
            (
                e.id.to_string(),
                format!(
                    "Étape {} · {} · {}",
                    e.ordre,
                    lieu,
                    date_heure_paris(e.debut)
                ),
            )
        })
        .collect();
    let (lis_cases, lis_liste) = (attendus.clone(), liste.clone());
    if etapes.is_empty() {
        return view! {
            <h3>"Appels d'étape"</h3>
            <EtatVide titre="Aucune étape au programme" message="Les appels d'étape se font sur les étapes du programme."/>
        }
        .into_any();
    }
    let etapes_envoi = etapes.clone();
    view! {
        <h3>"Appels d'étape"</h3>
        <Selection id="voy-etape-choix" libelle="Étape" valeur=etape options=options/>
        <ul class="voy-liste voy-liste--simple">
            {attendus.iter().enumerate().map(|(i, (_, nom, coche))| view! {
                <li class="voy-ligne"><Case id=format!("voy-etp-{i}") libelle=nom.clone() coche=*coche/></li>
            }).collect_view()}
        </ul>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        <div class="voy-actions">
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let presents: Vec<Uuid> = lis_cases.iter().filter(|(_, _, c)| c.get_untracked()).map(|(p, _, _)| *p).collect();
                let choisie = Uuid::parse_str(&etape.get_untracked()).ok().filter(|e| etapes_envoi.iter().any(|x| x.id == *e));
                let attendus: Vec<&ParticipantDto> = partis(&lis_liste);
                // La clé reste la même tant que l'envoi n'a pas abouti : un renvoi ne double pas l'appel.
                let k = cle.get_untracked().unwrap_or_else(nouvelle_cle);
                cle.set(Some(k));
                match composer_appel_etape(k, choisie, Utc::now(), &presents, &attendus) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(saisie) => {
                        erreur.set(None);
                        let noms = lis_liste.clone();
                        ecriture.lancer(async move {
                            let r = session::client().voyage_appels_etape_envoyer(id, &[saisie]).await?;
                            cle.set(None);
                            Ok(r.first().map(|x| resume_appel_etape(x, &noms)).unwrap_or_else(|| "Appel envoyé.".into()))
                        })
                    }
                }
            })>"Enregistrer l'appel d'étape"</Bouton>
        </div>
        {move || match deja.get() {
            Some(Ok(v)) if !v.is_empty() => view! {
                <ul class="voy-liste voy-liste--simple" aria-label="Appels déjà faits">
                    {v.into_iter().map(|a| view! {
                        <li class="voy-ligne">{format!(
                            "{} · {} présent(s) sur {}{}",
                            date_heure_paris(a.fait_appareil_le), a.presents, a.attendus,
                            if a.differe { " · saisi hors ligne" } else { "" }
                        )}</li>
                    }).collect_view()}
                </ul>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
    .into_any()
}

#[component]
fn Retour(id: Uuid, liste: Vec<ParticipantDto>, ecriture: Ecriture) -> impl IntoView {
    let en_route: Vec<ParticipantDto> = a_constater(&liste).into_iter().cloned().collect();
    if en_route.is_empty() {
        return ().into_any();
    }
    view! {
        <h3>"Retour"</h3>
        <p class="texte-attenue">"Constatez le retour de chaque élève. La remise à une personne se fait à l'accueil."</p>
        <ul class="voy-liste voy-liste--simple">
            {en_route.into_iter().map(|p| {
                let pid = p.id;
                let nom = nom_complet(&p);
                let (a, b) = (nom.clone(), nom.clone());
                let rentre = p.etat == "rentre";
                view! {
                    <li class="voy-ligne">
                        <span>{nom}" · "{libelle_etat_participant(&p.etat)}</span>
                        {rentre.then(|| view! { <Remise id=id participant=pid nom=a.clone() ecriture=ecriture/> })}
                        {(!rentre).then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible=format!("{a} est rentré")
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let r = session::client().voyage_retour(id, &[composer_retour(pid, false)]).await?;
                                Ok(resume_retour(&r))
                            }))>"Rentré"</Bouton> })}
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours libelle_accessible=format!("{b} part seul, autorisé")
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let r = session::client().voyage_retour(id, &[composer_retour(pid, true)]).await?;
                                Ok(resume_retour(&r))
                            }))>"Part seul (autorisé)"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

/// Remise d'un élève rentré à une personne autorisée : la liste vient de la porte unique de l'accueil, le serveur
/// revérifie l'autorisation (interdiction prioritaire).
#[component]
fn Remise(id: Uuid, participant: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let personnes = LocalResource::new(move || async move {
        session::client()
            .voyage_personnes_autorisees(id, participant)
            .await
    });
    let choix = RwSignal::new(String::new());
    view! {
        {move || match personnes.get() {
            None => view! { <span class="texte-attenue">"Chargement des personnes autorisées…"</span> }.into_any(),
            Some(Err(e)) => view! { <span class="texte-attenue">{e.message_utilisateur()}</span> }.into_any(),
            Some(Ok(p)) if p.autorisees.is_empty() || p.interdiction_sans_cible => view! {
                <span class="texte-attenue">"Aucune remise possible ici : voir l'accueil ou la direction."</span>
            }.into_any(),
            Some(Ok(p)) => {
                let options: Vec<(String, String)> = p.autorisees.iter().map(|x| (
                    x.personne_id.to_string(),
                    format!("{} {}{}", x.prenom, x.nom, x.relation.as_deref().map(|r| format!(" ({r})")).unwrap_or_default()),
                )).collect();
                let nom = nom.clone();
                view! {
                    <Selection id=format!("voy-remise-{participant}") libelle="Remis à" valeur=choix options=options/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible=format!("Remettre {nom}")
                        on_click=Callback::new(move |_| {
                            let Ok(personne) = Uuid::parse_str(&choix.get_untracked()) else { return };
                            ecriture.lancer(async move {
                                let r = session::client().voyage_retour(id, &[composer_remise(participant, personne)]).await?;
                                Ok(resume_retour(&r))
                            })
                        })>"Remettre"</Bouton>
                }.into_any()
            }
        }}
    }
}
