//! Absences injustifiées des élèves boursiers (socle 12, lot AS11a) : jours cumulés depuis la rentrée, franchissement du
//! seuil de quinze jours et trimestre concerné (RA-28). ScolIA ne calcule aucune somme : la retenue est décidée par le chef
//! d'établissement (ou le DASEN pour le privé). Le serveur décide des droits (`bourses.gerer`).

use ent_web_api::{JoursInjustifiesBourse, ADRESSE_EXPORT_BOURSES_CSV};
use ent_web_ui::{Alerte, Badge, EnTetePage, EtatVide, Niveau, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;

/// « 16 jours (et une demi-journée), seuil franchi le 06/12/2026 (trimestre 2) ».
pub fn phrase(l: &JoursInjustifiesBourse) -> String {
    let mut s = format!("{} jour{}", l.jours, if l.jours > 1 { "s" } else { "" });
    if l.demi_journee_en_plus {
        s.push_str(" et une demi-journée");
    }
    if let (Some(d), Some(t)) = (l.franchi_le, l.trimestre_franchissement) {
        s.push_str(&format!(
            ", seuil franchi le {} (trimestre {t})",
            d.format("%d/%m/%Y")
        ));
    }
    s
}

#[component]
pub fn PageAbsencesBoursiers() -> impl IntoView {
    let seulement = RwSignal::new(true);
    let liste = LocalResource::new(move || {
        let s = seulement.get();
        async move { crate::noyau::session::client().absences_boursiers(s).await }
    });
    view! {
        <Title text="Absences des boursiers"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Absences injustifiées des boursiers".to_string()
            sous_titre="Jours cumulés depuis la rentrée ; au-delà de quinze jours, une retenue peut s'appliquer au trimestre du franchissement.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <p>
            <label>
                <input type="checkbox" prop:checked=move || seulement.get()
                    on:change=move |ev| seulement.set(event_target_checked(&ev))/>
                " Seulement les élèves qui ont franchi le seuil"
            </label>
            " "
            <a class="ui-bouton ui-bouton-secondaire" href=ADRESSE_EXPORT_BOURSES_CSV download="absences-boursiers.csv">"Exporter en CSV"</a>
        </p>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Personne à signaler" message="Aucun élève boursier n'est concerné."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|e| {
                        let href = format!("{}/eleves/{}", navigation::ASSIDUITE, e.eleve_id);
                        let p = phrase(&e);
                        let [t1, t2, t3] = e.par_trimestre;
                        view! {
                            <li>
                                <a href=href><strong>{e.eleve_nom.clone()}</strong></a>
                                " : " {p} " "
                                {e.depasse.then(|| view! { <Badge libelle="Seuil franchi" ton=TonEtat::Avertissement/> })}
                                <span class="texte-attenue">{format!(" · demi-journées par trimestre : {t1} / {t2} / {t3}")}</span>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <Alerte niveau=Niveau::Info titre="À savoir">
            <p>"Le décompte compte les demi-journées injustifiées (deux demi-journées font un jour). Les trimestres sont un repère fixe : août à novembre, décembre à février, mars à juillet."</p>
        </Alerte>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use uuid::Uuid;

    #[test]
    fn la_phrase_dit_les_jours_et_le_trimestre() {
        let mut l = JoursInjustifiesBourse {
            eleve_id: Uuid::nil(),
            eleve_nom: "Léa".into(),
            annee_scolaire: "2026-2027".into(),
            jusqu_au: NaiveDate::from_ymd_opt(2027, 1, 31).unwrap(),
            demi_journees: 33,
            jours: 16,
            demi_journee_en_plus: true,
            depasse: true,
            jours_au_dela: 1,
            trimestre_franchissement: Some(2),
            franchi_le: NaiveDate::from_ymd_opt(2026, 12, 6),
            par_trimestre: [20, 13, 0],
        };
        assert_eq!(
            phrase(&l),
            "16 jours et une demi-journée, seuil franchi le 06/12/2026 (trimestre 2)"
        );
        l.jours = 1;
        l.demi_journee_en_plus = false;
        l.franchi_le = None;
        assert_eq!(phrase(&l), "1 jour");
    }
}
