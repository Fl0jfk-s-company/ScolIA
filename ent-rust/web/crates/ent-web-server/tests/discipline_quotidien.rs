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

#[tokio::test]
async fn pages_conseil_et_effacement_dans_la_coquille() {
    let base = demarrer().await;
    let id = "6f1c3c80-0000-4000-8000-000000000615";
    for chemin in [
        "/web/discipline/conseil".to_string(),
        "/web/discipline/conseil/membres".to_string(),
        "/web/discipline/conseil/nouvelle".to_string(),
        format!("/web/discipline/conseil/seances/{id}"),
        format!("/web/discipline/conseil/seances/{id}/dossier/{id}"),
        format!("/web/discipline/conseil/recours/{id}"),
        format!("/web/discipline/procedures/{id}/conseil"),
        format!("/web/discipline/procedures/{id}/contestations"),
        "/web/discipline/effacement".to_string(),
        "/web/discipline/droits-acces".to_string(),
        "/web/discipline/sanctions-enregistrees".to_string(),
        "/web/discipline/mon-effacement".to_string(),
    ] {
        let page = html(&base, &chemin).await;
        assert!(
            page.contains("Navigation principale"),
            "{chemin} : coquille"
        );
        assert!(page.contains("Aller au contenu"), "{chemin} : accès direct");
    }
}
