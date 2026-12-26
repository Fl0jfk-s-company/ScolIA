//! Congés et compteurs (socle 49, RH3) : `/web/rh/compteurs`. Réglages (par défaut puis réglables), soldes d'un salarié,
//! corrections, régime de temps et régularisation d'annualisation. L'acquisition, le décompte et le recrédit sont
//! automatiques ; le serveur reste l'autorité (droit `rh.temps.gerer`, jamais sur ses propres compteurs).

pub mod modele;
mod salarie;

use chrono::NaiveDate;
use ent_web_api::ApiError;
use ent_web_ui::{AccesRefuse, Bouton, ChampTexte, EnTetePage, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{milli_depuis_saisie, phrase_milli};

pub(crate) fn date_saisie(s: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| ApiError::Invalide("Choisissez une date.".into()))
}

#[component]
pub fn PageCompteursRh() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Congés et compteurs"/>
        <EnTetePage
            surtitre="Ressources humaines".to_string()
            titre="Congés et compteurs".to_string()
            sous_titre="Acquisition automatique des mois échus ; les congés validés sont décomptés, les annulés recrédités.".to_string()
        />
        {move || if droits.get().personnel && moteur.get().peut_gerer_temps_rh() {
            view! { <Reglages/> <salarie::Salaries/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui gère le temps de travail du personnel."/> }.into_any()
        }}
    }
}

#[component]
fn Reglages() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let c = session::client();
            Ok::<_, ApiError>((
                c.rh_types_compteur().await?,
                c.rh_regles_acquisition().await?,
            ))
        }
    });
    let depuis = RwSignal::new(String::new());
    let code = RwSignal::new("cp".to_string());
    let du = RwSignal::new(String::new());
    let quantite = RwSignal::new(String::new());
    let plafond = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let installer = Callback::new(move |_| {
        let d = depuis.get_untracked();
        ecriture.lancer(async move {
            let d = if d.trim().is_empty() {
                None
            } else {
                Some(date_saisie(&d)?)
            };
            session::client().rh_reglages_compteurs_defaut(d).await?;
            Ok("Compteurs et règle des congés payés en place.".to_string())
        });
    });
    let regler = Callback::new(move |_| {
        let (c, d, q, p, s) = (
            code.get_untracked(),
            du.get_untracked(),
            quantite.get_untracked(),
            plafond.get_untracked(),
            source.get_untracked(),
        );
        ecriture.lancer(async move {
            let invalide =
                || ApiError::Invalide("Quantité invalide (trois décimales au plus).".into());
            let q = milli_depuis_saisie(&q).ok_or_else(invalide)?;
            let p = if p.trim().is_empty() {
                None
            } else {
                Some(milli_depuis_saisie(&p).ok_or_else(invalide)?)
            };
            session::client()
                .rh_definir_regle(&c, date_saisie(&d)?, q, p, &s)
                .await?;
            Ok("Règle enregistrée ; la précédente se termine la veille.".to_string())
        });
    });
    let passer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client().rh_passer_compteurs().await?;
            Ok(format!(
                "{} acquisition(s), {} congé(s) décompté(s), {} recrédité(s).",
                r.acquisitions, r.decomptes, r.recredits
            ))
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="rh-section" aria-labelledby="rc-reglages">
            <h2 id="rc-reglages" class="vs-section-titre">"Réglages"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((types, regles))) => {
                    let sans_regle = !regles.iter().any(|r| r.code == "cp");
                    let options: Vec<(String, String)> = types.iter().map(|t| (t.code.clone(), format!("{} ({})", t.libelle, t.unite))).collect();
                    view! {
                        {sans_regle.then(|| view! {
                            <p>"Par défaut : 2,083 jours ouvrés de congés payés par mois de contrat (25 par an, équivalent des 2,5 jours ouvrables de l'article L3141-3 du code du travail ; convention collective à confirmer). Laissez la date vide pour commencer ce mois-ci. Une date passée rattrape les mois échus : à éviter si vous saisissez des soldes de reprise."</p>
                            <ChampTexte id="rc-depuis" libelle="Acquérir à partir du" valeur=depuis genre="date"/>
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=installer>"Activer les réglages par défaut"</Bouton>
                        })}
                        <ul class="rh-liste">
                            {regles.into_iter().map(|r| view! {
                                <li class="rh-carte">
                                    <strong>{format!("{} : {} par mois", r.code, phrase_milli(r.quantite_mensuelle_milli))}</strong>
                                    <span>{format!("Du {}{}", r.du.format("%d/%m/%Y"), r.au.map(|a| format!(" au {}", a.format("%d/%m/%Y"))).unwrap_or_default())}</span>
                                    <span>{r.plafond_milli.map(|p| format!("Plafond {}", phrase_milli(p)))}</span>
                                    <span class="texte-attenue">{r.source_texte.clone()}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                        {(!options.is_empty()).then(|| view! {
                            <h3>"Nouvelle règle"</h3>
                            <Selection id="rc-code" libelle="Compteur" valeur=code options=options requis=true/>
                            <ChampTexte id="rc-du" libelle="À partir du" valeur=du genre="date" requis=true/>
                            <ChampTexte id="rc-q" libelle="Acquis par mois" valeur=quantite requis=true inputmode="decimal"/>
                            <ChampTexte id="rc-p" libelle="Plafond du solde (facultatif)" valeur=plafond inputmode="decimal"/>
                            <ChampTexte id="rc-src" libelle="Source (loi, convention, accord)" valeur=source requis=true/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=regler>"Enregistrer la règle"</Bouton>
                        })}
                    }.into_any()
                }
            }}
            <div class="rh-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=passer>"Mettre les compteurs à jour maintenant"</Bouton>
            </div>
            <p class="texte-attenue">"Un congé « congés payés, RTT, récupération » est décompté sur les congés payés : corrigez à la main s'il s'agit d'un RTT ou d'une récupération. Les absences ne réduisent pas l'acquisition automatique."</p>
        </section>
    }
}
