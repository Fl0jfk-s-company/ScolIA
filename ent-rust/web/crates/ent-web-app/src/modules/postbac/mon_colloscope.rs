//! `/web/postbac/mon-colloscope` : l'étudiant de CPGE voit ses colles publiées (sa note seulement), imprime son planning,
//! télécharge ses attestations et déclare ses résultats de concours. Le serveur ne rend que ce qui lui appartient.

use ent_web_api::{adresse_attestation_cpge, adresse_mon_planning_cpge, ConcoursApi, MaColleApi};
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{
    duree, libelle_etat_colle, libelle_resultat_concours, texte_note, ton_colle, RESULTATS_CONCOURS,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

pub const ADRESSE_MON_COLLOSCOPE: &str = "/web/postbac/mon-colloscope";

pub(crate) fn options_resultat() -> Vec<(String, String)> {
    RESULTATS_CONCOURS
        .iter()
        .map(|r| ((*r).to_string(), libelle_resultat_concours(r).to_string()))
        .collect()
}

#[component]
pub fn PageMonColloscope() -> impl IntoView {
    let vue = LocalResource::new(|| async { session::client().cpge_mon_colloscope().await });
    view! {
        <Title text="Mon colloscope"/>
        <EnTetePage
            surtitre="CPGE".to_string()
            titre="Mon colloscope".to_string()
            sous_titre="Vos colles publiées, vos notes, vos attestations et vos résultats de concours.".to_string()
        />
        {move || match vue.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de votre colloscope…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(m)) => view! {
                <section class="fgc-section" aria-labelledby="mc-colles">
                    <h2 id="mc-colles" class="vs-section-titre">"Mes colles"</h2>
                    {(!m.camarades.is_empty()).then(|| view! { <p>"Trinôme avec "{m.camarades.join(", ")}"."</p> })}
                    {m.credits.map(|c| view! { <p>"Crédits de l'année : "<strong>{c}</strong>" sur 60."</p> })}
                    <p><a class="ui-btn ui-btn--secondaire" href=adresse_mon_planning_cpge() download="mon-colloscope.pdf">"Imprimer mon planning (PDF)"</a></p>
                    {if m.colles.is_empty() {
                        view! { <EtatVide titre="Aucune colle" message="Aucune colle publiée pour le moment."/> }.into_any()
                    } else {
                        view! { <ul class="pile">{m.colles.into_iter().map(ma_colle).collect_view()}</ul> }.into_any()
                    }}
                </section>
            }.into_any(),
        }}
        <MesAttestations/>
        <MesConcours/>
    }
}

fn ma_colle(c: MaColleApi) -> impl IntoView {
    let resultat = match (c.absent, c.note) {
        (Some(true), _) => Some("Absent".to_string()),
        (_, Some(n)) => Some(format!("Note : {}", texte_note(n))),
        _ => None,
    };
    view! {
        <li class="carte">
            <h3>
                {c.matiere_libelle.unwrap_or_else(|| "Colle".to_string())}" · "{date_heure_paris(c.creneau_debut)}" · "
                {duree(i64::from(c.duree_minutes))}" "
                <Badge libelle=libelle_etat_colle(&c.etat) ton=ton_colle(&c.etat)/>
            </h3>
            <p>{c.colleur_libelle.map(|x| format!("Colleur : {x}. "))}{c.salle_libelle.map(|x| format!("Salle {x}."))}</p>
            {c.motif_report.map(|m| view! { <p>"Motif du report : "{m}</p> })}
            {resultat.map(|r| view! { <p><strong>{r}</strong>{c.appreciation.map(|a| format!(" — {a}"))}</p> })}
        </li>
    }
}

#[component]
fn MesAttestations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().cpge_mes_attestations().await });
    view! {
        <section class="fgc-section" aria-labelledby="mc-att">
            <h2 id="mc-att" class="vs-section-titre">"Mes attestations"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune attestation" message="Demandez-la à la coordination de la prépa."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|a| view! {
                        <li>{format!("{} — {} (version {}) ", a.annee_libelle, a.unite_libelle, a.version)}
                            <a href=adresse_attestation_cpge(a.id) download="attestation-cpge.pdf">"Télécharger"</a></li>
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

/// La déclaration de l'étudiant porte sur l'année scolaire courante (fixée par le serveur).
#[component]
fn MesConcours() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().cpge_mes_concours().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let concours = RwSignal::new(String::new());
    let ecole = RwSignal::new(String::new());
    let resultat = RwSignal::new("admissible".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let c = concours.get_untracked();
        if c.trim().is_empty() {
            erreur.set(Some("Indiquez le concours.".to_string()));
            return;
        }
        erreur.set(None);
        let (e, r) = (ecole.get_untracked(), resultat.get_untracked());
        ecr.lancer(async move {
            session::client()
                .cpge_declarer_concours(None, None, c.trim(), e.trim(), &r)
                .await?;
            Ok("Résultat enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="mc-conc">
            <h2 id="mc-conc" class="vs-section-titre">"Mes résultats de concours"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun résultat déclaré" message="Déclarez vos admissibilités et admissions."/> }.into_any(),
                Some(Ok(l)) => view! { <ul>{l.into_iter().map(|r: ConcoursApi| view! {
                    <li>{r.concours}{(!r.ecole.is_empty()).then(|| format!(" ({})", r.ecole))}" : "<strong>{libelle_resultat_concours(&r.resultat)}</strong></li>
                }).collect_view()}</ul> }.into_any(),
            }}
            <details>
                <summary>"Déclarer un résultat (année en cours)"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    <ChampTexte id="mc-concours" libelle="Concours" valeur=concours requis=true/>
                    <ChampTexte id="mc-ecole" libelle="École" valeur=ecole aide="Facultatif."/>
                    <Selection id="mc-resultat" libelle="Résultat" valeur=resultat options=options_resultat()/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions"><Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Enregistrer"</Bouton></div>
                </form>
            </details>
        </section>
    }
}
