//! Procédure disciplinaire (socle 13, lot D3a) : procédures en cours, engagements dus, demandes de la vie scolaire,
//! dossier d'une procédure et gestes de fin (classer, abandonner, suspendre, reprendre).
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Procédures | `/web/discipline/procedures` | `discipline.procedures.lire` ou `.engager` |
//! | Dossier d'une procédure | `/web/discipline/procedures/:id` | idem |
//!
//! Règles d'écran : les obligations d'engagement et de saisine, les délais, la liste « avant de décider » et les
//! alertes sont **calculés par le serveur** et seulement affichés ; l'écran n'en déduit rien. Un refus du serveur est
//! montré tel quel. Les pièces, la défense, les mesures et la décision viennent dans le lot suivant (D3b).

use ent_types::discipline_d3::{
    DemandeProcedureDto, EngagementDuDto, ProcedureDto, ProcedureEnCoursDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele_d3::{
    corps_engagement, corps_geste, est_close, gestes_proposes, libelle_etat_procedure,
    libelle_geste, libelle_instance, libelle_qualite, libelle_raison, obligations,
    ton_etat_procedure,
};
use super::procedure_actions::ActionsProcedure;
use super::procedure_complements::ComplementsProcedure;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

fn ton(code: &str) -> TonEtat {
    match ton_etat_procedure(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        "mal" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

fn lien_procedure(id: Uuid) -> String {
    format!("/web/discipline/procedures/{id}")
}

// ═══════════════════════════════════ Liste ═══════════════════════════════════

#[component]
pub fn PageProcedures() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let en_cours = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_procedures_en_cours().await }
    });
    let peut_engager = move || moteur.get().a("discipline.procedures.engager");
    view! {
        <Title text="Procédures disciplinaires"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Procédures disciplinaires".to_string()
            sous_titre="Les procédures engagées, les engagements que la loi impose et les demandes de la vie scolaire.".to_string()
        >
            <LienBouton href="/web/discipline" variante=Variante::Secondaire>"Incidents à traiter"</LienBouton>
        </EnTetePage>
        {move || peut_engager().then(|| view! { <EngagementsDus version=version/> })}
        <h2 class="dis-titre-section">"Procédures en cours"</h2>
        {move || match en_cours.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des procédures…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| en_cours.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune procédure en cours" message="Aucune procédure disciplinaire n'est engagée."/>
            }.into_any(),
            Some(Ok(l)) => view! { <TableProcedures lignes=l/> }.into_any(),
        }}
        {move || peut_engager().then(|| view! { <Demandes version=version/> })}
    }
}

#[component]
fn TableProcedures(lignes: Vec<ProcedureEnCoursDto>) -> impl IntoView {
    view! {
        <table class="ui-tableau dis-tableau">
            <caption class="ui-sr">"Procédures en cours : numéro, élève, état, décision possible"</caption>
            <thead>
                <tr>
                    <th scope="col">"Procédure"</th>
                    <th scope="col">"Élève"</th>
                    <th scope="col">"État"</th>
                    <th scope="col">"Instance"</th>
                    <th scope="col">"Décision possible le"</th>
                </tr>
            </thead>
            <tbody>
                {lignes.into_iter().map(|p| {
                    let possible = p.decision_possible_le.map(date_longue).unwrap_or_else(|| "—".to_string());
                    let notes = obligations(p.engagement_obligatoire.as_deref(), p.saisine_obligatoire.as_deref());
                    view! {
                        <tr>
                            <th scope="row"><a href=lien_procedure(p.id)>{p.numero.clone()}</a></th>
                            <td>{p.eleve.clone()}</td>
                            <td>
                                <Badge libelle=libelle_etat_procedure(&p.etat) ton=ton(&p.etat)/>
                                {notes.into_iter().map(|n| view! { <span class="texte-attenue">" · "{n}</span> }).collect_view()}
                            </td>
                            <td>{libelle_instance(&p.instance)}</td>
                            <td>{possible}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
    }
}

// ═══════════════════════════ Engagements dus ═══════════════════════════

#[component]
fn EngagementsDus(version: RwSignal<u32>) -> impl IntoView {
    let dus = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_engagements_dus().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <h2 class="dis-titre-section">"Engagements dus"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match dus.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des engagements dus…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dus.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="texte-attenue">"Aucun fait n'impose d'engager une procédure."</p>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|d| view! { <LigneEngagementDu d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneEngagementDu(d: EngagementDuDto, ecriture: Ecriture) -> impl IntoView {
    let faits = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let eleve = d.eleve_id;
    let incident = d.incident_id;
    let notes = obligations(d.engagement.as_deref(), d.saisine.as_deref());
    let confirmer = move |_| match corps_engagement(eleve, vec![incident], &faits.get(), None) {
        Ok(corps) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_engager_procedure(&corps)
                    .await
                    .map(|p| format!("Procédure {} engagée.", p.numero))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let dialogue_id = format!("proc-engager-{incident}");
    view! {
        <li class="dis-personne">
            <p>
                <strong>{d.incident_numero.clone()}</strong>" — "{d.eleve.clone()}
            </p>
            {notes.into_iter().map(|n| view! { <p class="texte-attenue">{n}</p> }).collect_view()}
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ouvert.set(true))>"Engager la procédure"</Bouton>
            </div>
            <Dialogue ouvert=ouvert titre=format!("Engager une procédure : {}", d.eleve) id=dialogue_id>
                <p>"Les faits reprochés sont écrits dans l'information préalable lue par l'élève et sa famille."</p>
                <ZoneTexte id=format!("proc-faits-{incident}") libelle="Faits reprochés".to_string() valeur=faits requis=true
                   />
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Engager"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

// ═══════════════════════════ Demandes ═══════════════════════════

#[component]
fn Demandes(version: RwSignal<u32>) -> impl IntoView {
    let demandes = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_demandes_procedure().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <h2 class="dis-titre-section">"Demandes de la vie scolaire"</h2>
        <RetourEcriture ecriture=ecriture/>
        {move || match demandes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="texte-attenue">"Aucune demande d'engagement."</p>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|d| view! { <LigneDemande d=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneDemande(d: DemandeProcedureDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let repondue = d.reponse.is_some();
    let reponse = d.reponse.as_deref().map(|r| match r {
        "engagee" => "Procédure engagée".to_string(),
        "renoncee" => "Renoncement motivé".to_string(),
        autre => autre.to_string(),
    });
    let confirmer = move |_| match super::modele_d3::motif_recevable(&motif.get()) {
        Ok(m) => {
            ouvert.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_renoncer_procedure(id, &m)
                    .await
                    .map(|_| "Renoncement enregistré.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let lien = d.procedure_id.map(lien_procedure);
    view! {
        <li class="dis-personne">
            <p>{d.motif.clone()}</p>
            <p class="texte-attenue">{format!("Demandée le {}", date_heure_paris(d.demandee_le))}</p>
            {reponse.map(|r| view! { <p><Badge libelle=r ton=TonEtat::Neutre/></p> })}
            {d.reponse_motif.clone().map(|m| view! { <p class="texte-attenue">{m}</p> })}
            {lien.map(|h| view! { <p><a href=h>"Voir la procédure"</a></p> })}
            {(!repondue).then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Renoncer, avec motif"</Bouton>
                </div>
            })}
            <Dialogue ouvert=ouvert titre="Renoncer à engager".to_string() id=format!("proc-renoncer-{id}")>
                <p>"Le renoncement est motivé et conservé : la vie scolaire le lit."</p>
                <ZoneTexte id=format!("proc-renonc-motif-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Confirmer"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

// ═══════════════════════════════════ Dossier ═══════════════════════════════════

#[component]
pub fn PageProcedure() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let dossier = LocalResource::new(move || {
        let _ = version.get();
        let id = id();
        async move {
            match id {
                Some(id) => session::client().discipline_procedure(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <Title text="Dossier de procédure"/>
        {move || match dossier.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la procédure…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/>
            }.into_any(),
            Some(Ok(None)) => view! {
                <EtatVide titre="Procédure introuvable" message="Ce lien ne désigne aucune procédure."/>
            }.into_any(),
            Some(Ok(Some(p))) => view! { <Dossier p=p version=version/> }.into_any(),
        }}
    }
}

fn jour(d: Option<chrono::NaiveDate>) -> String {
    d.map(date_longue).unwrap_or_else(|| "—".to_string())
}

#[component]
fn Dossier(p: ProcedureDto, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let id = p.id;
    let etat = p.etat.clone();
    let gestes = gestes_proposes(&etat);
    let close = est_close(&etat);
    let notes = obligations(
        p.engagement_obligatoire.as_deref(),
        p.saisine_obligatoire.as_deref(),
    );
    let geste = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let confirmer = move |_| match corps_geste(&geste.get(), &motif.get()) {
        Ok(corps) => {
            ouvert.set(false);
            let g = corps.geste.clone();
            ecriture.lancer(async move {
                session::client()
                    .discipline_terminer_procedure(id, &corps)
                    .await
                    .map(|_| format!("{} : enregistré.", libelle_geste(&g)))
            });
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let f = p.frise.clone();
    let mesures = p.mesures.clone();
    let complements = p.clone();
    view! {
        <EnTetePage
            surtitre="Procédure disciplinaire".to_string()
            titre=p.numero.clone()
            sous_titre=format!("{} · {}", libelle_instance(&p.instance), p.etat_libelle)
        >
            <LienBouton href="/web/discipline/procedures" variante=Variante::Secondaire>"Toutes les procédures"</LienBouton>
            <Show when=move || moteur.get().a("discipline.conseil.gerer")><LienBouton href=format!("/web/discipline/procedures/{id}/conseil") variante=Variante::Secondaire>"Conseil de discipline"</LienBouton></Show>
            <Show when=move || moteur.get().a("discipline.procedures.engager")><LienBouton href=format!("/web/discipline/procedures/{id}/contestations") variante=Variante::Secondaire>"Contestations des faits"</LienBouton></Show>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <p><Badge libelle=libelle_etat_procedure(&p.etat) ton=ton(&p.etat)/>
            {p.etat_motif.clone().map(|m| view! { <span class="texte-attenue">" · "{m}</span> })}</p>
        {notes.into_iter().map(|n| view! { <Alerte niveau=Niveau::Info titre=n/> }).collect_view()}
        <section aria-labelledby="proc-faits">
            <h2 id="proc-faits" class="dis-titre-section">"Faits reprochés"</h2>
            <p class="dis-recit">{p.faits_reproches.clone()}</p>
            <p class="texte-attenue">{format!("{} incident(s) rattaché(s)", p.incidents.len())}</p>
        </section>
        <section aria-labelledby="proc-frise">
            <h2 id="proc-frise" class="dis-titre-section">"Délais"</h2>
            <dl class="dis-definitions">
                <dt>"Engagée le"</dt><dd>{date_heure_paris(f.engagee_le)}</dd>
                <dt>"Information préalable émise le"</dt><dd>{f.information_emise_le.map(date_heure_paris).unwrap_or_else(|| "—".to_string())}</dd>
                <dt>"Notifiée à tous le"</dt><dd>{f.notification_effective_le.map(date_heure_paris).unwrap_or_else(|| "—".to_string())}</dd>
                <dt>"Fin du délai de défense"</dt><dd>{jour(f.fin_delai_defense)}</dd>
                <dt>"Décision possible le"</dt><dd>{jour(f.decision_possible_le)}</dd>
                <dt>"Décision prise le"</dt><dd>{jour(f.decision_le)}</dd>
                <dt>"Recours possible jusqu'au"</dt><dd>{jour(f.recours_jusqu_au)}</dd>
            </dl>
        </section>
        {(!p.avant_de_decider.is_empty()).then(|| view! {
            <section aria-labelledby="proc-manques">
                <h2 id="proc-manques" class="dis-titre-section">"Avant de pouvoir décider"</h2>
                <ul>
                    {p.avant_de_decider.iter().map(|m| view! { <li>{m.message.clone()}</li> }).collect_view()}
                </ul>
            </section>
        })}
        {p.alertes.iter().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a.message.clone()/> }).collect_view()}
        <section aria-labelledby="proc-dest">
            <h2 id="proc-dest" class="dis-titre-section">"Destinataires"</h2>
            <ul class="dis-personnes">
                {p.destinataires.iter().map(|d| {
                    let nom = d.nom.clone().or_else(|| d.qualite_libre.clone()).unwrap_or_default();
                    view! {
                        <li class="dis-personne">
                            <p><strong>{nom}</strong>" — "{libelle_qualite(&d.qualite)}</p>
                            <p class="texte-attenue">{libelle_raison(&d.raison).to_string()}</p>
                            {d.retire_le.map(|r| view! { <p class="texte-attenue">{format!("Retiré le {}", date_heure_paris(r))}</p> })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
        <section aria-labelledby="proc-resume">
            <h2 id="proc-resume" class="dis-titre-section">"Où en est le dossier"</h2>
            <p class="texte-attenue">{format!(
                "{} pièce(s) · {} exemplaire(s) remis ou à remettre · {} audition(s) ou observation(s) · {} mesure(s) conservatoire(s)",
                p.pieces.len(), p.exemplaires.len(), p.defense.len(), p.mesures.len()
            )}</p>
            {p.sanction.as_ref().map(|s| view! {
                <p>"Sanction "<strong>{s.numero.clone()}</strong>" : "{super::modele::libelle_etat(&s.etat)}" · décidée le "{date_longue(s.decision_le)}</p>
            })}
        </section>
        {(!close && moteur.get().a("discipline.procedures.engager")).then(|| view! {
            <ActionsProcedure id=id mesures=mesures ecriture=ecriture/>
        })}
        <ComplementsProcedure p=complements ecriture=ecriture/>
        {(!close && moteur.get().a("discipline.procedures.engager") && !gestes.is_empty()).then(move || view! {
            <section aria-labelledby="proc-gestes">
                <h2 id="proc-gestes" class="dis-titre-section">"Suspendre ou terminer"</h2>
                <div class="dis-actions">
                    {gestes.into_iter().map(|(code, libelle)| {
                        let code = code.to_string();
                        view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { geste.set(code.clone()); ouvert.set(true); })>{libelle}</Bouton>
                        }
                    }).collect_view()}
                </div>
            </section>
        })}
        <Dialogue ouvert=ouvert titre="Motif du geste".to_string() id=format!("proc-geste-{id}")>
            <p>"Le motif est conservé au dossier. Le serveur refuse un geste qui n'est pas permis à cet état."</p>
            <ZoneTexte id=format!("proc-geste-motif-{id}") libelle="Motif".to_string() valeur=motif requis=true/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Danger on_click=Callback::new(confirmer)>"Confirmer"</Bouton>
            </div>
        </Dialogue>
    }
}
