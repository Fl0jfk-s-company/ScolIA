//! **Mise à l'abri** (lot ST3a, R-SG28) : sur la fiche d'un stagiaire, pour le référent et la direction, et ses
//! réglages. Le serveur coupe les accès de l'organisme ; ici, on le voit, on le prévient sans motif, on lève.

use ent_types::stages_abri::*;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn SectionAbri(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let etat = LocalResource::new(move || async move { session::client().stages_abri(id).await });
    view! {
        {move || match etat.get() {
            None => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| etat.refetch())/> }.into_any(),
            Some(Ok(a)) => view! { <Abri id=id a=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Abri(id: Uuid, a: AbriStageDto, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let declencher = move |_| {
        ecriture.lancer(async move {
            session::client().stages_abri_declencher(id).await?;
            Ok("Les accès de l'organisme sont coupés.".to_string())
        });
    };
    let prevenir = move |par_courriel: bool| {
        ecriture.lancer(async move {
            session::client()
                .stages_abri_prevenir(id, &PrevenirOrganismeBody { par_courriel })
                .await?;
            Ok("C'est noté : l'organisme est prévenu.".to_string())
        });
    };
    let lever = move |_| {
        ecriture.lancer(async move {
            session::client()
                .stages_abri_lever(
                    id,
                    &LeverAbriBody {
                        motif: motif.get_untracked(),
                    },
                )
                .await?;
            Ok("Les accès de l'organisme sont rétablis.".to_string())
        });
    };
    let peut_agir = a.peut_agir;
    if !a.actif {
        let levee = a.levee_le.map(|d| {
            format!(
                "Mise à l'abri levée le {} : {}",
                date_heure_paris(d),
                a.levee_motif.clone().unwrap_or_default()
            )
        });
        return view! {
            {levee.map(|l| view! { <p class="texte-attenue">{l}</p> })}
            {peut_agir.then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(declencher)>
                    "Mettre à l'abri : couper les accès de l'organisme"
                </Bouton>
            })}
        }
        .into_any();
    }
    let depuis = a.declenche_le.map(|d| {
        let origine = if a.automatique {
            "à la réception d'un signalement"
        } else {
            "par la direction"
        };
        format!("Depuis le {}, {origine}.", date_heure_paris(d))
    });
    let prevenu = match a.prevenu_le {
        Some(d) => format!(
            "Organisme prévenu le {} ({}).",
            date_heure_paris(d),
            if a.prevenu_par.as_deref() == Some("courriel") {
                "par courriel"
            } else {
                "autrement"
            }
        ),
        None => "L'organisme n'a pas encore été prévenu.".to_string(),
    };
    let sans_adresse = a.destinataires.is_empty();
    view! {
        <section class="stg-groupe" aria-labelledby="stg-h-abri">
            <h2 id="stg-h-abri">"Mise à l'abri en cours"</h2>
            <Alerte niveau=Niveau::Erreur titre="L'organisme ne reçoit et ne voit plus rien pour ce stage."/>
            {depuis.map(|d| view! { <p>{d}</p> })}
            <p class="texte-attenue">"Pensez à suspendre le stage (plus bas) si l'élève ne doit pas y retourner."</p>
            <p>{prevenu}</p>
            {peut_agir.then(|| view! {
                <p><strong>{a.message_sujet.clone()}</strong></p>
                <p style="white-space: pre-line">{a.message_texte.clone()}</p>
                <p class="texte-attenue">
                    {if sans_adresse {
                        "Aucune adresse électronique connue pour l'organisme.".to_string()
                    } else {
                        format!("Destinataires : {}", a.destinataires.join(", "))
                    }}
                </p>
                <div class="stg-actions">
                    {(!sans_adresse).then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| prevenir(true))>
                            "Envoyer ce message"
                        </Bouton>
                    })}
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| prevenir(false))>
                        "Prévenu autrement"
                    </Bouton>
                </div>
                <ZoneTexte id="stg-abri-motif" libelle="Pour rétablir les accès, motif interne" valeur=motif/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(lever)>
                    "Rétablir les accès de l'organisme"
                </Bouton>
            })}
        </section>
    }
    .into_any()
}

/// Réglages : affichés à la seule direction (le serveur refuse les autres, l'écran n'affiche alors rien).
#[component]
pub fn ReglagesAbri() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let reglages = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_abri_reglages().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match reglages.get() {
            Some(Ok(r)) => view! { <FormulaireAbri r=r ecriture=ecriture/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn FormulaireAbri(r: ReglagesAbriDto, ecriture: Ecriture) -> impl IntoView {
    let numero = RwSignal::new(r.numero_national.clone());
    let courriel = RwSignal::new(r.astreinte_courriel.clone().unwrap_or_default());
    let telephone = RwSignal::new(r.astreinte_telephone.clone().unwrap_or_default());
    let enregistrer = move |_| {
        let b = ReglagesAbriDto {
            numero_national: numero.get_untracked(),
            astreinte_courriel: Some(courriel.get_untracked()),
            astreinte_telephone: Some(telephone.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client().stages_abri_regler(&b).await?;
            Ok("Réglages enregistrés.".to_string())
        });
    };
    let options: Vec<(String, String)> = NUMEROS_NATIONAUX
        .iter()
        .map(|(n, u)| (n.to_string(), format!("{n} · {u}")))
        .collect();
    view! {
        <h2 class="stg-titre-section">"Danger pendant un stage"</h2>
        <Selection id="stg-abri-numero" libelle="Numéro national affiché à l'élève (avec le 17 et le 112)" valeur=numero options=options/>
        <ChampTexte id="stg-abri-courriel" libelle="Courriel de l'astreinte (facultatif)" valeur=courriel genre="email"/>
        <ChampTexte id="stg-abri-tel" libelle="Téléphone de l'astreinte, montré à l'élève (facultatif)" valeur=telephone genre="tel"/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
    }
}
