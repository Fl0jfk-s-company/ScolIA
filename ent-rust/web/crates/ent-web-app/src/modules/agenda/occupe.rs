//! Mes plages « occupé » (socle 19, lot AG2) : sans motif, elles évitent qu'on me propose ces heures.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::PlageOccupee;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_longue;

const JOURS: [&str; 7] = [
    "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
];

pub fn libelle(p: &PlageOccupee) -> String {
    let heures = format!("de {} à {}", p.debut.format("%H:%M"), p.fin.format("%H:%M"));
    match (p.jour_semaine, p.jour) {
        (Some(j), _) => format!(
            "Chaque {} {heures}",
            JOURS.get((j as usize).wrapping_sub(1)).unwrap_or(&"jour")
        ),
        (None, Some(d)) => format!("{} {heures}", date_longue(d)),
        _ => heures,
    }
}

/// `quand` : `1`..`7` pour chaque semaine, `date` pour un seul jour.
pub fn composer(quand: &str, jour: &str, debut: &str, fin: &str) -> Result<PlageOccupee, String> {
    let h = |t: &str| {
        NaiveTime::parse_from_str(t.trim(), "%H:%M").map_err(|_| "Heure invalide.".to_string())
    };
    let (jour_semaine, jour) = match quand.parse::<i16>() {
        Ok(j) => (Some(j), None),
        Err(_) => (
            None,
            Some(
                NaiveDate::parse_from_str(jour.trim(), "%Y-%m-%d")
                    .map_err(|_| "Choisissez la date.".to_string())?,
            ),
        ),
    };
    Ok(PlageOccupee {
        id: None,
        jour_semaine,
        jour,
        debut: h(debut)?,
        fin: h(fin)?,
    })
}

#[component]
pub fn PlagesOccupees() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().agenda_occupe().await });
    let quand = RwSignal::new("1".to_string());
    let (jour, debut, fin) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let mut options: Vec<(String, String)> = JOURS
        .iter()
        .enumerate()
        .map(|(i, j)| ((i + 1).to_string(), format!("Chaque {j}")))
        .collect();
    options.push(("date".to_string(), "Un seul jour".to_string()));
    view! {
        <details class="agd-occupe">
            <summary>"Mes plages occupées"</summary>
            <p class="texte-attenue">"Personne n'en voit le motif : il n'y en a pas. Ces heures ne vous sont plus proposées."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || liste.get().and_then(Result::ok).map(|l| view! {
                <ul>
                    {l.into_iter().map(|p| {
                        let id = p.id;
                        view! {
                            <li>
                                {libelle(&p)}" "
                                {id.map(|id| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().agenda_occupe_retirer(id).await?;
                                            Ok("Plage retirée.".to_string())
                                        }))>"Retirer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            <form on:submit=move |ev| {
                ev.prevent_default();
                match composer(&quand.get_untracked(), &jour.get_untracked(), &debut.get_untracked(), &fin.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(p) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().agenda_occupe_ajouter(&p).await?;
                            Ok("Plage ajoutée.".to_string())
                        });
                    }
                }
            }>
                <Selection id="occ-quand" libelle="Quand" valeur=quand options=options/>
                {move || (quand.get() == "date").then(|| view! { <ChampTexte id="occ-jour" libelle="Date" genre="date" valeur=jour/> })}
                <ChampTexte id="occ-debut" libelle="De" genre="time" valeur=debut requis=true/>
                <ChampTexte id="occ-fin" libelle="À" genre="time" valeur=fin requis=true/>
                {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton>
            </form>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_et_libelle() {
        let p = composer("2", "", "08:00", "10:00").unwrap();
        assert_eq!(libelle(&p), "Chaque mardi de 08:00 à 10:00");
        assert!(composer("date", "", "08:00", "10:00").is_err());
        assert!(composer("1", "", "x", "10:00").is_err());
    }
}
