//! Suivi des embauches (`rh.dossier.gerer`) : attestation de DPAE saisie à la main, titres de séjour, alertes de
//! requalification, lien d'embauche et réponses reçues. Le serveur reste l'autorité.

use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{libelle_palier, libelle_titre, TYPES_TITRE};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn date(s: &str) -> Result<chrono::NaiveDate, ApiError> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| ApiError::Invalide("Choisissez une date.".into()))
}

#[component]
pub fn Dossiers() -> impl IntoView {
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    view! {
        {move || match salaries.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des salariés…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let noms: Vec<(String, String)> = l
                    .iter()
                    .map(|s| (s.id.to_string(), s.nom.clone().unwrap_or_else(|| format!("Matricule {}", s.matricule))))
                    .collect();
                view! { <Suivi noms=noms/> }.into_any()
            }
        }}
    }
}

#[component]
fn Suivi(noms: Vec<(String, String)>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let dpae = LocalResource::new(move || {
        let _ = version.get();
        // Jusqu'à deux mois à l'avance : la déclaration précède l'embauche.
        async move {
            session::client()
                .rh_dpae_manquantes(aujourdhui() + chrono::Duration::days(62))
                .await
        }
    });
    let titres = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_titres_echeances(aujourdhui()).await }
    });
    let alertes = LocalResource::new(move || async move {
        session::client().rh_requalification(aujourdhui()).await
    });
    let salarie = RwSignal::new(noms.first().map(|n| n.0.clone()).unwrap_or_default());
    let reponses = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(s) => session::client().rh_embauche_reponses(s).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let accuse = RwSignal::new(String::new());
    let le = RwSignal::new(String::new());
    let type_titre = RwSignal::new("carte_sejour".to_string());
    let du = RwSignal::new(String::new());
    let expire = RwSignal::new(String::new());
    let lien = RwSignal::new(None::<String>);
    // Changer de salarié efface le lien affiché : il est nominatif.
    Effect::new(move |_| {
        let _ = salarie.get();
        lien.set(None);
    });
    let attester = move |contrat: Uuid| {
        let (a, d) = (accuse.get_untracked(), le.get_untracked());
        ecriture.lancer(async move {
            let r = session::client()
                .rh_attester_dpae(contrat, date(&d)?, a.trim())
                .await?;
            accuse.set(String::new());
            Ok(if r.tardive {
                "DPAE attestée : déposée après le début du contrat."
            } else {
                "DPAE attestée."
            }
            .to_string())
        });
    };
    let saisir_titre = Callback::new(move |_| {
        let (s, t, d, x) = (
            salarie.get_untracked(),
            type_titre.get_untracked(),
            du.get_untracked(),
            expire.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            session::client()
                .rh_saisir_titre(s, &t, date(&d)?, date(&x)?)
                .await?;
            Ok("Titre enregistré.".to_string())
        });
    });
    let creer_lien = Callback::new(move |_| {
        let s = salarie.get_untracked();
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
            let l = session::client().rh_lien_embauche(s).await?;
            let origine = window().location().origin().unwrap_or_default();
            lien.set(Some(format!("{origine}/web/embauche#{}", l.jeton)));
            Ok("Lien créé, valable 7 jours.".to_string())
        });
    });
    let nom_de = {
        let noms = StoredValue::new(noms.clone());
        move |id: Uuid| {
            let id = id.to_string();
            noms.with_value(|n| {
                n.iter()
                    .find(|x| x.0 == id)
                    .map(|x| x.1.clone())
                    .unwrap_or_else(|| "Salarié".to_string())
            })
        }
    };
    let types: Vec<(String, String)> = TYPES_TITRE
        .iter()
        .map(|t| (t.to_string(), libelle_titre(t).to_string()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rhe-section" aria-labelledby="rr-dpae">
            <h2 id="rr-dpae" class="vs-section-titre">"DPAE à attester"</h2>
            <p class="texte-attenue">"La déclaration se fait auprès de l'Urssaf ; saisissez ici la référence de l'accusé."</p>
            <div class="rhe-actions">
                <ChampTexte id="rr-accuse" libelle="Référence de l'accusé" valeur=accuse/>
                <ChampTexte id="rr-le" libelle="Déposée le" valeur=le genre="date"/>
            </div>
            {move || match dpae.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des DPAE…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dpae.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Tout est attesté" message="Chaque contrat en cours a son accusé de déclaration préalable."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|d| {
                            let contrat = d.contrat_id;
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{nom_de(d.salarie_id)}</strong>
                                    <span class="texte-attenue">{format!("Début le {}", d.du.format("%d/%m/%Y"))}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| attester(contrat))>"Attester avec la référence saisie"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rr-req">
            <h2 id="rr-req" class="vs-section-titre">"Risques de requalification de CDD"</h2>
            <p class="texte-attenue">"Seuils indicatifs à confirmer par un juriste : 3 CDD successifs (31 jours d'écart au plus) ou 18 mois cumulés."</p>
            {move || match alertes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des alertes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| alertes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune alerte" message="Aucune chaîne de CDD au-delà des seuils."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|a| view! {
                            <li class="rhe-ligne">
                                <strong>{nom_de(a.salarie_id)}</strong>
                                <span>{format!("{} CDD, {} jours cumulés", a.nombre_contrats, a.jours_cumules)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rr-titres">
            <h2 id="rr-titres" class="vs-section-titre">"Titres de séjour à échéance (90 jours)"</h2>
            {move || match titres.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des titres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| titres.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune échéance" message="Aucun titre échu ni proche de l'échéance."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|t| view! {
                            <li class="rhe-ligne">
                                <strong>{nom_de(t.salarie_id)}</strong>
                                <span>{libelle_titre(&t.type_titre)}</span>
                                <span>{format!("{} le {}", libelle_palier(&t.palier), t.expire_le.format("%d/%m/%Y"))}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        <section class="rhe-section" aria-labelledby="rr-sal">
            <h2 id="rr-sal" class="vs-section-titre">"Dossier d'un salarié"</h2>
            <Selection id="rr-salarie" libelle="Salarié" valeur=salarie options=noms/>
            <h3>"Lien d'embauche"</h3>
            <p class="texte-attenue">"Le futur salarié y dépose ses coordonnées, une seule fois. Le lien n'est montré qu'ici : transmettez-le vous-même à la bonne personne."</p>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=creer_lien>"Créer un lien"</Bouton>
            {move || lien.get().map(|l| view! { <p><code>{l}</code></p> })}
            {move || match reponses.get() {
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|r| view! {
                            <li class="rhe-ligne">
                                <strong>{format!("Reçu le {}", r.recu_le.format("%d/%m/%Y"))}</strong>
                                <span>{r.telephone}</span>
                                <span>{r.courriel}</span>
                                <span>{r.adresse}</span>
                                <span>{r.urgence_nom.map(|n| format!("À prévenir : {n} {}", r.urgence_telephone.unwrap_or_default()))}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => ().into_any(),
            }}
            <h3>"Titre de séjour (jamais le numéro)"</h3>
            <Selection id="rr-type-titre" libelle="Nature" valeur=type_titre options=types/>
            <ChampTexte id="rr-du" libelle="Valable du" valeur=du genre="date"/>
            <ChampTexte id="rr-exp" libelle="Expire le" valeur=expire genre="date"/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=saisir_titre>"Enregistrer le titre"</Bouton>
        </section>
    }
}
