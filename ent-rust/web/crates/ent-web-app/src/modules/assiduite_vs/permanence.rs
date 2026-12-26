//! Permanence : la liste des élèves sans cours à l'heure choisie est calculée depuis l'emploi du temps. Le
//! surveillant coche les absents, puis fait l'appel. Le serveur décide de la liste et des droits.

use ent_types::assiduite::PointerLigneBody;
use ent_types::sorties::PermanenceAttenduDto;
use ent_web_ui::{Bouton, Case, ChampTexte, EnTetePage, EtatVide, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

use super::reglage_activites::ReglageActivites;

pub fn libelle_raison(code: &str) -> &'static str {
    match code {
        "debut" => "avant son premier cours",
        "fin" => "après son dernier cours",
        _ => "entre deux cours",
    }
}

/// `HH:MM` bien formés et dans l'ordre.
pub fn heures_valides(debut: &str, fin: &str) -> bool {
    let h = |s: &str| chrono::NaiveTime::parse_from_str(s, "%H:%M").ok();
    matches!((h(debut), h(fin)), (Some(d), Some(f)) if d < f)
}

#[component]
pub fn PagePermanence() -> impl IntoView {
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let demande = RwSignal::new(None::<(String, String)>);
    let erreur = RwSignal::new(None::<String>);
    let liste = LocalResource::new(move || {
        let d = demande.get();
        async move {
            match d {
                None => None,
                Some((d, f)) => Some(
                    session::client()
                        .permanence_attendus(aujourdhui(), &d, &f)
                        .await,
                ),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| demande.set(None)));
    let chercher = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (d, f) = (debut.get_untracked(), fin.get_untracked());
        if heures_valides(&d, &f) {
            erreur.set(None);
            demande.set(Some((d, f)));
        } else {
            erreur.set(Some(
                "Indiquez une heure de début puis une heure de fin.".into(),
            ));
        }
    };
    view! {
        <Title text="Permanence"/>
        <EnTetePage
            titre="Permanence".to_string()
            sous_titre="Les élèves sans cours à l'heure choisie, aujourd'hui.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <form on:submit=chercher novalidate=true>
            <ChampTexte id="perm-debut" libelle="De" valeur=debut genre="time" requis=true/>
            <ChampTexte id="perm-fin" libelle="À" valeur=fin genre="time" requis=true/>
            {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
            <Bouton variante=Variante::Secondaire soumettre=true>"Voir la liste"</Bouton>
        </form>
        {move || match (demande.get(), liste.get().flatten()) {
            (None, _) => ().into_any(),
            (Some(_), None) => view! { <Squelette lignes=5 libelle="Calcul de la liste…"/> }.into_any(),
            (Some(_), Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            (Some(_), Some(Ok(l))) if l.eleves.is_empty() && l.non_affiches == 0 => view! {
                <EtatVide titre="Personne à attendre" message="Aucun élève sans cours à cette heure selon l'emploi du temps."/>
            }.into_any(),
            (Some((d, f)), Some(Ok(l))) => view! {
                {(l.non_affiches > 0).then(|| view! { <p role="alert">{phrase_non_affiches(l.non_affiches)}</p> })}
                <ListeAppel eleves=l.eleves debut=d fin=f ecriture=ecriture/>
            }.into_any(),
        }}
        <ReglageActivites/>
    }
}

/// Le surveillant doit savoir qu'il lui manque quelqu'un à compter.
pub fn phrase_non_affiches(n: usize) -> String {
    format!("{n} élève(s) non affiché(s) : fiche protégée. Comptez-les et voyez la vie scolaire.")
}

#[component]
fn ListeAppel(
    eleves: Vec<PermanenceAttenduDto>,
    debut: String,
    fin: String,
    ecriture: Ecriture,
) -> impl IntoView {
    let total = eleves.len();
    let coches: Vec<(Uuid, RwSignal<bool>)> = eleves
        .iter()
        .map(|e| (e.eleve_id, RwSignal::new(false)))
        .collect();
    let absents = StoredValue::new(coches.clone());
    let heures = StoredValue::new((debut, fin));
    let faire = move |_| {
        let (d, f) = heures.get_value();
        let ids: Vec<Uuid> = absents.with_value(|l| l.iter().map(|(id, _)| *id).collect());
        let manquants: Vec<Uuid> = absents.with_value(|l| {
            l.iter()
                .filter(|(_, c)| c.get_untracked())
                .map(|(id, _)| *id)
                .collect()
        });
        ecriture.lancer(async move {
            let client = session::client();
            let appel = client.ouvrir_permanence(aujourdhui(), &d, &f, &ids).await?;
            for eleve_id in &manquants {
                client
                    .pointer_ligne(
                        appel.id,
                        &PointerLigneBody {
                            eleve_id: *eleve_id,
                            etat: "absent".into(),
                            minutes: None,
                            lieu_code: None,
                        },
                    )
                    .await?;
            }
            client.valider_appel_v2(appel.id, true).await?;
            Ok(format!("Appel fait : {} absent(s).", manquants.len()))
        });
    };
    view! {
        <p role="status">{format!("{total} élève(s) attendu(s). Cochez les absents.")}</p>
        <ul class="ui-liste">
            {eleves.into_iter().zip(coches).map(|(e, (id, coche))| {
                let libelle = format!(
                    "{} ({}) : {}",
                    e.eleve_nom,
                    e.classe.unwrap_or_default(),
                    libelle_raison(&e.raison),
                );
                view! {
                    <li class="ui-liste__element">
                        <Case id=format!("perm-{id}") libelle=libelle coche=coche/>
                    </li>
                }
            }).collect_view()}
        </ul>
        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(faire)>
            "Faire l'appel"
        </Bouton>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_heures_sont_controlees() {
        assert!(heures_valides("10:00", "11:00"));
        assert!(!heures_valides("11:00", "10:00"));
        assert!(!heures_valides("", "11:00"));
    }
}
