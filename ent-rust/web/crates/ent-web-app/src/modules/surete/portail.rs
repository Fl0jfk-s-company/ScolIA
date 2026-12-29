//! **Sorties au portail** (`/web/portail`, socle 14) : demandes exceptionnelles à décider, contrôle d'un élève qui
//! sort, et remise d'un élève à une personne autorisée.

use ent_types::accueil::RemiseSaisieDto;
use ent_types::sorties_portail::DemandeSortiePortailDto;
use ent_web_ui::{
    Alerte, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::eleve::ChoixEleve;
use super::modele::{creneau_du_moment, libelle, MOTIFS_REMISE};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue, maintenant};

fn libelle_verdict(v: &str) -> &'static str {
    if v == "autorisee" {
        "Sortie autorisée"
    } else {
        "Sortie refusée"
    }
}

const CRENEAUX: [(&str, &str); 3] = [("matin", "Matin"), ("midi", "Midi"), ("soir", "Soir")];

#[component]
pub fn PagePortail() -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = Memo::new(move |_| moteur.get().a("sorties.gerer"));
    let controler = Memo::new(move |_| moteur.get().a("sorties.controler"));
    let remettre = Memo::new(move |_| moteur.get().a("accueil.remise"));
    view! {
        <Title text="Sorties au portail"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Sorties au portail".to_string()
            sous_titre="Contrôler une sortie, décider les demandes, remettre un élève à une personne autorisée.".to_string()
        >
            {move || gerer.get().then(|| view! { <LienBouton href=navigation::REGLES_SORTIE variante=Variante::Secondaire>"Règles de sortie"</LienBouton> })}
        </EnTetePage>
        {move || controler.get().then(|| view! { <Controle/> })}
        {move || gerer.get().then(|| view! { <Demandes/> })}
        {move || remettre.get().then(|| view! { <Remise/> })}
    }
}

#[component]
fn Controle() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let creneau = RwSignal::new("midi".to_string());
    Effect::new(move |_| creneau.set(creneau_du_moment(maintenant()).to_string()));
    let verdict = RwSignal::new(None::<(String, String)>);
    let du_jour = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().controles_sortie(aujourdhui()).await }
    });
    let controler = move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let c = creneau.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().controler_sortie(e, &c).await?;
            verdict.try_set(Some((r.verdict.clone(), r.motif.clone())));
            Ok("Contrôle enregistré.".to_string())
        });
    };
    view! {
        <section aria-labelledby="por-controle">
            <h2 id="por-controle" class="vs-section-titre">"Contrôler une sortie"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChoixEleve id="por-eleve" choisi=eleve/>
            <Selection id="por-creneau" libelle="Créneau" valeur=creneau
                options={CRENEAUX.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(controler)>"Contrôler"</Bouton>
            </div>
            {move || verdict.get().map(|(v, m)| view! {
                <Alerte niveau=if v.starts_with("autoris") { Niveau::Succes } else { Niveau::Erreur } titre={libelle_verdict(&v).to_string()}>{m}</Alerte>
            })}
            {move || match du_jour.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <h3>"Contrôles du jour"</h3>
                    <ul>{l.into_iter().map(|c| view! {
                        <li>{format!("{} · {} · {}", c.eleve_label.unwrap_or_else(|| "Élève".into()), libelle(&CRENEAUX, &c.creneau), libelle_verdict(&c.verdict))}</li>
                    }).collect_view()}</ul>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| du_jour.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

#[component]
fn Demandes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().demandes_sortie().await }
    });
    view! {
        <section aria-labelledby="por-demandes">
            <h2 id="por-demandes" class="vs-section-titre">"Demandes à décider"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à décider" message="Aucune demande de sortie en attente."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|d| view! { <Demande d=d ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Demande(d: DemandeSortiePortailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let note = RwSignal::new(String::new());
    let decider = move |accepter: bool| {
        let n = note.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .decider_demande_sortie(id, accepter, n.trim())
                .await?;
            Ok(if accepter {
                "Demande acceptée."
            } else {
                "Demande refusée."
            }
            .to_string())
        });
    };
    view! {
        <li class="dis-personne">
            <p>
                <strong>{d.eleve_label.clone().unwrap_or_else(|| "Élève".into())}</strong>
                {format!(" · {} · {}", date_longue(d.jour), libelle(&CRENEAUX, &d.creneau))}
            </p>
            <p class="dis-texte">{d.motif.clone()}</p>
            <ChampTexte id=format!("por-note-{id}") libelle="Note (facultatif)" valeur=note/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| decider(true))>"Accepter"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider(false))>"Refuser"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn Remise() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let personne = RwSignal::new(String::new());
    let motif = RwSignal::new("fin_de_journee".to_string());
    let piece = RwSignal::new(false);
    let autorisees = LocalResource::new(move || {
        let e = eleve.get();
        let _ = version.get();
        async move {
            match e {
                Some((id, _)) => session::client().personnes_autorisees(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let remettre = move |_| {
        let (Some((e, _)), Ok(p)) = (
            eleve.get_untracked(),
            Uuid::parse_str(&personne.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez l'élève et la personne.".into()));
            return;
        };
        let b = RemiseSaisieDto {
            eleve_id: e,
            personne_id: p,
            motif: motif.get_untracked(),
            piece_verifiee: piece.get_untracked(),
        };
        ecriture.lancer(async move {
            let r = session::client().remettre_eleve(&b).await?;
            Ok(if r.issue == "remis" {
                "Élève remis."
            } else {
                "Remise refusée : la personne ou la pièce ne le permet pas."
            }
            .to_string())
        });
    };
    view! {
        <section aria-labelledby="por-remise">
            <h2 id="por-remise" class="vs-section-titre">"Remettre un élève à une personne"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChoixEleve id="rem-eleve" choisi=eleve/>
            {move || match autorisees.get() {
                Some(Ok(Some(p))) => view! {
                    {(!p.interdites.is_empty() || p.interdiction_sans_cible).then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Interdiction à vérifier">
                            {p.interdites.iter().map(|x| format!("{} {}", x.prenom, x.nom)).collect::<Vec<_>>().join(", ")}
                        </Alerte>
                    })}
                    <Selection id="rem-personne" libelle="Personne autorisée" valeur=personne
                        options={std::iter::once((String::new(), "Choisir…".to_string()))
                            .chain(p.autorisees.iter().map(|x| {
                                let lien = x.relation.clone().map(|r| format!(" ({r})")).unwrap_or_default();
                                (x.personne_id.to_string(), format!("{} {}{lien}", x.prenom, x.nom))
                            }))
                            .collect::<Vec<_>>()}/>
                    <Selection id="rem-motif" libelle="Motif" valeur=motif
                        options={MOTIFS_REMISE.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                    <Case id="rem-piece" libelle="Pièce d'identité vue" coche=piece/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Primaire on_click=Callback::new(remettre)>"Remettre l'élève"</Bouton>
                    </div>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| autorisees.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}
