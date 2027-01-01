//! Diffusions (socle 8, N9) : composer, vérifier l'aperçu, confirmer, faire valider, suivre et relancer ; et, pour chacun,
//! les messages reçus. Le serveur décide des droits, du délai d'annulation et des quatre yeux.

use chrono::Utc;
use ent_web_api::{ApiError, Diffusion, RapportEnvoi, SuiviDiffusion};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Taille,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use serde_json::json;
use uuid::Uuid;

use super::modele::{libelle_blocage, libelle_statut_diffusion};
use crate::modules::frm::resultats::adresse_donnees_csv;
use crate::modules::inscriptions::modele_decisions::lire_publication;
use crate::modules::rh_statut::modele::{cellule_csv, csv};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, paris_vers_utc};

#[component]
pub fn PageDiffusions() -> impl IntoView {
    let moteur = use_droits_moteur();
    let compose = move || {
        let m = moteur.get();
        m.a("notifications.diffuser") || m.a("notifications.diffusion.valider")
    };
    view! {
        <Title text="Messages à tous"/>
        <EnTetePage
            titre="Messages à tous".to_string()
            sous_titre="Les messages envoyés à tout l'établissement, à un niveau, une classe ou un groupe.".to_string()
        />
        {move || compose().then(|| view! { <Composer/> })}
        <Recues/>
    }
}

#[component]
fn Composer() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().diffusions().await });
    let classes =
        LocalResource::new(|| async { session::client().classes(Utc::now().date_naive()).await });
    let titre = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let audience = RwSignal::new("etablissement".to_string());
    let classe = RwSignal::new(String::new());
    let niveau = RwSignal::new(String::new());
    let groupe = RwSignal::new(String::new());
    // Sans le droit de lire le référentiel, ces deux listes restent vides : la classe et l'établissement suffisent.
    let niveaux = LocalResource::new(|| async { session::client().niveaux().await });
    let groupes =
        LocalResource::new(|| async { session::client().groupes_structure(None, "", false).await });
    let quand = RwSignal::new(String::new());
    let cible = RwSignal::new("familles".to_string());
    let push = RwSignal::new(true);
    let email = RwSignal::new(true);
    let sms = RwSignal::new(false);
    let sans_donnee = RwSignal::new(false);
    let apercu = RwSignal::new(None::<Diffusion>);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        apercu.set(None);
        liste.refetch();
    }));
    let preparer = Callback::new(move |_| {
        if en_cours.get_untracked() {
            return;
        }
        let public = audience.get_untracked();
        let par_eleves = public != "etablissement";
        let choisi = match public.as_str() {
            "classe" => classe.get_untracked(),
            "niveau" => niveau.get_untracked(),
            "groupe" => groupe.get_untracked(),
            _ => String::new(),
        };
        let demande = json!({
            "titre": titre.get_untracked(),
            "texte": texte.get_untracked(),
            "audience_type": audience.get_untracked(),
            "audience_ref": Uuid::parse_str(&choisi).ok(),
            "cible": if par_eleves { "familles".to_string() } else { cible.get_untracked() },
            "canal_push": push.get_untracked(),
            "canal_email": email.get_untracked(),
            "canal_sms": sms.get_untracked(),
            "texte_c0": sans_donnee.get_untracked(),
        });
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            let r = session::client().apercu_diffusion(demande).await;
            en_cours.set(false);
            match r {
                Ok(a) => apercu.set(Some(a)),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <section class="ra-section" aria-labelledby="diff-nouveau">
            <h2 id="diff-nouveau" class="vs-section-titre">"Nouveau message"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id="diff-titre" libelle="Titre" valeur=titre/>
            <ZoneTexte id="diff-texte" libelle="Message" valeur=texte/>
            <label class="ui-champ__libelle" for="diff-audience">"À qui"</label>
            <select id="diff-audience" prop:value=move || audience.get() on:change=move |ev| audience.set(event_target_value(&ev))>
                <option value="etablissement">"Tout l'établissement"</option>
                <option value="classe">"Les familles d'une classe"</option>
                <option value="niveau">"Les familles d'un niveau"</option>
                <option value="groupe">"Les familles d'un groupe"</option>
            </select>
            {move || if audience.get() == "classe" {
                view! {
                    <label class="ui-champ__libelle" for="diff-classe">"Classe"</label>
                    <select id="diff-classe" prop:value=move || classe.get() on:change=move |ev| classe.set(event_target_value(&ev))>
                        <option value="">"Choisir"</option>
                        {move || classes.get().and_then(Result::ok).map(|l| l.into_iter().map(|c| view! {
                            <option value=c.id.to_string()>{c.libelle}</option>
                        }).collect_view())}
                    </select>
                }.into_any()
            } else if audience.get() == "niveau" {
                view! {
                    <label class="ui-champ__libelle" for="diff-niveau">"Niveau"</label>
                    <select id="diff-niveau" prop:value=move || niveau.get() on:change=move |ev| niveau.set(event_target_value(&ev))>
                        <option value="">"Choisir"</option>
                        {move || niveaux.get().and_then(Result::ok).map(|l| l.into_iter().filter(|n| n.actif).map(|n| view! {
                            <option value=n.id.to_string()>{n.libelle}</option>
                        }).collect_view())}
                    </select>
                }.into_any()
            } else if audience.get() == "groupe" {
                view! {
                    <label class="ui-champ__libelle" for="diff-groupe">"Groupe"</label>
                    <select id="diff-groupe" prop:value=move || groupe.get() on:change=move |ev| groupe.set(event_target_value(&ev))>
                        <option value="">"Choisir"</option>
                        {move || groupes.get().and_then(Result::ok).map(|l| l.into_iter().map(|g| view! {
                            <option value=g.id.to_string()>{g.libelle}</option>
                        }).collect_view())}
                    </select>
                }.into_any()
            } else {
                view! {
                    <label class="ui-champ__libelle" for="diff-cible">"Destinataires"</label>
                    <select id="diff-cible" prop:value=move || cible.get() on:change=move |ev| cible.set(event_target_value(&ev))>
                        <option value="familles">"Familles"</option>
                        <option value="personnels">"Personnels"</option>
                        <option value="tous">"Tous"</option>
                    </select>
                }.into_any()
            }}
            <fieldset class="ui-champ">
                <legend class="ui-champ__libelle">"En plus de l'ENT"</legend>
                <Case id="diff-push" libelle="Notification mobile" coche=push/>
                <Case id="diff-email" libelle="E-mail" coche=email/>
                <Case id="diff-sms" libelle="SMS" coche=sms/>
            </fieldset>
            <Case id="diff-c0" libelle="Ce texte ne contient aucune donnée sensible : l'envoyer en entier" coche=sans_donnee/>
            <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=preparer>"Voir l'aperçu"</Bouton>
            {move || apercu.get().map(|a| {
                let (id, empreinte) = (a.id, a.empreinte.clone());
                let bloque = !a.bloquants.is_empty();
                view! {
                    <div class="qualite-carte">
                        <h3>"Aperçu"</h3>
                        <p>{format!("{} personne(s), {} exclue(s), {} sans moyen de contact.", a.nb_personnes, a.nb_exclus, a.nb_non_joignables)}</p>
                        <p>{format!("Hors de l'ENT, on lira : « {} »", a.texte_externe)}</p>
                        {(a.nb_sms_segments > 0).then(|| view! { <p>{format!("{} segment(s) de SMS.", a.nb_sms_segments)}</p> })}
                        {a.remise_simulee.then(|| view! { <Alerte niveau=Niveau::Info titre="Aucun SMS, e-mail ni notification ne part encore : le message se lira dans l'ENT.".to_string()/> })}
                        {a.quatre_yeux.then(|| view! { <p>"Une deuxième personne devra valider."</p> })}
                        {a.bloquants.iter().map(|b| view! { <Alerte niveau=Niveau::Erreur titre=libelle_blocage(b)/> }).collect_view()}
                        {a.avertissements.iter().map(|b| view! { <Alerte niveau=Niveau::Avertissement titre=libelle_blocage(b)/> }).collect_view()}
                        <ChampTexte id="diff-quand" libelle="Envoyer plus tard (facultatif, heure de Paris)" valeur=quand genre="datetime-local"/>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours desactive=bloque on_click=Callback::new(move |_| {
                            let empreinte = empreinte.clone();
                            let programmee = lire_publication(&quand.get_untracked()).map(paris_vers_utc);
                            ecriture.lancer(async move {
                                session::client().confirmer_diffusion(id, &empreinte, programmee).await?;
                                Ok("Message confirmé.".to_string())
                            });
                        })>"Confirmer l'envoi"</Bouton>
                    </div>
                }
            })}
        </section>
        <section class="ra-section" aria-labelledby="diff-liste">
            <h2 id="diff-liste" class="vs-section-titre">"Messages préparés"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun message."/> }.into_any(),
                Some(Ok(mut l)) => view! {
                    <ul class="jvs-liste">
                        // Les envois programmés restés en attente d'abord.
                        {{
                            l.sort_by_key(|d| !(d.statut == "apercu" && d.public_avant.is_some()));
                            l
                        }.into_iter().map(|d| view! { <LigneDiffusion d=d ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneDiffusion(d: Diffusion, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let titre = d.titre.clone();
    let suivi = RwSignal::new(None::<Result<SuiviDiffusion, ApiError>>);
    let gestes: Vec<(&'static str, &'static str)> = match d.statut.as_str() {
        "en_attente_validation" if d.peut_valider => {
            vec![("valider", "Valider"), ("annuler", "Annuler")]
        }
        "en_attente_validation" => vec![("annuler", "Annuler")],
        // Un aperçu non confirmé se retire : sinon il reste à côté du message parti et peut repartir.
        "apercu" | "en_delai" => vec![("annuler", "Annuler")],
        "en_cours" => vec![("arreter", "Arrêter")],
        _ => Vec::new(),
    };
    let terminee = matches!(d.statut.as_str(), "terminee" | "suspendue");
    let correctif = RwSignal::new(String::new());
    let moteur = use_droits_moteur();
    let rapport = RwSignal::new(false);
    let voir = Callback::new(move |_| {
        spawn_local(async move { suivi.set(Some(session::client().suivi_diffusion(id).await)) });
    });
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{d.titre}</strong>
                <p class="texte-attenue">{format!("{} personne(s)", d.nb_personnes)}
                    {d.annulable_jusqua.filter(|_| d.statut == "en_delai").map(|j| format!(" · part le {}", date_heure_paris(j)))}
                </p>
                {d.public_avant.filter(|_| d.statut == "apercu").map(|avant| view! {
                    <p role="status"><strong>{if avant == d.nb_personnes {
                        "Pas parti à la date prévue : une deuxième personne doit valider. Confirmez ou annulez.".to_string()
                    } else {
                        format!(
                            "Pas parti à la date prévue : {} destinataire(s) au lieu de {avant}. Confirmez ou annulez.",
                            d.nb_personnes
                        )
                    }}</strong></p>
                })}
                // On ne confirme ni ne valide un message sans pouvoir le lire en entier.
                {matches!(d.statut.as_str(), "apercu" | "en_attente_validation").then(|| view! { <p>{d.texte}</p> })}
                {(d.statut == "en_attente_validation" && !d.peut_valider).then(|| view! {
                    <p class="texte-attenue">"En attente de la validation par une deuxième personne."</p>
                })}
                {move || suivi.get().map(|r| match r {
                    Err(e) => view! { <p class="ui-champ__erreur" role="alert">{e.message_utilisateur()}</p> }.into_any(),
                    Ok(s) => view! {
                        <p role="status">{format!("{} envoyé(s), {} lu(s), {} non lu(s), {} sans moyen de contact.", s.transmis, s.lus, s.non_lus, s.non_joignables)}</p>
                        {s.relancable.then(|| view! {
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().geste_diffusion(id, "relancer").await?;
                                Ok("Relance préparée : confirmez-la.".to_string())
                            }))>"Relancer les non-lecteurs"</Bouton>
                        })}
                        <details>
                            <summary>"Envoyer un correctif à ceux qui ont reçu"</summary>
                            <ZoneTexte id="diff-correctif" libelle="Texte du correctif" valeur=correctif/>
                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let texte = correctif.get_untracked();
                                ecriture.lancer(async move {
                                    session::client().corriger_diffusion(id, &texte).await?;
                                    Ok("Correctif préparé : confirmez-le.".to_string())
                                });
                            })>"Préparer le correctif"</Bouton>
                        </details>
                        {move || moteur.get().a("notifications.gerer").then(|| view! {
                            <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| rapport.update(|r| *r = !*r))>
                                "Envoyé à tort ? Voir qui l'a reçu"
                            </Bouton>
                        })}
                        {move || rapport.get().then(|| view! { <Rapport id=id/> })}
                    }.into_any(),
                })}
            </div>
            <Badge libelle=libelle_statut_diffusion(&d.statut) ton=TonEtat::Info/>
            <div class="ra-actions">
                {gestes.into_iter().map(|(geste, libelle)| view! {
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        libelle_accessible=format!("{libelle} : {titre}")
                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().geste_diffusion(id, geste).await?;
                            Ok("C'est fait.".to_string())
                        }))
                    >{libelle}</Bouton>
                }).collect_view()}
                {(d.statut == "apercu").then(|| {
                    let empreinte = d.empreinte.clone();
                    view! {
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let empreinte = empreinte.clone();
                            ecriture.lancer(async move {
                                session::client().confirmer_diffusion(id, &empreinte, None).await?;
                                Ok("Message confirmé.".to_string())
                            });
                        })>"Confirmer"</Bouton>
                    }
                })}
                {terminee.then(|| view! { <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=voir>"Suivi"</Bouton> })}
            </div>
        </li>
    }
}

/// Le rapport en tableur : un envoi par ligne, sans formule interprétable.
fn rapport_csv(r: &RapportEnvoi) -> String {
    let lignes: Vec<Vec<String>> = r
        .lignes
        .iter()
        .map(|l| {
            [
                l.destinataire.clone(),
                l.role.clone(),
                l.eleve.clone().unwrap_or_default(),
                l.canaux.clone(),
                l.envoye_le.map(date_heure_paris).unwrap_or_default(),
                l.ouvert_le.map(date_heure_paris).unwrap_or_default(),
            ]
            .iter()
            .map(|v| cellule_csv(v))
            .collect()
        })
        .collect();
    csv(
        &[
            "Destinataire",
            "Qualité",
            "Élève",
            "Canaux",
            "Reçu",
            "Ouvert",
        ],
        &lignes,
    )
}

#[component]
fn Rapport(id: Uuid) -> impl IntoView {
    // Chaque lecture est inscrite au journal des accès : une seule par ouverture.
    let rapport =
        LocalResource::new(move || async move { session::client().rapport_diffusion(id).await });
    view! {
        {move || match rapport.get() {
            None => view! { <p>"Établissement du rapport…"</p> }.into_any(),
            Some(Err(e)) => view! { <p class="ui-champ__erreur" role="alert">{e.message_utilisateur()}</p> }.into_any(),
            Some(Ok(r)) => {
                let adresse = adresse_donnees_csv(rapport_csv(&r).trim_start_matches('\u{feff}'));
                let ouverts = r.lignes.iter().filter(|l| l.ouvert_le.is_some()).count();
                view! {
                    <p>{format!("{} personne(s) l'ont reçu, {ouverts} l'ont ouvert. Établi le {}.", r.lignes.len(), date_heure_paris(r.etabli_le))}</p>
                    <a href=adresse download="rapport-envoi.csv">"Télécharger (tableur)"</a>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Recues() -> impl IntoView {
    let recues = LocalResource::new(|| async { session::client().diffusions_recues().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| recues.refetch()));
    view! {
        <section class="ra-section" aria-labelledby="diff-recues">
            <h2 id="diff-recues" class="vs-section-titre">"Reçus"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match recues.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| recues.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun message reçu."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|r| {
                            let id = r.diffusion_id;
                            let lu = r.lu_le.is_some();
                            view! {
                                <li class="jvs-ligne">
                                    <div>
                                        <strong>{r.titre.clone()}</strong>
                                        <span class="texte-attenue">{r.recue_le.map(|d| format!(" · {}", date_heure_paris(d)))}</span>
                                        <p>{r.texte}</p>
                                    </div>
                                    {if lu {
                                        view! { <Badge libelle="Lu" ton=TonEtat::Ok/> }.into_any()
                                    } else {
                                        view! {
                                            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                libelle_accessible=format!("J'ai lu : {}", r.titre)
                                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().lire_diffusion(id).await?;
                                                    Ok("Marqué comme lu.".to_string())
                                                }))
                                            >"J'ai lu"</Bouton>
                                        }.into_any()
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
