//! Côté établissement : orientations proposées, campagnes, réglages, génération et envoi des fiches,
//! tableau de suivi et actions groupées.

use std::collections::HashMap;

use ent_types::orientation::{
    CampagneCopieDto, CampagneDestinationDto, CampagneDto, CampagneSaisieDto, DestinationDto,
    DestinationMajDto, DestinationSaisieDto, EtapeSaisieDto, ModeleSaisieDto, QuestionSaisieDto,
    ReglagesCampagneDto,
};
use ent_types::referentiel_admin::{AnneeStatutDto, NiveauDto};
use ent_web_ui::{
    Badge, Bouton, Case, ChampTexte, EtatVide, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::fiche::Fiche;
use super::modele::{
    bornes_etape, code_de, facultatif, libelle_etape, libelle_etat_campagne, libelle_statut,
    lignes, NATURES_ETAPE,
};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[derive(Clone)]
struct Referentiels {
    destinations: Vec<DestinationDto>,
    campagnes: Vec<CampagneDto>,
    annees: Vec<AnneeStatutDto>,
    niveaux: Vec<NiveauDto>,
}

#[derive(Clone, Copy)]
struct CalendrierOuvert(RwSignal<bool>);

#[component]
pub fn Campagnes() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ent_web_api::ApiError>(Referentiels {
            destinations: c.fdo_destinations().await?,
            campagnes: c.fdo_campagnes().await?,
            annees: c.annees_statut().await?,
            niveaux: c.niveaux().await?,
        })
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let ouverte = RwSignal::new(None::<Uuid>);
    // Le calendrier reste ouvert d'un enregistrement à l'autre.
    provide_context(CalendrierOuvert(RwSignal::new(false)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(r)) => match ouverte.get().and_then(|id| r.campagnes.iter().find(|c| c.id == id).cloned()) {
                Some(c) => view! {
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouverte.set(None))>"← Toutes les campagnes"</Bouton>
                    <Campagne c=c r=r ecriture=ecriture/>
                }.into_any(),
                None => view! { <Liste r=r ecriture=ecriture ouverte=ouverte/> }.into_any(),
            },
        }}
    }
}

#[component]
fn Liste(r: Referentiels, ecriture: Ecriture, ouverte: RwSignal<Option<Uuid>>) -> impl IntoView {
    let annees: HashMap<Uuid, String> =
        r.annees.iter().map(|a| (a.id, a.libelle.clone())).collect();
    let niveaux: HashMap<Uuid, String> = r
        .niveaux
        .iter()
        .map(|n| (n.id, n.libelle.clone()))
        .collect();
    let vide = r.campagnes.is_empty();
    let campagnes = r.campagnes.clone();
    view! {
        <section class="fgc-section" aria-labelledby="fdo-camp">
            <h2 id="fdo-camp" class="vs-section-titre">"Campagnes"</h2>
            {vide.then(|| view! { <EtatVide titre="Aucune campagne" message="Créez les orientations proposées puis une campagne par niveau (3e, 2de, 1re…)."/> })}
            <ul class="fgc-liste">
                {campagnes.into_iter().map(|c| {
                    let id = c.id;
                    view! {
                        <li>
                            <strong>{c.libelle}</strong> " · " {niveaux.get(&c.niveau_id).cloned()} " · " {annees.get(&c.annee_id).cloned()} " "
                            <Badge libelle=libelle_etat_campagne(&c.etat) ton=TonEtat::Neutre/> " "
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.set(Some(id)))>"Ouvrir"</Bouton>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <details open=vide>
                <summary>"Partir d'un modèle"</summary>
                <DepuisModele r=r.clone() ecriture=ecriture/>
            </details>
            <details>
                <summary>"Nouvelle campagne sur mesure"</summary>
                <Nouvelle r=r.clone() ecriture=ecriture/>
            </details>
            <details>
                <summary>"Orientations proposées (destinations)"</summary>
                <Destinations r=r ecriture=ecriture/>
            </details>
        </section>
    }
}

/// Une campagne préremplie (orientations, questions, calendrier) : tout se modifie avant l'activation.
#[component]
fn DepuisModele(r: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let modeles = LocalResource::new(|| async { session::client().fdo_modeles().await });
    let modele = RwSignal::new(String::new());
    let niveau = RwSignal::new(String::new());
    let annee = RwSignal::new(
        r.annees
            .iter()
            .find(|a| a.courante)
            .map(|a| a.id.to_string())
            .unwrap_or_default(),
    );
    let libelle = RwSignal::new(String::new());
    let mut opt_annees = vec![(String::new(), "— choisir —".to_string())];
    opt_annees.extend(
        r.annees
            .iter()
            .map(|a| (a.id.to_string(), a.libelle.clone())),
    );
    let mut opt_niveaux = vec![(String::new(), "— choisir —".to_string())];
    opt_niveaux.extend(
        r.niveaux
            .iter()
            .map(|n| (n.id.to_string(), n.libelle.clone())),
    );
    view! {
        {move || modeles.get().map(|m| match m {
            Err(e) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| modeles.refetch())/> }.into_any(),
            Ok(m) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "— choisir —".to_string()))
                    .chain(m.into_iter().map(|m| (m.code, m.libelle)))
                    .collect();
                view! { <Selection id="fdo-m" libelle="Modèle" valeur=modele options=options requis=true/> }.into_any()
            }
        })}
        <Selection id="fdo-m-an" libelle="Année scolaire" valeur=annee options=opt_annees requis=true/>
        <Selection id="fdo-m-niv" libelle="Niveau concerné" valeur=niveau options=opt_niveaux requis=true/>
        <ChampTexte id="fdo-m-lib" libelle="Nom (facultatif)" valeur=libelle/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let (Ok(annee_id), Ok(niveau_id)) = (Uuid::parse_str(&annee.get_untracked()), Uuid::parse_str(&niveau.get_untracked())) else { return };
                let m = modele.get_untracked();
                if m.is_empty() { return }
                let s = ModeleSaisieDto { modele: m, annee_id, niveau_id, libelle: facultatif(&libelle.get_untracked()) };
                ecriture.lancer(async move {
                    session::client().fdo_depuis_modele(&s).await?;
                    Ok("Campagne créée en brouillon : relisez le calendrier avant de l'activer.".to_string())
                });
            })>"Créer d'après le modèle"</Bouton>
        </div>
    }
}

#[component]
fn Nouvelle(r: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let annee = RwSignal::new(
        r.annees
            .iter()
            .find(|a| a.courante)
            .map(|a| a.id.to_string())
            .unwrap_or_default(),
    );
    let niveau = RwSignal::new(String::new());
    let mode = RwSignal::new("famille_dabord".to_string());
    let mut opt_annees = vec![(String::new(), "— choisir —".to_string())];
    opt_annees.extend(
        r.annees
            .iter()
            .map(|a| (a.id.to_string(), a.libelle.clone())),
    );
    let mut opt_niveaux = vec![(String::new(), "— choisir —".to_string())];
    opt_niveaux.extend(
        r.niveaux
            .iter()
            .map(|n| (n.id.to_string(), n.libelle.clone())),
    );
    let choix: Vec<(DestinationDto, RwSignal<bool>)> = r
        .destinations
        .iter()
        .filter(|d| !d.archivee)
        .map(|d| (d.clone(), RwSignal::new(false)))
        .collect();
    let etapes: Vec<(&'static str, RwSignal<String>, RwSignal<String>)> = NATURES_ETAPE
        .iter()
        .map(|n| {
            (
                *n,
                RwSignal::new(String::new()),
                RwSignal::new(String::new()),
            )
        })
        .collect();
    let choix_s = StoredValue::new(choix.clone());
    let etapes_s = StoredValue::new(etapes.clone());
    view! {
        <ChampTexte id="fdo-n-lib" libelle="Nom de la campagne" valeur=libelle requis=true/>
        <Selection id="fdo-n-an" libelle="Année scolaire" valeur=annee options=opt_annees requis=true/>
        <Selection id="fdo-n-niv" libelle="Niveau concerné" valeur=niveau options=opt_niveaux requis=true/>
        <Selection id="fdo-n-mode" libelle="Ordre des avis" valeur=mode options=vec![("famille_dabord".into(), "La famille demande, le conseil répond".into()), ("conseil_dabord".into(), "Le conseil propose, la famille répond".into())]/>
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">"Orientations ouvertes"</legend>
            {choix.into_iter().map(|(d, s)| view! { <Case id=format!("fdo-n-d{}", d.id) libelle=d.libelle coche=s/> }).collect_view()}
        </fieldset>
        <fieldset class="ui-champ">
            <legend class="ui-champ__libelle">"Calendrier (laissez vides les étapes non utilisées)"</legend>
            {etapes.into_iter().map(|(n, d, f)| view! {
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{libelle_etape(n)}</legend>
                    <ChampTexte id=format!("fdo-n-{n}-d") libelle="Ouvre le" valeur=d genre="date"/>
                    <ChampTexte id=format!("fdo-n-{n}-f") libelle="Ferme le" valeur=f genre="date"/>
                </fieldset>
            }).collect_view()}
        </fieldset>
        <div class="fgc-actions">
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let (Ok(annee_id), Ok(niveau_id)) = (Uuid::parse_str(&annee.get_untracked()), Uuid::parse_str(&niveau.get_untracked())) else { return };
                let l = libelle.get_untracked().trim().to_string();
                if l.is_empty() { return }
                let destinations: Vec<CampagneDestinationDto> = choix_s.get_value().into_iter()
                    .filter(|c| c.1.get_untracked())
                    .map(|c| CampagneDestinationDto { destination_id: c.0.id, par_defaut: false })
                    .collect();
                let saisies: Vec<EtapeSaisieDto> = etapes_s.get_value().into_iter()
                    .filter_map(|(n, d, f)| bornes_etape(&d.get_untracked(), &f.get_untracked()).map(|(o, fin)| EtapeSaisieDto { nature: n.to_string(), ouvre_le: o, ferme_le: fin }))
                    .collect();
                let s = CampagneSaisieDto { annee_id, niveau_id, libelle: l, gabarit_code: "standard".into(), mode: mode.get_untracked(), destinations, etapes: saisies };
                ecriture.lancer(async move {
                    session::client().fdo_campagne_creer(&s).await?;
                    Ok("Campagne créée.".to_string())
                });
            })>"Créer la campagne"</Bouton>
        </div>
    }
}

#[component]
fn Destinations(r: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let libelle = RwSignal::new(String::new());
    let nature = RwSignal::new("voie".to_string());
    let interne = RwSignal::new(true);
    let natures = [
        ("niveau", "Niveau supérieur"),
        ("voie", "Voie"),
        ("serie", "Série ou spécialité"),
        ("formation", "Formation"),
        ("maintien", "Maintien"),
        ("autre", "Autre"),
    ];
    view! {
        <ul class="fgc-liste">
            {r.destinations.into_iter().map(|d| {
                let id = d.id;
                let archivee = d.archivee;
                let lib = d.libelle.clone();
                view! {
                    <li>
                        {d.libelle} {(!d.interne).then_some(" (hors établissement)")} {archivee.then_some(" (archivée)")} " "
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let s = DestinationMajDto { libelle: lib.clone(), ordre: None, archivee: Some(!archivee) };
                            ecriture.lancer(async move {
                                session::client().fdo_destination_modifier(id, &s).await?;
                                Ok(if archivee { "Destination rétablie." } else { "Destination archivée." }.to_string())
                            });
                        })>{if archivee { "Rétablir" } else { "Archiver" }}</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
        <ChampTexte id="fdo-d-lib" libelle="Nouvelle orientation (ex. 2de générale et technologique)" valeur=libelle/>
        <Selection id="fdo-d-nat" libelle="Nature" valeur=nature options=natures.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()/>
        <Case id="fdo-d-int" libelle="Proposée dans l'établissement" coche=interne/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let l = libelle.get_untracked().trim().to_string();
                if l.is_empty() { return }
                let s = DestinationSaisieDto { code: code_de(&l), libelle: l, nature: nature.get_untracked(), interne: interne.get_untracked(), niveau_cible_id: None, ordre: 0 };
                ecriture.lancer(async move {
                    session::client().fdo_destination_creer(&s).await?;
                    Ok("Destination ajoutée.".to_string())
                });
            })>"Ajouter"</Bouton>
        </div>
    }
}

#[component]
fn Campagne(c: CampagneDto, r: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let etat = c.etat.clone();
    let brouillon = etat == "brouillon";
    let active = etat == "active";
    let gelee = etat == "gelee";
    let geste = move |g: &'static str, message: &'static str| {
        ecriture.lancer(async move {
            session::client().fdo_passer(id, g).await?;
            Ok(message.to_string())
        });
    };
    view! {
        <section class="fgc-section">
            <h2 class="vs-section-titre">{c.libelle.clone()} " " <Badge libelle=libelle_etat_campagne(&etat) ton=TonEtat::Info/></h2>
            <div class="fgc-actions">
                {brouillon.then(|| view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move { session::client().fdo_activer(id).await?; Ok("Campagne ouverte.".to_string()) });
                    })>"Ouvrir la campagne"</Bouton>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move { session::client().fdo_abandonner(id).await?; Ok("Campagne abandonnée.".to_string()) });
                    })>"Abandonner"</Bouton>
                })}
                {active.then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| geste("geler", "Saisie des familles gelée."))>"Geler la saisie"</Bouton> })}
                {gelee.then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| geste("degeler", "Saisie rouverte."))>"Rouvrir la saisie"</Bouton> })}
                {gelee.then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| geste("clore", "Campagne close."))>"Clore la campagne"</Bouton> })}
                {active.then(|| view! { <p>"Gelez la saisie avant de clore la campagne."</p> })}
            </div>
            <Etapes c=c.clone() ecriture=ecriture/>
            <Reglages id=id ecriture=ecriture/>
            <Questions c=c.clone() r=r.clone() ecriture=ecriture brouillon=brouillon/>
            <Copie id=id r=r ecriture=ecriture/>
            <Suivi id=id actif=active gelee=gelee/>
        </section>
    }
}

#[component]
fn Etapes(c: CampagneDto, ecriture: Ecriture) -> impl IntoView {
    let id = c.id;
    let ouvert = use_context::<CalendrierOuvert>()
        .map(|c| c.0)
        .unwrap_or_else(|| RwSignal::new(false));
    view! {
        <details prop:open=move || ouvert.get()>
            <summary on:click=move |e| { e.prevent_default(); ouvert.update(|o| *o = !*o); }>"Calendrier"</summary>
            {NATURES_ETAPE.iter().map(|n| {
                let n: &'static str = n;
                let e = c.etapes.iter().find(|e| e.nature == n);
                let debut = RwSignal::new(e.map(|e| crate::noyau::temps::a_paris(e.ouvre_le).date().to_string()).unwrap_or_default());
                let fin = RwSignal::new(e.map(|e| crate::noyau::temps::a_paris(e.ferme_le).date().to_string()).unwrap_or_default());
                view! {
                    <fieldset class="ui-champ">
                        <legend class="ui-champ__libelle">{libelle_etape(n)}</legend>
                        <ChampTexte id=format!("fdo-e-{n}-d") libelle="Ouvre le" valeur=debut genre="date"/>
                        <ChampTexte id=format!("fdo-e-{n}-f") libelle="Ferme le" valeur=fin genre="date"/>
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Some((o, f)) = bornes_etape(&debut.get_untracked(), &fin.get_untracked()) else { return };
                            let s = EtapeSaisieDto { nature: n.to_string(), ouvre_le: o, ferme_le: f };
                            ecriture.lancer(async move { session::client().fdo_etape(id, &s).await?; Ok("Calendrier mis à jour.".to_string()) });
                        })>"Enregistrer ces dates"</Bouton>
                    </fieldset>
                }
            }).collect_view()}
        </details>
    }
}

#[component]
fn Reglages(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let reglages =
        LocalResource::new(move || async move { session::client().fdo_reglages(id).await });
    view! {
        <details>
            <summary>"Réglages (accord tacite, délai de réponse, procédure d'appel, familles sans compte)"</summary>
            {move || match reglages.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglages.refetch())/> }.into_any(),
                Some(Ok(r)) => {
                    let tacite = RwSignal::new(r.delai_tacite_jours.to_string());
                    let reponse = RwSignal::new(r.delai_reponse_jours_ouvres.to_string());
                    let procedure = RwSignal::new(r.procedure_appel);
                    let passkey = RwSignal::new(r.passkey_exigee);
                    let lien = RwSignal::new(r.lien_sans_compte);
                    let pdf = RwSignal::new(r.pdf_courriel);
                    view! {
                        <ChampTexte id="fdo-r-tac" libelle="Accord du second responsable réputé acquis après (jours, 0 pour jamais)" valeur=tacite genre="number"/>
                        <ChampTexte id="fdo-r-rep" libelle="Jours ouvrés pour répondre à la décision" valeur=reponse genre="number"/>
                        <ZoneTexte id="fdo-r-proc" libelle="Texte de la procédure d'appel" valeur=procedure/>
                        <Case id="fdo-r-passkey" libelle="Accepter, faire appel ou retirer un appel redemande la passkey" coche=passkey/>
                        <Case id="fdo-r-lien" libelle="Envoyer aux responsables sans compte un lien pour lire la fiche" coche=lien/>
                        <Case id="fdo-r-pdf" libelle="Joindre le PDF (avis, décision, appel) au courriel : le document partira en clair" coche=pdf/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let (Ok(t), Ok(p)) = (tacite.get_untracked().trim().parse(), reponse.get_untracked().trim().parse()) else { return };
                                let s = ReglagesCampagneDto { delai_tacite_jours: t, delai_reponse_jours_ouvres: p, procedure_appel: procedure.get_untracked(), passkey_exigee: passkey.get_untracked(), lien_sans_compte: lien.get_untracked(), pdf_courriel: pdf.get_untracked() };
                                ecriture.lancer(async move { session::client().fdo_regler(id, &s).await?; Ok("Réglages enregistrés.".to_string()) });
                            })>"Enregistrer les réglages"</Bouton>
                        </div>
                    }.into_any()
                }
            }}
        </details>
    }
}

#[component]
fn Questions(
    c: CampagneDto,
    r: Referentiels,
    ecriture: Ecriture,
    brouillon: bool,
) -> impl IntoView {
    let id = c.id;
    let questions =
        LocalResource::new(move || async move { session::client().fdo_questions(id).await });
    let destination = RwSignal::new(String::new());
    let nature = RwSignal::new("option".to_string());
    let libelle = RwSignal::new(String::new());
    let choix = RwSignal::new(String::new());
    let min = RwSignal::new("0".to_string());
    let max = RwSignal::new("1".to_string());
    let mut opt = vec![(String::new(), "Toutes les orientations".to_string())];
    opt.extend(
        r.destinations
            .iter()
            .filter(|d| c.destinations.iter().any(|x| x.destination_id == d.id))
            .map(|d| (d.id.to_string(), d.libelle.clone())),
    );
    view! {
        <details>
            <summary>"Questions posées à la famille (options, langues, spécialités)"</summary>
            {move || match questions.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| questions.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>
                        {l.into_iter().map(|q| {
                            let qid = q.id;
                            view! {
                                <li>
                                    {q.libelle} " : " {q.choix.into_iter().map(|c| c.libelle).collect::<Vec<_>>().join(", ")}
                                    {brouillon.then(|| view! {
                                        " " <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move { session::client().fdo_question_supprimer(qid).await?; Ok("Question supprimée.".to_string()) });
                                        })>"Supprimer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {(!brouillon).then(|| view! { <p>"Les questions ne changent plus une fois la campagne ouverte."</p> })}
            {brouillon.then(|| view! {
                <Selection id="fdo-q-dest" libelle="Question posée pour" valeur=destination options=opt.clone()/>
                <Selection id="fdo-q-nat" libelle="Type" valeur=nature options=vec![("option".into(), "Option".into()), ("langue".into(), "Langue".into()), ("specialite".into(), "Spécialité".into()), ("texte".into(), "Texte libre".into())]/>
                <ChampTexte id="fdo-q-lib" libelle="Question" valeur=libelle/>
                <ZoneTexte id="fdo-q-choix" libelle="Réponses proposées, une par ligne (inutile pour un texte libre)" valeur=choix/>
                <ChampTexte id="fdo-q-min" libelle="Nombre minimum de réponses" valeur=min genre="number"/>
                <ChampTexte id="fdo-q-max" libelle="Nombre maximum de réponses" valeur=max genre="number"/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let l = libelle.get_untracked().trim().to_string();
                        if l.is_empty() { return }
                        let s = QuestionSaisieDto {
                            destination_id: Uuid::parse_str(&destination.get_untracked()).ok(),
                            nature: nature.get_untracked(),
                            libelle: l,
                            min_choix: min.get_untracked().trim().parse().unwrap_or(0),
                            max_choix: max.get_untracked().trim().parse().unwrap_or(1),
                            choix: lignes(&choix.get_untracked()),
                        };
                        ecriture.lancer(async move { session::client().fdo_question_creer(id, &s).await?; Ok("Question ajoutée.".to_string()) });
                    })>"Ajouter la question"</Bouton>
                </div>
            })}
        </details>
    }
}

#[component]
fn Copie(id: Uuid, r: Referentiels, ecriture: Ecriture) -> impl IntoView {
    let annee = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let mut opt = vec![(String::new(), "— choisir —".to_string())];
    opt.extend(
        r.annees
            .iter()
            .map(|a| (a.id.to_string(), a.libelle.clone())),
    );
    view! {
        <details>
            <summary>"Reprendre cette campagne pour une autre année"</summary>
            <Selection id="fdo-c-an" libelle="Année cible" valeur=annee options=opt/>
            <ChampTexte id="fdo-c-lib" libelle="Nom (facultatif)" valeur=libelle/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(annee_cible_id) = Uuid::parse_str(&annee.get_untracked()) else { return };
                    let s = CampagneCopieDto { annee_cible_id, libelle: facultatif(&libelle.get_untracked()) };
                    ecriture.lancer(async move { session::client().fdo_campagne_copier(id, &s).await?; Ok("Campagne copiée, à vérifier avant ouverture.".to_string()) });
                })>"Copier"</Bouton>
            </div>
        </details>
    }
}

/// Génération, envoi, tableau de bord et actions groupées.
#[component]
fn Suivi(id: Uuid, actif: bool, gelee: bool) -> impl IntoView {
    let tableau =
        LocalResource::new(move || async move { session::client().fdo_tableau(id).await });
    let local = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    let ouverte = RwSignal::new(None::<Uuid>);
    let filtre = RwSignal::new(String::new());
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let en_cours = actif || gelee;
    view! {
        <h3 class="vs-sous-titre">"Fiches"</h3>
        <RetourEcriture ecriture=local/>
        {move || match ouverte.get() {
            Some(f) => view! { <Fiche id=f on_retour=Callback::new(move |_| { ouverte.set(None); tableau.refetch(); })/> }.into_any(),
            None => view! {
                <div class="fgc-actions">
                    {actif.then(|| view! {
                        <Bouton variante=Variante::Primaire en_cours=local.en_cours on_click=Callback::new(move |_| {
                            local.lancer(async move {
                                let g = session::client().fdo_generer(id).await?;
                                Ok(format!("{} fiche(s) créée(s), {} déjà présentes.", g.creees, g.deja))
                            });
                        })>"Créer les fiches des élèves du niveau"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=local.en_cours on_click=Callback::new(move |_| envoyer(local, id, false))>"Envoyer aux familles non prévenues"</Bouton>
                        <Bouton variante=Variante::Discret en_cours=local.en_cours on_click=Callback::new(move |_| envoyer(local, id, true))>"Relancer toutes les familles"</Bouton>
                    })}
                    {en_cours.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=local.en_cours on_click=Callback::new(move |_| publier(local, id, "provisoire"))>"Communiquer les avis provisoires"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=local.en_cours on_click=Callback::new(move |_| publier(local, id, "proposition"))>"Communiquer les propositions"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=local.en_cours on_click=Callback::new(move |_| {
                            local.lancer(async move {
                                let n = session::client().fdo_decisions_conformes(id).await?;
                                Ok(format!("{n} décision(s) conforme(s) notifiée(s)."))
                            });
                        })>"Décider les demandes conformes à la proposition"</Bouton>
                    })}
                </div>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| telecharger_tableur(id, local.erreur))>"Exporter le suivi (tableur)"</Bouton>
                </div>
                <Selection id="fdo-filtre" libelle="Afficher" valeur=filtre options=filtres()/>
                {move || match tableau.get() {
                    None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune fiche" message="Créez les fiches une fois la campagne ouverte."/> }.into_any(),
                    Some(Ok(l)) => {
                        let total = l.len();
                        view! {
                            <p role="status">{format!("{total} fiche(s)")}</p>
                            <table class="fgc-table">
                                <caption class="ui-sr">"Suivi des fiches de la campagne"</caption>
                                <thead><tr><th scope="col">"Élève"</th><th scope="col">"Classe"</th><th scope="col">"Vœu n°1"</th><th scope="col">"Où ça en est"</th><th scope="col">"Fiche"</th></tr></thead>
                                <tbody>
                                    {l.into_iter().map(|x| {
                                        let fid = x.id;
                                        let statut = x.statut.clone();
                                        view! {
                                            <tr hidden=move || { let f = filtre.get(); !f.is_empty() && f != statut }>
                                                <th scope="row">{x.eleve_nom}</th>
                                                <td>{x.classe}</td>
                                                <td>{x.voeu}</td>
                                                <td>{libelle_statut(&x.statut)}<br/>{x.prochaine_action}</td>
                                                <td><Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouverte.set(Some(fid)))>"Ouvrir"</Bouton></td>
                                            </tr>
                                        }
                                    }).collect_view()}
                                </tbody>
                            </table>
                        }.into_any()
                    }
                }}
                {actif.then(|| view! {
                    <details>
                        <summary>"Ajouter un élève à la campagne"</summary>
                        <Recherche choisi=eleve/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire en_cours=local.en_cours on_click=Callback::new(move |_| {
                                let Some((e, _)) = eleve.get_untracked() else { return };
                                local.lancer(async move { session::client().fdo_fiche_ajouter(id, e).await?; Ok("Élève ajouté.".to_string()) });
                            })>"Ajouter"</Bouton>
                        </div>
                    </details>
                })}
            }.into_any(),
        }}
    }
}

fn envoyer(e: Ecriture, id: Uuid, tous: bool) {
    e.lancer(async move {
        let r = session::client().fdo_envoyer(id, None, tous).await?;
        let mut m = format!("{} famille(s) prévenue(s) sur leur compte.", r.envoyes);
        if r.liens > 0 {
            m.push_str(&format!(
                " Lien de lecture envoyé pour {} fiche(s).",
                r.liens
            ));
        }
        if !r.sans_destinataire.is_empty() {
            m.push_str(&format!(
                " Sans compte ni courriel, à saisir sur papier : {}.",
                r.sans_destinataire.join(", ")
            ));
        }
        Ok(m)
    });
}

fn publier(e: Ecriture, id: Uuid, moment: &'static str) {
    e.lancer(async move {
        let n = session::client().fdo_avis_publier(id, moment, None).await?;
        Ok(format!("{n} avis communiqué(s)."))
    });
}

fn telecharger_tableur(id: Uuid, erreur: RwSignal<Option<String>>) {
    spawn_local(async move {
        match session::client().fdo_tableur(id).await {
            Ok(octets) => {
                if let Err(m) = enregistrer_telechargement(
                    "fiches-orientation.csv",
                    "text/csv;charset=utf-8",
                    &octets,
                ) {
                    erreur.set(Some(m));
                }
            }
            Err(e) => erreur.set(Some(message_echec(e))),
        }
    });
}

fn filtres() -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Toutes les fiches".to_string())];
    v.extend(
        [
            "attente_famille",
            "attente_second",
            "a_notifier",
            "delai_passe",
            "conflit",
            "attente_conseil",
            "attente_decision",
            "attente_reponse",
            "refusee",
            "appel",
            "definitive",
            "retiree",
        ]
        .iter()
        .map(|s| (s.to_string(), libelle_statut(s).to_string())),
    );
    v
}

#[component]
fn Recherche(choisi: RwSignal<Option<(Uuid, String)>>) -> impl IntoView {
    let q = RwSignal::new(String::new());
    let trouves = LocalResource::new(move || {
        let t = q.get();
        async move {
            if t.trim().chars().count() < 2 {
                return Ok(Vec::new());
            }
            session::client().messagerie_chercher_eleves(&t).await
        }
    });
    view! {
        <ChampTexte id="fdo-rech" libelle="Rechercher un élève (au moins 2 caractères)" valeur=q genre="search"/>
        {move || choisi.get().map(|(_, l)| view! { <p>"Élève retenu : " <strong>{l}</strong></p> })}
        {move || trouves.get().and_then(Result::ok).unwrap_or_default().into_iter().map(|e| {
            let l = format!("{} {}", e.nom, e.prenom);
            let l2 = l.clone();
            let i = e.id;
            view! { <Bouton variante=Variante::Discret on_click=Callback::new(move |_| choisi.set(Some((i, l2.clone()))))>{l}</Bouton> " " }
        }).collect_view()}
    }
}
