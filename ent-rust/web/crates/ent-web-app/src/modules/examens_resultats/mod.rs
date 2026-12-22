//! Examens (socle 38, EX13) : résultats officiels, publication à la date nationale, diplômes.
//!
//! - `/web/examens/resultats` (personnel, droit `examens.session_gerer`) : on choisit un examen et une session ; résultats
//!   rapatriés, import d'un lot collé depuis un tableur (les lignes refusées sont dites avec leur motif), publication aux
//!   familles, diplômes (réception, remise tracée).
//! - `/web/examens/mes-resultats` (élève et responsables) : résultats **publiés** seulement.
//!
//! Routes serveur : `ent-api/src/examens_ex13.rs`. Le serveur décide de tout : **la publication est refusée avant la date
//! nationale** (R-EX25), une remise de diplôme ne se répète pas, un résultat corrigé crée une version. L'import ne vient que
//! d'un fichier fourni (aucune interface officielle, EX17 bloqué) : rien n'est « transmis » ni « reçu » de l'administration.

pub mod modele;

use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::examens::commun::GardeExamens;
use super::examens_certifs::GardeFamille;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;
use modele::*;

#[component]
pub fn PageResultatsGestion() -> impl IntoView {
    view! {
        <Title text="Résultats officiels"/>
        <GardeExamens titre="Résultats officiels" sous_titre="Résultats d'examens rapatriés, publication aux familles et remise des diplômes.">
            <Contenu/>
        </GardeExamens>
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let examen = RwSignal::new(String::new());
    let session_lib = RwSignal::new(String::new());
    let choix = RwSignal::new(None::<(String, String)>);
    let erreur = RwSignal::new(None::<String>);
    let charger = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match (
            valider_examen(&examen.get_untracked()),
            valider_session(&session_lib.get_untracked()),
        ) {
            (Ok(e), Ok(s)) => {
                erreur.set(None);
                choix.set(Some((e, s)));
            }
            (Err(m), _) | (_, Err(m)) => erreur.set(Some(m)),
        }
    };
    view! {
        <form class="exa-formulaire" on:submit=charger novalidate=true>
            <ChampTexte id="exa-res-examen" libelle="Examen (code)" valeur=examen requis=true aide="Ex. dnb, bac_general."/>
            <ChampTexte id="exa-res-session" libelle="Session" valeur=session_lib requis=true aide="Ex. Session 2027."/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true>"Afficher"</Bouton>
        </form>
        {move || choix.get().map(|(e, s)| view! { <Session examen=e session=s/> })}
    }
}

#[component]
fn Session(examen: String, session: String) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let (e1, s1) = (examen.clone(), session.clone());
    let resultats = LocalResource::new(move || {
        let _ = version.get();
        let (e, s) = (e1.clone(), s1.clone());
        async move { session::client().examens_resultats(&e, &s).await }
    });
    let (e2, s2) = (examen.clone(), session.clone());
    let diplomes = LocalResource::new(move || {
        let _ = version.get();
        let (e, s) = (e2.clone(), s2.clone());
        async move { session::client().examens_diplomes(&e, &s, false).await }
    });
    let (e3, s3) = (examen.clone(), session.clone());
    let publier = Callback::new(move |_| {
        let (e, s) = (e3.clone(), s3.clone());
        ecriture.lancer(async move {
            let n = session::client().examens_resultats_publier(&e, &s).await?;
            Ok(format!("{n} résultat(s) publié(s) aux familles."))
        });
    });
    let confirmer = RwSignal::new(false);
    let (e5, s5) = (examen.clone(), session.clone());
    let (e4, s4) = (examen.clone(), session.clone());
    let recevoir = Callback::new(move |_| {
        let (e, s) = (e4.clone(), s4.clone());
        ecriture.lancer(async move {
            let n = session::client().examens_diplomes_recevoir(&e, &s).await?;
            Ok(format!("{n} diplôme(s) réceptionné(s)."))
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h2 class="vs-section-titre">{format!("{examen} — {session}")}</h2>
        <section aria-labelledby="exa-res-liste">
            <h3 id="exa-res-liste" class="vs-section-titre">"Résultats"</h3>
            <p class="texte-attenue">"La publication aux familles n'est possible qu'à la date nationale des résultats : le serveur la refuse avant. Une fois publié, un résultat ne se corrige plus, sauf le passage du second groupe à admis ou ajourné."</p>
            {move || match resultats.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des résultats…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| resultats.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun résultat" message="Importez le fichier des résultats ci-dessous."/> }.into_any(),
                Some(Ok(l)) => {
                    let non_publies = l.iter().filter(|r| r.publie_le.is_none()).count();
                    let message = message_publication(&e5, &s5, non_publies);
                    view! {
                        <ul class="jvs-liste">{l.into_iter().map(|r| view! {
                            <li class="jvs-ligne exa-ligne">
                                <h4 class="exa-ligne__titre">{format!("{} {}", r.prenom, r.nom)}</h4>
                                <Badge libelle=libelle_decision(&r.decision) ton=ton_decision(&r.decision)/>
                                {r.mention.as_deref().map(|m| view! { <Badge libelle=libelle_mention(m) ton=TonEtat::Info/> })}
                                {r.moyenne.map(|m| view! { <span class="texte-attenue">{format!(" {m:.2} / 20")}</span> })}
                                <span class="texte-attenue">{format!(" · résultat du {}", date_longue(r.date_resultat))}</span>
                                {if r.publie_le.is_some() { view! { <Badge libelle="Publié" ton=TonEtat::Ok/> } } else { view! { <Badge libelle="Non publié" ton=TonEtat::Neutre/> } }}
                            </li>
                        }).collect_view()}</ul>
                        {(non_publies > 0).then(|| view! {
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>
                                {format!("Publier aux familles ({non_publies})")}
                            </Bouton>
                            <Confirmation
                                ouvert=confirmer
                                id="exa-res-confirmer-publication"
                                titre="Publier ces résultats aux familles ?"
                                message=message
                                libelle_confirmer="Publier"
                                danger=true
                                on_confirmer=publier
                            />
                        })}
                    }.into_any()
                }
            }}
        </section>
        <ImportLot examen=examen.clone() session=session.clone() ecriture=ecriture version=version/>
        <section aria-labelledby="exa-res-dipl">
            <h3 id="exa-res-dipl" class="vs-section-titre">"Diplômes"</h3>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=recevoir>"Réceptionner les diplômes des admis publiés"</Bouton>
            {move || match diplomes.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des diplômes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| diplomes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun diplôme réceptionné"/> }.into_any(),
                Some(Ok(l)) => view! { <ul class="jvs-liste">{l.into_iter().map(|d| view! { <LigneDiplome d=d ecriture=ecriture/> }).collect_view()}</ul> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ImportLot(
    examen: String,
    session: String,
    ecriture: Ecriture,
    version: RwSignal<u32>,
) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let bilan = RwSignal::new(None::<ent_web_api::BilanLotDto>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_lot(
            &examen,
            &session,
            &date.get_untracked(),
            &texte.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(lot) => {
                erreur.set(None);
                leptos::task::spawn_local(async move {
                    match session::client().examens_resultats_importer(&lot).await {
                        Ok(b) => {
                            let msg = format!(
                                "{} créé(s), {} mis à jour, {} refusé(s).",
                                b.crees,
                                b.mis_a_jour,
                                b.rejetes.len()
                            );
                            bilan.set(Some(b));
                            ecriture.annonce.set(msg);
                            version.update(|v| *v += 1);
                        }
                        Err(e) => erreur.set(Some(crate::noyau::ecriture::message_echec(e))),
                    }
                });
            }
        }
    };
    view! {
        <section aria-labelledby="exa-res-import">
            <h3 id="exa-res-import" class="vs-section-titre">"Importer un fichier de résultats"</h3>
            <p class="texte-attenue">"Aucune interface officielle n'est branchée : collez le fichier fourni, une ligne par élève, « INE ; décision ; mention ; moyenne » (décisions : admis, ajourne, second_groupe, admis_apres_second_groupe, absent ; mentions : assez_bien, bien, tres_bien, felicitations)."</p>
            <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="exa-imp-date" libelle="Date officielle des résultats" valeur=date genre="date" requis=true/>
                <ZoneTexte id="exa-imp-texte" libelle="Lignes de résultats" valeur=texte requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire soumettre=true>"Importer"</Bouton>
            </form>
            {move || bilan.get().map(|b| view! {
                <Alerte niveau=Niveau::Info titre=format!("{} créé(s), {} mis à jour, {} ligne(s) refusée(s).", b.crees, b.mis_a_jour, b.rejetes.len())/>
                {(!b.rejetes.is_empty()).then(|| view! {
                    <ul>{b.rejetes.iter().map(|r| view! { <li>{format!("Ligne {} : {}", r.ligne, r.motif)}</li> }).collect_view()}</ul>
                })}
            })}
        </section>
    }
}

#[component]
fn LigneDiplome(d: ent_web_api::DiplomeDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let mode = RwSignal::new("main_propre".to_string());
    let tiers = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let remis = d.remis_le.is_some();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_remise(&mode.get_untracked(), &tiers.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok((m, t)) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .examens_diplome_remettre(id, &m, t.as_deref())
                        .await?;
                    Ok("Remise du diplôme enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        <li class="jvs-ligne exa-ligne">
            <h4 class="exa-ligne__titre">{format!("{} {}", d.prenom, d.nom)}</h4>
            <span class="texte-attenue">{format!("Reçu le {}", date_longue(d.recu_le))}</span>
            {if remis {
                view! { <Badge libelle=format!("Remis : {}", d.mode.as_deref().map(libelle_mode).unwrap_or("")) ton=TonEtat::Ok/> }.into_any()
            } else {
                view! {
                    <form class="exa-formulaire" on:submit=soumettre novalidate=true>
                        <Selection id=format!("exa-dip-mode-{id}") libelle="Mode de remise" valeur=mode options=options_mode()/>
                        <ChampTexte id=format!("exa-dip-tiers-{id}") libelle="Nom du mandataire (si mandataire)" valeur=tiers/>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer la remise"</Bouton>
                    </form>
                }.into_any()
            }}
        </li>
    }
}

// ── Famille et élève ───────────────────────────────────────────────────────────────────────────

#[component]
pub fn PageMesResultats() -> impl IntoView {
    view! {
        <Title text="Mes résultats d'examens"/>
        <GardeFamille titre="Résultats d'examens" sous_titre="Les résultats publiés après la date nationale."
            contenu=|e, _| view! { <ListeMesResultats eleve=e/> }/>
    }
}

#[component]
fn ListeMesResultats(eleve: Signal<Option<Uuid>>) -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().examens_mes_resultats().await });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des résultats…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let l: Vec<_> = l.into_iter().filter(|r| Some(r.eleve_id) == eleve.get()).collect();
                if l.is_empty() {
                    view! { <EtatVide titre="Aucun résultat publié" message="Les résultats apparaissent ici le jour de leur publication officielle."/> }.into_any()
                } else {
                    view! { <ul class="jvs-liste">{l.into_iter().map(|r| view! {
                        <li class="jvs-ligne exa-ligne">
                            <h3 class="exa-ligne__titre">{format!("{} — {}", r.examen_code, r.session_libelle)}</h3>
                            <Badge libelle=libelle_decision(&r.decision) ton=ton_decision(&r.decision)/>
                            {r.mention.as_deref().map(|m| view! { <Badge libelle=libelle_mention(m) ton=TonEtat::Info/> })}
                            {r.moyenne.map(|m| view! { <p>{format!("Moyenne : {m:.2} / 20")}</p> })}
                            <p class="texte-attenue">{format!("Résultat du {}", date_longue(r.date_resultat))}</p>
                        </li>
                    }).collect_view()}</ul> }.into_any()
                }
            }
        }}
    }
}
