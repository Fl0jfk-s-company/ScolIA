//! EDT-232 : le compte des heures de l'année, pour les enseignements dus à l'année (voie professionnelle, périodes en entreprise).

use leptos::prelude::*;
use uuid::Uuid;

use ent_types::edt_heures::{HeuresAnnuellesDto, LigneHeuresAnnuellesDto};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};

use crate::modules::edt_atelier::modele::annee_par_defaut;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn heures(minutes: i64) -> String {
    let signe = if minutes < 0 { "-" } else { "" };
    let m = minutes.abs();
    match m % 60 {
        0 => format!("{signe}{} h", m / 60),
        r => format!("{signe}{} h {r:02}", m / 60),
    }
}

/// Ce que la ligne dit : dû, fait, placé, et ce qu'il reste à placer (ou le dépassement).
pub fn resume(l: &LigneHeuresAnnuellesDto) -> String {
    let ecart = l.dues_min - l.placees_min;
    let fin = match ecart {
        0 => "compte juste".to_string(),
        e if e > 0 => format!("il manque {}", heures(e)),
        e => format!("{} en plus", heures(-e)),
    };
    format!(
        "Dues {}, faites {}, à l'emploi du temps {} : {fin}",
        heures(l.dues_min),
        heures(l.faites_min),
        heures(l.placees_min)
    )
}

#[component]
pub fn HeuresAnnee() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    let annee = RwSignal::new(String::new());
    let semaines = RwSignal::new(String::new());
    let demande = RwSignal::new(None::<(Uuid, Option<u32>)>);
    let donnees = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                Some((a, n)) => session::client().edt_heures_annuelles(a, n).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let voir = move |_| {
        demande.set(
            Uuid::parse_str(&annee.get_untracked())
                .ok()
                .map(|a| (a, semaines.get_untracked().trim().parse().ok())),
        );
    };
    view! {
        <section class="ra-section" aria-labelledby="edt-heures">
            <h2 id="edt-heures" class="vs-section-titre">"Heures de l'année"</h2>
            {move || match annees.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des années…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    if annee.get_untracked().is_empty() {
                        annee.set(annee_par_defaut(&l));
                    }
                    let options = l.iter().map(|a| (a.id.to_string(), a.libelle.clone())).collect::<Vec<_>>();
                    view! { <Selection id="edt-heures-annee" libelle="Année" valeur=annee options=options/> }.into_any()
                }
            }}
            <ChampTexte id="edt-heures-semaines" libelle="Semaines de cours dans l'année (36 si vide)" genre="number" valeur=semaines/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(voir)>"Faire le compte"</Bouton>
            {move || match donnees.get() {
                Some(Ok(Some(d))) => liste(d).into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}

fn liste(d: HeuresAnnuellesDto) -> impl IntoView {
    if d.lignes.is_empty() {
        return view! { <p>"Aucun cours avec un volume hebdomadaire cette année."</p> }.into_any();
    }
    view! {
        <p class="texte-attenue">{format!("Sur {} semaines. Les séances d'une classe en entreprise ne comptent pas.", d.semaines)}</p>
        <ul>
            {d.lignes.into_iter().map(|l| view! {
                <li>
                    <strong>{format!("{} · {}", l.public, l.cours)}</strong>
                    {(!l.intervenants.is_empty()).then(|| format!(" ({})", l.intervenants.join(", ")))}
                    <br/>{resume(&l)}
                </li>
            }).collect_view()}
        </ul>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_resume_dit_le_manque_et_le_depassement() {
        let mut l = LigneHeuresAnnuellesDto {
            cours_id: Uuid::nil(),
            public: "1 MELEC".into(),
            cours: "Atelier".into(),
            intervenants: vec![],
            dues_min: 6000,
            faites_min: 0,
            placees_min: 5430,
        };
        assert!(resume(&l).ends_with("il manque 9 h 30"));
        l.placees_min = 6060;
        assert!(resume(&l).ends_with("1 h en plus"));
    }
}
