//! EQ097 : un mot au carnet pour toute une classe. Toute la classe est cochée, l'auteur retire qui il veut
//! (ou ne garde qu'un élève), relit et confirme. Un mot par élève, chacun avec sa propre signature.

use std::collections::BTreeSet;

use ent_web_api::MotDeClasseBody;
use ent_web_ui::{
    Alerte, Bouton, Dialogue, EnTetePage, Niveau, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::traiter_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Types de mot écrits par le personnel (valeur envoyée, libellé).
const TYPES: [(&str, &str); 7] = [
    ("information", "Information"),
    ("autorisation", "Autorisation"),
    ("demande_rdv", "Demande de rendez-vous"),
    ("oubli", "Oubli"),
    ("retard", "Retard"),
    ("observation:travail", "Observation sur le travail"),
    (
        "observation:comportement",
        "Observation sur le comportement",
    ),
];

/// « observation:travail » devient le type « observation » et sa catégorie.
pub fn type_et_categorie(choix: &str) -> (String, Option<String>) {
    match choix.split_once(':') {
        Some((t, c)) => (t.into(), Some(c.into())),
        None => (choix.into(), None),
    }
}

/// Phrase du bilan : ce qui est parti, et ce qui ne l'est pas.
pub fn phrase_bilan(ecrits: usize, refuses: &[String]) -> String {
    let parti = match ecrits {
        0 => "Aucun mot n'a été écrit.".to_string(),
        1 => "Le mot est écrit pour 1 élève.".to_string(),
        n => format!("Le mot est écrit pour {n} élèves."),
    };
    if refuses.is_empty() {
        parti
    } else {
        format!(
            "{parti} Il n'a pas pu l'être pour : {}.",
            refuses.join(", ")
        )
    }
}

#[component]
pub fn PageMotDeClasse() -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().mes_classes(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    let eleves = RwSignal::new(Vec::<(Uuid, String)>::new());
    let retenus = RwSignal::new(BTreeSet::<Uuid>::new());
    let nature = RwSignal::new("information".to_string());
    let corps = RwSignal::new(String::new());
    let signature = RwSignal::new(false);
    let responsables = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let bilan = RwSignal::new(None::<String>);
    let confirmation = RwSignal::new(false);
    let en_envoi = RwSignal::new(false);

    Effect::new(move |_| {
        let Ok(id) = classe.get().parse::<Uuid>() else {
            eleves.set(Vec::new());
            retenus.set(BTreeSet::new());
            return;
        };
        spawn_local(async move {
            match session::client().classe(id, aujourdhui()).await {
                Ok(d) => {
                    // La réponse d'une classe qui n'est plus choisie est ignorée.
                    if classe.get_untracked() != id.to_string() {
                        return;
                    }
                    let liste: Vec<(Uuid, String)> = d
                        .eleves
                        .into_iter()
                        .map(|e| (e.id, format!("{} {}", e.nom, e.prenom)))
                        .collect();
                    retenus.set(liste.iter().map(|e| e.0).collect());
                    eleves.set(liste);
                    erreur.set(None);
                }
                Err(e) => erreur.set(Some(traiter_echec(&e))),
            }
        });
    });

    let relire = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        bilan.set(None);
        if retenus.with(BTreeSet::is_empty) {
            erreur.set(Some("Choisissez une classe et au moins un élève.".into()));
        } else if corps.with(|c| c.trim().is_empty()) {
            erreur.set(Some("Écrivez le texte du mot.".into()));
        } else {
            erreur.set(None);
            confirmation.set(true);
        }
    };
    let envoyer = Callback::new(move |_| {
        if en_envoi.get_untracked() {
            return;
        }
        en_envoi.set(true);
        confirmation.set(false);
        let (type_mot, categorie) = type_et_categorie(&nature.get_untracked());
        let demande = MotDeClasseBody {
            eleve_ids: retenus.get_untracked().into_iter().collect(),
            type_mot,
            categorie,
            corps: corps.get_untracked(),
            signature_requise: signature.get_untracked(),
            responsables_seulement: responsables.get_untracked(),
        };
        spawn_local(async move {
            match session::client().ecrire_mot_classe(&demande).await {
                Ok(r) => {
                    let refuses: Vec<String> = eleves.with_untracked(|l| {
                        l.iter()
                            .filter(|e| r.non_ecrits.contains(&e.0))
                            .map(|e| e.1.clone())
                            .collect()
                    });
                    bilan.set(Some(phrase_bilan(r.ecrits.len(), &refuses)));
                    // Seuls les élèves refusés restent cochés : un second envoi ne double aucun mot.
                    retenus.set(r.non_ecrits.into_iter().collect());
                    if retenus.with_untracked(BTreeSet::is_empty) {
                        corps.set(String::new());
                    }
                }
                Err(e) => erreur.set(Some(traiter_echec(&e))),
            }
            en_envoi.set(false);
        });
    });

    view! {
        <Title text="Mot à une classe"/>
        <EnTetePage titre="Mot à une classe" sous_titre="Un mot au carnet de chaque élève coché."/>
        {move || erreur.get().map(|t| view! { <Alerte niveau=Niveau::Erreur titre=t/> })}
        {move || bilan.get().map(|t| view! { <Alerte niveau=Niveau::Info titre=t/> })}
        <form class="carte" on:submit=relire novalidate>
            {move || match classes.get() {
                None => view! { <Squelette libelle="Chargement des classes"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(liste)) => {
                    let mut options = vec![(String::new(), "Choisir une classe".to_string())];
                    options.extend(liste.into_iter().map(|c| (c.id.to_string(), c.libelle)));
                    view! { <Selection id="mot-classe" libelle="Classe" valeur=classe options=options requis=true/> }
                        .into_any()
                }
            }}
            <fieldset>
                <legend>
                    {move || format!("Élèves : {} sur {}", retenus.with(BTreeSet::len), eleves.with(Vec::len))}
                </legend>
                <For each=move || eleves.get() key=|e| e.0 let:e>
                    <label class="ui-case">
                        <input
                            type="checkbox"
                            prop:checked=move || retenus.with(|r| r.contains(&e.0))
                            on:change=move |ev| {
                                let coche = event_target_checked(&ev);
                                retenus
                                    .update(|r| {
                                        if coche { r.insert(e.0); } else { r.remove(&e.0); }
                                    });
                            }
                        />
                        " "
                        {e.1.clone()}
                    </label>
                </For>
            </fieldset>
            <Selection
                id="mot-type"
                libelle="Type de mot"
                valeur=nature
                options=TYPES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()
            />
            <ZoneTexte id="mot-texte" libelle="Texte du mot" valeur=corps requis=true/>
            <label class="ui-case">
                <input type="checkbox" prop:checked=move || signature.get()
                    on:change=move |ev| signature.set(event_target_checked(&ev))/>
                " Signature demandée aux familles"
            </label>
            <label class="ui-case">
                <input type="checkbox" prop:checked=move || responsables.get()
                    on:change=move |ev| responsables.set(event_target_checked(&ev))/>
                " Pour les responsables seulement (l'élève ne le voit pas)"
            </label>
            <button type="submit" class="ui-bouton ui-bouton--primaire" disabled=move || en_envoi.get()>
                "Relire avant d'envoyer"
            </button>
        </form>
        <Dialogue ouvert=confirmation titre="Envoyer ce mot ?" id="mot-confirmation">
            <p>{move || format!("Élèves concernés : {}.", retenus.with(BTreeSet::len))}</p>
            <p>{move || corps.get()}</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmation.set(false))>
                    "Modifier"
                </Bouton>
                <Bouton on_click=envoyer>"Envoyer le mot"</Bouton>
            </div>
        </Dialogue>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_choix_donne_le_type_et_sa_categorie() {
        assert_eq!(
            type_et_categorie("information"),
            ("information".into(), None)
        );
        assert_eq!(
            type_et_categorie("observation:travail"),
            ("observation".into(), Some("travail".into()))
        );
    }

    #[test]
    fn le_bilan_nomme_les_refus() {
        assert_eq!(phrase_bilan(30, &[]), "Le mot est écrit pour 30 élèves.");
        assert_eq!(
            phrase_bilan(1, &["Durand Léa".into()]),
            "Le mot est écrit pour 1 élève. Il n'a pas pu l'être pour : Durand Léa."
        );
    }
}
