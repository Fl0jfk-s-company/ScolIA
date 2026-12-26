//! Ouverture du module santé (socle 34, lot S1) : `/web/sante/module`. Demande et activation du niveau N-1 par la
//! direction, avis du DPO attesté par son seul rôle, cercle de soins. Aucune donnée de santé ici. Les verrous
//! (avis favorable, cercle non vide, droits) sont ceux du serveur : l'écran ne les contourne ni ne les devine.

use chrono::NaiveDate;
use ent_web_api::{EtatModuleSante, PersonnelApi};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

fn libelle_fonction(f: &str) -> &'static str {
    match f {
        "infirmier" => "Infirmier ou infirmière",
        "medecin" => "Médecin",
        "remplacant" => "Remplaçant ou remplaçante",
        "referent_pai" => "Référent PAI (sans infirmière)",
        _ => "Membre",
    }
}

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

#[component]
pub fn PageModuleSante() -> impl IntoView {
    let ctx = session::use_session();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Ouverture du module santé"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Ouverture du module santé".to_string()
            sous_titre="Avis du délégué à la protection des données, activation et cercle de soins. Aucune donnée de santé n'apparaît ici.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().a("sante.module.lire") => view! {
                <AccesRefuse message="Cette page est réservée à la direction, à l'infirmerie et au délégué à la protection des données."/>
            }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let etat = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().sante_module_etat().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match etat.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du module…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            Some(Ok(e)) => view! { <Etat etat=e ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Etat(etat: EtatModuleSante, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = moteur.get_untracked().a("sante.module.gerer");
    let attester = moteur.get_untracked().a("sante.module.attester");
    let cercle = moteur.get_untracked().a("sante.cercle.gerer");
    let actif = etat.niveau != "n0";
    let demande = etat.demande.is_some();
    let avis_favorable = etat
        .attestations
        .iter()
        .any(|a| a.niveau == "n1" && a.avis == "favorable" && a.revoquee_le.is_none());
    let cercle_vide = etat.cercle_vide && !etat.mode_sans_infirmiere;
    let motif = RwSignal::new(String::new());
    let motif_revocation = RwSignal::new(String::new());
    let attestations = etat.attestations.clone();
    let journal = etat.journal.clone();
    let membres = etat.cercle.clone();
    view! {
        <section class="classe-section" aria-labelledby="msa-etat">
            <h2 id="msa-etat">"Où en est le module"</h2>
            <Badge libelle=if actif { "Module activé (N-1)" } else { "Module fermé" } ton=if actif { TonEtat::Ok } else { TonEtat::Neutre }/>
            {(!actif).then(|| view! {
                <ul class="ui-liste">
                    <li class="ui-liste__element">{if demande { "1. Demande : faite." } else { "1. Demande : à faire par la direction." }}</li>
                    <li class="ui-liste__element">{if avis_favorable { "2. Avis favorable du DPO : attesté." } else { "2. Avis favorable du DPO : attendu." }}</li>
                    <li class="ui-liste__element">{if cercle_vide { "3. Cercle de soins : à désigner." } else { "3. Cercle de soins : désigné." }}</li>
                </ul>
            })}
            {(gerer && !actif && !demande).then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().sante_module_demander("n1").await.map(|_| "Demande enregistrée.".to_string())
                }))>"Demander l'ouverture"</Bouton>
            })}
            {(gerer && !actif).then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().sante_module_activer("n1").await.map(|_| "Module activé.".to_string())
                }))>"Activer le module"</Bouton>
            })}
            {(gerer && (actif || demande)).then(|| view! {
                <ChampTexte id="msa-motif" libelle="Motif de la fermeture ou du retrait de la demande" valeur=motif/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let m = motif.get_untracked();
                    ecriture.lancer(async move {
                        session::client().sante_module_desactiver(&m).await.map(|_| "Enregistré : le module est fermé.".to_string())
                    })
                })>{if actif { "Fermer le module" } else { "Retirer la demande" }}</Bouton>
            })}
        </section>

        <section class="classe-section" aria-labelledby="msa-avis">
            <h2 id="msa-avis">"Avis du délégué à la protection des données"</h2>
            {(!attester).then(|| view! {
                <p class="texte-attenue">"Seul le rôle « Délégué à la protection des données (santé) » atteste l'avis. L'administrateur crée ce rôle dans « Rôles et droits » et l'attribue à la personne : on ne se l'attribue pas à soi-même."</p>
            })}
            {if attestations.is_empty() {
                view! { <EtatVide titre="Aucun avis attesté"/> }.into_any()
            } else {
                view! {
                    <ul class="ui-liste">
                        {attestations.into_iter().map(|a| {
                            let id = a.id;
                            let en_cours = a.revoquee_le.is_none();
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("Avis {} : {}", if a.avis == "favorable" { "favorable" } else { "défavorable" }, a.reference)}</span>
                                        <span class="ui-liste__detail">{format!("Rendu le {}{}", date_longue(a.avis_le), if en_cours { "" } else { " · révoqué" })}</span>
                                    </div>
                                    {(attester && en_cours).then(|| view! {
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                            let m = motif_revocation.get_untracked();
                                            ecriture.lancer(async move {
                                                session::client().sante_module_revoquer(id, &m).await.map(|_| "Avis révoqué.".to_string())
                                            })
                                        })>"Révoquer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {attester.then(|| view! {
                <ChampTexte id="msa-revocation" libelle="Motif d'une révocation (ferme le module si l'avis est en vigueur)" valeur=motif_revocation/>
                <Attestation ecriture=ecriture/>
                <Dossier/>
            })}
        </section>

        <section class="classe-section" aria-labelledby="msa-cercle">
            <h2 id="msa-cercle">"Cercle de soins"</h2>
            {if membres.is_empty() {
                view! { <EtatVide titre="Aucun membre désigné"/> }.into_any()
            } else {
                view! { <Membres membres=membres cercle=cercle ecriture=ecriture/> }.into_any()
            }}
            {cercle.then(|| view! { <Designation ecriture=ecriture/> })}
        </section>

        {(!journal.is_empty()).then(|| view! {
            <section class="classe-section" aria-labelledby="msa-journal">
                <h2 id="msa-journal">"Historique"</h2>
                <ul class="ui-liste">
                    {journal.into_iter().map(|l| view! {
                        <li class="ui-liste__element">
                            {format!("{} : {}{}", date_heure_paris(l.le), l.action.replace('_', " "),
                                     l.motif.map(|m| format!(" ({m})")).unwrap_or_default())}
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn Attestation(ecriture: Ecriture) -> impl IntoView {
    let avis = RwSignal::new("favorable".to_string());
    let reference = RwSignal::new(String::new());
    let le = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (a, r, d) = (
            avis.get_untracked(),
            reference.get_untracked(),
            le.get_untracked(),
        );
        match d.parse::<NaiveDate>() {
            Err(_) => ecriture
                .erreur
                .set(Some("Indiquez la date de l'avis.".to_string())),
            Ok(d) => ecriture.lancer(async move {
                session::client()
                    .sante_module_attester("n1", &a, &r, d)
                    .await
                    .map(|_| "Avis attesté.".to_string())
            }),
        }
    };
    view! {
        <form on:submit=envoyer novalidate=true>
            <Selection id="msa-avis-sens" libelle="Sens de l'avis" valeur=avis options=options(&[("favorable", "Favorable"), ("defavorable", "Défavorable")])/>
            <ChampTexte id="msa-reference" libelle="Référence de l'avis écrit" valeur=reference requis=true/>
            <ChampTexte id="msa-le" libelle="Rendu le" valeur=le genre="date" requis=true/>
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Attester cet avis"</Bouton>
        </form>
    }
}

/// Ce que le DPO lit avant de rendre son avis.
#[component]
fn Dossier() -> impl IntoView {
    let dossier =
        LocalResource::new(|| async { session::client().sante_module_dossier_dpo().await });
    fn liste(titre: &'static str, l: Vec<String>) -> impl IntoView {
        view! {
            <h4>{titre}</h4>
            <ul>{l.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ul>
        }
    }
    view! {
        {move || dossier.get().and_then(Result::ok).map(|d| view! {
            <details>
                <summary>"Dossier à examiner avant de rendre l'avis"</summary>
                {liste("Données du niveau N-1", d.donnees_n1)}
                {liste("Jamais en N-1", d.jamais_en_n1)}
                {liste("Droits par profil", d.matrice.into_iter().map(|m| format!("{} : {}", m.role, m.droits.join(", "))).collect())}
                {liste("Données de santé indirectes", d.donnees_indirectes)}
                {liste("Garanties", d.garanties)}
                <p>{d.hebergement}</p>
            </details>
        })}
    }
}

#[component]
fn Membres(
    membres: Vec<ent_web_api::MembreCercleSante>,
    cercle: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    view! {
        <ul class="ui-liste">
            {membres.into_iter().map(|m| {
                let id = m.id;
                let en_cours = m.retire_le.is_none();
                let nom = m.nom.unwrap_or_else(|| "Compte sans nom".to_string());
                let detail = format!(
                    "{} · depuis le {}{}{}",
                    libelle_fonction(&m.fonction),
                    date_longue(m.du),
                    m.au.map(|a| format!(" jusqu'au {}", date_longue(a))).unwrap_or_default(),
                    if !en_cours { " · retiré" } else if !m.actif { " · pas en fonction" } else { "" },
                );
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{nom}</span>
                            <span class="ui-liste__detail">{detail}</span>
                        </div>
                        {(cercle && en_cours).then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                let mo = motif.get_untracked();
                                ecriture.lancer(async move {
                                    session::client().sante_cercle_retirer(id, &mo).await.map(|_| "Membre retiré.".to_string())
                                })
                            })>"Retirer"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {cercle.then(|| view! { <ChampTexte id="msa-retrait" libelle="Motif d'un retrait (5 caractères au moins)" valeur=motif/> })}
    }
}

#[component]
fn Designation(ecriture: Ecriture) -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let trouves = RwSignal::new(Vec::<PersonnelApi>::new());
    let choisi = RwSignal::new(String::new());
    let fonction = RwSignal::new("infirmier".to_string());
    let au = RwSignal::new(String::new());
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = recherche.get_untracked();
        leptos::task::spawn_local(async move {
            match session::client().personnel(&q).await {
                Ok(l) => {
                    let _ = choisi
                        .try_set(l.first().map(|p| p.user_id.to_string()).unwrap_or_default());
                    let _ = trouves.try_set(l);
                }
                Err(e) => {
                    let _ = ecriture.erreur.try_set(Some(e.message_utilisateur()));
                }
            }
        });
    };
    let designer = move |_: ()| {
        let Ok(user) = choisi.get_untracked().parse::<uuid::Uuid>() else {
            ecriture
                .erreur
                .set(Some("Cherchez puis choisissez une personne.".to_string()));
            return;
        };
        let f = fonction.get_untracked();
        let fin = au.get_untracked().parse::<NaiveDate>().ok();
        ecriture.lancer(async move {
            session::client()
                .sante_cercle_ajouter(user, &f, aujourdhui(), fin)
                .await
                .map(|_| "Membre désigné.".to_string())
        });
    };
    view! {
        <h3>"Désigner un membre"</h3>
        <form on:submit=chercher novalidate=true>
            <ChampTexte id="msa-recherche" libelle="Nom de la personne" valeur=recherche/>
            <Bouton variante=Variante::Secondaire soumettre=true>"Chercher"</Bouton>
        </form>
        {move || {
            let l = trouves.get();
            (!l.is_empty()).then(|| {
                let o: Vec<(String, String)> = l.iter().map(|p| (p.user_id.to_string(), p.label.clone())).collect();
                view! { <Selection id="msa-personne" libelle="Personne" valeur=choisi options=o/> }
            })
        }}
        <Selection id="msa-fonction" libelle="Fonction" valeur=fonction options=options(&[
            ("infirmier", "Infirmier ou infirmière"),
            ("remplacant", "Remplaçant ou remplaçante"),
            ("medecin", "Médecin"),
            ("referent_pai", "Référent PAI (sans infirmière)"),
        ])/>
        <ChampTexte id="msa-au" libelle="Jusqu'au (obligatoire pour un remplacement)" valeur=au genre="date"/>
        <Bouton variante=Variante::Primaire on_click=Callback::new(designer)>"Désigner à partir d'aujourd'hui"</Bouton>
    }
}
