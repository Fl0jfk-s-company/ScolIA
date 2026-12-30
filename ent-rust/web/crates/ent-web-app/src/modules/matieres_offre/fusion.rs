//! STR-38 — fusionner deux matières en doublon : aperçu du serveur, confirmation, et retour en arrière
//! pendant 30 jours.

use ent_types::structure_offre::{FusionDto, LigneFusionDto, MatiereDto, RapportFusionDto};
use ent_web_api::ApiError;
use ent_web_ui::{Alerte, Bouton, Niveau, Selection, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::modele::est_archivee;
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;
use crate::noyau::temps::date_longue;

/// Nom courant d'un domaine déplacé ou conservé.
fn domaine(table: &str) -> &'static str {
    match table {
        "ent_cours" => "cours",
        "ent_service_enseignement" => "services d'enseignement",
        "ent_offre_enseignement" => "offres d'enseignement",
        "ent_edt_creneau" | "ent_edt_seance" => "emploi du temps",
        "eva_evaluation" => "évaluations",
        t if t.starts_with("eva_") => "réglages et résultats d'évaluation",
        t if t.starts_with("ent_cdt_") => "cahier de textes",
        t if t.starts_with("cmp_") => "compétences",
        t if t.starts_with("ent_note") || t.starts_with("lsl_") => "appréciations",
        "ent_matiere" => "sous-matières",
        _ => "autres réglages",
    }
}

fn resume(lignes: &[LigneFusionDto]) -> Vec<String> {
    lignes
        .iter()
        .map(|l| match &l.motif {
            Some(m) => format!("{} {} ({m})", l.nombre, domaine(&l.domaine)),
            None => format!("{} {}", l.nombre, domaine(&l.domaine)),
        })
        .collect()
}

#[component]
pub(super) fn Fusion(
    matieres: LocalResource<Result<Vec<MatiereDto>, ApiError>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let source = RwSignal::new(String::new());
    let cible = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<RapportFusionDto>);
    let erreur = RwSignal::new(None::<String>);
    let version = RwSignal::new(0u32);
    let fusions = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().fusions_matieres().await }
    });
    // Un autre choix rend l'aperçu caduc.
    Effect::new(move |_| {
        source.track();
        cible.track();
        apercu.set(None);
        erreur.set(None);
    });
    let choisies = move || match (
        Uuid::parse_str(&source.get_untracked()),
        Uuid::parse_str(&cible.get_untracked()),
    ) {
        (Ok(s), Ok(c)) if s != c => Some((s, c)),
        _ => None,
    };
    let voir = Callback::new(move |_| {
        let Some((s, c)) = choisies() else {
            erreur.set(Some("Choisissez deux matières différentes.".to_string()));
            return;
        };
        spawn_local(async move {
            match session::client().fusionner_matieres(s, c, true).await {
                Ok(r) => apercu.try_set(Some(r)),
                Err(e) => erreur.try_set(Some(message_echec(e))).map(|_| None),
            };
        });
    });
    let confirmer = Callback::new(move |_| {
        let Some((s, c)) = choisies() else { return };
        ecriture.lancer(async move {
            let r = session::client().fusionner_matieres(s, c, false).await?;
            apercu.try_set(None);
            version.try_update(|v| *v += 1);
            Ok(format!("« {} » a rejoint « {} ».", r.source, r.cible))
        });
    });
    view! {
        <details class="stl-ajout">
            <summary>"Fusionner deux matières en doublon"</summary>
            {move || {
                let l = matieres.get().and_then(Result::ok).unwrap_or_default();
                let mut o = vec![(String::new(), "Choisir".to_string())];
                o.extend(
                    l.iter()
                        .filter(|m| !est_archivee(m))
                        .map(|m| (m.id.to_string(), format!("{} — {}", m.code, m.libelle))),
                );
                view! {
                    <div class="ra-formulaire">
                        <Selection id="mo-fusion-source" libelle="Matière à supprimer" valeur=source options=o.clone()/>
                        <Selection id="mo-fusion-cible" libelle="Matière à conserver" valeur=cible options=o/>
                        <Bouton variante=Variante::Secondaire on_click=voir>"Voir ce qui changera"</Bouton>
                    </div>
                }
            }}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || apercu.get().map(|r| {
                let titre = format!("Fusionner « {} » dans « {} »", r.source, r.cible);
                view! {
                    <div>
                        <h3>{titre}</h3>
                        <p>"Suivront la matière conservée :"</p>
                        <ul>{resume(&r.deplacees).into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                        {(!r.laissees.is_empty()).then(|| view! {
                            <p>"Resteront sur l'ancienne matière :"</p>
                            <ul>{resume(&r.laissees).into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
                        })}
                        <p class="texte-attenue">"La matière supprimée est archivée. Vous pourrez défaire la fusion pendant 30 jours."</p>
                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=confirmer>"Fusionner"</Bouton>
                    </div>
                }
            })}
            {move || match fusions.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <h3>"Fusions récentes"</h3>
                    <ul>{l.into_iter().map(|f| view! { <Ligne fusion=f ecriture=ecriture version=version/> }).collect_view()}</ul>
                }.into_any(),
                _ => ().into_any(),
            }}
        </details>
    }
}

#[component]
fn Ligne(fusion: FusionDto, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let id = fusion.id;
    let texte = format!(
        "« {} » dans « {} », le {}",
        fusion.source,
        fusion.cible,
        date_longue(fusion.fait_le.date_naive())
    );
    let defaire = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client().defusionner_matieres(id).await?;
            version.try_update(|v| *v += 1);
            Ok(if r.changees == 0 {
                "Fusion défaite.".to_string()
            } else {
                format!(
                    "Fusion défaite. {} élément(s) modifié(s) depuis sont restés sur la matière conservée.",
                    r.changees
                )
            })
        });
    });
    view! {
        <li>
            <span>{texte}</span>
            {fusion.annulee_le.is_some().then(|| view! { <span>" (défaite)"</span> })}
            {fusion.defaisable.then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=defaire>"Défaire"</Bouton>
            })}
        </li>
    }
}
