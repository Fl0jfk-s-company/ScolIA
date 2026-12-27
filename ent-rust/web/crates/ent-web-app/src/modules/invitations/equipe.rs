//! `/web/invitations-evenements` : événements, liste d'invités, réponses et export.
//! Droit : `agenda.evenements.publier` ou `inscriptions.gerer`.

use ent_web_api::types_invitations::*;
use ent_web_api::{adresse_export_invitation, ApiError};
use ent_web_ui::{
    use_notifications, AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Notifications,
    Selection, Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{effacement_immediat, libelle_statut, personnes_saisies};
use crate::modules::inscriptions::modele_decisions::lire_publication;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::temps::{a_paris, aujourdhui, date_heure_paris, paris_vers_utc};
use crate::noyau::{reconnexion, session};

/// Exécute un geste : message de retour, puis rechargement s'il a réussi.
fn geste<F>(notifications: Notifications, recharger: Callback<()>, message: &'static str, f: F)
where
    F: std::future::Future<Output = Result<(), ApiError>> + 'static,
{
    spawn_local(async move {
        match f.await {
            Ok(()) => {
                notifications.succes(message);
                recharger.run(());
            }
            Err(ApiError::NonConnecte) => {
                reconnexion::signaler_session_perdue();
                notifications.info(reconnexion::MESSAGE_SESSION_EXPIREE);
            }
            Err(e) => {
                notifications.info(e.message_utilisateur());
            }
        }
    })
}

#[component]
pub fn PageEquipeInvitations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().invitations().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let choisie = RwSignal::new(None::<String>);
    view! {
        <Title text="Invitations"/>
        <EnTetePage titre="Invitations à un événement" sous_titre="Réponses des familles sans compte".to_string()/>
        <p><a href="/web/evenements-invitations">"Inviter les participants d'un événement de l'agenda"</a></p>
        {move || match liste.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des événements…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé à l'équipe qui publie les événements."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) => {
                let mut choix: Vec<(String, String)> = l.iter().map(|e| (
                    e.id.to_string(),
                    format!("{} — {} ({})", e.reglages.titre, date_heure_paris(e.reglages.debut), libelle_statut(&e.statut)),
                )).collect();
                choix.push((String::new(), "Nouvel événement".into()));
                let selection = RwSignal::new(
                    choisie.get_untracked().unwrap_or_else(|| choix[0].0.clone()),
                );
                Effect::new(move |_| choisie.set(Some(selection.get())));
                let vide = l.is_empty();
                let l = StoredValue::new(l);
                view! {
                    {vide.then(|| view! { <EtatVide titre="Aucun événement" message="Créez le premier ci-dessous."/> })}
                    <Selection id="inv-evenement" libelle="Événement" valeur=selection options=choix/>
                    {move || {
                        let id = selection.get().parse::<Uuid>().ok();
                        let e = l.with_value(|l| l.iter().find(|e| Some(e.id) == id).cloned());
                        view! {
                            {e.clone().map(|e| view! { <Suivi evenement=e recharger=recharger/> })}
                            <Reglages evenement=e recharger=recharger/>
                        }
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Reglages(evenement: Option<InvEvenementDto>, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = evenement.as_ref().map(|e| e.id);
    let r = evenement.map(|e| e.reglages);
    let texte = |v: String| RwSignal::new(v);
    let moment = |t: chrono::DateTime<chrono::Utc>| a_paris(t).format("%Y-%m-%dT%H:%M").to_string();
    let champ = |f: &dyn Fn(&InvEvenementBody) -> String, defaut: &str| {
        RwSignal::new(r.as_ref().map(f).unwrap_or_else(|| defaut.to_string()))
    };
    let titre = champ(&|r| r.titre.clone(), "");
    let introduction = champ(&|r| r.introduction.clone(), "");
    let theme = champ(&|r| r.theme.clone(), "neutre");
    let lieu = champ(&|r| r.lieu.clone(), "");
    let debut = champ(&|r| moment(r.debut), "");
    let fin = champ(&|r| moment(r.fin), "");
    let cloture = texte(
        r.as_ref()
            .and_then(|r| r.cloture_le)
            .map(moment)
            .unwrap_or_default(),
    );
    let places = texte(
        r.as_ref()
            .and_then(|r| r.places_max)
            .map(|p| p.to_string())
            .unwrap_or_default(),
    );
    let personnes = champ(&|r| r.personnes_max.to_string(), "4");
    let obligatoire = RwSignal::new(r.as_ref().is_none_or(|r| r.liste_obligatoire));
    let destinataires = champ(&|r| r.destinataires.join(", "), "");
    let conservation = champ(&|r| r.conservation_mois.to_string(), "6");
    // L'enregistrement qui efface attend une confirmation.
    let a_confirmer = RwSignal::new(false);
    let envoyer = move |confirme: bool| {
        let lire = |s: RwSignal<String>| lire_publication(&s.get_untracked()).map(paris_vers_utc);
        let (Some(d), Some(f)) = (lire(debut), lire(fin)) else {
            notifications.info("Indiquez le début et la fin.");
            return;
        };
        let b = InvEvenementBody {
            titre: titre.get_untracked(),
            introduction: introduction.get_untracked(),
            theme: theme.get_untracked(),
            lieu: lieu.get_untracked(),
            debut: d,
            fin: f,
            cloture_le: lire(cloture),
            places_max: places.get_untracked().trim().parse().ok(),
            personnes_max: personnes.get_untracked().trim().parse().unwrap_or(4),
            liste_obligatoire: obligatoire.get_untracked(),
            destinataires: destinataires
                .get_untracked()
                .split([',', ';'])
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            conservation_mois: conservation.get_untracked().trim().parse().unwrap_or(6),
        };
        if !confirme
            && effacement_immediat(a_paris(b.fin).date(), b.conservation_mois, aujourdhui())
        {
            a_confirmer.set(true);
            return;
        }
        a_confirmer.set(false);
        geste(
            notifications,
            recharger,
            "Événement enregistré.",
            async move {
                match id {
                    Some(id) => session::client().modifier_invitation(id, &b).await,
                    None => session::client().creer_invitation(&b).await.map(|_| ()),
                }
            },
        );
    };
    view! {
        <details open=id.is_none()>
            <summary>{if id.is_some() { "Modifier l'événement" } else { "Nouvel événement" }}</summary>
            <ChampTexte id="inv-titre" libelle="Titre" valeur=titre requis=true/>
            <ZoneTexte id="inv-intro" libelle="Texte d'invitation" valeur=introduction/>
            <Selection id="inv-theme" libelle="Présentation" valeur=theme options=vec![
                ("neutre".to_string(), "Sobre".to_string()),
                ("remise_diplome".to_string(), "Remise de diplômes".to_string()),
            ]/>
            <ChampTexte id="inv-lieu" libelle="Lieu" valeur=lieu/>
            <ChampTexte id="inv-debut" libelle="Début (heure de Paris)" valeur=debut genre="datetime-local" requis=true/>
            <ChampTexte id="inv-fin" libelle="Fin" valeur=fin genre="datetime-local" requis=true/>
            <ChampTexte id="inv-cloture" libelle="Réponses attendues avant (facultatif)" valeur=cloture genre="datetime-local"/>
            <ChampTexte id="inv-places" libelle="Nombre de places (vide : sans limite)" valeur=places genre="number"/>
            <ChampTexte id="inv-pers" libelle="Personnes au plus par réponse" valeur=personnes genre="number"/>
            <Case id="inv-obligatoire" libelle="Réservé aux personnes de la liste d'invités" coche=obligatoire/>
            <ChampTexte id="inv-dest" libelle="Adresses prévenues à chaque réponse (facultatif)" valeur=destinataires/>
            <ChampTexte id="inv-conservation" libelle="Effacer les réponses après l'événement (mois)" valeur=conservation genre="number"/>
            {move || if a_confirmer.get() {
                view! {
                    <p role="alert">"Avec cette durée, l'événement, sa liste et ses réponses seront effacés à la prochaine purge. C'est irréversible."</p>
                    <Bouton on_click=Callback::new(move |_| envoyer(true))>"Enregistrer et effacer"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_confirmer.set(false))>"Annuler"</Bouton>
                }.into_any()
            } else {
                view! { <Bouton on_click=Callback::new(move |_| envoyer(false))>"Enregistrer"</Bouton> }.into_any()
            }}
        </details>
    }
}

#[component]
fn Suivi(evenement: InvEvenementDto, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = evenement.id;
    let detail =
        LocalResource::new(move || async move { session::client().invitation_detail(id).await });
    let relire = Callback::new(move |_| detail.refetch());
    let statut = move |s: &'static str, message: &'static str| {
        Callback::new(move |_| {
            geste(notifications, recharger, message, async move {
                session::client().statut_invitation(id, s).await
            })
        })
    };
    let effacer = RwSignal::new(false);
    let supprimer = Callback::new(move |_| {
        geste(notifications, recharger, "Événement effacé.", async move {
            session::client().supprimer_invitation(id).await
        })
    });
    let adresse = format!("/web/evenement/{}", evenement.slug);
    let bilan = format!(
        "{} invité(s) sur la liste, {} oui, {} non, {} personne(s) attendue(s)",
        evenement.invites, evenement.oui, evenement.non, evenement.personnes
    );
    let publie = evenement.statut == "publie";
    view! {
        <section aria-labelledby="inv-suivi" class="pile">
            <h2 id="inv-suivi">"Suivi"</h2>
            <p>{bilan}</p>
            <p>"Page à diffuser : "<a href=adresse.clone()>{adresse.clone()}</a></p>
            <p>
                {if publie {
                    view! {
                        <Bouton taille=Taille::Compacte on_click=statut("clos", "Réponses closes.")>"Clore les réponses"</Bouton>
                        <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=statut("brouillon", "Page retirée.")>"Retirer la page"</Bouton>
                    }.into_any()
                } else {
                    view! { <Bouton taille=Taille::Compacte on_click=statut("publie", "Page publiée.")>"Publier"</Bouton> }.into_any()
                }}
                <a href=adresse_export_invitation(id)>"Export tableur"</a>
            </p>
            {move || match detail.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des réponses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=relire/> }.into_any(),
                Some(Ok(d)) => view! { <Listes detail=d relire=relire/> }.into_any(),
            }}
            {move || if effacer.get() {
                view! {
                    <p role="alert">"La liste d'invités et toutes les réponses seront effacées. C'est irréversible."</p>
                    <Bouton on_click=supprimer>"Effacer définitivement"</Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| effacer.set(false))>"Annuler"</Bouton>
                }.into_any()
            } else {
                view! {
                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| effacer.set(true))>"Effacer l'événement"</Bouton>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Listes(detail: InvDetailDto, relire: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let id = detail.evenement.id;
    let classes: Vec<(String, RwSignal<bool>)> = detail
        .classes
        .iter()
        .map(|c| (c.clone(), RwSignal::new(false)))
        .collect();
    let choix_classes = StoredValue::new(classes.clone());
    let saisie = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let personnes = match personnes_saisies(&saisie.get_untracked()) {
            Ok(p) => p,
            Err(e) => {
                notifications.info(e);
                return;
            }
        };
        let b = InvInvitesAjoutBody {
            classes: choix_classes
                .get_value()
                .into_iter()
                .filter(|(_, c)| c.get_untracked())
                .map(|(n, _)| n)
                .collect(),
            personnes,
        };
        spawn_local(async move {
            match session::client().ajouter_invites(id, &b).await {
                Ok(a) => {
                    notifications.succes(a.message);
                    relire.run(());
                }
                Err(e) => {
                    notifications.info(e.message_utilisateur());
                }
            }
        });
    });

    // Réponse reçue par téléphone ou par courrier.
    let mut invites = vec![(String::new(), "Personne hors liste".to_string())];
    invites.extend(detail.invites.iter().map(|i| {
        (
            i.id.to_string(),
            format!("{} {} {}", i.nom, i.prenom, i.classe),
        )
    }));
    let invite = RwSignal::new(String::new());
    let (prenom, nom) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let presence = RwSignal::new(true);
    let personnes = RwSignal::new("1".to_string());
    let saisir = Callback::new(move |_| {
        let b = InvSaisieBody {
            invite_id: invite.get_untracked().parse().ok(),
            prenom: prenom.get_untracked(),
            nom: nom.get_untracked(),
            email: String::new(),
            presence: presence.get_untracked(),
            personnes: personnes.get_untracked().trim().parse().unwrap_or(1),
        };
        geste(notifications, relire, "Réponse enregistrée.", async move {
            session::client().saisir_reponse_invitation(id, &b).await
        });
    });

    let publie = detail.evenement.statut == "publie";
    let confirmer_envoi = RwSignal::new(false);
    let envoyer_liens = Callback::new(move |_| {
        confirmer_envoi.set(false);
        spawn_local(async move {
            match session::client().envoyer_liens_invitation(id).await {
                Ok(a) => {
                    notifications.succes(a.message);
                    relire.run(());
                }
                Err(e) => {
                    notifications.info(e.message_utilisateur());
                }
            }
        });
    });

    let sans_reponse: Vec<InvInviteDto> = detail
        .invites
        .iter()
        .filter(|i| i.presence.is_none())
        .cloned()
        .collect();
    view! {
        {(detail.masques > 0).then(|| view! {
            <p>{format!("{} élève(s) non affiché(s).", detail.masques)}</p>
        })}
        {publie.then(|| view! {
            <p>
                {move || if confirmer_envoi.get() {
                    view! {
                        <span role="alert">"Chaque invité sans réponse recevra un courriel avec un nouveau lien. "</span>
                        <Bouton on_click=envoyer_liens>"Envoyer"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer_envoi.set(false))>"Annuler"</Bouton>
                    }.into_any()
                } else {
                    view! {
                        <Bouton on_click=Callback::new(move |_| confirmer_envoi.set(true))>"Envoyer les liens personnels"</Bouton>
                    }.into_any()
                }}
            </p>
        })}
        <h3>{format!("Réponses ({})", detail.reponses.len())}</h3>
        <ul>
            {detail.reponses.into_iter().map(|r| {
                let rid = r.id;
                let effacer = Callback::new(move |_| {
                    geste(notifications, relire, "Réponse effacée.", async move {
                        session::client().supprimer_reponse_invitation(rid).await
                    })
                });
                view! {
                    <li>
                        {format!(
                            "{} {} {} : {}",
                            r.nom,
                            r.prenom,
                            r.classe,
                            if r.presence { format!("oui, {} personne(s)", r.personnes) } else { "non".into() },
                        )}" "
                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=effacer>"Effacer la réponse"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
        <details>
            <summary>{format!("Sans réponse ({})", sans_reponse.len())}</summary>
            <ul>
                {sans_reponse.into_iter().map(|i| {
                    let iid = i.id;
                    let lien = RwSignal::new(None::<String>);
                    let creer = Callback::new(move |_| {
                        spawn_local(async move {
                            match session::client().creer_lien_invite(iid).await {
                                Ok(l) => lien.set(Some(l.lien)),
                                Err(e) => {
                                    notifications.info(e.message_utilisateur());
                                }
                            }
                        });
                    });
                    let annuler = Callback::new(move |_| {
                        geste(notifications, relire, "Lien annulé.", async move {
                            session::client().annuler_lien_invite(iid).await
                        })
                    });
                    let retirer = Callback::new(move |_| {
                        geste(notifications, relire, "Invité retiré.", async move {
                            session::client().retirer_invite(iid).await
                        })
                    });
                    view! {
                        <li>
                            {format!("{} {} {}", i.nom, i.prenom, i.classe)}" "
                            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=creer>"Nouveau lien à remettre"</Bouton>
                            {i.lien_actif.then(|| view! {
                                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=annuler>"Annuler le lien"</Bouton>
                            })}
                            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=retirer>"Retirer"</Bouton>
                            {move || lien.get().map(|l| view! { <p><code>{l}</code></p> })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </details>
        <details>
            <summary>"Ajouter des invités"</summary>
            <fieldset>
                <legend>"Élèves des classes"</legend>
                {classes.into_iter().enumerate().map(|(n, (classe, coche))| view! {
                    <Case id=format!("inv-classe-{n}") libelle=classe coche=coche/>
                }).collect_view()}
            </fieldset>
            <ZoneTexte id="inv-personnes-libres" libelle="Autres personnes, une par ligne : Prénom ; Nom ; adresse e-mail (ou JJ/MM/AAAA)" valeur=saisie/>
            <Bouton on_click=ajouter>"Ajouter"</Bouton>
        </details>
        <details>
            <summary>"Saisir une réponse reçue autrement"</summary>
            <Selection id="inv-saisie-invite" libelle="Invité" valeur=invite options=invites/>
            {move || invite.get().is_empty().then(|| view! {
                <ChampTexte id="inv-saisie-prenom" libelle="Prénom" valeur=prenom/>
                <ChampTexte id="inv-saisie-nom" libelle="Nom" valeur=nom/>
            })}
            <Case id="inv-saisie-presence" libelle="Présent" coche=presence/>
            <ChampTexte id="inv-saisie-personnes" libelle="Nombre de personnes" valeur=personnes genre="number"/>
            <Bouton on_click=saisir>"Enregistrer la réponse"</Bouton>
        </details>
    }
}
