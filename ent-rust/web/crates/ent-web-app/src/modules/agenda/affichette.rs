//! Affichette de salle (socle 19, lot AG3, AGD-247) : la semaine d'une salle à coller sur la porte. Elle est lue par
//! n'importe qui : des heures, la classe et la matière, jamais un nom ni un motif.

use chrono::NaiveDate;
use ent_types::agenda::PlanningSalle;
use ent_web_ui::{Bouton, Variante};
use leptos::prelude::*;

use crate::noyau::temps::date_longue;

/// Par jour : les occupations dans l'ordre, sans doublon.
pub fn lignes(p: &PlanningSalle) -> Vec<(NaiveDate, Vec<String>)> {
    let mut brutes = Vec::new();
    for c in &p.cours {
        let quoi = match &c.matiere {
            Some(m) => format!("{} · {m}", c.classe),
            None => c.classe.clone(),
        };
        brutes.push((c.jour, c.heure_debut, c.heure_fin, quoi));
    }
    for r in p.reservations.iter().filter(|r| r.statut == "confirmee") {
        brutes.push((r.jour, r.heure_debut, r.heure_fin, "Réservée".to_string()));
    }
    for i in &p.indisponibles {
        brutes.push((
            i.jour,
            i.heure_debut,
            i.heure_fin,
            "Indisponible".to_string(),
        ));
    }
    brutes.sort();
    brutes.dedup();
    let mut jours: Vec<(NaiveDate, Vec<String>)> = Vec::new();
    for (jour, debut, fin, quoi) in brutes {
        if jours.last().is_none_or(|(j, _)| *j != jour) {
            jours.push((jour, Vec::new()));
        }
        let ligne = format!("{}–{} {quoi}", debut.format("%H:%M"), fin.format("%H:%M"));
        jours.last_mut().expect("jour ajouté").1.push(ligne);
    }
    jours
}

#[component]
pub fn Affichette(planning: PlanningSalle) -> impl IntoView {
    let ouverte = RwSignal::new(false);
    let titre = planning.salle_libelle.clone();
    let jours = StoredValue::new(lignes(&planning));
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.update(|o| *o = !*o))>
            "Affichette de porte"
        </Bouton>
        {move || ouverte.get().then(|| view! {
            <article class="agd-affichette">
                <h2>{titre.clone()}</h2>
                {jours.get_value().into_iter().map(|(jour, l)| view! {
                    <h3>{date_longue(jour)}</h3>
                    <ul>{l.into_iter().map(|x| view! { <li>{x}</li> }).collect_view()}</ul>
                }).collect_view()}
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| super::imprimer())>"Imprimer"</Bouton>
            </article>
        })}
    }
}
