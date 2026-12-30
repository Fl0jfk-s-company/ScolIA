//! Socle 41 (internat), lots I0, I1 et I2 : parcours HTTP et droits par rôle (base locale de test).
//!
//! Complète `ent-db/src/tests_internat.rs` (règles) : ici on vérifie que les routes appliquent les
//! droits côté serveur, que les refus de règle ont le bon statut, et qu'**aucune route d'internat
//! n'existe sans session** (ni lien public, ni jeton : NJ-22 et NJ-51 relèvent des lots I3 et I8).

use super::*;
use crate::tests_l3::{appel, etat, inscrire};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::{Duration, NaiveDate};
use domain_eleve::CreateEleve;
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;
use uuid::Uuid;

/// Requête à corps brut : le corps et l'en-tête `Content-Type` sont choisis par le test (un corps VIDE accompagné de
/// `Content-Type: application/json`, ce que `Option<Json<_>>` refuse).
async fn appel_brut(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: &str,
    content_type: Option<&str>,
    corps: &str,
) -> (StatusCode, serde_json::Value) {
    let mut b = Request::builder()
        .method(methode)
        .uri(uri)
        .header("authorization", format!("Bearer {jeton}"));
    if let Some(ct) = content_type {
        b = b.header("content-type", ct);
    }
    let res = app
        .clone()
        .oneshot(b.body(Body::from(corps.to_string())).unwrap())
        .await
        .unwrap();
    let st = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (st, serde_json::from_slice(&bytes).unwrap_or(json!({})))
}

async fn eleve_interne(ent: &PgEnt, etab: Uuid, sexe: &str) -> Uuid {
    let jour = domain_eleve::horloge::jour_paris();
    ent.create_eleve(CreateEleve {
        etablissement_id: etab,
        nom: format!("Api{}", Uuid::new_v4().simple()),
        prenom: "Léo".into(),
        ine: None,
        sexe: Some(sexe.into()),
        date_naissance: NaiveDate::from_ymd_opt(2010, 3, 14),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: Some("interne".into()),
        mef: None,
        site: None,
        date_entree: Some(jour - Duration::days(400)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn internat_api_aucune_route_sans_session() {
    let Some((state, _ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let id = Uuid::new_v4();
    let routes: Vec<(&str, String)> = vec![
        ("GET", "/vs/internat/chambres".into()),
        ("POST", "/vs/internat/chambres".into()),
        ("PATCH", format!("/vs/internat/chambres/{id}")),
        ("GET", "/vs/internat/affectations".into()),
        ("POST", "/vs/internat/affectations".into()),
        ("GET", "/vs/internat/presences".into()),
        ("POST", "/vs/internat/presences".into()),
        ("GET", "/vs/internat/presences/historique".into()),
        ("GET", format!("/eleves/{id}/internat")),
        ("POST", format!("/eleves/{id}/internat/suivis")),
        ("GET", "/internat/zones".into()),
        ("POST", "/internat/zones".into()),
        ("PATCH", format!("/internat/zones/{id}")),
        ("GET", "/internat/chambres".into()),
        ("POST", "/internat/chambres".into()),
        ("GET", format!("/internat/chambres/{id}/lits")),
        ("PUT", format!("/internat/lits/{id}/neutralisation")),
        ("DELETE", format!("/internat/lits/{id}/neutralisation")),
        ("GET", format!("/internat/eleves/{id}/sejours")),
        (
            "POST",
            format!("/internat/eleves/{id}/sejours/synchroniser"),
        ),
        ("POST", format!("/internat/sejours/{id}/rythmes")),
        ("POST", "/internat/affectations".into()),
        ("POST", format!("/internat/eleves/{id}/changement-chambre")),
        ("POST", "/internat/derogations".into()),
        ("POST", "/internat/interdictions-contact".into()),
        ("GET", "/internat/plan".into()),
        ("GET", "/internat/parametres".into()),
        ("PUT", "/internat/parametres".into()),
        // Lot I2 : la nuit.
        ("GET", "/internat/nuits/2026-03-28/attendu".into()),
        ("GET", "/internat/nuits/2026-03-28/effectif".into()),
        ("POST", "/internat/nuits/2026-03-28/transmission".into()),
        ("POST", "/internat/nuits-exceptionnelles".into()),
        (
            "POST",
            format!("/internat/nuits-exceptionnelles/{id}/annulation"),
        ),
        ("POST", "/internat/retraits".into()),
        ("POST", format!("/internat/retraits/{id}/annulation")),
        ("GET", "/internat/listes".into()),
        ("POST", "/internat/listes".into()),
        ("PUT", format!("/internat/listes/{id}")),
        ("GET", "/internat/appels?nuit=2026-03-28".into()),
        ("POST", "/internat/appels".into()),
        ("GET", format!("/internat/appels/{id}")),
        ("GET", format!("/internat/appels/{id}/historique")),
        ("GET", format!("/internat/appels/{id}/pdf")),
        ("POST", format!("/internat/appels/{id}/pointages")),
        ("POST", format!("/internat/appels/{id}/tous-presents")),
        ("POST", format!("/internat/appels/{id}/cloture")),
        ("POST", format!("/internat/appels/{id}/validation")),
        ("GET", "/internat/cas?nuit=2026-03-28".into()),
        ("GET", format!("/internat/cas/{id}")),
        ("POST", format!("/internat/cas/{id}/etapes")),
        ("POST", format!("/internat/cas/{id}/issue")),
        ("GET", "/internat/procedure".into()),
        ("PUT", "/internat/procedure".into()),
        ("GET", "/internat/lectures-sensibles".into()),
        // Lot I3 : absences et sorties (R-IT39 : aucune action par lien sans compte).
        ("GET", "/internat/sortie-types".into()),
        ("PUT", "/internat/sortie-types/mercredi".into()),
        ("POST", "/internat/absences".into()),
        ("GET", "/internat/absences/a-traiter".into()),
        ("POST", format!("/internat/absences/{id}/decision")),
        ("POST", format!("/internat/absences/{id}/annulation")),
        ("POST", format!("/internat/absences/{id}/opposition")),
        ("POST", format!("/internat/absences/{id}/arbitrage")),
        ("GET", format!("/internat/eleves/{id}/absences")),
        ("POST", "/internat/sorties".into()),
        ("GET", "/internat/sorties/a-traiter".into()),
        ("POST", format!("/internat/sorties/{id}/reponse")),
        ("POST", format!("/internat/sorties/{id}/decision")),
        ("POST", format!("/internat/sorties/{id}/annulation")),
        ("POST", format!("/internat/sorties/{id}/opposition")),
        ("POST", format!("/internat/sorties/{id}/arbitrage")),
        ("POST", format!("/internat/sorties/{id}/personne")),
        ("POST", format!("/internat/sorties/{id}/retard")),
        ("POST", format!("/internat/absences/{id}/depart")),
        ("POST", format!("/internat/sorties/{id}/depart")),
        ("POST", format!("/internat/sorties/{id}/retour")),
        ("GET", format!("/internat/eleves/{id}/sorties")),
        ("POST", "/internat/departs/2026-04-17/preparation".into()),
        ("GET", "/internat/departs/2026-04-17/remise".into()),
        ("GET", "/internat/nuits/2026-03-28/sorties-du-soir".into()),
        ("POST", "/internat/correspondants".into()),
        ("POST", format!("/internat/correspondants/{id}/suspension")),
        ("POST", format!("/internat/correspondants/{id}/reprise")),
        ("POST", format!("/internat/correspondants/{id}/fin")),
        ("POST", format!("/internat/contacts/{id}/requalification")),
        ("GET", format!("/internat/eleves/{id}/correspondants")),
        ("POST", "/internat/tiers".into()),
        ("GET", format!("/internat/eleves/{id}/tiers")),
        ("POST", format!("/internat/tiers/{id}/revocation")),
        ("POST", format!("/internat/tiers/{id}/opposition")),
        ("POST", format!("/internat/tiers/{id}/arbitrage")),
        ("POST", format!("/internat/tiers/{id}/reprise")),
        ("GET", format!("/internat/absences/{id}/historique")),
        ("GET", format!("/internat/sorties/{id}/historique")),
        ("GET", format!("/internat/correspondants/{id}/historique")),
        ("GET", format!("/internat/eleves/{id}/autorisations")),
        ("POST", "/internat/autorisations/demande".into()),
        ("POST", "/internat/autorisations/revocation".into()),
        // Lot I4 : vie quotidienne (aucune action par lien sans compte, R-IT39).
        ("POST", "/internat/sorties-groupe".into()),
        (
            "GET",
            "/internat/sorties-groupe?du=2026-04-01&au=2026-04-30".into(),
        ),
        ("GET", format!("/internat/sorties-groupe/{id}")),
        ("PUT", format!("/internat/sorties-groupe/{id}")),
        ("POST", format!("/internat/sorties-groupe/{id}/soumission")),
        ("POST", format!("/internat/sorties-groupe/{id}/decision")),
        ("POST", format!("/internat/sorties-groupe/{id}/annulation")),
        ("POST", format!("/internat/sorties-groupe/{id}/duplication")),
        ("POST", format!("/internat/sorties-groupe/{id}/encadrants")),
        (
            "POST",
            format!("/internat/sorties-groupe/{id}/encadrants/{id}/retrait"),
        ),
        ("POST", format!("/internat/sorties-groupe/{id}/eleves")),
        (
            "POST",
            format!("/internat/sorties-groupe/{id}/eleves/{id}/retrait"),
        ),
        (
            "POST",
            format!("/internat/sorties-groupe/{id}/eleves/{id}/reponse"),
        ),
        (
            "POST",
            format!("/internat/sorties-groupe/{id}/eleves/{id}/accord-hors-ligne"),
        ),
        ("POST", format!("/internat/sorties-groupe/{id}/depart")),
        ("POST", format!("/internat/sorties-groupe/{id}/retour")),
        (
            "POST",
            format!("/internat/sorties-groupe/{id}/retour/annulation"),
        ),
        (
            "POST",
            format!("/internat/sorties-groupe/{id}/encadrants/remplacement"),
        ),
        ("POST", format!("/internat/sorties-groupe/{id}/cloture")),
        ("GET", format!("/internat/eleves/{id}/sorties-groupe")),
        ("GET", format!("/internat/eleves/{id}/planning")),
        ("GET", "/internat/liaison-codes".into()),
        ("POST", "/internat/liaison-codes".into()),
        ("PUT", "/internat/liaison-codes/fatigue".into()),
        ("POST", "/internat/liaison".into()),
        ("POST", format!("/internat/liaison/{id}/geste")),
        ("GET", format!("/internat/eleves/{id}/liaison")),
        ("GET", "/internat/nuits/2026-04-14/liaison".into()),
        ("POST", "/internat/evenements".into()),
        ("GET", format!("/internat/evenements/{id}")),
        ("POST", format!("/internat/evenements/{id}/complement")),
        ("POST", format!("/internat/evenements/{id}/transmission")),
        ("POST", format!("/internat/evenements/{id}/intervention")),
        ("GET", "/internat/nuits/2026-04-14/evenements".into()),
        ("POST", "/internat/preoccupations".into()),
        ("POST", "/internat/vigilances".into()),
        ("POST", format!("/internat/vigilances/{id}/revue")),
        ("POST", format!("/internat/vigilances/{id}/levee")),
        ("GET", format!("/internat/eleves/{id}/vigilances")),
        ("POST", "/internat/temps".into()),
        ("GET", "/internat/temps?du=2026-04-01&au=2026-04-30".into()),
        ("POST", format!("/internat/temps/{id}/annulation")),
        ("POST", format!("/internat/temps/{id}/inscription")),
        ("POST", format!("/internat/temps/{id}/desinscription")),
        ("POST", format!("/internat/temps/{id}/absence")),
        ("POST", format!("/internat/temps/{id}/pointage")),
        ("GET", "/internat/reglages-vie".into()),
        ("PUT", "/internat/reglages-vie".into()),
        // Palier I5 : sécurité de nuit.
        ("GET", "/internat/securite/presents".into()),
        (
            "GET",
            format!("/internat/securite/presents?batiment_id={id}"),
        ),
        ("GET", "/internat/securite/presents-prevus/pdf".into()),
        ("GET", "/internat/securite/exercices".into()),
        ("POST", "/internat/securite/exercices".into()),
        ("GET", "/internat/securite/exercices/csv".into()),
        ("GET", "/internat/securite/exercices/a-faire".into()),
        ("GET", format!("/internat/eleves/{id}/fiche-nuit")),
        // Socle 7, lot D12 : registre du courrier.
        ("GET", "/documents/courrier".into()),
        ("POST", "/documents/courrier/arrivees".into()),
        ("POST", "/documents/courrier/departs".into()),
        ("GET", "/documents/courrier/mon".into()),
        ("GET", "/documents/courrier/en-retard".into()),
        ("PUT", format!("/documents/courrier/{id}/affectation")),
        ("POST", format!("/documents/courrier/{id}/suite")),
        ("POST", format!("/documents/courrier/{id}/scan")),
        ("POST", format!("/documents/courrier/{id}/avis-reception")),
        // Socle 7, lots D4 et D12 : coffre de documents, accusés, mises à disposition.
        ("GET", "/documents/coffre".into()),
        ("GET", "/documents/coffre/export".into()),
        ("GET", format!("/documents/coffre/{id}/fichier")),
        ("GET", "/documents/non-ouverts?famille=inscriptions.".into()),
        ("GET", "/documents/registre".into()),
        ("GET", format!("/documents/{id}/destinataires")),
        ("GET", format!("/documents/{id}/accuses")),
        ("POST", format!("/documents/{id}/mises-a-disposition")),
        (
            "POST",
            format!("/documents/mises-a-disposition/{id}/retrait"),
        ),
        (
            "POST",
            format!("/documents/mises-a-disposition/{id}/rendre"),
        ),
        // Socle 14, lot AC0 : registre des visiteurs.
        ("POST", "/accueil/visites".into()),
        ("GET", "/accueil/visites?du=2026-01-01&au=2026-01-31".into()),
        ("GET", "/accueil/visites/presents".into()),
        ("GET", format!("/accueil/eleves/{id}/personnes-autorisees")),
        ("POST", "/accueil/remises".into()),
        ("GET", "/accueil/remises?du=2026-01-01&au=2026-01-31".into()),
        (
            "GET",
            "/accueil/visites/csv?du=2026-01-01&au=2026-01-31".into(),
        ),
        ("POST", format!("/accueil/visites/{id}/depart")),
        // Socle 33, lot VI1c : visio, salle d'un rendez-vous.
        ("POST", format!("/visio/rdv/{id}/rejoindre")),
        ("POST", format!("/visio/rdv/{id}/admettre")),
        // Socle 33, lots VI1 à VI10 (l'entrée d'un invité, `/visio/invitation/entrer`, est volontairement publique).
        ("POST", format!("/visio/salles/seance/{id}/rejoindre")),
        ("POST", format!("/visio/salles/rdv/{id}/invitations")),
        ("DELETE", format!("/visio/invitations/{id}")),
        ("GET", "/visio/du-jour".into()),
        ("GET", format!("/visio/sessions/{id}")),
        ("POST", format!("/visio/sessions/{id}/quitter")),
        ("POST", format!("/visio/sessions/{id}/terminer")),
        ("POST", format!("/visio/sessions/{id}/conserver-chat")),
        ("GET", format!("/visio/sessions/{id}/sondage")),
        ("GET", "/visio/appels/entrants".into()),
        ("POST", format!("/visio/appels/conversation/{id}")),
        ("GET", format!("/visio/rdv/{id}/attente")),
        ("GET", format!("/visio/seances/{id}/presence")),
        ("GET", "/visio/historique".into()),
        ("GET", "/visio/distances?du=2027-01-01&au=2027-01-31".into()),
        ("GET", "/visio/reglages".into()),
        ("GET", "/visio/preferences".into()),
        ("GET", "/visio/charte".into()),
        ("GET", "/accueil/alerte".into()),
        ("POST", "/accueil/alerte".into()),
        ("POST", format!("/accueil/alerte/{id}/lever")),
        ("POST", format!("/accueil/alerte/{id}/confirmer")),
        ("GET", "/accueil/alerte/presents".into()),
        ("POST", "/accueil/alerte/pointages".into()),
        ("GET", "/fiche-rentree/campagnes".into()),
        ("POST", "/fiche-rentree/campagnes".into()),
        ("POST", format!("/fiche-rentree/campagnes/{id}/clore")),
        ("GET", format!("/fiche-rentree/campagnes/{id}/fiches")),
        ("GET", format!("/fiche-rentree/fiches/{id}")),
        ("POST", format!("/fiche-rentree/fiches/{id}/traiter")),
        ("POST", format!("/fiche-rentree/fiches/{id}/dispenser")),
        ("GET", "/fiche-rentree/mes-fiches".into()),
        (
            "PUT",
            format!("/fiche-rentree/mes-fiches/{id}/sections/coordonnees"),
        ),
        ("POST", format!("/fiche-rentree/mes-fiches/{id}/envoyer")),
        // Palier I8 : rentrée et installation.
        (
            "GET",
            format!("/internat/installation/campagnes?annee_id={id}"),
        ),
        ("PUT", "/internat/installation/campagnes".into()),
        (
            "GET",
            format!("/internat/installation/campagnes/{id}/creneaux"),
        ),
        (
            "GET",
            format!("/internat/installation/campagnes/{id}/reservations"),
        ),
        ("GET", "/internat/installation/famille".into()),
        ("GET", "/internat/rentree/voeux/famille/annees".into()),
        ("POST", "/internat/installation/reservations".into()),
        (
            "POST",
            format!("/internat/installation/reservations/{id}/annuler"),
        ),
        (
            "GET",
            format!("/internat/installation/reservations/{id}/ics"),
        ),
        ("GET", format!("/internat/rentree/voeux?annee_id={id}")),
        ("PUT", "/internat/rentree/voeux".into()),
        (
            "GET",
            format!("/internat/rentree/separations?annee_id={id}"),
        ),
        ("POST", "/internat/rentree/separations".into()),
        (
            "POST",
            format!("/internat/rentree/separations/{id}/retirer"),
        ),
        ("POST", "/internat/rentree/repartition".into()),
        (
            "POST",
            format!("/internat/rentree/repartition/chambres/{id}/accepter"),
        ),
        (
            "GET",
            format!("/internat/rentree/reconductions?annee_id={id}"),
        ),
        ("POST", "/internat/rentree/reconductions".into()),
        ("GET", "/internat/rentree/capacite?date=2026-09-01".into()),
        ("GET", format!("/internat/rentree/tableau?annee_id={id}")),
        ("POST", "/internat/rentree/cloture".into()),
        // Lot I7a : bilan de la semaine.
        ("GET", "/internat/bilans?semaine_du=2026-12-07".into()),
        ("POST", "/internat/bilans".into()),
        ("POST", "/internat/bilans/semaine".into()),
        ("GET", format!("/internat/bilans/famille?eleve_id={id}")),
        ("GET", format!("/internat/bilans/{id}")),
        ("POST", format!("/internat/bilans/{id}/faits")),
        ("PUT", format!("/internat/bilans/{id}/lignes/{id}")),
        ("DELETE", format!("/internat/bilans/{id}/lignes/{id}")),
        ("POST", format!("/internat/bilans/{id}/publier")),
        // Lot I9a : nuits du mois.
        ("GET", "/internat/nuits-mois?mois=2026-09-01".into()),
        ("POST", "/internat/nuits-mois/calculer".into()),
    ];
    for (methode, uri) in routes {
        let corps = if methode == "GET" || methode == "DELETE" {
            None
        } else {
            Some(json!({}))
        };
        let (st, _) = appel(&app, methode, &uri, None, corps).await;
        assert_eq!(
            st,
            StatusCode::UNAUTHORIZED,
            "{methode} {uri} doit exiger une session"
        );
    }
}

#[tokio::test]
async fn internat_api_droits_par_role_et_refus_de_regle() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let cpe = inscrire(&app, etab, "cpe").await;
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let compta = inscrire(&app, etab, "compta").await;
    let garcon = eleve_interne(&ent, etab, "M").await;
    let nuit = ent.nuit_courante_internat(etab).await.unwrap();

    // Hors équipe d'internat : 403 sur toutes les lectures et écritures (RI-03, NJ-21).
    for (c, nom) in [(&prof, "prof"), (&compta, "compta")] {
        for (m, uri, corps) in [
            ("GET", format!("/eleves/{garcon}/internat"), None),
            ("GET", "/internat/plan".to_string(), None),
            ("GET", "/vs/internat/presences".to_string(), None),
            (
                "POST",
                "/vs/internat/presences".to_string(),
                Some(json!({"eleve_id": garcon, "statut": "present"})),
            ),
            (
                "POST",
                format!("/eleves/{garcon}/internat/suivis"),
                Some(json!({"texte": "x"})),
            ),
        ] {
            let (st, _) = appel(&app, m, &uri, Some(&c.jeton), corps).await;
            assert_eq!(st, StatusCode::FORBIDDEN, "{nom} : {m} {uri}");
        }
    }

    // Parcours du CPE : chambre de filles, affectation d'un garçon → 409 (public, R-IT11).
    let (st, filles) = appel(&app, "POST", "/internat/chambres", Some(&cpe.jeton), Some(json!({
        "batiment": "A", "etage": 1, "code": format!("F{}", &Uuid::new_v4().simple().to_string()[..5]),
        "capacite": 2, "public": "filles"
    }))).await;
    assert_eq!(st, StatusCode::CREATED, "{filles}");
    let (st, corps) = appel(
        &app,
        "POST",
        "/internat/affectations",
        Some(&cpe.jeton),
        Some(json!({
            "eleve_id": garcon, "chambre_id": filles["id"], "debut": nuit
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT, "{corps}");
    let (st, g) = appel(&app, "POST", "/internat/chambres", Some(&cpe.jeton), Some(json!({
        "batiment": "A", "etage": 1, "code": format!("G{}", &Uuid::new_v4().simple().to_string()[..5]),
        "capacite": 2, "public": "garcons", "accessible_pmr": true
    }))).await;
    assert_eq!(st, StatusCode::CREATED);
    let (st, aff) = appel(&app, "POST", "/internat/affectations", Some(&cpe.jeton), Some(json!({
        "eleve_id": garcon, "chambre_id": g["id"], "debut": "pas-une-date", "motif_code": "rentree"
    }))).await;
    // `debut` doit être une date : la saisie invalide est refusée (4xx), jamais une panne.
    assert!(st.is_client_error(), "{st} {aff}");
    let debut = (nuit - Duration::days(3)).to_string();
    let (st, aff) = appel(
        &app,
        "POST",
        "/internat/affectations",
        Some(&cpe.jeton),
        Some(json!({
            "eleve_id": garcon, "chambre_id": g["id"], "debut": debut, "motif_code": "rentree"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{aff}");
    assert!(aff["lit_id"].is_string() && aff["sejour_id"].is_string());

    // Présence : nuit courante par défaut ; deux pointages = deux faits (R-IT13) ; futur → 422 ;
    // passé sans motif → 422.
    let (st, p) = appel(
        &app,
        "POST",
        "/vs/internat/presences",
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "statut": "present"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{p}");
    let (st, _) = appel(
        &app,
        "POST",
        "/vs/internat/presences",
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "statut": "absent"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, h) = appel(
        &app,
        "GET",
        &format!("/vs/internat/presences/historique?eleve_id={garcon}&jour={nuit}"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(h.as_array().map(Vec::len), Some(2), "{h}");
    let futur = (nuit + Duration::days(1)).to_string();
    let (st, _) = appel(
        &app,
        "POST",
        "/vs/internat/presences",
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "statut": "present", "jour": futur})),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let passe = (nuit - Duration::days(1)).to_string();
    let (st, _) = appel(
        &app,
        "POST",
        "/vs/internat/presences",
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "statut": "present", "jour": passe})),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, _) = appel(
        &app,
        "POST",
        "/vs/internat/presences",
        Some(&cpe.jeton),
        Some(json!({
            "eleve_id": garcon, "statut": "present", "jour": passe, "motif_correction_code": "oubli"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Suivis : jamais visibles de la famille à la saisie ; la santé est signalée ; 300 caractères au plus.
    let (st, s) = appel(
        &app,
        "POST",
        &format!("/eleves/{garcon}/internat/suivis"),
        Some(&cpe.jeton),
        Some(json!({
            "texte": "Allergie aux arachides à surveiller", "visible_famille": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(s["visible_famille"], false);
    assert_eq!(s["avertissement"], "sante");
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/eleves/{garcon}/internat/suivis"),
        Some(&cpe.jeton),
        Some(json!({"texte": "x".repeat(301)})),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, r) = appel(
        &app,
        "GET",
        &format!("/eleves/{garcon}/internat"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        r["suivis"].as_array().is_some_and(|l| !l.is_empty()),
        "le CPE lit les suivis privés"
    );

    // Paramètres : lecture CPE, modification direction seulement.
    let (st, _) = appel(
        &app,
        "PUT",
        "/internat/parametres",
        Some(&cpe.jeton),
        Some(json!({"seuil_retard_minutes": 40})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, p) = appel(
        &app,
        "PUT",
        "/internat/parametres",
        Some(&dir.jeton),
        Some(json!({"seuil_retard_minutes": 40})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(p["seuil_retard_minutes"], 40);
    // Plan : sans nom d'élève.
    let (st, plan) = appel(&app, "GET", "/internat/plan", Some(&cpe.jeton), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        !plan.to_string().contains("Api"),
        "le plan ne porte aucun nom : {plan}"
    );
    // Chambre : réduire sous l'occupation → 409.
    let (st, _) = appel(
        &app,
        "PATCH",
        &format!("/vs/internat/chambres/{}", g["id"].as_str().unwrap()),
        Some(&cpe.jeton),
        Some(json!({"capacite": 1})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "1 occupant pour 1 lit : accepté");
    let autre = eleve_interne(&ent, etab, "M").await;
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/affectations",
        Some(&cpe.jeton),
        Some(json!({
            "eleve_id": autre, "chambre_id": g["id"], "debut": nuit
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT, "chambre pleine");
}

/// Parcours HTTP de la nuit (lot I2). Valable à toute heure : l'élève est hébergé tous les soirs de la
/// semaine par une version de rythme posée par la route, et chaque appel prend la nuit courante du serveur.
#[tokio::test]
async fn internat_api_la_nuit_parcours_droits_et_pdf() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let cpe = inscrire(&app, etab, "cpe").await;
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let compta = inscrire(&app, etab, "compta").await;
    let garcon = eleve_interne(&ent, etab, "M").await;
    // Nuit passée FIXE (règle 33 : aucune dépendance à l'heure réelle) ; la transmission du matin (M3) exige une nuit
    // terminée, et les appels d'une nuit passée sont des saisies a posteriori (le CPE a le droit de valider).
    let nuit = chrono::NaiveDate::from_ymd_opt(2026, 3, 28).unwrap();

    let (st, g) = appel(&app, "POST", "/internat/chambres", Some(&cpe.jeton), Some(json!({
        "batiment": "A", "etage": 1, "code": format!("N{}", &Uuid::new_v4().simple().to_string()[..5]),
        "capacite": 2, "public": "garcons"
    }))).await;
    assert_eq!(st, StatusCode::CREATED, "{g}");
    let debut = (nuit - Duration::days(3)).to_string();
    let (st, aff) = appel(
        &app,
        "POST",
        "/internat/affectations",
        Some(&cpe.jeton),
        Some(json!({
            "eleve_id": garcon, "chambre_id": g["id"], "debut": debut, "motif_code": "rentree"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{aff}");
    let sejour = aff["sejour_id"].as_str().unwrap().to_string();
    let (st, r) = appel(&app, "POST", &format!("/internat/sejours/{sejour}/rythmes"), Some(&cpe.jeton), Some(json!({
        "du": (nuit - Duration::days(2)).to_string(), "dimanche": true, "lundi": true, "mardi": true,
        "mercredi": true, "jeudi": true, "vendredi": true, "samedi": true
    }))).await;
    assert_eq!(st, StatusCode::CREATED, "{r}");

    // Hors équipe d'internat : 403 partout (professeur, comptabilité).
    for (c, nom) in [(&prof, "prof"), (&compta, "compta")] {
        for (m, uri, corps) in [
            ("GET", format!("/internat/nuits/{nuit}/attendu"), None),
            ("GET", format!("/internat/appels?nuit={nuit}"), None),
            (
                "POST",
                "/internat/appels".to_string(),
                Some(
                    json!({"type_appel": "soir", "perimetre": "internat", "nuit": nuit.to_string()}),
                ),
            ),
            ("GET", format!("/internat/cas?nuit={nuit}"), None),
            ("GET", "/internat/procedure".to_string(), None),
            ("GET", format!("/internat/nuits/{nuit}/effectif"), None),
        ] {
            let (st, _) = appel(&app, m, &uri, Some(&c.jeton), corps).await;
            assert_eq!(st, StatusCode::FORBIDDEN, "{nom} : {m} {uri}");
        }
    }

    // L'attendu, puis l'appel du soir de tout l'internat.
    let (st, att) = appel(
        &app,
        "GET",
        &format!("/internat/nuits/{nuit}/attendu"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{att}");
    assert_eq!(att["lignes"].as_array().map(Vec::len), Some(1));
    let (st, vue) = appel(
        &app,
        "POST",
        "/internat/appels",
        Some(&cpe.jeton),
        Some(json!({"type_appel": "soir", "perimetre": "internat", "nuit": nuit.to_string()})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{vue}");
    let id = vue["appel"]["id"].as_str().unwrap().to_string();
    // Deuxième ouverture du même appel : 409 (R-IT31). Périmètre incohérent : 4xx.
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/appels",
        Some(&cpe.jeton),
        Some(json!({"type_appel": "soir", "perimetre": "internat", "nuit": nuit.to_string()})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/appels",
        Some(&cpe.jeton),
        Some(json!({"type_appel": "soir", "perimetre": "zone", "nuit": nuit.to_string()})),
    )
    .await;
    assert!(st.is_client_error());
    // Clôture avant pointage : 409 ; pointage ; clôture ; validation U1 ; correction sans motif : 422.
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/cloture"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, p) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/pointages"),
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "marque": "present"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{p}");
    let (st, p) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/pointages"),
        Some(&cpe.jeton),
        Some(json!({"eleve_id": Uuid::new_v4(), "marque": "present"})),
    )
    .await;
    assert!(st.is_client_error(), "élève hors périmètre : {st} {p}");
    let (st, p) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/pointages"),
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "marque": "asthme"})),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{p}");
    let (st, c) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/cloture"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{c}");
    let (st, v) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/validation"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{v}");
    assert_eq!(v["urgence"], "U1");
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/pointages"),
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "marque": "absent"})),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::UNPROCESSABLE_ENTITY,
        "correction sans motif"
    );
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/appels/{id}/pointages"),
        Some(&cpe.jeton),
        Some(json!({
            "eleve_id": garcon, "marque": "absent", "motif_correction_code": "erreur_saisie"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    // Historique, PDF, liste des appels, cas, procédure par défaut, effectif, transmission idempotente.
    let (st, h) = appel(
        &app,
        "GET",
        &format!("/internat/appels/{id}/historique"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(h.as_array().map(Vec::len), Some(2), "{h}");
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/appels/{id}/pdf"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, l) = appel(
        &app,
        "GET",
        &format!("/internat/appels?nuit={nuit}"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(l.as_array().map(Vec::len), Some(1));
    let (st, pr) = appel(&app, "GET", "/internat/procedure", Some(&cpe.jeton), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pr["etapes"].as_array().map(Vec::len), Some(5));
    // Seules la direction et l'administration publient la procédure.
    let (st, _) = appel(
        &app,
        "PUT",
        "/internat/procedure",
        Some(&cpe.jeton),
        Some(json!({"etapes": []})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, e) = appel(
        &app,
        "GET",
        &format!("/internat/nuits/{nuit}/effectif"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(e["diner"], 1);
    let (st, t) = appel(
        &app,
        "POST",
        &format!("/internat/nuits/{nuit}/transmission"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");
    assert_eq!(t["nouvelle"], true);
    // Corps facultatif : vide, même avec `Content-Type: application/json`, c'est « sans motif » (et non une erreur 400).
    let (st, t) = appel_brut(
        &app,
        "POST",
        &format!("/internat/nuits/{nuit}/transmission"),
        &dir.jeton,
        Some("application/json"),
        "",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "corps vide + Content-Type JSON : {t}");
    assert_eq!(t["nouvelle"], false);
    let (st, t) = appel_brut(
        &app,
        "POST",
        &format!("/internat/nuits/{nuit}/transmission"),
        &dir.jeton,
        Some("application/json"),
        "{}",
    )
    .await;
    assert_eq!(st, StatusCode::OK, "objet vide : {t}");
    let (st, t) = appel_brut(
        &app,
        "POST",
        &format!("/internat/nuits/{nuit}/transmission"),
        &dir.jeton,
        Some("application/json"),
        "{pas du json",
    )
    .await;
    assert_eq!(
        st,
        StatusCode::BAD_REQUEST,
        "corps invalide : 400, pas 500 : {t}"
    );
    let (st, t) = appel(
        &app,
        "POST",
        &format!("/internat/nuits/{nuit}/transmission"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(t["nouvelle"], false);
    // Journal des lectures : lisible par la direction, pas par le CPE.
    let (st, j) = appel(
        &app,
        "GET",
        "/internat/lectures-sensibles",
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(j.as_array().is_some_and(|l| !l.is_empty()), "{j}");
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/lectures-sensibles",
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
}

/// Une date de nuit hors bornes raisonnables (an 9999, an 1) est refusée proprement (400) par toutes les routes qui la
/// reçoivent, au lieu de faire déborder les calculs de dates de la base (500).
#[tokio::test]
async fn internat_api_dates_de_nuit_hors_bornes_refusees_en_400() {
    let Some((state, _ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let dir = inscrire(&app, etab, "direction").await;
    for nuit in [
        "9999-12-31",
        "+262142-12-31",
        "0001-01-01",
        "1999-12-31",
        "2101-01-01",
    ] {
        for (m, uri) in [
            ("GET", format!("/internat/nuits/{nuit}/attendu")),
            ("GET", format!("/internat/nuits/{nuit}/effectif")),
            ("POST", format!("/internat/nuits/{nuit}/transmission")),
            ("GET", format!("/internat/appels?nuit={nuit}")),
            ("GET", format!("/internat/cas?nuit={nuit}")),
        ] {
            let (st, r) = appel(&app, m, &uri, Some(&dir.jeton), None).await;
            assert_eq!(st, StatusCode::BAD_REQUEST, "{m} {uri} : {r}");
        }
        let (st, r) = appel(
            &app,
            "POST",
            "/internat/appels",
            Some(&dir.jeton),
            Some(json!({"type_appel": "soir", "perimetre": "internat", "nuit": nuit})),
        )
        .await;
        assert_eq!(
            st,
            StatusCode::BAD_REQUEST,
            "ouverture d'appel {nuit} : {r}"
        );
    }
    // Dans les bornes : la route répond normalement (jamais 400 pour la date).
    let (st, r) = appel(
        &app,
        "GET",
        "/internat/nuits/2026-03-28/attendu",
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    // Corps vide avec Content-Type JSON, sans rien à transmettre : un refus MÉTIER (409), pas une erreur de corps.
    let (st, r) = appel_brut(
        &app,
        "POST",
        "/internat/nuits/2026-03-28/transmission",
        &dir.jeton,
        Some("application/json"),
        "",
    )
    .await;
    assert_eq!(
        st,
        StatusCode::CONFLICT,
        "aucun appel : refus métier, pas d'erreur de corps : {r}"
    );
}

/// Lot I3 : parcours HTTP du CPE (régularisation d'une nuit passée, file à traiter, sortie exceptionnelle, décision,
/// départ refusé sans personne) et droits par rôle ; dates hors bornes refusées en 400. Les parcours de la famille
/// (titulaire, élève majeur, désaccords) sont éprouvés contre la base dans `ent-db/src/tests_internat_i3.rs`.
#[tokio::test]
async fn internat_api_absences_sorties_parcours_cpe_droits_et_bornes() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let cpe = inscrire(&app, etab, "cpe").await;
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let garcon = eleve_interne(&ent, etab, "M").await;
    let nuit = ent.nuit_courante_internat(etab).await.unwrap();
    let hier = (nuit - Duration::days(1)).to_string();

    // Les types de sortie se lisent de toute session ; seul `internat.gerer` les règle.
    let (st, t) = appel(
        &app,
        "GET",
        "/internat/sortie-types",
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{t}");
    assert_eq!(t.as_array().map(Vec::len), Some(6));
    let (st, _) = appel(
        &app,
        "PUT",
        "/internat/sortie-types/soiree",
        Some(&prof.jeton),
        Some(json!({"actif": false})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "PUT",
        "/internat/sortie-types/soiree",
        Some(&cpe.jeton),
        Some(json!({"autorisation": "au_hasard"})),
    )
    .await;
    assert!(st.is_client_error() && st != StatusCode::FORBIDDEN, "{st}");

    // Régularisation d'une nuit passée par le CPE (CIT-37) : 201, puis visible dans l'historique de l'élève.
    let (st, a) = appel(&app, "POST", "/internat/absences", Some(&cpe.jeton), Some(json!({
        "eleve_id": garcon, "du_nuit": hier, "au_nuit": hier, "regularisation": true, "motif_texte": "appel de la mère"
    }))).await;
    assert_eq!(st, StatusCode::CREATED, "{a}");
    assert_eq!(
        (a["statut"].as_str(), a["annonce_qualite"].as_str()),
        (Some("regularisee"), Some("personnel"))
    );
    // Sans motif : refus de règle (4xx), jamais une panne ; un professeur n'annonce pas ; dates absurdes : 400.
    let (st, _) = appel(&app, "POST", "/internat/absences", Some(&cpe.jeton), Some(json!({
        "eleve_id": garcon, "du_nuit": (nuit - Duration::days(2)).to_string(), "au_nuit": (nuit - Duration::days(2)).to_string(), "regularisation": true
    }))).await;
    assert!(st.is_client_error(), "{st}");
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/absences",
        Some(&prof.jeton),
        Some(json!({"eleve_id": garcon, "du_nuit": nuit, "au_nuit": nuit})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/absences",
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "du_nuit": "9999-01-01", "au_nuit": "9999-01-02"})),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/departs/9999-01-01/remise",
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let id_absence = a["id"].as_str().unwrap().to_string();
    let (st, hist) = appel(
        &app,
        "GET",
        &format!("/internat/absences/{id_absence}/historique"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{hist}");
    assert_eq!(hist[0]["acte"], "regularisation");
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/absences/{id_absence}/historique"),
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/absences/{}/historique", Uuid::new_v4()),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, h) = appel(
        &app,
        "GET",
        &format!("/internat/eleves/{garcon}/absences"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{h}");
    assert_eq!(h.as_array().map(Vec::len), Some(1));
    // File à traiter : réservée à `internat.sorties.decider`.
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/absences/a-traiter",
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, f) = appel(
        &app,
        "GET",
        "/internat/absences/a-traiter",
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{f}");
    // Trancher une absence qui n'est pas bloquée : 409 ; une absence inconnue : 404.
    let id = a["id"].as_str().unwrap().to_string();
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/absences/{id}/arbitrage"),
        Some(&dir.jeton),
        Some(json!({"decision": "lever"})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/absences/{}/arbitrage", Uuid::new_v4()),
        Some(&dir.jeton),
        Some(json!({"decision": "lever"})),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Sortie exceptionnelle demandée par le CPE : en attente des titulaires (accord ponctuel), départ refusé tant que non autorisée.
    // Jour de l'établissement + 3 jours, à midi UTC (aucune lecture directe de l'horloge dans le test).
    let debut = (nuit + Duration::days(3))
        .and_hms_opt(10, 0, 0)
        .unwrap()
        .and_utc();
    let (st, s) = appel(&app, "POST", "/internat/sorties", Some(&cpe.jeton), Some(json!({
        "eleve_id": garcon, "type_code": "exceptionnelle", "debut": debut, "fin_prevue": debut + Duration::hours(3), "seul": false
    }))).await;
    assert_eq!(st, StatusCode::CREATED, "{s}");
    assert_eq!(s["statut"], "demandee");
    let sid = s["id"].as_str().unwrap().to_string();
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/sorties/{sid}/depart"),
        Some(&cpe.jeton),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT, "pas encore autorisée");
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/sorties/{sid}/annulation"),
        Some(&cpe.jeton),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    // Départs du vendredi : réservés à `internat.gerer` ; liste de remise : `internat.appel`.
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/departs/2030-04-19/preparation",
        Some(&prof.jeton),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, r) = appel(
        &app,
        "GET",
        &format!("/internat/departs/{nuit}/remise"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/departs/{nuit}/remise"),
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Tiers autorisé à récupérer (suites de l'I3, M3) : poser et lire sont réservés au personnel de l'internat (403 pour
    // un professeur) ; la pose du CPE d'une personne inconnue est un refus de règle (4xx), jamais une panne.
    let pose = json!({
        "eleve_id": garcon, "personne_id": Uuid::new_v4(), "demande_par_personne_id": Uuid::new_v4(),
        "demande_ecrite_le": (nuit - Duration::days(1)).to_string(), "du": nuit.to_string(),
        "au": (nuit + Duration::days(10)).to_string(), "motif_texte": "Demande écrite d'un titulaire"
    });
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/tiers",
        Some(&prof.jeton),
        Some(pose.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/eleves/{garcon}/tiers"),
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/tiers",
        Some(&cpe.jeton),
        Some(pose),
    )
    .await;
    assert!(st.is_client_error() && st != StatusCode::FORBIDDEN, "{st}");
    let (st, l) = appel(
        &app,
        "GET",
        &format!("/internat/eleves/{garcon}/tiers"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{l}");
    assert_eq!(l.as_array().map(Vec::len), Some(0));
    // Un tiers inconnu : 404 pour l'opposition, l'arbitrage, la révocation et la reprise.
    let inconnu = Uuid::new_v4();
    for (route, corps) in [
        ("revocation", json!({})),
        ("opposition", json!({})),
        (
            "arbitrage",
            json!({"decision": "lever", "motif_texte": "x"}),
        ),
        (
            "reprise",
            json!({"demande_par_personne_id": Uuid::new_v4(), "motif_texte": "x"}),
        ),
    ] {
        let (st, _) = appel(
            &app,
            "POST",
            &format!("/internat/tiers/{inconnu}/{route}"),
            Some(&dir.jeton),
            Some(corps),
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{route}");
    }
}

/// Lot I4 : parcours HTTP (création d'une sortie de groupe, liaison, événement, temps du soir), droits par rôle, refus
/// de règle au bon statut, dates hors bornes en 400, et aucune lecture pour les familles. Les règles fines (accords,
/// interdictions, désaccords) sont éprouvées contre la base dans `ent-db/src/tests_internat_i4.rs`.
#[tokio::test]
async fn internat_api_vie_quotidienne_parcours_droits_et_bornes() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let cpe = inscrire(&app, etab, "cpe").await;
    let dir = inscrire(&app, etab, "direction").await;
    let prof = inscrire(&app, etab, "prof").await;
    let parent = inscrire(&app, etab, "parent").await;
    let garcon = eleve_interne(&ent, etab, "M").await;
    let nuit = ent.nuit_courante_internat(etab).await.unwrap();
    // Sortie de groupe : seul `internat.gerer` crée ; le brouillon est lisible de l'accompagnateur et du personnel.
    let debut = (nuit + Duration::days(5))
        .and_hms_opt(10, 0, 0)
        .unwrap()
        .and_utc();
    let corps = json!({"titre": "Sortie cinéma", "lieu": "Cinéma municipal", "debut": debut, "fin": debut + Duration::hours(3),
                       "encadrants": [prof.id], "eleves": [garcon]});
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/sorties-groupe",
        Some(&prof.jeton),
        Some(corps.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/sorties-groupe",
        Some(&parent.jeton),
        Some(corps.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, g) = appel(
        &app,
        "POST",
        "/internat/sorties-groupe",
        Some(&cpe.jeton),
        Some(corps),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{g}");
    assert_eq!(g["statut"], "brouillon");
    assert_eq!(
        g["ecartes"][0]["motif"], "plus_interne",
        "un élève sans séjour est écarté avec son motif, jamais invité en silence"
    );
    let gid = g["id"].as_str().unwrap().to_string();
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/sorties-groupe/{gid}"),
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "l'accompagnateur lit sa sortie");
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/sorties-groupe/{gid}"),
        Some(&parent.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/sorties-groupe/{}", Uuid::new_v4()),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // Décision : la direction seulement, et jamais sur un brouillon (409) ; l'accompagnateur n'a pas ce droit.
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/sorties-groupe/{gid}/decision"),
        Some(&prof.jeton),
        Some(json!({"accepte": true})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/sorties-groupe/{gid}/decision"),
        Some(&dir.jeton),
        Some(json!({"accepte": true})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    // Refus de règle au bon statut : motif d'annulation inconnu = 4xx autre que 403, horaires absurdes = 400.
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/sorties-groupe/{gid}/annulation"),
        Some(&cpe.jeton),
        Some(json!({"motif_code": "pluie"})),
    )
    .await;
    assert!(st.is_client_error() && st != StatusCode::FORBIDDEN, "{st}");
    let (st, _) = appel(&app, "POST", "/internat/sorties-groupe", Some(&cpe.jeton), Some(json!({
        "titre": "X", "lieu": "Y", "debut": "9999-01-01T10:00:00Z", "fin": "9999-01-01T12:00:00Z"
    }))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/sorties-groupe?du=2026-04-30&au=2026-04-01",
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert!(st.is_client_error(), "{st}");
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/sorties-groupe?du=0001-01-01&au=0001-01-02",
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Famille : aucune lecture d'un élève qui n'est pas le sien (ni de la liaison, ni du planning).
    for chemin in [
        format!("/internat/eleves/{garcon}/sorties-groupe"),
        format!("/internat/eleves/{garcon}/planning"),
        format!("/internat/eleves/{garcon}/liaison"),
    ] {
        let (st, _) = appel(&app, "GET", &chemin, Some(&parent.jeton), None).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{chemin}");
    }

    // Liaison : le catalogue se lit avec un droit de liaison ; le CPE écrit ; le professeur et la famille, non.
    let (st, c) = appel(
        &app,
        "GET",
        "/internat/liaison-codes",
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{c}");
    assert_eq!(c.as_array().map(Vec::len), Some(10));
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/liaison-codes",
        Some(&parent.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let brut = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/internat/liaison")
                .header("authorization", format!("Bearer {}", cpe.jeton))
                .header("content-type", "application/json")
                .body(Body::from(json!({"eleve_id": garcon, "code": "objet_perdu", "texte": "Casquette", "nuit": nuit}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let st = brut.status();
    let l =
        String::from_utf8_lossy(&brut.into_body().collect().await.unwrap().to_bytes()).to_string();
    // Le séjour issu du régime démarre à la date du jour : l'élève n'est pas encore interne la nuit courante, le fait est
    // refusé (422) ; le parcours d'écriture réussi est éprouvé contre la base (`ent-db`, tests `liaison_*`).
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{l}");
    assert!(l.contains("interne"), "{l}");
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/liaison",
        Some(&prof.jeton),
        Some(json!({"eleve_id": garcon, "code": "objet_perdu"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/liaison",
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon, "code": "fatigue", "texte": "Prend un traitement"})),
    )
    .await;
    assert!(
        st.is_client_error() && st != StatusCode::FORBIDDEN,
        "un texte de santé est refusé : {st}"
    );
    let (st, _) = appel(
        &app,
        "GET",
        &format!("/internat/eleves/{garcon}/liaison"),
        Some(&prof.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, h) = appel(
        &app,
        "GET",
        &format!("/internat/eleves/{garcon}/liaison"),
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{h}");
    assert_eq!(h.as_array().map(Vec::len), Some(0));
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/nuits/9999-01-01/liaison",
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    // Événement de nuit : déclaré par l'internat, jamais lu par le professeur ni la famille.
    let (st, e) = appel(
        &app,
        "POST",
        "/internat/evenements",
        Some(&cpe.jeton),
        Some(json!({
            "nature": "incident", "participants": [{"eleve_id": garcon, "role": "temoin"}]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{e}");
    let eid = e["id"].as_str().unwrap().to_string();
    for jeton in [&prof.jeton, &parent.jeton] {
        let (st, _) = appel(
            &app,
            "GET",
            &format!("/internat/evenements/{eid}"),
            Some(jeton),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);
        let (st, _) = appel(
            &app,
            "POST",
            "/internat/evenements",
            Some(jeton),
            Some(json!({"nature": "alarme"})),
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/evenements",
        Some(&cpe.jeton),
        Some(json!({"nature": "malaise", "complement": "a vomi"})),
    )
    .await;
    assert!(st.is_client_error() && st != StatusCode::FORBIDDEN, "{st}");
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/evenements/{eid}/transmission"),
        Some(&prof.jeton),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/evenements/{eid}/transmission"),
        Some(&cpe.jeton),
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    // Préoccupation : sans aucun contenu dans le corps (un champ de texte inconnu est ignoré, jamais stocké).
    let (st, p) = appel(
        &app,
        "POST",
        "/internat/preoccupations",
        Some(&cpe.jeton),
        Some(json!({"eleve_id": garcon})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{p}");
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/preoccupations",
        Some(&prof.jeton),
        Some(json!({"eleve_id": garcon})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Temps du soir : créé par la gestion, lu par le personnel d'internat, l'élève n'y voit pas les autres.
    let debut_t = (nuit + Duration::days(2))
        .and_hms_opt(17, 0, 0)
        .unwrap()
        .and_utc();
    let corps_t = json!({"nature": "etude", "libelle": "Étude du soir", "debut": debut_t, "fin": debut_t + Duration::hours(2), "places": 10, "encadrant_user_id": cpe.id});
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/temps",
        Some(&prof.jeton),
        Some(corps_t.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    // M6 : sans encadrant, un temps du soir est refusé.
    let mut sans = corps_t.clone();
    sans.as_object_mut().unwrap().remove("encadrant_user_id");
    let (st, _) = appel(
        &app,
        "POST",
        "/internat/temps",
        Some(&cpe.jeton),
        Some(sans),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, t) = appel(
        &app,
        "POST",
        "/internat/temps",
        Some(&cpe.jeton),
        Some(corps_t),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED, "{t}");
    let tid = t["id"].as_str().unwrap().to_string();
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/internat/temps/{tid}/inscription"),
        Some(&parent.jeton),
        Some(json!({"eleve_id": garcon})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let brut = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/internat/temps/{tid}/inscription"))
                .header("authorization", format!("Bearer {}", cpe.jeton))
                .header("content-type", "application/json")
                .body(Body::from(json!({"eleve_id": garcon}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let st = brut.status();
    let i =
        String::from_utf8_lossy(&brut.into_body().collect().await.unwrap().to_bytes()).to_string();
    // Sans séjour d'hébergement dans ce banc HTTP, l'élève n'est pas interne : refus de règle (422), jamais un succès
    // silencieux ; l'inscription réussie est éprouvée contre la base (`ent-db`, tests `temps_*`).
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{i}");
    assert!(i.contains("interne"), "{i}");
    let (st, _) = appel(
        &app,
        "GET",
        "/internat/temps?du=0001-01-01&au=0001-01-02",
        Some(&cpe.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}
