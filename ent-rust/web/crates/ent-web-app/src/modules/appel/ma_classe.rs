//! « Ma classe » (AS-237) : le professeur principal voit, par élève, les demi-journées, les retards et la tendance du
//! mois. Aucun motif. Rien ne s'affiche à qui n'est pas professeur principal.

use ent_types::assiduite::LigneMaClasseDto;
use leptos::prelude::*;

use crate::noyau::session;

fn tendance(recentes: i64, precedentes: i64) -> &'static str {
    match recentes.cmp(&precedentes) {
        std::cmp::Ordering::Greater => "en hausse",
        std::cmp::Ordering::Less => "en baisse",
        std::cmp::Ordering::Equal => "stable",
    }
}

fn resume(e: &LigneMaClasseDto) -> String {
    format!(
        "{} ({}) · {} demi-journée(s) dont {} non justifiée(s) · {} retard(s) · 30 derniers jours : {}, {}",
        e.nom,
        e.classe,
        e.demi_journees,
        e.non_justifiees,
        e.retards,
        e.recentes,
        tendance(e.recentes, e.precedentes),
    )
}

#[component]
pub fn MaClasse() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().ma_classe().await.unwrap_or_default() });
    // Comme le rappel des absences : un échec ou une liste vide ne montrent rien.
    view! {
        {move || liste.get().filter(|l| !l.is_empty()).map(liste_vue)}
    }
}

fn liste_vue(eleves: Vec<LigneMaClasseDto>) -> impl IntoView {
    view! {
        <details class="ra-section">
            <summary>{format!("Ma classe : assiduité de {} élève(s)", eleves.len())}</summary>
            <ul class="jvs-liste">
                {eleves.iter().map(|e| view! { <li>{resume(e)}</li> }).collect_view()}
            </ul>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_tendance_compare_deux_mois() {
        assert_eq!(tendance(3, 1), "en hausse");
        assert_eq!(tendance(0, 2), "en baisse");
        assert_eq!(tendance(2, 2), "stable");
    }
}
