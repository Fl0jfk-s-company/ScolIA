//! Enregistrer un retour de net-entreprises d'une DSN déposée (accusé, bilan d'anomalies, taux de prélèvement). Saisie à l'écran :
//! la lecture du fichier officiel attend son format.

use chrono::NaiveDate;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

/// Une anomalie par saisie : « code ; bloquante|non_bloquante|information ; rubrique », séparées par « | ».
fn lire_anomalies(s: &str) -> Result<Vec<Value>, ApiError> {
    let refus = || {
        ApiError::Invalide(
            "Anomalies : « code ; bloquante, non_bloquante ou information ; rubrique », séparées par « | ».".into(),
        )
    };
    s.split('|')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(|x| {
            let p: Vec<&str> = x.split(';').map(str::trim).collect();
            match p.as_slice() {
                [code, gravite, rubrique] => {
                    Ok(json!({ "code": code, "gravite": gravite, "rubrique": rubrique }))
                }
                _ => Err(refus()),
            }
        })
        .collect()
}

/// Taux en pourcentage (« 7,5 ») rendu en centièmes de pour cent.
fn taux_centiemes(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let (e, d) = s.split_once('.').unwrap_or((s.as_str(), ""));
    if d.len() > 2 || e.is_empty() || !e.chars().chain(d.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let d = format!("{d:0<2}");
    Some(e.parse::<i64>().ok()?.checked_mul(100)? + d.parse::<i64>().ok()?)
}

#[component]
pub(super) fn Retour(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("accuse".to_string());
    let recu = RwSignal::new(aujourdhui().to_string());
    let anomalies = RwSignal::new(String::new());
    let salarie = RwSignal::new(String::new());
    let taux = RwSignal::new(String::new());
    let effet = RwSignal::new(String::new());
    let salaries = LocalResource::new(|| async {
        session::client()
            .paie_compl_lire::<Vec<ent_types::paie_complements::PersonneChoixDto>>(
                "/rh/garanties/salaries",
            )
            .await
    });
    let envoyer = Callback::new(move |_| {
        let (n, r, a, s, t, d) = (
            nature.get_untracked(),
            recu.get_untracked(),
            anomalies.get_untracked(),
            salarie.get_untracked(),
            taux.get_untracked(),
            effet.get_untracked(),
        );
        ecriture.lancer(async move {
            let recu_le: NaiveDate = r
                .parse()
                .map_err(|_| ApiError::Invalide("Date de réception invalide.".into()))?;
            let liste_anomalies = if n == "bilan" {
                lire_anomalies(&a)?
            } else {
                Vec::new()
            };
            let liste_taux = if n == "crm_nominatif" {
                let salarie_id: Uuid = s
                    .parse()
                    .map_err(|_| ApiError::Invalide("Choisissez un salarié.".into()))?;
                let c = taux_centiemes(&t)
                    .ok_or_else(|| ApiError::Invalide("Taux invalide.".into()))?;
                let date_effet: NaiveDate = d
                    .parse()
                    .map_err(|_| ApiError::Invalide("Date d'effet invalide.".into()))?;
                vec![json!({ "salarie_id": salarie_id, "taux_centiemes": c, "date_effet": date_effet })]
            } else {
                Vec::new()
            };
            let empreinte = session::client().paie_dsn_empreinte(id).await?;
            let corps = json!({
                "nature": n,
                "empreinte_declaration": empreinte,
                "recu_le": recu_le,
                "anomalies": liste_anomalies,
                "taux": liste_taux,
            });
            session::client()
                .paie_compl_envoyer::<_, ent_types::paie_rh::RetourDsnDto>(
                    &format!("/paie/dsn/{id}/retours"),
                    &corps,
                )
                .await?;
            Ok("Retour enregistré.".to_string())
        });
    });
    view! {
        <details>
            <summary>"Enregistrer un retour de net-entreprises"</summary>
            <Selection id=format!("ret-nature-{id}") libelle="Retour" valeur=nature options=vec![
                ("accuse".to_string(), "Accusé de réception".to_string()),
                ("bilan".to_string(), "Bilan des anomalies".to_string()),
                ("crm_nominatif".to_string(), "Taux de prélèvement d'un salarié".to_string()),
            ]/>
            <ChampTexte id=format!("ret-recu-{id}") libelle="Reçu le" valeur=recu genre="date"/>
            {move || match nature.get().as_str() {
                "bilan" => view! {
                    <ChampTexte id=format!("ret-ano-{id}") libelle="Anomalies (code ; gravité ; rubrique, séparées par |)" valeur=anomalies/>
                }.into_any(),
                "crm_nominatif" => view! {
                    {move || salaries.get().and_then(Result::ok).map(|l| {
                        let mut options = vec![(String::new(), "Choisir un salarié".to_string())];
                        options.extend(l.into_iter().map(|p| (p.id.to_string(), p.libelle)));
                        view! { <Selection id=format!("ret-sal-{id}") libelle="Salarié" valeur=salarie options=options/> }
                    })}
                    <ChampTexte id=format!("ret-taux-{id}") libelle="Taux en %" valeur=taux inputmode="decimal"/>
                    <ChampTexte id=format!("ret-effet-{id}") libelle="Date d'effet" valeur=effet genre="date"/>
                }.into_any(),
                _ => ().into_any(),
            }}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=envoyer>"Enregistrer le retour"</Bouton>
        </details>
    }
}
