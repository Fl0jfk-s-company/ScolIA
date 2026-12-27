//! Rendu serveur des écrans du **quotidien de la discipline** (socle 13, D1 et D2) : observations, exclusions, confiscations,
//! contestations. Aucune base ni backend :
//! les données sont chargées par le navigateur avec la session ; le serveur rend la structure et les états de chargement.
//! Les droits sont éprouvés par `ent-api`/`ent-db`.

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
async fn pages_du_quotidien_dans_la_coquille() {
    let base = demarrer().await;
    for (chemin, attendu) in [
        ("/web/discipline/observations", "Observations"),
        ("/web/discipline/exclusions", "Exclusions de cours"),
        ("/web/discipline/exclusions", "Chargement des exclusions"),
        ("/web/discipline/confiscations", "Objets confisqués"),
        (
            "/web/discipline/contestations",
            "Contestations de punitions",
        ),
    ] {
        let page = html(&base, chemin).await;
        assert!(page.contains(attendu), "{chemin} : {attendu}");
        assert!(
            page.contains("Navigation principale"),
            "{chemin} : coquille"
        );
    }
}
