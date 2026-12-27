//! Un salarié : soldes, correction ou reprise, régime de temps et régularisation d'annualisation.

use ent_types::paie_rh::SalarieDto;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::date_saisie;
use super::modele::{milli_depuis_saisie, phrase_milli};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn Salaries() -> impl IntoView {
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    view! {
        {move || match salaries.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des salariés…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun salarié" message="Aucun salarié n'est enregistré."/> }.into_any(),
            Some(Ok(l)) => view! { <Fiche liste=l/> }.into_any(),
        }}
    }
}

fn choisi(s: &str) -> Result<Uuid, ApiError> {
    s.parse()
        .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))
}

#[component]
fn Fiche(liste: Vec<SalarieDto>) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let options: Vec<(String, String)> = liste
        .iter()
        .map(|s| {
            (
                s.id.to_string(),
                s.nom
                    .clone()
                    .unwrap_or_else(|| format!("Matricule {}", s.matricule)),
            )
        })
        .collect();
    let salarie = RwSignal::new(liste.first().map(|s| s.id.to_string()).unwrap_or_default());
    let soldes = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move { session::client().rh_soldes(choisi(&s)?).await }
    });
    let regimes = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            let c = session::client();
            let s = choisi(&s)?;
            let mut r = Vec::new();
            // Les contrats sont facultatifs ici : sans le droit de les lire, seuls les régimes manquent.
            for k in c.rh_contrats(s).await.unwrap_or_default() {
                let l = c.rh_regimes_temps(k.id).await?;
                r.push((k, l));
            }
            Ok::<_, ApiError>((r, c.rh_regularisations(s).await?))
        }
    });
    let code = RwSignal::new("cp".to_string());
    let origine = RwSignal::new("correction".to_string());
    let quantite = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let heures = RwSignal::new(String::new());
    let motif_regul = RwSignal::new(String::new());
    let corriger = Callback::new(move |_| {
        let (s, c, o, q, m) = (
            salarie.get_untracked(),
            code.get_untracked(),
            origine.get_untracked(),
            quantite.get_untracked(),
            motif.get_untracked(),
        );
        ecriture.lancer(async move {
            let q = milli_depuis_saisie(&q)
                .ok_or_else(|| ApiError::Invalide("Quantité invalide (exemple : -1,5).".into()))?;
            let m = Some(m.trim()).filter(|m| !m.is_empty());
            let r = session::client()
                .rh_mouvement_compteur(choisi(&s)?, &c, &o, aujourdhui(), q, m)
                .await?;
            quantite.set(String::new());
            Ok(format!(
                "Nouveau solde : {} {}.",
                phrase_milli(r.solde_milli),
                r.unite
            ))
        });
    });
    let decider = move |id: Uuid, accepter: bool| {
        let m = motif_regul.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .rh_decider_regularisation(id, accepter, Some(m.trim()).filter(|m| !m.is_empty()))
                .await?;
            Ok(if accepter {
                "Régularisation appliquée."
            } else {
                "Régularisation refusée."
            }
            .to_string())
        });
    };
    let codes = vec![
        ("cp".to_string(), "Congés payés".to_string()),
        ("repos".to_string(), "Repos et récupération".to_string()),
        (
            "heures_annualisees".to_string(),
            "Heures annualisées".to_string(),
        ),
        ("cet".to_string(), "Compte épargne-temps".to_string()),
    ];
    let origines = vec![
        (
            "correction".to_string(),
            "Correction (motif obligatoire)".to_string(),
        ),
        (
            "reprise".to_string(),
            "Reprise d'un solde antérieur".to_string(),
        ),
    ];
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rh-section" aria-labelledby="rc-salarie">
            <h2 id="rc-salarie" class="vs-section-titre">"Compteurs d'un salarié"</h2>
            <Selection id="rc-sal" libelle="Salarié" valeur=salarie options=options/>
            {move || match soldes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des soldes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| soldes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun compteur" message="Activez d'abord les réglages."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|s| view! {
                            <li class="rh-carte"><strong>{s.libelle.clone()}</strong><span>{format!("{} {}", phrase_milli(s.solde_milli), s.unite)}</span></li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Corriger ou reprendre un solde"</h3>
            <Selection id="rc-mc" libelle="Compteur" valeur=code options=codes/>
            <Selection id="rc-mo" libelle="Nature" valeur=origine options=origines/>
            <ChampTexte id="rc-mq" libelle="Quantité (négative pour retirer)" valeur=quantite requis=true/>
            <ChampTexte id="rc-mm" libelle="Motif" valeur=motif/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=corriger>"Enregistrer"</Bouton>
        </section>
        <section class="rh-section" aria-labelledby="rc-temps">
            <h2 id="rc-temps" class="vs-section-titre">"Temps de travail et régularisation"</h2>
            <ChampTexte id="rc-rdu" libelle="Nouveau régime à partir du" valeur=du genre="date"/>
            <ChampTexte id="rc-rh" libelle="Heures annuelles (vide : non annualisé)" valeur=heures inputmode="decimal"/>
            {move || match regimes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des régimes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regimes.refetch())/> }.into_any(),
                Some(Ok((contrats, regularisations))) => view! {
                    <ul class="rh-liste">
                        {contrats.into_iter().map(|(k, l)| {
                            let contrat = k.id;
                            let definir = Callback::new(move |_| {
                                let (d, h) = (du.get_untracked(), heures.get_untracked());
                                ecriture.lancer(async move {
                                    let h = if h.trim().is_empty() {
                                        None
                                    } else {
                                        Some(milli_depuis_saisie(&h).ok_or_else(|| ApiError::Invalide("Heures annuelles invalides.".into()))?)
                                    };
                                    session::client().rh_definir_regime_temps(contrat, date_saisie(&d)?, h).await?;
                                    Ok("Régime enregistré.".to_string())
                                });
                            });
                            view! {
                                <li class="rh-carte">
                                    <strong>{format!("Contrat du {}", k.du.format("%d/%m/%Y"))}</strong>
                                    {l.into_iter().map(|r| {
                                        let id = r.id;
                                        let proposer = Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().rh_proposer_regularisation(id).await?;
                                            Ok("Régularisation proposée.".to_string())
                                        }));
                                        let libelle = r.heures_annuelles_milli.map(|h| format!("annualisé, {} h", phrase_milli(h))).unwrap_or_else(|| "non annualisé".to_string());
                                        view! {
                                            <span>{format!("Depuis le {} : {libelle}", r.du.format("%d/%m/%Y"))}</span>
                                            {r.annualise.then(|| view! { <Bouton variante=Variante::Discret on_click=proposer>"Proposer la régularisation"</Bouton> })}
                                        }
                                    }).collect_view()}
                                    <Bouton variante=Variante::Discret on_click=definir>"Définir le régime saisi ci-dessus"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <ChampTexte id="rc-rm" libelle="Motif de la décision" valeur=motif_regul/>
                    <ul class="rh-liste">
                        {regularisations.into_iter().map(|r| {
                            let id = r.id;
                            view! {
                                <li class="rh-carte">
                                    <strong>{format!("Écart : {} h ({} faites sur {})", phrase_milli(r.ecart_milli), phrase_milli(r.heures_faites_milli), phrase_milli(r.heures_annuelles_milli))}</strong>
                                    <span>{r.etat.clone()}</span>
                                    {(r.etat == "proposee").then(|| view! {
                                        <div class="rh-actions">
                                            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| decider(id, true))>"Appliquer"</Bouton>
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider(id, false))>"Refuser"</Bouton>
                                        </div>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
