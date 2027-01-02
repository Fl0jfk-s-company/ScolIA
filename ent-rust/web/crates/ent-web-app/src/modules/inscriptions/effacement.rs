//! I16 : effacement des données des candidats non admis (aperçu d'abord) et consultations d'un dossier.

use ent_web_api::types_inscriptions::{EffacementCandidatsBody, EffacementCandidatsDto};
use ent_web_ui::{Alerte, Bouton, Niveau, Taille, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

fn raison(r: &str) -> &'static str {
    match r {
        "gele" => "conservé : gel en cours",
        "demande_ouverte" => "conservé : demande de droit en cours",
        "recours" => "conservé : recours sans réponse",
        _ => "conservé",
    }
}

#[component]
pub fn EffacementCandidats() -> impl IntoView {
    let apercu = RwSignal::new(None::<EffacementCandidatsDto>);
    let relire = Callback::new(move |_| {
        spawn_local(async move {
            if let Ok(a) = session::client().apercu_effacement_candidats().await {
                apercu.set(Some(a));
            }
        });
    });
    let ecriture = Ecriture::nouveau(relire);
    let preparer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let a = session::client().apercu_effacement_candidats().await?;
            let m = format!(
                "Aperçu prêt : {} dossier(s) concerné(s). Rien n'est effacé.",
                a.candidats.len()
            );
            apercu.set(Some(a));
            Ok(m)
        })
    });
    let confirmer = RwSignal::new(false);
    let effacer = Callback::new(move |_| {
        let dossiers: Vec<Uuid> = apercu.with_untracked(|a| {
            a.iter()
                .flat_map(|a| a.candidats.iter())
                .filter(|c| c.retenu.is_none())
                .map(|c| c.dossier_id)
                .collect()
        });
        confirmer.set(false);
        ecriture.lancer(async move {
            let r = session::client()
                .effacer_candidats(&EffacementCandidatsBody { dossiers })
                .await?;
            Ok(format!("Données de {} candidat(s) effacées.", r.effaces))
        })
    });
    view! {
        <details class="carte">
            <summary>"Données des candidats non admis"</summary>
            <div class="pile">
                <p>"Dossiers refusés, retirés ou sans suite dont le délai réglé par l'établissement est passé. L'aperçu n'efface rien."</p>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=preparer>"Voir l'aperçu"</Bouton>
                <RetourEcriture ecriture=ecriture/>
                {move || apercu.get().map(|a| {
                    let effacables = a.candidats.iter().filter(|c| c.retenu.is_none()).count();
                    view! {
                        <p>{format!("Délai : {} jours après la clôture.", a.delai_jours)}</p>
                        {a.candidats.is_empty().then(|| view! { <Alerte niveau=Niveau::Info titre="Aucun dossier à effacer."/> })}
                        <ul class="liste">
                            {a.candidats.iter().map(|c| view! {
                                <li>
                                    {format!("{} · clos le {}", c.eleve, c.clos_le.format("%d/%m/%Y"))}
                                    {c.retenu.as_deref().map(|r| format!(" · {}", raison(r)))}
                                </li>
                            }).collect_view()}
                        </ul>
                        {(effacables > 0).then(|| view! {
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>
                                {format!("Effacer les données de {effacables} candidat(s)")}
                            </Bouton>
                        })}
                    }
                })}
                {move || confirmer.get().then(|| view! {
                    <div class="carte">
                        <p>"Les noms, dates, coordonnées et courriers de ces dossiers seront effacés. C'est définitif."</p>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=effacer>"Confirmer l'effacement"</Bouton>
                    </div>
                })}
            </div>
        </details>
    }
}

/// Qui a ouvert ce dossier (chargé à la demande).
#[component]
pub fn Consultations(dossier: Uuid) -> impl IntoView {
    let lignes = RwSignal::new(None::<Vec<String>>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let voir = Callback::new(move |_| {
        ecriture.lancer(async move {
            let l = session::client().consultations_dossier(dossier).await?;
            let n = l.len();
            lignes.set(Some(
                l.into_iter()
                    .map(|c| format!("{} · {}", c.quand.format("%d/%m/%Y %H:%M UTC"), c.qui))
                    .collect(),
            ));
            Ok(format!("{n} consultation(s)."))
        })
    });
    view! {
        <p><Bouton taille=Taille::Compacte variante=Variante::Discret en_cours=ecriture.en_cours on_click=voir>"Qui a consulté ce dossier"</Bouton></p>
        <RetourEcriture ecriture=ecriture/>
        {move || lignes.get().map(|l| view! {
            <ul class="liste">{l.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
        })}
    }
}
