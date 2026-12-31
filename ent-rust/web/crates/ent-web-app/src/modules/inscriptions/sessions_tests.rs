//! Sessions de tests d'admission (INS-53) : convocations, candidats, présence. Les résultats se saisissent dans les
//! avis du dossier (contexte « pédagogique »), jamais comme une décision.

use ent_web_api::{CandidatTestDto, SessionTestBody, SessionTestDto};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Squelette, Taille, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_decisions::lire_publication;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, paris_vers_utc};

#[component]
pub fn SessionsTests(campagne_id: Uuid) -> impl IntoView {
    let sessions = LocalResource::new(move || async move {
        session::client()
            .inscription_sessions_tests(campagne_id)
            .await
    });
    let recharger = Callback::new(move |_| sessions.refetch());
    view! {
        <details class="carte">
            <summary>"Tests d'admission"</summary>
            <div class="pile">
                {move || match sessions.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des sessions…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                    Some(Ok(l)) => view! {
                        {l.is_empty().then(|| view! { <p>"Aucune session prévue."</p> })}
                        {l.into_iter().map(|s| view! { <Session s=s recharger=recharger campagne_id=campagne_id/> }).collect_view()}
                    }.into_any(),
                }}
                <NouvelleSession campagne_id=campagne_id recharger=recharger/>
            </div>
        </details>
    }
}

#[component]
fn Session(s: SessionTestDto, campagne_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let id = s.id;
    let ecriture = Ecriture::nouveau(recharger);
    let a_convoquer = s
        .candidats
        .iter()
        .filter(|c| c.convoque_le.is_none())
        .count();
    let convoquer = move |_| {
        ecriture.lancer(async move {
            let n = session::client()
                .inscription_convoquer_session_test(id)
                .await?;
            Ok(format!("{n} convocation(s) envoyée(s)."))
        });
    };
    let dossiers = LocalResource::new(move || async move {
        session::client()
            .dossiers_inscription(Some(campagne_id))
            .await
    });
    let presents: Vec<Uuid> = s.candidats.iter().map(|c| c.dossier_id).collect();
    let presents = StoredValue::new(presents);
    view! {
        <section class="pile carte">
            <h4>{format!("{} : {}, {}", s.libelle, date_heure_paris(s.debut), s.lieu)}</h4>
            {s.surveillants.clone().map(|x| view! { <p>{format!("Surveillance : {x}")}</p> })}
            {s.consignes.clone().map(|x| view! { <p>{x}</p> })}
            <ul class="liste">
                {s.candidats.into_iter().map(|c| view! { <Candidat session_id=id c=c ecriture=ecriture/> }).collect_view()}
            </ul>
            {(a_convoquer > 0).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(convoquer)>{format!("Envoyer {a_convoquer} convocation(s)")}</Bouton>
            })}
            <details>
                <summary>"Ajouter des candidats"</summary>
                {move || match dossiers.get() {
                    Some(Ok(l)) => {
                        let deja = presents.get_value();
                        l.into_iter()
                            .filter(|d| !deja.contains(&d.id) && !["brouillon", "refuse", "validee", "desistement"].contains(&d.statut.as_str()))
                            .map(|d| {
                                let dossier = d.id;
                                view! {
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().inscription_ajouter_candidats_test(id, vec![dossier]).await?;
                                            Ok("Candidat ajouté.".to_string())
                                        });
                                    })>{format!("{} {}", d.eleve_nom.to_uppercase(), d.eleve_prenom)}</Bouton>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }
                    Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.message_utilisateur()/> }.into_any(),
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                }}
            </details>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Candidat(session_id: Uuid, c: CandidatTestDto, ecriture: Ecriture) -> impl IntoView {
    let dossier = c.dossier_id;
    let noter = move |presence: Option<&'static str>| {
        ecriture.lancer(async move {
            session::client()
                .inscription_presence_test(session_id, dossier, presence)
                .await?;
            Ok("Présence notée.".to_string())
        });
    };
    let etat = match c.presence.as_deref() {
        Some("present") => "présent",
        Some("absent") => "absent",
        _ if c.convoque_le.is_some() => "convoqué",
        _ => "à convoquer",
    };
    let besoins =
        (!c.besoins.is_empty()).then(|| format!(" (besoins annoncés : {})", c.besoins.join(", ")));
    view! {
        <li>
            {format!("{} {} : {etat}", c.eleve_nom.to_uppercase(), c.eleve_prenom)}
            {besoins}
            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| noter(Some("present")))>"Présent"</Bouton>
            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| noter(Some("absent")))>"Absent"</Bouton>
        </li>
    }
}

#[component]
fn NouvelleSession(campagne_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let s = || RwSignal::new(String::new());
    let (libelle, debut, lieu, surveillants, consignes) = (s(), s(), s(), s(), s());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        libelle.set(String::new());
        debut.set(String::new());
        recharger.run(());
    }));
    let creer = move |_| {
        ecriture.lancer(async move {
            let debut = lire_publication(&debut.get_untracked())
                .map(paris_vers_utc)
                .ok_or_else(|| {
                    ent_web_api::ApiError::Invalide("Indiquez la date et l'heure.".into())
                })?;
            let facultatif = |v: String| (!v.trim().is_empty()).then_some(v);
            session::client()
                .inscription_creer_session_test(
                    campagne_id,
                    &SessionTestBody {
                        libelle: libelle.get_untracked(),
                        debut,
                        lieu: lieu.get_untracked(),
                        surveillants: facultatif(surveillants.get_untracked()),
                        consignes: facultatif(consignes.get_untracked()),
                        dossiers: Vec::new(),
                    },
                )
                .await?;
            Ok("Session créée : ajoutez les candidats.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Nouvelle session"</summary>
            <div class="pile">
                <ChampTexte id="ts-libelle" libelle="Libellé" valeur=libelle/>
                <ChampTexte id="ts-debut" libelle="Date et heure (heure de Paris)" valeur=debut genre="datetime-local"/>
                <ChampTexte id="ts-lieu" libelle="Salle ou lieu" valeur=lieu/>
                <ChampTexte id="ts-surveillants" libelle="Surveillance (facultatif)" valeur=surveillants/>
                <ZoneTexte id="ts-consignes" libelle="Consignes aux familles (facultatif)" valeur=consignes/>
                <RetourEcriture ecriture=ecriture/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Créer la session"</Bouton>
            </div>
        </details>
    }
}
