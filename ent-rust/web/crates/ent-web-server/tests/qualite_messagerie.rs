//! Qualité des fiches (socle 2, E9d et E9e) et suivi de la messagerie (socle 16) contre le **vrai** backend
//! et une base PostgreSQL **locale** de test : le rendu serveur des cinq pages, les routes que les écrans
//! appellent, et les **permissions** (une famille n'a ni la file des propositions, ni les doublons, ni le
//! réglage de la plage calme, ni les liens à vérifier).
//!
//! Lancement (voir `contre_backend.rs`) :
//!   cd ent-rust/web && cargo test -p ent-web-server --features labo --test qualite_messagerie -- --test-threads=1
//!
//! Sans `ENT_DATABASE_URL`, les tests sont ignorés (message « SKIP »).
#![cfg(feature = "labo")]

use std::net::SocketAddr;

use ent_web_api::{ApiClient, ApiError, ReglagePlageCalme, ReglageResponsableInterditBody};
use ent_web_server::labo::{self, Labo};

async fn demarrer() -> Option<String> {
    let Some(url) = ent_db::url_base_de_test() else {
        eprintln!("SKIP : ENT_DATABASE_URL absent (sourcer scripts/env.sh)");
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
    let (app, _) = ent_web_server::routeur_complet_avec_taches()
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

async fn client_de(base: &str, l: &Labo, email: &str) -> ApiClient {
    let s = labo::connecter(base, l, email)
        .await
        .unwrap_or_else(|e| panic!("connexion {email} : {e:?}"));
    ApiClient::new(base, Some(s.token))
}

async fn personnel(base: &str, l: &Labo, role: &str) -> ApiClient {
    let p = l
        .personnel
        .iter()
        .find(|p| p.role == role)
        .unwrap_or_else(|| panic!("personnel {role} de labo"));
    client_de(base, l, &p.email).await
}

async fn parent(base: &str, l: &Labo) -> ApiClient {
    let p = l
        .personas
        .iter()
        .find(|p| p.role == "parent")
        .expect("un parent de labo");
    client_de(base, l, &p.email).await
}

fn interdit<T>(r: &Result<T, ApiError>) -> bool {
    matches!(r, Err(ApiError::Interdit(_)))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn les_huit_pages_sont_rendues_par_le_serveur_sans_style_en_ligne() {
    let Some(base) = demarrer().await else { return };
    let http = reqwest::Client::new();
    for chemin in [
        "/web/fiches/propositions",
        "/web/fiches/doublons",
        "/web/messages/non-traites",
        "/web/messages/liens-a-verifier",
        "/web/parametres/messagerie",
        "/web/mes-informations",
        "/web/mes-coordonnees",
        "/web/mes-notifications",
    ] {
        let r = http.get(format!("{base}{chemin}")).send().await.unwrap();
        assert_eq!(r.status(), 200, "{chemin}");
        assert!(
            r.headers().contains_key("content-security-policy"),
            "CSP : {chemin}"
        );
        let html = r.text().await.unwrap();
        assert!(html.contains("lang=\"fr\""), "{chemin}");
        assert!(
            !html.contains(" style=\""),
            "aucun style en ligne (CSP) : {chemin}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_secretariat_lit_la_file_et_les_doublons_la_famille_non() {
    let Some(base) = demarrer().await else { return };
    let l = labo::bootstrap(&base).await.expect("labo");
    let secretariat = personnel(&base, &l, "administratif").await;
    let famille = parent(&base, &l).await;

    let file = secretariat.propositions_eleves("en_attente", 100).await;
    assert!(file.is_ok(), "{file:?}");
    assert!(secretariat.propositions_eleves("", 0).await.is_ok());
    assert!(secretariat.doublons_eleves(100).await.is_ok());

    assert!(interdit(
        &famille.propositions_eleves("en_attente", 100).await
    ));
    assert!(interdit(&famille.doublons_eleves(100).await));
    assert!(interdit(&famille.detecter_doublons_eleves().await));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_plage_calme_se_lit_partout_et_ne_se_regle_pas_par_la_famille() {
    let Some(base) = demarrer().await else { return };
    let l = labo::bootstrap(&base).await.expect("labo");
    let secretariat = personnel(&base, &l, "administratif").await;
    let famille = parent(&base, &l).await;

    // Sans réglage enregistré : le défaut national.
    let r = secretariat.reglage_plage_calme().await.expect("réglage");
    assert!(r.debut_heure >= 12 && r.fin_heure <= 11);

    let demande = ReglagePlageCalme {
        plage_calme: false,
        debut_heure: 20,
        fin_heure: 7,
        weekend: true,
        motif: Some("essai".into()),
    };
    assert!(interdit(&famille.definir_plage_calme(&demande).await));
    assert!(interdit(&famille.liens_a_verifier().await));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn le_reglage_des_responsables_interdits_est_reserve_a_la_direction() {
    let Some(base) = demarrer().await else { return };
    let l = labo::bootstrap(&base).await.expect("labo");
    let direction = personnel(&base, &l, "direction").await;
    let prof = personnel(&base, &l, "prof").await;
    let famille = parent(&base, &l).await;

    let r = direction
        .reglage_responsable_interdit()
        .await
        .expect("réglage");
    assert!(!r.lit_scolarite, "fermé par défaut");
    let demande = ReglageResponsableInterditBody {
        lit_scolarite: true,
        motif: None,
    };
    assert!(direction
        .definir_reglage_responsable_interdit(&demande)
        .await
        .is_err());
    for client in [&prof, &famille] {
        assert!(interdit(&client.reglage_responsable_interdit().await));
        assert!(interdit(
            &client.definir_reglage_responsable_interdit(&demande).await
        ));
    }
}
