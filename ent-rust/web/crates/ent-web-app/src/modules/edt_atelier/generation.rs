//! Calcul automatique d'une proposition (lots T8b et T16). Le calcul tourne sur le serveur ; l'écran suit son avancée et
//! propose d'ouvrir le brouillon obtenu. Rien n'est publié.

use ent_types::edt_t8::{GenerationEdtDto, GenererEdtBody};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use super::modele::{bilan_generation, en_heures, raison_manque, reglage_saisi};

/// `voir` reçoit la version proposée, quand on demande à l'ouvrir.
#[component]
pub fn GenerationAutomatique(annee: Uuid, version: Uuid, voir: Callback<Uuid>) -> impl IntoView {
    let mode = RwSignal::new("completer".to_string());
    // Le calcul suivi : celui qu'on vient de lancer, sinon le dernier lancé sur cette version.
    let suivi = RwSignal::new(None::<Uuid>);
    let calcul = LocalResource::new(move || {
        let connu = suivi.get();
        async move {
            let c = session::client();
            let id = match connu {
                Some(id) => Some(id),
                None => c
                    .generations_edt(annee)
                    .await?
                    .into_iter()
                    .find(|g| g.version_source_id == version)
                    .map(|g| g.id),
            };
            match id {
                Some(id) => c.generation_edt(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    // Tant que le calcul tourne, on redemande son état toutes les deux secondes.
    Effect::new(move |_| {
        if matches!(calcul.get(), Some(Ok(Some(ref g))) if g.etat == "en_calcul") {
            set_timeout(move || calcul.refetch(), std::time::Duration::from_secs(2));
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let lancer = move |_| {
        let b = GenererEdtBody {
            mode: mode.get_untracked(),
            graine: None,
        };
        ecr.lancer(async move {
            let g = session::client().generer_edt(version, &b).await?;
            suivi.set(Some(g.id));
            Ok("Calcul lancé.".to_string())
        });
    };
    // « Essayer autrement » : une autre graine donne un autre emploi du temps.
    let autrement = move |_| {
        let graine = chrono::Utc::now().timestamp();
        let b = GenererEdtBody {
            mode: mode.get_untracked(),
            graine: Some(graine),
        };
        ecr.lancer(async move {
            let g = session::client().generer_edt(version, &b).await?;
            suivi.set(Some(g.id));
            Ok("Nouvel essai lancé.".to_string())
        });
    };
    let options = vec![
        (
            "completer".to_string(),
            "Placer seulement ce qui manque".to_string(),
        ),
        (
            "reparer".to_string(),
            "Réparer en déplaçant le moins possible".to_string(),
        ),
        (
            "recalculer".to_string(),
            "Tout recalculer, sauf les cours verrouillés".to_string(),
        ),
    ];
    view! {
        <section class="classe-section">
            <h2>"Calcul automatique"</h2>
            <p class="texte-attenue">"Le résultat est une proposition dans un nouveau brouillon. Ce brouillon-ci ne change pas et rien n'est publié."</p>
            <RetourEcriture ecriture=ecr/>
            <ReglageJournees/>
            <Selection id="atl-gen-mode" libelle="Que faire ?" valeur=mode options=options/>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(lancer)>"Calculer une proposition"</Bouton>
            {move || match calcul.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement du calcul…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| calcul.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(g))) => view! {
                    <Resultat calcul=g voir=voir/>
                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(autrement)>"Essayer une autre proposition"</Bouton>
                }.into_any(),
            }}
        </section>
    }
}

/// Pause de midi et longueur des journées, pour tout l'établissement.
#[component]
fn ReglageJournees() -> impl IntoView {
    let reglage = LocalResource::new(|| async { session::client().reglage_calcul_edt().await });
    view! {
        {move || match reglage.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
            Some(Ok(r)) => {
                let pause_eleves = RwSignal::new(r.pause_eleves.to_string());
                let pause_profs = RwSignal::new(r.pause_profs.to_string());
                let jour_eleves = RwSignal::new(en_heures(r.amplitude_eleves));
                let jour_profs = RwSignal::new(en_heures(r.amplitude_profs));
                let obligatoire = RwSignal::new(r.obligatoire);
                let ecr = Ecriture::nouveau(Callback::new(|_| {}));
                let enregistrer = move |_| {
                    let saisie = reglage_saisi(
                        &pause_eleves.get_untracked(),
                        &pause_profs.get_untracked(),
                        &jour_eleves.get_untracked(),
                        &jour_profs.get_untracked(),
                        obligatoire.get_untracked(),
                    );
                    ecr.lancer(async move {
                        let r = saisie.map_err(ent_web_api::ApiError::Invalide)?;
                        session::client().ecrire_reglage_calcul_edt(&r).await?;
                        Ok("Réglage enregistré.".to_string())
                    });
                };
                view! {
                    <details>
                        <summary>"Pause de midi et longueur des journées"</summary>
                        <p class="texte-attenue">"0 retire la limite. Une contrainte saisie pour un niveau ou une classe l'emporte."</p>
                        <RetourEcriture ecriture=ecr/>
                        <ChampTexte id="atl-pause-eleves" libelle="Pause de midi des élèves (minutes)" valeur=pause_eleves/>
                        <ChampTexte id="atl-pause-profs" libelle="Pause de midi des professeurs (minutes)" valeur=pause_profs/>
                        <ChampTexte id="atl-jour-eleves" libelle="Journée maximale des élèves (heures)" valeur=jour_eleves/>
                        <ChampTexte id="atl-jour-profs" libelle="Journée maximale des professeurs (heures)" valeur=jour_profs/>
                        <Case id="atl-obligatoire" libelle="Obligatoire : ne jamais dépasser, quitte à laisser des cours sans place" coche=obligatoire/>
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(enregistrer)>"Enregistrer le réglage"</Bouton>
                    </details>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Resultat(calcul: GenerationEdtDto, voir: Callback<Uuid>) -> impl IntoView {
    let titre = bilan_generation(&calcul);
    let niveau = match calcul.etat.as_str() {
        "en_calcul" => Niveau::Info,
        "terminee" if calcul.non_placees == 0 => Niveau::Succes,
        "terminee" => Niveau::Avertissement,
        _ => Niveau::Erreur,
    };
    let manques = calcul.manques.iter().map(raison_manque).collect::<Vec<_>>();
    let version = calcul.version_id;
    view! {
        <Alerte niveau=niveau titre=titre/>
        {(!manques.is_empty()).then(|| view! {
            <h3>"Ce qui n'a pas pu être placé"</h3>
            <ul class="ui-liste">
                {manques.into_iter().map(|t| view! { <li class="ui-liste__element">{t}</li> }).collect_view()}
            </ul>
        })}
        {version.map(|v| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| voir.run(v))>"Ouvrir la proposition"</Bouton>
        })}
    }
}
