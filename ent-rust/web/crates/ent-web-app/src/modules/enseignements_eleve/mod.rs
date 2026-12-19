//! Enseignements suivis (socle 5, lot S5) : `/web/eleves/:id/enseignements` (ce que suit un élève : choix en attente,
//! enseignements suivis, historique ; ajout, sortie, décision d'admission) et `/web/referentiel/enseignements-controle`
//! (incohérences entre enseignements suivis et groupes, reprise des options). Routes
//! `/structure/eleves/{id}/enseignements*`, `/structure/enseignements/{id}/*` et `/structure/enseignements-*`
//! d'`ent-api` : périmètre de lecture (D-022), droits d'écriture (`referentiel.gerer`), règles de choix (écarts
//! bloquants ou non), capacité et admission sur avis sont décidés par le serveur ; le motif d'un enseignement n'est
//! communiqué qu'aux gestionnaires.

pub mod modele;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_types::structure_enseignements::{
    EnseignementEleveDto, HistoEnseignementDto, ResultatModificationDto,
};
use ent_types::structure_offre::OffreDto;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::modules::eleves::modele::designation;
use crate::modules::matieres_offre::modele::libelle_modalite;
use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use modele::{
    a_un_bloquant, capacite_en_cause, composer_ajout, composer_decision, composer_sortie,
    compter_incoherences, date_courte, en_attente, libelle_avis, libelle_dates, libelle_etat,
    libelle_fin, libelle_sortie, libelle_source, offres_ajoutables, options_offres,
    phrases_violations, quittable, resume_enseignements, ton_etat, trier, ErreurChamp, AVIS,
    FINS_MANUELLES,
};

pub const ADRESSE_CONTROLE: &str = "/web/referentiel/enseignements-controle";

fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

fn fermer_apres_succes(ouvert: RwSignal<bool>, envoye: RwSignal<bool>, ecriture: Ecriture) {
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
}

fn options_annees(annees: &[AnneeStatutDto]) -> (String, Vec<(String, String)>) {
    let defaut = annees
        .iter()
        .find(|a| a.courante)
        .or_else(|| annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default();
    let options = annees
        .iter()
        .map(|a| {
            let suffixe = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{}", a.libelle, suffixe))
        })
        .collect();
    (defaut, options)
}

#[component]
pub fn PageEnseignementsEleve() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let fiche = LocalResource::new(move || {
        let id = id.get();
        async move {
            match id {
                Some(id) => session::client().eleve_fiche(id).await.ok(),
                None => None,
            }
        }
    });
    let nom = move || {
        fiche
            .get()
            .flatten()
            .map(|f| designation(&f.prenom, &f.nom))
            .unwrap_or_else(|| "Élève".to_string())
    };
    view! {
        <Title text="Enseignements suivis"/>
        <header class="ra-entete">
            <p><a href=move || id.get().map(|i| format!("{}/{i}", navigation::ELEVES)).unwrap_or_else(|| navigation::ELEVES.to_string())>
                "← Fiche de l'élève"
            </a></p>
            <h1>"Enseignements suivis"</h1>
            <p class="texte-attenue">{nom}</p>
        </header>
        {move || match (id.get(), annees.get()) {
            (None, _) => view! {
                <EtatVide titre="Élève introuvable" message="L'adresse ne désigne aucun élève."/>
            }.into_any(),
            (_, None) => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            (_, Some(Err(e))) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            (_, Some(Ok(l))) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée."/>
            }.into_any(),
            (Some(eleve), Some(Ok(l))) => view! { <EnseignementsAnnee eleve=eleve annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn EnseignementsAnnee(eleve: Uuid, annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let (defaut, options) = options_annees(&annees);
    let annee = RwSignal::new(defaut);
    let actifs = RwSignal::new(false);
    let ressource = LocalResource::new(move || {
        let a = annee.get().parse::<Uuid>().ok();
        let act = actifs.get();
        async move { session::client().enseignements_eleve(eleve, a, act).await }
    });
    let controle = LocalResource::new(move || {
        let a = annee.get().parse::<Uuid>().ok();
        let _ = ressource.get();
        async move {
            match a {
                Some(a) => Some(
                    session::client()
                        .controle_enseignements_eleve(eleve, a)
                        .await,
                ),
                None => None,
            }
        }
    });
    let offres = LocalResource::new(move || {
        let a = annee.get().parse::<Uuid>().ok();
        async move { session::client().offres_structure(a).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ressource.refetch()));
    let cible = RwSignal::new(None::<EnseignementEleveDto>);
    let (ajout, sortie, decision, histo) = (
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    let gerer = peut_gerer();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="ra-formulaire mo-filtres">
            <Selection id="en-annee" libelle="Année scolaire" valeur=annee options=options/>
            <Case id="en-actifs" libelle="Seulement les enseignements suivis ou en attente" coche=actifs/>
        </div>
        {move || match controle.get().flatten() {
            Some(Ok(v)) if !v.is_empty() => {
                let lignes = phrases_violations(&v);
                Some(view! {
                    <Alerte niveau=Niveau::Avertissement titre="Contrôle des règles de choix".to_string()>
                        <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                    </Alerte>
                })
            }
            _ => None,
        }}
        {move || gerer.get().then(|| view! {
            <div class="ra-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| ajout.set(true))>"Ajouter un enseignement"</Bouton>
            </div>
        })}
        {move || match ressource.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des enseignements…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun enseignement" message="Cet élève ne suit aucun enseignement à choix cette année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let l = trier(l);
                let resume = resume_enseignements(&l);
                view! {
                    <p class="texte-attenue" role="status">{resume}</p>
                    <TableauEnseignements enseignements=l cible=cible decision=decision sortie=sortie histo=histo/>
                }.into_any()
            }
        }}
        {move || gerer.get().then(|| view! {
            <DialogueAjout ouvert=ajout eleve=eleve annee=annee offres=offres liste=ressource ecriture=ecriture/>
            <DialogueSortie ouvert=sortie cible=cible ecriture=ecriture eleve=eleve/>
            <DialogueDecision ouvert=decision cible=cible ecriture=ecriture/>
        })}
        <DialogueHistorique ouvert=histo cible=cible/>
    }
}

#[component]
fn TableauEnseignements(
    enseignements: Vec<EnseignementEleveDto>,
    cible: RwSignal<Option<EnseignementEleveDto>>,
    decision: RwSignal<bool>,
    sortie: RwSignal<bool>,
    histo: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Enseignements de l'élève"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Enseignement"</th>
                        <th scope="col">"Modalité"</th>
                        <th scope="col">"État"</th>
                        <th scope="col">"Dates"</th>
                        <th scope="col">"Détail"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {enseignements.into_iter().map(|e| {
                        let attente = en_attente(&e);
                        let peut_quitter = quittable(&e);
                        let nom = format!("{} {}", e.offre_code, e.offre_libelle);
                        let (e1, e2, e3) = (e.clone(), e.clone(), e.clone());
                        let (l1, l2, l3) = (
                            format!("Décider pour {nom}"),
                            format!("Quitter {nom}"),
                            format!("Historique de {nom}"),
                        );
                        let mut details: Vec<String> = Vec::new();
                        if let Some(a) = e.avis.as_deref() {
                            details.push(format!("Avis {}", libelle_avis(a).to_lowercase()));
                        }
                        if let Some(s) = libelle_sortie(&e) {
                            details.push(s);
                        }
                        details.push(libelle_source(&e.source).to_string());
                        view! {
                            <tr>
                                <th scope="row">{format!("{} — {}", e.offre_code, e.offre_libelle)}</th>
                                <td>{libelle_modalite(&e.modalite)}</td>
                                <td><Badge libelle=libelle_etat(&e.etat) ton=ton_etat(&e.etat)/></td>
                                <td>{libelle_dates(&e)}</td>
                                <td class="texte-attenue">{details.join(" · ")}</td>
                                <td>
                                    {move || gerer.get().then(|| {
                                        let (e1, e2, l1, l2) = (e1.clone(), e2.clone(), l1.clone(), l2.clone());
                                        view! {
                                            {attente.then(|| view! {
                                                <Bouton variante=Variante::Secondaire libelle_accessible=l1
                                                    on_click=Callback::new(move |_| { cible.set(Some(e1.clone())); decision.set(true); })>"Décider"</Bouton>
                                            })}
                                            {peut_quitter.then(|| view! {
                                                <Bouton variante=Variante::Discret libelle_accessible=l2
                                                    on_click=Callback::new(move |_| { cible.set(Some(e2.clone())); sortie.set(true); })>"Quitter"</Bouton>
                                            })}
                                        }
                                    })}
                                    <Bouton variante=Variante::Discret libelle_accessible=l3
                                        on_click=Callback::new(move |_| { cible.set(Some(e3.clone())); histo.set(true); })>"Historique"</Bouton>
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

/// Ajout en deux temps : aperçu (les écarts aux règles, rien n'est écrit), puis enregistrement. Un écart bloquant
/// empêche d'enregistrer ; seule la capacité atteinte peut être dépassée, sur demande expresse (tracée au journal).
#[component]
#[allow(clippy::too_many_arguments)]
fn DialogueAjout(
    ouvert: RwSignal<bool>,
    eleve: Uuid,
    annee: RwSignal<String>,
    offres: LocalResource<Result<Vec<OffreDto>, ent_web_api::ApiError>>,
    liste: LocalResource<Result<Vec<EnseignementEleveDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (offre, effet) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let forcer = RwSignal::new(false);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let apercu = RwSignal::new(None::<ResultatModificationDto>);
    let verification = RwSignal::new(false);
    let echec = RwSignal::new(None::<String>);
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    let lire = move |apercu: bool| {
        let a = annee.get_untracked().parse::<Uuid>().ok();
        match a {
            Some(a) => composer_ajout(
                a,
                &offre.get_untracked(),
                &effet.get_untracked(),
                forcer.get_untracked(),
                apercu,
            ),
            None => Err(vec![("ea-offre", "Choisissez une année.".to_string())]),
        }
    };
    Effect::new(move |_| {
        let _ = (offre.get(), effet.get(), forcer.get(), annee.get());
        apercu.set(None);
        echec.set(None);
    });
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            offre.set(String::new());
            effet.set(String::new());
            forcer.set(false);
            erreurs.set(Vec::new());
        }
    });
    let voir = move |_| match lire(true) {
        Err(e) => erreurs.set(e),
        Ok(corps) => {
            erreurs.set(Vec::new());
            echec.set(None);
            verification.set(true);
            spawn_local(async move {
                match session::client()
                    .modifier_enseignements_eleve(eleve, &corps)
                    .await
                {
                    // Ignoré si la saisie a changé ou la boîte a été fermée pendant l'appel.
                    Ok(r) if ouvert.get_untracked() && lire(true).ok().as_ref() == Some(&corps) => {
                        apercu.set(Some(r))
                    }
                    Ok(_) => {}
                    Err(e) => echec.set(Some(message_echec(e))),
                }
                verification.set(false);
            });
        }
    };
    let enregistrer = move |_| {
        if apercu.get_untracked().is_none() {
            return;
        }
        match lire(false) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client()
                        .modifier_enseignements_eleve(eleve, &corps)
                        .await?;
                    Ok("Enseignement ajouté.".to_string())
                });
            }
        }
    };
    let options = move || {
        let deja = liste.get().and_then(|r| r.ok()).unwrap_or_default();
        let toutes = offres.get().and_then(|r| r.ok()).unwrap_or_default();
        options_offres(&offres_ajoutables(&toutes, &deja))
    };
    let bloque = Signal::derive(move || {
        apercu
            .get()
            .is_none_or(|r| a_un_bloquant(&r.violations) && !forcer.get())
    });
    view! {
        <Dialogue ouvert=ouvert titre="Ajouter un enseignement" id="dlg-enseignement-ajout">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                {move || view! {
                    <Selection id="ea-offre" libelle="Enseignement" valeur=offre options=options() requis=true erreur=erreur_de(erreurs, "ea-offre")
                        aide="Les enseignements fermés ou déjà suivis ne sont pas proposés."/>
                }}
                <ChampTexte id="ea-effet" libelle="Date d'effet (facultative)" valeur=effet genre="date" erreur=erreur_de(erreurs, "ea-effet")
                    aide="Sans date, l'enseignement commence aujourd'hui (ou reste en attente s'il demande une admission)."/>
                {move || {
                    let a = apercu.get();
                    (forcer.get() || a.as_ref().is_some_and(|r| capacite_en_cause(&r.violations))).then(|| view! {
                        <Case id="ea-forcer" libelle="Dépasser la capacité atteinte (tracé au journal)" coche=forcer/>
                    })
                }}
                {move || echec.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                {move || apercu.get().map(|r| {
                    let lignes = phrases_violations(&r.violations);
                    if lignes.is_empty() {
                        view! { <Alerte niveau=Niveau::Info titre="Aucun écart aux règles de choix.".to_string()/> }.into_any()
                    } else {
                        let niveau = if a_un_bloquant(&r.violations) { Niveau::Erreur } else { Niveau::Avertissement };
                        view! {
                            <Alerte niveau=niveau titre="Écarts aux règles de choix".to_string()>
                                <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                            </Alerte>
                        }.into_any()
                    }
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Secondaire en_cours=verification on_click=Callback::new(voir)>"Vérifier les règles"</Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer) desactive=bloque>"Ajouter"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueSortie(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<EnseignementEleveDto>>,
    ecriture: Ecriture,
    eleve: Uuid,
) -> impl IntoView {
    let (fin, motif, effet) = (
        RwSignal::new("changement_en_cours_annee".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            fin.set("changement_en_cours_annee".into());
            motif.set(String::new());
            effet.set(String::new());
            erreurs.set(Vec::new());
        }
    });
    let valider = move |_| {
        let Some(e) = cible.get_untracked() else {
            return;
        };
        match composer_sortie(
            &e,
            &fin.get_untracked(),
            &motif.get_untracked(),
            &effet.get_untracked(),
            false,
        ) {
            Err(x) => erreurs.set(x),
            Ok(corps) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client()
                        .modifier_enseignements_eleve(eleve, &corps)
                        .await?;
                    Ok("Enseignement quitté : il reste dans l'historique.".to_string())
                });
            }
        }
    };
    let natures: Vec<(String, String)> = FINS_MANUELLES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <Dialogue ouvert=ouvert titre="Quitter un enseignement" id="dlg-enseignement-sortie">
            <p>{move || cible.get().map(|e| format!("{} — {}", e.offre_code, e.offre_libelle)).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <Selection id="sq-fin" libelle="Nature de la sortie" valeur=fin options=natures requis=true erreur=erreur_de(erreurs, "sq-fin")/>
                <ChampTexte id="sq-effet" libelle="Dernier jour suivi (facultatif)" valeur=effet genre="date" erreur=erreur_de(erreurs, "sq-effet")
                    aide="Sans date, le dernier jour suivi est aujourd'hui."/>
                <ZoneTexte id="sq-motif" libelle="Motif" valeur=motif requis=true erreur=erreur_de(erreurs, "sq-motif")
                    aide="300 caractères au plus. L'enseignement quitté garde sa nature et ses dates."/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Quitter l'enseignement"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Décision d'admission (sur avis, test ou dossier) : accepter ou refuser un choix en attente.
#[component]
fn DialogueDecision(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<EnseignementEleveDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (avis, effet, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let forcer = RwSignal::new(false);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if ouvert.get() {
            avis.set(
                cible
                    .get_untracked()
                    .and_then(|e| e.avis)
                    .unwrap_or_default(),
            );
        } else {
            envoye.set(false);
            effet.set(String::new());
            motif.set(String::new());
            forcer.set(false);
            erreurs.set(Vec::new());
        }
    });
    let decider = move |accepter: bool| {
        let Some(e) = cible.get_untracked() else {
            return;
        };
        match composer_decision(
            accepter,
            &avis.get_untracked(),
            &effet.get_untracked(),
            &motif.get_untracked(),
            forcer.get_untracked(),
        ) {
            Err(x) => erreurs.set(x),
            Ok(corps) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client().decider_enseignement(e.id, &corps).await?;
                    Ok(if accepter {
                        "Enseignement accepté."
                    } else {
                        "Enseignement refusé."
                    }
                    .to_string())
                });
            }
        }
    };
    let mut avis_options = vec![(String::new(), "Aucun avis".to_string())];
    avis_options.extend(AVIS.iter().map(|(c, l)| (c.to_string(), l.to_string())));
    view! {
        <Dialogue ouvert=ouvert titre="Décider d'un choix en attente" id="dlg-enseignement-decision">
            <p>{move || cible.get().map(|e| format!("{} — {}", e.offre_code, e.offre_libelle)).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <Selection id="de-avis" libelle="Avis rendu" valeur=avis options=avis_options erreur=erreur_de(erreurs, "de-avis")
                    aide="Accepter un enseignement sur avis, test ou dossier exige un avis favorable (le serveur le vérifie)."/>
                <ChampTexte id="de-effet" libelle="Date d'effet (facultative)" valeur=effet genre="date" erreur=erreur_de(erreurs, "de-effet")/>
                <ZoneTexte id="de-motif" libelle="Motif (facultatif)" valeur=motif erreur=erreur_de(erreurs, "de-motif")/>
                <Case id="de-forcer" libelle="Dépasser la capacité si elle est atteinte (tracé au journal)" coche=forcer/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(true))>"Accepter"</Bouton>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueHistorique(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<EnseignementEleveDto>>,
) -> impl IntoView {
    let historique = LocalResource::new(move || {
        let c = cible.get();
        let o = ouvert.get();
        async move {
            match (o, c) {
                (true, Some(c)) => Some(session::client().historique_enseignement(c.id).await),
                _ => None,
            }
        }
    });
    view! {
        <Dialogue ouvert=ouvert titre="Historique de l'enseignement" id="dlg-enseignement-historique">
            <p>{move || cible.get().map(|e| format!("{} — {}", e.offre_code, e.offre_libelle)).unwrap_or_default()}</p>
            {move || match historique.get().flatten() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun changement" message="Aucun changement d'état n'est enregistré."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|h: HistoEnseignementDto| {
                            let de = h.de_etat.as_deref().map(|d| format!("{} → ", libelle_etat(d))).unwrap_or_default();
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__titre">{format!("{} — {}{}", h.le.format("%d/%m/%Y %H:%M"), de, libelle_etat(&h.vers_etat))}</span>
                                    <span class="texte-attenue">
                                        {h.effet_le.map(|d| format!(" · effet le {}", date_courte(d)))}
                                        {h.fin_nature.as_deref().map(|f| format!(" · {}", libelle_fin(f)))}
                                        {h.motif.clone().filter(|m| !m.trim().is_empty()).map(|m| format!(" · {m}"))}
                                    </span>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <div class="ra-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Contrôle de l'année : incohérences entre enseignements suivis et groupes, reprise des options.
#[component]
pub fn PageControleEnseignements() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Contrôle des enseignements"/>
        <EnTeteReferentiel
            titre="Contrôle des enseignements"
            sous_titre="Écarts entre les enseignements suivis et les groupes, reprise des options."
            courant=ADRESSE_CONTROLE
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée."/>
            }.into_any(),
            Some(Ok(l)) => view! { <ControleAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn ControleAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let (defaut, options) = options_annees(&annees);
    let annee = RwSignal::new(defaut);
    let reprise = LocalResource::new(|| async {
        session::client().comparaison_reprise_enseignements().await
    });
    let incoherences = LocalResource::new(move || {
        let a = annee.get().parse::<Uuid>().ok();
        async move {
            match a {
                Some(a) => Some(session::client().incoherences_enseignements(a).await),
                None => None,
            }
        }
    });
    let offres = LocalResource::new(move || {
        let a = annee.get().parse::<Uuid>().ok();
        async move { session::client().offres_structure(a).await }
    });
    view! {
        <section class="ra-carte" aria-label="Reprise des options">
            <h2>"Reprise des options"</h2>
            {move || match reprise.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement de la reprise…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reprise.refetch())/>
                }.into_any(),
                Some(Ok(r)) => view! {
                    <p>{format!("{} héritées, {} reprises, {} à traiter.", r.heritees, r.reprises, r.a_traiter)}</p>
                    {(r.a_traiter > 0).then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre=format!("{} cas de reprise restent à traiter à la main.", r.a_traiter)/>
                    })}
                }.into_any(),
            }}
        </section>
        <div class="ra-formulaire mo-filtres">
            <Selection id="ce-annee" libelle="Année scolaire" valeur=annee options=options/>
        </div>
        {move || match incoherences.get().flatten() {
            None => view! { <Squelette lignes=3 libelle="Chargement des incohérences…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| incoherences.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune incohérence" message="Les enseignements suivis et les groupes concordent pour cette année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let comptes = compter_incoherences(&l);
                let toutes = offres.get().and_then(|r| r.ok()).unwrap_or_default();
                let a_voir: Vec<_> = l.into_iter().take(100).collect();
                view! {
                    <ul>{comptes.into_iter().map(|(c, n)| view! { <li>{format!("{c} : {n}")}</li> }).collect_view()}</ul>
                    <div class="ra-tableau-conteneur">
                        <table class="ra-tableau">
                            <caption class="ui-sr">"Incohérences (100 premières)"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Cause"</th>
                                    <th scope="col">"Enseignement"</th>
                                    <th scope="col"><span class="ui-sr">"Élève"</span></th>
                                </tr>
                            </thead>
                            <tbody>
                                {a_voir.into_iter().map(|i| {
                                    let offre = toutes
                                        .iter()
                                        .find(|o| o.id == i.offre_id)
                                        .map(|o| format!("{} — {}", o.code, o.libelle))
                                        .unwrap_or_else(|| "Enseignement inconnu".to_string());
                                    let lien = i.eleve_id.map(|e| format!("{}/{e}/enseignements", navigation::ELEVES));
                                    view! {
                                        <tr>
                                            <td>{modele::libelle_cause(&i.cause)}</td>
                                            <td>{offre}</td>
                                            <td>{lien.map(|h| view! { <a href=h>"Voir les enseignements de l'élève"</a> })}</td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                }.into_any()
            }
        }}
    }
}
