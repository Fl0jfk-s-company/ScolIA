//! Gestion du calendrier : modèles proposés, échéance à la main, reconduction.

use chrono::NaiveDate;
use ent_types::annee_jalons::*;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use super::corps_de;
use super::modele::jour;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Gestion(donnees: StoredValue<CalendrierAnneeDto>, recharger: Callback<()>) -> impl IntoView {
    let annee = donnees.with_value(|d| d.annee_id).unwrap_or_default();
    view! {
        <Modeles annee=annee recharger=recharger/>
        <details>
            <summary>"Ajouter une échéance"</summary>
            <Formulaire jalon=None donnees=donnees recharger=recharger/>
        </details>
        <Reconduire donnees=donnees recharger=recharger/>
    }
}

#[component]
fn Modeles(annee: Uuid, recharger: Callback<()>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let modeles = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            match o {
                false => None,
                true => Some(session::client().jalons_modeles(annee).await),
            }
        }
    });
    let ecriture = Ecriture::nouveau(recharger);
    view! {
        <section class="classe-section">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Choisir les échéances proposées"</Bouton>
            {move || match modeles.get().flatten() {
                None => ouvert.get().then(|| view! { <Squelette lignes=3 libelle="Chargement…"/> }).into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| modeles.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let choix: Vec<(String, String, RwSignal<bool>)> = l.into_iter().filter(|m| !m.deja).map(|m| {
                        let date = m.date_proposee.map_or_else(|| "à dater".to_string(), jour);
                        (m.code, format!("{} ({date})", m.libelle), RwSignal::new(false))
                    }).collect();
                    if choix.is_empty() {
                        return view! { <p>"Toutes les échéances proposées sont déjà au calendrier."</p> }.into_any();
                    }
                    let choix = StoredValue::new(choix);
                    view! {
                        <fieldset><legend>"Échéances proposées"</legend>
                            {choix.get_value().into_iter().map(|(code, libelle, coche)| view! {
                                <Case id=format!("cal-modele-{code}") libelle=libelle coche=coche/>
                            }).collect_view()}
                        </fieldset>
                        <Bouton on_click=Callback::new(move |_| {
                            let codes: Vec<String> = choix.with_value(|l| l.iter().filter(|c| c.2.get_untracked()).map(|c| c.0.clone()).collect());
                            if codes.is_empty() {
                                ecriture.erreur.set(Some("Cochez au moins une échéance.".into()));
                                return;
                            }
                            let b = AppliquerJalonsBody { annee_id: annee, codes };
                            ecriture.lancer(async move {
                                session::client().jalons_appliquer(&b).await?;
                                Ok("Échéances ajoutées.".to_string())
                            });
                        })>"Ajouter les échéances cochées"</Bouton>
                    }.into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
pub fn Formulaire(
    jalon: Option<JalonDto>,
    donnees: StoredValue<CalendrierAnneeDto>,
    recharger: Callback<()>,
) -> impl IntoView {
    let j = jalon.as_ref();
    let libelle = RwSignal::new(j.map(|j| j.libelle.clone()).unwrap_or_default());
    let consigne = RwSignal::new(j.and_then(|j| j.consigne.clone()).unwrap_or_default());
    let date = RwSignal::new(
        j.and_then(|j| j.date_echeance)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
    );
    let avance = RwSignal::new(j.map_or(14, |j| j.avance_jours).to_string());
    let fonction = RwSignal::new(j.map_or_else(|| "direction".to_string(), |j| j.fonction.clone()));
    let responsable = RwSignal::new(
        j.and_then(|j| j.responsable_user_id)
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let actif = RwSignal::new(j.is_none_or(|j| j.actif));
    let etapes = RwSignal::new(String::new());
    let id = j.map(|j| j.id);
    let base = StoredValue::new(jalon.clone());
    let cle = id.map_or_else(|| "nouveau".to_string(), |i| i.to_string());
    let (personnels, annee) = donnees.with_value(|d| (d.personnels.clone(), d.annee_id));
    let mut qui = vec![(String::new(), "La file de la fonction".to_string())];
    qui.extend(
        personnels
            .into_iter()
            .map(|p| (p.id.to_string(), p.libelle)),
    );
    let fonctions: Vec<(String, String)> = FONCTIONS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let ecriture = Ecriture::nouveau(recharger);
    let envoyer = move |_| {
        let mut b = base
            .with_value(|j| j.as_ref().map(corps_de))
            .unwrap_or(JalonBody {
                annee_id: annee,
                libelle: String::new(),
                consigne: None,
                lien: None,
                date_echeance: None,
                avance_jours: 14,
                fonction: String::new(),
                responsable_user_id: None,
                actif: true,
                etapes: Vec::new(),
                version: None,
                reprendre_calculee: false,
            });
        b.libelle = libelle.get_untracked();
        b.consigne = Some(consigne.get_untracked()).filter(|c| !c.trim().is_empty());
        b.date_echeance = NaiveDate::parse_from_str(&date.get_untracked(), "%Y-%m-%d").ok();
        b.avance_jours = avance.get_untracked().trim().parse().unwrap_or(14);
        b.fonction = fonction.get_untracked();
        b.responsable_user_id = responsable.get_untracked().parse().ok();
        b.actif = actif.get_untracked();
        if id.is_none() {
            b.etapes = etapes.get_untracked().lines().map(str::to_string).collect();
        }
        ecriture.lancer(async move {
            session::client().jalon_enregistrer(id, &b).await?;
            Ok("Échéance enregistrée.".to_string())
        });
    };
    view! {
        <ChampTexte id=format!("cal-{cle}-libelle") libelle="Libellé (sans nom de personne)" valeur=libelle/>
        <ZoneTexte id=format!("cal-{cle}-consigne") libelle="Consigne" valeur=consigne/>
        <ChampTexte id=format!("cal-{cle}-date") libelle="Date" genre="date" valeur=date/>
        <ChampTexte id=format!("cal-{cle}-avance") libelle="Rappel, en jours avant" genre="number" valeur=avance/>
        <Selection id=format!("cal-{cle}-fonction") libelle="Fonction" valeur=fonction options=fonctions/>
        <Selection id=format!("cal-{cle}-resp") libelle="Responsable" valeur=responsable options=qui/>
        {id.is_none().then(|| view! {
            <ZoneTexte id="cal-nouveau-etapes" libelle="Étapes, une par ligne (15 au plus)" valeur=etapes/>
        })}
        <Case id=format!("cal-{cle}-actif") libelle="Active" coche=actif/>
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(envoyer)>"Enregistrer"</Bouton>
        <RetourEcriture ecriture=ecriture/>
    }
}

#[component]
fn Reconduire(donnees: StoredValue<CalendrierAnneeDto>, recharger: Callback<()>) -> impl IntoView {
    let (vers, annees) = donnees.with_value(|d| (d.annee_id, d.annees.clone()));
    let source = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Choisir une année".to_string())];
    options.extend(
        annees
            .into_iter()
            .filter(|a| Some(a.id) != vers)
            .map(|a| (a.id.to_string(), a.libelle)),
    );
    let ecriture = Ecriture::nouveau(recharger);
    let lancer = move |_| {
        let (Ok(de), Some(vers)) = (source.get_untracked().parse::<Uuid>(), vers) else {
            ecriture
                .erreur
                .set(Some("Choisissez l'année à reprendre.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .jalons_reconduire(&ReconduireBody { de, vers })
                .await?;
            Ok("Échéances reconduites ; les dates saisies sont à redonner.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Reprendre les échéances d'une autre année"</summary>
            <Selection id="cal-source" libelle="Année à reprendre" valeur=source options=options/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(lancer)>"Reconduire dans l'année affichée"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </details>
    }
}
