//! « Absences de mes séances » (R-AS21, AS-237) : le professeur voit seulement si chaque absence est régularisée, sans motif.

use chrono::Duration;
use ent_types::assiduite::EpisodeVueProfesseurDto;
use leptos::prelude::*;

use crate::composants_metier::absences::libelle_periode;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Profondeur montrée : deux semaines suffisent au suivi d'une classe.
const JOURS: i64 = 14;

fn libelle_regularisation(code: &str) -> &'static str {
    if code == "regularisee" {
        "régularisée"
    } else {
        "à régulariser"
    }
}

#[component]
pub fn MesAbsences() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        session::client()
            .mes_episodes(Some(aujourdhui() - Duration::days(JOURS)))
            .await
            .unwrap_or_default()
    });
    // Un échec ou une liste vide ne montrent rien : ce rappel ne doit pas gêner le choix de la séance.
    view! {
        {move || liste.get().filter(|l| !l.is_empty()).map(liste_vue)}
    }
}

fn liste_vue(episodes: Vec<EpisodeVueProfesseurDto>) -> impl IntoView {
    let n = episodes.len();
    view! {
        <details class="ra-section">
            <summary>{format!("Absences de mes séances ({n}) depuis {JOURS} jours")}</summary>
            <ul class="jvs-liste">
                {episodes
                    .into_iter()
                    .map(|e| view! {
                        <li>
                            {format!("{} · {} · {}", e.eleve_nom, libelle_periode(e.jour_debut, e.jour_fin), libelle_regularisation(&e.regularisation))}
                        </li>
                    })
                    .collect_view()}
            </ul>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seuls_deux_etats_sont_dits() {
        assert_eq!(libelle_regularisation("regularisee"), "régularisée");
        assert_eq!(libelle_regularisation("a_regulariser"), "à régulariser");
    }
}
