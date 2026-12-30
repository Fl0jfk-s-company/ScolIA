//! Fiche d'un dossier de stage (STG-163 à STG-187) : exigences et contrôles calculés par le serveur, fiche
//! (organisme, site, tuteur, référent, dates), horaires (semaine type et exceptions), activités, gestes
//! (préparer, soumettre, renvoyer, annuler) et journal. Le serveur juge de l'âge jour par jour, des durées, de la
//! nuit, des jours fériés, du verrou de version et des transitions ; l'écran affiche ses refus tels quels.

use ent_types::stages::{StageDto, MODES_SUIVI};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, LienBouton, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::convention::Convention;
use super::dossiers::ton;
use super::modele::options;
use super::modele_dossier::{
    corps_activites, corps_fiche, corps_horaires, corps_transition, est_bloquant, est_modifiable,
    exceptions_depuis, gestes_transition, libelle_etat_stage, libelle_exigence, libelle_jour,
    libelle_statut_exigence, motif_requis, phrase_controle, phrase_plages, saisie_depuis,
    semaine_depuis, ton_statut_exigence, SaisieException, SaisieFiche, SaisieJour,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

fn ton_exigence(statut: &str) -> TonEtat {
    match ton_statut_exigence(statut) {
        "ok" => TonEtat::Ok,
        "alerte" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn PageDossier() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let dossier = LocalResource::new(move || {
        let _ = version.get();
        let id = id();
        async move {
            match id {
                Some(id) => session::client().stages_dossier(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Dossier de stage"/>
        <RetourEcriture ecriture=ecriture/>
        <div class="stg-actions">
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </div>
        {move || match dossier.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement du dossier…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Dossier introuvable" message="Ce lien ne désigne aucun dossier de stage."/>
            }.into_any(),
            Some(Ok(Some(d))) => view! { <FicheDossier d=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn FicheDossier(d: StageDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let peut = move || moteur.get().a("stages.preparer");
    let modifiable = est_modifiable(&d.etat);
    let bloquants: Vec<_> = d
        .controles
        .iter()
        .filter(|c| est_bloquant(c))
        .cloned()
        .collect();
    let alertes: Vec<_> = d
        .controles
        .iter()
        .filter(|c| !est_bloquant(c))
        .cloned()
        .collect();
    view! {
        <h1>{format!("{} {}", d.eleve_prenom, d.eleve_nom)}</h1>
        <p>
            <Badge libelle=libelle_etat_stage(&d.etat) ton=ton(&d.etat)/>" "
            {d.classe.clone().map(|c| view! { <span>{c}" · "</span> })}
            {d.periode_libelle.clone().unwrap_or_else(|| "Sans période".to_string())}
            {d.organisme.clone().map(|o| format!(" · {o}"))}
        </p>
        {(!modifiable).then(|| view! {
            <Alerte niveau=Niveau::Info titre="Le dossier est soumis ou figé : pour le modifier, il faut d'abord le renvoyer pour correction."/>
        })}
        <Gestes id=d.id version=d.version etat=d.etat.clone() ecriture=ecriture/>
        {["signe", "en_cours", "interrompu", "rompu", "termine", "evalue"].contains(&d.etat.as_str()).then(|| view! {
            <div class="stg-actions">
                <LienBouton href=format!("/web/stages/suivis/{}", d.id) variante=Variante::Secondaire>
                    "Suivi pendant le stage"
                </LienBouton>
            </div>
        })}
        <Convention d=d.clone() peut=Signal::derive(peut) ecriture=ecriture/>
        {["a_signer", "signe", "en_cours"].contains(&d.etat.as_str()).then(|| view! {
            <p><a href=format!("/web/stages/avenants?stage={}", d.id)>"Avenant : changer les dates ou le tuteur"</a></p>
        })}
        <super::mobilite::SectionMobilite id=d.id ecriture=ecriture/>
        <section class="stg-groupe" aria-labelledby="stg-h-exigences">
            <h2 id="stg-h-exigences">"Avant de soumettre"</h2>
            <ul class="stg-liste">
                {d.exigences.iter().map(|e| view! {
                    <li class="stg-carte">
                        <Badge libelle=libelle_statut_exigence(&e.statut).to_string() ton=ton_exigence(&e.statut)/>" "
                        {libelle_exigence(&e.code)}
                        {(!e.legale).then(|| view! { <span class="texte-attenue">" (recommandé)"</span> })}
                    </li>
                }).collect_view()}
            </ul>
            {d.soumission_possible.then(|| view! { <p>"Toutes les exigences légales sont remplies : le dossier peut être soumis."</p> })}
            {(!bloquants.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Erreur titre="Non conforme à la réglementation">
                    <ul>{bloquants.iter().map(|c| view! { <li>{phrase_controle(c)}</li> }).collect_view()}</ul>
                </Alerte>
            })}
            {(!alertes.is_empty()).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="À vérifier">
                    <ul>{alertes.iter().map(|c| view! { <li>{phrase_controle(c)}</li> }).collect_view()}</ul>
                </Alerte>
            })}
        </section>
        {
            let pour_fiche = d.clone();
            move || peut().then(|| view! { <FormulaireFiche d=pour_fiche.clone() modifiable=modifiable ecriture=ecriture/> })
        }
        <super::reglementaire::SectionReglementaire id=d.id modifiable=modifiable ecriture=ecriture/>
        <Horaires d=d.clone() modifiable=modifiable peut=Signal::derive(peut) ecriture=ecriture/>
        <Activites d=d.clone() modifiable=modifiable peut=Signal::derive(peut) ecriture=ecriture/>
        <section class="stg-groupe" aria-labelledby="stg-h-journal">
            <h2 id="stg-h-journal">"Historique"</h2>
            <ul class="stg-liste">
                {d.journal.iter().rev().map(|f| {
                    let de = f.etat_avant.as_deref().map(libelle_etat_stage);
                    let vers = f.etat_apres.as_deref().map(libelle_etat_stage);
                    let transition = match (de, vers) {
                        (Some(a), Some(b)) if a != b => format!("{a} → {b}"),
                        (_, Some(b)) => b,
                        _ => String::new(),
                    };
                    let libelle = match f.type_fait.as_str() {
                        "cree" => "Dossier ouvert",
                        "convention_emise" => "Convention envoyée aux signatures",
                        "convention_signee" => "Convention signée",
                        "modifie" => "Fiche modifiée",
                        "horaires" => "Horaires modifiés",
                        "transition" => "Changement d'état",
                        "retablissement" => "Stage rétabli",
                        _ => "Mise à jour",
                    };
                    view! {
                        <li class="stg-carte">
                            <strong>{libelle}</strong>" "{transition}
                            <span class="texte-attenue">{format!(" · {}", f.a.format("%d/%m/%Y %H:%M"))}</span>
                            {f.motif.clone().map(|m| view! { <p class="texte-attenue">{format!("Motif : {m}")}</p> })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn Gestes(id: Uuid, version: i32, etat: String, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let vers = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let annule = etat == "annule";
    let retablir = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_retablir(id, version)
                .await
                .map(|d| {
                    format!(
                        "Stage rétabli : {}.",
                        libelle_etat_stage(&d.etat).to_lowercase()
                    )
                })
        });
    };
    let gestes = gestes_transition(&etat);
    let envoyer = move |v: String| match corps_transition(version, &v, &motif.get()) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .stages_transition(id, &corps)
                    .await
                    .map(|d| format!("Dossier : {}.", libelle_etat_stage(&d.etat).to_lowercase()))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let lancer = Callback::new(move |v: String| {
        if motif_requis(&v) {
            motif.set(String::new());
            vers.set(v);
            ouvert.set(true);
        } else {
            motif.set(String::new());
            envoyer(v);
        }
    });
    view! {
        {move || {
            let gestes = gestes.clone();
            moteur.get().a("stages.preparer").then(move || view! {
                <div class="stg-actions">
                    {gestes.into_iter().map(|(code, libelle)| {
                        let c = code.to_string();
                        let variante = if code == "annule" { Variante::Secondaire } else { Variante::Primaire };
                        view! { <Bouton variante=variante on_click=Callback::new(move |_| lancer.run(c.clone()))>{libelle}</Bouton> }
                    }).collect_view()}
                </div>
            })
        }}
        {move || (annule && moteur.get().a("stages.preparer")).then(|| view! {
            <div class="stg-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(retablir)>"Rétablir (direction, sous 7 jours)"</Bouton>
            </div>
        })}
        <Dialogue ouvert=ouvert titre="Motif de la décision".to_string() id="stg-motif".to_string()>
            <ZoneTexte id="stg-motif-texte" libelle="Motif (500 caractères au plus)".to_string() valeur=motif requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| envoyer(vers.get()))>"Confirmer"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn FormulaireFiche(d: StageDto, modifiable: bool, ecriture: Ecriture) -> impl IntoView {
    let s0 = saisie_depuis(&d);
    let (id, version) = (d.id, d.version);
    let organisme = RwSignal::new(s0.organisme.clone());
    let site = RwSignal::new(s0.site.clone());
    let tuteur = RwSignal::new(s0.tuteur.clone());
    let signataire = RwSignal::new(s0.signataire.clone());
    let referent = RwSignal::new(s0.referent.clone());
    let du = RwSignal::new(s0.du.clone());
    let au = RwSignal::new(s0.au.clone());
    let suivi = RwSignal::new(s0.suivi.clone());
    let travaux = RwSignal::new(s0.travaux_reglementes);
    let periode = s0.periode.clone();
    let carnet = LocalResource::new(|| async { session::client().stages_carnet().await });
    let referents = LocalResource::new(|| async { session::client().stages_referents().await });
    let sites = LocalResource::new(move || {
        let o = Uuid::parse_str(&organisme.get()).ok();
        async move {
            match o {
                Some(o) => session::client().stages_sites(o).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let contacts = LocalResource::new(move || {
        let o = Uuid::parse_str(&organisme.get()).ok();
        async move {
            match o {
                Some(o) => session::client().stages_contacts(o).await,
                None => Ok(Vec::new()),
            }
        }
    });
    // Changer d'organisme efface le site et les contacts : ils appartiennent à l'ancien.
    let precedent = StoredValue::new(s0.organisme.clone());
    Effect::new(move |_| {
        let o = organisme.get();
        if precedent.get_value() != o {
            precedent.set_value(o);
            site.set(String::new());
            tuteur.set(String::new());
            signataire.set(String::new());
        }
    });
    let enregistrer = move |_| {
        let s = SaisieFiche {
            periode: periode.clone(),
            organisme: organisme.get(),
            site: site.get(),
            tuteur: tuteur.get(),
            signataire: signataire.get(),
            referent: referent.get(),
            du: du.get(),
            au: au.get(),
            suivi: suivi.get(),
            travaux_reglementes: travaux.get(),
        };
        match corps_fiche(version, &s) {
            Ok(corps) => {
                ecriture.lancer(async move {
                    session::client()
                        .stages_modifier_dossier(id, &corps)
                        .await
                        .map(|_| "Fiche du stage enregistrée.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    let mut modes = vec![(String::new(), "Non précisé".to_string())];
    modes.extend(options(&MODES_SUIVI));
    let desactive = Signal::derive(move || !modifiable);
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-fiche">
            <h2 id="stg-h-fiche">"Fiche du stage"</h2>
            {move || match carnet.get() {
                Some(Ok(l)) => {
                    let mut opts = vec![(String::new(), "Lieu non encore trouvé".to_string())];
                    opts.extend(l.iter().map(|o| (o.id.to_string(), o.raison_sociale.clone())));
                    view! { <Selection id="stg-f-organisme" libelle="Organisme d'accueil".to_string() valeur=organisme options=opts desactive=desactive/> }.into_any()
                }
                _ => view! { <Squelette lignes=1 libelle="Chargement du carnet…"/> }.into_any(),
            }}
            {move || {
                let opts_sites = {
                    let mut o = vec![(String::new(), "Choisir le site…".to_string())];
                    if let Some(Ok(l)) = sites.get() {
                        o.extend(l.iter().filter(|s| s.actif).map(|s| (s.id.to_string(), format!("{} — {}", s.libelle, s.commune))));
                    }
                    o
                };
                let (opts_tuteur, opts_signataire) = {
                    let mut t = vec![(String::new(), "Choisir le tuteur…".to_string())];
                    let mut g = vec![(String::new(), "Aucun signataire désigné".to_string())];
                    match contacts.get() {
                        Some(Ok(l)) => {
                            for c in l.iter().filter(|c| c.actif) {
                                let nom = format!("{} {}", c.prenom, c.nom);
                                if c.est_tuteur { t.push((c.id.to_string(), nom.clone())); }
                                if c.est_signataire { g.push((c.id.to_string(), nom)); }
                            }
                        }
                        Some(Err(_)) => t.push((String::new(), "Contacts non lisibles avec vos droits".to_string())),
                        None => {}
                    }
                    (t, g)
                };
                view! {
                    <Selection id="stg-f-site" libelle="Site d'accueil".to_string() valeur=site options=opts_sites desactive=desactive/>
                    <Selection id="stg-f-tuteur" libelle="Tuteur dans l'organisme".to_string() valeur=tuteur options=opts_tuteur desactive=desactive/>
                    <Selection id="stg-f-signataire" libelle="Signataire de l'organisme".to_string() valeur=signataire options=opts_signataire desactive=desactive/>
                }
            }}
            {move || {
                let mut opts = vec![(String::new(), "Pas encore de référent".to_string())];
                if let Some(Ok(l)) = referents.get() {
                    opts.extend(l.iter().map(|r| {
                        (r.id.to_string(), format!("{}{}", r.prenom.clone().map(|p| format!("{p} ")).unwrap_or_default(), r.nom))
                    }));
                }
                view! { <Selection id="stg-f-referent" libelle="Enseignant référent".to_string() valeur=referent options=opts desactive=desactive/> }
            }}
            <div class="stg-ligne">
                <ChampTexte id="stg-f-du" libelle="Du".to_string() valeur=du genre="date" desactive=desactive/>
                <ChampTexte id="stg-f-au" libelle="Au".to_string() valeur=au genre="date" desactive=desactive/>
            </div>
            <Selection id="stg-f-suivi" libelle="Suivi par le référent".to_string() valeur=suivi options=modes desactive=desactive/>
            <Case id="stg-f-travaux" libelle="Travaux réglementés prévus (réservé aux élèves d'au moins 15 ans, avec avis médical)" coche=travaux desactive=desactive/>
            {modifiable.then(|| view! {
                <div class="stg-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer la fiche"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn Horaires(
    d: StageDto,
    modifiable: bool,
    peut: Signal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (id, version, a_des_dates) = (d.id, d.version, d.du.is_some());
    let ouvert = RwSignal::new(false);
    let jours: Vec<(u8, [RwSignal<String>; 4])> = semaine_depuis(&d)
        .into_iter()
        .map(|j| {
            let [(a, b), (c, e)] = j.plages;
            (
                j.jour,
                [
                    RwSignal::new(a),
                    RwSignal::new(b),
                    RwSignal::new(c),
                    RwSignal::new(e),
                ],
            )
        })
        .collect();
    let exceptions = RwSignal::new(exceptions_depuis(&d));
    let nouvelle = RwSignal::new(String::new());
    let jours_pour_envoi = jours.clone();
    let enregistrer = move |_| {
        let semaine: Vec<SaisieJour> = jours_pour_envoi
            .iter()
            .map(|(j, c)| SaisieJour {
                jour: *j,
                plages: [(c[0].get(), c[1].get()), (c[2].get(), c[3].get())],
            })
            .collect();
        match corps_horaires(version, &semaine, &exceptions.get()) {
            Ok(corps) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .stages_definir_horaires(id, &corps)
                        .await
                        .map(|_| "Horaires enregistrés.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    let jours_ui = jours.clone();
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-horaires">
            <h2 id="stg-h-horaires">"Horaires"</h2>
            <ul class="stg-liste">
                {d.horaires.semaine_type.iter().map(|j| view! {
                    <li class="stg-carte">{format!("{} : {}", libelle_jour(j.jour_semaine), phrase_plages(&j.plages))}</li>
                }).collect_view()}
                {d.horaires.exceptions.iter().map(|e| view! {
                    <li class="stg-carte">{format!("Le {} : {}", date_longue(e.jour), phrase_plages(&e.plages))}</li>
                }).collect_view()}
            </ul>
            {d.horaires.semaine_type.is_empty().then(|| view! { <p class="texte-attenue">"Aucun horaire saisi."</p> })}
            {move || (peut.get() && modifiable).then(|| view! {
                <div class="stg-actions">
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || !a_des_dates)
                        on_click=Callback::new(move |_| ouvert.set(true))>"Saisir les horaires"</Bouton>
                    {(!a_des_dates).then(|| view! { <span class="texte-attenue">"Fixez d'abord les dates du stage."</span> })}
                </div>
            })}
            <Dialogue ouvert=ouvert titre="Horaires du stage".to_string() id="stg-horaires".to_string()>
                <p>"Semaine type : une ou deux plages par jour (matin, après-midi). Laissez vide un jour sans stage. Le serveur contrôle l'âge de l'élève jour par jour."</p>
                {jours_ui.into_iter().map(|(j, c)| view! {
                    <fieldset class="stg-classes">
                        <legend>{libelle_jour(j)}</legend>
                        <div class="stg-ligne">
                            <ChampTexte id=format!("stg-h-{j}-a") libelle="Matin, de".to_string() valeur=c[0] genre="time"/>
                            <ChampTexte id=format!("stg-h-{j}-b") libelle="à".to_string() valeur=c[1] genre="time"/>
                            <ChampTexte id=format!("stg-h-{j}-c") libelle="Après-midi, de".to_string() valeur=c[2] genre="time"/>
                            <ChampTexte id=format!("stg-h-{j}-d") libelle="à".to_string() valeur=c[3] genre="time"/>
                        </div>
                    </fieldset>
                }).collect_view()}
                <h3>"Exceptions"</h3>
                <ul>
                    {move || exceptions.get().into_iter().enumerate().map(|(i, e)| view! {
                        <li>
                            {format!("{} : {}", e.jour, if e.non_travaille { "jour non travaillé".to_string() } else {
                                format!("{}–{} {}–{}", e.plages[0].0, e.plages[0].1, e.plages[1].0, e.plages[1].1)
                            })}" "
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exceptions.update(|l| { l.remove(i); }))>"Retirer"</Bouton>
                        </li>
                    }).collect_view()}
                </ul>
                <ChampTexte id="stg-h-exc-jour" libelle="Date de l'exception".to_string() valeur=nouvelle genre="date"/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                    let j = nouvelle.get();
                    if !j.trim().is_empty() {
                        exceptions.update(|l| l.push(SaisieException { jour: j, non_travaille: true, ..Default::default() }));
                        nouvelle.set(String::new());
                    }
                })>"Ajouter un jour non travaillé"</Bouton>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                </div>
            </Dialogue>
        </section>
    }
}

#[component]
fn Activites(
    d: StageDto,
    modifiable: bool,
    peut: Signal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (id, version) = (d.id, d.version);
    let texte = RwSignal::new(d.activites.join("\n"));
    let enregistrer = move |_| match corps_activites(version, &texte.get()) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .stages_definir_activites(id, &corps)
                .await
                .map(|_| "Activités enregistrées.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-activites">
            <h2 id="stg-h-activites">"Activités confiées"</h2>
            {move || if peut.get() && modifiable {
                view! {
                    <ZoneTexte id="stg-activites" libelle="Une activité par ligne (300 caractères au plus chacune)".to_string() valeur=texte/>
                    <div class="stg-actions">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les activités"</Bouton>
                    </div>
                }.into_any()
            } else {
                view! {
                    <ul>{d.activites.iter().map(|a| view! { <li>{a.clone()}</li> }).collect_view()}</ul>
                }.into_any()
            }}
        </section>
    }
}
