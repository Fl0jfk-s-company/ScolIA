//! Discipline, lot D8 : suivi éducatif et mesures éducatives (socle 13).
//!
//! | Écran | Adresse |
//! |---|---|
//! | Échéances, suivis, ouverture d'un suivi, catalogue des mesures | `/web/discipline/suivis` |
//! | Un suivi : équipe, entrées, engagements, mesures, bilan | `/web/discipline/suivis/:id` |
//!
//! Règles d'écran : qui lit une entrée (CPE, équipe, famille), l'appartenance à l'équipe, la lecture tracée d'un texte
//! confidentiel et le contrôle des textes destinés à la famille sont décidés par le serveur, que l'écran montre tels
//! quels. Une entrée confidentielle qu'on ne lit pas est annoncée par son nombre, jamais par son contenu.

use ent_types::discipline_d8::{
    EcheancesEducativesDto, EntreeDto, MembreSuiviDto, MesureDto, MesureTypeDto, SuiviDetailDto,
    SuiviDto, SuiviFamilleDto,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, LienBouton,
    Niveau, Selection, Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use super::modele_d3::options;
use super::modele_d8::{
    corps_bilan, corps_entree, corps_geste_mesure, corps_mesure, corps_ouvrir_suivi,
    corps_signature, corps_type_mesure, est_engagement_famille, gestes_mesure, jours_avant,
    libelle_echeance, libelle_etat_mesure, libelle_etat_suivi, libelle_motif_suivi,
    libelle_nature_entree, libelle_nature_mesure, libelle_visibilite, motif_requis,
    peut_agir_mesure, peut_conduire, signataires_restants, signature_attendue, ton_etat_mesure,
    visibilites_pour, SaisieMesure, SaisieSuivi, MOTIFS_LECTURE, MOTIFS_SUIVI, NATURES_ENTREE,
    NATURES_MESURE,
};
use super::{a_le_profil, est_direction, moi_id};
use crate::composants_metier::nom_eleve::NomEleve;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::droits::Role;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

pub const RACINE_SUIVIS: &str = "/web/discipline/suivis";
const RACINE_COMMISSION: &str = "/web/discipline/commission";

fn lien_suivi(id: Uuid) -> String {
    format!("{RACINE_SUIVIS}/{id}")
}

fn ton(code: &str) -> TonEtat {
    match ton_etat_mesure(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

fn avec_choisir(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "Choisir…".to_string())];
    v.extend(options(liste));
    v
}

// ═══════════════════════════ Liste des suivis ═══════════════════════════

#[component]
pub fn PageSuivis() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    // Un référent ou un membre d'équipe sans droit de gestion ne voit que ses suivis.
    let moteur = use_droits_moteur();
    let gere = Memo::new(move |_| moteur.get().a("discipline.suivi.gerer"));
    let echeances = Memo::new(move |_| gere.get() || moteur.get().a("discipline.commission.gerer"));
    view! {
        <Title text="Suivi éducatif"/>
        <EnTetePage
            surtitre="Discipline".to_string()
            titre="Suivi éducatif".to_string()
            sous_titre="Accompagner un élève dans la durée : équipe, entretiens, engagements, mesures et bilan.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || echeances.get().then(|| view! { <Echeances version=version/> })}
        <ListeSuivis version=version/>
        {move || gere.get().then(|| view! { <OuvrirSuivi ecriture=ecriture/> })}
        <Catalogue version=version ecriture=ecriture/>
    }
}

#[component]
fn Echeances(version: RwSignal<u32>) -> impl IntoView {
    let echeances = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_echeances_educatives().await }
    });
    view! {
        <section class="ra-section" aria-labelledby="sui-ech">
            <h2 id="sui-ech" class="vs-section-titre">"À faire cette semaine"</h2>
            {move || match echeances.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des échéances…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| echeances.refetch())/> }.into_any(),
                Some(Ok(e)) => view! { <ContenuEcheances e=e/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ContenuEcheances(e: EcheancesEducativesDto) -> impl IntoView {
    let auj = aujourdhui();
    let vide = e.bilans_suivis.is_empty()
        && e.bilans_mesures.is_empty()
        && e.cas_a_saisir.is_empty()
        && e.cas_a_inscrire.is_empty();
    view! {
        {vide.then(|| view! { <EtatVide titre="Rien d'urgent".to_string()>"Aucun bilan dû sous sept jours, aucun cas à traiter."</EtatVide> })}
        {(!e.bilans_suivis.is_empty()).then(|| view! {
            <h3>"Bilans de suivi à faire"</h3>
            <ul class="dis-personnes">
                {e.bilans_suivis.iter().map(|s| view! {
                    <li class="dis-personne">
                        <p><strong><NomEleve eleve=s.eleve_id/></strong>" · "{s.numero.clone()}</p>
                        <p class="texte-attenue">{libelle_echeance(s.bilan_prevu_le, auj)}</p>
                        <LienBouton href=lien_suivi(s.id) variante=Variante::Secondaire>"Ouvrir le suivi"</LienBouton>
                    </li>
                }).collect_view()}
            </ul>
        })}
        {(!e.bilans_mesures.is_empty()).then(|| view! {
            <h3>"Bilans de mesures à faire"</h3>
            <ul class="dis-personnes">
                {e.bilans_mesures.iter().map(|m| view! {
                    <li class="dis-personne">
                        <p><strong><NomEleve eleve=m.eleve_id/></strong>" · "{m.type_libelle.clone()}</p>
                        <p class="texte-attenue">{libelle_echeance(m.echeance_bilan, auj)}</p>
                    </li>
                }).collect_view()}
            </ul>
        })}
        {(!e.cas_a_saisir.is_empty() || !e.cas_a_inscrire.is_empty()).then(|| view! {
            <h3>"Commission éducative"</h3>
            <p>
                {format!("{} cas à saisir, {} cas à inscrire à une séance. ", e.cas_a_saisir.len(), e.cas_a_inscrire.len())}
                <LienBouton href=RACINE_COMMISSION.to_string() variante=Variante::Secondaire>"Ouvrir la commission"</LienBouton>
            </p>
        })}
    }
}

#[component]
fn ListeSuivis(version: RwSignal<u32>) -> impl IntoView {
    let tous = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_suivis(None).await }
    });
    view! {
        <section class="ra-section" aria-labelledby="sui-liste">
            <h2 id="sui-liste" class="vs-section-titre">"Les suivis"</h2>
            <Case id="sui-clos" libelle="Montrer aussi les suivis clos" coche=tous/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des suivis…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let montres: Vec<SuiviDto> = l.into_iter().filter(|s| tous.get() || s.etat != "clos").collect();
                    if montres.is_empty() {
                        view! { <EtatVide titre="Aucun suivi".to_string()>"Aucun suivi éducatif à afficher."</EtatVide> }.into_any()
                    } else {
                        view! {
                            <ul class="dis-personnes">
                                {montres.into_iter().map(|s| view! { <LigneSuivi s=s/> }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
        </section>
    }
}

#[component]
fn LigneSuivi(s: SuiviDto) -> impl IntoView {
    let ouvert = s.etat != "clos";
    let auj = aujourdhui();
    let retard = ouvert && jours_avant(s.bilan_prevu_le, auj) < 0;
    view! {
        <li class="dis-personne">
            <p>
                <strong><NomEleve eleve=s.eleve_id/></strong>" · "{s.numero.clone()}" · "{libelle_motif_suivi(&s.motif)}" "
                <Badge libelle=libelle_etat_suivi(&s.etat) ton=if ouvert { TonEtat::Info } else { TonEtat::Neutre }/>
                {retard.then(|| view! { " "<Badge libelle="Bilan en retard" ton=TonEtat::Avertissement/> })}
            </p>
            <p class="texte-attenue">
                {format!("Référent : {}", s.referent_nom.clone().unwrap_or_else(|| "non renseigné".to_string()))}
                {ouvert.then(|| format!(" · {}", libelle_echeance(s.bilan_prevu_le, auj)))}
            </p>
            <LienBouton href=lien_suivi(s.id) variante=Variante::Secondaire>"Ouvrir le suivi"</LienBouton>
        </li>
    }
}

// ═══════════════════════════ Ouverture d'un suivi ═══════════════════════════

#[component]
fn OuvrirSuivi(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let referent = RwSignal::new(None::<(Uuid, String)>);
    let equipe = RwSignal::new(Vec::<(Uuid, String)>::new());
    let motif = RwSignal::new(String::new());
    let objectifs = RwSignal::new(String::new());
    let bilan = RwSignal::new(String::new());
    let choisir_eleve = Callback::new(move |c: (Uuid, String)| eleve.set(Some(c)));
    let choisir_referent = Callback::new(move |c: (Uuid, String)| referent.set(Some(c)));
    let ajouter_equipe = Callback::new(move |c: (Uuid, String)| {
        equipe.update(|e| {
            if !e.iter().any(|(u, _)| *u == c.0) {
                e.push(c);
            }
        })
    });
    let ouvrir = move |_| {
        let ids: Vec<Uuid> = equipe.get_untracked().iter().map(|(u, _)| *u).collect();
        let saisie = SaisieSuivi {
            motif: motif.get_untracked(),
            objectifs: objectifs.get_untracked(),
            bilan_prevu: bilan.get_untracked(),
        };
        match corps_ouvrir_suivi(
            eleve.get_untracked().map(|(u, _)| u),
            referent.get_untracked().map(|(u, _)| u),
            &ids,
            &saisie,
            aujourdhui(),
        ) {
            Ok(corps) => ecriture.lancer(async move {
                let d = session::client().discipline_ouvrir_suivi(&corps).await?;
                Ok(format!("Suivi {} ouvert.", d.suivi.numero))
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    view! {
        <section class="ra-section" aria-labelledby="sui-ouvrir">
            <h2 id="sui-ouvrir" class="vs-section-titre">"Ouvrir un suivi"</h2>
            <p class="texte-attenue">"Le référent et l'équipe lisent les entrées selon leur visibilité. L'élève et sa famille ne voient que ce qui leur est destiné."</p>
            <RechercheEleve id="sui-eleve-q" libelle="Rechercher l'élève (nom, prénom ou classe)" action="Suivre" on_choisir=choisir_eleve/>
            {move || eleve.get().map(|(_, nom)| view! { <p>"Élève : "<strong>{nom}</strong></p> })}
            <Selection id="sui-motif" libelle="Motif" valeur=motif options=avec_choisir(MOTIFS_SUIVI) requis=true/>
            <ZoneTexte id="sui-objectifs" libelle="Objectifs du suivi" valeur=objectifs requis=true/>
            <ChampTexte id="sui-bilan" libelle="Bilan prévu le" valeur=bilan genre="date" requis=true/>
            <RecherchePersonnel id="sui-ref-q" libelle="Rechercher le référent du suivi" action="Désigner le référent" on_choisir=choisir_referent/>
            {move || referent.get().map(|(_, nom)| view! { <p>"Référent : "<strong>{nom}</strong></p> })}
            <RecherchePersonnel id="sui-eq-q" libelle="Ajouter un membre de l'équipe" action="Ajouter à l'équipe" on_choisir=ajouter_equipe/>
            {move || {
                let e = equipe.get();
                (!e.is_empty()).then(|| view! {
                    <p>"Équipe : "{e.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>().join(", ")}</p>
                })
            }}
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(ouvrir)>"Ouvrir le suivi"</Bouton>
            </div>
        </section>
    }
}

// ═══════════════════════════ Catalogue des mesures ═══════════════════════════

#[component]
fn Catalogue(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().discipline_mesure_types().await }
    });
    let nature = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let ordre = RwSignal::new(String::new());
    let creer = move |_| match corps_type_mesure(
        &nature.get_untracked(),
        &libelle.get_untracked(),
        &ordre.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_creer_mesure_type(&corps)
                .await
                .map(|_| "Type de mesure ajouté.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let moteur = use_droits_moteur();
    let parametre = Memo::new(move |_| moteur.get().a("discipline.parametrer"));
    view! {
        <section class="ra-section" aria-labelledby="sui-cat">
            <h2 id="sui-cat" class="vs-section-titre">"Catalogue des mesures éducatives"</h2>
            <p class="texte-attenue">"Prévention, accompagnement ou réparation : jamais une mesure financière. La gestion du catalogue exige le droit de paramétrage."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du catalogue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Catalogue vide".to_string()>"Aucun type de mesure n'est encore défini."</EtatVide> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|t| view! { <LigneType t=t ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || parametre.get().then(|| view! {
                <h3>"Ajouter un type de mesure"</h3>
                <Selection id="sui-cat-nature" libelle="Nature" valeur=nature options=avec_choisir(NATURES_MESURE) requis=true/>
                <ChampTexte id="sui-cat-libelle" libelle="Libellé" valeur=libelle requis=true/>
                <ChampTexte id="sui-cat-ordre" libelle="Ordre d'affichage (facultatif)" valeur=ordre genre="number"/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(creer)>"Ajouter au catalogue"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn LigneType(t: MesureTypeDto, ecriture: Ecriture) -> impl IntoView {
    let (id, actif) = (t.id, t.actif);
    let basculer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .discipline_activer_mesure_type(id, !actif)
                .await
                .map(|_| {
                    if actif {
                        "Type désactivé.".to_string()
                    } else {
                        "Type réactivé.".to_string()
                    }
                })
        })
    };
    let moteur = use_droits_moteur();
    let parametre = Memo::new(move |_| moteur.get().a("discipline.parametrer"));
    view! {
        <li class="dis-personne">
            <p>
                <strong>{t.libelle.clone()}</strong>" · "{libelle_nature_mesure(&t.nature)}" "
                {(!actif).then(|| view! { <Badge libelle="Désactivé" ton=TonEtat::Neutre/> })}
            </p>
            {move || parametre.get().then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(basculer)>
                        {if actif { "Désactiver" } else { "Réactiver" }}
                    </Bouton>
                </div>
            })}
        </li>
    }
}

// ═══════════════════════════ Un suivi ═══════════════════════════

fn nom_de(equipe: &[MembreSuiviDto], user: Uuid, defaut: &str) -> String {
    equipe
        .iter()
        .find(|m| m.user_id == user)
        .and_then(|m| m.nom.clone())
        .unwrap_or_else(|| defaut.to_string())
}

#[component]
pub fn PageSuivi() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|v| Uuid::parse_str(&v).ok())
    };
    view! {
        <Title text="Suivi éducatif"/>
        {move || match id() {
            None => view! { <Alerte niveau=Niveau::Erreur titre="Suivi introuvable".to_string()>"Cette adresse n'est pas celle d'un suivi."</Alerte> }.into_any(),
            Some(id) => view! { <ContenuSuivi id=id/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuSuivi(id: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let motif_lecture = RwSignal::new(String::new());
    let lecture_active = RwSignal::new(String::new());
    // Hors de la ressource : après un refus, « Revenir » reste accessible.
    let direction = est_direction();
    let detail = LocalResource::new(move || {
        let _ = version.get();
        let m = lecture_active.get();
        async move {
            session::client()
                .discipline_suivi(id, (!m.is_empty()).then_some(m.as_str()))
                .await
        }
    });
    view! {
        <EnTetePage
            surtitre="Discipline · Suivi éducatif".to_string()
            titre="Suivi éducatif".to_string()
            sous_titre="Équipe, entrées, engagements, mesures et bilan.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><LienBouton href=RACINE_SUIVIS.to_string() variante=Variante::Secondaire>"Tous les suivis"</LienBouton></p>
        {move || match detail.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du suivi…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <CorpsSuivi d=d ecriture=ecriture/> }.into_any(),
        }}
        {move || direction.get().then(|| view! { <LectureConfidentielle motif=motif_lecture actif=lecture_active/> })}
    }
}

#[component]
fn CorpsSuivi(d: SuiviDetailDto, ecriture: Ecriture) -> impl IntoView {
    let s = d.suivi.clone();
    let ouvert = s.etat != "clos";
    let auj = aujourdhui();
    let equipe = d.equipe.clone();
    let noms = equipe.clone();
    let moteur = use_droits_moteur();
    let moi = moi_id();
    let referent = s.referent_user_id;
    let conduit = Memo::new(move |_| {
        peut_conduire(
            moteur.get().a("discipline.suivi.gerer"),
            moi.get() == Some(referent),
        )
    });
    view! {
        <section class="ra-section" aria-labelledby="sd-resume">
            <h2 id="sd-resume" class="vs-section-titre">
                <NomEleve eleve=s.eleve_id/>" · "{s.numero.clone()}
            </h2>
            <p>
                {libelle_motif_suivi(&s.motif)}" "
                <Badge libelle=libelle_etat_suivi(&s.etat) ton=if ouvert { TonEtat::Info } else { TonEtat::Neutre }/>
            </p>
            <p>{s.objectifs.clone()}</p>
            <p class="texte-attenue">
                {format!("Référent : {}", s.referent_nom.clone().unwrap_or_else(|| "non renseigné".to_string()))}
                {if ouvert {
                    format!(" · {} ({})", libelle_echeance(s.bilan_prevu_le, auj), date_longue(s.bilan_prevu_le))
                } else {
                    s.clos_le.map(|c| format!(" · clos le {}", date_heure_paris(c))).unwrap_or_default()
                }}
            </p>
            {s.bilan.clone().map(|b| view! { <Alerte niveau=Niveau::Info titre="Bilan".to_string()><p>{b}</p></Alerte> })}
        </section>
        <Equipe suivi=s.id equipe=equipe ouvert=ouvert conduit=conduit ecriture=ecriture/>
        {(d.entrees_non_lues > 0).then(|| view! {
            <Alerte niveau=Niveau::Info titre="Entrées confidentielles".to_string()>
                <p>{format!("{} entrée(s) ne vous sont pas accessibles : vous savez qu'elles existent, pas ce qu'elles disent.", d.entrees_non_lues)}</p>
            </Alerte>
        })}
        <Entrees suivi=s.id entrees=d.entrees.clone() equipe=noms.clone() ouvert=ouvert ecriture=ecriture/>
        <Mesures suivi=s.clone() mesures=d.mesures.clone() equipe=noms ouvert=ouvert ecriture=ecriture/>
        {move || (ouvert && conduit.get()).then(|| view! {
            <Entretien suivi=s.id ecriture=ecriture/>
            <Cloture suivi=s.id ecriture=ecriture/>
        })}
    }
}

#[component]
fn Equipe(
    suivi: Uuid,
    equipe: Vec<MembreSuiviDto>,
    ouvert: bool,
    conduit: Memo<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let choisir = Callback::new(move |(user, _): (Uuid, String)| {
        ecriture.lancer(async move {
            session::client()
                .discipline_suivi_ajouter_membre(suivi, user)
                .await
                .map(|_| "Membre ajouté à l'équipe.".to_string())
        })
    });
    let actifs: Vec<MembreSuiviDto> = equipe.into_iter().filter(|m| m.fin.is_none()).collect();
    view! {
        <section class="ra-section" aria-labelledby="sd-equipe">
            <h2 id="sd-equipe" class="vs-section-titre">"Équipe du suivi"</h2>
            {actifs.is_empty().then(|| view! { <p class="texte-attenue">"Aucun membre."</p> })}
            <ul class="dis-personnes">
                {actifs.into_iter().map(|m| {
                    let user = m.user_id;
                    let retirer = move |_| ecriture.lancer(async move {
                        session::client()
                            .discipline_suivi_retirer_membre(suivi, user)
                            .await
                            .map(|_| "Membre retiré de l'équipe.".to_string())
                    });
                    view! {
                        <li class="dis-personne">
                            <strong>{m.nom.clone().unwrap_or_else(|| "Membre".to_string())}</strong>
                            {move || (ouvert && conduit.get()).then(|| view! {
                                <div class="dis-actions">
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(retirer)>"Retirer de l'équipe"</Bouton>
                                </div>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
            {move || (ouvert && conduit.get()).then(|| view! {
                <RecherchePersonnel id="sd-eq-q" libelle="Ajouter un membre de l'équipe" action="Ajouter à l'équipe" on_choisir=choisir/>
            })}
        </section>
    }
}

#[component]
fn LectureConfidentielle(motif: RwSignal<String>, actif: RwSignal<String>) -> impl IntoView {
    let lire = move |_| actif.set(motif.get_untracked());
    let revenir = move |_| {
        motif.set(String::new());
        actif.set(String::new());
    };
    view! {
        <section class="ra-section" aria-labelledby="sd-lecture">
            <h2 id="sd-lecture" class="vs-section-titre">"Lire un texte confidentiel (direction)"</h2>
            <p class="texte-attenue">"Réservé à la direction : la lecture du texte confidentiel d'une CPE exige un motif, qui est tracé. Le serveur refuse sinon."</p>
            <Selection id="sd-lecture-motif" libelle="Motif de la lecture" valeur=motif options=avec_choisir(MOTIFS_LECTURE)/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(lire)>"Lire avec ce motif"</Bouton>
                {move || (!actif.get().is_empty()).then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(revenir)>"Revenir à la lecture normale"</Bouton>
                })}
            </div>
        </section>
    }
}

#[component]
fn Entrees(
    suivi: Uuid,
    entrees: Vec<EntreeDto>,
    equipe: Vec<MembreSuiviDto>,
    ouvert: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let nature = RwSignal::new(String::new());
    let tenue = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let visibilite = RwSignal::new("equipe".to_string());
    let contenu = RwSignal::new(String::new());
    let presents = RwSignal::new(String::new());
    let cpe = a_le_profil(Role::Cpe);
    let ajouter = move |_| match corps_entree(
        &nature.get_untracked(),
        &tenue.get_untracked(),
        &visibilite.get_untracked(),
        &contenu.get_untracked(),
        &presents.get_untracked(),
    ) {
        Ok(corps) => {
            ecriture.lancer(async move {
                session::client()
                    .discipline_suivi_ajouter_entree(suivi, &corps)
                    .await
                    .map(|_| {
                        let _ = contenu.try_set(String::new());
                        let _ = presents.try_set(String::new());
                        "Entrée ajoutée au suivi.".to_string()
                    })
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="sd-entrees">
            <h2 id="sd-entrees" class="vs-section-titre">"Entretiens, observations et engagements"</h2>
            {entrees.is_empty().then(|| view! { <p class="texte-attenue">"Aucune entrée lisible pour le moment."</p> })}
            <ul class="dis-personnes">
                {entrees.into_iter().map(|e| view! { <LigneEntree e=e equipe=equipe.clone() ouvert=ouvert ecriture=ecriture/> }).collect_view()}
            </ul>
            {ouvert.then(|| view! {
                <h3>"Ajouter une entrée"</h3>
                <p class="texte-attenue">"Une entrée « Équipe et famille » est contrôlée avant d'être montrée à la famille : elle ne doit nommer aucun autre élève. Le bilan se pose à la clôture."</p>
                <Selection id="sd-e-nature" libelle="Nature" valeur=nature options=avec_choisir(NATURES_ENTREE) requis=true/>
                <ChampTexte id="sd-e-date" libelle="Date" valeur=tenue genre="date" requis=true/>
                {move || view! { <Selection id="sd-e-visibilite" libelle="Qui peut lire" valeur=visibilite options=options(&visibilites_pour(cpe.get())) requis=true/> }}
                <ZoneTexte id="sd-e-texte" libelle="Texte" valeur=contenu requis=true/>
                <ChampTexte id="sd-e-presents" libelle="Présents (facultatif)" valeur=presents/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(ajouter)>"Ajouter l'entrée"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn LigneEntree(
    e: EntreeDto,
    equipe: Vec<MembreSuiviDto>,
    ouvert: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let restants = signataires_restants(e.signe_eleve_le, e.signe_representant_le);
    let attend = signature_attendue(&e.nature, e.signe_eleve_le, e.signe_representant_le);
    let retrait = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let signataire = RwSignal::new(String::new());
    let date_signature = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let retirer = move |_| match motif_requis(&motif.get_untracked()) {
        Ok(m) => {
            retrait.set(false);
            ecriture.lancer(async move {
                session::client()
                    .discipline_suivi_retirer_entree(id, &m)
                    .await
                    .map(|_| "Entrée retirée du suivi.".to_string())
            });
        }
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let signer = move |_| match corps_signature(
        &signataire.get_untracked(),
        &date_signature.get_untracked(),
    ) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .discipline_suivi_signer(id, &corps)
                .await
                .map(|_| "Signature enregistrée.".to_string())
        }),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    let auteur = nom_de(&equipe, e.auteur_user_id, "Un membre de l'équipe");
    let (moteur, moi, auteur_id) = (use_droits_moteur(), moi_id(), e.auteur_user_id);
    let retirable = Memo::new(move |_| {
        ouvert && (moi.get() == Some(auteur_id) || moteur.get().a("discipline.suivi.gerer"))
    });
    view! {
        <li class="dis-personne">
            <p>
                <strong>{libelle_nature_entree(&e.nature)}</strong>" · "{date_longue(e.tenue_le)}" · "{auteur}" "
                <Badge libelle=libelle_visibilite(&e.visibilite) ton=TonEtat::Neutre/>
            </p>
            <p>{e.texte.clone()}</p>
            {e.presents.clone().map(|p| view! { <p class="texte-attenue">{format!("Présents : {p}")}</p> })}
            {(e.nature == "engagement").then(|| view! {
                <p class="texte-attenue">
                    {match e.signe_eleve_le { Some(d) => format!("Signé par l'élève le {}", date_longue(d)), None => "Élève : pas encore signé".to_string() }}
                    " · "
                    {match e.signe_representant_le { Some(d) => format!("signé par un représentant légal le {}", date_longue(d)), None => "représentant légal : pas encore signé".to_string() }}
                </p>
            })}
            {(ouvert && attend).then(|| view! {
                <Selection id=format!("sd-sig-{id}") libelle="Qui signe" valeur=signataire options={
                    let mut o = vec![(String::new(), "Choisir…".to_string())];
                    o.extend(restants.iter().map(|(c, l)| (c.to_string(), l.to_string())));
                    o
                }/>
                <ChampTexte id=format!("sd-sig-d-{id}") libelle="Date de signature" valeur=date_signature genre="date"/>
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(signer)>"Enregistrer la signature"</Bouton>
                </div>
            })}
            {move || retirable.get().then(|| view! {
                <div class="dis-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| retrait.update(|r| *r = !*r))>"Retirer cette entrée"</Bouton>
                </div>
                {move || retrait.get().then(|| view! {
                    <ZoneTexte id=format!("sd-ret-{id}") libelle="Motif du retrait" valeur=motif requis=true/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Danger on_click=Callback::new(retirer)>"Confirmer le retrait"</Bouton>
                    </div>
                })}
            })}
        </li>
    }
}

#[component]
fn Mesures(
    suivi: SuiviDto,
    mesures: Vec<MesureDto>,
    equipe: Vec<MembreSuiviDto>,
    ouvert: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let types = LocalResource::new(|| async { session::client().discipline_mesure_types().await });
    let type_id = RwSignal::new(String::new());
    let precision = RwSignal::new(String::new());
    let debut = RwSignal::new(aujourdhui().format("%Y-%m-%d").to_string());
    let echeance = RwSignal::new(suivi.bilan_prevu_le.format("%Y-%m-%d").to_string());
    let responsable = RwSignal::new(None::<(Uuid, String)>);
    let choisir = Callback::new(move |c: (Uuid, String)| responsable.set(Some(c)));
    let (eleve, suivi_id) = (suivi.eleve_id, suivi.id);
    let prevoir = move |_| {
        let saisie = SaisieMesure {
            type_id: type_id.get_untracked(),
            precision: precision.get_untracked(),
            debut: debut.get_untracked(),
            echeance: echeance.get_untracked(),
        };
        match corps_mesure(
            eleve,
            "suivi",
            suivi_id,
            responsable.get_untracked().map(|(u, _)| u),
            &saisie,
        ) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .discipline_prevoir_mesure(&corps)
                    .await
                    .map(|_| "Mesure éducative prévue.".to_string())
            }),
            Err(m) => ecriture.erreur.set(Some(m)),
        }
    };
    let moteur = use_droits_moteur();
    let prevoit = Memo::new(move |_| moteur.get().a("discipline.suivi.gerer"));
    view! {
        <section class="ra-section" aria-labelledby="sd-mesures">
            <h2 id="sd-mesures" class="vs-section-titre">"Mesures éducatives"</h2>
            {mesures.is_empty().then(|| view! { <p class="texte-attenue">"Aucune mesure prévue."</p> })}
            <ul class="dis-personnes">
                {mesures.into_iter().map(|m| view! { <LigneMesure m=m equipe=equipe.clone() ecriture=ecriture/> }).collect_view()}
            </ul>
            {move || (ouvert && prevoit.get()).then(|| view! {
                <h3>"Prévoir une mesure"</h3>
                {move || match types.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement du catalogue…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| types.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let mut o = vec![(String::new(), "Choisir…".to_string())];
                        o.extend(l.into_iter().filter(|t| t.actif).map(|t| (t.id.to_string(), format!("{} ({})", t.libelle, libelle_nature_mesure(&t.nature)))));
                        view! { <Selection id="sd-m-type" libelle="Type de mesure" valeur=type_id options=o requis=true/> }.into_any()
                    }
                }}
                <ZoneTexte id="sd-m-precision" libelle="Précision (facultatif)" valeur=precision/>
                <ChampTexte id="sd-m-debut" libelle="Début" valeur=debut genre="date" requis=true/>
                <ChampTexte id="sd-m-echeance" libelle="Bilan de la mesure le" valeur=echeance genre="date" requis=true/>
                <RecherchePersonnel id="sd-m-resp-q" libelle="Rechercher le responsable de la mesure" action="Désigner le responsable" on_choisir=choisir/>
                {move || responsable.get().map(|(_, nom)| view! { <p>"Responsable : "<strong>{nom}</strong></p> })}
                <div class="dis-actions">
                    <Bouton variante=Variante::Primaire on_click=Callback::new(prevoir)>"Prévoir la mesure"</Bouton>
                </div>
            })}
        </section>
    }
}

#[component]
fn LigneMesure(m: MesureDto, equipe: Vec<MembreSuiviDto>, ecriture: Ecriture) -> impl IntoView {
    let id = m.id;
    let contenu = RwSignal::new(String::new());
    let gestes = gestes_mesure(&m.etat);
    let a_gestes = !gestes.is_empty();
    let auj = aujourdhui();
    let en_cours = m.etat == "prevue" || m.etat == "en_cours";
    let lancer = move |geste: &'static str| {
        match corps_geste_mesure(geste, &contenu.get_untracked()) {
            Ok(corps) => ecriture.lancer(async move {
                session::client()
                    .discipline_geste_mesure(id, &corps)
                    .await
                    .map(|_| "Mesure mise à jour.".to_string())
            }),
            Err(msg) => ecriture.erreur.set(Some(msg)),
        };
    };
    let responsable = nom_de(&equipe, m.responsable_user_id, "Responsable désigné");
    let (moteur, moi, resp_id) = (use_droits_moteur(), moi_id(), m.responsable_user_id);
    let agit = Memo::new(move |_| {
        let d = moteur.get();
        peut_agir_mesure(
            moi.get() == Some(resp_id),
            d.a("discipline.suivi.gerer"),
            d.a("discipline.commission.gerer"),
        )
    });
    view! {
        <li class="dis-personne">
            <p>
                <strong>{m.type_libelle.clone()}</strong>" · "{libelle_nature_mesure(&m.nature)}" "
                <Badge libelle=libelle_etat_mesure(&m.etat) ton=ton(&m.etat)/>
            </p>
            {m.precision_texte.clone().map(|p| view! { <p>{p}</p> })}
            <p class="texte-attenue">
                {format!("Responsable : {responsable} · du {}", date_longue(m.debut))}
                {m.fin.map(|f| format!(" au {}", date_longue(f)))}
                {en_cours.then(|| format!(" · {}", libelle_echeance(m.echeance_bilan, auj)))}
            </p>
            {m.bilan.clone().map(|b| view! { <p>{b}</p> })}
            {move || (a_gestes && agit.get()).then(|| view! {
                <ZoneTexte id=format!("sd-mg-{id}") libelle="Bilan (pour réaliser) ou motif (pour abandonner)" valeur=contenu/>
                <div class="dis-actions">
                    {gestes.clone().into_iter().map(|(code, libelle)| {
                        view! { <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(code))>{libelle}</Bouton> }
                    }).collect_view()}
                </div>
            })}
        </li>
    }
}

/// Planifier un entretien de suivi à l'agenda (DIS-234).
#[component]
fn Entretien(suivi: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lieu = RwSignal::new(String::new());
    let planifier = move |_| {
        let (Ok(j), Ok(d), Ok(f)) = (
            jour.get_untracked().parse::<chrono::NaiveDate>(),
            chrono::NaiveTime::parse_from_str(&debut.get_untracked(), "%H:%M"),
            chrono::NaiveTime::parse_from_str(&fin.get_untracked(), "%H:%M"),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez le jour et les heures.".into()));
            return;
        };
        let l = lieu.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client()
                .discipline_planifier_entretien(
                    suivi,
                    j,
                    d,
                    f,
                    (!l.is_empty()).then_some(l.as_str()),
                )
                .await
                .map(|_| "Entretien inscrit à l'agenda ; l'équipe est prévenue.".to_string())
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="sd-entretien">
            <h2 id="sd-entretien" class="vs-section-titre">"Planifier un entretien"</h2>
            <ChampTexte id="sd-ent-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
            <ChampTexte id="sd-ent-debut" libelle="Début" valeur=debut genre="time" requis=true/>
            <ChampTexte id="sd-ent-fin" libelle="Fin" valeur=fin genre="time" requis=true/>
            <ChampTexte id="sd-ent-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(planifier)>"Inscrire à l'agenda"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Cloture(suivi: Uuid, ecriture: Ecriture) -> impl IntoView {
    let bilan = RwSignal::new(String::new());
    let confirmation = RwSignal::new(false);
    let clore = move |confirme: bool| match corps_bilan(&bilan.get_untracked()) {
        Ok(corps) if confirme => ecriture.lancer(async move {
            session::client()
                .discipline_clore_suivi(suivi, &corps.bilan)
                .await
                .map(|_| "Suivi clos.".to_string())
        }),
        Ok(_) => confirmation.set(true),
        Err(m) => ecriture.erreur.set(Some(m)),
    };
    view! {
        <section class="ra-section" aria-labelledby="sd-cloture">
            <h2 id="sd-cloture" class="vs-section-titre">"Clore le suivi"</h2>
            <p class="texte-attenue">"Le bilan est obligatoire. Un suivi clos ne reçoit plus d'entrée."</p>
            <ZoneTexte id="sd-bilan" libelle="Bilan du suivi" valeur=bilan requis=true/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| clore(false))>"Clore le suivi"</Bouton>
            </div>
            <Confirmation ouvert=confirmation id="sd-clore".to_string() titre="Clore le suivi ?".to_string()
                message="Un suivi clos ne reçoit plus d'entrée.".to_string()
                libelle_confirmer="Clore" libelle_annuler="Retour" danger=true
                on_confirmer=Callback::new(move |_| clore(true))/>
        </section>
    }
}

// ═══════════════════════════ Vue famille et élève ═══════════════════════════

/// Suivis éducatifs d'un élève tels que la famille ou l'élève a le droit de les lire (le serveur filtre).
#[component]
pub fn SuivisFamille(eleve_id: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().discipline_suivis_famille(eleve_id).await
    });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement du suivi éducatif…"/> }.into_any(),
            // Élève sans le réglage : le serveur refuse, la section ne s'affiche pas.
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <h3>"Suivi éducatif"</h3>
                {l.into_iter().map(|s| view! { <CarteSuiviFamille s=s/> }).collect_view()}
            }.into_any(),
        }}
    }
}

#[component]
fn CarteSuiviFamille(s: SuiviFamilleDto) -> impl IntoView {
    view! {
        <article class="dis-personne">
            <p>
                <strong>{libelle_motif_suivi(&s.motif)}</strong>
                {format!(" · ouvert le {}", date_heure_paris(s.ouvert_le))}" "
                <Badge libelle=if s.en_cours { "En cours" } else { "Clos" } ton=if s.en_cours { TonEtat::Info } else { TonEtat::Neutre }/>
            </p>
            <p class="texte-attenue">{format!("Référent : {}", s.referent_nom.clone().unwrap_or_else(|| "non renseigné".to_string()))}</p>
            <ul class="dis-personnes">
                {s.entrees.into_iter().map(|e| view! {
                    <li class="dis-personne">
                        <p><strong>{libelle_nature_entree(&e.nature)}</strong>" · "{date_longue(e.tenue_le)}</p>
                        <p>{e.texte.clone()}</p>
                        {est_engagement_famille(&e.nature).then(|| view! {
                            <p class="texte-attenue">
                                {match e.signe_eleve_le { Some(d) => format!("Signé par l'élève le {}", date_longue(d)), None => "Pas encore signé par l'élève".to_string() }}
                                " · "
                                {match e.signe_representant_le { Some(d) => format!("signé par un représentant légal le {}", date_longue(d)), None => "pas encore signé par un représentant légal".to_string() }}
                            </p>
                        })}
                    </li>
                }).collect_view()}
            </ul>
        </article>
    }
}
