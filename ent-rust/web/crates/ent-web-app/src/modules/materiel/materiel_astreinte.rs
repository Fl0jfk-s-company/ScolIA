//! Astreinte technique (socle 44) : alertes et accusé, réglages, semaines. Droits, horaires et délais sont ceux du
//! serveur ; l'écran n'en suppose aucun.

use chrono::NaiveTime;
use ent_types::materiel_astreinte::ReglagesAstreinteDto;
use ent_web_ui::{Bouton, Case, ChampTexte, EnTetePage, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// « 07:30 » (ou « 07:30:00 ») en heure.
fn heure(saisie: &str) -> Option<NaiveTime> {
    let s = saisie.trim();
    NaiveTime::parse_from_str(s, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(s, "%H:%M:%S"))
        .ok()
}

#[component]
pub fn PageAstreinte() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Astreinte"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Astreinte".to_string()
            sous_titre="Alertes de sécurité hors horaires, relais et semaines d'astreinte.".to_string()
        />
        <Appels/>
        {move || moteur.get().a("agenda.lieux.gerer").then(|| view! {
            <ReglagesForm/>
            <Astreintes/>
        })}
    }
}

/// Interrupteurs, horaires, délai et numéros utiles. Le serveur refuse ce que l'acteur n'a pas le droit de changer.
#[component]
fn ReglagesForm() -> impl IntoView {
    let reglages =
        LocalResource::new(|| async { session::client().materiel_astreinte_reglages().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglages.refetch()));
    view! {
        <section aria-labelledby="ast-reglages">
            <h2 id="ast-reglages" class="vs-section-titre">"Réglages"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match reglages.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglages.refetch())/> }.into_any(),
                Some(Ok(r)) => view! { <SaisieReglages r=r ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn SaisieReglages(r: ReglagesAstreinteDto, ecriture: Ecriture) -> impl IntoView {
    let astreinte = RwSignal::new(r.astreinte);
    let sms = RwSignal::new(r.sms_astreinte);
    let rappels = RwSignal::new(r.rappels_retard);
    let debut = RwSignal::new(r.heure_debut.format("%H:%M").to_string());
    let fin = RwSignal::new(r.heure_fin.format("%H:%M").to_string());
    let relais = RwSignal::new(r.relais_minutes.to_string());
    let numeros = RwSignal::new(r.numeros_utiles.unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <Case id="ast-active" libelle="Astreinte active" coche=astreinte/>
        <Case id="ast-sms" libelle="Ajouter les SMS d'astreinte" coche=sms/>
        <Case id="ast-rappels" libelle="Rappeler les prêts en retard (le lendemain, puis une semaine après)" coche=rappels/>
        <ChampTexte id="ast-ouverture" libelle="Début du service" valeur=debut genre="time"/>
        <ChampTexte id="ast-fermeture" libelle="Fin du service" valeur=fin genre="time"/>
        <ChampTexte id="ast-relais" libelle="Relais à la direction après (minutes, de 5 à 60)" valeur=relais inputmode="numeric"/>
        <ZoneTexte id="ast-numeros" libelle="Numéros utiles" valeur=numeros/>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let (Some(d), Some(f), Ok(m)) = (heure(&debut.get_untracked()), heure(&fin.get_untracked()), relais.get_untracked().trim().parse::<i32>()) else {
                erreur.set(Some("Indiquez les heures et le délai.".into()));
                return;
            };
            erreur.set(None);
            let n = numeros.get_untracked();
            let r = ReglagesAstreinteDto {
                astreinte: astreinte.get_untracked(),
                relais_minutes: m,
                sms_astreinte: sms.get_untracked(),
                heure_debut: d,
                heure_fin: f,
                numeros_utiles: Some(n.trim().to_string()).filter(|x| !x.is_empty()),
                rappels_retard: rappels.get_untracked(),
            };
            ecriture.lancer(async move {
                session::client().materiel_astreinte_reglages_definir(&r).await?;
                Ok("Réglages enregistrés.".to_string())
            })
        })>"Enregistrer les réglages"</Bouton>
    }
}

#[component]
fn Astreintes() -> impl IntoView {
    let semaines = LocalResource::new(|| async { session::client().materiel_astreintes().await });
    let agents =
        LocalResource::new(|| async { session::client().materiel_astreinte_agents().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        semaines.refetch();
    }));
    let agent = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let telephone = RwSignal::new(String::new());
    let remplacer = RwSignal::new(false);
    view! {
        <section aria-labelledby="ast-astreintes">
            <h2 id="ast-astreintes" class="vs-section-titre">"Astreintes"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || semaines.get().and_then(Result::ok).map(|l| view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|s| {
                        let id = s.id;
                        let tel = s.telephone.unwrap_or_else(|| if s.sans_numero { "sans numéro".to_string() } else { "numéro visible la semaine d'astreinte".to_string() });
                        view! {
                            <li class="voy-ligne">
                                <span>{format!("Du {} au {} : {} · {tel}", s.debut.format("%d/%m"), s.fin.format("%d/%m/%Y"), s.agent_nom)}</span>
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().materiel_astreinte_annuler(id).await?;
                                        Ok("Astreinte annulée.".to_string())
                                    })
                                })>"Annuler"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {move || agents.get().and_then(Result::ok).map(|l| {
                let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(l.into_iter().map(|a| (a.id.to_string(), if a.sans_numero { format!("{} (sans numéro)", a.nom) } else { a.nom }))).collect();
                view! { <Selection id="ast-agent" libelle="Agent" valeur=agent options=choix/> }
            })}
            <ChampTexte id="ast-debut" libelle="Du" valeur=debut genre="date"/>
            <ChampTexte id="ast-fin" libelle="Au" valeur=fin genre="date"/>
            <ChampTexte id="ast-tel" libelle="Numéro de service (il reçoit le SMS d'alerte ; vide : numéro du compte)" valeur=telephone/>
            <Case id="ast-remplacer" libelle="Remplacer l'astreinte déjà prévue (échange)" coche=remplacer/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(a) = Uuid::parse_str(&agent.get_untracked()) else { return };
                let (d, f, t, r) = (debut.get_untracked(), fin.get_untracked(), telephone.get_untracked(), remplacer.get_untracked());
                ecriture.lancer(async move {
                    session::client().materiel_astreinte_declarer(a, &d, &f, &t, r).await?;
                    Ok("Astreinte enregistrée.".to_string())
                })
            })>"Enregistrer l'astreinte"</Bouton>
        </section>
    }
}

#[component]
fn Appels() -> impl IntoView {
    let appels = LocalResource::new(|| async { session::client().materiel_appels().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| appels.refetch()));
    view! {
        {move || appels.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section aria-labelledby="ast-appels">
                <h2 id="ast-appels" class="vs-section-titre">"Alertes de sécurité"</h2>
                <RetourEcriture ecriture=ecriture/>
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|a| {
                        let id = a.intervention_id;
                        let etat = if a.accuse_le.is_some() { "reçue" } else if a.relais_le.is_some() { "relayée à la direction, sans accusé" } else { "en attente d'accusé" };
                        view! {
                            <li class="voy-ligne">
                                <span>{format!("{} · {etat}", a.lieu.unwrap_or_else(|| "lieu non précisé".to_string()))}</span>
                                {a.accuse_le.is_none().then(|| view! {
                                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().materiel_accuser(id).await?;
                                            Ok("Réception accusée.".to_string())
                                        })
                                    })>"J'accuse réception"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// À placer dans « Signaler un problème », **avant** le bouton d'envoi : numéros d'urgence pour un risque de sécurité,
/// et demandes déjà ouvertes au même endroit.
#[component]
pub fn AvantEnvoi(nature: RwSignal<String>, lieu: RwSignal<String>) -> impl IntoView {
    let consignes = LocalResource::new(|| async { session::client().materiel_consignes().await });
    let proches = LocalResource::new(move || {
        let l = lieu.get();
        async move {
            if l.trim().chars().count() < 2 {
                Ok(Vec::new())
            } else {
                session::client().materiel_similaires(&l).await
            }
        }
    });
    view! {
        {move || (nature.get() == "securite").then(|| consignes.get().and_then(Result::ok).map(|c| view! {
            <div role="alert">
                <p><strong>{format!("Danger immédiat : appelez les secours. {}", c.numeros_urgence)}</strong></p>
                {c.numeros_utiles.map(|n| view! { <p>{n}</p> })}
                <p>{if c.de_garde {
                    format!("Hors des heures de service, l'astreinte est prévenue ; sans réponse en {} minutes, la direction l'est.", c.relais_minutes)
                } else {
                    "La direction est prévenue ; ScolIA ne remplace pas les secours.".to_string()
                }}</p>
            </div>
        }))}
        {move || proches.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <p role="status">{format!("Déjà signalé ici depuis sept jours ({} demande(s), la dernière le {}) : vérifiez avant de doubler.",
                l.len(), l[0].cree_le.format("%d/%m"))}</p>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heures() {
        assert_eq!(heure("07:30"), NaiveTime::from_hms_opt(7, 30, 0));
        assert_eq!(heure("18:00:00"), NaiveTime::from_hms_opt(18, 0, 0));
        assert_eq!(heure("midi"), None);
    }
}
