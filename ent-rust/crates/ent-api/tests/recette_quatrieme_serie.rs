//! Quatrième série de petits lots : réglage des textes non relus, gel des règles à la rentrée, relais de communication et
//! indicateurs de pilotage neufs.

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use harness::*;
use serde_json::json;

#[test]
fn reglages_relais_et_indicateurs() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let prof = m.jeton(Acteur::Prof);
        let parent = m.jeton(Acteur::Parent);

        // Textes non relus : bloqués seulement si l'établissement le demande.
        let r = m.appel("GET", "/accords/reglage", Some(&dir), None).await;
        assert_eq!((r.statut, r.json), (StatusCode::OK, json!({ "exiger_relecture": false })), "{}", r.texte);
        assert_eq!(m.appel("GET", "/accords/reglage", Some(&prof), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("PUT", "/accords/reglage", Some(&dir), Some(&json!({ "exiger_relecture": true }))).await;
        assert_eq!((r.statut, r.json), (StatusCode::OK, json!({ "exiger_relecture": true })), "{}", r.texte);
        let r = m.appel("PUT", "/accords/reglage", Some(&dir), Some(&json!({ "exiger_relecture": false }))).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);

        // Semaine de rentrée : 7 jours par défaut, réglable par la direction.
        let url = "/regles/gel-rentree";
        let r = m.appel("GET", url, Some(&dir), None).await;
        assert_eq!((r.statut, r.json), (StatusCode::OK, json!({ "jours": 7 })), "{}", r.texte);
        assert_eq!(m.appel("PUT", url, Some(&prof), Some(&json!({ "jours": 0 }))).await.statut, StatusCode::FORBIDDEN);
        assert!(m.appel("PUT", url, Some(&dir), Some(&json!({ "jours": 90 }))).await.statut.is_client_error());
        let r = m.appel("PUT", url, Some(&dir), Some(&json!({ "jours": 10 }))).await;
        assert_eq!((r.statut, r.json), (StatusCode::OK, json!({ "jours": 10 })), "{}", r.texte);

        // Relais de communication : déclaré et retiré par l'administration, jamais lu par la famille.
        let url = format!("/dossier/eleves/{}/relais", m.a.objets.eleve);
        let corps = json!({ "nom": "Tante Pétunia", "langue": "anglais", "mineur": false });
        assert_eq!(m.appel("POST", &url, Some(&parent), Some(&corps)).await.statut, StatusCode::FORBIDDEN);
        assert_eq!(m.appel("GET", &url, Some(&parent), None).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("POST", &url, Some(&dir), Some(&corps)).await;
        assert_eq!(r.statut, StatusCode::CREATED, "{}", r.texte);
        let r = m.appel("GET", &url, Some(&dir), None).await;
        assert_eq!(r.json[0]["nom"], json!("Tante Pétunia"), "{}", r.texte);
        let id = r.json[0]["id"].as_str().unwrap().to_string();
        assert_eq!(m.appel("DELETE", &format!("{url}/{id}"), Some(&dir), None).await.statut, StatusCode::NO_CONTENT);
        assert_eq!(m.appel("GET", &url, Some(&dir), None).await.json, json!([]));

        // Indicateurs neufs : au catalogue de la direction, et calculables sans panne.
        let cat = m.appel("GET", "/pilotage/indicateurs", Some(&dir), None).await;
        let annees = m.appel("GET", "/referentiel/annees", Some(&dir), None).await;
        let annee = &annees.json[0];
        let p = m
            .appel("POST", "/pilotage/periodes", Some(&dir), Some(&json!({ "annee_id": annee["id"], "nature": "annee",
                "debut": annee["date_debut"], "fin": annee["date_fin"] })))
            .await;
        assert_eq!(p.statut, StatusCode::CREATED, "{} {}", annees.texte, p.texte);
        for code in ["automatismes.effets", "automatismes.non_pertinentes", "services.repas_passages", "services.repas_gaspillage"] {
            assert!(cat.texte.contains(code), "{code} absent du catalogue : {}", cat.texte);
            let r = m.appel("POST", "/pilotage/calculs", Some(&dir), Some(&json!({ "code": code, "periode_id": p.json["id"] }))).await;
            // Rien à compter : refus métier possible, jamais une panne.
            assert!(!r.statut.is_server_error(), "{code} : {} {}", r.statut, r.texte);
        }
    });
}
