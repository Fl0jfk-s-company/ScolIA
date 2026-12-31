//! Génération des cours depuis l'offre et la maquette (STR-56) et barrettes (STR-58).

use std::collections::{BTreeMap, HashSet};

use ent_types::structure_cours::{AlignementSaisieDto, CoursDto, RapportGenerationCoursDto};
use ent_web_ui::{Bouton, ChampTexte, Confirmation, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;

#[component]
pub(super) fn GenerationCours(annee: Signal<Option<Uuid>>, ecriture: Ecriture) -> impl IntoView {
    let rapport = RwSignal::new(None::<RapportGenerationCoursDto>);
    let erreur = RwSignal::new(None::<String>);
    let confirmer = RwSignal::new(false);
    let apercevoir = move |_| {
        let Some(id) = annee.get_untracked() else {
            return;
        };
        leptos::task::spawn_local(async move {
            match session::client().generer_cours(id, true).await {
                Ok(r) => {
                    erreur.set(None);
                    rapport.set(Some(r));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    };
    let generer = Callback::new(move |_| {
        let Some(id) = annee.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let r = session::client().generer_cours(id, false).await?;
            rapport.set(None);
            Ok(format!(
                "{} cours créé(s), {} déjà présent(s).",
                r.crees, r.deja_presents
            ))
        });
    });
    view! {
        <section class="ra-section" aria-labelledby="co-generer">
            <h2 id="co-generer" class="vs-section-titre">"Créer les cours depuis l'offre et la maquette"</h2>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(apercevoir)>"Voir ce qui sera créé"</Bouton>
            {move || erreur.get().map(|m| view! { <p role="alert">{m}</p> })}
            {move || rapport.get().map(|r| {
                let nouveaux: Vec<_> = r.cours.iter().filter(|c| !c.existe).cloned().collect();
                let n = nouveaux.len();
                view! {
                    <p role="status">{format!("{n} cours à créer, {} déjà présent(s).", r.deja_presents)}</p>
                    {(!r.offres_sans_public.is_empty()).then(|| view! {
                        <p class="ra-note">{format!(
                            "Sans classe ni groupe (à compléter dans l'offre) : {}.",
                            r.offres_sans_public.join(", ")
                        )}</p>
                    })}
                    <ul>
                        {nouveaux.into_iter().map(|c| {
                            let h = c.heures_hebdo.map(|h| format!(" · {h} h")).unwrap_or_else(|| " · volume à saisir".into());
                            view! { <li>{format!("{} — {}{h}", c.cible_code, c.libelle)}</li> }
                        }).collect_view()}
                    </ul>
                    {(n > 0).then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>
                            "Créer ces cours"
                        </Bouton>
                    })}
                }
            })}
            <Confirmation
                ouvert=confirmer
                id="co-generer-conf".to_string()
                titre="Créer les cours ?".to_string()
                message="Les cours existants ne sont pas modifiés. Les cours créés n'ont pas encore de professeur.".to_string()
                libelle_confirmer="Créer"
                on_confirmer=generer
            />
        </section>
    }
}

#[component]
pub(super) fn Barrettes(
    annee: Signal<Option<Uuid>>,
    cours: Vec<CoursDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let id = annee.get();
        version.get();
        async move {
            match id {
                Some(id) => session::client().alignements(id).await.unwrap_or_default(),
                None => Vec::new(),
            }
        }
    });
    let libelle = RwSignal::new(String::new());
    let choisis = RwSignal::new(HashSet::<Uuid>::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(annee_id) = annee.get_untracked() else {
            return;
        };
        let saisie = AlignementSaisieDto {
            annee_id,
            libelle: libelle.get_untracked().trim().to_string(),
            cours: choisis.get_untracked().into_iter().collect(),
        };
        if saisie.libelle.is_empty() || saisie.cours.len() < 2 {
            erreur.set(Some("Donnez un nom et cochez au moins deux cours.".into()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().creer_alignement(&saisie).await?;
            libelle.set(String::new());
            choisis.set(HashSet::new());
            version.update(|v| *v += 1);
            Ok("Barrette enregistrée.".to_string())
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="co-barrettes">
            <h2 id="co-barrettes" class="vs-section-titre">"Barrettes (cours à la même heure)"</h2>
            {move || liste.get().map(|l| {
                let mut groupes: BTreeMap<(String, Uuid), Vec<String>> = BTreeMap::new();
                for m in l {
                    groupes.entry((m.alignement, m.alignement_id)).or_default().push(format!("{} {}", m.cible_code, m.cours));
                }
                view! {
                    <ul class="ra-liste">
                        {groupes.into_iter().map(|((nom, id), membres)| view! {
                            <li>
                                <strong>{nom}</strong>{format!(" : {}", membres.join(", "))}
                                <Bouton
                                    variante=Variante::Discret
                                    en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| ecriture.lancer(async move {
                                        session::client().supprimer_alignement(id).await?;
                                        version.update(|v| *v += 1);
                                        Ok("Barrette supprimée.".to_string())
                                    }))
                                >
                                    "Supprimer"
                                </Bouton>
                            </li>
                        }).collect_view()}
                    </ul>
                }
            })}
            <form class="ra-formulaire" on:submit=envoyer novalidate>
                <ChampTexte id="co-barrette-nom" libelle="Nom (ex. LV2 4e)" valeur=libelle requis=true
                    erreur=Signal::derive(move || erreur.get())/>
                <fieldset>
                    <legend>"Cours réunis"</legend>
                    {cours.iter().map(|c| {
                        let id = c.id;
                        let texte = format!("{} — {}", c.cible_code, c.libelle);
                        view! {
                            <label>
                                <input type="checkbox"
                                    prop:checked=move || choisis.with(|s| s.contains(&id))
                                    on:change=move |_| choisis.update(|s| { if !s.remove(&id) { s.insert(id); } })
                                />
                                " " {texte}
                            </label>
                        }
                    }).collect_view()}
                </fieldset>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Créer la barrette"</Bouton>
            </form>
        </section>
    }
}
