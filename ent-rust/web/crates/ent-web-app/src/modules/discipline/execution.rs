//! Discipline, lot D4 : exécution des sanctions (socle 13).
//!
//! | Écran | Adresse |
//! |---|---|
//! | File « à suivre », états attendus d'un jour, structures partenaires | `/web/discipline/execution` |
//! | Exécution d'une sanction : jours, responsabilisation, mesure alternative, sursis | `/web/discipline/execution/:id` |
//!
//! Règles d'écran : le calcul des jours d'exclusion, l'accord requis hors temps scolaire, les délais de sursis et les
//! refus sont ceux du serveur, que l'écran montre tels quels ; **aucun motif** dans les états attendus (R-DS41).

use ent_types::discipline_d4::{
    AlternativeDto, ExecutionASuivreDto, ExecutionDto, ResponsabilisationDto, StructureDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::est_direction;
use super::modele_d3::{options, CATEGORIES_SANCTION};
use super::modele_d4::{
    corps_geste, corps_issue, corps_responsabilisation, corps_revocation, corps_structure,
    gestes_proposes, issues_possibles, libelle_etat_attendu, libelle_etat_responsabilisation,
    libelle_etat_sanction, libelle_issue, libelle_nature_structure, libelle_origine_jour,
    ton_etat_responsabilisation, SaisieResponsabilisation, NATURES_STRUCTURE,
};
use crate::composants_metier::nom_eleve::NomEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

const RACINE: &str = "/web/discipline/execution";

fn lien_sanction(id: Uuid) -> String {
    format!("{RACINE}/{id}")
}

fn ton(code: &str) -> TonEtat {
    match ton_etat_responsabilisation(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

// ═══════════════════════════ File à suivre ═══════════════════════════

#[component]
pub fn PageExecution() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let suivre =
        LocalResource::new(|| async { session::client().discipline_execution_a_suivre().await });
    view! {
        <Title text="Exécution des sanctions"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Exécution des sanctions".to_string()
            sous_titre="Mesures de responsabilisation, alternatives, sursis : ce qui reste à suivre.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section class="ra-section" aria-labelledby="exe-suivre">
            <h2 id="exe-suivre" class="vs-section-titre">"À suivre"</h2>
            {move || match suivre.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement de la file à suivre…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivre.refetch())/> }.into_any(),
                Some(Ok(s)) => view! { <ContenuASuivre s=s/> }.into_any(),
            }}
        </section>
        <EtatsDuJour/>
        <Structures version=version ecriture=ecriture/>
    }
}

#[component]
fn ContenuASuivre(s: ExecutionASuivreDto) -> impl IntoView {
    let vide = s.responsabilisations.is_empty()
        && s.alternatives.is_empty()
        && s.responsabilisations_a_prevoir.is_empty()
        && s.sursis_en_cours.is_empty();
    view! {
        {vide.then(|| view! { <EtatVide titre="Rien à suivre".to_string()>"Aucune mesure en attente."</EtatVide> })}
        {(!s.responsabilisations_a_prevoir.is_empty()).then(|| view! {
            <h3>"Mesures à prévoir"</h3>
            <ul class="dis-personnes">
                {s.responsabilisations_a_prevoir.iter().map(|id| view! {
                    <li class="dis-personne">
                        "Sanction notifiée sans mesure planifiée "
                        <LienBouton href=lien_sanction(*id) variante=Variante::Secondaire>"Prévoir la mesure"</LienBouton>
                    </li>
                }).collect_view()}
            </ul>
        })}
        {(!s.responsabilisations.is_empty()).then(|| view! {
            <h3>"Mesures de responsabilisation en cours"</h3>
            <ul class="dis-personnes">
                {s.responsabilisations.iter().map(|r| view! { <ResumeResponsabilisation r=r.clone()/> }).collect_view()}
            </ul>
        })}
        {(!s.alternatives.is_empty()).then(|| view! {
            <h3>"Mesures alternatives"</h3>
            <ul class="dis-personnes">
                {s.alternatives.iter().map(|a| view! { <ResumeAlternative a=a.clone()/> }).collect_view()}
            </ul>
        })}
        {(!s.sursis_en_cours.is_empty()).then(|| view! {
            <h3>"Sursis en cours"</h3>
            <ul class="dis-personnes">
                {s.sursis_en_cours.iter().map(|x| view! {
                    <li class="dis-personne">
                        <p><strong><NomEleve eleve=x.eleve_id/></strong>" · "{x.numero.clone()}</p>
                        <p class="texte-attenue">{format!("Révocable jusqu'au {}", date_longue(x.revocable_jusqu_au))}</p>
                        <LienBouton href=lien_sanction(x.sanction_id) variante=Variante::Secondaire>"Ouvrir la sanction"</LienBouton>
                    </li>
                }).collect_view()}
            </ul>
        })}
    }
}

#[component]
fn ResumeResponsabilisation(r: ResponsabilisationDto) -> impl IntoView {
    view! {
        <li class="dis-personne">
            <p>
                <strong><NomEleve eleve=r.eleve_id/></strong>
                " "<Badge libelle=libelle_etat_responsabilisation(&r.etat) ton=ton(&r.etat)/>
            </p>
            <p>{r.activite.clone()}</p>
            <p class="texte-attenue">
                {format!("{} h sur {} prévues · du {} au {}", r.heures_realisees, r.heures_prevues, date_longue(r.debut), date_longue(r.fin))}
            </p>
            <LienBouton href=lien_sanction(r.sanction_id) variante=Variante::Secondaire>"Ouvrir la sanction"</LienBouton>
        </li>
    }
}

#[component]
fn ResumeAlternative(a: AlternativeDto) -> impl IntoView {
    view! {
        <li class="dis-personne">
            <p><strong><NomEleve eleve=a.eleve_id/></strong>" "<Badge libelle=libelle_issue(&a.issue) ton=TonEtat::Info/></p>
            {a.engagement_signe_le.map(|d| view! { <p class="texte-attenue">{format!("Engagement signé le {}", date_longue(d))}</p> })}
            <LienBouton href=lien_sanction(a.sanction_id) variante=Variante::Secondaire>"Ouvrir la sanction"</LienBouton>
        </li>
    }
}

// ═══════════════════════════ États attendus d'un jour ═══════════════════════════

#[component]
fn EtatsDuJour() -> impl IntoView {
    // Posé à la création : le premier chargement en dépend (§15, jamais rendu côté serveur).
    let jour = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let etats = LocalResource::new(move || {
        let j = chrono::NaiveDate::parse_from_str(jour.get().trim(), "%Y-%m-%d").ok();
        async move {
            match j {
                Some(j) => session::client().discipline_etats_attendus(j).await,
                None => Ok(Vec::new()),
            }
        }
    });
    view! {
        <section class="ra-section" aria-labelledby="exe-etats">
            <h2 id="exe-etats" class="vs-section-titre">"Qui est où ce jour-là"</h2>
            <p class="texte-attenue">"États attendus publiés aux autres services : sans motif."</p>
            <ChampTexte id="exe-jour" libelle="Jour" valeur=jour genre="date"/>
            {move || match etats.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des états attendus…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève concerné ce jour-là."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|e| view! {
                            <li class="dis-personne">
                                <strong><NomEleve eleve=e.eleve_id/></strong>" : "{libelle_etat_attendu(&e.etat)}
                                {e.service.clone().map(|s| format!(" ({s})"))}
                                {e.acces_interdit.then(|| view! { " "<Badge libelle="N'entre pas" ton=TonEtat::Avertissement/> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

// ═══════════════════════════ Structures partenaires ═══════════════════════════

#[component]
fn Structures(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_structures().await }
    });
    let nom = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let contact = RwSignal::new(String::new());
    let ajouter = move |_| match corps_structure(
        &nom.get_untracked(),
        &nature.get_untracked(),
        &contact.get_untracked(),
    ) {
        Ok(corps) => {
            ecriture.lancer(async move {
                session::client()
                    .discipline_enregistrer_structure(&corps)
                    .await
                    .map(|_| {
                        let _ = nom.try_set(String::new());
                        let _ = contact.try_set(String::new());
                        "Structure enregistrée.".to_string()
                    })
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let mut natures = vec![(String::new(), "Choisir…".to_string())];
    natures.extend(options(NATURES_STRUCTURE));
    view! {
        <section class="ra-section" aria-labelledby="exe-struct">
            <h2 id="exe-struct" class="vs-section-titre">"Structures partenaires"</h2>
            <p class="texte-attenue">"Où l'élève peut faire une mesure de responsabilisation (association, collectivité…). Le contact est professionnel."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des structures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune structure enregistrée."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|s| view! { <LigneStructure s=s ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Ajouter une structure"</h3>
            <ChampTexte id="exe-s-nom" libelle="Nom" valeur=nom requis=true/>
            <Selection id="exe-s-nature" libelle="Nature" valeur=nature options=natures requis=true/>
            <ChampTexte id="exe-s-contact" libelle="Contact professionnel (facultatif)" valeur=contact/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Enregistrer la structure"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn LigneStructure(s: StructureDto, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let actif = s.actif;
    let retirer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_retirer_structure(id)
                .await
                .map(|_| "Structure retirée.".to_string())
        });
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{s.nom.clone()}</strong>" "
                <Badge libelle=libelle_nature_structure(&s.nature) ton=TonEtat::Neutre/>
                {(!actif).then(|| view! { " "<Badge libelle="Retirée" ton=TonEtat::Neutre/> })}
            </p>
            {s.contact_professionnel.clone().map(|c| view! { <p class="texte-attenue">{c}</p> })}
            {actif.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retirer"</Bouton>
                </div>
            })}
        </li>
    }
}

// ═══════════════════════════ Exécution d'une sanction ═══════════════════════════

#[component]
pub fn PageExecutionSanction() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Exécution d'une sanction"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Exécution d'une sanction".to_string()
            sous_titre="Jours d'exclusion, mesure de responsabilisation, mesure alternative, sursis.".to_string()
        />
        <nav class="fil-ariane" aria-label="Fil d'Ariane">
            <a href=RACINE>"Exécution"</a>
            <span aria-hidden="true">" › "</span>
            <span>"Sanction"</span>
        </nav>
        {move || match id.get() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Sanction introuvable".to_string()>"Le lien ne désigne pas une sanction."</Alerte> }.into_any(),
            Some(i) => view! { <Sanction id=i/> }.into_any(),
        }}
    }
}

#[component]
fn Sanction(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().discipline_execution(id).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de l'exécution…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(e)) => view! { <ContenuSanction e=e ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuSanction(e: ExecutionDto, ecriture: Ecriture) -> impl IntoView {
    let sanction = e.sanction_id;
    let categorie = CATEGORIES_SANCTION
        .iter()
        .find(|(c, _)| *c == e.categorie)
        .map_or_else(|| e.categorie.clone(), |(_, l)| (*l).to_string());
    let sursis_pose = e.sursis != "aucun";
    let a_responsabilisation =
        e.categorie == "responsabilisation" || !e.responsabilisations.is_empty();
    let sans_alternative = e.alternative.is_none();
    let alternative = e.alternative.clone();
    let issue_actuelle = e.alternative.as_ref().map(|a| a.issue.clone());
    let direction = est_direction();
    view! {
        <section class="ra-section" aria-labelledby="exe-entete">
            <h2 id="exe-entete" class="vs-section-titre">{format!("Sanction {}", e.numero)}</h2>
            <p>
                <strong><NomEleve eleve=e.eleve_id/></strong>" · "{categorie}" "
                <Badge libelle=libelle_etat_sanction(&e.etat) ton=TonEtat::Info/>
            </p>
            {sursis_pose.then(|| view! {
                <p class="texte-attenue">
                    {format!("Sursis : {} jour(s) ferme(s), {} avec sursis", e.jours_fermes, e.jours_avec_sursis)}
                    {e.revocable_jusqu_au.map(|d| format!(" · révocable jusqu'au {}", date_longue(d)))}
                    {e.sursis_echu.then_some(" · sursis échu")}
                </p>
            })}
        </section>
        {(!e.jours.is_empty()).then(|| view! {
            <section class="ra-section" aria-labelledby="exe-jours">
                <h2 id="exe-jours" class="vs-section-titre">"Jours d'exclusion"</h2>
                <ul class="dis-personnes">
                    {e.jours.iter().map(|j| view! {
                        <li class="dis-personne">
                            {date_longue(j.jour)}" · "{libelle_origine_jour(&j.origine)}
                            {j.executee.then(|| view! { " "<Badge libelle="Exécuté" ton=TonEtat::Ok/> })}
                            {j.annule.then(|| view! { " "<Badge libelle="Annulé" ton=TonEtat::Neutre/> })}
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
        {(!e.etats_attendus.is_empty()).then(|| view! {
            <section class="ra-section" aria-labelledby="exe-etats-s">
                <h2 id="exe-etats-s" class="vs-section-titre">"États attendus publiés"</h2>
                <ul class="dis-personnes">
                    {e.etats_attendus.iter().map(|x| view! {
                        <li class="dis-personne">
                            {libelle_etat_attendu(&x.etat)}
                            {x.service.clone().map(|s| format!(" ({s})"))}
                            {format!(" · du {} au {}", date_longue(x.debut), date_longue(x.fin))}
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
        <section class="ra-section" aria-labelledby="exe-resp">
            <h2 id="exe-resp" class="vs-section-titre">"Mesure de responsabilisation"</h2>
            {e.responsabilisations.is_empty().then(|| view! { <p class="texte-attenue">"Aucune mesure planifiée."</p> })}
            <ul class="dis-personnes">
                {e.responsabilisations.iter().map(|r| view! { <LigneResponsabilisation r=r.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
            {a_responsabilisation.then(|| view! { <PrevoirMesure sanction=sanction ecriture=ecriture/> })}
        </section>
        {e.categorie.eq("exclusion_classe").then(|| view! {
            <section class="ra-section" aria-labelledby="exe-accueil">
                <h2 id="exe-accueil" class="vs-section-titre">"Accueil pendant l'exclusion"</h2>
                <p class="texte-attenue">"L'élève reste dans l'établissement, accueilli hors de ses cours."</p>
                <super::accueil::AffecterAccueil sanction=sanction ecriture=ecriture/>
            </section>
        })}
        <section class="ra-section" aria-labelledby="exe-alt">
            <h2 id="exe-alt" class="vs-section-titre">"Mesure alternative à l'exclusion"</h2>
            {alternative.map(|a| view! { <ResumeAlternative a=a/> })}
            {sans_alternative.then(|| view! { <p class="texte-attenue">"Aucune mesure alternative proposée."</p> })}
            {move || {
                let actuelle = issue_actuelle.as_deref()?;
                let choix = issues_possibles(actuelle, direction.get());
                (!choix.is_empty()).then(|| view! { <IssueAlternative sanction=sanction choix=choix ecriture=ecriture/> })
            }}
        </section>
        {sursis_pose.then(|| view! { <Revocation sanction=sanction e=e.clone() ecriture=ecriture/> })}
        {e.revocation.clone().map(|r| view! {
            <Alerte niveau=Niveau::Avertissement titre="Sursis révoqué".to_string()>
                {format!("Révoqué le {} (nouveaux faits du {}).", date_heure_paris(r.decidee_le), date_longue(r.faits_le))}
            </Alerte>
        })}
    }
}

#[component]
fn LigneResponsabilisation(r: ResponsabilisationDto, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let gestes = gestes_proposes(&r.etat);
    let ouvert = RwSignal::new(false);
    let geste = RwSignal::new(String::new());
    let le = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let valider = move |_| match corps_geste(
        &geste.get_untracked(),
        &le.get_untracked(),
        &jour.get_untracked(),
        &heures.get_untracked(),
        &motif.get_untracked(),
    ) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_geste_responsabilisation(id, &corps)
                    .await
                    .map(|_| "Mesure mise à jour.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(gestes.iter().map(|(c, l)| (c.to_string(), l.to_string())))
        .collect();
    let a_gestes = !gestes.is_empty();
    view! {
        <li class="dis-personne">
            <p>
                <strong>{r.activite.clone()}</strong>" "
                <Badge libelle=libelle_etat_responsabilisation(&r.etat) ton=ton(&r.etat)/>
            </p>
            <p class="texte-attenue">
                {r.structure_nom.clone().map(|n| format!("{n} · "))}
                {r.lieu.clone().map(|l| format!("{l} · "))}
                {format!("{} h sur {} · du {} au {}", r.heures_realisees, r.heures_prevues, date_longue(r.debut), date_longue(r.fin))}
            </p>
            <ul class="texte-attenue">
                {r.hors_temps_scolaire.then(|| view! {
                    <li>{match r.accord_recueilli_le {
                        Some(d) => format!("Accord recueilli le {}", date_longue(d)),
                        None => "Hors temps scolaire : accord à recueillir".to_string(),
                    }}</li>
                })}
                {r.convention_signee_le.map(|d| view! { <li>{format!("Convention signée le {}", date_longue(d))}</li> })}
                {r.attestation_recue_le.map(|d| view! { <li>{format!("Attestation reçue le {}", date_longue(d))}</li> })}
            </ul>
            {a_gestes.then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Faire avancer la mesure"</Bouton>
                </div>
                <Dialogue ouvert=ouvert titre="Faire avancer la mesure".to_string() id=format!("exe-geste-{id}")>
                    <Selection id=format!("exe-g-{id}") libelle="Geste" valeur=geste options=choix.clone() requis=true/>
                    <ChampTexte id=format!("exe-g-le-{id}") libelle="Date (accord, convention, attestation)" valeur=le genre="date"/>
                    <ChampTexte id=format!("exe-g-jour-{id}") libelle="Jour des heures réalisées" valeur=jour genre="date"/>
                    <ChampTexte id=format!("exe-g-h-{id}") libelle="Heures réalisées ce jour-là" valeur=heures genre="number"/>
                    <ZoneTexte id=format!("exe-g-m-{id}") libelle="Motif (mesure non réalisée)" valeur=motif/>
                    <div class="ui-dialogue__actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                        <Bouton variante=Variante::Primaire on_click=Callback::new(valider)>"Enregistrer"</Bouton>
                    </div>
                </Dialogue>
            })}
        </li>
    }
}

#[component]
fn PrevoirMesure(sanction: Uuid, ecriture: Ecriture) -> impl IntoView {
    let structures =
        LocalResource::new(|| async { session::client().discipline_structures().await });
    let structure = RwSignal::new(String::new());
    let activite = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let hors = RwSignal::new(false);
    let heures = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let prevoir = move |_| {
        let s = SaisieResponsabilisation {
            structure: structure.get_untracked(),
            activite: activite.get_untracked(),
            lieu: lieu.get_untracked(),
            hors_temps_scolaire: hors.get_untracked(),
            heures: heures.get_untracked(),
            debut: debut.get_untracked(),
            fin: fin.get_untracked(),
        };
        match corps_responsabilisation(&s) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .discipline_prevoir_responsabilisation(sanction, &corps)
                    .await
                    .map(|_| "Mesure prévue.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <h3>"Prévoir une mesure"</h3>
        {move || {
            let options: Vec<(String, String)> = std::iter::once((String::new(), "Aucune (activité dans l'établissement)".to_string()))
                .chain(match structures.get() {
                    Some(Ok(l)) => l.into_iter().filter(|s| s.actif).map(|s| (s.id.to_string(), s.nom)).collect(),
                    _ => Vec::new(),
                })
                .collect();
            view! { <Selection id="exe-p-struct" libelle="Structure partenaire" valeur=structure options=options/> }
        }}
        <ChampTexte id="exe-p-act" libelle="Activité" valeur=activite requis=true/>
        <ChampTexte id="exe-p-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
        <Case id="exe-p-hors" libelle="Hors temps scolaire (l'accord de l'élève et de ses représentants est alors requis)" coche=hors/>
        <ChampTexte id="exe-p-h" libelle="Heures prévues (facultatif)" valeur=heures genre="number"/>
        <ChampTexte id="exe-p-debut" libelle="Du" valeur=debut genre="date" requis=true/>
        <ChampTexte id="exe-p-fin" libelle="Au" valeur=fin genre="date" requis=true/>
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire on_click=Callback::new(prevoir)>"Prévoir la mesure"</Bouton>
        </div>
    }
}

#[component]
fn IssueAlternative(
    sanction: Uuid,
    choix: Vec<(&'static str, &'static str)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let issue = RwSignal::new(String::new());
    let engagement = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let valider = move |_| match corps_issue(
        &issue.get_untracked(),
        &engagement.get_untracked(),
        &motif.get_untracked(),
        &debut.get_untracked(),
    ) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_issue_alternative(sanction, &corps)
                    .await
                    .map(|_| "Issue enregistrée.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let mut o = vec![(String::new(), "Choisir…".to_string())];
    o.extend(options(&choix));
    view! {
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Enregistrer l'issue"</Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Issue de la mesure alternative".to_string() id="exe-dialogue-issue".to_string()>
            <Selection id="exe-i-issue" libelle="Issue" valeur=issue options=o requis=true/>
            <ChampTexte id="exe-i-eng" libelle="Engagement signé le" valeur=engagement genre="date"/>
            <ChampTexte id="exe-i-debut" libelle="Début de l'exclusion si refus ou non-respect (facultatif)" valeur=debut genre="date"/>
            <ZoneTexte id="exe-i-motif" libelle="Motif (facultatif)" valeur=motif/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(valider)>"Enregistrer"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Revocation(sanction: Uuid, e: ExecutionDto, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let procedure = RwSignal::new(String::new());
    let niveau = RwSignal::new(String::new());
    let motivation = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let eleve = e.eleve_id;
    let deja = e.revocation.is_some();
    let procedures =
        LocalResource::new(|| async { session::client().discipline_procedures_en_cours().await });
    let valider = move |_| {
        let Ok(p) = Uuid::parse_str(procedure.get_untracked().trim()) else {
            ecriture.erreur.set(Some(
                "Choisissez la procédure des nouveaux faits.".to_string(),
            ));
            return;
        };
        match corps_revocation(
            p,
            "",
            &niveau.get_untracked(),
            &motivation.get_untracked(),
            &debut.get_untracked(),
        ) {
            Ok(corps) => {
                ouvert.set(false);
                ecriture.lancer(async move {
                    session::client()
                        .discipline_revoquer_sursis(sanction, &corps)
                        .await
                        .map(|_| "Sursis révoqué.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let mut niveaux = vec![(String::new(), "Choisir…".to_string())];
    niveaux.extend(options(CATEGORIES_SANCTION));
    let direction = est_direction();
    view! {
        <section class="ra-section" aria-labelledby="exe-rev">
            <h2 id="exe-rev" class="vs-section-titre">"Sursis"</h2>
            <p class="texte-attenue">"Le sursis se révoque à la suite d'une nouvelle sanction pour des faits nouveaux, dans le délai fixé par le serveur."</p>
            {move || (!deja && direction.get()).then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| ouvert.set(true))>"Révoquer le sursis"</Bouton>
                </div>
            })}
            <Dialogue ouvert=ouvert titre="Révoquer le sursis".to_string() id="exe-dialogue-rev".to_string()>
                {move || {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(match procedures.get() {
                            Some(Ok(l)) => l.into_iter().filter(|p| p.eleve_id == eleve).map(|p| (p.id.to_string(), format!("{} · {}", p.numero, p.eleve))).collect(),
                            _ => Vec::new(),
                        })
                        .collect();
                    view! { <Selection id="exe-r-proc" libelle="Procédure des nouveaux faits (de cet élève)" valeur=procedure options=options requis=true/> }
                }}
                <Selection id="exe-r-niveau" libelle="Niveau des nouveaux faits" valeur=niveau options=niveaux requis=true/>
                <ZoneTexte id="exe-r-motiv" libelle="Motivation" valeur=motivation requis=true/>
                <ChampTexte id="exe-r-debut" libelle="Début de l'exécution (facultatif)" valeur=debut genre="date"/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(valider)>"Révoquer"</Bouton>
                </div>
            </Dialogue>
        </section>
    }
}
