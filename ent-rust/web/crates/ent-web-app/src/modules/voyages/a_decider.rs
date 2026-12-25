//! Liste des dossiers que la direction ou la comptabilité doit traiter, et validation de toute une série
//! depuis une de ses sorties.

use ent_types::voyages::{SortieDetailDto, SortieResumeDto};
use ent_web_ui::Bouton;
use leptos::prelude::*;

use super::modele::periode;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::navigation;
use crate::noyau::session;

/// `(droit, état, intitulé)` : ce qui attend une décision ou une signature.
pub const A_DECIDER: [(&str, &str, &str); 4] = [
    ("voyages.valider", "soumise", "Pédagogie à valider"),
    ("voyages.autoriser", "a_signer", "Devis à signer"),
    (
        "voyages.budget_valider",
        "budget_a_valider",
        "Budget à valider",
    ),
    ("voyages.autoriser", "a_autoriser", "Sortie à autoriser"),
];

#[component]
pub fn ADecider() -> impl IntoView {
    let moteur = use_droits_moteur();
    let liste = LocalResource::new(move || {
        let m = moteur.get();
        let voulus: Vec<(&'static str, &'static str)> = A_DECIDER
            .iter()
            .filter(|(droit, _, _)| m.a(droit))
            .map(|(_, etat, titre)| (*etat, *titre))
            .collect();
        async move {
            let mut tout: Vec<(&'static str, SortieResumeDto)> = Vec::new();
            for (etat, titre) in voulus {
                if let Ok(l) = session::client()
                    .voyages("", Some(etat), false, false)
                    .await
                {
                    tout.extend(l.into_iter().map(|s| (titre, s)));
                }
            }
            tout.sort_by_key(|(_, s)| s.debut);
            tout
        }
    });
    view! {
        {move || liste.get().filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="voy-adecider">
                <h2 id="voy-adecider" class="vs-section-titre">{format!("À traiter ({})", l.len())}</h2>
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|(titre, s)| view! {
                        <li class="voy-ligne">
                            <span><strong>{titre}</strong>" · "<a href=format!("{}/{}", navigation::VOYAGES, s.id)>{s.titre.clone()}</a>{format!(" · {}", periode(s.debut, s.fin))}</span>
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
pub fn ValiderSerie(d: SortieDetailDto, ecriture: Ecriture) -> impl IntoView {
    d.sortie
        .serie_id
        .filter(|_| d.acces.valider && d.sortie.etat == "soumise")
        .map(|serie| {
            view! {
                <div class="voy-actions">
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                        let r = session::client().voyage_serie_valider(serie).await?;
                        Ok(format!("Série traitée : {} séance(s).", r.len()))
                    }))>"Valider la pédagogie de toute la série"</Bouton>
                </div>
            }
        })
}
