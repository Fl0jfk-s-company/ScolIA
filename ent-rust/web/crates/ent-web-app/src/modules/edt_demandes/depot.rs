//! « Nouvelle demande » (EDT-180 à 183) : le professeur part d'un de ses cours.

use ent_types::edt_t3::SeanceDuJourDto;
use ent_web_api::DepotDemandeApi;
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::edt_perturbations::modele::date;
use crate::modules::edt_seances::modele::{heure, ligne};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

use super::modele::{forme_depot, libelle_conflit, NATURES_DEPOT};

type Options = Vec<(String, String)>;

fn choisir() -> (String, String) {
    (String::new(), "Choisir…".to_string())
}

fn options_seances(l: &[SeanceDuJourDto]) -> Options {
    std::iter::once(choisir())
        .chain(l.iter().map(|s| (s.id.to_string(), ligne(s))))
        .collect()
}

#[component]
pub fn NouvelleDemande(moi: Uuid, deposee: Callback<()>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <section class="edtd-reglage" aria-labelledby="edtd-nouvelle">
            <h2 id="edtd-nouvelle" class="vs-section-titre">"Nouvelle demande"</h2>
            {move || if ouvert.get() {
                view! { <Formulaire moi=moi deposee=deposee/> }.into_any()
            } else {
                view! {
                    <Bouton on_click=Callback::new(move |_| ouvert.set(true))>
                        "Demander un changement sur un de mes cours"
                    </Bouton>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn Formulaire(moi: Uuid, deposee: Callback<()>) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    Effect::new(move |_| jour.set(aujourdhui().to_string()));
    let seance = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let [nouveau_jour, debut, fin, salle, jour_collegue, seance_collegue, raison] =
        [(); 7].map(|()| RwSignal::new(String::new()));
    let mes = LocalResource::new(move || {
        let j = date(&jour.get());
        async move {
            match j {
                Some(j) => session::client().seances_du_jour(j, None, Some(moi)).await,
                None => Ok(Vec::new()),
            }
        }
    });
    // Un autre jour : le cours choisi ne vaut plus.
    Effect::new(move |_| {
        jour.track();
        seance.set(String::new());
    });
    let choisie = Memo::new(move |_| {
        let id = Uuid::parse_str(&seance.get()).ok()?;
        mes.get()?.ok()?.into_iter().find(|s| s.id == id)
    });
    let salles = LocalResource::new(|| async { session::client().salles().await });
    let collegues = LocalResource::new(move || {
        let classe = choisie.get().and_then(|s| s.classe_id);
        let j = date(&jour_collegue.get());
        async move {
            match (classe, j) {
                (Some(c), Some(j)) => session::client()
                    .seances_du_jour(j, Some(c), None)
                    .await
                    .map(|l| {
                        l.into_iter()
                            .filter(|s| s.prof_user_id != moi)
                            .collect::<Vec<_>>()
                    }),
                _ => Ok(Vec::new()),
            }
        }
    });
    let ecr = Ecriture::nouveau(deposee);
    let envoyer = move |_| {
        let texte = |s: RwSignal<String>| Some(s.get_untracked()).filter(|x| !x.trim().is_empty());
        let depot = forme_depot(DepotDemandeApi {
            nature: nature.get_untracked(),
            seance_id: Uuid::parse_str(&seance.get_untracked()).unwrap_or_default(),
            nouveau_jour: date(&nouveau_jour.get_untracked()),
            heure_debut: heure(&debut.get_untracked()),
            heure_fin: heure(&fin.get_untracked()),
            lieu_id: Uuid::parse_str(&salle.get_untracked()).ok(),
            collegue_seance_id: Uuid::parse_str(&seance_collegue.get_untracked()).ok(),
            raison: texte(raison),
        });
        ecr.lancer(async move {
            let d = match depot {
                Ok(d) => d,
                Err(m) => return Ok(m),
            };
            let r = session::client().edt_deposer_demande(&d).await?;
            Ok(if r.appliquee {
                "Demande acceptée tout de suite : l'emploi du temps est à jour.".to_string()
            } else if r.conflits.is_empty() {
                "Demande envoyée.".to_string()
            } else {
                format!(
                    "Demande envoyée, à examiner : {}.",
                    r.conflits
                        .iter()
                        .map(libelle_conflit)
                        .collect::<Vec<_>>()
                        .join(" ; ")
                )
            })
        });
    };
    view! {
        <ChampTexte id="edtd-jour" libelle="Jour du cours" genre="date" valeur=jour/>
        {move || match mes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de vos cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Vous n'avez pas de cours ce jour-là."</p> }.into_any(),
            Some(Ok(l)) => view! { <Selection id="edtd-seance" libelle="Cours" valeur=seance options=options_seances(&l)/> }.into_any(),
        }}
        <Selection
            id="edtd-nature"
            libelle="Ce que vous demandez"
            valeur=nature
            options={
                std::iter::once(choisir())
                    .chain(NATURES_DEPOT.iter().map(|(c, n)| (c.to_string(), n.to_string())))
                    .collect::<Options>()
            }
        />
        {move || match nature.get().as_str() {
            "deplacement" | "rattrapage" => view! {
                <ChampTexte id="edtd-nj" libelle="Nouveau jour" genre="date" valeur=nouveau_jour/>
                <ChampTexte id="edtd-deb" libelle="Début" genre="time" valeur=debut/>
                <ChampTexte id="edtd-fin" libelle="Fin" genre="time" valeur=fin/>
            }.into_any(),
            "salle" => match salles.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des salles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salles.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let o: Options = std::iter::once(choisir())
                        .chain(l.into_iter().map(|s| (s.id.to_string(), s.libelle)))
                        .collect();
                    view! { <Selection id="edtd-salle" libelle="Salle souhaitée" valeur=salle options=o/> }.into_any()
                }
            },
            "echange" => view! {
                <ChampTexte id="edtd-jc" libelle="Jour du cours du collègue (même classe)" genre="date" valeur=jour_collegue/>
                {move || match collegues.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement des cours de la classe…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| collegues.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Choisissez votre cours et un jour où un collègue a la classe."</p> }.into_any(),
                    Some(Ok(l)) => view! { <Selection id="edtd-sc" libelle="Cours à échanger" valeur=seance_collegue options=options_seances(&l)/> }.into_any(),
                }}
            }.into_any(),
            _ => ().into_any(),
        }}
        <ChampTexte id="edtd-raison" libelle="Pourquoi (facultatif)" valeur=raison/>
        <Bouton variante=Variante::Primaire en_cours=ecr.en_cours on_click=Callback::new(envoyer)>"Envoyer la demande"</Bouton>
        <RetourEcriture ecriture=ecr/>
    }
}
