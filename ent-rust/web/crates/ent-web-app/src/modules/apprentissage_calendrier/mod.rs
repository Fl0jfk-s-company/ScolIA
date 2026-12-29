//! `/web/apprentissage/calendrier` : calendrier d'alternance d'un groupe (socle 51, lot PBA6) : création, jours, publication,
//! nouvelle version, taux en centre et exceptions individuelles. Le serveur juge le droit (`apprentissage.calendrier`) et toutes
//! les règles (lieux, doublons, calendrier figé après publication, élève dans un groupe doté d'un calendrier publié).

pub mod modele;

use chrono::NaiveDate;
use ent_web_api::{ApiError, CalendrierAlternanceApi};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::apprentissage_choix::ChoixEleveApprentissage;
use crate::modules::apprentissage_contrats::options_calendriers;
use crate::modules::apprentissage_suivi::date_saisie;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    etendue, jours_en_texte, libelle_lieu, lire_jours, par_semaine, rythme_en_semaines,
    texte_semaine, texte_taux, LIEUX,
};

pub const ADRESSE_APPRENTISSAGE_CALENDRIER: &str = "/web/apprentissage/calendrier";

fn options_lieux() -> Vec<(String, String)> {
    LIEUX
        .iter()
        .map(|l| ((*l).to_string(), libelle_lieu(l).to_string()))
        .collect()
}

#[component]
pub fn PageApprentissageCalendrier() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    // Calendrier ouvert (créé ou saisi) et compteur de rechargement.
    let courant = RwSignal::new(None::<Uuid>);
    view! {
        <Title text="Calendrier d'alternance"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Calendrier d'alternance".to_string()
            sous_titre="Semaines en centre et en entreprise d'un groupe d'apprentis, versions publiées et exceptions individuelles.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! {
                <p><a href="/web/apprentissage/contrats">"Contrats d'apprentissage"</a></p>
                <Creation courant=courant/>
                <Ouvrir courant=courant/>
                <Exceptions/>
            }.into_any(),
        }}
    }
}

#[component]
fn Creation(courant: RwSignal<Option<Uuid>>) -> impl IntoView {
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let options =
        LocalResource::new(|| async { session::client().apprentissage_options_alternance().await });
    let groupe = RwSignal::new(String::new());
    let annee = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let sem_centre = RwSignal::new("1".to_string());
    let sem_ent = RwSignal::new("2".to_string());
    let depart = RwSignal::new("centre".to_string());
    let saisie = RwSignal::new(String::new());
    let proposition = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);

    // Dates proposées après l'hydratation (jamais dans le HTML rendu par le serveur).
    Effect::new(move |_| {
        if du.get_untracked().is_empty() {
            du.set(aujourdhui().to_string());
        }
    });

    let proposer = move |_| {
        let (d, f) = match (
            date_saisie(&du.get_untracked()),
            date_saisie(&au.get_untracked()),
        ) {
            (Ok(d), Ok(f)) => (d, f),
            (Err(m), _) | (_, Err(m)) => return erreur.set(Some(m)),
        };
        let (Ok(c), Ok(e)) = (
            sem_centre.get_untracked().trim().parse::<u32>(),
            sem_ent.get_untracked().trim().parse::<u32>(),
        ) else {
            return erreur.set(Some("Nombres de semaines entiers attendus.".to_string()));
        };
        // Les corrections manuelles ne sont jamais écrasées : seule une zone vide ou inchangée est remplacée.
        let actuel = saisie.get_untracked();
        if !actuel.trim().is_empty() && actuel != proposition.get_untracked() {
            return erreur.set(Some(
                "La zone des jours a été modifiée : videz-la avant de proposer un nouveau rythme."
                    .to_string(),
            ));
        }
        match rythme_en_semaines(d, f, c, e, depart.get_untracked() == "centre") {
            Ok(j) => {
                erreur.set(None);
                let t = jours_en_texte(&j);
                proposition.set(t.clone());
                saisie.set(t);
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(g), Ok(a)) = (
            Uuid::parse_str(&groupe.get_untracked()),
            Uuid::parse_str(&annee.get_untracked()),
        ) else {
            return erreur.set(Some("Choisissez l'année puis le groupe.".to_string()));
        };
        let l = libelle.get_untracked();
        if l.trim().is_empty() {
            return erreur.set(Some(
                "Le libellé du calendrier est obligatoire.".to_string(),
            ));
        }
        let jours = match lire_jours(&saisie.get_untracked()) {
            Ok(j) => j,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            let id = session::client()
                .apprentissage_creer_calendrier(g, a, l.trim(), &jours)
                .await?;
            courant.set(Some(id));
            Ok("Calendrier créé en préparation : relisez-le puis publiez-le.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cal-creer">
            <h2 id="cal-creer" class="vs-section-titre">"Créer le calendrier d'un groupe"</h2>
            <p>"Un groupe n'a qu'un calendrier par année ; il est créé en préparation, puis publié."</p>
            <form class="fgc-formulaire" on:submit=creer novalidate=true>
                {move || match options.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(_)) => view! { <p class="fgc-erreur" role="alert">"Les listes des années et des groupes n'ont pas pu être chargées."</p> }.into_any(),
                    Some(Ok(o)) => {
                        let mut annees = vec![(String::new(), "Choisir l'année".to_string())];
                        annees.extend(o.annees.iter().map(|a| (a.id.to_string(), a.libelle.clone())));
                        let groupes = StoredValue::new(o.groupes);
                        view! {
                            <Selection id="cal-a" libelle="Année scolaire" valeur=annee options=annees requis=true/>
                            {move || {
                                let choisie = annee.get();
                                let mut l = vec![(String::new(), "Choisir le groupe".to_string())];
                                l.extend(groupes.with_value(|g| {
                                    g.iter()
                                        .filter(|g| g.annee_id.to_string() == choisie)
                                        .map(|g| (g.id.to_string(), g.libelle.clone()))
                                        .collect::<Vec<_>>()
                                }));
                                view! { <Selection id="cal-g" libelle="Groupe" valeur=groupe options=l requis=true/> }
                            }}
                        }.into_any()
                    }
                }}
                <ChampTexte id="cal-l" libelle="Libellé" valeur=libelle requis=true/>
                <fieldset class="fgc-formulaire">
                    <legend>"Proposer un rythme régulier (facultatif)"</legend>
                    <ChampTexte id="cal-du" libelle="Du" valeur=du aide="AAAA-MM-JJ"/>
                    <ChampTexte id="cal-au" libelle="Au" valeur=au aide="AAAA-MM-JJ"/>
                    <ChampTexte id="cal-sc" libelle="Semaines en centre" valeur=sem_centre inputmode="numeric"/>
                    <ChampTexte id="cal-se" libelle="Semaines en entreprise" valeur=sem_ent inputmode="numeric"/>
                    <Selection id="cal-dep" libelle="Premier bloc" valeur=depart options=vec![
                        ("centre".to_string(), "En centre".to_string()),
                        ("entreprise".to_string(), "En entreprise".to_string()),
                    ]/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(proposer)>"Remplir les jours"</Bouton>
                    </div>
                </fieldset>
                <ZoneTexte id="cal-jours" libelle="Jours du calendrier" valeur=saisie requis=true
                    aide="Une ligne par jour : AAAA-MM-JJ;centre, entreprise ou congé. Corrigez librement (vacances, jours fériés)."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Créer le calendrier"</Bouton></div>
            </form>
        </section>
    }
}

#[component]
fn Ouvrir(courant: RwSignal<Option<Uuid>>) -> impl IntoView {
    let id = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let rafraichir = RwSignal::new(0u32);
    // Un calendrier créé ci-dessus s'ouvre ici.
    Effect::new(move |_| {
        if let Some(c) = courant.get() {
            id.set(c.to_string());
        }
    });
    let options = LocalResource::new(move || {
        let _ = (rafraichir.get(), courant.get());
        async { session::client().apprentissage_options_alternance().await }
    });
    let calendrier = LocalResource::new(move || {
        let _ = rafraichir.get();
        let c = courant.get();
        async move {
            match c {
                None => None,
                Some(c) => Some(session::client().apprentissage_lire_calendrier(c).await),
            }
        }
    });
    let charger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match Uuid::parse_str(&id.get_untracked()) {
            Ok(c) => {
                erreur.set(None);
                courant.set(Some(c));
                rafraichir.update(|n| *n += 1);
            }
            Err(_) => erreur.set(Some("Choisissez un calendrier.".to_string())),
        }
    };
    view! {
        <section class="fgc-section" aria-labelledby="cal-ouvrir">
            <h2 id="cal-ouvrir" class="vs-section-titre">"Consulter et publier un calendrier"</h2>
            <form class="fgc-formulaire" on:submit=charger novalidate=true>
                {move || match options.get() {
                    Some(Ok(o)) => view! { <Selection id="cal-id" libelle="Calendrier" valeur=id options=options_calendriers(&o) requis=true/> }.into_any(),
                    _ => ().into_any(),
                }}
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true>"Ouvrir"</Bouton></div>
            </form>
            {move || match calendrier.get().flatten() {
                None => ().into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux calendriers d'alternance."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rafraichir.update(|n| *n += 1))/> }.into_any(),
                Some(Ok(c)) => view! { <UnCalendrier calendrier=c courant=courant rafraichir=rafraichir/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn UnCalendrier(
    calendrier: CalendrierAlternanceApi,
    courant: RwSignal<Option<Uuid>>,
    rafraichir: RwSignal<u32>,
) -> impl IntoView {
    let cid = calendrier.id;
    let publie = calendrier.publie;
    let ecr = Ecriture::nouveau(Callback::new(move |_| rafraichir.update(|n| *n += 1)));
    let saisie = RwSignal::new(jours_en_texte(&calendrier.jours));
    let erreur = RwSignal::new(None::<String>);
    let taux = RwSignal::new(None::<String>);
    let confirmer = RwSignal::new(false);
    let semaines = par_semaine(&calendrier.jours);
    let enregistres: Vec<NaiveDate> = calendrier.jours.iter().map(|j| j.jour).collect();
    let periode = etendue(&calendrier.jours)
        .map(|(a, b)| format!("du {a} au {b}"))
        .unwrap_or_default();

    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let jours = match lire_jours(&saisie.get_untracked()) {
            Ok(j) => j,
            Err(m) => return erreur.set(Some(m)),
        };
        if let Some(j) = enregistres
            .iter()
            .find(|d| !jours.iter().any(|x| x.jour == **d))
        {
            return erreur.set(Some(format!(
                "Le {j} est déjà enregistré : effacer sa ligne ne le retire pas. Remettez-la et indiquez « congé » si le jour n'est pas travaillé."
            )));
        }
        erreur.set(None);
        ecr.lancer(async move {
            session::client()
                .apprentissage_ecrire_jours(cid, &jours)
                .await?;
            Ok("Jours enregistrés.".to_string())
        });
    };
    let voir_taux = move |_| {
        leptos::task::spawn_local(async move {
            taux.set(Some(
                match session::client().apprentissage_taux_centre(cid, None).await {
                    Ok(t) => texte_taux(t.jours_centre, t.jours_total, t.pourcent, t.sous_le_seuil),
                    Err(e) => crate::noyau::ecriture::message_echec(e),
                },
            ));
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <article class="pile carte">
            <h3>
                {calendrier.libelle}" — version "{calendrier.version}" "
                {if publie {
                    view! { <Badge libelle="Publié (figé)" ton=TonEtat::Ok/> }.into_any()
                } else {
                    view! { <Badge libelle="En préparation" ton=TonEtat::Avertissement/> }.into_any()
                }}
            </h3>
            <p>{calendrier.jours.len()}" jour(s) "{periode}"."</p>
            {if semaines.is_empty() {
                view! { <EtatVide titre="Aucun jour" message="Ce calendrier ne compte encore aucun jour."/> }.into_any()
            } else {
                view! {
                    <table class="ui-table">
                        <caption>"Lecture par semaine"</caption>
                        <thead><tr><th scope="col">"Semaine du"</th><th scope="col">"Jours"</th></tr></thead>
                        <tbody>
                            {semaines.iter().map(|s| view! {
                                <tr><th scope="row">{s.lundi.to_string()}</th><td>{texte_semaine(s)}</td></tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any()
            }}
            {if publie {
                view! {
                    <p>"Une version publiée ne change plus : pour corriger, ouvrez une nouvelle version (copie en préparation), puis publiez-la."</p>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                            ecr.lancer(async move {
                                let n = session::client().apprentissage_nouvelle_version_calendrier(cid).await?;
                                courant.set(Some(n));
                                Ok("Nouvelle version ouverte en préparation.".to_string())
                            });
                        })>"Ouvrir une nouvelle version"</Bouton>
                    </div>
                }.into_any()
            } else {
                view! {
                    <form class="fgc-formulaire" on:submit=enregistrer novalidate=true>
                        <ZoneTexte id=format!("cal-ed-{cid}") libelle="Jours (AAAA-MM-JJ;lieu)" valeur=saisie requis=true/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Enregistrer les jours"</Bouton>
                            {move || if confirmer.get() {
                                view! {
                                    <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                        confirmer.set(false);
                                        ecr.lancer(async move {
                                            session::client().apprentissage_publier_calendrier(cid).await?;
                                            Ok("Calendrier publié : l'appel et les attentes de présence le suivent.".to_string())
                                        });
                                    })>"Confirmer la publication (définitive)"</Bouton>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(false))>"Annuler"</Bouton>
                                }.into_any()
                            } else {
                                view! {
                                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer.set(true))>"Publier"</Bouton>
                                }.into_any()
                            }}
                        </div>
                    </form>
                }.into_any()
            }}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(voir_taux)>"Voir le taux en centre"</Bouton>
            </div>
            {move || taux.get().map(|t| view! { <p role="status">{t}</p> })}
        </article>
    }
}

#[component]
fn Exceptions() -> impl IntoView {
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let jour = RwSignal::new(String::new());
    let lieu = RwSignal::new("centre".to_string());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((e, _)) = eleve.get_untracked() else {
            return erreur.set(Some("Cherchez et choisissez l'élève.".to_string()));
        };
        let j = match date_saisie(&jour.get_untracked()) {
            Ok(j) => j,
            Err(m) => return erreur.set(Some(m)),
        };
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            return erreur.set(Some("Le motif est obligatoire.".to_string()));
        }
        erreur.set(None);
        let l = lieu.get_untracked();
        ecr.lancer(async move {
            session::client()
                .apprentissage_exception_calendrier(e, j, &l, m.trim())
                .await?;
            Ok("Exception enregistrée (l'ancienne reste dans le journal).".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cal-exc">
            <h2 id="cal-exc" class="vs-section-titre">"Exception pour un apprenti"</h2>
            <p>"Un jour différent du calendrier de son groupe (rattrapage, jour exceptionnel en entreprise). L'apprenti doit appartenir, ce jour-là, à un groupe doté d'un calendrier publié."</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChoixEleveApprentissage id="exc-e" choisi=eleve/>
                <ChampTexte id="exc-j" libelle="Jour" valeur=jour aide="AAAA-MM-JJ" requis=true/>
                <Selection id="exc-l" libelle="Lieu ce jour-là" valeur=lieu options=options_lieux()/>
                <ChampTexte id="exc-m" libelle="Motif" valeur=motif requis=true aide="300 caractères au plus."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire soumettre=true en_cours=ecr.en_cours>"Enregistrer l'exception"</Bouton></div>
            </form>
        </section>
    }
}
