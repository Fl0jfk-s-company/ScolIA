//! Rendu serveur des écrans **exécution des sanctions et accueil** (socle 13, lot D4). Aucune base ni backend : les
//! données sont chargées par le navigateur avec la session ; le serveur rend la structure et les états de chargement.
//! Droits, calcul des jours, états attendus et refus sont éprouvés par `ent-api`/`ent-db`.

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
async fn execution_des_sanctions_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/discipline/execution").await;
    for attendu in [
        "Exécution des sanctions",
        "Chargement de la file à suivre",
        "Structures partenaires",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    assert!(page.contains("Navigation principale"));
    let id = "6f1c3c80-0000-4000-8000-000000000d41";
    let page = html(&base, &format!("/web/discipline/execution/{id}")).await;
    assert!(
        page.contains("Chargement de l"),
        "chargement de l'exécution"
    );
}

#[tokio::test]
async fn accueil_et_acces_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/discipline/accueil").await;
    for attendu in [
        "Accueil et accès",
        "Chargement de la liste du jour",
        "Remise contrôlée d",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    // Réservée à la direction : rien n'est proposé avant que les droits soient connus.
    assert!(!page.contains("Suspension conservatoire de l"));
}
