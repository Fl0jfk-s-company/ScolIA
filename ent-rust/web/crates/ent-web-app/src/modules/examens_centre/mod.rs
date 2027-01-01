//! Examens (socle 38, EX16) : centre d'examen et tableau de bord.
//!
//! - `/web/examens/centre` (personnel, droit `examens.session_gerer`) : suivi d'une session de centre, chaîne des sujets
//!   nationaux épreuve par épreuve (réception avec coffre et deux témoins, ouverture des enveloppes, bordereau de remise des
//!   copies), purge des listes reçues après la fin de la session.
//! - `/web/examens/tableau-de-bord` (personnel) : sessions de l'année, ce qui est prêt, ce qui pose problème, indicateurs.
//!
//! Routes serveur : `ent-api/src/examens_ex16.rs`. Le serveur décide de tout (ordre des étapes, deux témoins distincts, purge
//! seulement après la session) ; l'écran ne propose que l'étape suivante et traduit les refus.

pub mod modele;

use ent_web_api::{CandidatExterne, SurveillantCentre};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};
use modele::{
    libelle_etape, libelle_probleme, ligne_reussite, lire_liste, prochaine_action, sessions_centre,
    ton_etape, trier_tableau, valider_bordereau, valider_ouverture, valider_reception,
};

/// Garde « personnel » : le serveur décide du droit ; un refus est dit à l'écran.
#[component]
fn GardePersonnel(
    titre: &'static str,
    sous_titre: &'static str,
    children: ChildrenFn,
) -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        {move || match ctx.moi.get() {
            None => view! {
                <EnTetePage titre=titre.to_string()/>
                <Squelette lignes=4 libelle="Chargement…"/>
            }.into_any(),
            Some(Err(e)) => view! {
                <EnTetePage titre=titre.to_string()/>
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/>
            }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! {
                <EnTetePage titre=titre.to_string()/>
                <AccesRefuse message="Cet écran est réservé au personnel de l'établissement."/>
            }.into_any(),
            Some(Ok(_)) => view! {
                <EnTetePage titre=titre.to_string() sous_titre=sous_titre.to_string()/>
                {children()}
            }.into_any(),
        }}
    }
}

// ── Tableau de bord ─────────────────────────────────────────────────────────────────────────────
#[component]
pub fn PageTableauBordExamens() -> impl IntoView {
    view! {
        <Title text="Tableau de bord des examens"/>
        <GardePersonnel titre="Tableau de bord des examens" sous_titre="Les sessions de l'année : ce qui est prêt et ce qui pose problème.">
            <ContenuTableauBord/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuTableauBord() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().examens_tableau_bord().await });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement du tableau de bord…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(t)) if t.lignes.is_empty() => view! {
                <EtatVide titre="Aucune session" message="Aucune session d'examens n'existe pour l'année en cours."/>
            }.into_any(),
            Some(Ok(t)) => {
                let i = t.indicateurs.clone();
                view! {
                    <section aria-labelledby="exa-tb-indic">
                        <h2 id="exa-tb-indic">"Indicateurs de l'année"</h2>
                        <ul class="jvs-liste">
                            <li class="jvs-ligne">{format!("{} session(s), dont {} prête(s)", i.sessions, i.sessions_pretes)}</li>
                            <li class="jvs-ligne">{format!("{} épreuve(s), {} candidat(s)", i.epreuves, i.candidats)}</li>
                            <li class="jvs-ligne">{format!("{} candidat(s) avec une mesure d'aménagement", i.candidats_avec_mesure)}</li>
                            <li class="jvs-ligne">{format!("{} incident(s), dont {} ouvert(s)", i.incidents, i.incidents_ouverts)}</li>
                        </ul>
                    </section>
                    {(!t.reussite.is_empty()).then(|| view! {
                        <section aria-labelledby="exa-tb-reussite">
                            <h2 id="exa-tb-reussite">"Réussite aux examens"</h2>
                            <ul class="jvs-liste">
                                {t.reussite.iter().map(|r| view! { <li class="jvs-ligne">{ligne_reussite(r)}</li> }).collect_view()}
                            </ul>
                        </section>
                    })}
                    <section aria-labelledby="exa-tb-sessions">
                        <h2 id="exa-tb-sessions">"Sessions"</h2>
                        <ul class="jvs-liste">
                            {trier_tableau(&t.lignes).into_iter().map(|l| view! {
                                <li class="jvs-ligne">
                                    <h3>{l.titre.clone()}</h3>
                                    <Badge libelle=if l.prete { "Prête" } else { "À traiter" } ton=if l.prete { TonEtat::Ok } else { TonEtat::Avertissement }/>
                                    <p>{format!("Du {} au {}", date_longue(l.du), date_longue(l.au))}</p>
                                    <p class="texte-attenue">{format!("{} épreuve(s) · {} candidat(s) dont {} avec mesure", l.epreuves, l.candidats, l.candidats_avec_mesure)}</p>
                                    <ul>{l.problemes.iter().map(|p| view! { <li>{libelle_probleme(p)}</li> }).collect_view()}</ul>
                                </li>
                            }).collect_view()}
                        </ul>
                    </section>
                }.into_any()
            }
        }}
    }
}

// ── Centre d'examen ─────────────────────────────────────────────────────────────────────────────
#[component]
pub fn PageCentreExamen() -> impl IntoView {
    view! {
        <Title text="Centre d'examen"/>
        <GardePersonnel titre="Centre d'examen" sous_titre="Sujets nationaux : réception, ouverture des enveloppes, remise des copies.">
            <ContenuCentre/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuCentre() -> impl IntoView {
    let choisie = RwSignal::new(None::<Uuid>);
    let sessions =
        LocalResource::new(|| async { session::client().examens_sessions_liste().await });
    view! {
        {move || match sessions.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des sessions…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sessions.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let centre = sessions_centre(&l);
                if centre.is_empty() {
                    view! { <EtatVide titre="Aucune session de centre" message="L'établissement n'est centre d'examen pour aucune session. Créez une session de nature « centre national » côté examens."/> }.into_any()
                } else {
                    view! {
                        <ul class="jvs-liste">
                            {centre.into_iter().map(|s| { let id = s.id; view! {
                                <li class="jvs-ligne">
                                    <h3>{s.titre.clone()}</h3>
                                    <p>{format!("Du {} au {}", date_longue(s.du), date_longue(s.au))}</p>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Suivre cette session"</Bouton>
                                </li>
                            }}).collect_view()}
                        </ul>
                        {move || choisie.get().map(|id| view! { <SuiviSession session=id/> })}
                    }.into_any()
                }
            }
        }}
    }
}

#[component]
fn SuiviSession(session: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let suivi = LocalResource::new(move || {
        version.get();
        async move { session::client().examens_centre_suivi(session).await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match suivi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du suivi…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/> }.into_any(),
            Some(Ok(s)) => view! {
                <section aria-labelledby="exa-centre-suivi">
                    <h2 id="exa-centre-suivi">{s.titre.clone()}</h2>
                    <p>{format!("{} candidat(s) extérieur(s) et {} surveillant(s) reçus de l'autorité.", s.candidats_exterieurs, s.surveillants_convoques)}</p>
                    {if s.purgee {
                        view! { <Alerte niveau=Niveau::Info titre="Les listes reçues ont été purgées après la session."/> }.into_any()
                    } else {
                        view! {
                            <Bouton variante=Variante::Danger desactive=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().examens_centre_purger(session).await
                                    .map(|p| format!("Purge faite : {} candidat(s) et {} surveillant(s) supprimés.", p.candidats, p.surveillants))
                            }))>"Purger les listes reçues (après la session)"</Bouton>
                        }.into_any()
                    }}
                    {(!s.purgee).then(|| view! { <ListesRecues session=session ecriture=ecriture version=version/> })}
                    <ul class="jvs-liste">
                        {s.epreuves.into_iter().map(|e| view! { <LigneEpreuve e=e ecriture=ecriture/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}

/// Listes de candidats et de surveillants reçues de l'autorité organisatrice (collées depuis son fichier).
#[component]
fn ListesRecues(session: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let listes = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let c = session::client();
            Ok::<_, ent_web_api::ApiError>((
                c.examens_centre_candidats(session).await?,
                c.examens_centre_surveillants(session).await?,
            ))
        }
    });
    let candidats = RwSignal::new(String::new());
    let surveillants = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Listes reçues de l'autorité"</summary>
            {move || match listes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des listes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| listes.refetch())/> }.into_any(),
                Some(Ok((c, s))) => view! {
                    <h3>{format!("Candidats extérieurs ({})", c.len())}</h3>
                    <ul>{c.into_iter().map(|x| view! { <li>{format!("{} : {} {}", x.numero, x.prenom, x.nom)}</li> }).collect_view()}</ul>
                    <h3>{format!("Surveillants convoqués ({})", s.len())}</h3>
                    <ul>{s.into_iter().map(|x| view! { <li>{format!("{} {}", x.prenom, x.nom)}</li> }).collect_view()}</ul>
                }.into_any(),
            }}
            <ZoneTexte id="exa-centre-candidats" libelle="Ajouter des candidats : numéro ; nom ; prénom (une personne par ligne)" valeur=candidats/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let l = match lire_liste(&candidats.get_untracked(), 3) {
                    Ok(l) => l,
                    Err(e) => return ecriture.erreur.set(Some(e)),
                };
                let l: Vec<CandidatExterne> = l.into_iter()
                    .map(|c| CandidatExterne { numero: c[0].clone(), nom: c[1].clone(), prenom: c[2].clone() })
                    .collect();
                ecriture.lancer(async move {
                    let n = session::client().examens_centre_candidats_recevoir(session, &l).await?;
                    Ok(format!("{n} candidat(s) ajouté(s)."))
                });
            })>"Ajouter les candidats"</Bouton>
            <ZoneTexte id="exa-centre-surveillants" libelle="Ajouter des surveillants : nom ; prénom (une personne par ligne)" valeur=surveillants/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let l = match lire_liste(&surveillants.get_untracked(), 2) {
                    Ok(l) => l,
                    Err(e) => return ecriture.erreur.set(Some(e)),
                };
                let l: Vec<SurveillantCentre> = l.into_iter()
                    .map(|c| SurveillantCentre { user_id: None, nom: c[0].clone(), prenom: c[1].clone() })
                    .collect();
                ecriture.lancer(async move {
                    let n = session::client().examens_centre_surveillants_recevoir(session, &l).await?;
                    Ok(format!("{n} surveillant(s) ajouté(s)."))
                });
            })>"Ajouter les surveillants"</Bouton>
        </details>
    }
}

/// Recherche d'un témoin parmi le personnel (`GET /personnel/search`).
#[component]
fn ChoixTemoin(
    #[prop(into)] id: String,
    #[prop(into)] libelle: String,
    choisi: RwSignal<Option<(Uuid, String)>>,
) -> impl IntoView {
    let requete = RwSignal::new(String::new());
    let resultats = RwSignal::new(Vec::<(Uuid, String)>::new());
    let erreur = RwSignal::new(None::<String>);
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = requete.get_untracked();
        if q.trim().chars().count() < 2 {
            erreur.set(Some("Saisissez au moins 2 caractères.".into()));
            return;
        }
        erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client().personnel(&q).await {
                Ok(l) => resultats.set(l.into_iter().map(|p| (p.user_id, p.label)).collect()),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    view! {
        <fieldset>
            <legend>{libelle.clone()}</legend>
            {move || match choisi.get() {
                Some((_, nom)) => view! { <p>{nom}</p> }.into_any(),
                None => view! {
                    <form on:submit=chercher novalidate=true>
                        <ChampTexte id=id.clone() libelle="Nom" valeur=requete/>
                        <Bouton soumettre=true>"Chercher"</Bouton>
                    </form>
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <ul>
                        {move || resultats.get().into_iter().map(|(u, nom)| { let n = nom.clone(); view! {
                            <li><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some((u, n.clone()))))>{nom}</Bouton></li>
                        }}).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </fieldset>
    }
}

#[component]
fn LigneEpreuve(e: ent_web_api::ChaineEpreuveDto, ecriture: Ecriture) -> impl IntoView {
    let action = prochaine_action(&e);
    let id = e.epreuve_id;
    view! {
        <li class="jvs-ligne">
            <h3>{e.libelle.clone()}</h3>
            <Badge libelle=libelle_etape(&e.etape) ton=ton_etape(&e.etape)/>
            <p>{date_heure_paris(e.debut)}</p>
            {e.recu_le.map(|d| view! { <p>{format!("Sujets reçus le {}{}", date_heure_paris(d), e.coffre.clone().map(|c| format!(" · {c}")).unwrap_or_default())}</p> })}
            {e.ouverte_le.map(|d| view! { <p>{format!("Enveloppes ouvertes le {} · scellés {}", date_heure_paris(d), if e.scelles_intacts == Some(true) { "intacts" } else { "à expliquer" })}</p> })}
            {e.observation.clone().map(|o| view! { <p class="texte-attenue">{o}</p> })}
            {e.remis_le.map(|d| view! { <p>{format!("{} copie(s) remises le {}", e.nombre_copies.unwrap_or(0), date_heure_paris(d))}</p> })}
            {action.map(|a| view! { <FormulaireEtape epreuve=id action=a ecriture=ecriture/> })}
        </li>
    }
}

#[component]
fn FormulaireEtape(epreuve: Uuid, action: &'static str, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new("08:00".to_string());
    let coffre = RwSignal::new(String::new());
    let scelles = RwSignal::new("intacts".to_string());
    let observation = RwSignal::new(String::new());
    let nombre = RwSignal::new(String::new());
    let remis_a = RwSignal::new(String::new());
    let t1 = RwSignal::new(None::<(Uuid, String)>);
    let t2 = RwSignal::new(None::<(Uuid, String)>);
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (a, b) = (
            t1.get_untracked().map(|x| x.0),
            t2.get_untracked().map(|x| x.0),
        );
        let (j, h) = (jour.get_untracked(), heure.get_untracked());
        match action {
            "reception" => match valider_reception(&j, &h, &coffre.get_untracked(), a, b) {
                Ok(r) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client()
                            .examens_centre_reception(epreuve, &r)
                            .await
                            .map(|_| "Réception enregistrée.".to_string())
                    });
                }
                Err(m) => erreur.set(Some(m)),
            },
            "ouverture" => match valider_ouverture(
                &j,
                &h,
                scelles.get_untracked() == "intacts",
                &observation.get_untracked(),
                a,
                b,
            ) {
                Ok(o) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client()
                            .examens_centre_ouverture(epreuve, &o)
                            .await
                            .map(|_| "Ouverture enregistrée.".to_string())
                    });
                }
                Err(m) => erreur.set(Some(m)),
            },
            _ => match valider_bordereau(&j, &h, &nombre.get_untracked(), &remis_a.get_untracked())
            {
                Ok(r) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client()
                            .examens_centre_bordereau(epreuve, &r)
                            .await
                            .map(|_| "Remise enregistrée.".to_string())
                    });
                }
                Err(m) => erreur.set(Some(m)),
            },
        }
    };
    let titre = match action {
        "reception" => "Enregistrer la réception des sujets",
        "ouverture" => "Enregistrer l'ouverture des enveloppes",
        _ => "Enregistrer la remise des copies",
    };
    view! {
        <form on:submit=soumettre novalidate=true>
            <h4>{titre}</h4>
            <ChampTexte id=format!("exa-c-jour-{epreuve}") libelle="Jour" valeur=jour genre="date" requis=true/>
            <ChampTexte id=format!("exa-c-heure-{epreuve}") libelle="Heure (heure de Paris)" valeur=heure genre="time" requis=true/>
            {(action == "reception").then(|| view! {
                <ChampTexte id=format!("exa-c-coffre-{epreuve}") libelle="Coffre" valeur=coffre requis=true/>
            })}
            {(action != "bordereau").then(|| view! {
                <ChoixTemoin id=format!("exa-c-t1-{epreuve}") libelle="Premier témoin" choisi=t1/>
                <ChoixTemoin id=format!("exa-c-t2-{epreuve}") libelle="Second témoin" choisi=t2/>
            })}
            {(action == "ouverture").then(|| view! {
                <Selection id=format!("exa-c-scelles-{epreuve}") libelle="Scellés" valeur=scelles
                    options=vec![("intacts".to_string(), "Intacts".to_string()), ("abimes".to_string(), "Abîmés ou à expliquer".to_string())]/>
                <ChampTexte id=format!("exa-c-obs-{epreuve}") libelle="Observation (obligatoire si les scellés ne sont pas intacts)" valeur=observation/>
            })}
            {(action == "bordereau").then(|| view! {
                <ChampTexte id=format!("exa-c-nb-{epreuve}") libelle="Nombre de copies" valeur=nombre genre="number" requis=true/>
                <ChampTexte id=format!("exa-c-remis-{epreuve}") libelle="Remises à" valeur=remis_a requis=true/>
            })}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
    }
}
