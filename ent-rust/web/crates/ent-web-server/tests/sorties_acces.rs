//! Rendu serveur de l'écran « Accès après la sortie » (socle 27, palier G12). Les droits et les dates sont éprouvés par
//! `ent-db` (`tests_rgpd_g12.rs`).

use ent_web_server::{options_leptos, routeur_web};

#[tokio::test]
async fn ecran_des_sorties_dans_la_coquille_sans_donnee() {
    let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = ecoute.local_addr().unwrap();
    let app = routeur_web(options_leptos());
    tokio::spawn(async move { axum::serve(ecoute, app).await.unwrap() });
    let rep = reqwest::get(format!("http://{addr}/web/conservation/sorties"))
        .await
        .unwrap();
    assert_eq!(rep.status(), 200);
    assert_eq!(rep.headers()["cache-control"], "no-store");
    let page = rep.text().await.unwrap();
    for attendu in [
        "Accès après la sortie",
        "Chargement des sorties",
        "Navigation principale",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    assert!(!page.contains(" style=\""), "style en ligne interdit");
}
