//! Appel du matin et de l'après-midi à l'école (socle 50, E50-1) : une feuille par classe et par
//! demi-journée.
//!
//! Flux : choix de la classe et de la demi-journée → ouverture idempotente (`POST /ecoles/appels`) →
//! pointage local (présent, absent avec motif codé, retard avec heure) → « Enregistrer » ou
//! « Appel fait » (`…/lignes` puis `…/cloturer`). Un appel clôturé se corrige seulement en le
//! rouvrant avec un motif (tracé côté serveur). Les droits, les élèves attendus et les règles de
//! clôture sont décidés par le serveur ; l'écran affiche ses refus tels quels.

use chrono::NaiveDate;
use ent_web_api::{AppelEcoleApi, ClasseApi, EleveClasseApi};
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_appel::{
    demi_journee_par_defaut, libelle_demi_journee, lignes_a_envoyer, nom_eleve, resume,
    saisies_depuis, sans_statut, Choix, Saisie, MOTIFS, MOTIFS_REOUVERTURE,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_longue, maintenant};

/// Une classe et une demi-journée à ouvrir.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Cible {
    classe: Uuid,
    demi_journee: String,
}

/// Appel ouvert avec la fiche de la classe (pour les noms).
#[derive(Clone, Debug)]
struct Ouvert {
    appel: AppelEcoleApi,
    eleves: Vec<EleveClasseApi>,
}

async fn ouvrir(cible: Cible, jour: NaiveDate) -> Result<Ouvert, ent_web_api::ApiError> {
    let appel = session::client()
        .ouvrir_appel_ecole(cible.classe, jour, &cible.demi_journee)
        .await?;
    let detail = session::client().classe(cible.classe, jour).await?;
    Ok(Ouvert {
        appel,
        eleves: detail.eleves,
    })
}

/// Écran « Appel de l'école ».
#[component]
pub fn PageAppelEcole() -> impl IntoView {
    let jour = aujourdhui();
    let classes =
        LocalResource::new(move || async move { session::client().mes_classes_ecole(jour).await });
    let classe_choisie = RwSignal::new(String::new());
    let demi = RwSignal::new(demi_journee_par_defaut(maintenant()).to_string());
    let cible = RwSignal::new(None::<Cible>);
    let ouvert = LocalResource::new(move || {
        let c = cible.get();
        async move {
            match c {
                None => None,
                Some(c) => Some(ouvrir(c, jour).await),
            }
        }
    });

    let ouvrir_appel = Callback::new(move |_| {
        if let Ok(classe) = Uuid::parse_str(&classe_choisie.get_untracked()) {
            cible.set(Some(Cible {
                classe,
                demi_journee: demi.get_untracked(),
            }));
        }
    });

    view! {
        <Title text="Appel de l'école"/>
        <EnTetePage
            surtitre="Premier degré".to_string()
            titre="Appel de l'école".to_string()
            sous_titre=format!("{} · un appel par classe et par demi-journée.", date_longue(jour))
        />
        {move || match classes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            Some(Ok(liste)) if liste.is_empty() => view! {
                <EtatVide titre="Aucune classe" message="Aucune classe ne vous est rattachée pour l'année en cours."/>
            }.into_any(),
            Some(Ok(liste)) => view! { <ChoixClasse classes=liste classe=classe_choisie demi=demi on_ouvrir=ouvrir_appel/> }.into_any(),
        }}
        {move || match ouvert.get() {
            None | Some(None) => ().into_any(),
            Some(Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ouvert.refetch())/> }.into_any(),
            Some(Some(Ok(o))) => {
                let recharger = Callback::new(move |_| ouvert.refetch());
                view! { <FeuilleEcole ouvert=o recharger=recharger/> }.into_any()
            }
        }}
    }
}

#[component]
fn ChoixClasse(
    classes: Vec<ClasseApi>,
    classe: RwSignal<String>,
    demi: RwSignal<String>,
    on_ouvrir: Callback<()>,
) -> impl IntoView {
    if classe.get_untracked().is_empty() {
        if let Some(c) = classes.first() {
            classe.set(c.id.to_string());
        }
    }
    let options: Vec<(String, String)> = classes
        .iter()
        .map(|c| {
            (
                c.id.to_string(),
                format!(
                    "{} ({} élève{})",
                    c.libelle,
                    c.effectif,
                    if c.effectif > 1 { "s" } else { "" }
                ),
            )
        })
        .collect();
    let demis = vec![
        (
            "matin".to_string(),
            libelle_demi_journee("matin").to_string(),
        ),
        (
            "apres_midi".to_string(),
            libelle_demi_journee("apres_midi").to_string(),
        ),
    ];
    view! {
        <div class="ui-barre-filtres">
            <Selection id="appel-ecole-classe" libelle="Classe" valeur=classe options=options/>
            <Selection id="appel-ecole-demi" libelle="Demi-journée" valeur=demi options=demis/>
            <Bouton on_click=on_ouvrir>"Ouvrir l'appel"</Bouton>
        </div>
    }
}

/// Signaux d'une ligne.
#[derive(Clone, Copy)]
struct LigneVue {
    choix: RwSignal<Option<Choix>>,
    heure: RwSignal<String>,
    motif: RwSignal<String>,
}

#[component]
fn FeuilleEcole(ouvert: Ouvert, recharger: Callback<()>) -> impl IntoView {
    let notifications = ent_web_ui::use_notifications();
    let Ouvert { appel, eleves } = ouvert;
    let appel_id = appel.id;
    let cloture = appel.cloture;
    let entete = format!(
        "{} · {}",
        libelle_demi_journee(&appel.demi_journee),
        date_longue(appel.jour)
    );
    let initiales = saisies_depuis(&appel);
    let noms: Vec<String> = initiales
        .iter()
        .map(|s| {
            let mut n = nom_eleve(&eleves, s.eleve_id);
            if appel.en_sortie.contains(&s.eleve_id) {
                n.push_str(" (en sortie scolaire)");
            }
            if let Some(d) = appel.departs.iter().find(|d| d.eleve_id == s.eleve_id) {
                n.push_str(&format!(" (parti à {})", d.heure.format("%H:%M")));
            }
            n
        })
        .collect();
    let lignes: Vec<(Uuid, String, LigneVue)> = initiales
        .iter()
        .zip(noms.iter())
        .map(|(s, n)| {
            (
                s.eleve_id,
                n.clone(),
                LigneVue {
                    choix: RwSignal::new(s.choix),
                    heure: RwSignal::new(s.heure.clone()),
                    motif: RwSignal::new(s.motif.clone()),
                },
            )
        })
        .collect();
    let lignes = StoredValue::new(lignes);
    let message = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let motif_reouverture = RwSignal::new(MOTIFS_REOUVERTURE[0].0.to_string());
    let moteur = use_droits_moteur();

    let saisies = move || -> Vec<Saisie> {
        lignes.with_value(|l| {
            l.iter()
                .map(|(id, _, v)| Saisie {
                    eleve_id: *id,
                    choix: v.choix.get(),
                    heure: v.heure.get(),
                    motif: v.motif.get(),
                })
                .collect()
        })
    };
    let nom_de = move |id: Uuid| -> String {
        lignes.with_value(|l| {
            l.iter()
                .find(|(i, _, _)| *i == id)
                .map(|(_, n, _)| n.clone())
                .unwrap_or_default()
        })
    };
    let resume_actuel = Memo::new(move |_| resume(&saisies()));

    let tous_presents = Callback::new(move |_| {
        lignes.with_value(|l| {
            for (_, _, v) in l {
                if v.choix.get_untracked().is_none() {
                    v.choix.set(Some(Choix::Present));
                }
            }
        })
    });

    let envoyer = move |clore: bool| {
        if en_cours.get_untracked() {
            return;
        }
        let s = saisies();
        if clore && sans_statut(&s) > 0 {
            erreur.set(Some(format!(
                "Il reste {} élève(s) à pointer avant de terminer l'appel.",
                sans_statut(&s)
            )));
            return;
        }
        let lots = match lignes_a_envoyer(&s, nom_de) {
            Ok(l) if l.is_empty() => {
                erreur.set(Some("Aucun élève pointé : rien à enregistrer.".to_string()));
                return;
            }
            Ok(l) => l,
            Err(m) => {
                erreur.set(Some(m));
                return;
            }
        };
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            let r = match session::client().saisir_appel_ecole(appel_id, &lots).await {
                Ok(_) if clore => session::client().cloturer_appel_ecole(appel_id).await,
                autre => autre,
            };
            match r {
                Ok(_) => {
                    let texte = if clore {
                        "Appel terminé."
                    } else {
                        "Appel enregistré."
                    };
                    notifications.succes(texte);
                    message.set(texte.to_string());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };

    let rouvrir = move |_| {
        let motif = motif_reouverture.get_untracked();
        erreur.set(None);
        en_cours.set(true);
        spawn_local(async move {
            match session::client()
                .rouvrir_appel_ecole(appel_id, &motif)
                .await
            {
                Ok(_) => {
                    message.set("Appel rouvert pour correction.".to_string());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
            en_cours.set(false);
        });
    };

    let motifs: Vec<(String, String)> = MOTIFS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();

    view! {
        <Annonce message=Signal::derive(move || message.get())/>
        <h2 class="ui-titre-section">{entete}</h2>
        <p>
            {if cloture {
                view! { <Badge libelle="Appel terminé" ton=TonEtat::Ok/> }.into_any()
            } else {
                view! { <Badge libelle="Appel en cours" ton=TonEtat::Avertissement/> }.into_any()
            }}
            " "
            {move || resume_actuel.get()}
        </p>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {if lignes.with_value(|l| l.is_empty()) {
            view! { <EtatVide titre="Aucun élève attendu" message="Aucun élève n'est inscrit dans cette classe à cette date."/> }.into_any()
        } else {
            view! {
                <div class="ui-tableau-cadre">
                    <div class="ui-tableau-defile">
                        <table class="ui-tableau">
                            <caption class="ui-sr">"Élèves attendus à l'appel"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Élève"</th>
                                    <th scope="col">"Présence"</th>
                                    <th scope="col">"Précision"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {lignes
                                    .get_value()
                                    .into_iter()
                                    .map(|(_, nom, v)| {
                                        let motifs = motifs.clone();
                                        view! {
                                            <tr>
                                                <th scope="row">{nom}</th>
                                                <td>
                                                    <div class="ui-groupe-boutons" role="group" aria-label="Présence">
                                                        {[Choix::Present, Choix::Absent, Choix::Retard]
                                                            .into_iter()
                                                            .map(|c| {
                                                                view! {
                                                                    <button
                                                                        type="button"
                                                                        class=move || if v.choix.get() == Some(c) { "ui-btn ui-btn--primaire ui-btn--compact" } else { "ui-btn ui-btn--secondaire ui-btn--compact" }
                                                                        aria-pressed=move || (v.choix.get() == Some(c)).to_string()
                                                                        disabled=cloture
                                                                        on:click=move |_| v.choix.set(Some(c))
                                                                    >
                                                                        {c.libelle()}
                                                                    </button>
                                                                }
                                                            })
                                                            .collect_view()}
                                                    </div>
                                                </td>
                                                <td>
                                                    {move || match v.choix.get() {
                                                        Some(Choix::Absent) => {
                                                            let motifs = motifs.clone();
                                                            view! {
                                                                <select
                                                                    aria-label="Motif de l'absence"
                                                                    disabled=cloture
                                                                    prop:value=move || v.motif.get()
                                                                    on:change=move |ev| v.motif.set(event_target_value(&ev))
                                                                >
                                                                    {motifs
                                                                        .into_iter()
                                                                        .map(|(c, l)| view! { <option value=c>{l}</option> })
                                                                        .collect_view()}
                                                                </select>
                                                            }
                                                            .into_any()
                                                        }
                                                        Some(Choix::Retard) => view! {
                                                            <input
                                                                type="time"
                                                                aria-label="Heure d'arrivée"
                                                                disabled=cloture
                                                                prop:value=move || v.heure.get()
                                                                on:input=move |ev| v.heure.set(event_target_value(&ev))
                                                            />
                                                        }
                                                        .into_any(),
                                                        _ => ().into_any(),
                                                    }}
                                                </td>
                                            </tr>
                                        }
                                    })
                                    .collect_view()}
                            </tbody>
                        </table>
                    </div>
                </div>
            }
            .into_any()
        }}
        {if cloture {
            let motifs_reouverture: Vec<(String, String)> = MOTIFS_REOUVERTURE
                .iter()
                .map(|(c, l)| (c.to_string(), l.to_string()))
                .collect();
            view! {
                {move || if moteur.get().a("appel.corriger") {
                    view! {
                        <div class="ui-barre-filtres">
                            <Selection id="appel-ecole-motif" libelle="Motif de la correction" valeur=motif_reouverture options=motifs_reouverture.clone()/>
                            <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(rouvrir)>
                                "Rouvrir pour corriger"
                            </Bouton>
                        </div>
                    }.into_any()
                } else {
                    view! { <p>"Une correction se demande à la direction de l'école."</p> }.into_any()
                }}
            }
            .into_any()
        } else {
            view! {
                <div class="ui-barre-filtres">
                    <Bouton variante=Variante::Secondaire on_click=tous_presents>"Tous présents"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(move |_| envoyer(false))>
                        "Enregistrer"
                    </Bouton>
                    <Bouton en_cours=en_cours on_click=Callback::new(move |_| envoyer(true))>"Appel fait"</Bouton>
                </div>
            }
            .into_any()
        }}
    }
}
