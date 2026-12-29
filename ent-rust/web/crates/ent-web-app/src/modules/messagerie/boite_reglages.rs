//! Réglages d'une boîte de service (MSG-161, 167, 169, 170) et ses délais de réponse (MSG-173).

use chrono::TimeZone;
use ent_types::messagerie_boites::BoiteServiceDto;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::date_longue;

const JOURS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];

#[component]
pub fn DelaisBoiteVue(boite: Uuid) -> impl IntoView {
    let delais =
        LocalResource::new(move || async move { session::client().delais_boite(boite).await.ok() });
    view! {
        {move || delais.get().flatten().map(|d| {
            let ancien = d.plus_ancien_le.map(|t| format!(" · le plus ancien du {}", date_longue(t.date_naive())));
            let mediane = d.mediane_heures.map(|h| format!(" · première réponse en {h:.0} h (médiane, 90 jours)"));
            view! { <p class="texte-attenue">{format!("{} à traiter", d.ouverts)}{ancien}{mediane}</p> }
        })}
    }
}

#[component]
pub fn ReglagesBoite(boite: BoiteServiceDto) -> impl IntoView {
    let id = boite.id;
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let accueil = RwSignal::new(boite.message_accueil.clone().unwrap_or_default());
    let auto = RwSignal::new(boite.reponse_auto.clone().unwrap_or_default());
    let delai = RwSignal::new(boite.delai_vise_jours.to_string());
    let actif = RwSignal::new(boite.actif);
    let parametrer = move |_| {
        let Ok(d) = delai.get_untracked().trim().parse::<i16>() else {
            ecriture
                .erreur
                .set(Some("Le délai est un nombre de jours.".into()));
            return;
        };
        let (a, r, ac) = (
            accueil.get_untracked(),
            auto.get_untracked(),
            actif.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .parametrer_boite(id, &a, &r, d, ac)
                .await?;
            Ok("Réglages enregistrés.".to_string())
        });
    };

    let jours: Vec<RwSignal<bool>> = (0..7).map(|i| RwSignal::new(i < 5)).collect();
    let jours = StoredValue::new(jours);
    let debut = RwSignal::new("08:00".to_string());
    let fin = RwSignal::new("17:00".to_string());
    let horaires = move |_| {
        let (d, f) = (debut.get_untracked(), fin.get_untracked());
        let plages: Vec<(u8, String, String)> = jours.with_value(|j| {
            j.iter()
                .enumerate()
                .filter(|(_, c)| c.get_untracked())
                .map(|(i, _)| (i as u8 + 1, format!("{d}:00"), format!("{f}:00")))
                .collect()
        });
        ecriture.lancer(async move {
            session::client().horaires_boite(id, &plages).await?;
            Ok("Horaires enregistrés.".to_string())
        });
    };

    let mission = RwSignal::new(String::new());
    let missions = LocalResource::new(|| async { session::client().types_de_mission().await.ok() });
    let rattacher = move |_| {
        let Ok(m) = Uuid::parse_str(&mission.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez la mission.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client().mission_boite(id, m).await?;
            Ok("Les porteurs de cette mission lisent la boîte.".to_string())
        });
    };

    let membres = LocalResource::new(move || async move {
        session::client().membres_boite_service(id).await.ok()
    });
    let astreint = RwSignal::new(String::new());
    let ast_du = RwSignal::new(String::new());
    let ast_au = RwSignal::new(String::new());
    let astreinte = move |_| {
        let lire = |t: String| {
            chrono::NaiveDateTime::parse_from_str(&t, "%Y-%m-%dT%H:%M")
                .ok()
                .and_then(|n| chrono::Local.from_local_datetime(&n).earliest())
                .map(|d| d.with_timezone(&chrono::Utc))
        };
        let (Ok(p), Some(d), Some(a)) = (
            Uuid::parse_str(&astreint.get_untracked()),
            lire(ast_du.get_untracked()),
            lire(ast_au.get_untracked()),
        ) else {
            ecriture
                .erreur
                .set(Some("Indiquez la personne et les deux instants.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client().astreinte_boite(id, p, d, a).await?;
            Ok("Astreinte enregistrée.".to_string())
        });
    };

    let etiquette = RwSignal::new(String::new());
    let creer_etiquette = move |_| {
        let libelle = etiquette.get_untracked().trim().to_string();
        let code: String = libelle
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(30)
            .collect();
        if libelle.is_empty() {
            ecriture.erreur.set(Some("Nommez l'étiquette.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .etiquette_boite(id, &code, &libelle)
                .await?;
            etiquette.try_set(Default::default());
            Ok(format!("Étiquette « {libelle} » créée (code {code})."))
        });
    };

    view! {
        <details>
            <summary>"Réglages de la boîte"</summary>
            <RetourEcriture ecriture=ecriture/>
            <ZoneTexte id="boite-accueil" libelle="Message d'accueil" valeur=accueil/>
            <ZoneTexte id="boite-auto" libelle="Réponse automatique hors horaires" valeur=auto/>
            <ChampTexte id="boite-delai" libelle="Délai de réponse annoncé (jours)" valeur=delai genre="number"/>
            <Case id="boite-active" libelle="Boîte ouverte aux familles" coche=actif/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(parametrer)>"Enregistrer"</Bouton>

            <h3>"Horaires"</h3>
            {jours.get_value().into_iter().enumerate().map(|(i, c)| view! {
                <Case id=format!("boite-jour-{i}") libelle=JOURS[i] coche=c/>
            }).collect_view()}
            <ChampTexte id="boite-debut" libelle="De" valeur=debut genre="time"/>
            <ChampTexte id="boite-fin" libelle="À" valeur=fin genre="time"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(horaires)>"Remplacer les horaires"</Bouton>

            <h3>"Membres par mission"</h3>
            {move || missions.get().flatten().map(|l| view! {
                <Selection id="boite-mission" libelle="Mission" valeur=mission
                    options={std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.iter().map(|m| (m.id.to_string(), m.libelle.clone())))
                        .collect::<Vec<_>>()}/>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(rattacher)>"Rattacher la mission"</Bouton>
            })}

            <h3>"Astreinte pour les messages urgents"</h3>
            {move || membres.get().flatten().map(|l| view! {
                <Selection id="boite-astreint" libelle="Personne (membre)" valeur=astreint
                    options={std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.iter().map(|m| (m.personne_id.to_string(), m.nom_affiche.clone())))
                        .collect::<Vec<_>>()}/>
            })}
            <ChampTexte id="boite-ast-du" libelle="Du" valeur=ast_du genre="datetime-local"/>
            <ChampTexte id="boite-ast-au" libelle="Au" valeur=ast_au genre="datetime-local"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(astreinte)>"Enregistrer l'astreinte"</Bouton>

            <h3>"Étiquettes"</h3>
            <ChampTexte id="boite-etiquette" libelle="Nouvelle étiquette" valeur=etiquette/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(creer_etiquette)>"Créer l'étiquette"</Bouton>
        </details>
    }
}
