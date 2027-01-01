//! « Ma classe » (AS-237) : le professeur principal voit, par élève, les demi-journées, les retards et la tendance du
//! mois. Aucun motif. Rien ne s'affiche à qui n'est pas professeur principal.

use ent_types::assiduite::LigneMaClasseDto;
use ent_types::pilotage::MaClassePilotageDto;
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
    // La comparaison parcourt tout le niveau : elle ne se calcule qu'à l'ouverture du volet.
    let ouvert = RwSignal::new(false);
    let comparaison = LocalResource::new(move || {
        let voulu = ouvert.get();
        async move {
            if voulu {
                Some(session::client().pil_ma_classe().await.unwrap_or_default())
            } else {
                None
            }
        }
    });
    view! {
        {move || liste.get().filter(|l| !l.is_empty()).map(liste_vue)}
        {move || liste.get().is_some_and(|l| !l.is_empty()).then(|| view! {
            <details class="ra-section" prop:open=move || ouvert.get_untracked() on:toggle=move |_| ouvert.set(true)>
                <summary>"Ma classe face au niveau"</summary>
                {move || match comparaison.get().flatten() {
                    Some(l) => l.into_iter().map(comparaison_vue).collect_view().into_any(),
                    None => view! { <p>"Calcul en cours…"</p> }.into_any(),
                }}
            </details>
        })}
    }
}

fn chiffre(v: Option<f64>) -> String {
    v.map_or_else(|| "—".to_string(), |v| format!("{v:.1}").replace('.', ","))
}

/// IND-136, IND-137 : la classe face à son niveau, sans nom.
fn comparaison_vue(c: MaClassePilotageDto) -> impl IntoView {
    let periode = c
        .periode
        .clone()
        .map(|p| format!(" Résultats publiés : {p}."))
        .unwrap_or_default();
    let lignes = c.assiduite.into_iter().chain(c.resultats);
    view! {
        <section>
            <h3>{c.classe.clone()}</h3>
            <p>{format!("{} élèves dans la classe, {} dans le niveau.{periode} Un tiret signale un effectif trop petit.", c.effectif, c.effectif_niveau)}</p>
            <table class="fgc-tableau">
                <caption class="ui-sr">"Moyennes par élève, classe et niveau"</caption>
                <thead><tr><th scope="col">"Mesure ou discipline"</th><th scope="col">"Classe"</th><th scope="col">"Niveau"</th></tr></thead>
                <tbody>
                    {lignes.map(|l| view! { <tr><th scope="row">{l.libelle}</th><td>{chiffre(l.classe)}</td><td>{chiffre(l.niveau)}</td></tr> }).collect_view()}
                </tbody>
            </table>
        </section>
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
