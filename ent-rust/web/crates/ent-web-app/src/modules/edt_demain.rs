//! `/web/edt/demain` : ce qu'il faut préparer pour le lendemain (socle 10, lot T4). Le serveur
//! (`edt.demain_lire`) décide qui le voit.

use chrono::NaiveDate;
use ent_types::edt_t4::TableauDemainDto;
use ent_web_ui::{AccesRefuse, ChampTexte, EnTetePage, EtatVide, LienBouton, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Ce qui demande une action d'abord, puis l'information.
pub fn lignes(t: &TableauDemainDto) -> Vec<(&'static str, i64)> {
    let n = |l: usize| i64::try_from(l).unwrap_or(i64::MAX);
    let c = &t.changements;
    vec![
        ("Remplacements à décider", t.remplacements_a_faire),
        ("Salles fermées avec des cours", n(t.salles_fermees.len())),
        ("Cours non assurés", n(t.seances_non_assurees.len())),
        ("Professeurs absents", n(t.intervenants_absents.len())),
        ("Remplacements prévus", t.remplacements_faits),
        ("Cours annulés", c.annulees),
        ("Cours déplacés", c.deplacees),
        ("Cours modifiés", c.modifiees),
        ("Cours ajoutés", c.ajoutees),
        ("Cours neutralisés", c.neutralisees),
    ]
}

#[component]
pub fn PageDemainEdt() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Préparer demain"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Préparer demain".to_string()
            sous_titre="Absences, remplacements, changements et élèves à accueillir en permanence.".to_string()
        />
        <p><LienBouton href="/web/edt/remplacements".to_string() variante=Variante::Secondaire>"Gérer les remplacements"</LienBouton>" "<LienBouton href="/web/edt/localiser".to_string() variante=Variante::Secondaire>"Où est… ?"</LienBouton></p>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Tableau/> }.into_any(),
        }}
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let tableau = LocalResource::new(move || {
        let j = NaiveDate::parse_from_str(&jour.get(), "%Y-%m-%d").ok();
        async move { session::client().tableau_demain(j).await }
    });
    view! {
        <ChampTexte id="dem-jour" libelle="Un autre jour (demain par défaut)" genre="date" valeur=jour/>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => view! {
                <section class="classe-section" aria-labelledby="dem-titre">
                    <h2 id="dem-titre">{format!("Le {}", t.jour.format("%d/%m/%Y"))}</h2>
                    <ul class="ui-liste">
                        {lignes(&t).into_iter().filter(|(_, n)| *n > 0).map(|(l, n)| view! {
                            <li class="ui-liste__element">{l}" : "<strong>{n}</strong></li>
                        }).collect_view()}
                    </ul>
                    {lignes(&t).iter().all(|(_, n)| *n == 0).then(|| view! {
                        <EtatVide titre="Rien à signaler" message="Aucune absence ni changement pour ce jour."/>
                    })}
                    {(!t.permanences.is_empty()).then(|| view! {
                        <h3>"Permanence"</h3>
                        <ul class="ui-liste">
                            {t.permanences.iter().map(|p| view! {
                                <li class="ui-liste__element">{format!("{}-{} : {} élève(s) sans cours", p.heure_debut.format("%H:%M"), p.heure_fin.format("%H:%M"), p.effectif)}</li>
                            }).collect_view()}
                        </ul>
                    })}
                </section>
            }.into_any(),
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ce_qui_attend_une_decision_vient_en_tete() {
        let t = TableauDemainDto {
            jour: NaiveDate::from_ymd_opt(2027, 1, 4).unwrap(),
            intervenants_absents: vec![],
            seances_non_assurees: vec![],
            remplacements_faits: 1,
            remplacements_a_faire: 2,
            salles_fermees: vec![],
            changements: Default::default(),
            permanences: vec![],
        };
        assert_eq!(lignes(&t)[0], ("Remplacements à décider", 2));
    }
}
