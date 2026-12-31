//! Caisse de guichet (socle 25, P1a à P1c) : **droits** des routes `/paiements/caisses`, `/sessions`, `/enveloppes` et
//! `/remises` contre le **vrai** backend (`ent_api::app`) et une base PostgreSQL **locale** de test, par le client typé de
//! l'écran (`ent-web-api`). Comptabilité : tout. Secrétariat et accueil (`facturation.guichet`) : déposer une enveloppe,
//! rien d'autre. Professeur : rien. Autre établissement : rien de visible. Plafond des espèces et motif d'écart côté serveur.
//!
//! Lancement :
//!   cd ent-rust/web && cargo test -p ent-web-server --features labo --test caisse_guichet_droits -- --test-threads=1
//!
//! Sans `ENT_DATABASE_URL`, le test est ignoré (message « SKIP »). Il ouvre son propre établissement (identifiant neuf).
#![cfg(feature = "labo")]

use std::net::SocketAddr;

use ent_types::paiements_caisse::{
    CloturerBody, CreerCaisseBody, CreerRemiseBody, LigneComptage, MouvementBody,
    ReceptionnerEnveloppeBody, RecevoirEnveloppeBody,
};
use ent_web_api::{ApiClient, ApiError, Connexion};
use uuid::Uuid;

const MDP: &str = "DevLocalPass1!";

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

async fn inscrire(base: &str, etab: Uuid, role: &str) -> ApiClient {
    let email = format!("cg-{role}-{}@ent.local", Uuid::new_v4().simple());
    ApiClient::new(base, None)
        .post_json(
            "/auth/register",
            serde_json::json!({"email": email, "password": MDP, "etablissement_id": etab, "role": role}),
        )
        .await
        .unwrap_or_else(|e| panic!("inscription {role} : {e:?}"));
    match ApiClient::new(base, None)
        .connexion(&email, MDP, etab)
        .await
        .unwrap_or_else(|e| panic!("connexion {role} : {e:?}"))
    {
        Connexion::Ouverte(s) => ApiClient::new(base, Some(s.token)),
        Connexion::PasskeyRequise(_) => panic!("passkey requise pour {role}"),
    }
}

fn interdit<T: std::fmt::Debug>(r: Result<T, ApiError>, quoi: &str) {
    assert!(matches!(r, Err(ApiError::Interdit(_))), "{quoi} : {r:?}");
}

fn enveloppe(moyen: &str, montant: i64) -> RecevoirEnveloppeBody {
    RecevoirEnveloppeBody {
        moyen: moyen.into(),
        montant_declare_centimes: montant,
        compte_id: None,
        depose_par: Some("Famille Martin".into()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn droits_de_la_caisse_de_guichet() {
    let Some(base) = demarrer().await else { return };
    let etab = Uuid::new_v4();
    let compta = inscrire(&base, etab, "compta").await;
    let secretariat = inscrire(&base, etab, "administratif").await;
    let accueil = inscrire(&base, etab, "accueil").await;
    let prof = inscrire(&base, etab, "prof").await;
    let autre = inscrire(&base, Uuid::new_v4(), "compta").await;

    // Comptabilité : crée une caisse, l'ouvre, apporte de la monnaie (motif exigé).
    let caisse = compta
        .gch_creer_caisse(&CreerCaisseBody {
            libelle: "Caisse de l'accueil".into(),
            lieu: Some("Accueil".into()),
            nature: None,
        })
        .await
        .expect("création de la caisse");
    let session = compta
        .gch_ouvrir_caisse(caisse.id)
        .await
        .expect("ouverture");
    let apport = |motif: Option<&str>| MouvementBody {
        nature: "apport".into(),
        montant_centimes: Some(20_000),
        reglement_id: None,
        recharge_id: None,
        reference: None,
        motif: motif.map(Into::into),
    };
    assert!(matches!(
        compta.gch_mouvement(caisse.id, &apport(None)).await,
        Err(ApiError::Invalide(_))
    ));
    compta
        .gch_mouvement(caisse.id, &apport(Some("Fond de monnaie du matin")))
        .await
        .expect("apport");
    assert!(compta
        .gch_caisses()
        .await
        .unwrap()
        .iter()
        .any(|c| c.id == caisse.id && c.solde_theorique_centimes == Some(20_000)));

    // Secrétariat et accueil : déposer une enveloppe oui ; caisses, sessions, liste, réception, remises non.
    for (qui, api) in [("secrétariat", &secretariat), ("accueil", &accueil)] {
        api.gch_recevoir_enveloppe(&enveloppe("cheque", 25_000))
            .await
            .unwrap_or_else(|e| panic!("{qui} dépose une enveloppe : {e:?}"));
        interdit(api.gch_caisses().await, &format!("{qui} : caisses"));
        interdit(api.gch_enveloppes().await, &format!("{qui} : enveloppes"));
        interdit(api.gch_remises().await, &format!("{qui} : remises"));
        interdit(
            api.gch_session(session.id).await,
            &format!("{qui} : session"),
        );
        interdit(
            api.gch_creer_caisse(&CreerCaisseBody {
                libelle: "Non".into(),
                lieu: None,
                nature: None,
            })
            .await,
            &format!("{qui} : créer une caisse"),
        );
        interdit(
            api.gch_mouvement(caisse.id, &apport(Some("Pas mon rôle")))
                .await,
            &format!("{qui} : mouvement"),
        );
        interdit(
            api.gch_cloturer(
                session.id,
                &CloturerBody {
                    comptage: vec![],
                    second_comptage: None,
                    motif_ecart: None,
                },
            )
            .await,
            &format!("{qui} : clôture"),
        );
    }

    // Professeur : rien, pas même déposer une enveloppe.
    interdit(
        prof.gch_recevoir_enveloppe(&enveloppe("cheque", 1_000))
            .await,
        "professeur : enveloppe",
    );
    interdit(prof.gch_caisses().await, "professeur : caisses");
    interdit(prof.gch_enveloppes().await, "professeur : enveloppes");

    // Comptabilité : voit les enveloppes déposées ; plafond des espèces ; réception avec écart motivé.
    let liste = compta.gch_enveloppes().await.expect("enveloppes");
    assert_eq!(liste.len(), 2);
    assert!(
        matches!(
            accueil
                .gch_recevoir_enveloppe(&enveloppe("especes", 150_000))
                .await,
            Err(ApiError::Invalide(_)) | Err(ApiError::Conflit(_))
        ),
        "plafond des espèces à 1 000 €"
    );
    let a_receptionner = &liste[0];
    let reception = |compte: i64, motif: Option<&str>| ReceptionnerEnveloppeBody {
        montant_compte_centimes: compte,
        motif_ecart: motif.map(Into::into),
    };
    interdit(
        secretariat
            .gch_receptionner_enveloppe(a_receptionner.id, &reception(25_000, None))
            .await,
        "secrétariat : réception",
    );
    assert!(matches!(
        compta
            .gch_receptionner_enveloppe(a_receptionner.id, &reception(24_000, None))
            .await,
        Err(ApiError::Invalide(_))
    ));
    let recue = compta
        .gch_receptionner_enveloppe(
            a_receptionner.id,
            &reception(24_000, Some("Un chèque manquant")),
        )
        .await
        .expect("réception motivée");
    assert_eq!(recue.statut, "receptionnee");

    // Remise de chèques : sans chèque, refusée ; non ouverte au secrétariat.
    interdit(
        secretariat
            .gch_creer_remise(&CreerRemiseBody {
                reglement_ids: vec![Uuid::new_v4()],
            })
            .await,
        "secrétariat : remise",
    );
    assert!(compta
        .gch_creer_remise(&CreerRemiseBody {
            reglement_ids: vec![]
        })
        .await
        .is_err());

    // Clôture : un comptage différent du théorique exige un motif.
    let comptage = vec![LigneComptage {
        coupure_centimes: 10_000,
        quantite: 1,
    }];
    let cloture = |motif: Option<&str>| CloturerBody {
        comptage: comptage.clone(),
        second_comptage: None,
        motif_ecart: motif.map(Into::into),
    };
    assert!(matches!(
        compta.gch_cloturer(session.id, &cloture(None)).await,
        Err(ApiError::Invalide(_))
    ));
    let close = compta
        .gch_cloturer(session.id, &cloture(Some("Rendu de monnaie en trop")))
        .await
        .expect("clôture motivée");
    assert_eq!(close.statut, "close");
    assert_eq!(close.ecart_centimes, Some(-10_000));

    // Autre établissement : rien de visible, session introuvable.
    assert!(autre.gch_caisses().await.unwrap().is_empty());
    assert!(autre.gch_enveloppes().await.unwrap().is_empty());
    assert!(autre.gch_session(session.id).await.is_err());
}
