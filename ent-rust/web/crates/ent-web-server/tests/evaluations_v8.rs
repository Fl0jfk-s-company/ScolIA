//! Rendu serveur de l'écran du **fin de période** (socle 21, lot V8a). Aucune base ni backend : les données sont
//! chargées par le navigateur avec la session ; le serveur rend la structure et les états de chargement. Droits,
//! états et refus sont éprouvés par `ent-api`/`ent-db`.

use ent_web_server::{options_leptos, routeur_web};

async fn demarrer() -> String {
    let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = ecoute.local_addr().unwrap();
    let app = routeur_web(options_leptos());
    tokio::spawn(async move {
        axum::serve(ecoute, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn html(base: &str, chemin: &str) -> String {
    let rep = reqwest::get(format!("{base}{chemin}")).await.unwrap();
    assert_eq!(rep.status(), 200, "{chemin}");
    let csp = rep.headers()["content-security-policy"].to_str().unwrap();
    assert!(
        csp.contains("script-src 'self' 'nonce-"),
        "{chemin} : CSP à nonce"
    );
    assert!(
        !csp.contains("'unsafe-inline'"),
        "{chemin} : pas de script en ligne"
    );
    assert_eq!(rep.headers()["cache-control"], "no-store", "{chemin}");
    let page = rep.text().await.unwrap();
    assert!(page.contains(r#"<html lang="fr""#), "{chemin}");
    assert!(
        !page.contains(" style=\""),
        "{chemin} : style en ligne interdit"
    );
    page
}

#[tokio::test]
async fn fin_de_periode_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/evaluations/fin-de-periode").await;
    for attendu in [
        "Fin de période",
        "Chargement des périodes",
        "Choisissez une période et une classe",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    assert!(page.contains("Navigation principale"));
}

#[tokio::test]
async fn corrections_apres_arret_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/evaluations/corrections").await;
    for attendu in [
        "Corrections après l'arrêt",
        "Chargement des demandes de correction",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
}
