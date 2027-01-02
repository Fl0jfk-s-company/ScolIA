//! La page d'une demande (demandeur et service) et le registre de santé et de sécurité au travail.

use ent_types::demandes::{
    ClotureDto, DossierDto, FichierDto, FichierEnvoiDto, MessageDto, NouveauMessageDto,
};
use ent_web_ui::{
    Alerte, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille, Variante, ZoneTexte,
};
use leptos::html::Input;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele::{
    libelle_champ, libelle_etape, libelle_option, libelle_resultat, libelle_statut, ISSUES,
};
use crate::modules::cahier::fichiers::{
    lire_fichier_choisi, ouvrir_adresse, FichierChoisi, Lecture,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageDossier() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|v| v.parse::<Uuid>().ok()));
    let dossier = LocalResource::new(move || async move {
        match id() {
            Some(id) => Some(session::client().demandes_dossier(id).await),
            None => None,
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| dossier.refetch()));
    view! {
        <Title text="Demande"/>
        <RetourEcriture ecriture=ecriture/>
        {move || match dossier.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la demande…"/> }.into_any(),
            Some(None) => view! { <EtatVide titre="Demande introuvable"/> }.into_any(),
            Some(Some(Err(e))) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/>
            }.into_any(),
            Some(Some(Ok(d))) => view! { <Dossier d=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

fn date(d: chrono::DateTime<chrono::Utc>) -> String {
    d.with_timezone(&chrono::Local)
        .format("%d/%m/%Y %H:%M")
        .to_string()
}

/// Valeur d'une information telle qu'on l'affiche : les codes de liste deviennent des mots.
fn valeur_affichee(champ: &str, valeur: &str) -> String {
    match champ {
        "lieu" | "precision_lieu" | "suggestions" => valeur.to_string(),
        "type_attestation" | "objet_perdu" => libelle_option(valeur),
        _ if valeur.contains('_') => libelle_option(valeur),
        _ => valeur.to_string(),
    }
}

#[component]
fn Mesures(id: Uuid, actuelles: Option<String>, saisie: bool, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(actuelles.clone().unwrap_or_default());
    view! {
        <section aria-labelledby="dos-mesures" class="classe-section">
            <h2 id="dos-mesures">"Mesures au registre"</h2>
            {if saisie {
                view! {
                    <Alerte niveau=Niveau::Info titre="Ce texte est lu par tout le personnel : aucune information médicale."/>
                    <ZoneTexte id="dos-mesures-texte" libelle="Mesures prises ou prévues" valeur=texte/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        let t = texte.get_untracked();
                        if t.trim().is_empty() {
                            ecriture.manque("Écrivez votre message.");
                            return;
                        }
                        ecriture.lancer(async move {
                            session::client().demandes_noter_mesures(id, t).await.map(|_| "Mesures portées au registre.".to_string())
                        });
                    })>"Porter au registre"</Bouton>
                }.into_any()
            } else {
                view! { <p>{actuelles}</p> }.into_any()
            }}
        </section>
    }
}

#[component]
fn Dossier(d: DossierDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let version = d.version;
    let sous_titre = format!(
        "{} · {} · {}",
        d.numero,
        d.nature,
        libelle_resultat(&d.statut, d.issue.as_deref())
    );
    let titre = d.objet.clone().unwrap_or_else(|| d.nature.clone());
    let service = d.cote_service;
    view! {
        <EnTetePage titre=titre sous_titre=sous_titre>
            <a class="ui-btn ui-btn--secondaire" href=if service { "/web/demandes/file" } else { "/web/demandes/mes" }>"Retour à la liste"</a>
        </EnTetePage>
        <section aria-labelledby="dos-demande" class="classe-section">
            <h2 id="dos-demande">"La demande"</h2>
            <p class="texte-attenue">
                {d.demandeur.clone().map(|n| format!("Demandée par {n}. "))}
                {d.depose_le.map(|x| format!("Envoyée le {}.", date(x)))}
            </p>
            {d.texte.clone().map(|t| view! { <p>{t}</p> })}
            <ul class="ui-liste">
                {d.infos.iter().filter(|i| i.champ != "signe").map(|i| view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__detail">{libelle_champ(&i.champ)}</span>
                        <span class="ui-liste__titre">{valeur_affichee(&i.champ, &i.valeur)}</span>
                    </li>
                }).collect_view()}
            </ul>
            <ListeFichiers demande=id fichiers=d.fichiers.clone() ecriture=ecriture/>
            <div class="classe-section">
                {d.peut_prendre.then(|| view! {
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().demandes_prendre(id, version).await.map(|_| "Demande prise en charge.".to_string())
                    }))>"Prendre en charge"</Bouton>
                })}
                {d.peut_relacher.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().demandes_relacher(id, version).await.map(|_| "Demande remise dans la file.".to_string())
                    }))>"Remettre dans la file"</Bouton>
                })}
                {d.peut_annuler.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                        session::client().demandes_annuler(id, version).await.map(|_| "Demande annulée.".to_string())
                    }))>"Annuler ma demande"</Bouton>
                })}
            </div>
        </section>
        {(d.peut_noter_mesures || d.mesures_registre.is_some()).then(|| view! {
            <Mesures id=id actuelles=d.mesures_registre.clone() saisie=d.peut_noter_mesures ecriture=ecriture/>
        })}
        <section aria-labelledby="dos-echanges" class="classe-section">
            <h2 id="dos-echanges">"Échanges"</h2>
            {if d.messages.is_empty() {
                view! { <EtatVide titre="Aucun message pour le moment"/> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste" aria-label="Messages">
                        {d.messages.clone().into_iter().map(|m| view! { <Message demande=id m=m ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {d.peut_repondre.then(|| view! { <Reponse id=id version=version service=service cloture=d.peut_cloturer ecriture=ecriture/> })}
            {(!d.peut_repondre).then(|| view! { <Alerte niveau=Niveau::Info titre="Cette demande est terminée."/> })}
        </section>
        <section aria-labelledby="dos-suivi" class="classe-section">
            <h2 id="dos-suivi">"Suivi"</h2>
            <ul class="ui-liste">
                {d.etapes.iter().map(|e| view! {
                    <li class="ui-liste__element">
                        <span class="ui-liste__titre">{libelle_etape(&e.etape)}</span>
                        <span class="ui-liste__detail">{date(e.le)}</span>
                    </li>
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn Message(demande: Uuid, m: MessageDto, ecriture: Ecriture) -> impl IntoView {
    let entete = format!(
        "{} · {}{}",
        m.auteur,
        date(m.le),
        if m.interne { " · note interne" } else { "" }
    );
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__detail">{entete}</span>
                <span>{m.texte.unwrap_or_else(|| "Message retiré.".to_string())}</span>
                <ListeFichiers demande=demande fichiers=m.fichiers ecriture=ecriture/>
            </div>
        </li>
    }
}

#[component]
fn ListeFichiers(demande: Uuid, fichiers: Vec<FichierDto>, ecriture: Ecriture) -> impl IntoView {
    (!fichiers.is_empty()).then(|| {
        view! {
            <div>
                {fichiers.into_iter().enumerate().map(|(i, f)| {
                    let fid = f.id;
                    let genre = if f.mime == "application/pdf" { "PDF" } else { "image" };
                    let libelle = format!("Pièce {} ({genre}, {} Ko)", i + 1, (f.taille + 1023) / 1024);
                    view! {
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                let l = session::client().demandes_lien_fichier(demande, fid).await?;
                                ouvrir_adresse(&session::client().adresse_signee(&l.url)).map_err(ent_web_api::ApiError::Conflit)?;
                                Ok("Téléchargement lancé.".to_string())
                            }))>{libelle}</Bouton>
                    }
                }).collect_view()}
            </div>
        }
    })
}

fn envoi(f: Option<FichierChoisi>) -> Vec<FichierEnvoiDto> {
    use base64::Engine;
    f.into_iter()
        .map(|f| FichierEnvoiDto {
            nom: f.nom,
            mime: f.mime,
            contenu_base64: base64::engine::general_purpose::STANDARD.encode(&f.octets),
        })
        .collect()
}

#[component]
fn Reponse(
    id: Uuid,
    version: i32,
    service: bool,
    cloture: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let interne = RwSignal::new(false);
    let issue = RwSignal::new("traitee".to_string());
    let fichier = RwSignal::new(None::<FichierChoisi>);
    let erreur = RwSignal::new(None::<String>);
    let champ: NodeRef<Input> = NodeRef::new();
    let choisir = move |_| {
        let Some(input) = champ.get() else { return };
        leptos::task::spawn_local(async move {
            match lire_fichier_choisi(&input).await {
                Lecture::Fichier(f) => {
                    erreur.set(None);
                    fichier.set(Some(f));
                }
                Lecture::Aucun => fichier.set(None),
                Lecture::Refuse(m) => {
                    fichier.set(None);
                    erreur.set(Some(m));
                }
            }
        });
    };
    let options: Vec<(String, String)> = ISSUES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <div class="classe-section">
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <ZoneTexte id="dos-reponse" libelle=if service { "Réponse au demandeur" } else { "Votre message" } valeur=texte/>
            <label class="ui-champ" for="dos-fichier">
                <span>"Joindre un fichier (PDF ou image)"</span>
                <input id="dos-fichier" class="ui-champ__controle" type="file" accept="application/pdf,image/png,image/jpeg,image/webp" node_ref=champ on:change=choisir/>
            </label>
            {service.then(|| view! {
                <label class="ui-case">
                    <input type="checkbox" prop:checked=move || interne.get() on:change=move |ev| interne.set(event_target_checked(&ev))/>
                    <span>"Note interne, invisible du demandeur"</span>
                </label>
            })}
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                if texte.get_untracked().trim().is_empty() && fichier.get_untracked().is_none() {
                    erreur.set(Some("Écrivez un message ou joignez un fichier.".into()));
                    return;
                }
                erreur.set(None);
                let m = NouveauMessageDto {
                    texte: texte.get_untracked(),
                    interne: interne.get_untracked(),
                    fichiers: envoi(fichier.get_untracked()),
                };
                ecriture.lancer(async move {
                    session::client().demandes_ecrire(id, &m).await.map(|_| "Message envoyé.".to_string())
                });
            })>"Envoyer"</Bouton>
            {cloture.then(|| view! {
                <Selection id="dos-issue" libelle="Issue de la demande" valeur=issue options=options.clone()/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let c = ClotureDto {
                        version,
                        issue: issue.get_untracked(),
                        message: Some(texte.get_untracked()).filter(|t| !t.trim().is_empty() && !interne.get_untracked()),
                        fichiers: if interne.get_untracked() { vec![] } else { envoi(fichier.get_untracked()) },
                    };
                    ecriture.lancer(async move {
                        session::client().demandes_cloturer(id, &c).await.map(|_| "Demande terminée.".to_string())
                    });
                })>"Terminer la demande (avec ce message)"</Bouton>
            })}
        </div>
    }
}

#[component]
pub fn PageRegistreSst() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().demandes_registre_sst().await });
    view! {
        <Title text="Santé et sécurité au travail"/>
        <EnTetePage
            titre="Registre de santé et de sécurité au travail".to_string()
            sous_titre="Les fiches signalées par le personnel et les mesures prises.".to_string()
        >
            <a class="ui-btn ui-btn--primaire" href="/web/demandes">"Signaler (Faire une demande)"</a>
        </EnTetePage>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du registre…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune fiche au registre"/> }.into_any(),
            Some(Ok(l)) => view! {
                <table class="ui-tableau">
                    <caption class="ui-sr">"Fiches du registre"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Fiche"</th>
                            <th scope="col">"Constaté le"</th>
                            <th scope="col">"Lieu"</th>
                            <th scope="col">"Signalé et signé par"</th>
                            <th scope="col">"Observations"</th>
                            <th scope="col">"Suggestions"</th>
                            <th scope="col">"Mesures"</th>
                            <th scope="col">"État"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {l.into_iter().map(|f| view! {
                            <tr>
                                <th scope="row">{f.numero}</th>
                                <td>{f.date_constat.map(|d| d.format("%d/%m/%Y").to_string())}</td>
                                <td>{f.lieu}</td>
                                <td>{f.agent}{f.depose_le.map(|d| format!(", le {}", date(d)))}</td>
                                <td>{f.observations}</td>
                                <td>{f.suggestions}</td>
                                <td>{f.mesures.unwrap_or_else(|| "Pas encore de réponse".to_string())}</td>
                                <td>{libelle_statut(&f.statut)}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}
