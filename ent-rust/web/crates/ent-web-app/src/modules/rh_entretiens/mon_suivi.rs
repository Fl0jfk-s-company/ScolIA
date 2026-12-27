//! « Mes entretiens et mes formations » (intégré à « Mon espace salarié ») : écrire et signer ma partie du compte rendu,
//! demander une formation, lire mon historique. La partie de l'employeur n'apparaît qu'une fois signée (serveur).

use ent_types::paie_rh::{EntretienDto, MonSuiviDto};
use ent_web_api::ApiError;
use ent_web_ui::{Badge, Bouton, Confirmation, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;

use super::obligations::{libelle_formation, phrase_situation};
use uuid::Uuid;

use super::formation::{ChampsDemande, Saisie};
use super::modele::{libelle_etat_entretien, libelle_etat_formation, libelle_type, phrase_date};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn MonSuivi() -> impl IntoView {
    let obligations = LocalResource::new(|| async { session::client().rh_mes_obligations().await });
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let suivi = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_mon_suivi().await }
    });
    view! {
        {move || match obligations.get() {
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| obligations.refetch())/> }.into_any(),
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="rhe-section" aria-labelledby="rh-obligations">
                    <h2 id="rh-obligations" class="vs-section-titre">"Mes formations obligatoires"</h2>
                    <ul class="rhe-liste">
                        {l.into_iter().map(|s| {
                            let (phrase, badge, ton) = phrase_situation(&s);
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{libelle_formation(&s.type_habilitation)}</strong>
                                    <span class="texte-attenue">{phrase}</span>
                                    <Badge libelle=badge ton=ton/>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
        <section class="rh-section" aria-labelledby="rh-suivi">
            <h2 id="rh-suivi" class="vs-section-titre">"Mes entretiens et mes formations"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match suivi.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de mon suivi…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/> }.into_any(),
                Some(Ok(s)) => view! { <Contenu suivi=s ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Contenu(suivi: MonSuiviDto, ecriture: Ecriture) -> impl IntoView {
    let options: Vec<(String, String)> = suivi
        .salaries
        .iter()
        .enumerate()
        .map(|(i, id)| (id.to_string(), format!("Dossier {}", i + 1)))
        .collect();
    let plusieurs = options.len() > 1;
    let salarie = RwSignal::new(options.first().map(|o| o.0.clone()).unwrap_or_default());
    let saisie = Saisie::vide();
    let demander = Callback::new(move |_| {
        let s = salarie.get_untracked();
        let corps = saisie.corps();
        ecriture.lancer(async move {
            let s: Uuid = s
                .parse()
                .map_err(|_| ApiError::Invalide("Aucun dossier de salarié.".into()))?;
            session::client().rh_demander_formation(s, &corps?).await?;
            Ok("Demande de formation envoyée.".to_string())
        });
    });
    let ouverte = suivi.demande_ouverte && !suivi.salaries.is_empty();
    view! {
        <h3>"Entretiens"</h3>
        {suivi.entretiens.is_empty().then(|| view! { <p class="texte-attenue">"Aucun entretien."</p> })}
        <ul class="rhe-liste">
            {suivi.entretiens.into_iter().map(|e| view! { <MonEntretien entretien=e ecriture=ecriture/> }).collect_view()}
        </ul>
        <h3>"Formations"</h3>
        {suivi.formations.is_empty().then(|| view! { <p class="texte-attenue">"Aucune formation."</p> })}
        <ul class="rhe-liste">
            {suivi.formations.into_iter().map(|f| {
                let id = f.id;
                let annulable = f.etat == "demandee";
                view! {
                    <li class="rhe-ligne">
                        <strong>{f.intitule}</strong>
                        <span class="texte-attenue">{format!("{} h, plan {}", f.heures, f.annee_plan)}</span>
                        <span>{libelle_etat_formation(&f.etat)}</span>
                        {f.inscrit_du.zip(f.inscrit_au).map(|(d, a)| view! { <span>{format!("Du {} au {}", phrase_date(d), phrase_date(a))}</span> })}
                        {f.motif_refus.map(|m| view! { <span class="texte-attenue">{format!("Motif : {m}")}</span> })}
                        {annulable.then(|| view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().rh_annuler_formation(id).await?;
                                    Ok("Demande annulée.".to_string())
                                });
                            })>"Retirer ma demande"</Bouton>
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
        {ouverte.then(|| view! {
            <div class="rhe-formulaire" role="group" aria-label="Demander une formation">
                <strong>"Demander une formation"</strong>
                {plusieurs.then(|| view! { <Selection id="moi-dossier" libelle="Dossier" valeur=salarie options=options.clone()/> })}
                <ChampsDemande prefixe="moi" saisie=saisie/>
                <Bouton en_cours=ecriture.en_cours on_click=demander>"Envoyer la demande"</Bouton>
            </div>
        })}
    }
}

#[component]
fn MonEntretien(entretien: EntretienDto, ecriture: Ecriture) -> impl IntoView {
    let id = entretien.id;
    let mienne = entretien.parties.iter().find(|p| p.partie == "salarie");
    let employeur = entretien
        .parties
        .iter()
        .find(|p| p.partie == "employeur")
        .map(|p| p.texte.clone());
    let signee = mienne.is_some_and(|p| p.signee);
    let ecrite = mienne.is_some();
    let texte = RwSignal::new(mienne.map(|p| p.texte.clone()).unwrap_or_default());
    let modifiable = !signee && (entretien.etat == "planifie" || entretien.etat == "tenu");
    let tenu = entretien.etat == "tenu";
    let confirmer = RwSignal::new(false);
    let enregistrer = Callback::new(move |_| {
        let t = texte.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .rh_ecrire_partie(id, "salarie", t.trim())
                .await?;
            Ok("Ma partie est enregistrée.".to_string())
        });
    });
    view! {
        <li class="rhe-ligne">
            <strong>{libelle_type(&entretien.type_entretien)}</strong>
            <span>{format!("Le {}", phrase_date(entretien.prevu_le))}</span>
            <span class="texte-attenue">{libelle_etat_entretien(&entretien.etat)}</span>
            {employeur.map(|t| view! { <p><strong>"Employeur : "</strong>{t}</p> })}
            {if modifiable {
                view! {
                    <ZoneTexte id=format!("moi-cr-{id}") libelle="Ma partie du compte rendu" valeur=texte/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                }.into_any()
            } else {
                view! { <p><strong>"Ma partie : "</strong>{texte.get_untracked()}</p> }.into_any()
            }}
            {(tenu && ecrite && !signee).then(|| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| confirmer.set(true))>"Signer ma partie"</Bouton>
            })}
            <Confirmation
                ouvert=confirmer
                id=format!("moi-signer-{id}")
                titre="Signer ma partie ?"
                message="Une partie signée ne se modifie plus."
                libelle_confirmer="Signer"
                libelle_annuler="Plus tard"
                on_confirmer=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().rh_signer_partie(id, "salarie").await?;
                        Ok("Ma partie est signée.".to_string())
                    });
                })
            />
        </li>
    }
}
