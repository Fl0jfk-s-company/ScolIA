//! Aménagements d'examen (socle 35, IN6) : `/web/inclusion/examens`, pour la gestion : sessions et dates limites,
//! élèves à traiter, demandes préparées, signées par la famille, déposées puis décidées. Le serveur juge.

use ent_web_api::inclusion_pilotage::{AccordeExamen, DemandeExamen, SessionExamen};
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::pilotage_modele::{libelle_statut_demande, options_examens};
use super::reunions_modele::{date_facultative, date_requise};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_longue;

#[component]
pub fn PageExamensInclusion() -> impl IntoView {
    let sessions =
        LocalResource::new(|| async { session::client().inclusion_sessions_examen().await });
    let a_faire =
        LocalResource::new(|| async { session::client().inclusion_examens_a_faire().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        sessions.refetch();
        a_faire.refetch();
    }));
    view! {
        <Title text="Aménagements d'examen"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Aménagements d'examen".to_string()
            sous_titre="Ne manquez aucune date limite : demandes, signatures, dépôts et décisions.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <h2 class="vs-section-titre">"À faire"</h2>
        {move || match a_faire.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| a_faire.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Rien à faire."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|a| view! {
                    <li class="jvs-ligne">
                        {format!("{} {} : {} ({}, {} jour(s) avant la limite)", a.prenom, a.nom,
                            if a.motif == "a_signer" { "signature de la famille attendue" } else if a.motif == "a_deposer" { "à déposer" } else { "à préparer" },
                            a.libelle, a.jours_avant_limite)}
                    </li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
        <Creer ecriture=ecriture/>
        <h2 class="vs-section-titre">"Sessions"</h2>
        {move || match sessions.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| sessions.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune session."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|s| view! { <UneSession s=s ecriture=ecriture/> }).collect_view().into_any(),
        }}
    }
}

#[component]
fn Creer(ecriture: Ecriture) -> impl IntoView {
    let examen = RwSignal::new("dnb".to_string());
    let libelle = RwSignal::new(String::new());
    let limite = RwSignal::new(String::new());
    let jour = RwSignal::new(String::new());
    let creer = move |(): ()| {
        let l = libelle.get_untracked().trim().to_string();
        if l.is_empty() {
            ecriture.erreur.set(Some("Nommez la session.".to_string()));
            return;
        }
        let dates = date_requise(&limite.get_untracked())
            .and_then(|d| date_facultative(&jour.get_untracked()).map(|j| (d, j)));
        match dates {
            Ok((d, j)) => {
                let x = examen.get_untracked();
                ecriture.lancer(async move {
                    session::client()
                        .inclusion_session_examen_creer(&x, &l, d, j)
                        .await?;
                    Ok("Session créée.".to_string())
                });
            }
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    };
    view! {
        <details>
            <summary>"Nouvelle session"</summary>
            <Selection id="inc-ex-examen" libelle="Examen" valeur=examen options=options_examens()/>
            <ChampTexte id="inc-ex-libelle" libelle="Nom (DNB 2027, par exemple)" valeur=libelle requis=true/>
            <ChampTexte id="inc-ex-limite" libelle="Date limite de dépôt" genre="date" valeur=limite requis=true/>
            <ChampTexte id="inc-ex-jour" libelle="Date de l'examen (facultative)" genre="date" valeur=jour/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(creer)>"Créer"</Bouton>
        </details>
    }
}

#[component]
fn UneSession(s: SessionExamen, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let ouvert = RwSignal::new(false);
    let contenu = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if !o {
                return Ok(None);
            }
            let c = session::client();
            let demandes = c.inclusion_demandes_examen(id).await?;
            let candidats = c.inclusion_candidats(id).await?;
            Ok::<_, ent_web_api::ApiError>(Some((demandes, candidats)))
        }
    });
    let interne = Ecriture::nouveau(Callback::new(move |_| contenu.refetch()));
    let ferme = s.ferme_le.is_some();
    view! {
        <details>
            <summary>
                <strong>{s.libelle.clone()}</strong>
                {format!(" ({}), limite le {} ", s.examen.to_uppercase(), date_longue(s.date_limite))}
                {if ferme {
                    view! { <Badge libelle="Fermée" ton=TonEtat::Neutre/> }.into_any()
                } else if s.jours_avant_limite <= 15 {
                    view! { <Badge libelle="Limite proche" ton=TonEtat::Avertissement/> }.into_any()
                } else {
                    ().into_any()
                }}
            </summary>
            <p class="texte-attenue">{format!("{} demande(s) en cours", s.demandes_vivantes)}</p>
            <RetourEcriture ecriture=interne/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Ouvrir la session"</Bouton>
            {move || match contenu.get() {
                Some(Ok(Some((demandes, candidats)))) => view! {
                    <h3 class="vs-sous-titre">"Demandes"</h3>
                    {demandes.is_empty().then(|| view! { <p class="texte-attenue">"Aucune demande."</p> })}
                    {demandes.into_iter().map(|d| view! { <Demande d=d ecriture=interne/> }).collect_view()}
                    {(!ferme).then(|| view! {
                        <h3 class="vs-sous-titre">"Élèves ayant des mesures, sans demande"</h3>
                        {candidats.is_empty().then(|| view! { <p class="texte-attenue">"Personne."</p> })}
                        <ul class="ui-liste">
                            {candidats.into_iter().map(|c| {
                                let e: Uuid = c.eleve_id;
                                view! {
                                    <li class="ui-liste__element">
                                        <span class="ui-liste__principal">{format!("{} {} ({} mesure(s))", c.prenom, c.nom, c.mesures)}</span>
                                        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Préparer la demande de {} {}", c.prenom, c.nom)
                                            on_click=Callback::new(move |_| interne.lancer(async move {
                                                session::client().inclusion_demande_preparer(id, e).await?;
                                                Ok("Demande préparée, à faire signer par la famille.".to_string())
                                            }))>"Préparer la demande"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    })}
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contenu.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
            <ListeAccordes session_id=id/>
            {(!ferme).then(|| view! {
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().inclusion_session_examen_fermer(id).await?;
                    Ok("Session fermée.".to_string())
                }))>"Fermer la session"</Bouton>
            })}
        </details>
    }
}

/// Liste de session pour le tableur (INC-315) : point-virgule, guillemets doublés, pas de formule exécutable.
fn csv_accordes(l: &[AccordeExamen]) -> String {
    let case = |v: &str| {
        let v = if v.starts_with(['=', '+', '-', '@']) {
            format!("'{v}")
        } else {
            v.to_string()
        };
        format!("\"{}\"", v.replace('"', "\"\""))
    };
    let mut s = String::from("\u{feff}Nom;Prénom;Aménagements accordés\r\n");
    for a in l {
        s.push_str(&format!(
            "{};{};{}\r\n",
            case(&a.nom),
            case(&a.prenom),
            case(&a.codes_accordes.join(", "))
        ));
    }
    s
}

#[component]
fn ListeAccordes(session_id: Uuid) -> impl IntoView {
    let voir = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let v = voir.get();
        async move {
            if !v {
                return Ok(None);
            }
            session::client()
                .inclusion_accordes(session_id)
                .await
                .map(Some)
        }
    });
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| voir.set(true))>"Liste des aménagements accordés"</Bouton>
        {move || match liste.get() {
            Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun aménagement accordé."</p> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <Bouton variante=Variante::Discret on_click=Callback::new({
                    let csv = csv_accordes(&l);
                    move |_| {
                        let _ = enregistrer_telechargement("amenagements-accordes.csv", "text/csv", csv.as_bytes());
                    }
                })>"Télécharger la liste (tableur)"</Bouton>
                <table class="ui-tableau">
                    <caption>"Aménagements d'examen accordés"</caption>
                    <thead><tr><th scope="col">"Élève"</th><th scope="col">"Aménagements accordés"</th></tr></thead>
                    <tbody>{l.into_iter().map(|a| view! {
                        <tr><th scope="row">{format!("{} {}", a.nom, a.prenom)}</th><td>{a.codes_accordes.join(", ")}</td></tr>
                    }).collect_view()}</tbody>
                </table>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn Demande(d: DemandeExamen, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let geste = move |g: &'static str, fait: &'static str| {
        ecriture.lancer(async move {
            session::client().inclusion_demande_geste(id, g).await?;
            Ok(fait.to_string())
        });
    };
    // Une case par mesure demandée : la décision doit toutes les couvrir.
    let choix: Vec<(String, RwSignal<bool>)> = d
        .mesures
        .iter()
        .map(|m| (m.code.clone(), RwSignal::new(true)))
        .collect();
    let lus = choix.clone();
    let decider = move |(): ()| {
        let l: Vec<(String, bool)> = lus
            .iter()
            .map(|(c, a)| (c.clone(), a.get_untracked()))
            .collect();
        ecriture.lancer(async move {
            session::client().inclusion_demande_decider(id, &l).await?;
            Ok("Décision enregistrée.".to_string())
        });
    };
    let statut = d.statut.clone();
    view! {
        <div class="jvs-ligne">
            <p>
                <strong>{format!("{} {}", d.prenom, d.nom)}</strong> " "
                <Badge libelle=libelle_statut_demande(&d.statut) ton=TonEtat::Info/>
            </p>
            <p class="texte-attenue">
                {d.mesures.iter().map(|m| format!("{}{}", m.code.replace('_', " "),
                    match m.accordee { Some(true) => " (accordée)", Some(false) => " (refusée)", None => "" })).collect::<Vec<_>>().join(", ")}
            </p>
            {(statut == "signee").then(|| view! {
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| geste("depot", "Dépôt enregistré."))>"Marquer comme déposée"</Bouton>
            })}
            {(statut == "deposee").then(|| view! {
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">"Décision : mesures accordées"</legend>
                    {choix.into_iter().map(|(code, a)| view! {
                        <ent_web_ui::Case id=format!("inc-dec-{id}-{code}") libelle=code.replace('_', " ") coche=a/>
                    }).collect_view()}
                </fieldset>
                <Bouton variante=Variante::Primaire on_click=Callback::new(decider)>"Enregistrer la décision"</Bouton>
            })}
            {matches!(statut.as_str(), "preparee" | "signee").then(|| view! {
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste("abandon", "Demande abandonnée."))>"Abandonner"</Bouton>
            })}
        </div>
    }
}
