//! **Sorties exceptionnelles** (`/web/sorties-exceptionnelles`, socle 14) : la famille (ou l'élève) demande une sortie et
//! suit la réponse. La vie scolaire décide (`/web/portail`) ; le serveur juge les droits.

use chrono::NaiveDate;
use ent_web_api::Moi;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue};

fn libelle_creneau(c: &str) -> &'static str {
    match c {
        "matin" => "Matin",
        "midi" => "Midi",
        _ => "Soir",
    }
}

fn libelle_statut(s: &str) -> &'static str {
    match s {
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        _ => "En attente de réponse",
    }
}

#[component]
pub fn PageSortiesExceptionnelles() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Sortie exceptionnelle"/>
        <EnTetePage
            titre="Sortie exceptionnelle".to_string()
            sous_titre="Demander que l'élève quitte l'établissement hors de ses horaires habituels.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(moi)) => {
                let d = droits.get();
                if d.portail_famille {
                    view! { <VueFamille/> }.into_any()
                } else if d.mes_absences {
                    view! { <VueEleve moi=moi/> }.into_any()
                } else {
                    view! { <AccesRefuse message="Cet écran est réservé aux familles et aux élèves."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn VueEleve(moi: Moi) -> impl IntoView {
    match moi.eleve_id {
        Some(id) => view! {
            <p>"Réservé aux élèves majeurs. Si vous êtes mineur, un responsable fait la demande."</p>
            <Demandes eleve=Signal::derive(move || Some(id))/>
        }
        .into_any(),
        None => view! { <EtatVide titre="Compte non lié à une fiche élève" message="Contactez le secrétariat."/> }.into_any(),
    }
}

#[component]
fn VueFamille() -> impl IntoView {
    let choisi = RwSignal::new(String::new());
    let enfants = LocalResource::new(|| async {
        session::client().enfants_famille().await.map(|l| {
            l.into_iter()
                .filter(|e| e.peut_autoriser_sorties)
                .map(|e| (e.id.to_string(), format!("{} {}", e.prenom, e.nom)))
                .collect::<Vec<_>>()
        })
    });
    let eleve = Signal::derive(move || Uuid::parse_str(&choisi.get()).ok());
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune demande possible" message="Aucun enfant pour qui vous pouvez autoriser une sortie."/>
            }.into_any(),
            Some(Ok(l)) => {
                if choisi.get_untracked().is_empty() {
                    choisi.set(l[0].0.clone());
                }
                view! {
                    <Selection id="sex-enfant" libelle="Enfant" valeur=choisi options=l/>
                    <Demandes eleve=eleve/>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Demandes(eleve: Signal<Option<Uuid>>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let jour = RwSignal::new(String::new());
    let creneau = RwSignal::new("midi".to_string());
    let motif = RwSignal::new(String::new());
    Effect::new(move |_| jour.set(aujourdhui().to_string()));
    let liste = LocalResource::new(move || {
        let e = eleve.get();
        let _ = version.get();
        async move {
            match e {
                Some(e) => session::client().demandes_sortie_eleve(e).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let envoyer = move |_| {
        let (Some(e), Ok(j)) = (
            eleve.get_untracked(),
            jour.get_untracked().parse::<NaiveDate>(),
        ) else {
            ecriture.erreur.set(Some("Indiquez le jour.".into()));
            return;
        };
        let (c, m) = (creneau.get_untracked(), motif.get_untracked());
        if m.trim().is_empty() {
            ecriture.erreur.set(Some("Indiquez le motif.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .demander_sortie(e, j, &c, m.trim())
                .await?;
            motif.try_set(String::new());
            Ok("Demande envoyée à la vie scolaire.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="sex-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
        <Selection id="sex-creneau" libelle="Moment" valeur=creneau
            options=vec![("matin".into(), "Matin".into()), ("midi".into(), "Midi".into()), ("soir".into(), "Soir".into())]/>
        <ChampTexte id="sex-motif" libelle="Motif" valeur=motif requis=true/>
        <div class="dis-actions">
            <Bouton variante=Variante::Primaire on_click=Callback::new(envoyer)>"Envoyer la demande"</Bouton>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande pour le moment."/> }.into_any(),
            Some(Ok(l)) => view! {
                <table>
                    <caption>"Demandes de sortie"</caption>
                    <thead>
                        <tr>
                            <th scope="col">"Jour"</th>
                            <th scope="col">"Moment"</th>
                            <th scope="col">"Motif"</th>
                            <th scope="col">"Réponse"</th>
                        </tr>
                    </thead>
                    <tbody>
                        {l.into_iter().map(|d| view! {
                            <tr>
                                <th scope="row">{date_longue(d.jour)}</th>
                                <td>{libelle_creneau(&d.creneau)}</td>
                                <td>{d.motif}</td>
                                <td>{format!("{} {}", libelle_statut(&d.statut), d.decision_note)}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
    }
}
