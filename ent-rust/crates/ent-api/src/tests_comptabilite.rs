//! Socle 48, lot CG1b : routes HTTP `/comptabilite/*` (base locale de labo).
//! Sans session : 401. Les droits `comptabilite.*` n'ont aucun rôle par défaut (D-017) : professeur et comptabilité, qui
//! n'ont reçu aucun rôle paramétré, reçoivent 403 sur chaque route, lecture comprise. Les règles (équilibre, immuabilité,
//! période) sont testées dans `ent-db` (`tests_comptabilite.rs`).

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
async fn comptabilite_http_sans_session_et_sans_droit() {
    let Some(state) = etat().await else {
        eprintln!("skip CG1b HTTP: ENT_DATABASE_URL");
        return;
    };
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let app = app(state);
    let id = Uuid::new_v4();
    let exercice = format!("exercice={id}");
    let routes: Vec<(&str, String, Option<Value>)> = vec![
        ("GET", "/comptabilite/entite".into(), None),
        (
            "POST",
            "/comptabilite/entite".into(),
            Some(json!({ "raison_sociale": "OGEC" })),
        ),
        ("GET", "/comptabilite/exercices".into(), None),
        (
            "POST",
            "/comptabilite/exercices".into(),
            Some(json!({ "du": "2026-09-01", "au": "2027-08-31" })),
        ),
        (
            "POST",
            format!("/comptabilite/exercices/{id}/integrite"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/periodes/{id}/cloturer"),
            None,
        ),
        ("GET", format!("/comptabilite/exercices/{id}/fec"), None),
        (
            "GET",
            "/comptabilite/reglementation/parametres".into(),
            None,
        ),
        (
            "POST",
            "/comptabilite/reglementation/parametres".into(),
            Some(
                json!({ "cle": "tva_taux_normal", "valide_du": "2030-01-01", "valeur_bp": 2100, "source": "loi" }),
            ),
        ),
        (
            "GET",
            "/comptabilite/reglementation/parametres/historique?cle=tva_taux_normal".into(),
            None,
        ),
        (
            "POST",
            "/comptabilite/reglementation/initialiser".into(),
            None,
        ),
        ("GET", "/comptabilite/reglementation/notes".into(), None),
        (
            "POST",
            "/comptabilite/reglementation/notes".into(),
            Some(json!({ "titre": "Seuil", "contenu": "Relevé", "date_effet": "2026-04-01" })),
        ),
        (
            "GET",
            format!("/comptabilite/exercices/{id}/preparation-cloture"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/exercices/{id}/cloturer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/exercices/{id}/sceller"),
            None,
        ),
        ("GET", format!("/comptabilite/exercices/{id}/archive"), None),
        (
            "POST",
            format!("/comptabilite/exercices/{id}/reprise"),
            Some(
                json!({ "reference": "r", "total_debit_centimes": 1, "total_credit_centimes": 1, "lignes": [] }),
            ),
        ),
        ("GET", format!("/comptabilite/exercices/{id}/sceaux"), None),
        (
            "GET",
            format!("/comptabilite/exercices/{id}/comptes-annuels"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/exercices/{id}/comptes-annuels"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/comptes-annuels/{id}/figer"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/exercices/{id}/fec/enregistrer"),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/exercices/{id}/fec/exports"),
            None,
        ),
        ("GET", format!("/comptabilite/fec/{id}"), None),
        (
            "POST",
            format!("/comptabilite/fec/{id}/annuler"),
            Some(json!({ "motif": "essai" })),
        ),
        ("GET", "/comptabilite/plan".into(), None),
        ("GET", "/comptabilite/analytique/axes".into(), None),
        ("GET", "/comptabilite/analytique/cles".into(), None),
        (
            "PUT",
            "/comptabilite/analytique/cles".into(),
            Some(
                json!({ "code": "surface", "libelle": "Surface", "mode": "surface", "parts": [] }),
            ),
        ),
        (
            "POST",
            format!("/comptabilite/analytique/lignes/{id}/cle"),
            Some(json!({ "cle_code": "surface" })),
        ),
        (
            "GET",
            format!("/comptabilite/analytique/synthese?{exercice}&axe=activite"),
            None,
        ),
        (
            "PUT",
            format!("/comptabilite/exercices/{id}/unites"),
            Some(json!({ "section_id": id, "code": "repas", "quantite": 1 })),
        ),
        ("POST", "/comptabilite/analytique/initialiser".into(), None),
        (
            "POST",
            "/comptabilite/analytique/sections".into(),
            Some(json!({ "axe_code": "sejour", "code": "rome", "libelle": "Rome" })),
        ),
        (
            "POST",
            format!("/comptabilite/analytique/sections/{id}/actif"),
            Some(json!({ "actif": false })),
        ),
        (
            "PUT",
            format!("/comptabilite/analytique/lignes/{id}"),
            Some(json!({ "parts": [{ "section_id": id, "montant_centimes": 100 }] })),
        ),
        (
            "GET",
            format!("/comptabilite/analytique/realise?{exercice}&axe=activite"),
            None,
        ),
        (
            "POST",
            "/comptabilite/plan/comptes".into(),
            Some(json!({ "numero": "706101", "libelle": "Test" })),
        ),
        (
            "POST",
            "/comptabilite/plan/comptes/706100/actif".into(),
            Some(json!({ "actif": false })),
        ),
        (
            "POST",
            "/comptabilite/tiers".into(),
            Some(json!({ "type_tiers": "fournisseur" })),
        ),
        (
            "POST",
            "/comptabilite/operations-diverses".into(),
            Some(json!({
                "date_ecriture": "2026-09-10", "libelle": "OD", "piece_ref": "P1",
                "lignes": [
                    { "compte_numero": "606100", "debit_centimes": 100 },
                    { "compte_numero": "512000", "credit_centimes": 100 }
                ]
            })),
        ),
        ("GET", format!("/comptabilite/ecritures?{exercice}"), None),
        (
            "POST",
            "/comptabilite/ecritures/valider".into(),
            Some(json!({ "ecriture_ids": [id] })),
        ),
        ("GET", format!("/comptabilite/ecritures/{id}"), None),
        (
            "POST",
            format!("/comptabilite/ecritures/{id}/contrepasser"),
            Some(json!({ "motif": "erreur" })),
        ),
        ("GET", format!("/comptabilite/balance?{exercice}"), None),
        (
            "POST",
            "/comptabilite/faits/finances".into(),
            Some(json!({ "du": "2026-09-01", "au": "2026-09-30" })),
        ),
        (
            "GET",
            format!("/comptabilite/etats/grand-livre?{exercice}&compte=706100"),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/etats/journaux?{exercice}"),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/etats/balance?{exercice}"),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/etats/balance-agee?{exercice}&au=2026-12-31"),
            None,
        ),
        ("GET", "/comptabilite/tresorerie/comptes".into(), None),
        (
            "POST",
            "/comptabilite/tresorerie/comptes".into(),
            Some(
                json!({ "libelle": "B", "compte_numero": "512000", "iban": "FR1420041010050500013M02606", "date_depart": "2026-09-01", "solde_depart_centimes": 0 }),
            ),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/comptes/{id}/desactiver"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/comptes/{id}/releves"),
            Some(json!({ "format": "csv", "contenu": "2026-09-03;x;1" })),
        ),
        (
            "GET",
            format!("/comptabilite/tresorerie/comptes/{id}/mouvements"),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/tresorerie/comptes/{id}/lignes"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/comptes/{id}/rapprocher-auto"),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/tresorerie/comptes/{id}/etats"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/comptes/{id}/etats"),
            Some(json!({ "mois": "2026-09-01" })),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/etats/{id}/signer"),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/tresorerie/mouvements/{id}/candidats"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/mouvements/{id}/rapprocher"),
            Some(json!({ "ligne_ids": [id] })),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/mouvements/{id}/defaire"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/mouvements/{id}/ignorer"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/mouvements/{id}/rouvrir"),
            None,
        ),
        ("GET", "/comptabilite/tresorerie/caisses".into(), None),
        (
            "POST",
            "/comptabilite/tresorerie/caisses".into(),
            Some(json!({ "libelle": "C", "compte_numero": "530000", "plafond_centimes": 100 })),
        ),
        (
            "GET",
            format!("/comptabilite/tresorerie/caisses/{id}/operations"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/caisses/{id}/operations"),
            Some(
                json!({ "date_operation": "2026-09-03", "sens": "entree", "montant_centimes": 100, "libelle": "x" }),
            ),
        ),
        (
            "GET",
            format!("/comptabilite/tresorerie/caisses/{id}/comptages"),
            None,
        ),
        ("GET", "/comptabilite/immobilisations".into(), None),
        (
            "POST",
            "/comptabilite/immobilisations".into(),
            Some(
                json!({ "libelle": "Bien", "categorie": "materiel", "mise_en_service": "2026-09-01", "cout_centimes": 100, "duree_mois": 12 }),
            ),
        ),
        (
            "POST",
            "/comptabilite/immobilisations/dotations".into(),
            Some(json!({ "exercice_id": id })),
        ),
        (
            "PUT",
            format!("/comptabilite/immobilisations/{id}"),
            Some(
                json!({ "cout_centimes": 100, "mise_en_service": "2026-09-01", "duree_mois": 12 }),
            ),
        ),
        (
            "POST",
            format!("/comptabilite/immobilisations/{id}/dotations/{id}/annuler"),
            Some(json!({ "motif": "coût erroné" })),
        ),
        (
            "GET",
            format!("/comptabilite/immobilisations/{id}/plan"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/immobilisations/{id}/sortir"),
            Some(json!({ "date_sortie": "2026-12-01", "motif": "rebut" })),
        ),
        ("GET", "/comptabilite/subventions".into(), None),
        (
            "POST",
            "/comptabilite/subventions".into(),
            Some(
                json!({ "objet": "Région", "nature": "investissement", "publique": true, "montant_centimes": 100, "notifiee_le": "2026-09-01" }),
            ),
        ),
        (
            "POST",
            format!("/comptabilite/subventions/{id}/recevoir"),
            Some(
                json!({ "montant_centimes": 100, "date_reception": "2026-09-01", "piece_ref": "RB" }),
            ),
        ),
        (
            "GET",
            format!("/comptabilite/fonds-dedies?{exercice}"),
            None,
        ),
        (
            "PUT",
            "/comptabilite/fonds-dedies".into(),
            Some(json!({ "subvention_id": id, "exercice_id": id, "report_centimes": 0 })),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/caisses/{id}/comptages"),
            Some(json!({ "date_comptage": "2026-09-03", "solde_compte_centimes": 0 })),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/operations/{id}/annuler"),
            Some(json!({ "motif": "x" })),
        ),
        (
            "POST",
            format!("/comptabilite/tresorerie/comptages/{id}/verifier"),
            None,
        ),
        ("GET", "/comptabilite/tresorerie/previsions".into(), None),
        (
            "POST",
            "/comptabilite/tresorerie/previsions".into(),
            Some(
                json!({ "date_prevue": "2026-10-01", "montant_centimes": 100, "nature": "autre", "libelle": "x" }),
            ),
        ),
        (
            "DELETE",
            format!("/comptabilite/tresorerie/previsions/{id}"),
            None,
        ),
        ("GET", "/comptabilite/tresorerie/previsionnel".into(), None),
        ("GET", format!("/comptabilite/budgets?{exercice}"), None),
        (
            "POST",
            "/comptabilite/budgets".into(),
            Some(json!({ "exercice_id": id, "libelle": "Budget" })),
        ),
        (
            "GET",
            format!("/comptabilite/budgets/suivi?{exercice}"),
            None,
        ),
        ("GET", format!("/comptabilite/budgets/{id}"), None),
        ("DELETE", format!("/comptabilite/budgets/{id}"), None),
        (
            "PUT",
            format!("/comptabilite/budgets/{id}/lignes"),
            Some(json!({ "compte_numero": "606100", "montant_centimes": 100 })),
        ),
        ("POST", format!("/comptabilite/budgets/{id}/proposer"), None),
        ("POST", format!("/comptabilite/budgets/{id}/renvoyer"), None),
        (
            "POST",
            format!("/comptabilite/budgets/{id}/voter"),
            Some(json!({ "date_vote": "2026-12-01", "instance": "CA" })),
        ),
        // CG12 : commande publique.
        ("GET", "/comptabilite/commande-publique".into(), None),
        (
            "PUT",
            "/comptabilite/commande-publique".into(),
            Some(json!({ "actif": true })),
        ),
        (
            "GET",
            "/comptabilite/commande-publique/engagements".into(),
            None,
        ),
        (
            "GET",
            format!("/comptabilite/achats/commandes/{id}/service-fait"),
            None,
        ),
        // CG2 : enveloppes, scénario et document du conseil.
        ("GET", "/comptabilite/enveloppes".into(), None),
        (
            "POST",
            "/comptabilite/enveloppes".into(),
            Some(json!({ "exercice_id": id, "nature": "projet", "libelle": "P", "postes": [] })),
        ),
        (
            "POST",
            "/comptabilite/enveloppes/virements".into(),
            Some(
                json!({ "source_enveloppe_id": id, "source_poste": "a", "cible_enveloppe_id": id, "cible_poste": "b", "montant_centimes": 1, "motif": "m" }),
            ),
        ),
        (
            "POST",
            format!("/comptabilite/enveloppes/{id}/demandes"),
            Some(json!({ "demande_id": id })),
        ),
        (
            "POST",
            format!("/comptabilite/enveloppes/{id}/depassements"),
            Some(json!({ "poste": "a", "montant_centimes": 1, "motif": "m" })),
        ),
        (
            "POST",
            format!("/comptabilite/enveloppes/depassements/{id}/decision"),
            Some(json!({ "accorde": true })),
        ),
        (
            "POST",
            format!("/comptabilite/budgets/{id}/variation"),
            Some(json!({ "charges_bp": 0, "produits_bp": 0 })),
        ),
        (
            "GET",
            format!("/comptabilite/budgets/{id}/presentation"),
            None,
        ),
        // CG9b : lettrage, balance du cabinet, dossier de révision.
        ("GET", "/comptabilite/lettrage".into(), None),
        (
            "GET",
            "/comptabilite/lettrage/lignes?compte=411000".into(),
            None,
        ),
        (
            "POST",
            "/comptabilite/lettrage".into(),
            Some(json!({ "ligne_ids": [id, id] })),
        ),
        (
            "POST",
            "/comptabilite/lettrage/automatique".into(),
            Some(json!({ "appliquer": false })),
        ),
        (
            "POST",
            format!("/comptabilite/lettrage/{id}/delettrer"),
            Some(json!({ "motif": "erreur" })),
        ),
        (
            "GET",
            format!("/comptabilite/rapprochement-cabinet?{exercice}"),
            None,
        ),
        (
            "POST",
            "/comptabilite/rapprochement-cabinet".into(),
            Some(
                json!({ "exercice_id": id, "date_balance": "2026-10-31", "source": "Cabinet", "csv": "411000;;1,00;" }),
            ),
        ),
        (
            "GET",
            format!("/comptabilite/rapprochement-cabinet/{id}"),
            None,
        ),
        (
            "POST",
            format!("/comptabilite/rapprochement-cabinet/{id}/justifier"),
            Some(json!({ "compte_numero": "411000", "justification": "en transit" })),
        ),
        (
            "POST",
            format!("/comptabilite/rapprochement-cabinet/{id}/annuler"),
            Some(json!({ "motif": "erreur" })),
        ),
        ("GET", format!("/comptabilite/revision?{exercice}"), None),
        (
            "POST",
            "/comptabilite/revision/preparer".into(),
            Some(json!({ "exercice_id": id, "compte_numero": "411000" })),
        ),
        (
            "POST",
            "/comptabilite/revision/viser".into(),
            Some(json!({ "exercice_id": id, "compte_numero": "411000" })),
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
