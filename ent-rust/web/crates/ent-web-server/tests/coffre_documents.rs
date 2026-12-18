//! Rendu serveur de l'écran « Mes documents » (socle 7, lot D12c) : le coffre dans la coquille. Aucune base ni
//! backend : les données sont chargées par le navigateur avec la session ; le serveur rend la structure.
//! Les droits, le lien avec autorité parentale et la sensibilité sont éprouvés côté serveur d'API (`ent-api`, `ent-db`).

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
async fn la_page_mes_documents_est_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/mes-documents").await;
    assert!(page.contains("Aller au contenu"), "lien d'évitement");
    assert!(page.contains("Navigation principale"), "coquille");
    assert!(page.contains("Mes documents"), "titre de la page");
}

#[tokio::test]
async fn la_page_documents_d_un_eleve_est_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(
        &base,
        "/web/eleves/6f1c3c80-0000-4000-8000-000000000607/documents",
    )
    .await;
    assert!(page.contains("Aller au contenu"), "lien d'évitement");
    assert!(page.contains("Navigation principale"), "coquille");
}
