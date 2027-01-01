//! Avis internes, déport et conditions de confirmation d'un dossier (socle 3, lot I5).
//!
//! Les droits restent au serveur : un lecteur sans droit voit le refus, pas les données. Les avis et
//! les motifs ne partent jamais aux familles.

use ent_web_api::types_inscriptions_decisions::{AvisBody, ConditionDto, RemplirConditionBody};
use ent_web_api::DemandeAvisExterneBody;
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Niveau, Selection, Squelette, Taille, Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele_commission::{
    libelle_contexte_avis, libelle_sens_avis, texte_avis_valide, CONTEXTES_AVIS, SENS_AVIS,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[component]
pub fn PanneauAvis(dossier_id: Uuid) -> impl IntoView {
    let avis =
        LocalResource::new(
            move || async move { session::client().inscription_avis(dossier_id).await },
        );
    let apres = Callback::new(move |_| avis.refetch());
    view! {
        <section class="pile carte" aria-labelledby="ins-avis">
            <h4 id="ins-avis">"Avis"</h4>
            {move || match avis.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des avis…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| avis.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    {l.is_empty().then(|| view! { <p>"Aucun avis pour l'instant."</p> })}
                    <ul class="liste">
                        {l.into_iter().map(|a| view! {
                            <li>
                                <strong>{format!("{} : {}", libelle_contexte_avis(&a.contexte), libelle_sens_avis(&a.sens))}</strong>
                                {format!(" ({}{})", date_heure_paris(a.cree_le), if a.auteur_deporte { ", auteur déporté depuis" } else { "" })}
                                <p>{a.texte}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                    <FormulaireAvis dossier_id=dossier_id apres=apres/>
                    <AvisExternes dossier_id=dossier_id/>
                    <Deport dossier_id=dossier_id apres=apres/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireAvis(dossier_id: Uuid, apres: Callback<()>) -> impl IntoView {
    let contexte = RwSignal::new("entretien".to_string());
    let sens = RwSignal::new("favorable".to_string());
    let texte = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(apres);
    let envoyer = move |_| {
        let Some(t) = texte_avis_valide(&texte.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Écrivez l'avis (3 à 2 000 caractères).".into()));
        };
        let b = AvisBody {
            contexte: contexte.get_untracked(),
            sens: sens.get_untracked(),
            texte: t,
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_donner_avis(dossier_id, &b)
                .await
                .map(|_| "Avis enregistré.".to_string())
        });
    };
    view! {
        <div class="pile">
            <Selection id="ins-avis-contexte" libelle="Contexte" valeur=contexte options=options(&CONTEXTES_AVIS)/>
            <Selection id="ins-avis-sens" libelle="Avis" valeur=sens options=options(&SENS_AVIS)/>
            <ZoneTexte id="ins-avis-texte" libelle="Commentaire" valeur=texte requis=true
                aide="Interne. Rédigez-le comme si la famille pouvait le lire (droit d'accès)."/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Donner mon avis"</Bouton>
        </div>
    }
}

#[component]
fn Deport(dossier_id: Uuid, apres: Callback<()>) -> impl IntoView {
    let etat = LocalResource::new(move || async move {
        session::client().inscription_deport(dossier_id).await
    });
    let motif = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        etat.refetch();
        apres.run(());
    }));
    let envoyer = move |_| {
        let m = motif.get_untracked().trim().to_string();
        if m.is_empty() {
            return ecriture.erreur.set(Some(
                "Indiquez pourquoi vous vous retirez de ce dossier.".into(),
            ));
        }
        ecriture.lancer(async move {
            session::client()
                .inscription_se_deporter(dossier_id, &m)
                .await
                .map(|_| "Vous êtes retiré de ce dossier.".to_string())
        });
    };
    view! {
        {move || match etat.get() {
            Some(Ok(e)) if e.deporte => view! { <p>"Vous vous êtes retiré de ce dossier (conflit d'intérêts)."</p> }.into_any(),
            Some(Ok(_)) => view! {
                <details>
                    <summary>"Me retirer de ce dossier (conflit d'intérêts)"</summary>
                    <div class="pile">
                        <ChampTexte id="ins-deport-motif" libelle="Motif" valeur=motif autocomplete="off"/>
                        <RetourEcriture ecriture=ecriture/>
                        <Bouton taille=Taille::Compacte variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Me retirer"</Bouton>
                    </div>
                </details>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
pub fn PanneauConditions(dossier_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let conditions = LocalResource::new(move || async move {
        session::client().inscription_conditions(dossier_id).await
    });
    let apres = Callback::new(move |_| {
        conditions.refetch();
        recharger.run(());
    });
    view! {
        {move || match conditions.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des conditions…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| conditions.refetch())/>
            }.into_any(),
            // Une campagne sans condition n'affiche rien.
            Some(Ok(c)) if c.conditions.is_empty() => ().into_any(),
            Some(Ok(c)) => view! {
                <section class="pile carte" aria-labelledby="ins-conditions">
                    <h4 id="ins-conditions">"Conditions de confirmation"</h4>
                    {c.toutes_remplies.then(|| view! { <Alerte niveau=Niveau::Succes titre="Toutes les conditions sont remplies."/> })}
                    <ul class="liste">
                        {c.conditions.into_iter().map(|x| view! { <LigneCondition dossier_id=dossier_id c=x apres=apres/> }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneCondition(dossier_id: Uuid, c: ConditionDto, apres: Callback<()>) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(apres);
    // Les conditions calculées (accords, pièces) se règlent à leur source, jamais d'un clic ici.
    let manuelle = !c.remplie && c.source.as_deref() != Some("calculee");
    let code = StoredValue::new(c.code.clone());
    let id_motif = format!("ins-cond-{}", c.code);
    let remplir = move |_| {
        ecriture.lancer(async move {
            session::client()
                .inscription_remplir_condition(
                    dossier_id,
                    &code.get_value(),
                    &RemplirConditionBody::default(),
                )
                .await
                .map(|_| "Condition remplie.".to_string())
        });
    };
    let lever = move |_| {
        let m = motif.get_untracked().trim().to_string();
        if m.is_empty() {
            return ecriture
                .erreur
                .set(Some("Le motif de la levée est obligatoire.".into()));
        }
        ecriture.lancer(async move {
            session::client()
                .inscription_lever_condition(dossier_id, &code.get_value(), &m)
                .await
                .map(|_| "Condition levée.".to_string())
        });
    };
    view! {
        <li class="pile">
            <span>
                <strong>{c.libelle.clone()}</strong>
                {if c.remplie { " : remplie" } else { " : à remplir" }}
                {c.detail.clone().map(|d| format!(" ({d})"))}
                {c.motif.clone().map(|m| format!(" (levée : {m})"))}
            </span>
            {manuelle.then(|| view! {
                <Bouton taille=Taille::Compacte variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(remplir)>"Marquer remplie"</Bouton>
                <ChampTexte id=id_motif libelle="Motif pour la lever" valeur=motif autocomplete="off"/>
                <Bouton taille=Taille::Compacte variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(lever)>"Lever"</Bouton>
            })}
            <RetourEcriture ecriture=ecriture/>
        </li>
    }
}

#[component]
fn AvisExternes(dossier_id: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client()
            .inscription_avis_externes(dossier_id)
            .await
    });
    let organisme = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let question = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        organisme.set(String::new());
        email.set(String::new());
        question.set(String::new());
        liste.refetch();
    }));
    let demander = move |_| {
        ecriture.lancer(async move {
            session::client()
                .inscription_demander_avis_externe(
                    dossier_id,
                    &DemandeAvisExterneBody {
                        organisme: organisme.get_untracked(),
                        email: email.get_untracked(),
                        question: question.get_untracked(),
                    },
                )
                .await?;
            Ok("Demande envoyée ; la famille en est informée.".to_string())
        });
    };
    view! {
        <details class="pile">
            <summary>"Avis extérieurs (club, conservatoire, section)"</summary>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="liste">
                        {l.into_iter().map(|a| view! {
                            <li>
                                <strong>{a.organisme.clone()}</strong>
                                {match (a.repondu_le, a.sens.clone()) {
                                    (Some(_), Some(s)) => format!(" : {}", libelle_sens_avis(&s)),
                                    _ => format!(" : sans réponse, lien valable jusqu'au {}", date_heure_paris(a.expire_le)),
                                }}
                                <p>{a.question}</p>
                                {a.texte.map(|t| view! { <p>{t}</p> })}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="ins-ax-organisme" libelle="Organisme" valeur=organisme/>
            <ChampTexte id="ins-ax-email" libelle="Adresse e-mail du correspondant" valeur=email genre="email"/>
            <ZoneTexte id="ins-ax-question" libelle="Question posée" valeur=question aide="Le tiers ne voit que le nom, le prénom, le niveau demandé et cette question."/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(demander)>"Envoyer la demande"</Bouton>
        </details>
    }
}
