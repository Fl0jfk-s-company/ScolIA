//! Troisième série de petits lots : avis aux familles par issue (SAN-110) et accusé d'une convocation refusé hors famille.

#![allow(dead_code)]

#[path = "separation/harness.rs"]
mod harness;

use axum::http::StatusCode;
use harness::*;
use serde_json::json;

#[test]
fn reglage_des_avis_aux_familles_et_accuse() {
    let Some(m) = monde() else { return };
    rt().block_on(async {
        let dir = m.jeton(Acteur::Direction);
        let prof = m.jeton(Acteur::Prof);
        let url = "/sante/infirmerie/info-famille";
        let r = m.appel("GET", url, Some(&dir), None).await;
        assert_eq!((r.statut, r.json), (StatusCode::OK, json!({ "rentre": true, "secours": true, "retour_classe": false })), "{}", r.texte);
        assert_eq!(m.appel("GET", url, Some(&prof), None).await.statut, StatusCode::FORBIDDEN);
        let n = json!({ "rentre": false, "secours": true, "retour_classe": true });
        assert_eq!(m.appel("PUT", url, Some(&prof), Some(&n)).await.statut, StatusCode::FORBIDDEN);
        let r = m.appel("PUT", url, Some(&dir), Some(&n)).await;
        assert_eq!(r.statut, StatusCode::OK, "{}", r.texte);
        assert_eq!(m.appel("GET", url, Some(&dir), None).await.json, n);

        // L'accusé d'une convocation n'est pas ouvert à qui n'est pas convoqué.
        let autre = format!("/inclusion/mes-convocations/{}/accuse", uuid::Uuid::new_v4());
        let r = m.appel("POST", &autre, Some(&prof), Some(&json!({ "objet": "convocation" }))).await;
        assert!(r.statut == StatusCode::FORBIDDEN || r.statut == StatusCode::NOT_FOUND, "{}", r.texte);
    });
}
