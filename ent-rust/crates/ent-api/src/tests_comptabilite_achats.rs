//! Socle 48, lots CG5 à CG7a : routes HTTP `/comptabilite/achats/*` et `/comptabilite/fournisseurs/*` (base locale de labo).
//! Sans session : 401. Aucun droit des achats n'a de rôle par défaut (D-017) : professeur et comptabilité, qui n'ont reçu aucun rôle
//! paramétré, reçoivent 403 sur chaque route, lecture comprise. Les règles sont testées dans `ent-db` (`tests_comptabilite_achats.rs`).

use super::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

async fn etat() -> Option<AppState> {
    let url = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())?;
    let mut ent = PgEnt::connect(&url).await.ok()?;
    ent.migrate().await.ok()?;
    ent.install_mail_dry_run();
    Some(AppState::nouveau(ent))
}

async fn appel(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> StatusCode {
    let mut b = Request::builder().method(methode).uri(uri);
    if let Some(t) = jeton {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    let req = match corps {
        Some(c) => b
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&c).unwrap()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    app.clone().oneshot(req).await.unwrap().status()
}

#[tokio::test]
async fn achats_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip CG5 HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/comptabilite/achats/parametres".into(), None),
        (
            "PUT",
            "/comptabilite/achats/parametres".into(),
            Some(json!({ "carence_iban_jours": 3 })),
        ),
        ("GET", "/comptabilite/achats/categories".into(), None),
        (
            "POST",
            "/comptabilite/achats/categories".into(),
            Some(json!({ "code": "TEST", "libelle": "Test", "compte_numero": "606400" })),
        ),
        (
            "POST",
            "/comptabilite/achats/categories/initialiser".into(),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/categories/{id}/desactiver"),
            None,
        ),
        ("GET", "/comptabilite/fournisseurs".into(), None),
        (
            "POST",
            "/comptabilite/fournisseurs".into(),
            Some(json!({ "raison_sociale": "Papeterie" })),
        ),
        ("GET", "/comptabilite/fournisseurs/doublons".into(), None),
        ("GET", "/comptabilite/fournisseurs/vigilances".into(), None),
        ("GET", format!("/comptabilite/fournisseurs/{id}"), None),
        (
            "PUT",
            format!("/comptabilite/fournisseurs/{id}"),
            Some(json!({ "ville": "Rouen" })),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/bloquer"),
            Some(json!({ "motif": "litige" })),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/debloquer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/archiver"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/contacts"),
            Some(json!({ "nom": "Compta", "telephone": "0235000000" })),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/contacts/{id}/retirer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/vigilances"),
            Some(
                json!({ "type_attestation": "urssaf", "emise_le": "2026-06-01", "echeance": "2026-12-01" }),
            ),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/iban"),
            Some(json!({ "iban": "FR7630006000011234567890189", "titulaire": "Papeterie" })),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/iban/{id}/contre-appel"),
            Some(json!({ "numero": "0235000000", "note": "ok" })),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/iban/{id}/valider"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/iban/{id}/refuser"),
            Some(json!({ "motif": "non" })),
        ),
        ("GET", "/comptabilite/achats/factures".into(), None),
        (
            "POST",
            "/comptabilite/achats/factures".into(),
            Some(
                json!({ "fournisseur_id": id, "reference_fournisseur": "FA-1", "date_facture": "2026-12-01",
                "lignes": [{ "designation": "x", "quantite": 1, "prix_unitaire_ht_centimes": 100, "compte_numero": "606400" }] }),
            ),
        ),
        ("GET", format!("/comptabilite/achats/factures/{id}"), None),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/rapprocher"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/accepter-ecart"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/debloquer"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/bon-a-payer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/annuler"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/litige"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/litige/echanges"),
            Some(json!({ "message": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/factures/{id}/litige/clore"),
            Some(json!({ "resolution": "accord" })),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/{id}/fusionner"),
            Some(json!({ "cible_id": id, "motif": "x" })),
        ),
        ("GET", "/comptabilite/fournisseurs/fusions".into(), None),
        (
            "POST",
            format!("/comptabilite/fournisseurs/fusions/{id}/confirmer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/fusions/{id}/refuser"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/fournisseurs/fusions/{id}/annuler"),
            None,
        ),
        ("GET", "/comptabilite/achats/emetteur".into(), None),
        (
            "POST",
            "/comptabilite/achats/emetteur".into(),
            Some(
                json!({ "libelle": "Compte courant", "iban": "FR7630006000011234567890189", "titulaire": "Ecole" }),
            ),
        ),
        ("GET", "/comptabilite/achats/paiements/a-payer".into(), None),
        ("GET", "/comptabilite/achats/lots".into(), None),
        ("POST", "/comptabilite/achats/lots".into(), Some(json!({}))),
        ("GET", format!("/comptabilite/achats/lots/{id}"), None),
        (
            "POST",
            format!("/comptabilite/achats/lots/{id}/soumettre"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/lots/{id}/valider"),
            Some(json!({ "mot_de_passe": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/lots/{id}/fichier"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/lots/{id}/remettre"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/comptabilite/achats/lots/{id}/annuler"),
            Some(json!({ "motif": "x" })),
        ),
        ("GET", "/comptabilite/achats/catalogue".into(), None),
        (
            "POST",
            "/comptabilite/achats/catalogue".into(),
            Some(
                json!({ "code": "RAMETTE", "designation": "Ramette", "prix_unitaire_ht_centimes": 450 }),
            ),
        ),
        (
            "PUT",
            format!("/comptabilite/achats/catalogue/{id}"),
            Some(json!({ "actif": false })),
        ),
        ("GET", "/comptabilite/achats/demandes".into(), None),
        (
            "POST",
            "/comptabilite/achats/demandes".into(),
            Some(json!({ "objet": "Papier", "lignes": [] })),
        ),
        ("GET", format!("/comptabilite/achats/demandes/{id}"), None),
        (
            "PUT",
            format!("/comptabilite/achats/demandes/{id}"),
            Some(json!({ "objet": "Papier A4" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/demandes/{id}/devis"),
            Some(json!({ "libelle": "Devis", "montant_ttc_centimes": 1000 })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/demandes/{id}/devis/{id}/retirer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/demandes/{id}/soumettre"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/comptabilite/achats/demandes/{id}/valider"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/comptabilite/achats/demandes/{id}/refuser"),
            Some(json!({ "motif": "non" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/demandes/{id}/renvoyer"),
            Some(json!({ "motif": "à compléter" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/demandes/{id}/annuler"),
            Some(json!({ "motif": "inutile" })),
        ),
        ("GET", "/comptabilite/achats/commandes".into(), None),
        (
            "POST",
            "/comptabilite/achats/commandes".into(),
            Some(json!({ "demande_ids": [] })),
        ),
        (
            "GET",
            "/comptabilite/achats/commandes/reliquats".into(),
            None,
        ),
        ("GET", format!("/comptabilite/achats/commandes/{id}"), None),
        (
            "POST",
            format!("/comptabilite/achats/commandes/{id}/envoyer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/achats/commandes/{id}/annuler"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/commandes/{id}/solder"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/commandes/{id}/engagement"),
            Some(json!({ "compte_numero": "606400", "montant_centimes": 1, "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/commandes/{id}/receptions"),
            Some(json!({ "date_reception": "2026-12-01" })),
        ),
        ("GET", "/comptabilite/achats/contrats".into(), None),
        ("GET", "/comptabilite/achats/contrats/a-echoir".into(), None),
        ("GET", format!("/comptabilite/achats/contrats/{id}"), None),
        (
            "POST",
            "/comptabilite/achats/contrats".into(),
            Some(
                json!({ "fournisseur_id": id, "objet": "Assurance", "compte_numero": "616000", "periodicite": "annuelle",
                "montant_echeance_ht_centimes": 1000, "date_debut": "2026-09-01", "date_fin": "2027-08-31" }),
            ),
        ),
        (
            "POST",
            format!("/comptabilite/achats/contrats/{id}/resilier"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/achats/contrats/{id}/echeances/{id}/commander"),
            None,
        ),
        ("GET", "/comptabilite/pieces".into(), None),
        (
            "POST",
            "/comptabilite/pieces".into(),
            Some(json!({ "nom": "f.pdf", "contenu_base64": "JVBERi0=" })),
        ),
        ("GET", "/comptabilite/pieces/exactitude".into(), None),
        ("GET", format!("/comptabilite/pieces/{id}"), None),
        ("GET", format!("/comptabilite/pieces/{id}/lien"), None),
        (
            "POST",
            format!("/comptabilite/pieces/{id}/relire"),
            Some(json!({})),
        ),
        (
            "POST",
            format!("/comptabilite/pieces/{id}/classer"),
            Some(json!({ "type_piece": "autre" })),
        ),
        (
            "POST",
            format!("/comptabilite/pieces/{id}/rejeter"),
            Some(json!({ "motif": "doublon" })),
        ),
    ];
    for (m, u, c) in &routes {
        assert_eq!(
            appel(&app, m, u, None, c.clone()).await,
            StatusCode::UNAUTHORIZED,
            "{m} {u} sans session"
        );
        for (nom, jeton) in [
            ("prof", cast.prof.token.as_str()),
            ("compta", cast.compta.token.as_str()),
        ] {
            assert_eq!(
                appel(&app, m, u, Some(jeton), c.clone()).await,
                StatusCode::FORBIDDEN,
                "{m} {u} {nom} sans rôle paramétré"
            );
        }
    }
}
