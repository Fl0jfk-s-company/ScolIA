//! **Réglages de la restauration** (socle 40, lot R1) : points de service, horaires des services,
//! formules (forfait, réservation, ticket), calendrier des droits d'un élève et non-repas posés par
//! le secrétariat.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Services, formules, droits d'un élève | `/web/repas/reglages` | `repas.gerer` |
//!
//! Routes d'`ent-api` utilisées, inchangées : `/repas/points-service`, `/repas/services/{id}/horaires`,
//! `/repas/formules`, `/repas/non-repas`, `/eleves/{id}/repas/droits`. Aucune règle dans l'écran : le
//! serveur décide du droit, du délai de pose d'un non-repas (la fermeture vient du calendrier) et de
//! l'accès au dossier de l'élève. Les causes viennent d'une liste fermée, jamais d'un texte libre.
//! L'annulation d'un non-repas n'est pas proposée : la route a besoin d'un identifiant que le
//! calendrier des droits ne renvoie pas (à ajouter côté serveur). Logique pure : `modele.rs`.

pub mod modele;

use chrono::NaiveDate;
use ent_web_api::restauration::{ActiviteRepasDto, FormuleRepasDto, PointServiceDto};
use ent_web_api::{ApiError, FiltreListeEleves};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, OptionSegment, Segmente,
    Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

use crate::modules::restauration::modele::{libelle_kind, options_kinds};

use modele::{
    cause_de_ligne, code_activite, droits_par_jour, fenetre_droits, heure_pour_champ,
    libelle_formule, libelle_service, libelle_statut_droit, options_causes_non_repas,
    options_formules, options_services, resume_formule, ton_statut_droit, valider_formule,
    valider_horaires, valider_libelle_activite, valider_libelle_point, valider_non_repas,
    valider_recherche, ChampsFormule, JOURS_SEMAINE, MAX_RESULTATS_ELEVES,
};

/// Page « Réglages de la restauration » : `/web/repas/reglages`.
#[component]
pub fn PageReglagesRestauration() -> impl IntoView {
    let moteur = use_droits_moteur();
    let section = RwSignal::new("services".to_string());
    view! {
        <Title text="Réglages de la restauration"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Réglages de la restauration".to_string()
            sous_titre="Services, formules et droit au repas des élèves.".to_string()
        />
        {move || {
            // Tant que le moteur n'a pas répondu, rien n'est proposé ; le serveur reste juge.
            if !moteur.get().peut_gerer_repas() {
                return view! {
                    <EtatVide titre="Écran réservé"
                        message="Les réglages de la restauration sont réservés à la gestion."/>
                }.into_any();
            }
            view! {
                <Segmente nom="repas-sections" legende="Section" valeur=section
                    options=vec![
                        OptionSegment::new("services", "Services et formules"),
                        OptionSegment::new("eleve", "Droit d'un élève"),
                    ]/>
                {move || match section.get().as_str() {
                    "eleve" => view! { <SectionRegime/>
            <SectionEleve/> }.into_any(),
                    _ => view! { <SectionServices/> }.into_any(),
                }}
            }.into_any()
        }}
    }
}

// ───────────────────────────── Services, horaires, formules ─────────────────────────────

#[component]
fn SectionServices() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let activites = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().activites_repas().await }
    });
    view! {
        <PointsDeService version=version/>
        <RepasEtActivites version=version/>
        {move || match activites.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des services…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activites.refetch())/>
            }.into_any(),
            Some(Ok(acts)) if acts.is_empty() => view! {
                <EtatVide titre="Aucun service"
                    message="Aucun repas ni activité n'est défini : créez-en un ci-dessus pour pouvoir remplir la grille des élèves."/>
            }.into_any(),
            Some(Ok(acts)) => view! {
                <Horaires activites=acts.clone()/>
                <Formules activites=acts/>
            }.into_any(),
        }}
    }
}

/// Création d'un service : sans lui, ni horaires, ni formules, ni menus.
#[component]
fn PointsDeService(version: RwSignal<u32>) -> impl IntoView {
    let points = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().points_service_repas().await }
    });
    let libelle = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));

    let ajouter = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let l = match valider_libelle_point(&libelle.get_untracked()) {
            Ok(l) => l,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .poser_point_service_repas(None, &l, true)
                .await?;
            libelle.set(String::new());
            Ok(format!("Point de service « {l} » ajouté."))
        });
    });
    let basculer = move |p: PointServiceDto| {
        ecriture.lancer(async move {
            let actif = !p.actif;
            session::client()
                .poser_point_service_repas(Some(p.id), &p.libelle, actif)
                .await?;
            Ok(if actif {
                format!("« {} » réactivé.", p.libelle)
            } else {
                format!("« {} » désactivé.", p.libelle)
            })
        });
    };

    view! {
        <section class="classe-section" aria-labelledby="repas-points-titre">
            <h2 id="repas-points-titre">"Points de service"</h2>
            <p class="texte-attenue">"Les lieux où les repas sont servis (self, réfectoire…). Un point désactivé reste dans l'historique."</p>
            {move || match points.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des points de service…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| points.refetch())/>
                }.into_any(),
                Some(Ok(ps)) if ps.is_empty() => view! {
                    <p class="texte-attenue">"Aucun point de service."</p>
                }.into_any(),
                Some(Ok(ps)) => view! {
                    <ul class="ui-liste">
                        {ps.into_iter().map(|p| {
                            let courant = p.clone();
                            let bouton = if p.actif { "Désactiver" } else { "Réactiver" };
                            let etat = if p.actif { "Actif" } else { "Désactivé" };
                            let ton = if p.actif { ent_web_ui::TonEtat::Ok } else { ent_web_ui::TonEtat::Neutre };
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{p.libelle.clone()}</span>
                                        <span class="ui-liste__detail"><Badge libelle=etat ton=ton/></span>
                                        <Bouton variante=Variante::Secondaire
                                            libelle_accessible=format!("{bouton} le point de service {}", p.libelle)
                                            desactive=Signal::derive(move || ecriture.en_cours.get())
                                            on_click=Callback::new(move |_| basculer(courant.clone()))>
                                            {bouton}
                                        </Bouton>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form on:submit=move |ev| ajouter.run(ev) novalidate=true>
                <ChampTexte id="repas-point-libelle" libelle="Nouveau point de service" valeur=libelle
                    requis=true erreur=Signal::derive(move || erreur.get())/>
                <Bouton soumettre=true variante=Variante::Primaire
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Ajouter le point de service"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

/// Repas et activités de l'établissement : sans eux, aucune grille d'élève ne peut être remplie. Cette section a sa
/// propre lecture pour rester montée (et garder son message) quand la liste change.
#[component]
fn RepasEtActivites(version: RwSignal<u32>) -> impl IntoView {
    let activites = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().activites_repas().await }
    });
    let libelle = RwSignal::new(String::new());
    let kind = RwSignal::new("midi".to_string());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));

    let ajouter = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let l = match valider_libelle_activite(&libelle.get_untracked()) {
            Ok(l) => l,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        // Sans la liste, on ne peut pas choisir un code libre.
        let Some(Ok(existantes)) = activites.get_untracked() else {
            erreur.set(Some(
                "La liste n'est pas encore chargée : réessayez.".to_string(),
            ));
            return;
        };
        erreur.set(None);
        let code = code_activite(&l, &existantes);
        let k = kind.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .creer_activite_repas(&code, &l, &k)
                .await?;
            libelle.set(String::new());
            Ok(format!("« {l} » ajouté."))
        });
    });

    view! {
        <section class="classe-section" aria-labelledby="repas-activites-titre">
            <h2 id="repas-activites-titre">"Repas et activités"</h2>
            <p class="texte-attenue">"Ce qu'un élève peut suivre chaque jour : repas du midi ou du soir, étude, garderie… Sa grille se remplit ensuite depuis sa fiche."</p>
            {move || match activites.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des repas et activités…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activites.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucun repas ni activité pour l'instant."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|a| {
                            let detail = if a.actif {
                                libelle_kind(&a.kind).to_string()
                            } else {
                                format!("{} · désactivé", libelle_kind(&a.kind))
                            };
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{a.libelle}</span>
                                        <span class="ui-liste__detail">{detail}</span>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form on:submit=move |ev| ajouter.run(ev) novalidate=true>
                <ChampTexte id="repas-activite-libelle" libelle="Nom" valeur=libelle requis=true
                    erreur=Signal::derive(move || erreur.get())/>
                <Selection id="repas-activite-kind" libelle="Nature" valeur=kind options=options_kinds()/>
                <Bouton soumettre=true variante=Variante::Primaire
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Ajouter"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Horaires(activites: Vec<ActiviteRepasDto>) -> impl IntoView {
    let options = options_services(&activites);
    let service = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let jours: Vec<RwSignal<bool>> = JOURS_SEMAINE
        .iter()
        .map(|(c, _)| RwSignal::new(matches!(*c, "lun" | "mar" | "jeu" | "ven")))
        .collect();
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let jours_cases = jours.clone();
    let noms = StoredValue::new(activites);

    let envoyer = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(id) = Uuid::parse_str(service.get_untracked().trim()) else {
            erreur.set(Some("Choisissez un service.".to_string()));
            return;
        };
        let mut j = [false; 7];
        for (i, s) in jours.iter().enumerate() {
            j[i] = s.get_untracked();
        }
        let saisie = match valider_horaires(&debut.get_untracked(), &fin.get_untracked(), j) {
            Ok(s) => s,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        let nom = noms.with_value(|a| libelle_service(id, a));
        ecriture.lancer(async move {
            session::client()
                .poser_horaires_service_repas(id, &saisie)
                .await?;
            Ok(format!("Horaires de « {nom} » enregistrés."))
        });
    });

    view! {
        <section class="classe-section" aria-labelledby="repas-horaires-titre">
            <h2 id="repas-horaires-titre">"Horaires d'un service"</h2>
            <Alerte niveau=Niveau::Info
                titre="Les horaires actuels ne sont pas affichés : l'enregistrement remplace les horaires et les jours d'ouverture du service choisi."/>
            <form on:submit=move |ev| envoyer.run(ev) novalidate=true>
                <Selection id="repas-horaires-service" libelle="Service" valeur=service
                    requis=true erreur=Signal::derive(move || erreur.get())
                    options={
                        let mut o = vec![(String::new(), "Choisir un service".to_string())];
                        o.extend(options.clone());
                        o
                    }/>
                <ChampTexte id="repas-horaires-debut" libelle="Début" genre="time" valeur=debut
                    aide="Laisser vide avec la fin pour ne fixer aucune plage."/>
                <ChampTexte id="repas-horaires-fin" libelle="Fin" genre="time" valeur=fin/>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">"Jours d'ouverture"</legend>
                    {JOURS_SEMAINE.iter().zip(jours_cases).map(|((c, l), s)| view! {
                        <Case id=format!("repas-jour-{c}") libelle=*l coche=s/>
                    }).collect_view()}
                </fieldset>
                <Bouton soumettre=true variante=Variante::Primaire
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer les horaires"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn Formules(activites: Vec<ActiviteRepasDto>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let formules = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().formules_repas().await }
    });
    let options = options_services(&activites);
    let noms = StoredValue::new(activites);

    let service = RwSignal::new(String::new());
    let code = RwSignal::new("forfait".to_string());
    let dp = RwSignal::new(true);
    let internes = RwSignal::new(true);
    let externes = RwSignal::new(false);
    let commensaux = RwSignal::new(false);
    let heure_reservation = RwSignal::new(String::new());
    let veille = RwSignal::new(false);
    let heure_annulation = RwSignal::new(String::new());
    let annulation_forfait = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));

    let modifier = move |f: FormuleRepasDto| {
        service.set(f.activite_id.to_string());
        code.set(f.code.clone());
        dp.set(f.ouverte_dp);
        internes.set(f.ouverte_internes);
        externes.set(f.ouverte_externes);
        commensaux.set(f.ouverte_commensaux);
        heure_reservation.set(heure_pour_champ(f.heure_limite_reservation.as_deref()));
        veille.set(f.veille);
        heure_annulation.set(heure_pour_champ(f.heure_limite_annulation.as_deref()));
        annulation_forfait.set(f.annulation_forfait_permise);
        erreur.set(None);
    };

    let envoyer = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let champs = ChampsFormule {
            service: service.get_untracked(),
            code: code.get_untracked(),
            dp: dp.get_untracked(),
            internes: internes.get_untracked(),
            externes: externes.get_untracked(),
            commensaux: commensaux.get_untracked(),
            heure_reservation: heure_reservation.get_untracked(),
            veille: veille.get_untracked(),
            heure_annulation: heure_annulation.get_untracked(),
            annulation_forfait: annulation_forfait.get_untracked(),
        };
        let saisie = match valider_formule(&champs) {
            Ok(s) => s,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        let nom = noms.with_value(|a| libelle_service(saisie.activite_id, a));
        let formule = libelle_formule(&saisie.code);
        ecriture.lancer(async move {
            session::client().poser_formule_repas(&saisie).await?;
            Ok(format!("Formule « {formule} » de « {nom} » enregistrée."))
        });
    });

    view! {
        <section class="classe-section" aria-labelledby="repas-formules-titre">
            <h2 id="repas-formules-titre">"Formules"</h2>
            <p class="texte-attenue">"Une formule par code et par service : à qui elle est ouverte et jusqu'à quelle heure on peut réserver ou annuler."</p>
            {move || match formules.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des formules…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| formules.refetch())/>
                }.into_any(),
                Some(Ok(fs)) if fs.is_empty() => view! {
                    <p class="texte-attenue">"Aucune formule définie."</p>
                }.into_any(),
                Some(Ok(fs)) => view! {
                    <ul class="ui-liste">
                        {fs.into_iter().map(|f| {
                            let titre = format!(
                                "{} — {}",
                                libelle_formule(&f.code),
                                noms.with_value(|a| libelle_service(f.activite_id, a))
                            );
                            let resume = resume_formule(&f);
                            let libelle = format!("Modifier la formule {titre}");
                            let courante = f.clone();
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{titre}</span>
                                        <span class="ui-liste__detail">{resume}</span>
                                        <Bouton variante=Variante::Secondaire libelle_accessible=libelle
                                            on_click=Callback::new(move |_| modifier(courante.clone()))>
                                            "Modifier"
                                        </Bouton>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form on:submit=move |ev| envoyer.run(ev) novalidate=true>
                <Selection id="repas-formule-service" libelle="Service" valeur=service requis=true
                    erreur=Signal::derive(move || erreur.get())
                    options={
                        let mut o = vec![(String::new(), "Choisir un service".to_string())];
                        o.extend(options.clone());
                        o
                    }/>
                <Selection id="repas-formule-code" libelle="Formule" valeur=code options=options_formules()/>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">"Ouverte à"</legend>
                    <Case id="repas-formule-dp" libelle="Demi-pensionnaires" coche=dp/>
                    <Case id="repas-formule-internes" libelle="Internes" coche=internes/>
                    <Case id="repas-formule-externes" libelle="Externes" coche=externes/>
                    <Case id="repas-formule-commensaux" libelle="Commensaux (personnel, invités)" coche=commensaux/>
                </fieldset>
                <ChampTexte id="repas-formule-reservation" libelle="Heure limite de réservation"
                    genre="time" valeur=heure_reservation aide="Vide : pas de limite."/>
                <Case id="repas-formule-veille" libelle="La réservation se clôt la veille" coche=veille/>
                <ChampTexte id="repas-formule-annulation" libelle="Heure limite d'annulation"
                    genre="time" valeur=heure_annulation aide="Vide : pas de limite."/>
                <Case id="repas-formule-annul-forfait" libelle="Annulation d'un repas du forfait permise"
                    coche=annulation_forfait/>
                <Bouton soumettre=true variante=Variante::Primaire
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Enregistrer la formule"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

// ───────────────────────────── Droit d'un élève et non-repas ─────────────────────────────

/// EQ007 : jours de repas selon le régime, confirmés en un geste par le secrétariat.
#[component]
fn SectionRegime() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let message = RwSignal::new(None::<Result<String, String>>);
    let en_cours = RwSignal::new(false);
    let ecarts = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().ecarts_regime_repas().await }
    });
    let appliquer = Callback::new(move |ids: Vec<Uuid>| {
        en_cours.set(true);
        let date = aujourdhui();
        leptos::task::spawn_local(async move {
            match session::client().appliquer_regime_repas(&ids, date).await {
                Ok(v) => {
                    let n = v["eleves"].as_u64().unwrap_or(0);
                    message.set(Some(Ok(format!(
                        "Jours de repas mis à jour pour {n} élève(s)."
                    ))));
                    version.update(|v| *v += 1);
                }
                Err(e) => message.set(Some(Err(crate::noyau::ecriture::message_echec(e)))),
            }
            en_cours.set(false);
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="repas-regime-titre">
            <h2 id="repas-regime-titre">"Jours de repas selon le régime"</h2>
            {move || message.get().map(|m| match m {
                Ok(t) => view! { <Alerte niveau=Niveau::Succes titre=t/> }.into_any(),
                Err(t) => view! { <Alerte niveau=Niveau::Erreur titre=t/> }.into_any(),
            })}
            {move || match ecarts.get() {
                None => view! { <Squelette lignes=3 libelle="Comparaison des régimes et des jours de repas…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecarts.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Tous les jours de repas vont avec le régime des élèves."</p>
                }.into_any(),
                Some(Ok(l)) => {
                    let ids: Vec<Uuid> = l.iter().filter(|e| e.situation != "atypique").map(|e| e.eleve_id).collect();
                    let nombre = ids.len();
                    view! {
                        {(nombre > 0).then(|| {
                            let ids = ids.clone();
                            view! {
                                <Bouton en_cours=Signal::derive(move || en_cours.get())
                                    on_click=Callback::new(move |_| appliquer.run(ids.clone()))>
                                    {format!("Appliquer le régime à {nombre} élève(s)")}
                                </Bouton>
                            }
                        })}
                        <ul class="ui-liste">
                            {l.into_iter().map(|e| {
                                let classe = e.classe.map(|c| format!(" ({c})")).unwrap_or_default();
                                let services = e.services.join(" et ");
                                let detail = match e.situation.as_str() {
                                    "sans_jours" => format!("Aucun jour de repas : à poser ({services})"),
                                    "a_retirer" => format!("Externe avec des jours de repas : à clore ({services})"),
                                    _ => format!("Jours choisis à la main, différents du régime ({services}) : à vérifier"),
                                };
                                view! {
                                    <li class="ui-liste__element">
                                        <div class="ui-liste__principal">
                                            <span class="ui-liste__titre">{format!("{} {}{classe}", e.prenom, e.nom)}</span>
                                            <span class="ui-liste__detail">{detail}</span>
                                        </div>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn SectionEleve() -> impl IntoView {
    let recherche = RwSignal::new(String::new());
    let erreur_recherche = RwSignal::new(None::<String>);
    let resultats = RwSignal::new(None::<Result<Vec<(Uuid, String)>, String>>);
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let en_recherche = RwSignal::new(false);

    let chercher = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = match valider_recherche(&recherche.get_untracked()) {
            Ok(q) => q,
            Err(m) => {
                erreur_recherche.set(Some(m.to_string()));
                return;
            }
        };
        erreur_recherche.set(None);
        en_recherche.set(true);
        leptos::task::spawn_local(async move {
            let filtre = FiltreListeEleves {
                q,
                statut: "actif".into(),
                limite: MAX_RESULTATS_ELEVES as u32,
                ..FiltreListeEleves::default()
            };
            let r = match session::client().eleves_liste(&filtre).await {
                Ok(l) => Ok(l
                    .eleves
                    .into_iter()
                    .take(MAX_RESULTATS_ELEVES)
                    .map(|e| {
                        let classe = e.classe.map(|c| format!(" ({c})")).unwrap_or_default();
                        (e.id, format!("{} {}{classe}", e.prenom, e.nom))
                    })
                    .collect()),
                Err(e) => Err(crate::noyau::ecriture::message_echec(e)),
            };
            resultats.set(Some(r));
            en_recherche.set(false);
        });
    });

    view! {
        <section class="classe-section" aria-labelledby="repas-eleve-titre">
            <h2 id="repas-eleve-titre">"Choisir un élève"</h2>
            <form on:submit=move |ev| chercher.run(ev) novalidate=true>
                <ChampTexte id="repas-eleve-recherche" libelle="Nom de l'élève" valeur=recherche requis=true
                    erreur=Signal::derive(move || erreur_recherche.get())
                    aide="Seuls les élèves que vous avez le droit de voir sont proposés."/>
                <Bouton soumettre=true variante=Variante::Secondaire
                    en_cours=Signal::derive(move || en_recherche.get())>
                    "Chercher"
                </Bouton>
            </form>
            {move || resultats.get().map(|r| match r {
                Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                Ok(l) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucun élève ne correspond."</p>
                }.into_any(),
                Ok(l) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|(id, nom)| {
                            let choisi = nom.clone();
                            let libelle = format!("Choisir {nom}");
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom}</span>
                                        <Bouton variante=Variante::Secondaire libelle_accessible=libelle
                                            on_click=Callback::new(move |_| eleve.set(Some((id, choisi.clone()))))>
                                            "Choisir"
                                        </Bouton>
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            })}
        </section>
        {move || eleve.get().map(|(id, nom)| view! { <FicheEleve eleve=id nom=nom/> })}
    }
}

#[component]
fn FicheEleve(eleve: Uuid, nom: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let activites = LocalResource::new(|| async { session::client().activites_repas().await });
    view! {
        <section class="classe-section" aria-labelledby="repas-fiche-titre">
            <h2 id="repas-fiche-titre">{format!("Droit au repas de {nom}")}</h2>
            {move || match activites.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| activites.refetch())/>
                }.into_any(),
                Some(Ok(acts)) => view! {
                    <CalendrierDroits eleve=eleve activites=acts.clone() version=version/>
                    <PoseNonRepas eleve=eleve activites=acts version=version/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CalendrierDroits(
    eleve: Uuid,
    activites: Vec<ActiviteRepasDto>,
    version: RwSignal<u32>,
) -> impl IntoView {
    // Le jour est lu dans le navigateur, avant la création de la ressource.
    let (du, au) = fenetre_droits(aujourdhui());
    let droits = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().droits_repas_eleve(eleve, du, au).await }
    });
    let activites = StoredValue::new(activites);
    let erreur_retablir = RwSignal::new(false);
    view! {
        <h3>{format!("Du {} au {}", date_longue(du), date_longue(au))}</h3>
        {move || erreur_retablir.get().then(|| view! {
            <Alerte niveau=Niveau::Erreur titre="Le repas n'a pas pu être rétabli (jour passé ou droit manquant)."/>
        })}
        {move || match droits.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du calendrier des droits…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| droits.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <p class="texte-attenue">"Aucun droit au repas sur cette période."</p>
            }.into_any(),
            Some(Ok(l)) => {
                let groupes = activites.with_value(|a| droits_par_jour(&l, a));
                view! {
                    <ul class="ui-liste">
                        {groupes.into_iter().map(|(jour, lignes)| view! {
                            <li class="ui-liste__element">
                                <div class="ui-liste__principal">
                                    <span class="ui-liste__titre">{date_longue(jour)}</span>
                                    {lignes.into_iter().map(|ligne| {
                                        let service = activites.with_value(|a| libelle_service(ligne.activite_id, a));
                                        let cause = cause_de_ligne(&ligne);
                                        let activite = ligne.activite_id;
                                        // Un repas retiré (hors fermeture) se rétablit d'un geste (EQ035).
                                        let retablir = (ligne.statut == "non_du"
                                            && ligne.cause.as_deref() != Some("fermeture"))
                                            .then(|| view! {
                                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte
                                                    on_click=Callback::new(move |_| {
                                                        leptos::task::spawn_local(async move {
                                                            if session::client()
                                                                .retablir_repas(eleve, activite, jour)
                                                                .await
                                                                .is_ok()
                                                            {
                                                                version.update(|v| *v += 1);
                                                            } else {
                                                                erreur_retablir.set(true);
                                                            }
                                                        });
                                                    })>
                                                    "Rétablir le repas"
                                                </Bouton>
                                            });
                                        view! {
                                            <span class="ui-liste__detail">
                                                {service}" : "
                                                <Badge libelle=libelle_statut_droit(&ligne.statut)
                                                    ton=ton_statut_droit(&ligne.statut)/>
                                                {cause.map(|c| format!(" ({c})"))}
                                                " — "{ligne.explication}
                                                {retablir}
                                            </span>
                                        }
                                    }).collect_view()}
                                </div>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}

#[component]
fn PoseNonRepas(
    eleve: Uuid,
    activites: Vec<ActiviteRepasDto>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let options = options_services(&activites);
    let service = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let cause = RwSignal::new("decision_etablissement".to_string());
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));

    let poser = Callback::new(move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let j = NaiveDate::parse_from_str(jour.get_untracked().trim(), "%Y-%m-%d").ok();
        let (e, s, j, c) = match valider_non_repas(
            Some(eleve),
            &service.get_untracked(),
            j,
            &cause.get_untracked(),
        ) {
            Ok(v) => v,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().poser_non_repas(e, s, j, &c).await?;
            Ok(format!("Non-repas posé pour le {}.", date_longue(j)))
        });
    });

    view! {
        <h3>"Poser un non-repas"</h3>
        <p class="texte-attenue">"Le repas n'est ni servi ni compté ce jour-là. La cause est une liste fermée ; la fermeture d'un service vient du calendrier de l'établissement. Le serveur limite la pose aux jours récents et proches."</p>
        <form on:submit=move |ev| poser.run(ev) novalidate=true>
            <Selection id="repas-non-repas-service" libelle="Service" valeur=service requis=true
                erreur=Signal::derive(move || erreur.get())
                options={
                    let mut o = vec![(String::new(), "Choisir un service".to_string())];
                    o.extend(options.clone());
                    o
                }/>
            <ChampTexte id="repas-non-repas-jour" libelle="Jour" genre="date" valeur=jour requis=true/>
            <Selection id="repas-non-repas-cause" libelle="Cause" valeur=cause
                options=options_causes_non_repas()/>
            <Bouton soumettre=true variante=Variante::Primaire
                en_cours=Signal::derive(move || ecriture.en_cours.get())>
                "Poser le non-repas"
            </Bouton>
        </form>
        <RetourEcriture ecriture=ecriture/>
    }
}
