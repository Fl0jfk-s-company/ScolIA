//! Rendu serveur des écrans du **suivi des compétences d'un élève** (socle 22, lots C2 et C3a) : choix de l'élève et
//! fiche de suivi. Aucune base ni backend : seul `routeur_web` est servi ; les données sont chargées par le navigateur
//! avec la session, le serveur rend la structure et les états de chargement.
//!
//! Les droits (positionner, annuler, poser une synthèse), la période ouverte et l'échelle de l'élève sont éprouvés
//! contre la vraie base par `ent-db` (`tests_competences_c2`, `tests_competences_c3`).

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
async fn pages_du_suivi_des_competences_dans_la_coquille() {
    let base = demarrer().await;
    let id = "6f1c3c80-0000-4000-8000-000000000622";
    for chemin in [
        "/web/competences/eleves".to_string(),
        format!("/web/competences/eleves/{id}"),
    ] {
        let page = html(&base, &chemin).await;
        assert!(
            page.contains("Aller au contenu"),
            "{chemin} : lien d'évitement"
        );
        assert!(
            page.contains("Navigation principale"),
            "{chemin} : coquille"
        );
    }
}

/// Le HTML du serveur ne porte aucune donnée d'élève, aucun code de droit ni route interne de l'API.
#[tokio::test]
async fn aucune_donnee_d_eleve_dans_le_html_du_serveur() {
    let base = demarrer().await;
    let id = "6f1c3c80-0000-4000-8000-000000000622";
    for chemin in [
        "/web/competences/eleves".to_string(),
        format!("/web/competences/eleves/{id}"),
    ] {
        let page = html(&base, &chemin).await;
        for interdit in [
            "competences.evaluer",
            "/competences/positionnements",
            "/competences/syntheses",
        ] {
            assert!(
                !page.contains(interdit),
                "{chemin} : « {interdit} » dans le HTML"
            );
        }
    }
}
