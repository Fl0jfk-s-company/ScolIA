//! Rendu serveur des écrans **suivi éducatif et commission éducative** (socle 13, lot D8). Aucune base ni backend : les
//! données sont chargées par le navigateur avec la session ; le serveur rend la structure et les états de chargement.
//! Droits, confidentialité des entrées et refus sont éprouvés par `ent-api`/`ent-db`.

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
async fn suivis_educatifs_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/discipline/suivis").await;
    for attendu in [
        "Suivi éducatif",
        "Les suivis",
        "Catalogue des mesures éducatives",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    // Ouvrir un suivi suit le droit de gestion, inconnu au rendu serveur.
    assert!(!page.contains("Ouvrir un suivi"));
    assert!(page.contains("Navigation principale"));
    let id = "6f1c3c80-0000-4000-8000-000000000d81";
    let page = html(&base, &format!("/web/discipline/suivis/{id}")).await;
    assert!(page.contains("Chargement du suivi"), "chargement du suivi");
}

#[tokio::test]
async fn commission_educative_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/discipline/commission").await;
    for attendu in [
        "Commission éducative",
        "Chargement des cas en attente",
        "Planifier une séance",
        "Membres de la commission",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    let id = "6f1c3c80-0000-4000-8000-000000000d82";
    let page = html(&base, &format!("/web/discipline/commission/{id}")).await;
    assert!(
        page.contains("Chargement de la séance"),
        "chargement de la séance"
    );
}
