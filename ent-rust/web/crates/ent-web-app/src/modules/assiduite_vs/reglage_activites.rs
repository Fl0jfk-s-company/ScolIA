//! Réglage de l'appel hors cours (`assiduite.regle_gerer`) : quelles activités sont appelées, et si leur appel est
//! réservé à la vie scolaire. Affiché en bas de la page Permanence ; le serveur revérifie le droit.

use ent_types::assiduite::ActiviteAppeleeDto;
use ent_web_ui::{Bouton, Case, Squelette, Variante};
use leptos::prelude::*;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Dans l'ordre de la journée, avec le nom que lit l'établissement.
const ACTIVITES: [(&str, &str); 5] = [
    ("permanence", "Permanence"),
    ("etude", "Étude"),
    ("cdi", "CDI"),
    ("demi_pension", "Demi-pension"),
    ("accompagnement", "Accompagnement"),
];

pub fn libelle_activite(code: &str) -> &'static str {
    ACTIVITES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Autre activité", |(_, l)| l)
}

/// L'accompagnement est déjà confié à des personnes désignées : la case n'y change rien, elle n'est pas proposée.
pub fn reservable(code: &str) -> bool {
    code != "accompagnement"
}

/// Range les activités dans l'ordre de l'écran ; une activité inconnue de l'écran passe à la fin.
pub fn ranger(mut l: Vec<ActiviteAppeleeDto>) -> Vec<ActiviteAppeleeDto> {
    l.sort_by_key(|a| {
        ACTIVITES
            .iter()
            .position(|(c, _)| *c == a.type_activite)
            .unwrap_or(ACTIVITES.len())
    });
    l
}

/// Seules les activités modifiées partent au serveur.
pub fn changements(
    avant: &[ActiviteAppeleeDto],
    apres: Vec<ActiviteAppeleeDto>,
) -> Vec<ActiviteAppeleeDto> {
    apres.into_iter().filter(|a| !avant.contains(a)).collect()
}

/// Section visible seulement avec le droit de régler l'assiduité.
#[component]
pub fn ReglageActivites() -> impl IntoView {
    let moteur = use_droits_moteur();
    let permis = Memo::new(move |_| moteur.get().a("assiduite.regle_gerer"));
    view! { {move || permis.get().then(|| view! { <SectionReglage/> })} }
}

#[component]
fn SectionReglage() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().activites_appelees().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="pile carte" aria-labelledby="perm-reglage">
            <h2 id="perm-reglage" class="vs-section-titre">"Réglages de l'appel hors cours"</h2>
            <p>"Toute activité organisée pendant le temps scolaire demande un appel. Cochez celles que vous appelez dans ENT."</p>
            <p class="texte-attenue">
                "« Réservé à la vie scolaire » : un professeur n'ouvre l'appel que pour ses propres élèves. Décochez la case si vos professeurs surveillent aussi les autres."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <FormulaireActivites activites=ranger(l) ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireActivites(activites: Vec<ActiviteAppeleeDto>, ecriture: Ecriture) -> impl IntoView {
    let cases: Vec<(String, RwSignal<bool>, RwSignal<bool>)> = activites
        .iter()
        .map(|a| {
            (
                a.type_activite.clone(),
                RwSignal::new(a.active),
                RwSignal::new(a.reserve_vie_scolaire),
            )
        })
        .collect();
    let lignes = cases.clone();
    let etat = StoredValue::new((activites, cases));
    let enregistrer = move |_| {
        let a_envoyer = etat.with_value(|(avant, cases)| {
            let apres = cases
                .iter()
                .map(|(code, active, reserve)| ActiviteAppeleeDto {
                    type_activite: code.clone(),
                    active: active.get_untracked(),
                    reserve_vie_scolaire: reserve.get_untracked(),
                })
                .collect();
            changements(avant, apres)
        });
        ecriture.lancer(async move {
            if a_envoyer.is_empty() {
                return Ok("Aucun réglage modifié.".to_string());
            }
            for a in &a_envoyer {
                session::client().regler_activite_appelee(a).await?;
            }
            Ok("Réglages enregistrés.".to_string())
        });
    };
    view! {
        {lignes.into_iter().map(|(code, active, reserve)| {
            let nom = libelle_activite(&code);
            view! {
                <fieldset class="perm-reglage">
                    <legend>{nom}</legend>
                    <Case id=format!("perm-appel-{code}") libelle="Appel fait" coche=active/>
                    {reservable(&code).then(|| view! {
                        <Case id=format!("perm-reserve-{code}") libelle="Réservé à la vie scolaire" coche=reserve
                            desactive=Signal::derive(move || !active.get())/>
                    })}
                </fieldset>
            }
        }).collect_view()}
        <div>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>
                "Enregistrer les réglages"
            </Bouton>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activite(code: &str, active: bool, reserve: bool) -> ActiviteAppeleeDto {
        ActiviteAppeleeDto {
            type_activite: code.into(),
            active,
            reserve_vie_scolaire: reserve,
        }
    }

    #[test]
    fn seules_les_activites_modifiees_partent() {
        let avant = vec![
            activite("permanence", true, true),
            activite("cdi", false, true),
        ];
        assert!(changements(&avant, avant.clone()).is_empty());
        let apres = vec![
            activite("permanence", true, false),
            activite("cdi", false, true),
        ];
        assert_eq!(
            changements(&avant, apres),
            vec![activite("permanence", true, false)]
        );
    }

    #[test]
    fn chaque_activite_du_serveur_a_un_nom_et_un_rang() {
        let l = ranger(
            [
                "accompagnement",
                "cdi",
                "demi_pension",
                "etude",
                "permanence",
            ]
            .iter()
            .map(|c| activite(c, true, true))
            .collect(),
        );
        assert_eq!(l[0].type_activite, "permanence");
        for a in &l {
            assert_ne!(libelle_activite(&a.type_activite), "Autre activité");
        }
        assert!(!reservable("accompagnement") && reservable("permanence"));
    }
}
