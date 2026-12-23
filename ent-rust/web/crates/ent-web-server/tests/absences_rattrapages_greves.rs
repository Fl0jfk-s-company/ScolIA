//! Absences des personnels (socle 15, écrans A8 et A9) : pages rendues par le serveur (rattrapages dus, grève et
//! tableau de crise), avec la CSP et sans style ni script en ligne. Les parcours d'écriture sont couverts par les
//! tests d'`ent-api` (`tests_absences_personnels`) ; l'écran n'ajoute aucune règle.
//!
//! Lancement :
//!   cd ent-rust/web && cargo test -p ent-web-server --features labo --test absences_rattrapages_greves -- --test-threads=1 --nocapture
//!
//! Sans `ENT_DATABASE_URL`, le test est ignoré (message « SKIP »).
#![cfg(feature = "labo")]

use std::net::SocketAddr;

async fn demarrer() -> Option<String> {
    let Ok(url) = std::env::var("ENT_DATABASE_URL") else {
        eprintln!("SKIP : ENT_DATABASE_URL absent");
        return None;
    };
    let parsed = ent_db::assert_local_postgres_url(&url)
        .unwrap_or_else(|e| panic!("base de test locale uniquement : {e}"));
    let nom_base = parsed.path().trim_start_matches('/').to_ascii_lowercase();
    assert!(
        ["test", "proto", "lab"]
            .iter()
            .any(|m| nom_base.contains(m)),
        "le nom de la base doit contenir test, proto ou lab (refusé : {nom_base})"
    );
    let (app, _) = ent_web_server::routeur_complet()
        .await
        .expect("démarrage ent-api + web");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    Some(format!("http://{addr}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_pages_rattrapages_et_greves_sont_rendues_avec_csp_et_sans_style_en_ligne() {
    let Some(base) = demarrer().await else { return };
    for (chemin, titre) in [
        ("/web/personnel/rattrapages", "Rattrapages"),
        ("/web/personnel/greves", "Grève et tableau de crise"),
    ] {
        let r = reqwest::get(format!("{base}{chemin}")).await.unwrap();
        assert_eq!(r.status(), 200, "{chemin}");
        assert!(
            r.headers().contains_key("content-security-policy"),
            "CSP sur {chemin}"
        );
        let html = r.text().await.unwrap();
        assert!(html.contains(titre), "titre « {titre} » sur {chemin}");
        assert!(
            html.contains("Chargement"),
            "chargement rendu côté serveur sur {chemin}"
        );
        assert!(
            !html.contains(" style=\""),
            "aucun style en ligne sur {chemin}"
        );
        assert!(
            !html.contains("<script>"),
            "aucun script en ligne sans nonce sur {chemin}"
        );
    }
}
