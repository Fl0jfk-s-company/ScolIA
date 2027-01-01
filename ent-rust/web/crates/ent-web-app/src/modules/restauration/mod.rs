//! **Restauration** (socle 40, lots R0 et R1) : passage au self par badge, passages du jour,
//! consignes alimentaires, volumes prévus pour la cuisine.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Self, passages, consignes, volumes | `/web/restauration` | `repas.scanner` (self) ; `repas.gerer` (annulation, saisie après coup) |
//!
//! Routes d'`ent-api` utilisées, inchangées : `/repas/*`. L'écran ne calcule aucun droit ni aucune
//! règle : le serveur fixe le jour du passage (Paris), le délai d'une saisie après coup (réservée à la
//! gestion) et le masquage. Le badge n'est jamais conservé ni affiché. Logique pure : `modele.rs`.

pub mod choix_r4;
mod famille;
pub mod menus;
pub mod modele;
pub mod prevision_r3;
pub mod self_r2;
pub mod suivi_r9_r12;

pub use famille::PageRepasFamille;
pub use menus::{PageMenusCuisine, PageMenusFamille};
pub use prevision_r3::PagePrevisionRepas;
pub use self_r2::{PageBadges, PageSelf};
pub use suivi_r9_r12::{PageComptesRepas, PageGaspillage, PageHygiene};

use chrono::NaiveDate;
use ent_web_api::restauration::{
    ActiviteRepasDto, ConsignesDuJourDto, PassageRepasDto, VolumesRepasDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Statistique, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

use modele::{
    cause_a_posteriori, cause_annulation, fenetre_volumes, lecture_consignes, libelle_activite,
    libelle_cause, libelle_kind, libelle_source, nom_eleve, options_causes, options_kinds,
    passages_par_activite, ton_passage, total_prevus, valider_badge, volumes_par_jour,
};

/// Page « Restauration » : `/web/restauration`.
#[component]
pub fn PageRestauration() -> impl IntoView {
    let moteur = use_droits_moteur();
    // Le jour est posé après l'hydratation : aucune date dans le HTML rendu côté serveur.
    let jour = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| jour.set(Some(aujourdhui())));
    let version = RwSignal::new(0u32);
    view! {
        <Title text="Restauration"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Restauration".to_string()
            sous_titre="Passage au self, consignes alimentaires et repas prévus. Le jour du passage est celui d'aujourd'hui.".to_string()
        />
        {move || {
            let m = moteur.get();
            if !(m.peut_scanner_repas() || m.peut_gerer_repas()) {
                return view! {
                    <EtatVide titre="Écran réservé"
                        message="La restauration est réservée au personnel du self et à la gestion."/>
                }.into_any();
            }
            let gerer = m.peut_gerer_repas();
            view! {
                <SectionScan jour=jour version=version/>
                <SectionPassages jour=jour version=version gerer=gerer/>
                <SectionConsignes/>
                {gerer.then(|| view! { <SectionVolumes jour=jour/> })}
            }.into_any()
        }}
    }
}

// ───────────────────────────────────── Scan au self ─────────────────────────────────────

#[component]
fn SectionScan(jour: RwSignal<Option<NaiveDate>>, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let badge = RwSignal::new(String::new());
    let kind = RwSignal::new("midi".to_string());
    let cause = RwSignal::new(String::new());
    let erreur_badge = RwSignal::new(None::<String>);
    let erreur_cause = RwSignal::new(None::<String>);
    let dernier = RwSignal::new(None::<PassageRepasDto>);
    // Élève choisi par son nom (badge oublié) : le passage n'est envoyé qu'après le bouton de confirmation.
    let choisi = RwSignal::new(None::<(Uuid, String)>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let gerer = move || moteur.get().peut_gerer_repas();

    let passer = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = match valider_badge(&badge.get_untracked()) {
            Ok(b) => b,
            Err(m) => {
                erreur_badge.set(Some(m.to_string()));
                return;
            }
        };
        let c = match cause_a_posteriori(&cause.get_untracked()) {
            Ok(c) => c,
            Err(m) => {
                erreur_cause.set(Some(m.to_string()));
                return;
            }
        };
        erreur_badge.set(None);
        erreur_cause.set(None);
        let k = kind.get_untracked();
        let j = jour.get_untracked();
        // Un nouveau passage efface la carte du précédent : si ce scan échoue, la fiche (et ses consignes d'allergie) de
        // l'élève d'avant ne doit pas rester à l'écran à côté de l'erreur.
        dernier.set(None);
        ecriture.lancer(async move {
            let p = session::client()
                .scanner_badge_repas(&b, &k, j, c.as_deref())
                .await?;
            let message = format!("Passage enregistré : {}.", nom_eleve(&p));
            // Le champ est vidé aussitôt : le badge ne reste pas à l'écran.
            badge.set(String::new());
            dernier.set(Some(p));
            Ok(message)
        });
    });

    let pointer_nom = Callback::new(move |_: ()| {
        let Some((eleve, _)) = choisi.get_untracked() else {
            ecriture.manque("Choisissez un élève.");
            return;
        };
        let c = match cause_a_posteriori(&cause.get_untracked()) {
            Ok(c) => c,
            Err(m) => {
                erreur_cause.set(Some(m.to_string()));
                return;
            }
        };
        erreur_cause.set(None);
        let k = kind.get_untracked();
        let j = jour.get_untracked();
        dernier.set(None);
        ecriture.lancer(async move {
            let p = session::client()
                .pointer_repas_eleve(eleve, &k, j, c.as_deref())
                .await?;
            let message = format!("Passage enregistré : {}.", nom_eleve(&p));
            choisi.set(None);
            dernier.set(Some(p));
            Ok(message)
        });
    });

    view! {
        <section class="classe-section" aria-labelledby="repas-scan-titre">
            <h2 id="repas-scan-titre">"Passage au self"</h2>
            <form on:submit=move |ev| passer.run(ev) novalidate=true>
                <ChampTexte id="repas-badge" libelle="Badge" valeur=badge requis=true
                    aide="Présentez le badge au lecteur, ou saisissez son numéro."
                    erreur=Signal::derive(move || erreur_badge.get())/>
                <Selection id="repas-kind" libelle="Service" valeur=kind options=options_kinds()/>
                {move || gerer().then(|| view! {
                    <Selection id="repas-cause" libelle="Saisie après coup (gestion)" valeur=cause
                        aide="Laisser vide pour un passage en direct. Une saisie après coup est réservée à la gestion et limitée à quelques jours."
                        erreur=Signal::derive(move || erreur_cause.get())
                        options={
                            let mut o = vec![(String::new(), "Passage en direct".to_string())];
                            o.extend(options_causes());
                            o
                        }/>
                })}
                <Bouton soumettre=true variante=Variante::Primaire
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer le passage"
                </Bouton>
            </form>
            <h3>"Sans badge : choisir l'élève par son nom"</h3>
            <p class="texte-attenue">"Le service et la saisie après coup choisis ci-dessus s'appliquent aussi."</p>
            <RechercheEleve id="repas-eleve" libelle="Nom de l'élève"
                on_choisir=Callback::new(move |e| choisi.set(Some(e)))/>
            {move || choisi.get().map(|(_, libelle)| view! {
                <Bouton variante=Variante::Primaire
                    en_cours=Signal::derive(move || ecriture.en_cours.get())
                    on_click=pointer_nom>
                    {format!("Enregistrer le passage de {libelle}")}
                </Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
            {move || dernier.get().map(|p| {
                let consignes = p.consignes.as_ref().and_then(lecture_consignes);
                view! {
                    <div class="ui-carte">
                        <p><strong>{nom_eleve(&p)}</strong></p>
                        {consignes.map(|(niveau, message, liste)| view! {
                            <Alerte niveau=niveau titre=message/>
                            <ul>
                                {liste.into_iter().map(|(_, l)| view! { <li>{l}</li> }).collect_view()}
                            </ul>
                        })}
                    </div>
                }
            })}
        </section>
    }
}

// ───────────────────────────────────── Passages du jour ─────────────────────────────────────

#[component]
fn SectionPassages(
    jour: RwSignal<Option<NaiveDate>>,
    version: RwSignal<u32>,
    gerer: bool,
) -> impl IntoView {
    let activites = LocalResource::new(|| async { session::client().activites_repas().await });
    let passages = LocalResource::new(move || {
        let _ = version.get();
        let j = jour.get();
        async move {
            match j {
                Some(j) => session::client().passages_repas(j).await.map(Some),
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="repas-passages-titre">
            <h2 id="repas-passages-titre">"Passages du jour"</h2>
            {move || match (passages.get(), activites.get()) {
                (None, _) | (_, None) => view! { <Squelette lignes=3 libelle="Chargement des passages…"/> }.into_any(),
                (Some(Err(e)), _) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| passages.refetch())/>
                }.into_any(),
                (_, Some(Err(e))) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activites.refetch())/>
                }.into_any(),
                (Some(Ok(None)), _) => view! { <Squelette lignes=3 libelle="Chargement des passages…"/> }.into_any(),
                (Some(Ok(Some(ps))), Some(Ok(acts))) => view! {
                    <ListePassages passages=ps activites=acts version=version gerer=gerer/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListePassages(
    passages: Vec<PassageRepasDto>,
    activites: Vec<ActiviteRepasDto>,
    version: RwSignal<u32>,
    gerer: bool,
) -> impl IntoView {
    let cause = RwSignal::new("erreur_saisie".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let total = passages.len();
    let resume = passages_par_activite(&passages, &activites);
    if passages.is_empty() {
        return view! { <p class="texte-attenue">"Aucun passage enregistré aujourd'hui."</p> }
            .into_any();
    }
    let annuler = move |id: Uuid| {
        let Ok(c) = cause_annulation(&cause.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client().annuler_passage_repas(id, &c).await?;
            Ok("Passage annulé.".to_string())
        });
    };
    view! {
        <div class="ui-grille-stats">
            <Statistique libelle="Passages" valeur=Signal::derive(move || total.to_string())/>
            {resume.into_iter().map(|(l, n)| view! {
                <Statistique libelle=l valeur=Signal::derive(move || n.to_string())/>
            }).collect_view()}
        </div>
        <RetourEcriture ecriture=ecriture/>
        {gerer.then(|| view! {
            <Selection id="repas-cause-annul" libelle="Cause d'une annulation" valeur=cause
                options=options_causes()
                aide="Une annulation est un fait correctif : elle reste visible dans l'historique."/>
        })}
        <ul class="ui-liste">
            {passages.into_iter().map(|p| {
                let id = p.id;
                let ton = ton_passage(&p);
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{nom_eleve(&p)}</span>
                            <span class="ui-liste__detail">
                                {libelle_activite(p.activite_id, &activites)}" — "{libelle_source(&p.source)}
                            </span>
                            <span class="ui-liste__detail">
                                <Badge
                                    libelle=p.a_posteriori.as_deref()
                                        .map_or("En direct".to_string(), |c| format!("Après coup : {}", libelle_cause(c)))
                                    ton=ton/>
                            </span>
                            {gerer.then(|| view! {
                                <Bouton variante=Variante::Secondaire
                                    desactive=Signal::derive(move || ecriture.en_cours.get())
                                    on_click=Callback::new(move |_| annuler(id))>
                                    "Annuler ce passage"
                                </Bouton>
                            })}
                        </div>
                    </li>
                }
            }).collect_view()}
        </ul>
    }.into_any()
}

// ───────────────────────────────────── Consignes du jour ─────────────────────────────────────

#[component]
fn SectionConsignes() -> impl IntoView {
    let consignes =
        LocalResource::new(|| async { session::client().consignes_du_jour_repas().await });
    view! {
        <section class="classe-section" aria-labelledby="repas-consignes-titre">
            <h2 id="repas-consignes-titre">"Consignes alimentaires"</h2>
            {move || match consignes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des consignes…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| consignes.refetch())/>
                }.into_any(),
                Some(Ok(ConsignesDuJourDto::SanteDesactivee { message })) => view! {
                    <Alerte niveau=Niveau::Info titre=message/>
                }.into_any(),
                Some(Ok(ConsignesDuJourDto::Disponibles { eleves })) if eleves.is_empty() => view! {
                    <p class="texte-attenue">"Aucune consigne alimentaire à respecter aujourd'hui."</p>
                }.into_any(),
                Some(Ok(ConsignesDuJourDto::Disponibles { eleves })) => view! {
                    <ul class="ui-liste">
                        {eleves.into_iter().map(|e| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">
                                        {format!("{} {}", e.prenom, e.nom.to_uppercase())}
                                    </span>
                                    <span class="ui-liste__detail">{e.classe.clone().unwrap_or_default()}</span>
                                    <span class="ui-liste__detail">
                                        {e.contraintes.iter().map(|c| view! {
                                            <Badge libelle=c.libelle.clone() ton=TonEtat::Avertissement/>
                                        }).collect_view()}
                                    </span>
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

// ───────────────────────────────────── Volumes prévus ─────────────────────────────────────

#[component]
fn SectionVolumes(jour: RwSignal<Option<NaiveDate>>) -> impl IntoView {
    let volumes = LocalResource::new(move || {
        let j = jour.get();
        async move {
            match j {
                Some(j) => {
                    let (d, f) = fenetre_volumes(j);
                    session::client().volumes_repas(d, f).await.map(Some)
                }
                None => Ok(None),
            }
        }
    });
    view! {
        <section class="classe-section" aria-labelledby="repas-volumes-titre">
            <h2 id="repas-volumes-titre">"Repas prévus (cuisine)"</h2>
            {move || match volumes.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=3 libelle="Chargement des volumes…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| volumes.refetch())/>
                }.into_any(),
                Some(Ok(Some(v))) => vue_volumes(v).into_any(),
            }}
        </section>
    }
}

fn vue_volumes(v: VolumesRepasDto) -> impl IntoView {
    if v.lignes.is_empty() {
        return view! { <p class="texte-attenue">"Aucun repas prévu sur la période."</p> }
            .into_any();
    }
    let groupes = volumes_par_jour(&v.lignes);
    view! {
        <ul class="ui-liste">
            {groupes.into_iter().map(|(j, lignes)| view! {
                <li class="ui-liste__element">
                    <div class="ui-liste__principal">
                        <span class="ui-liste__titre">{date_longue(j)}</span>
                        <span class="ui-liste__detail">
                            {lignes.iter().map(|l| format!(
                                "{} : {}", libelle_kind(&l.kind), l.nb_prevus
                            )).collect::<Vec<_>>().join(" · ")}
                        </span>
                        <span class="ui-liste__detail">
                            {format!("Total : {}", total_prevus(&lignes))}
                        </span>
                    </div>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}
