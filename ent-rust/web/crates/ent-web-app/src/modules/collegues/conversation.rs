//! Une conversation ou un salon : messages, envoi (avec pièce), réponse, correction, retrait, avis et membres.

use ent_web_api::{base64_encoder, ApiError, DetailCollegue, MembreCollegue, MessageCollegue};
use ent_web_ui::{
    Bouton, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_params_map};
use uuid::Uuid;

use super::liste::BASE;
use super::relire_toutes_les;
use crate::modules::messagerie::fichiers::{
    enregistrer_telechargement, lire_fichier_choisi, FichierChoisi, Lecture,
};
use crate::modules::visio::modele::page_appel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageConversationCollegue() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| params.with(|p| p.get("id").and_then(|s| s.parse::<Uuid>().ok())));
    view! {
        {move || match id.get() {
            Some(id) => view! { <Conversation id=id/> }.into_any(),
            None => view! { <EtatVide titre="Conversation introuvable"/> }.into_any(),
        }}
    }
}

#[component]
fn Conversation(id: Uuid) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().collegues_detail(id).await });
    // Messages affichés : la page courante, et les plus anciens chargés à la demande.
    let connus = RwSignal::new(Vec::<MessageCollegue>::new());
    let reste_avant = RwSignal::new(false);
    let messages = LocalResource::new(move || async move {
        let api = session::client();
        let l = api.collegues_messages(id, PAGE, None).await?;
        // Ouvrir vaut lire, jusqu'au dernier message reçu ; un échec sera retenté à la relecture suivante.
        if let Some(dernier) = l.last() {
            let _ = api.collegues_lu(id, dernier.id).await;
        }
        if connus.with_untracked(|c| sans_suite(c, &l)) {
            reste_avant.set(true);
            connus.set(l);
        } else {
            connus.update(|c| *c = fusionner(std::mem::take(c), l));
        }
        Ok::<_, ApiError>(())
    });
    relire_toutes_les(10, Callback::new(move |_| messages.refetch()));
    let recharger = Callback::new(move |_| {
        // Un message ancien vient peut-être d'être corrigé ou retiré : on repart de la page courante.
        connus.set(Vec::new());
        messages.refetch();
        detail.refetch();
    });
    let historique = Ecriture::nouveau(Callback::new(|_| {}));
    let remonter = Callback::new(move |premier: Uuid| {
        if historique.en_cours.get_untracked() {
            return;
        }
        historique.en_cours.set(true);
        historique.erreur.set(None);
        spawn_local(async move {
            match session::client()
                .collegues_messages(id, PAGE, Some(premier))
                .await
            {
                Ok(l) => {
                    reste_avant.set(l.len() >= PAGE as usize);
                    connus.update(|c| *c = fusionner(l, std::mem::take(c)));
                }
                Err(e) => historique
                    .erreur
                    .set(Some(crate::noyau::ecriture::message_echec(e))),
            }
            historique.en_cours.set(false);
        });
    });
    let moderer = Signal::derive(move || {
        detail
            .get()
            .and_then(Result::ok)
            .is_some_and(|d| d.peut_gerer)
    });
    let reponse = RwSignal::new(None::<(Uuid, String)>);
    let correction = RwSignal::new(None::<Uuid>);
    let texte = RwSignal::new(String::new());
    view! {
        <Title text="Conversation entre collègues"/>
        <div class="msg-badges">
            <LienBouton href=BASE variante=Variante::Secondaire>"Toutes les conversations"</LienBouton>
        </div>
        {move || detail.get().map(|d| match d {
            Ok(d) => view! { <Entete detail=d recharger=recharger/> }.into_any(),
            Err(e) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
        })}
        <Transition fallback=|| view! { <Squelette lignes=4 libelle="Chargement des messages…"/> }>
            {move || messages.get().map(|r| match r {
                Ok(()) if connus.with(Vec::is_empty) => view! { <EtatVide titre="Aucun message"/> }.into_any(),
                Ok(()) => {
                    let l = connus.get();
                    let reste = l.first().map(|m| m.id).filter(|_| reste_avant.get());
                    let citations = l.clone();
                    view! {
                        {reste.map(|p| view! {
                            <Bouton
                                variante=Variante::Secondaire
                                en_cours=Signal::derive(move || historique.en_cours.get())
                                on_click=Callback::new(move |_| remonter.run(p))
                            >"Messages précédents"</Bouton>
                        })}
                        {move || historique.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
                        <ol class="msg-fil" aria-label="Messages">
                            {l.into_iter().map(|m| {
                                let cite = m.reponse_a.and_then(|r| citations.iter().find(|x| x.id == r).map(extrait));
                                view! {
                                    <Bulle m=m cite=cite moderer=moderer reponse=reponse correction=correction texte=texte recharger=recharger/>
                                }
                            }).collect_view()}
                        </ol>
                    }.into_any()
                }
                Err(e) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            })}
        </Transition>
        <Saisie conv=id reponse=reponse correction=correction texte=texte recharger=recharger/>
    }
}

/// Messages demandés par page.
const PAGE: u32 = 100;

/// Ajoute une page aux messages déjà connus, sans doublon, du plus ancien au plus récent ; la page reçue fait foi.
fn fusionner(connus: Vec<MessageCollegue>, page: Vec<MessageCollegue>) -> Vec<MessageCollegue> {
    let recus: std::collections::HashSet<Uuid> = page.iter().map(|m| m.id).collect();
    let mut l: Vec<_> = connus
        .into_iter()
        .filter(|m| !recus.contains(&m.id))
        .chain(page)
        .collect();
    l.sort_by_key(|m| (m.cree_le, m.id));
    l
}

/// Une page pleine sans aucun message déjà connu laisse un trou entre les deux : on repart alors de cette page.
fn sans_suite(connus: &[MessageCollegue], page: &[MessageCollegue]) -> bool {
    page.len() >= PAGE as usize && !page.iter().any(|m| connus.iter().any(|c| c.id == m.id))
}

fn extrait(m: &MessageCollegue) -> String {
    let t: String = m.corps.chars().take(80).collect();
    format!("{} : {t}", m.auteur_nom)
}

#[component]
fn Entete(detail: DetailCollegue, recharger: Callback<()>) -> impl IntoView {
    let c = detail.conversation;
    let aller = use_navigate();
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let id = c.id;
    let avise = c.avis == "tout";
    let salon = c.nature == "salon";
    let noms = detail
        .membres
        .iter()
        .map(|m| m.nom.clone())
        .collect::<Vec<_>>()
        .join(", ");
    let basculer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .collegues_avis(id, if avise { "rien" } else { "tout" })
                .await
                .map(|_| {
                    if avise {
                        "Avis coupés."
                    } else {
                        "Avis activés."
                    }
                    .to_string()
                })
        });
    });
    let quitter = Callback::new(move |_| {
        let aller = aller.clone();
        ecriture.lancer(async move {
            let api = session::client();
            let moi = api.moi_securite().await?.user_id;
            api.collegues_retirer_membre(id, moi).await?;
            aller(BASE, Default::default());
            Ok("Vous avez quitté le salon.".to_string())
        });
    });
    let quittable = salon && c.membre && c.visibilite == "prive";
    let gerable = salon && detail.peut_gerer && !c.general;
    let prive = c.visibilite == "prive";
    let membres = detail.membres.clone();
    let droits_moteur = use_droits_moteur();
    view! {
        <EnTetePage surtitre="Messagerie".to_string() titre=c.nom.clone() sous_titre=c.description.clone()/>
        {salon.then(|| view! { <p>{format!("Membres : {noms}")}</p> })}
        <div class="msg-badges">
            // Socle 33 : appel en visio ; rien ne part avant le bouton « Appeler » de la salle.
            {move || droits_moteur.get().a("visio.appeler").then(|| view! {
                <LienBouton href=page_appel(id) variante=Variante::Primaire>"Appeler en visio"</LienBouton>
            })}
            <Bouton variante=Variante::Secondaire en_cours=occupe on_click=basculer>
                {if avise { "Ne plus me prévenir" } else { "Me prévenir des nouveaux messages" }}
            </Bouton>
            {quittable.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=quitter>"Quitter le salon"</Bouton>
            })}
        </div>
        {gerable.then(|| view! { <Gestion conv=id prive=prive membres=membres recharger=recharger/> })}
        {move || ecriture.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
    }
}

/// Gérance d'un salon : membres d'un salon privé, fermeture (confirmée).
#[component]
fn Gestion(
    conv: Uuid,
    prive: bool,
    membres: Vec<MembreCollegue>,
    recharger: Callback<()>,
) -> impl IntoView {
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let choix = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let presents: Vec<Uuid> = membres.iter().map(|m| m.user_id).collect();
    let ajouter = move || {
        let Ok(u) = choix.get_untracked().parse::<Uuid>() else {
            ecriture.erreur.set(Some("Choisissez un collègue.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .collegues_ajouter(conv, &[u])
                .await
                .map(|_| "Membre ajouté.".to_string())
        });
    };
    let aller = use_navigate();
    let fermer = Callback::new(move |_| {
        if !confirmer.get_untracked() {
            confirmer.set(true);
            return;
        }
        let aller = aller.clone();
        ecriture.lancer(async move {
            session::client().collegues_fermer(conv).await?;
            aller(BASE, Default::default());
            Ok("Salon fermé.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Gérer le salon"</summary>
            {prive.then(|| view! {
                <ul>
                    {membres.into_iter().map(|m| {
                        let u = m.user_id;
                        let retirer = Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().collegues_retirer_membre(conv, u).await.map(|_| "Membre retiré.".to_string())
                            });
                        });
                        view! {
                            <li>{m.nom}{if m.gerant { " (gérant)" } else { "" }}" "
                                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=retirer>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
                <p>"La personne ajoutée verra aussi les messages précédents du salon."</p>
                <form on:submit=move |ev| { ev.prevent_default(); ajouter(); }>
                    {move || annuaire.get().and_then(Result::ok).map(|a| {
                        let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir un collègue".to_string()))
                            .chain(a.into_iter().filter(|c| !presents.contains(&c.user_id)).map(|c| (c.user_id.to_string(), c.nom)))
                            .collect();
                        view! { <Selection id="col-ajout" libelle="Ajouter un membre" valeur=choix options=options desactive=occupe/> }
                    })}
                    <Bouton soumettre=true en_cours=occupe>"Ajouter"</Bouton>
                </form>
            })}
            <Bouton variante=Variante::Secondaire en_cours=occupe on_click=fermer>
                {move || if confirmer.get() { "Confirmer la fermeture du salon" } else { "Fermer le salon" }}
            </Bouton>
            {move || ecriture.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
        </details>
    }
}

#[component]
fn Bulle(
    m: MessageCollegue,
    cite: Option<String>,
    /// La personne gère le salon : elle peut retirer le message d'un autre.
    #[prop(into)]
    moderer: Signal<bool>,
    reponse: RwSignal<Option<(Uuid, String)>>,
    correction: RwSignal<Option<Uuid>>,
    texte: RwSignal<String>,
    recharger: Callback<()>,
) -> impl IntoView {
    let ecriture = Ecriture::nouveau(recharger);
    let id = m.id;
    let resume = extrait(&m);
    let corps = m.corps.clone();
    let repondre = Callback::new(move |_| {
        correction.set(None);
        reponse.set(Some((id, resume.clone())));
    });
    let corriger = Callback::new(move |_| {
        reponse.set(None);
        correction.set(Some(id));
        texte.set(corps.clone());
    });
    let retirer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .collegues_retirer(id)
                .await
                .map(|_| "Message retiré.".to_string())
        });
    });
    let quand = date_heure_paris(m.cree_le);
    let modifie = if m.modifie_le.is_some() {
        " (modifié)"
    } else {
        ""
    };
    view! {
        <li class="msg" class:msg--mien=m.de_moi>
            <article class="msg__carte">
            <p class="msg__entete">
                <strong class="msg__auteur">{if m.de_moi { "Moi".to_string() } else { m.auteur_nom.clone() }}</strong>
                <span class="msg__date">{quand}{modifie}</span>
            </p>
            {cite.map(|c| view! { <blockquote>{c}</blockquote> })}
            {if m.retire {
                view! { <p class="msg__corps"><em>"Message retiré"</em></p> }.into_any()
            } else {
                view! { <p class="msg__corps">{m.corps.clone()}</p> }.into_any()
            }}
            <div class="msg-badges">
            {m.pieces.into_iter().map(|p| {
                let (piece, nom, mime) = (p.id, p.nom.clone(), p.mime.clone());
                let prete = p.etat == "saine";
                let libelle = match p.etat.as_str() {
                    "saine" => format!("Télécharger {}", p.nom),
                    "en_quarantaine" => format!("{} : analyse en cours", p.nom),
                    _ => format!("{} : fichier refusé", p.nom),
                };
                let telecharger = Callback::new(move |_| {
                    let (nom, mime) = (nom.clone(), mime.clone());
                    spawn_local(async move {
                        match session::client().collegues_telecharger(piece).await {
                            Ok(o) => {
                                if let Err(m) = enregistrer_telechargement(&nom, &mime, &o) {
                                    ecriture.erreur.set(Some(m));
                                }
                            }
                            Err(e) => ecriture.erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                        }
                    });
                });
                view! {
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || !prete) on_click=telecharger>
                        {libelle}
                    </Bouton>
                }
            }).collect_view()}
            </div>
            <div class="msg-badges">
            {(!m.retire).then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=repondre>"Répondre"</Bouton>
                {m.de_moi.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=corriger>"Corriger"</Bouton>
                })}
                {move || (m.de_moi || moderer.get()).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=retirer>"Retirer"</Bouton>
                })}
            })}
            </div>
            {move || ecriture.erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
            </article>
        </li>
    }
}

#[component]
fn Saisie(
    conv: Uuid,
    reponse: RwSignal<Option<(Uuid, String)>>,
    correction: RwSignal<Option<Uuid>>,
    texte: RwSignal<String>,
    recharger: Callback<()>,
) -> impl IntoView {
    let fichier = RwSignal::new(None::<FichierChoisi>);
    // Identifiant gardé jusqu'au succès : un nouvel essai du même texte ne double pas le message. Un texte changé
    // entre-temps est un autre message (le serveur garderait sinon l'ancien sans rien dire).
    let envoi = RwSignal::new(None::<(Uuid, String)>);
    let champ = NodeRef::<leptos::html::Input>::new();
    let ecriture = Ecriture::nouveau(recharger);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let choisir = move |_| {
        let Some(input) = champ.get_untracked() else {
            return;
        };
        spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => fichier.set(Some(f)),
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    ecriture.erreur.set(Some(m));
                }
                Lecture::Aucun => fichier.set(None),
            }
        });
    };
    let vider = move || {
        envoi.set(None);
        texte.set(String::new());
        reponse.set(None);
        fichier.set(None);
        if let Some(i) = champ.get_untracked() {
            i.set_value("");
        }
    };
    let envoyer = move || {
        let corps = texte.get_untracked().trim().to_string();
        let piece = fichier.get_untracked();
        if corps.is_empty() && piece.is_none() {
            ecriture
                .erreur
                .set(Some("Écrivez un message ou joignez un fichier.".into()));
            return;
        }
        let en_correction = correction.get_untracked();
        let cite = reponse.get_untracked().map(|(i, _)| i);
        let id = envoi
            .get_untracked()
            .filter(|(_, c)| *c == corps)
            .map_or_else(nouvel_id, |(i, _)| i);
        envoi.set(Some((id, corps.clone())));
        ecriture.lancer(async move {
            let api = session::client();
            if let Some(m) = en_correction {
                api.collegues_corriger(m, &corps).await?;
                correction.set(None);
                envoi.set(None);
                texte.set(String::new());
                return Ok("Message corrigé.".to_string());
            } else {
                let message = api
                    .collegues_ecrire(conv, id, &corps, cite, piece.is_some())
                    .await?;
                if let Some(f) = piece {
                    let joint = api
                        .collegues_joindre(message, &f.nom, &f.mime, &base64_encoder(&f.octets))
                        .await;
                    // Fichier refusé (type, taille) : le renvoyer ne changerait rien. Le texte est parti, la saisie est
                    // libérée ; un envoi sans texte ne laisse pas de message vide. Une coupure, elle, garde tout.
                    if let Err(ApiError::Invalide(motif) | ApiError::Conflit(motif)) = joint {
                        let suite = if corps.is_empty() {
                            let _ = api.collegues_retirer(message).await;
                            "Rien n'a été envoyé"
                        } else {
                            "Le message est envoyé sans le fichier"
                        };
                        vider();
                        recharger.run(());
                        return Err(ApiError::Invalide(format!("{suite} : {motif}")));
                    }
                    joint?;
                }
            }
            vider();
            Ok("Message envoyé.".to_string())
        });
    };
    view! {
        <form class="msg-reponse carte" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            {move || reponse.get().map(|(_, r)| view! {
                <p>"En réponse à "{r}" "
                    <button type="button" on:click=move |_| reponse.set(None)>"Annuler"</button>
                </p>
            })}
            {move || correction.get().map(|_| view! {
                <p>"Correction d'un message "
                    <button type="button" on:click=move |_| { correction.set(None); texte.set(String::new()); }>"Annuler"</button>
                </p>
            })}
            <ZoneTexte id="col-texte" libelle="Message" valeur=texte desactive=occupe/>
            // Une correction ne change que le texte.
            <div class="ui-champ" hidden=move || correction.get().is_some()>
                <label class="ui-champ__libelle" for="col-fichier">"Joindre un fichier"</label>
                <input id="col-fichier" class="ui-champ__controle" type="file" node_ref=champ on:change=choisir/>
            </div>
            {move || ecriture.erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
            <div class="msg-reponse__actions"><Bouton soumettre=true en_cours=occupe>"Envoyer"</Bouton></div>
        </form>
    }
}

/// Identifiant d'envoi (`Uuid::new_v4` n'existe pas dans le navigateur, FRONTEND_LEPTOS §17).
fn nouvel_id() -> Uuid {
    #[cfg(target_arch = "wasm32")]
    {
        let alea = || (web_sys::js_sys::Math::random() * (u64::MAX as f64)) as u64;
        Uuid::from_u64_pair(alea(), alea())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Jamais exécuté côté serveur (l'envoi part d'un geste dans le navigateur).
        Uuid::nil()
    }
}
