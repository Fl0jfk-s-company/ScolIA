//! Rendu serveur des écrans **rattrapages et dispenses** (socle 21, lot V4). Aucune base ni backend : les données sont
//! chargées par le navigateur avec la session ; le serveur rend la structure et les états de chargement. Droits,
//! échéances et zéro sont éprouvés par `ent-api`/`ent-db`.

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
async fn rattrapages_dans_la_coquille() {
    let base = demarrer().await;
    let id = "6f1c3c80-0000-4000-8000-000000000741";
    let page = html(&base, &format!("/web/evaluations/rattrapages/{id}")).await;
    for attendu in [
        "Rattrapages et absents",
        "Convocations",
        "Chargement des rattrapages",
        "Aménagements à prévoir",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    assert!(page.contains("Navigation principale"));
}

#[tokio::test]
async fn dispenses_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/evaluations/dispenses").await;
    for attendu in [
        "Dispenses et absences",
        "Absences répétées aux évaluations",
        "Chargement des périodes",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
}

#[tokio::test]
async fn alertes_precoces_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/evaluations/alertes").await;
    for attendu in [
        "Alertes précoces",
        "Ce que ces alertes sont",
        "Chargement des périodes",
        "Réglage et journal",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
}

#[tokio::test]
async fn seances_de_rattrapage_dans_la_coquille() {
    let base = demarrer().await;
    let page = html(&base, "/web/evaluations/seances").await;
    for attendu in [
        "Séances de rattrapage",
        "Conflits d",
        "Chargement des séances",
    ] {
        assert!(page.contains(attendu), "{attendu}");
    }
    // Organiser suit le droit du serveur, inconnu au rendu serveur.
    assert!(!page.contains("Organiser une séance"));
}
