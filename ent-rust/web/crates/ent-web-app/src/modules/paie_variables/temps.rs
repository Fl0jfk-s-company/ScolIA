//! Temps de travail du personnel (`/web/rh/temps`, socle 49, RH3b) : déclarer, valider, refuser ou annuler les heures
//! complémentaires et supplémentaires d'un salarié, mois par mois. Une heure validée est collectée dans les variables du mois.
//! Le serveur reste l'autorité (droits `rh.temps.gerer` et `rh.temps.valider`, jamais pour soi, mois arrêté refusé).

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::paie_rh::{HeureDto, SalarieDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    heures_en_centiemes, libelle_etat_heure, libelle_nature_heure, libelle_salarie, mois_demande,
    motif_valide, phrase_heures,
};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

#[component]
pub fn PageTempsRh() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Temps de travail"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Temps de travail".to_string()
            sous_titre="Heures complémentaires et supplémentaires du mois : déclarer, valider, refuser.".to_string()
        />
        {move || if droits.get().personnel && (moteur.get().peut_gerer_temps_rh() || moteur.get().peut_valider_temps_rh()) {
            view! { <Temps/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui gère ou valide le temps de travail du personnel."/> }.into_any()
        }}
    }
}

fn libelle_ton(etat: &str) -> TonEtat {
    match etat {
        "validee" => TonEtat::Ok,
        "demandee" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

#[component]
fn Temps() -> impl IntoView {
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    view! {
        {move || match salaries.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des salariés…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun salarié" message="Aucun salarié n'est enregistré."/> }.into_any(),
            Some(Ok(l)) => view! { <Salarie liste=l/> }.into_any(),
        }}
    }
}

#[component]
fn Salarie(liste: Vec<SalarieDto>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let noms: HashMap<Uuid, String> = liste.iter().map(|s| (s.id, libelle_salarie(s))).collect();
    let options: Vec<(String, String)> = liste
        .iter()
        .map(|s| (s.id.to_string(), libelle_salarie(s)))
        .collect();
    let salarie = RwSignal::new(liste.first().map(|s| s.id.to_string()).unwrap_or_default());
    let mois = RwSignal::new(String::new());
    let heures = LocalResource::new(move || {
        let _ = version.get();
        let (s, m) = (salarie.get(), mois.get());
        async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            let m = mois_demande(&m, a_paris(chrono::Utc::now()).date())
                .map_err(|e| ApiError::Invalide(e.into()))?;
            session::client().rh_heures(s, m).await
        }
    });
    let le = RwSignal::new(String::new());
    let nature = RwSignal::new("complementaire".to_string());
    let duree = RwSignal::new(String::new());
    let attestee = RwSignal::new(false);
    let refus = RwSignal::new(None::<Uuid>);
    let motif = RwSignal::new(String::new());
    // Changer de salarié ou de mois ferme le refus en cours : il ne porte plus sur une heure affichée.
    Effect::new(move |_| {
        let _ = (salarie.get(), mois.get());
        refus.set(None);
        motif.set(String::new());
    });
    let a_annuler = RwSignal::new(None::<Uuid>);
    let confirmer_annulation = RwSignal::new(false);
    let _ = noms;
    let natures = vec![
        (
            "complementaire".to_string(),
            "Heure complémentaire".to_string(),
        ),
        (
            "supplementaire".to_string(),
            "Heure supplémentaire".to_string(),
        ),
    ];

    let declarer = Callback::new(move |_| {
        let (s, l, n, d, a) = (
            salarie.get_untracked(),
            le.get_untracked(),
            nature.get_untracked(),
            duree.get_untracked(),
            attestee.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            let l = NaiveDate::parse_from_str(l.trim(), "%Y-%m-%d")
                .map_err(|_| ApiError::Invalide("Choisissez la date de l'heure.".into()))?;
            let d = heures_en_centiemes(&d).ok_or_else(|| {
                ApiError::Invalide(
                    "Durée invalide (exemple : 1,5 pour 1 h 30, 24 h au plus).".into(),
                )
            })?;
            let h = session::client().rh_demander_heure(s, l, &n, d, a).await?;
            Ok(format!(
                "{} déclarée : {}.",
                libelle_nature_heure(&h.nature),
                phrase_heures(h.duree_centi)
            ))
        });
    });
    let decider = move |h: Uuid, accepter: bool| {
        ecriture.lancer(async move {
            let r = session::client()
                .rh_decider_heure(h, accepter, None)
                .await?;
            Ok(format!(
                "Heure {}.",
                libelle_etat_heure(&r.etat).to_lowercase()
            ))
        });
    };
    let confirmer_refus = Callback::new(move |_| {
        let (Some(h), m) = (refus.get_untracked(), motif.get_untracked()) else {
            return;
        };
        if !motif_valide(&m) {
            ecriture
                .erreur
                .set(Some("Indiquez un motif de 3 à 300 caractères.".into()));
            return;
        }
        refus.set(None);
        motif.set(String::new());
        ecriture.lancer(async move {
            session::client()
                .rh_decider_heure(h, false, Some(m.trim()))
                .await?;
            Ok("Heure refusée.".to_string())
        });
    });
    let annuler = move |h: Uuid| {
        ecriture.lancer(async move {
            session::client().rh_annuler_heure(h).await?;
            Ok("Heure annulée.".to_string())
        });
    };

    view! {
        <RetourEcriture ecriture=ecriture/>
        <Confirmation
            ouvert=confirmer_annulation
            id="tr-confirmer-annulation"
            titre="Annuler cette heure ?"
            message="L'heure est annulée définitivement : il faudra la déclarer à nouveau."
            libelle_confirmer="Annuler l'heure"
            libelle_annuler="Garder l'heure"
            danger=true
            on_confirmer=Callback::new(move |_| {
                if let Some(h) = a_annuler.get_untracked() {
                    annuler(h);
                }
            })
        />
        <section class="rh-section" aria-label="Choix du salarié et du mois">
            <Selection id="tr-salarie" libelle="Salarié" valeur=salarie options=options/>
            <ChampTexte id="tr-mois" libelle="Mois" valeur=mois genre="month"/>
        </section>
        {move || moteur.get().peut_gerer_temps_rh().then(|| view! {
            <section class="rh-section" aria-labelledby="tr-declarer">
                <h2 id="tr-declarer" class="vs-section-titre">"Déclarer une heure"</h2>
                <ChampTexte id="tr-le" libelle="Jour" valeur=le genre="date" requis=true/>
                <Selection id="tr-nature" libelle="Nature" valeur=nature options=natures.clone() requis=true/>
                <ChampTexte id="tr-duree" libelle="Durée en heures (1,5 pour 1 h 30)" valeur=duree requis=true inputmode="decimal"/>
                <label class="rh-case">
                    <input type="checkbox" prop:checked=move || attestee.get() on:change=move |ev| attestee.set(event_target_checked(&ev))/>
                    " Heure non constatée par ailleurs, attestée par le responsable"
                </label>
                <div class="rh-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=declarer>"Déclarer"</Bouton>
                </div>
            </section>
        })}
        {move || refus.get().map(|_| view! {
            <section class="rh-section rh-confirmation" aria-label="Refuser une heure">
                <strong>"Refuser cette heure ?"</strong>
                <p>"Le motif est obligatoire (3 à 300 caractères) ; le salarié le verra."</p>
                <ChampTexte id="tr-motif" libelle="Motif du refus" valeur=motif requis=true/>
                <div class="rh-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=confirmer_refus>"Refuser"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| refus.set(None))>"Renoncer"</Bouton>
                </div>
            </section>
        })}
        <section class="rh-section" aria-labelledby="tr-liste">
            <h2 id="tr-liste" class="vs-section-titre">"Heures du mois"</h2>
            {move || match heures.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des heures…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| heures.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune heure" message="Aucune heure déclarée pour ce salarié ce mois-ci."/> }.into_any(),
                Some(Ok(l)) => {
                    let peut_valider = moteur.get().peut_valider_temps_rh();
                    let peut_gerer = moteur.get().peut_gerer_temps_rh();
                    view! {
                        <ul class="rh-liste">
                            {l.into_iter().map(|h: HeureDto| {
                                let (id, a_valider) = (h.id, h.etat == "demandee");
                                let vivante = h.etat != "annulee" && h.etat != "refusee";
                                view! {
                                    <li class="rh-carte">
                                        <strong>{format!("{} · {}", h.le.format("%d/%m/%Y"), libelle_nature_heure(&h.nature))}</strong>
                                        <span>{phrase_heures(h.duree_centi)}{h.attestee.then_some(" · attestée")}</span>
                                        <Badge libelle=libelle_etat_heure(&h.etat).to_string() ton=libelle_ton(&h.etat)/>
                                        {(peut_valider && a_valider).then(|| view! {
                                            <div class="rh-actions">
                                                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| decider(id, true))>"Valider"</Bouton>
                                                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| refus.set(Some(id)))>"Refuser"</Bouton>
                                            </div>
                                        })}
                                        {(peut_gerer && vivante).then(|| view! {
                                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                                a_annuler.set(Some(id));
                                                confirmer_annulation.set(true);
                                            })>"Annuler"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}
