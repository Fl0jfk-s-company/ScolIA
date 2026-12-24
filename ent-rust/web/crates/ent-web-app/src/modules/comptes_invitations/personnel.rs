//! Agents sans compte : aperçu (aucun envoi), puis envoi confirmé, avec le profil d'accès choisi.

use std::collections::HashMap;

use ent_types::personnels::{InvitationLotLigneDto, InvitationsLotBody};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Annonce, Bouton, Dialogue, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::message_envoi;
use super::modele::{libelle_resultat_agent, PAQUET_AGENTS};
use crate::modules::personnels_annuaire::modele::options_profils;
use crate::noyau::droits_moteur::use_droits_moteur;
use crate::noyau::reconnexion;
use crate::noyau::session;

/// Lignes d'un aperçu ou d'un envoi, avec les noms des agents.
type Lot = Vec<(String, InvitationLotLigneDto)>;

async fn lancer(profil: String, apercu: bool, seuls: Option<Vec<Uuid>>) -> Result<Lot, ApiError> {
    let agents = session::client()
        .annuaire_personnel("", "actif,prevu")
        .await?;
    let noms: HashMap<Uuid, String> = agents
        .iter()
        .map(|a| (a.agent_id, a.nom_affiche.clone()))
        .collect();
    let ids: Vec<Uuid> = match seuls {
        Some(v) => v,
        None => agents.iter().map(|a| a.agent_id).collect(),
    };
    let mut sortie = Vec::new();
    for paquet in ids.chunks(PAQUET_AGENTS) {
        let demande = InvitationsLotBody {
            agent_ids: paquet.to_vec(),
            profil: profil.clone(),
            apercu,
        };
        for l in session::client().inviter_agents_en_lot(&demande).await? {
            let nom = noms
                .get(&l.agent_id)
                .cloned()
                .unwrap_or_else(|| "Agent non listé".to_string());
            sortie.push((nom, l));
        }
    }
    Ok(sortie)
}

#[component]
pub fn SectionPersonnel() -> impl IntoView {
    let moteur = use_droits_moteur();
    let profil = RwSignal::new("prof".to_string());
    let lot = RwSignal::new(None::<Lot>);
    let apercu = RwSignal::new(true);
    let en_cours = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let confirmation = RwSignal::new(false);
    let annonce = RwSignal::new(String::new());

    // Changer de profil invalide l'aperçu : on n'envoie que ce qui a été prévisualisé.
    Effect::new(move |_| {
        profil.track();
        lot.set(None);
    });

    let a_envoyer = Signal::derive(move || {
        if !apercu.get() {
            return Vec::new();
        }
        lot.get()
            .unwrap_or_default()
            .iter()
            .filter(|(_, l)| l.resultat == "a_envoyer")
            .map(|(_, l)| l.agent_id)
            .collect::<Vec<_>>()
    });

    let executer = move |est_apercu: bool| {
        if en_cours.get_untracked() {
            return;
        }
        let seuls = (!est_apercu).then(|| a_envoyer.get_untracked());
        confirmation.set(false);
        en_cours.set(true);
        erreur.set(None);
        let choisi = profil.get_untracked();
        spawn_local(async move {
            match lancer(choisi, est_apercu, seuls).await {
                Ok(l) => {
                    let n = l
                        .iter()
                        .filter(|(_, x)| {
                            x.resultat == if est_apercu { "a_envoyer" } else { "envoyee" }
                        })
                        .count();
                    annonce.set(if est_apercu {
                        format!("Aperçu : {n} agent(s) à inviter.")
                    } else {
                        format!("{n} invitation(s) envoyée(s).")
                    });
                    apercu.set(est_apercu);
                    lot.set(Some(l));
                }
                Err(ApiError::NonConnecte) => reconnexion::signaler_session_perdue(),
                Err(e) => erreur.set(Some(message_envoi(&e))),
            }
            en_cours.set(false);
        });
    };

    view! {
        <Show when=move || moteur.get().a("personnels.inviter")>
            <section class="invitations__bloc" aria-labelledby="inv-personnel">
                <h2 id="inv-personnel">"Personnel sans compte"</h2>
                <p>"Choisissez le profil d'accès, regardez l'aperçu, puis envoyez. Un même profil vaut pour tout le lot : les profils différents s'envoient l'un après l'autre depuis l'annuaire."</p>
                <div class="invitations__outils">
                    <Selection id="inv-profil" libelle="Profil d'accès" valeur=profil options=options_profils()/>
                    <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || en_cours.get())
                        on_click=Callback::new(move |_| executer(true))>
                        "Voir l'aperçu"
                    </Bouton>
                    <Bouton variante=Variante::Primaire
                        desactive=Signal::derive(move || a_envoyer.get().is_empty() || en_cours.get())
                        on_click=Callback::new(move |_| confirmation.set(true))>
                        {move || format!("Envoyer ({})", a_envoyer.get().len())}
                    </Bouton>
                </div>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || (en_cours.get() && lot.get().is_none()).then(|| view! { <Squelette lignes=3 libelle="Préparation…"/> })}
                {move || lot.get().map(|l| view! {
                    <ul class="invitations__liste">
                        {l.into_iter()
                            .filter(|(_, x)| x.resultat != "deja_un_acces")
                            .map(|(nom, x)| view! {
                                <li><strong>{nom}</strong>" : "{libelle_resultat_agent(&x.resultat)}</li>
                            })
                            .collect_view()}
                    </ul>
                })}
                <Dialogue ouvert=confirmation titre="Inviter le personnel ?" id="inv-personnel-confirmer">
                    <p>{move || format!("{} agent(s) vont recevoir un e-mail d'invitation avec le profil choisi.", a_envoyer.get().len())}</p>
                    <div class="ui-dialogue__actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmation.set(false))>"Retour"</Bouton>
                        <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| executer(false))>"Envoyer"</Bouton>
                    </div>
                </Dialogue>
                <Annonce message=Signal::derive(move || annonce.get())/>
            </section>
        </Show>
    }
}
