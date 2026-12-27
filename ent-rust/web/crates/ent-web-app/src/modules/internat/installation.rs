//! **Campagne d'installation** (socle 41, lot I8) : page `/web/internat/installation`. Ouvrir ou modifier la campagne
//! d'une année (jours, horaires, durée des créneaux, familles par créneau, créneaux fermés, fenêtre de réservation),
//! voir les créneaux restants et les réservations. Le serveur décide des droits et des règles.

use ent_types::internat_rentree::{CampagneDto, CampagneSaisieDto};
use ent_web_ui::{Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_demandes::nom_eleve;
use super::modele_pilotage::{
    creneaux_fermes, date_fr, date_saisie, jours_installation, texte_fermes, texte_jours,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageInstallationInternat() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Internat : campagne d'installation"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Campagne d'installation".to_string()
            sous_titre="Les familles réservent un créneau pour l'arrivée de leur enfant à la rentrée, depuis le web ou l'application.".to_string()
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée."/> }.into_any(),
            Some(Ok(l)) => {
                // La campagne prépare la rentrée suivante : par défaut, l'année la plus tardive.
                let defaut = l.iter().max_by_key(|a| a.date_debut).map(|a| a.id.to_string()).unwrap_or_default();
                let choix = RwSignal::new(defaut);
                let options: Vec<(String, String)> = l.iter().map(|a| (a.id.to_string(), a.libelle.clone())).collect();
                view! {
                    <Selection id="inst-annee" libelle="Année" valeur=choix options=options/>
                    {move || match Uuid::parse_str(&choix.get()) {
                        Ok(id) => view! { <Annee annee=id/> }.into_any(),
                        Err(_) => view! { <p class="texte-attenue">"Choisissez une année."</p> }.into_any(),
                    }}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Annee(annee: Uuid) -> impl IntoView {
    let version = RwSignal::new(0u32);
    let campagne = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_campagne(annee).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match campagne.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la campagne…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| campagne.refetch())/> }.into_any(),
            Some(Ok(c)) => {
                let id = c.as_ref().map(|c| c.id);
                view! {
                    <Formulaire annee=annee campagne=c ecriture=ecriture/>
                    {id.map(|id| view! { <Suivi campagne=id ecriture=ecriture/> })}
                }.into_any()
            }
        }}
    }
}

#[component]
fn Formulaire(annee: Uuid, campagne: Option<CampagneDto>, ecriture: Ecriture) -> impl IntoView {
    let c = campagne.as_ref();
    let titre = RwSignal::new(c.map_or_else(
        || "Installation à l'internat".to_string(),
        |c| c.titre.clone(),
    ));
    let lieu = RwSignal::new(c.and_then(|c| c.lieu.clone()).unwrap_or_default());
    let duree =
        RwSignal::new(c.map_or_else(|| "30".to_string(), |c| c.duree_creneau_min.to_string()));
    let familles =
        RwSignal::new(c.map_or_else(|| "4".to_string(), |c| c.familles_par_creneau.to_string()));
    let du = RwSignal::new(c.map_or_else(String::new, |c| c.ouverte_du.to_string()));
    let au = RwSignal::new(c.map_or_else(String::new, |c| c.ouverte_au.to_string()));
    let jours = RwSignal::new(c.map_or_else(String::new, |c| texte_jours(&c.jours)));
    let fermes = RwSignal::new(c.map_or_else(String::new, |c| texte_fermes(&c.creneaux_fermes)));
    let existe = campagne.is_some();
    let confirmees = c.map_or(0, |c| c.reservations_confirmees);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Ok(d), Ok(f), Some(ouverte_du), Some(ouverte_au)) = (
            duree.get_untracked().trim().parse::<i16>(),
            familles.get_untracked().trim().parse::<i16>(),
            date_saisie(&du.get_untracked()),
            date_saisie(&au.get_untracked()),
        ) else {
            return ecriture.erreur.set(Some(
                "Vérifiez la durée, les places et la fenêtre de réservation.".to_string(),
            ));
        };
        let Some(jours) = jours_installation(&jours.get_untracked()).filter(|j| !j.is_empty())
        else {
            return ecriture.erreur.set(Some(
                "Saisissez au moins un jour : « 2027-08-30 09:00 17:00 ».".to_string(),
            ));
        };
        let Some(creneaux_fermes) = creneaux_fermes(&fermes.get_untracked()) else {
            return ecriture.erreur.set(Some(
                "Créneaux fermés : « 2027-08-30 12:00 », un par ligne.".to_string(),
            ));
        };
        let l = lieu.get_untracked().trim().to_string();
        let s = CampagneSaisieDto {
            annee_id: annee,
            titre: titre.get_untracked().trim().to_string(),
            lieu: (!l.is_empty()).then_some(l),
            duree_creneau_min: d,
            familles_par_creneau: f,
            ouverte_du,
            ouverte_au,
            jours,
            creneaux_fermes,
        };
        ecriture.lancer(async move {
            session::client().internat_configurer_campagne(&s).await?;
            Ok("Campagne enregistrée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="inst-form">
            <h2 id="inst-form">{if existe { "Modifier la campagne" } else { "Ouvrir la campagne" }}</h2>
            {existe.then(|| view! { <p class="texte-attenue">{format!("{confirmees} réservation(s) confirmée(s).")}</p> })}
            <form on:submit=envoyer novalidate=true>
                <ChampTexte id="inst-titre" libelle="Titre" valeur=titre/>
                <ChampTexte id="inst-lieu" libelle="Lieu (facultatif)" valeur=lieu/>
                <ChampTexte id="inst-duree" libelle="Durée d'un créneau (minutes)" valeur=duree genre="number"/>
                <ChampTexte id="inst-places" libelle="Familles par créneau" valeur=familles genre="number"/>
                <ChampTexte id="inst-du" libelle="Réservation ouverte du" valeur=du genre="date"/>
                <ChampTexte id="inst-au" libelle="au" valeur=au genre="date"/>
                <label class="ui-champ__libelle" for="inst-jours">"Jours d'installation (un par ligne : AAAA-MM-JJ ouverture fermeture)"</label>
                <textarea id="inst-jours" class="ui-controle" rows=4 prop:value=move || jours.get()
                    on:input=move |ev| jours.set(event_target_value(&ev))></textarea>
                <label class="ui-champ__libelle" for="inst-fermes">"Créneaux fermés (AAAA-MM-JJ heure, un par ligne)"</label>
                <textarea id="inst-fermes" class="ui-controle" rows=3 prop:value=move || fermes.get()
                    on:input=move |ev| fermes.set(event_target_value(&ev))></textarea>
                <Bouton soumettre=true variante=Variante::Primaire en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Suivi(campagne: Uuid, ecriture: Ecriture) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let creneaux = session::client()
            .internat_creneaux_campagne(campagne)
            .await?;
        let reservations = session::client()
            .internat_reservations_campagne(campagne)
            .await?;
        Ok::<_, ent_web_api::ApiError>((creneaux, reservations))
    });
    view! {
        <section class="classe-section" aria-labelledby="inst-suivi">
            <h2 id="inst-suivi">"Réservations"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des réservations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((c, r))) => {
                    let restantes: i32 = c.creneaux.iter().map(|c| i32::from(c.restantes)).sum();
                    view! {
                        <p class="texte-attenue">{format!("{} créneau(x), {restantes} place(s) libre(s){}.", c.creneaux.len(), if c.ouverte { "" } else { " (réservation fermée aujourd'hui)" })}</p>
                        {r.is_empty().then(|| view! { <p class="texte-attenue">"Aucune réservation."</p> })}
                        <ul class="ui-liste">
                            {r.into_iter().map(|r| {
                                let id = r.id;
                                let active = r.statut == "confirmee";
                                let detail = format!("{} à {}{}", date_fr(r.jour), r.debut.format("%H:%M"), if active { "" } else { " (annulée)" });
                                view! {
                                    <li class="ui-liste__element">
                                        <div class="ui-liste__principal">
                                            <span class="ui-liste__titre">{nom_eleve(&r.prenom, &r.nom, r.nom.is_none())}</span>
                                            <span class="ui-liste__detail">{detail}</span>
                                        </div>
                                        {active.then(|| view! {
                                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().internat_annuler_reservation_installation(id).await?;
                                                    Ok("Réservation annulée.".to_string())
                                                });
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
