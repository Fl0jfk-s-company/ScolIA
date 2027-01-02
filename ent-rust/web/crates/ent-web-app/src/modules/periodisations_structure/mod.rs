//! Périodisations (socle 5, lot S7) : `/web/referentiel/periodisations`. Trimestres, semestres et périodes libres de
//! l'année, assignés par défaut, par niveau, MEF ou classe ; contrôle « chaque classe a une périodisation » ; réglage
//! d'une période ; archivage. Routes `/structure/periodisations*` d'`ent-api` : droits (`referentiel.lire` /
//! `referentiel.gerer`), couverture sans trou et règle de la période commencée (direction et administrateur) sont
//! jugés par le serveur, dont le refus s'affiche tel quel.

pub mod modele;

use ent_types::referentiel_admin::{AnneeStatutDto, NiveauDto};
use ent_types::structure_periodes::{PeriodeStructureDto, PeriodisationDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Confirmation, Dialogue, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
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
    composer_cibles, composer_creation, composer_modif_periode, libelle_arret, libelle_cibles,
    libelle_intervalle, libelle_kind, libelle_usage, periodes_triees, phrases_controle,
    resume_periodisations, ErreurChamp, MODELES, USAGES,
};

pub const ADRESSE: &str = "/web/referentiel/periodisations";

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
pub fn PagePeriodisations() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Périodes d'évaluation"/>
        <EnTeteReferentiel
            titre="Périodes d'évaluation"
            sous_titre="Trimestres, semestres et périodes libres, par défaut ou par niveau, MEF et classe."
            courant=ADRESSE
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : les périodes se rattachent à une année."/>
            }.into_any(),
            Some(Ok(l)) => view! { <PeriodisationsAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn PeriodisationsAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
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
    let archivees = RwSignal::new(false);
    let niveaux = LocalResource::new(|| async { session::client().niveaux().await });
    let ressource = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        let a = archivees.get();
        async move {
            match id {
                Some(id) => Some(session::client().periodisations_structure(id, a).await),
                None => None,
            }
        }
    });
    let controle = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        // Le contrôle suit les écritures : il est relu avec la liste.
        let _ = ressource.get();
        async move {
            match id {
                Some(id) => Some(session::client().controle_periodisation_structure(id).await),
                None => None,
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ressource.refetch()));
    let (creer_ouvert, modifier_ouvert, archiver_ouvert) = (
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    let periode_cible = RwSignal::new(None::<PeriodeStructureDto>);
    let archive_cible = RwSignal::new(None::<PeriodisationDto>);
    let gerer = peut_gerer();
    let lister_niveaux = move || -> Vec<NiveauDto> {
        niveaux
            .get()
            .and_then(|r| r.ok())
            .map(|v| v.into_iter().filter(|n| n.actif).collect())
            .unwrap_or_default()
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="ra-formulaire mo-filtres">
            <Selection id="pe-annee" libelle="Année scolaire" valeur=annee options=options/>
            <Case id="pe-archivees" libelle="Afficher aussi les périodisations archivées" coche=archivees/>
        </div>
        {move || match controle.get().flatten() {
            Some(Ok(c)) if !c.ok => {
                let lignes = phrases_controle(&c);
                Some(view! {
                    <Alerte niveau=Niveau::Avertissement titre="Contrôle des périodes de l'année".to_string()>
                        <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                    </Alerte>
                })
            }
            _ => None,
        }}
        {move || gerer.get().then(|| view! {
            <div class="ra-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| creer_ouvert.set(true))>
                    "Créer une périodisation"
                </Bouton>
            </div>
        })}
        {move || match ressource.get().flatten() {
            None => view! { <Squelette lignes=5 libelle="Chargement des périodisations…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune périodisation" message="Aucune périodisation n'est définie pour cette année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let resume = resume_periodisations(l.len());
                let nv = lister_niveaux();
                view! {
                    <p class="texte-attenue" role="status">{resume}</p>
                    {l.into_iter().map(|p| view! {
                        <CartePeriodisation periodisation=p niveaux=nv.clone() ecriture=ecriture
                            periode=periode_cible modifier=modifier_ouvert
                            archive=archive_cible archiver=archiver_ouvert/>
                    }).collect_view()}
                }.into_any()
            }
        }}
        {move || gerer.get().then(|| view! {
            <DialogueCreer ouvert=creer_ouvert annee=annee niveaux=Signal::derive(lister_niveaux) ecriture=ecriture/>
            <DialogueModifierPeriode ouvert=modifier_ouvert cible=periode_cible ecriture=ecriture/>
            <Confirmation ouvert=archiver_ouvert id="dlg-periodisation-archiver" titre="Archiver la périodisation"
                message="Une périodisation archivée ne s'applique plus aux nouvelles saisies. Le serveur la refuse tant que la saisie des notes s'appuie dessus."
                libelle_confirmer="Archiver" danger=true
                on_confirmer=Callback::new(move |_| {
                    if let Some(p) = archive_cible.get_untracked() {
                        ecriture.lancer(async move {
                            session::client().archiver_periodisation_structure(p.id).await?;
                            Ok("Périodisation archivée.".to_string())
                        });
                    }
                })/>
        })}
    }
}

#[component]
fn CartePeriodisation(
    periodisation: PeriodisationDto,
    niveaux: Vec<NiveauDto>,
    periode: RwSignal<Option<PeriodeStructureDto>>,
    modifier: RwSignal<bool>,
    archive: RwSignal<Option<PeriodisationDto>>,
    archiver: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let gerer = peut_gerer();
    let cibles = libelle_cibles(&periodisation, &niveaux);
    let periodes = periodes_triees(&periodisation);
    let nom = format!("{} — {}", periodisation.code, periodisation.libelle);
    let titre = nom.clone();
    let archivee = periodisation.archivee;
    let p_archive = periodisation.clone();
    let p_cibles = StoredValue::new(periodisation.clone());
    let par_defaut = RwSignal::new(periodisation.cibles.iter().any(|c| c.defaut));
    let cases: Vec<(Uuid, String, RwSignal<bool>)> = niveaux
        .iter()
        .map(|n| {
            let coche = periodisation
                .cibles
                .iter()
                .any(|c| c.niveau_id == Some(n.id));
            (n.id, n.libelle.clone(), RwSignal::new(coche))
        })
        .collect();
    let cases = StoredValue::new(cases);
    let e_archive = format!("Archiver la périodisation {}", periodisation.code);
    view! {
        <section class="ra-carte" aria-label=nom>
            <h2>{titre}</h2>
            <p class="texte-attenue">
                {libelle_usage(&periodisation.usage)}" · "{cibles}
                {archivee.then(|| view! { <Badge libelle="Archivée" ton=TonEtat::Neutre/> })}
            </p>
            <div class="ra-tableau-conteneur">
                <table class="ra-tableau">
                    <caption class="ui-sr">{format!("Périodes de {}", periodisation.code)}</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Période"</th>
                            <th scope="col">"Type"</th>
                            <th scope="col">"Dates"</th>
                            <th scope="col">"Dernier jour de saisie des notes"</th>
                            <th scope="col"><span class="ui-sr">"Actions"</span></th>
                        </tr>
                    </thead>
                    <tbody>
                        {periodes.into_iter().map(|p| {
                            let p1 = p.clone();
                            let e = format!("Régler la période {}", p.libelle);
                            view! {
                                <tr>
                                    <th scope="row">{format!("{} — {}", p.code, p.libelle)}</th>
                                    <td>{libelle_kind(&p.kind)}</td>
                                    <td>{libelle_intervalle(&p)}</td>
                                    <td>{libelle_arret(&p)}</td>
                                    <td>
                                        {move || (gerer.get() && !archivee).then(|| {
                                            let (p1, e) = (p1.clone(), e.clone());
                                            view! {
                                                <Bouton variante=Variante::Discret libelle_accessible=e
                                                    on_click=Callback::new(move |_| { periode.set(Some(p1.clone())); modifier.set(true); })>"Régler"</Bouton>
                                            }
                                        })}
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
            {move || (gerer.get() && !archivee).then(|| {
                let id = p_cibles.with_value(|p| p.id);
                view! {
                    <details>
                        <summary>"Modifier les niveaux concernés"</summary>
                        <Case id=format!("pe-cible-defaut-{id}") libelle="Par défaut (tout l'établissement)" coche=par_defaut/>
                        {cases.get_value().into_iter().map(|(n, libelle, coche)| view! {
                            <Case id=format!("pe-cible-{id}-{n}") libelle=libelle coche=coche/>
                        }).collect_view()}
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let choisis: Vec<Uuid> = cases.with_value(|c| c.iter().filter(|(_, _, x)| x.get_untracked()).map(|(n, _, _)| *n).collect());
                            let cibles = p_cibles.with_value(|p| composer_cibles(p, par_defaut.get_untracked(), &choisis));
                            ecriture.lancer(async move {
                                session::client().assigner_periodisation_structure(id, &cibles).await?;
                                Ok("Niveaux concernés enregistrés.".to_string())
                            });
                        })>"Enregistrer les niveaux"</Bouton>
                    </details>
                }
            })}
            {move || (gerer.get() && !archivee).then(|| {
                let (p, e) = (p_archive.clone(), e_archive.clone());
                view! {
                    <div class="ra-actions">
                        <Bouton variante=Variante::Discret libelle_accessible=e
                            on_click=Callback::new(move |_| { archive.set(Some(p.clone())); archiver.set(true); })>"Archiver"</Bouton>
                    </div>
                }
            })}
        </section>
    }
}

#[component]
fn DialogueCreer(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    niveaux: Signal<Vec<NiveauDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (code, libelle, modele, usage) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new("trimestres".to_string()),
        RwSignal::new("evaluation".to_string()),
    );
    let par_defaut = RwSignal::new(false);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    // Une case par niveau, créée à l'ouverture (la liste des niveaux arrive après la page).
    let cases = RwSignal::new(Vec::<(Uuid, String, RwSignal<bool>)>::new());
    Effect::new(move |_| {
        if ouvert.get() {
            cases.set(
                niveaux
                    .get_untracked()
                    .into_iter()
                    .map(|n| (n.id, n.libelle, RwSignal::new(false)))
                    .collect(),
            );
        } else {
            envoye.set(false);
            code.set(String::new());
            libelle.set(String::new());
            modele.set("trimestres".into());
            usage.set("evaluation".into());
            par_defaut.set(false);
            erreurs.set(Vec::new());
        }
    });
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    let creer = move |_| {
        let choisis: Vec<Uuid> = cases
            .get_untracked()
            .into_iter()
            .filter(|(_, _, c)| c.get_untracked())
            .map(|(id, _, _)| id)
            .collect();
        match composer_creation(
            &code.get_untracked(),
            &libelle.get_untracked(),
            &usage.get_untracked(),
            &modele.get_untracked(),
            par_defaut.get_untracked(),
            &choisis,
        ) {
            Err(e) => erreurs.set(e),
            Ok(s) => {
                erreurs.set(Vec::new());
                let Ok(a) = annee.get_untracked().parse::<Uuid>() else {
                    ecriture.manque("Choisissez l'année scolaire.");
                    return;
                };
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client()
                        .creer_periodisation_structure(a, &s)
                        .await?;
                    Ok("Périodisation créée.".to_string())
                });
            }
        }
    };
    let modeles: Vec<(String, String)> = MODELES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let usages: Vec<(String, String)> = USAGES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <Dialogue ouvert=ouvert titre="Créer une périodisation" id="dlg-periodisation-creer">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="pe-code" libelle="Code" valeur=code requis=true erreur=erreur_de(erreurs, "pe-code")/>
                <ChampTexte id="pe-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "pe-libelle")/>
                <Selection id="pe-modele" libelle="Découpage de l'année" valeur=modele options=modeles
                    aide="Les dates se règlent ensuite période par période." erreur=erreur_de(erreurs, "pe-modele")/>
                <Selection id="pe-usage" libelle="Usage" valeur=usage options=usages erreur=erreur_de(erreurs, "pe-usage")/>
                <fieldset>
                    <legend>"S'applique à"</legend>
                    <Case id="pe-defaut" libelle="Tout l'établissement (par défaut)" coche=par_defaut/>
                    {move || cases.get().into_iter().map(|(id, nom, c)| view! {
                        <Case id=format!("pe-niveau-{id}") libelle=nom coche=c/>
                    }).collect_view()}
                </fieldset>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Créer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueModifierPeriode(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<PeriodeStructureDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (libelle, debut, fin, arret, conseil) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let voisines = RwSignal::new(true);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    let info = RwSignal::new(None::<String>);
    // Préremplissage à chaque ouverture.
    Effect::new(move |_| {
        if ouvert.get() {
            if let Some(p) = cible.get_untracked() {
                libelle.set(p.libelle.clone());
                debut.set(p.date_debut.format("%Y-%m-%d").to_string());
                fin.set(p.date_fin.format("%Y-%m-%d").to_string());
                arret.set(
                    p.date_arret_notes
                        .map(|d| d.format("%Y-%m-%d").to_string())
                        .unwrap_or_default(),
                );
                conseil.set(
                    p.date_conseil
                        .map(|d| d.format("%Y-%m-%d").to_string())
                        .unwrap_or_default(),
                );
            }
            voisines.set(true);
        } else {
            envoye.set(false);
            erreurs.set(Vec::new());
            info.set(None);
        }
    });
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    let enregistrer = move |_| {
        let Some(p) = cible.get_untracked() else {
            return;
        };
        match composer_modif_periode(
            &p,
            &libelle.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
            &arret.get_untracked(),
            &conseil.get_untracked(),
            voisines.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(None) => {
                erreurs.set(Vec::new());
                info.set(Some("Rien n'a changé.".to_string()));
            }
            Ok(Some(m)) => {
                erreurs.set(Vec::new());
                info.set(None);
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client()
                        .modifier_periode_structure(p.id, &m)
                        .await?;
                    Ok("Période enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Régler une période" id="dlg-periode-modifier">
            <p>{move || cible.get().map(|p| format!("{} — {}", p.code, p.libelle)).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="pm-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "pm-libelle")/>
                <ChampTexte id="pm-debut" libelle="Début" valeur=debut genre="date" requis=true erreur=erreur_de(erreurs, "pm-debut")/>
                <ChampTexte id="pm-fin" libelle="Fin (jour inclus)" valeur=fin genre="date" requis=true erreur=erreur_de(erreurs, "pm-fin")/>
                <ChampTexte id="pm-arret" libelle="Dernier jour de saisie des notes (facultatif)" valeur=arret genre="date"
                    aide="Vide : la saisie court jusqu'à la fin de la période." erreur=erreur_de(erreurs, "pm-arret")/>
                <ChampTexte id="pm-conseil" libelle="Date du conseil de classe (facultatif)" valeur=conseil genre="date" erreur=erreur_de(erreurs, "pm-conseil")/>
                <Case id="pm-voisines" libelle="Décaler aussi la période voisine pour garder une année sans trou" coche=voisines/>
                <p class="texte-attenue">"Modifier une période déjà commencée est réservé à la direction et à l'administrateur."</p>
                {move || info.get().map(|m| view! { <Alerte niveau=Niveau::Info titre=m/> })}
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
