//! Rendu serveur des écrans de **fin de conservation** (socle 27, G6 à G8 et G10). Aucune base ni backend : seul
//! `routeur_web` est servi ; les données sont chargées par le navigateur avec la session.
//!
//! Les droits et les effets sont éprouvés contre le vrai backend par `ent-api` et `ent-db`.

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
async fn pages_de_la_conservation_dans_la_coquille() {
    let base = demarrer().await;
    let id = "6f1c3c80-0000-4000-8000-000000000627";
    for (chemin, attendu) in [
        (
            "/web/rgpd/conservation",
            "Chargement des fins de conservation",
        ),
        (
            &format!("/web/rgpd/conservation/lots/{id}"),
            "Chargement de la relecture",
        ),
        ("/web/rgpd/gels", "Chargement des dossiers"),
        ("/web/rgpd/requisitions", "Chargement des r"),
        ("/web/rgpd/archives", "Chargement des versements"),
        ("/web/rgpd/fin-contrat", "Chargement de la fin de contrat"),
    ] {
        let page = html(&base, chemin).await;
        assert!(page.contains(attendu), "{chemin} : {attendu}");
        assert_eq!(page.matches("<h1").count(), 1, "{chemin} : un seul titre");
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

/// Les phrases qui rassurent sont là avant tout chargement.
#[tokio::test]
async fn les_pages_disent_ce_qu_elles_ne_font_pas() {
    let base = demarrer().await;
    for (chemin, phrase) in [
        ("/web/rgpd/conservation", "sans relecture et confirmation"),
        ("/web/rgpd/archives", "pas un système d"),
        ("/web/rgpd/fin-contrat", "par cette page"),
    ] {
        let page = html(&base, chemin).await;
        assert!(page.contains(phrase), "{chemin} : {phrase}");
    }
}
