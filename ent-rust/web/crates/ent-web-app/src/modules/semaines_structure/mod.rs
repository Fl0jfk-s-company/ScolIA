//! Semaines A/B (socle 5, lot S3) : `/web/referentiel/semaines`. Règle des types de semaine d'une année (étiquettes, mode,
//! première semaine), liste des semaines, semaine forcée (avec motif) ou rendue au calcul. Routes `/structure/semaines*`
//! d'`ent-api` : droits (`referentiel.lire` / `referentiel.gerer`), recalcul et nettoyage des étiquettes forcées qui
//! n'existent plus dans la règle sont décidés par le serveur.

pub mod modele;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_types::structure_calendrier::{LibererSemaineDto, SemaineDto, SemainesDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Dialogue, EtatVide, Niveau, Selection, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    composer_forcage, composer_regle, date_courte, est_forcee, etat_semaine, libelle_etiquette,
    libelle_mode, resume_semaines, texte_etiquettes, ErreurChamp, MODES,
};

pub const ADRESSE: &str = "/web/referentiel/semaines";

fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

#[component]
pub fn PageSemaines() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Semaines A/B"/>
        <EnTeteReferentiel
            titre="Semaines A/B"
            sous_titre="Types de semaine de l'année : règle d'alternance et semaines forcées."
            courant=ADRESSE
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : les semaines se rattachent à une année."/>
            }.into_any(),
            Some(Ok(l)) => view! { <SemainesAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn SemainesAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let defaut = annees
        .iter()
        .find(|a| a.courante)
        .or_else(|| annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default();
    let annee = RwSignal::new(defaut);
    let options: Vec<(String, String)> = annees
        .iter()
        .map(|a| {
            let suffixe = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{}", a.libelle, suffixe))
        })
        .collect();
    let ressource = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => Some(session::client().semaines_calendrier(id).await),
                None => None,
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ressource.refetch()));
    let regle_ouverte = RwSignal::new(false);
    let forcer_ouvert = RwSignal::new(false);
    let cible = RwSignal::new(None::<SemaineDto>);
    let regle_actuelle = RwSignal::new(None::<ent_types::structure_calendrier::RegleSemaineDto>);
    let gerer = peut_gerer();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="ra-formulaire mo-filtres">
            <Selection id="sw-annee" libelle="Année scolaire" valeur=annee options=options/>
        </div>
        {move || match ressource.get().flatten() {
            None => view! { <Squelette lignes=5 libelle="Chargement des semaines…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
            }.into_any(),
            Some(Ok(s)) => {
                regle_actuelle.set(s.regle.clone());
                view! { <ContenuSemaines semaines=s cible=cible forcer=forcer_ouvert regle=regle_ouverte ecriture=ecriture annee=annee/> }.into_any()
            }
        }}
        {move || gerer.get().then(|| view! {
            <DialogueRegle ouvert=regle_ouverte annee=annee regle=regle_actuelle ecriture=ecriture/>
            <DialogueForcer ouvert=forcer_ouvert annee=annee cible=cible ecriture=ecriture/>
        })}
    }
}

#[component]
fn ContenuSemaines(
    semaines: SemainesDto,
    cible: RwSignal<Option<SemaineDto>>,
    forcer: RwSignal<bool>,
    regle: RwSignal<bool>,
    ecriture: Ecriture,
    annee: RwSignal<String>,
) -> impl IntoView {
    let gerer = peut_gerer();
    let forcees = semaines.semaines.iter().filter(|s| est_forcee(s)).count();
    let resume = resume_semaines(semaines.semaines.len(), forcees);
    let phrase_regle = match &semaines.regle {
        Some(r) => format!(
            "Règle : {} · {} · à partir du lundi {}.",
            texte_etiquettes(r),
            libelle_mode(&r.mode),
            date_courte(r.premiere_semaine)
        ),
        None => "Aucune règle n'est définie pour cette année : les semaines n'ont pas d'étiquette."
            .to_string(),
    };
    let a_regle = semaines.regle.is_some();
    view! {
        <p role="status">{phrase_regle}</p>
        {move || gerer.get().then(|| view! {
            <div class="ra-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| regle.set(true))>
                    {if a_regle { "Modifier la règle" } else { "Définir la règle" }}
                </Bouton>
            </div>
        })}
        {if semaines.semaines.is_empty() {
            view! { <EtatVide titre="Aucune semaine" message="Définissez la règle pour obtenir les semaines de l'année."/> }.into_any()
        } else {
            view! {
                <p class="texte-attenue" role="status">{resume}</p>
                <div class="ra-tableau-conteneur">
                    <table class="ra-tableau">
                        <caption class="ui-sr">"Semaines de l'année"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Semaine du lundi"</th>
                                <th scope="col">"Type"</th>
                                <th scope="col">"Motif"</th>
                                <th scope="col"><span class="ui-sr">"Actions"</span></th>
                            </tr>
                        </thead>
                        <tbody>
                            {semaines.semaines.into_iter().map(|s| {
                                let etat = etat_semaine(&s);
                                let forcee = est_forcee(&s);
                                let (s1, s2) = (s.clone(), s.clone());
                                let (e1, e2) = (
                                    format!("Forcer la semaine du {}", date_courte(s.lundi)),
                                    format!("Rendre au calcul la semaine du {}", date_courte(s.lundi)),
                                );
                                view! {
                                    <tr>
                                        <th scope="row">{date_courte(s.lundi)}</th>
                                        <td>{libelle_etiquette(&s)}{etat.map(|(l, t)| view! { <Badge libelle=l ton=t/> })}</td>
                                        <td>{s.motif.clone().unwrap_or_default()}</td>
                                        <td>
                                            {move || gerer.get().then(|| {
                                                let (s1, s2, e1, e2) = (s1.clone(), s2.clone(), e1.clone(), e2.clone());
                                                view! {
                                                    <Bouton variante=Variante::Discret libelle_accessible=e1
                                                        on_click=Callback::new(move |_| { cible.set(Some(s1.clone())); forcer.set(true); })>"Forcer"</Bouton>
                                                    {forcee.then(|| view! {
                                                        <Bouton variante=Variante::Discret libelle_accessible=e2
                                                            on_click=Callback::new(move |_| {
                                                                let (lundi, a) = (s2.lundi, annee.get_untracked().parse::<Uuid>());
                                                                if let Ok(a) = a {
                                                                    ecriture.lancer(async move {
                                                                        session::client().liberer_semaine(&LibererSemaineDto { annee_id: a, lundi }).await?;
                                                                        Ok("Semaine rendue au calcul.".to_string())
                                                                    });
                                                                }
                                                            })>"Rendre au calcul"</Bouton>
                                                    })}
                                                }
                                            })}
                                        </td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                </div>
            }.into_any()
        }}
    }
}

#[component]
fn DialogueRegle(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    regle: RwSignal<Option<ent_types::structure_calendrier::RegleSemaineDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (etiquettes, mode, premiere) = (
        RwSignal::new(String::new()),
        RwSignal::new("alternance_continue".to_string()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    Effect::new(move |_| {
        if ouvert.get() {
            match regle.get_untracked() {
                Some(r) => {
                    etiquettes.set(texte_etiquettes(&r));
                    mode.set(r.mode.clone());
                    premiere.set(r.premiere_semaine.format("%Y-%m-%d").to_string());
                }
                None => {
                    etiquettes.set("A, B".to_string());
                    mode.set("alternance_continue".to_string());
                    premiere.set(String::new());
                }
            }
        } else {
            envoye.set(false);
            erreurs.set(Vec::new());
        }
    });
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    let enregistrer = move |_| {
        let Ok(a) = annee.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez l'année scolaire.");
            return;
        };
        match composer_regle(
            a,
            &etiquettes.get_untracked(),
            &mode.get_untracked(),
            &premiere.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(r) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client().definir_semaines(&r).await?;
                    Ok("Règle enregistrée : les semaines sont recalculées.".to_string())
                });
            }
        }
    };
    let modes: Vec<(String, String)> = MODES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <Dialogue ouvert=ouvert titre="Règle des semaines A/B" id="dlg-semaines-regle">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="sw-etiquettes" libelle="Étiquettes" valeur=etiquettes requis=true
                    aide="2 à 4 étiquettes séparées par des virgules, par exemple A, B." erreur=erreur_de(erreurs, "sw-etiquettes")/>
                <Selection id="sw-mode" libelle="Mode" valeur=mode options=modes erreur=erreur_de(erreurs, "sw-mode")/>
                <ChampTexte id="sw-premiere" libelle="Lundi de la première semaine" valeur=premiere genre="date" requis=true
                    aide="Cette semaine porte la première étiquette." erreur=erreur_de(erreurs, "sw-premiere")/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueForcer(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    cible: RwSignal<Option<SemaineDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (etiquette, motif) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    Effect::new(move |_| {
        if ouvert.get() {
            etiquette.set(
                cible
                    .get_untracked()
                    .and_then(|s| s.etiquette)
                    .unwrap_or_default(),
            );
        } else {
            envoye.set(false);
            motif.set(String::new());
            erreurs.set(Vec::new());
        }
    });
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    let enregistrer = move |_| {
        let (Some(s), Ok(a)) = (cible.get_untracked(), annee.get_untracked().parse::<Uuid>())
        else {
            ecriture.manque("Choisissez la semaine et l'année.");
            return;
        };
        match composer_forcage(
            a,
            s.lundi,
            &etiquette.get_untracked(),
            &motif.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(f) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client().forcer_semaine(&f).await?;
                    Ok("Semaine forcée.".to_string())
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Forcer une semaine" id="dlg-semaines-forcer">
            <p>{move || cible.get().map(|s| format!("Semaine du lundi {}", date_courte(s.lundi))).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="sf-etiquette" libelle="Étiquette (vide : semaine sans étiquette)" valeur=etiquette/>
                <ZoneTexte id="sf-motif" libelle="Motif" valeur=motif requis=true erreur=erreur_de(erreurs, "sf-motif")/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Forcer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
