//! Sous une conversation : qui y participe, qui a lu, relancer, passer la main, clore, « c'est réglé », confidentialité,
//! redirection pendant une absence (socle 16, M2, M6, M9). Le serveur juge chaque geste.

use ent_web_api::{LectureFil, SuiviFil};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, LienBouton, Niveau, Selection, Taille, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_longue;

#[component]
pub fn SuiviConversation(
    fil_id: Signal<Option<Uuid>>,
    /// Nombre de messages affichés : un nouveau message fait relire le suivi.
    nb_messages: Signal<usize>,
    recharger: Callback<()>,
) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        recharger.run(());
    }));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        let _ = nb_messages.get();
        let id = fil_id.get();
        async move {
            let Some(id) = id else {
                return None;
            };
            let client = session::client();
            // Un complément illisible ne cache jamais la conversation.
            let Ok(suivi) = client.suivi_fil(id).await else {
                return None;
            };
            let lecture = client.lecture_fil(id).await.ok();
            Some((id, suivi, lecture))
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || donnees.get().flatten().map(|(fil, suivi, lecture)| view! {
            <Panneau fil=fil suivi=suivi lecture=lecture ecriture=ecriture/>
        })}
    }
}

#[component]
fn Panneau(
    fil: Uuid,
    suivi: SuiviFil,
    lecture: Option<LectureFil>,
    ecriture: Ecriture,
) -> impl IntoView {
    let droits = use_droits();
    let relancer = RwSignal::new(false);
    let clore = RwSignal::new(false);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let sensible = suivi.sensible;
    let relancee = suivi
        .relancee_le
        .map(|d| format!("Relance envoyée le {}.", date_longue(d.date_naive())));
    let redirections = suivi.redirections.clone();
    let passages = suivi.passages.clone();
    let participants = StoredValue::new(suivi.participants.clone());
    let (peut_relancer, peut_clore, peut_regle) =
        (suivi.peut_relancer, suivi.peut_clore, suivi.peut_dire_regle);
    let (peut_ajouter, peut_sensible) = (suivi.peut_ajouter, suivi.peut_marquer_sensible);
    let ouvert = suivi.etat == "ouvert";

    let lecture_vue = lecture.map(|l| {
        let prise = l.prise_en_charge.map(|p| match p.pris_par {
            Some(nom) => format!("{} · suivi par {nom}", p.libelle),
            None => p.libelle,
        });
        let dispo = l.disponibilite.and_then(|d| d.libelle);
        // Famille : « lu » sur son dernier message ; personnel : participant par participant.
        let mon_dernier = l.messages.last().map(|m| match (&m.lu_par, m.lu) {
            (Some(qui), true) => format!("Votre dernier message a été lu par {qui}."),
            (_, true) => "Votre dernier message a été lu.".to_string(),
            _ => "Votre dernier message n'a pas encore été lu.".to_string(),
        });
        let lecteurs: Vec<String> = l
            .participants
            .iter()
            .map(|p| match (p.lu_depuis, p.non_lu_apres_3_jours) {
                (_, true) => format!("{} : non lu depuis plus de trois jours", p.libelle),
                (Some(d), _) => format!(
                    "{} : a ouvert le {}",
                    p.libelle,
                    date_longue(d.date_naive())
                ),
                (None, _) => format!("{} : pas encore lu", p.libelle),
            })
            .collect();
        view! {
            {prise.map(|t| view! { <p class="texte-attenue">{t}</p> })}
            {dispo.map(|t| view! { <p class="texte-attenue">{t}</p> })}
            {mon_dernier.map(|t| view! { <p class="texte-attenue">{t}</p> })}
            {(!lecteurs.is_empty()).then(|| view! {
                <details>
                    <summary>"Qui a lu"</summary>
                    <ul>{lecteurs.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                </details>
            })}
        }
    });

    view! {
        {redirections.into_iter().map(|r| view! {
            <Alerte niveau=Niveau::Info titre=format!(
                "{} est absent(e) jusqu'au {} : vous pouvez écrire à {}.", r.absent, date_longue(r.jusqu_au), r.vers
            )/>
        }).collect_view()}
        {sensible.then(|| view! {
            <p class="texte-attenue">"Conversation confidentielle : seules les personnes qui y participent la lisent."</p>
        })}
        {lecture_vue}
        {relancee.map(|t| view! { <p class="texte-attenue">{t}</p> })}
        <div class="msg-suivi-actions">
            {peut_regle.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte desactive=occupe
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().dire_fil_regle(fil).await?;
                        Ok("C'est noté, merci.".to_string())
                    }))>"Merci, c'est réglé"</Bouton>
            })}
            {peut_relancer.then(|| view! {
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte desactive=occupe
                    on_click=Callback::new(move |_| relancer.set(true))>"Relancer les non-lecteurs"</Bouton>
            })}
            {peut_clore.then(|| view! {
                <Bouton variante=Variante::Discret taille=Taille::Compacte desactive=occupe
                    on_click=Callback::new(move |_| clore.set(true))>"Clore la conversation"</Bouton>
            })}
            {peut_sensible.then(|| view! {
                <Bouton variante=Variante::Discret taille=Taille::Compacte desactive=occupe
                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().marquer_fil_sensible(fil, !sensible).await?;
                        Ok(if sensible { "Confidentialité levée." } else { "Conversation rendue confidentielle." }.to_string())
                    }))>{if sensible { "Lever la confidentialité" } else { "Rendre confidentielle" }}</Bouton>
            })}
        </div>
        {move || (!participants.with_value(Vec::is_empty)).then(|| view! {
            <details>
                <summary>"Participants"</summary>
                <ul>
                    {participants.get_value().into_iter().map(|p| {
                        let id = p.id;
                        let retirable = p.cote == "etablissement" && !p.boite && ouvert;
                        let libelle = if p.moi { "Quitter" } else { "Retirer" };
                        view! {
                            <li>
                                {p.nom.clone()}
                                {retirable.then(|| view! {
                                    " "
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte desactive=occupe
                                        libelle_accessible=format!("{libelle} {}", p.nom)
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().retirer_participant_fil(fil, id).await?;
                                            Ok("Participant retiré.".to_string())
                                        }))>{libelle}</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {passages.clone().into_iter().map(|p| view! {
                    <p class="texte-attenue">
                        {format!("{} a passé la main à {} le {}", p.de, p.vers, date_longue(p.cree_le.date_naive()))}
                        {p.note.map(|n| format!(" : {n}"))}
                    </p>
                }).collect_view()}
                {peut_ajouter.then(|| view! { <Ajout fil=fil ecriture=ecriture/> })}
            </details>
        })}
        <Show when=move || droits.get().direction && ouvert>
            <Urgence fil=fil ecriture=ecriture/>
        </Show>
        <Confirmation
            ouvert=relancer
            id="msg-relance"
            titre="Relancer les non-lecteurs ?"
            message="Un avis neutre leur est envoyé, une seule fois pour ce message."
            libelle_confirmer="Relancer"
            on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                let n = session::client().relancer_fil(fil).await?;
                Ok(format!("Relance envoyée ({n} personne(s))."))
            }))
        />
        <Confirmation
            ouvert=clore
            id="msg-clore"
            titre="Clore la conversation ?"
            message="Plus personne ne pourra y répondre. Une nouvelle question ouvrira une nouvelle conversation."
            libelle_confirmer="Clore"
            on_confirmer=Callback::new(move |_| ecriture.lancer(async move {
                session::client().clore_fil_messages(fil).await?;
                Ok("Conversation close.".to_string())
            }))
        />
    }
}

/// Faire entrer un collègue, ou lui passer la main avec une note réservée au personnel.
#[component]
fn Ajout(fil: Uuid, ecriture: Ecriture) -> impl IntoView {
    let choix = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let collegues =
        LocalResource::new(
            move || async move { session::client().collegues_ajoutables(fil).await },
        );
    let agir = move |passer: bool| {
        let Ok(p) = Uuid::parse_str(&choix.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez la personne.".into()));
            return;
        };
        let texte = note.get_untracked();
        ecriture.lancer(async move {
            if passer {
                session::client().passer_la_main(fil, p, &texte).await?;
                Ok("Vous avez passé la main.".to_string())
            } else {
                session::client().ajouter_participant_fil(fil, p).await?;
                Ok("Personne ajoutée.".to_string())
            }
        });
    };
    view! {
        {move || match collegues.get() {
            Some(Ok(l)) => view! {
                <Selection id="msg-collegue" libelle="Collègue" valeur=choix
                    options={std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.iter().map(|c| (c.personne_id.to_string(), c.nom.clone())))
                        .collect::<Vec<_>>()}/>
                <ChampTexte id="msg-passage-note" libelle="Note pour le passage de main (jamais vue par la famille)" valeur=note/>
                <div class="msg-suivi-actions">
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(move |_| agir(false))>
                        "Ajouter à la conversation"
                    </Bouton>
                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| agir(true))>
                        "Passer la main et sortir"
                    </Bouton>
                </div>
            }.into_any(),
            Some(Err(_)) => view! { <p class="texte-attenue">"La liste des collègues n'a pas pu être lue."</p> }.into_any(),
            None => ().into_any(),
        }}
    }
}

/// Direction : répondre tout de suite malgré la plage calme, avec un motif gardé.
#[component]
fn Urgence(fil: Uuid, ecriture: Ecriture) -> impl IntoView {
    let corps = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let demander = move |_| {
        if corps.get_untracked().trim().is_empty() || motif.get_untracked().trim().is_empty() {
            ecriture
                .erreur
                .set(Some("Écrivez le message et le motif de l'urgence.".into()));
            return;
        }
        confirmer.set(true);
    };
    view! {
        <details>
            <summary>"Envoyer en urgence pendant la plage calme"</summary>
            <ZoneTexte id="msg-urgence-corps" libelle="Message" valeur=corps/>
            <ChampTexte id="msg-urgence-motif" libelle="Motif de l'urgence (gardé au journal)" valeur=motif/>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte on_click=Callback::new(demander)>"Envoyer tout de suite"</Bouton>
            <LienBouton href="/web/parametres/messagerie".to_string() variante=Variante::Discret>"Plage calme"</LienBouton>
        </details>
        <Confirmation
            ouvert=confirmer
            id="msg-urgence"
            titre="Envoyer maintenant ?"
            message="Le destinataire sera averti tout de suite, même la nuit ou le week-end."
            libelle_confirmer="Envoyer"
            on_confirmer=Callback::new(move |_| {
                let (c, m) = (corps.get_untracked(), motif.get_untracked());
                ecriture.lancer(async move {
                    session::client().repondre_en_urgence(fil, c.trim(), m.trim()).await?;
                    corps.try_set(Default::default());
                    motif.try_set(Default::default());
                    Ok("Message envoyé.".to_string())
                });
            })
        />
    }
}
