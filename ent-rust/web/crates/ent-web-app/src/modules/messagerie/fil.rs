//! Conversation : messages dans l'ordre, pièces jointes, réponse, archivage et classement.
//! L'ouverture de la conversation enregistre l'accusé de lecture côté serveur (`GET /messages/fils/{id}`).

use std::collections::HashSet;

use ent_types::traduction::LANGUES_TRADUCTION;
use ent_web_api::{ApiError, ContexteFil, DetailFil, MessageFil};
use ent_web_ui::{
    use_notifications, Alerte, Avatar, Badge, Bouton, ChampTexte, Confirmation, Dialogue,
    EnTetePage, LienBouton, Niveau, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_params_map};
use uuid::Uuid;

use super::actions_protection::{BandeauRestriction, ProtectionFil};
use super::complements::{AnalyseDuFil, DocumentsDuFil, DroitsSurMessages};
use super::fichiers::{enregistrer_telechargement, lire_fichier_choisi, FichierChoisi, Lecture};
use super::gestes::{
    CartesMessage, GestesConversation, GestesLigne, GestesMessage, RechargerContexte,
};
use super::modele::{
    arret_definitif, auteur_affiche, en_local, libelle_accuses, libelle_date_heure,
    message_apres_envoi, nom_fichier_sur, ordonner_messages, phrase_absence, taille_lisible,
    valider_dossier, valider_message, valider_priorite, IssuePiece, MIME_PIECES, PIECE_MAX_OCTETS,
};
use super::plus_tard::PlusTard;
use super::suivi_fil::SuiviConversation;
use super::traduction::{a_demander, CorpsTraduit};
use super::{focaliser, focaliser_si_perdu, suivre_le_flux, traiter_echec};
use crate::modules::documents::{joindre_choisis, ChoisirDocuments};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::non_lus::use_non_lus;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageConversation() -> impl IntoView {
    let params = use_params_map();
    let id =
        Memo::new(move |_| params.with(|p| p.get("id").and_then(|s| Uuid::parse_str(&s).ok())));
    let moi = session::use_session().moi;
    let mon_id = Memo::new(move |_| moi.get().and_then(Result::ok).map(|m| m.user_id));
    let non_lus = use_non_lus();

    let detail: RwSignal<Option<DetailFil>> = RwSignal::new(None);
    let erreur: RwSignal<Option<ApiError>> = RwSignal::new(None);

    let charger = Callback::new(move |_: ()| {
        let Some(fil_id) = id.get_untracked() else {
            erreur.set(Some(ApiError::Introuvable("conversation".into())));
            return;
        };
        spawn_local(async move {
            match session::client().detail_fil(fil_id).await {
                Ok(d) => {
                    let premiere_fois = detail.with_untracked(Option::is_none);
                    erreur.set(None);
                    detail.set(Some(d));
                    if premiere_fois {
                        focaliser_si_perdu("contenu");
                    }
                    // L'ouverture a enregistré les accusés : le compteur de la navigation baisse.
                    if let Some(n) = non_lus {
                        n.rafraichir.run(());
                    }
                }
                Err(e) => erreur.set(Some(e)),
            }
        });
    });
    Effect::new(move |_| {
        id.track();
        detail.set(None);
        erreur.set(None);
        charger.run(());
    });

    let titre = move || {
        detail
            .with(|d| d.as_ref().map(|d| d.fil.sujet.clone()))
            .unwrap_or_else(|| "Conversation".to_string())
    };

    view! {
        <Title text=titre/>
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=navigation::MESSAGES>"Messages"</a>
            <span aria-hidden="true">" › "</span>
            <span aria-current="page">"Conversation"</span>
        </nav>
        {move || {
            erreur
                .get()
                .map(|e| view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| {
                        erreur.set(None);
                        charger.run(());
                    })/>
                })
        }}
        {move || {
            (detail.with(Option::is_none) && erreur.with(Option::is_none))
                .then(|| view! { <Squelette lignes=4 libelle="Chargement de la conversation…"/> })
        }}
        <Show when=move || detail.with(Option::is_some)>
            <Conversation detail=detail mon_id=mon_id/>
        </Show>
    }
}

/// Résumé du fil par l'assistant, à la demande : rien n'est envoyé sans ce clic, et rien n'est gardé.
#[component]
fn ResumeFil(fil: Uuid) -> impl IntoView {
    let resume = RwSignal::new(None::<(String, Option<Uuid>)>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let demander = move |_| {
        resume.set(None);
        ecriture.lancer(async move {
            session::client()
                .ia_resumer_fil(fil)
                .await
                .map_err(crate::modules::ia::modele::erreur_assistant)
                .map(|r| {
                    resume.set(Some((r.texte, r.journal_id)));
                    "Résumé prêt.".to_string()
                })
        });
    };
    view! {
        <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
            on_click=Callback::new(demander)>"Résumer ce fil"</Bouton>
        <RetourEcriture ecriture=ecriture/>
        {move || resume.get().map(|(t, journal)| view! {
            <p class="ia-reponse">{t}</p>
            <p class="ui-champ__aide">"Résumé automatique : relisez le fil avant d'agir."</p>
            {journal.map(|id| view! { <crate::modules::ia::copilote::Avis journal_id=id/> })}
        })}
    }
}

#[component]
fn Conversation(detail: RwSignal<Option<DetailFil>>, mon_id: Memo<Option<Uuid>>) -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    let navigate = use_navigate();
    let notifications = use_notifications();
    let non_lus = use_non_lus();

    let fil = Memo::new(move |_| detail.with(|d| d.as_ref().map(|d| d.fil.clone())));
    let fil_id = move || fil.get().map(|f| f.id);
    let archive = Memo::new(move |_| fil.get().map(|f| f.archive).unwrap_or(false));
    let messages = Memo::new(move |_| {
        detail.with(|d| {
            d.as_ref()
                .map(|d| ordonner_messages(d.messages.clone()))
                .unwrap_or_default()
        })
    });

    let alerte_majeur = RwSignal::new(None::<String>);
    // --- Cartes d'action et réponse d'absence -------------------------------------------------
    let contexte = RwSignal::new(ContexteFil::default());
    let relire_contexte = Callback::new(move |_: ()| {
        let Some(f) = fil.get_untracked().map(|f| f.id) else {
            return;
        };
        spawn_local(async move {
            // Un échec laisse la conversation lisible sans ces compléments.
            if let Ok(c) = session::client().contexte_conversation(f).await {
                contexte.set(c);
            }
        });
    });
    Effect::new(move |_| {
        messages.with(Vec::len);
        relire_contexte.run(());
    });
    provide_context(contexte);
    provide_context(RechargerContexte(relire_contexte));

    // --- Élève concerné : la route du fil ne donne pas son nom --------------------------------
    // Personnel : libellés d'élèves ; famille : ses enfants ; élève : lui-même (pas de nom à chercher).
    let eleve_libelle: RwSignal<Option<String>> =
        RwSignal::new(fil.get_untracked().and_then(|f| f.eleve_label));
    if eleve_libelle.with_untracked(Option::is_none) {
        if let Some(eleve_id) = fil.get_untracked().map(|f| f.eleve_id) {
            let personnel = droits.get_untracked().messagerie_personnel;
            spawn_local(async move {
                let client = session::client();
                let libelle = if personnel {
                    client
                        .messagerie_libelles_eleves(&[eleve_id])
                        .await
                        .ok()
                        .and_then(|l| l.into_iter().find(|x| x.id == eleve_id))
                        .map(|x| x.label)
                } else {
                    client
                        .enfants_messagerie()
                        .await
                        .ok()
                        .and_then(|l| l.into_iter().find(|e| e.id == eleve_id))
                        .map(|e| format!("{} {}", e.prenom, e.nom))
                };
                eleve_libelle.set(libelle);
            });
        }
    }

    // --- Traduction (I-015) : demandée à l'ouverture pour les derniers messages, ou au bouton --------
    let en_demande = RwSignal::new(HashSet::<Uuid>::new());
    let demandes = StoredValue::new(HashSet::<Uuid>::new());
    let traduire = Callback::new(move |message: Uuid| {
        let Some(fid) = fil_id() else { return };
        demandes.update_value(|d| {
            d.insert(message);
        });
        en_demande.update(|d| {
            d.insert(message);
        });
        spawn_local(async move {
            let issue = session::client().traduire_message(fid, message).await;
            en_demande.update(|d| {
                d.remove(&message);
            });
            // Un refus ne gêne pas la lecture : l'original est déjà là.
            if let Ok(t) = issue {
                detail.update(|d| {
                    if let Some(m) = d
                        .as_mut()
                        .and_then(|d| d.messages.iter_mut().find(|m| m.id == message))
                    {
                        m.traduction = (t.etat != "inutile").then_some(t);
                    }
                });
            }
        });
    });
    Effect::new(move |_| {
        let a_faire = messages.with(|m| demandes.with_value(|d| a_demander(m, d)));
        for id in a_faire {
            traduire.run(id);
        }
    });
    let signaler = Callback::new(move |message: Uuid| {
        let Some(fid) = fil_id() else { return };
        spawn_local(async move {
            match session::client().signaler_traduction(fid, message).await {
                Ok(_) => {
                    notifications.succes("Traduction signalée : elle est masquée.");
                    if let Ok(d) = session::client().detail_fil(fid).await {
                        detail.set(Some(d));
                    }
                }
                Err(e) => {
                    notifications.info(e.message_utilisateur());
                }
            }
        });
    });
    let langue_famille =
        Memo::new(move |_| detail.with(|d| d.as_ref().and_then(|d| d.langue_famille.clone())));

    // --- Messages d'erreur d'actions (archivage, classement, téléchargement) -------------
    let erreur_action: RwSignal<Option<String>> = RwSignal::new(None);
    let en_action = RwSignal::new(false);

    let recharger = Callback::new(move |_: ()| {
        let Some(fid) = fil_id() else { return };
        spawn_local(async move {
            if let Ok(d) = session::client().detail_fil(fid).await {
                detail.set(Some(d));
            }
        });
    });

    suivre_le_flux(recharger);

    // --- Téléchargement d'une pièce jointe ------------------------------------------------
    let telechargement: RwSignal<Option<Uuid>> = RwSignal::new(None);
    let telecharger = Callback::new({
        move |(piece_id, nom, mime): (Uuid, String, String)| {
            if telechargement.get_untracked().is_some() {
                return;
            }
            telechargement.set(Some(piece_id));
            erreur_action.set(None);
            spawn_local(async move {
                match session::client().telecharger_piece(piece_id).await {
                    Ok(octets) => {
                        if let Err(m) =
                            enregistrer_telechargement(&nom_fichier_sur(&nom), &mime, &octets)
                        {
                            erreur_action.set(Some(m));
                        }
                    }
                    Err(e) => erreur_action.set(Some(traiter_echec(&e))),
                }
                telechargement.set(None);
            });
        }
    });

    // --- Archiver -------------------------------------------------------------------------
    let confirmer_archivage = RwSignal::new(false);
    let archiver = Callback::new({
        let navigate = navigate.clone();
        move |_: ()| {
            let Some(fid) = fil_id() else { return };
            if en_action.get_untracked() {
                return;
            }
            en_action.set(true);
            erreur_action.set(None);
            let navigate = navigate.clone();
            spawn_local(async move {
                match session::client().archiver_fil(fid).await {
                    Ok(_) => {
                        notifications.succes("Conversation archivée.");
                        if let Some(n) = non_lus {
                            n.rafraichir.run(());
                        }
                        navigate(navigation::MESSAGES, Default::default());
                    }
                    Err(e) => {
                        erreur_action.set(Some(traiter_echec(&e)));
                        focaliser("msg-erreur-action");
                    }
                }
                en_action.set(false);
            });
        }
    });

    // --- Classer (priorité et dossier) ----------------------------------------------------
    let classement_ouvert = RwSignal::new(false);
    let priorite = RwSignal::new("normale".to_string());
    let dossier = RwSignal::new(String::new());
    let erreur_dossier: RwSignal<Option<String>> = RwSignal::new(None);
    let ouvrir_classement = Callback::new(move |_: ()| {
        if let Some(f) = fil.get_untracked() {
            priorite.set(valider_priorite(&f.priorite).to_string());
            dossier.set(f.dossier.unwrap_or_default());
            erreur_dossier.set(None);
            classement_ouvert.set(true);
        }
    });
    let classer = {
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let Some(fid) = fil_id() else { return };
            if en_action.get_untracked() {
                return;
            }
            let dossier_valide = match valider_dossier(&dossier.get_untracked()) {
                Ok(d) => d,
                Err(m) => {
                    erreur_dossier.set(Some(m));
                    return;
                }
            };
            erreur_dossier.set(None);
            en_action.set(true);
            let priorite_choisie = valider_priorite(&priorite.get_untracked());
            spawn_local(async move {
                match session::client()
                    .classer_fil(fid, priorite_choisie, dossier_valide.as_deref())
                    .await
                {
                    Ok(classe) => {
                        // La réponse ne porte ni libellé d'élève ni compteur : on ne reprend que le classement.
                        detail.update(|d| {
                            if let Some(d) = d {
                                d.fil.priorite = classe.priorite;
                                d.fil.dossier = classe.dossier;
                            }
                        });
                        classement_ouvert.set(false);
                        notifications.succes("Classement enregistré.");
                    }
                    Err(e) => erreur_dossier.set(Some(traiter_echec(&e))),
                }
                en_action.set(false);
            });
        }
    };

    // --- Réponse --------------------------------------------------------------------------
    let corps = RwSignal::new(String::new());
    let erreur_corps: RwSignal<Option<String>> = RwSignal::new(None);
    let erreur_envoi: RwSignal<Option<String>> = RwSignal::new(None);
    let erreur_fichier: RwSignal<Option<String>> = RwSignal::new(None);
    let fichier: RwSignal<Option<FichierChoisi>> = RwSignal::new(None);
    let en_envoi = RwSignal::new(false);
    let champ_fichier = NodeRef::<leptos::html::Input>::new();
    let documents = RwSignal::new(Vec::<(Uuid, String)>::new());

    let choisir_fichier = move |_| {
        erreur_fichier.set(None);
        let Some(champ) = champ_fichier.get() else {
            return;
        };
        spawn_local(async move {
            match lire_fichier_choisi(&champ).await {
                Lecture::Aucun => fichier.set(None),
                Lecture::Fichier(f) => fichier.set(Some(f)),
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    champ.set_value("");
                    erreur_fichier.set(Some(m));
                }
            }
        });
    };
    let retirer_fichier = Callback::new(move |_: ()| {
        fichier.set(None);
        erreur_fichier.set(None);
        if let Some(champ) = champ_fichier.get_untracked() {
            champ.set_value("");
        }
        focaliser("msg-fichier");
    });

    let envoyer = {
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            if en_envoi.get_untracked() {
                return;
            }
            let Some(fid) = fil_id() else { return };
            let texte = match valider_message(&corps.get_untracked()) {
                Ok(t) => t,
                Err(m) => {
                    erreur_corps.set(Some(m));
                    focaliser("msg-reponse");
                    return;
                }
            };
            erreur_corps.set(None);
            erreur_envoi.set(None);
            en_envoi.set(true);
            let piece = fichier.get_untracked();
            let a_joindre = documents.get_untracked();
            spawn_local(async move {
                let client = session::client();
                let message = match client.repondre_fil(fid, &texte).await {
                    Ok(m) => m,
                    Err(e) => {
                        // Rien n'est envoyé : le texte reste dans le champ. Sur 401/403/429 on s'arrête là.
                        erreur_envoi.set(Some(traiter_echec(&e)));
                        en_envoi.set(false);
                        focaliser("msg-erreur-envoi");
                        return;
                    }
                };
                let issue = match piece {
                    None => IssuePiece::SansPiece,
                    Some(p) => match client
                        .joindre_piece(message.id, &p.nom, &p.mime, &p.octets)
                        .await
                    {
                        Ok(_) => IssuePiece::Jointe,
                        Err(e) => IssuePiece::Echec(traiter_echec(&e)),
                    },
                };
                // Les documents choisis suivent le message ; un refus est signalé sans le retirer.
                if let Err(m) = joindre_choisis(a_joindre, "message", message.id).await {
                    notifications.info(m);
                }
                documents.set(Vec::new());
                corps.set(String::new());
                fichier.set(None);
                if let Some(champ) = champ_fichier.get_untracked() {
                    champ.set_value("");
                }
                // Relecture du fil : le message (et sa pièce) y figurent avec leur auteur.
                match client.detail_fil(fid).await {
                    Ok(d) => detail.set(Some(d)),
                    Err(e) if arret_definitif(&e) => {
                        erreur_envoi.set(Some(traiter_echec(&e)));
                    }
                    Err(_) => {}
                }
                match &issue {
                    IssuePiece::Echec(_) => {
                        notifications.info(message_apres_envoi(&issue));
                    }
                    _ => {
                        notifications.succes(message_apres_envoi(&issue));
                    }
                }
                if let Some(n) = non_lus {
                    n.rafraichir.run(());
                }
                en_envoi.set(false);
                focaliser("msg-reponse");
            });
        }
    };

    view! {
        <EnTetePage
            titre=Signal::derive(move || fil.get().map(|f| f.sujet).unwrap_or_default())
            sous_titre=Signal::derive(move || {
                eleve_libelle
                    .get()
                    .map(|e| format!("À propos de {e}"))
                    .unwrap_or_default()
            })
            compacte=true
        >
            {move || {
                droits.get().messagerie_personnel.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=ouvrir_classement>"Classer"</Bouton>
                    {move || {
                        (!archive.get())
                            .then(|| view! {
                                <Bouton
                                    variante=Variante::Secondaire
                                    en_cours=en_action
                                    on_click=Callback::new(move |_| confirmer_archivage.set(true))
                                >
                                    "Archiver"
                                </Bouton>
                            })
                    }}
                })
            }}
        </EnTetePage>

        <p class="msg-badges">
            {move || fil.get().filter(|f| f.est_prioritaire() && droits.get().messagerie_personnel).map(|_| view! { <Badge libelle="Prioritaire" ton=TonEtat::Avertissement/> })}
            {move || archive.get().then(|| view! { <Badge libelle="Archivée"/> })}
            {move || {
                fil.get()
                    .filter(|_| droits.get().messagerie_personnel)
                    .and_then(|f| f.dossier)
                    .map(|d| view! { <Badge libelle=format!("Dossier {d}") ton=TonEtat::Info/> })
            }}
        </p>

        {move || {
            erreur_action
                .get()
                .map(|m| view! {
                    <div id="msg-erreur-action" tabindex="-1">
                        <Alerte niveau=Niveau::Erreur titre=m on_fermer=Callback::new(move |_| erreur_action.set(None))/>
                    </div>
                })
        }}

        {move || {
            contexte.with(|c| c.absents.clone()).into_iter().map(|a| view! {
                <Alerte niveau=Niveau::Info titre=phrase_absence(&a.nom, &a.jusqu_au)/>
            }).collect_view()
        }}
        <section aria-labelledby="msg-liste-titre" class="msg-section">
            <h2 id="msg-liste-titre" class="ui-sr">"Messages de la conversation"</h2>
            <ol class="msg-fil">
                <For
                    each=move || messages.get()
                    key=|m| (m.id, m.nb_accuses, m.pieces.len(), m.corps.clone(), format!("{:?}", m.traduction))
                    children=move |m| view! { <LigneMessage premier=messages.with_untracked(|l| l.first().is_some_and(|p| p.id == m.id)) message=m mon_id=mon_id telechargement=telechargement telecharger=telecharger recharger=recharger en_demande=en_demande traduire=traduire signaler=signaler/> }
                />
            </ol>
            <GestesConversation fil_id=Signal::derive(fil_id) recharger=recharger/>
            {move || fil.get().map(|f| {
                let personnel = droits.get().messagerie_personnel;
                let moi = mon_id.get();
                let mien = messages.with(|l| l.iter().rev().find(|m| Some(m.auteur_user_id) == moi).map(|m| m.id));
                let extraits: Vec<(Uuid, String)> = messages.with(|l| l.iter()
                    .map(|m| (m.id, format!("{} : {}", m.auteur_label.clone().unwrap_or_default(), m.corps.chars().take(60).collect::<String>())))
                    .collect());
                view! {
                    <DocumentsDuFil fil_id=f.id eleve_id=f.eleve_id mon_message=mien.filter(|_| personnel)/>
                    {personnel.then(|| view! { <AnalyseDuFil fil_id=f.id/> })}
                    {droits.get().direction.then(|| view! { <DroitsSurMessages messages=extraits recharger=recharger/> })}
                }
            })}
            <SuiviConversation fil_id=Signal::derive(fil_id) nb_messages=Signal::derive(move || messages.with(Vec::len)) recharger=recharger/>
            <ProtectionFil fil_id=Signal::derive(fil_id) recharger=recharger/>
            <BandeauRestriction/>
        </section>

        <Show
            when=move || detail.with(|d| d.as_ref().is_none_or(|d| d.peut_repondre != Some(false)))
            fallback=|| view! {
                <Alerte niveau=Niveau::Info titre="Cette conversation est fermée aux réponses pour le moment.".to_string()/>
            }
        >
        <section aria-labelledby="msg-reponse-titre" class="msg-section">
            <form class="msg-reponse carte" on:submit=envoyer novalidate>
                <h2 id="msg-reponse-titre" class="msg-reponse__titre">"Répondre"</h2>
                {move || fil_id().filter(|_| droits.get().messagerie_personnel && moteur.with(|m| m.a("ia.utiliser"))).map(|f| view! {
                    <LienBouton href=format!("/web/assistant/message?fil={f}") variante=Variante::Secondaire>
                        "Rédiger avec l'assistant"
                    </LienBouton>
                })}
                {move || fil_id().filter(|_| droits.get().messagerie_personnel && moteur.with(|m| m.a("ia.utiliser")))
                    .map(|f| view! { <ResumeFil fil=f/> })}
                {move || langue_famille.get().map(|l| {
                    let nom = LANGUES_TRADUCTION.iter().find(|(c, _)| *c == l).map(|(_, n)| (*n).to_string()).unwrap_or(l);
                    view! { <p class="ui-champ__aide">{format!("Cette famille lit en {nom} : faites des phrases courtes.")}</p> }
                })}
                <div on:focusout=move |_| {
                    if !droits.get_untracked().messagerie_personnel {
                        return;
                    }
                    let (Some(f), texte) = (fil_id(), corps.get_untracked()) else {
                        return;
                    };
                    if texte.trim().is_empty() {
                        return alerte_majeur.set(None);
                    }
                    spawn_local(async move {
                        alerte_majeur.set(session::client().alerte_redaction(f, &texte).await.ok().flatten());
                    });
                }>
                    <ZoneTexte
                        id="msg-reponse"
                        libelle="Votre réponse"
                        valeur=corps
                        requis=true
                        erreur=erreur_corps
                        desactive=en_envoi
                    />
                </div>
                {move || alerte_majeur.get().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m/> })}
                <div class="ui-champ">
                    <label class="ui-champ__libelle" for="msg-fichier">"Pièce jointe (facultative)"</label>
                    <input
                        id="msg-fichier"
                        class="ui-champ__controle"
                        type="file"
                        node_ref=champ_fichier
                        accept=MIME_PIECES.join(",")
                        aria-describedby="msg-fichier-aide"
                        disabled=move || en_envoi.get()
                        on:change=choisir_fichier
                    />
                    <p id="msg-fichier-aide" class="ui-champ__aide">
                        {format!("PDF, image, texte ou document bureautique, {} au maximum.", taille_lisible(PIECE_MAX_OCTETS as i64))}
                    </p>
                    {move || erreur_fichier.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                    {move || {
                        fichier
                            .get()
                            .map(|f| view! {
                                <p class="msg-fichier-choisi">
                                    <span>{format!("{} ({})", f.nom, taille_lisible(f.octets.len() as i64))}</span>
                                    <Bouton variante=Variante::Discret taille=ent_web_ui::Taille::Compacte on_click=retirer_fichier>
                                        "Retirer"
                                    </Bouton>
                                </p>
                            })
                    }}
                </div>
                {move || droits.get().messagerie_personnel.then(|| view! { <ChoisirDocuments id="msg-doc" choisis=documents/> })}
                {move || {
                    erreur_envoi
                        .get()
                        .map(|m| view! {
                            <div id="msg-erreur-envoi" tabindex="-1">
                                <Alerte niveau=Niveau::Erreur titre=m>
                                    <p>"Votre texte est conservé. Vous pouvez réessayer."</p>
                                </Alerte>
                            </div>
                        })
                }}
                <div class="msg-reponse__actions">
                    <Bouton soumettre=true en_cours=en_envoi>"Envoyer la réponse"</Bouton>
                </div>
                <PlusTard fil_id=Signal::derive(fil_id) corps=corps recharger=recharger/>
            </form>
        </section>
        </Show>

        <Confirmation
            ouvert=confirmer_archivage
            id="msg-archiver"
            titre="Archiver cette conversation ?"
            message="Elle quittera la boîte principale et restera consultable dans la vue « Archivées »."
            libelle_confirmer="Archiver"
            on_confirmer=archiver
        />

        <Dialogue ouvert=classement_ouvert titre="Classer la conversation" id="msg-classer">
            <form class="msg-classer" on:submit=classer novalidate>
                <Selection
                    id="msg-priorite"
                    libelle="Priorité"
                    valeur=priorite
                    options=vec![
                        ("normale".to_string(), "Normale".to_string()),
                        ("haute".to_string(), "Prioritaire".to_string()),
                    ]
                />
                <ChampTexte
                    id="msg-dossier-saisie"
                    libelle="Dossier"
                    valeur=dossier
                    aide="Facultatif. Lettres, chiffres, tirets (par exemple vs, scolarite)."
                    erreur=erreur_dossier
                />
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| classement_ouvert.set(false))>
                        "Annuler"
                    </Bouton>
                    <Bouton soumettre=true en_cours=en_action>"Enregistrer"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn LigneMessage(
    premier: bool,
    message: MessageFil,
    mon_id: Memo<Option<Uuid>>,
    telechargement: RwSignal<Option<Uuid>>,
    telecharger: Callback<(Uuid, String, String)>,
    recharger: Callback<()>,
    en_demande: RwSignal<HashSet<Uuid>>,
    traduire: Callback<Uuid>,
    signaler: Callback<Uuid>,
) -> impl IntoView {
    let mien = mon_id.get_untracked() == Some(message.auteur_user_id);
    let auteur = auteur_affiche(&message, mon_id.get_untracked());
    let date = en_local(&message.created_at)
        .map(|d| libelle_date_heure(d, aujourdhui()))
        .unwrap_or_default();
    let accuse = if mien {
        libelle_accuses(message.nb_accuses)
    } else {
        None
    };
    let pieces = message.pieces.clone();
    view! {
        <li class="msg" class:msg--mien=mien>
            <article class="msg__carte">
                <header class="msg__entete">
                    <Avatar nom=auteur.clone() accent=mien/>
                    <strong class="msg__auteur">{auteur}</strong>
                    <time class="msg__date" datetime=message.created_at.clone()>{date}</time>
                </header>
                <CorpsTraduit
                    message_id=message.id
                    corps=message.corps.clone()
                    traduction=message.traduction.clone()
                    en_demande=en_demande
                    traduire=traduire
                    signaler=signaler
                />
                {(!pieces.is_empty()).then(|| view! {
                    <ul class="msg__pieces" aria-label="Pièces jointes">
                        {pieces
                            .into_iter()
                            .map(|p| {
                                let id = p.id;
                                let nom = p.nom.clone();
                                let mime = p.mime_type.clone();
                                let libelle = format!("Télécharger la pièce jointe {}", p.nom);
                                // Pièce en analyse ou refusée : on le dit, sans proposer un téléchargement qui échouerait.
                                if let Some(etat) = p.libelle_etat.clone() {
                                    return view! { <li class="texte-attenue">{format!("{} : {etat}", p.nom)}</li> }.into_any();
                                }
                                view! {
                                    <li>
                                        <Bouton
                                            variante=Variante::Secondaire
                                            taille=ent_web_ui::Taille::Compacte
                                            libelle_accessible=libelle
                                            en_cours=Signal::derive(move || telechargement.get() == Some(id))
                                            on_click=Callback::new(move |_| telecharger.run((id, nom.clone(), mime.clone())))
                                        >
                                            {format!("{} ({})", p.nom, taille_lisible(p.taille_octets))}
                                        </Bouton>
                                    </li>
                                }
                                .into_any()
                            })
                            .collect_view()}
                    </ul>
                })}
                {accuse.map(|a| view! { <p class="msg__accuse">{a}</p> })}
                {(mien && !message.corps.starts_with("Message retiré par ")).then(|| view! { <GestesMessage message_id=message.id corps=message.corps.clone() recharger=recharger/> })}
                <CartesMessage message_id=message.id mien=mien/>
                <GestesLigne fil_id=message.fil_id message_id=message.id mien=mien premier=premier recharger=recharger/>
            </article>
        </li>
    }
}
