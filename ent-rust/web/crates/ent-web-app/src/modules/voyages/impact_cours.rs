//! Impact de la sortie sur les cours (VOY-285, VOY-206) : séances vidées, professeurs concernés (prévenus à
//! l'autorisation puis à J-7) et conflits avec les devoirs et conseils de classe.

use ent_web_ui::Squelette;
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn ImpactCours(id: Uuid) -> impl IntoView {
    let donnees =
        LocalResource::new(move || async move { session::client().voyage_impact_cours(id).await });
    view! {
        <section aria-labelledby="voy-impact">
            <h2 id="voy-impact" class="vs-section-titre">"Impact sur les cours"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'impact…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(i)) if i.seances.is_empty() && i.conflits.is_empty() && i.non_partants.is_empty() => view! {
                    <p>"Aucune séance de classe n'est touchée."</p>
                }.into_any(),
                Some(Ok(i)) => view! {
                    <p>{format!("{} séance(s) touchée(s), {} professeur(s).", i.seances.len(), i.professeurs)}</p>
                    {(!i.conflits.is_empty()).then(|| view! {
                        <ul class="ui-liste" aria-label="Conflits">
                            {i.conflits.into_iter().map(|c| view! { <li class="ui-liste__ligne"><strong>{c}</strong></li> }).collect_view()}
                        </ul>
                    })}
                    {(!i.non_partants.is_empty()).then(|| view! {
                        <details>
                            <summary>{format!("{} élève(s) ne partent pas et restent à accueillir", i.non_partants.len())}</summary>
                            <ul class="ui-liste">
                                {i.non_partants.into_iter().map(|n| view! { <li class="ui-liste__ligne">{n}</li> }).collect_view()}
                            </ul>
                        </details>
                    })}
                    <ul class="ui-liste">
                        {i.seances.into_iter().map(|s| view! {
                            <li class="ui-liste__ligne">
                                {format!("{} {}–{} · {} · {} : {} sur {} partent", s.jour.format("%d/%m"), s.heure_debut.format("%H:%M"), s.heure_fin.format("%H:%M"), s.classe, s.matiere, s.partants, s.effectif)}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
