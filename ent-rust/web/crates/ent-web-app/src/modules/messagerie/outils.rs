//! **Mes envois et mon absence** (`/web/messages/outils`) : envois différés, modèles, redirection pendant une absence,
//! résumé au retour, échanges avec les familles d'un élève ; **message téléphonique** (`/web/messages/telephone`).

use ent_web_ui::{
    Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Taille,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::nouveau::ChoixEleveRecherche;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, aujourdhui, date_heure_phrase, date_longue};

#[component]
pub fn PageOutilsMessages() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Mes envois et mon absence"/>
        <EnTetePage surtitre="Messagerie".to_string() titre="Mes envois et mon absence".to_string()>
            <LienBouton href="/web/messages".to_string() variante=Variante::Secondaire>"Mes conversations"</LienBouton>
        </EnTetePage>
        <Show when=move || droits.get().messagerie_personnel
            fallback=|| view! { <p class="texte-attenue">"Cette page est réservée au personnel."</p> }>
            <Differes/>
            <Absence/>
            <Retour/>
            <Modeles/>
            <Show when=move || droits.get().direction || moteur.with(|m| m.a("messagerie.fils_reserves.lire"))>
                <Historique/>
            </Show>
        </Show>
    }
}

#[component]
fn Differes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().envois_differes().await }
    });
    view! {
        <section aria-labelledby="msg-differes">
            <h2 id="msg-differes" class="vs-section-titre">"Envois pas encore partis"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun message en attente d'envoi."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|m| {
                            let id = m.message_id;
                            view! {
                                <li class="dis-personne">
                                    <p><a href=format!("/web/messages/{}", m.fil_id)>{m.sujet}</a></p>
                                    <p class="texte-attenue">{format!("Partira le {}", date_heure_phrase(m.remise_prevue_le))}</p>
                                    <p class="dis-texte">{m.corps}</p>
                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                        desactive=Signal::derive(move || ecriture.en_cours.get())
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().annuler_envoi_differe(id).await?;
                                            Ok("Envoi annulé.".to_string())
                                        }))>"Annuler l'envoi"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Pendant une absence, la famille qui lit un de mes fils voit à qui écrire. Jamais de motif.
#[component]
fn Absence() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let actuelle = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().ma_redirection().await }
    });
    let services = LocalResource::new(|| async { session::client().boites_service().await });
    let du = RwSignal::new(aujourdhui().to_string());
    let au = RwSignal::new(String::new());
    let vers = RwSignal::new(String::new());
    let poser = move |_| {
        let (Ok(d), Ok(f), Ok(b)) = (
            du.get_untracked().parse::<chrono::NaiveDate>(),
            au.get_untracked().parse::<chrono::NaiveDate>(),
            Uuid::parse_str(&vers.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez les deux dates et le service.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .poser_redirection(d, f, None, Some(b))
                .await?;
            Ok("Redirection enregistrée.".to_string())
        });
    };
    view! {
        <section aria-labelledby="msg-absence">
            <h2 id="msg-absence" class="vs-section-titre">"Pendant mon absence"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || actuelle.get().and_then(Result::ok).flatten().map(|r| view! {
                <p>{format!("Du {} au {} : vos interlocuteurs sont invités à écrire à {}.", date_longue(r.du), date_longue(r.au), r.vers)}</p>
                <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().annuler_redirection().await?;
                    Ok("Redirection retirée.".to_string())
                }))>"Retirer la redirection"</Bouton>
            })}
            <ChampTexte id="msg-abs-du" libelle="Du" valeur=du genre="date"/>
            <ChampTexte id="msg-abs-au" libelle="Au" valeur=au genre="date"/>
            {move || match services.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <Selection id="msg-abs-vers" libelle="Écrire plutôt à" valeur=vers
                        options={std::iter::once((String::new(), "Choisir un service…".to_string()))
                            .chain(l.iter().filter(|b| b.actif && b.sensibilite != "C3").map(|b| (b.id.to_string(), b.libelle.clone())))
                            .collect::<Vec<_>>()}/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(poser)>"Enregistrer"</Bouton>
                }.into_any(),
                Some(_) => view! { <p class="texte-attenue">"Vous n'êtes membre d'aucun service vers lequel rediriger."</p> }.into_any(),
                None => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Retour() -> impl IntoView {
    let depuis = RwSignal::new((aujourdhui() - chrono::Duration::days(7)).to_string());
    let resume = LocalResource::new(move || {
        let d = depuis.get().parse::<chrono::NaiveDate>().ok();
        async move {
            match d {
                Some(d) => session::client().resume_retour(d).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section aria-labelledby="msg-retour">
            <h2 id="msg-retour" class="vs-section-titre">"À mon retour"</h2>
            <ChampTexte id="msg-retour-depuis" libelle="Arrivé depuis le" valeur=depuis genre="date"/>
            {move || match resume.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resume.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Rien de nouveau."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul>
                        {l.into_iter().map(|a| view! {
                            <li>
                                <a href=format!("/web/messages/{}", a.fil_id)>{a.sujet}</a>
                                {format!(" · {} nouveau(x), dernier le {}", a.nouveaux, date_longue(a_paris(a.dernier_message_le).date()))}
                                {a.attend_reponse.then_some(" · attend une réponse")}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Modeles() -> impl IntoView {
    let droits = use_droits();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().modeles_portee().await }
    });
    let titre = RwSignal::new(String::new());
    let sujet = RwSignal::new(String::new());
    let corps = RwSignal::new(String::new());
    let pour_tous = RwSignal::new(false);
    let creer = move |_| {
        let (t, s, c) = (
            titre.get_untracked(),
            sujet.get_untracked(),
            corps.get_untracked(),
        );
        if t.trim().is_empty() || s.trim().is_empty() || c.trim().is_empty() {
            ecriture
                .erreur
                .set(Some("Donnez un titre, un objet et un texte.".into()));
            return;
        }
        let portee = if pour_tous.get_untracked() {
            "etablissement"
        } else {
            "personnel"
        };
        ecriture.lancer(async move {
            session::client()
                .creer_modele_portee(t.trim(), s.trim(), c.trim(), portee)
                .await?;
            for champ in [titre, sujet, corps] {
                champ.try_set(Default::default());
            }
            Ok("Modèle enregistré.".to_string())
        });
    };
    view! {
        <section aria-labelledby="msg-modeles">
            <h2 id="msg-modeles" class="vs-section-titre">"Mes modèles de message"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun modèle" message="Enregistrez un texte que vous écrivez souvent."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|m| {
                            let id = m.id;
                            let portee = match m.portee.as_str() {
                                "etablissement" => "tout l'établissement",
                                "boite" => "un service",
                                _ => "moi",
                            };
                            view! {
                                <li>
                                    <strong>{m.titre.clone()}</strong>{format!(" · {portee} · {}", m.sujet)}
                                    " "
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte
                                        libelle_accessible=format!("Retirer le modèle {}", m.titre)
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().retirer_modele(id).await?;
                                            Ok("Modèle retiré.".to_string())
                                        }))>"Retirer"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="msg-mod-titre" libelle="Titre du modèle" valeur=titre/>
            <ChampTexte id="msg-mod-sujet" libelle="Objet" valeur=sujet/>
            <ZoneTexte id="msg-mod-corps" libelle="Texte ({prenom}, {nom} et {classe} sont remplacés)" valeur=corps/>
            <Show when=move || droits.get().direction>
                <Case id="msg-mod-etab" libelle="Proposer à tout l'établissement" coche=pour_tous/>
            </Show>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(creer)>"Enregistrer le modèle"</Bouton>
        </section>
    }
}

/// Direction et vie scolaire : tout ce qui a été échangé avec la famille d'un élève, foyer par foyer.
#[component]
fn Historique() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let erreur = RwSignal::new(None::<String>);
    let liste = LocalResource::new(move || {
        let id = eleve.get().map(|(id, _)| id);
        async move {
            match id {
                Some(id) => session::client().historique_familles(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section aria-labelledby="msg-historique">
            <h2 id="msg-historique" class="vs-section-titre">"Échanges avec une famille"</h2>
            <ChoixEleveRecherche eleve=eleve erreur=erreur/>
            {move || match liste.get() {
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun échange que vous puissiez lire."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul>
                        {l.into_iter().map(|e| view! {
                            <li>
                                <strong>{e.famille}</strong>" · "
                                <a href=format!("/web/messages/{}", e.fil_id)>{e.sujet}</a>
                                {format!(" · {}", date_longue(a_paris(e.dernier_message_le).date()))}
                                {(e.etat != "ouvert").then_some(" · close")}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

const MOTIFS_APPEL: [(&str, &str); 4] = [
    ("absence_signalee", "Absence signalée"),
    ("information", "Information"),
    ("rendez_vous", "Rendez-vous"),
    ("autre", "Autre"),
];

/// Accueil : noter un appel pour le bon service (MSG-171).
#[component]
pub fn PageMessageTelephonique() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let erreur_eleve = RwSignal::new(None::<String>);
    let service = RwSignal::new(String::new());
    let appelant = RwSignal::new(String::new());
    let motif = RwSignal::new(MOTIFS_APPEL[0].0.to_string());
    let rappel = RwSignal::new(false);
    let texte = RwSignal::new(String::new());
    let services = LocalResource::new(move || {
        let id = eleve.get().map(|(id, _)| id);
        async move {
            match id {
                Some(id) => session::client().services_ecrivables(id).await.ok(),
                None => None,
            }
        }
    });
    let mes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().mes_messages_telephoniques().await }
    });
    let envoyer = move |_| {
        let (Some((e, _)), Ok(b)) = (
            eleve.get_untracked(),
            Uuid::parse_str(&service.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez l'élève et le service.".into()));
            return;
        };
        let (a, m, r, t) = (
            appelant.get_untracked(),
            motif.get_untracked(),
            rappel.get_untracked(),
            texte.get_untracked(),
        );
        if a.trim().is_empty() || t.trim().is_empty() {
            ecriture
                .erreur
                .set(Some("Indiquez qui appelle et ce qui est dit.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .saisir_message_telephonique(b, e, a.trim(), &m, r, t.trim())
                .await?;
            texte.try_set(Default::default());
            appelant.try_set(Default::default());
            Ok("Message transmis au service.".to_string())
        });
    };
    view! {
        <Title text="Message téléphonique"/>
        <EnTetePage surtitre="Messagerie".to_string() titre="Message téléphonique".to_string()>
            <LienBouton href="/web/messages".to_string() variante=Variante::Secondaire>"Mes conversations"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <ChoixEleveRecherche eleve=eleve erreur=erreur_eleve/>
        {move || services.get().flatten().map(|l| view! {
            <Selection id="tel-service" libelle="Pour quel service" valeur=service
                options={std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(l.iter().map(|s| (s.boite_id.to_string(), s.libelle.clone())))
                    .collect::<Vec<_>>()}/>
        })}
        <ChampTexte id="tel-appelant" libelle="Qui appelle (tel que dit au téléphone)" valeur=appelant/>
        <Selection id="tel-motif" libelle="Motif" valeur=motif
            options={MOTIFS_APPEL.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
        <ZoneTexte id="tel-texte" libelle="Message" valeur=texte/>
        <Case id="tel-rappel" libelle="Demande à être rappelé" coche=rappel/>
        <Bouton on_click=Callback::new(envoyer)>"Transmettre"</Bouton>
        <h2 class="vs-section-titre">"Saisis et pas encore pris en charge"</h2>
        {move || match mes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Tout a été pris en charge."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>
                    {l.into_iter().map(|m| view! {
                        <li>
                            {format!("{} · {} · {}", m.boite_libelle, m.appelant_libelle.unwrap_or_default(), date_longue(a_paris(m.cree_le).date()))}
                            {m.rappel_demande.then_some(" · rappel demandé")}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
