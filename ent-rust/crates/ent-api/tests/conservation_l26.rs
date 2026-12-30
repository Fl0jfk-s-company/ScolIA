//! L26 (HTTP) : un dossier scolaire arrivé au bout de sa durée, de la relecture à l'effacement, versement aux archives compris.

#![cfg(feature = "labo")]

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ent_api::{app, AppState};
use ent_auth::{Action, Portee};
use ent_db::{Droit, PgEnt, RoleSaisie, LABO_PASSWORD};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

const PDF: &str = "JVBERi0xLjQKJSBwaWVjZSBkJ2Vzc2FpCiUlRU9GCg==";

fn url_locale() -> Option<String> {
    std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
}

async fn appel(
    app: &axum::Router,
    methode: &str,
    uri: &str,
    jeton: Option<&str>,
    corps: Option<Value>,
) -> (StatusCode, Value) {
    let mut b = Request::builder().method(methode).uri(uri);
    if let Some(t) = jeton {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    let req = match corps {
        Some(c) => b
            .header("content-type", "application/json")
            .body(Body::from(c.to_string())),
        None => b.body(Body::empty()),
    };
    let r = app.clone().oneshot(req.unwrap()).await.unwrap();
    let st = r.status();
    let o = r.into_body().collect().await.unwrap().to_bytes();
    (st, serde_json::from_slice(&o).unwrap_or(json!({})))
}

async fn exec(pool: &sqlx::PgPool, sql: &str, ids: &[Uuid]) {
    let mut q = sqlx::query(sql);
    for i in ids {
        q = q.bind(i);
    }
    q.execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{e} : {sql}"));
}

async fn telecharger(app: &axum::Router, uri: &str, jeton: &str) -> (StatusCode, Vec<u8>) {
    let r = Request::builder()
        .uri(uri)
        .header("authorization", format!("Bearer {jeton}"))
        .body(Body::empty())
        .unwrap();
    let r = app.clone().oneshot(r).await.unwrap();
    let st = r.status();
    (
        st,
        r.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

async fn poste(app: &axum::Router, uri: &str, jeton: &str, corps: Value) -> Value {
    let (st, v) = appel(app, "POST", uri, Some(jeton), Some(corps)).await;
    assert!(st.is_success(), "{uri} : {st} {v}");
    v
}

/// Ancien élève : sorti il y a vingt ans, règle validée (un an d'utilité, dix ans de conservation, tri, visa).
async fn preparer(pool: &sqlx::PgPool, etab: Uuid, valideur: Uuid, eleves: &[Uuid]) {
    exec(
        pool,
        "INSERT INTO cons_regle (id, etablissement_id, categorie_code, version, utilite_mois, intermediaire_mois, sort_final, visa_exige,
                                 version_catalogue, etat, valide_par_compte_id, valide_le)
         VALUES (gen_random_uuid(), $1, 'scol.dossier', 900, 12, 120, 'tri', true, 'essai', 'validee', $2, now())
         ON CONFLICT DO NOTHING",
        &[etab, valideur],
    )
    .await;
    // Reprise d'un passé lointain : la base refuse de réécrire une scolarité, l'essai suspend ses gardes le temps de la poser.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    for e in eleves {
        for sql in [
            "DELETE FROM ent_eleve_scolarisation WHERE etablissement_id = $1 AND eleve_id = $2",
            "INSERT INTO ent_eleve_scolarisation (id, etablissement_id, eleve_id, date_entree, motif_entree, date_sortie, motif_sortie, source, cloture_le)
             VALUES (gen_random_uuid(), $1, $2, '2002-09-01', 'premiere_inscription', '2006-07-04', 'fin_de_cycle', 'reprise', now())",
            // Parti : plus aucune inscription en cours. Sans cela, l'effacement refuserait (élève revenu).
            "UPDATE ent_eleve_inscription SET etat = 'terminee' WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'annulee'",
            "DELETE FROM ent_inscription_dossier WHERE etablissement_id = $1 AND eleve_id = $2",
            // Le jeu de labo projette une montée l'an prochain : elle dirait l'élève attendu.
            "DELETE FROM ent_eleve_scolarite_annee WHERE etablissement_id = $1 AND eleve_id = $2",
            "UPDATE ent_eleve SET statut = 'sorti' WHERE etablissement_id = $1 AND id = $2",
        ] {
            sqlx::query(sql).bind(etab).bind(e).execute(&mut *tx).await.unwrap();
        }
    }
    tx.commit().await.unwrap();
}

async fn nouvel_eleve(pool: &sqlx::PgPool, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe) VALUES ($1, $2, $3, 'Ancien', 'inscrit', '3C')")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .execute(pool)
        .await
        .expect("élève");
    id
}

#[tokio::test]
async fn l26_http_dossier_de_la_relecture_a_l_effacement() {
    let Some(url) = url_locale() else {
        eprintln!("skip L26 HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let etab = cast.etablissement_id;
    let app = app(state.clone());
    let (d1, d2) = (&cast.directions[0], &cast.directions[1]);
    let jour = state
        .ent
        .aujourdhui_etablissement(etab)
        .await
        .unwrap()
        .to_string();
    for d in [d1, d2] {
        exec(&pool,
            "INSERT INTO ent_personne (etablissement_id, nom, prenom, user_id)
             SELECT $1, 'Direction', left($2::text, 8), $2
              WHERE NOT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2)",
            &[etab, d.user_id],
        )
        .await;
    }
    // Relire et valider n'appartient à personne par défaut : l'administrateur le confie à deux personnes.
    let role = state
        .ent
        .creer_role_for_actor(
            etab,
            cast.admin.user_id,
            "admin",
            RoleSaisie {
                nom: format!("Relecteur {}", &Uuid::new_v4().simple().to_string()[..6]),
                description: None,
                modele: None,
                droits: vec![Droit {
                    action: Action::ConservationLotsValider,
                    portee: Portee::Etablissement,
                    cibles: vec![],
                }],
            },
        )
        .await
        .expect("rôle");
    for d in [d1, d2] {
        state
            .ent
            .attribuer_role_for_actor(etab, cast.admin.user_id, "admin", role.id, d.user_id, None)
            .await
            .expect("attribution");
    }
    let verse = nouvel_eleve(&pool, etab, "Aubert").await;
    let efface = nouvel_eleve(&pool, etab, "Zola").await;
    let garde = nouvel_eleve(&pool, etab, "Zweig").await;
    // Harry a tout ce qu'un vrai dossier contient : responsables, notes, absences, documents.
    let complet = cast.eleve_lea_id;
    preparer(&pool, etab, d1.user_id, &[verse, efface, garde, complet]).await;
    // Réinscrit pour une année à venir, même sans rien d'autre : gardé.
    let present = |a_venir: bool| {
        let pool = pool.clone();
        async move {
            let ordre = if a_venir {
                "INSERT INTO ent_eleve_scolarite_annee (id, etablissement_id, eleve_id, annee_scolaire, statut)
                 VALUES (gen_random_uuid(), $1, $2, '2999-3000', 'projetee')"
            } else {
                "DELETE FROM ent_eleve_scolarite_annee WHERE etablissement_id = $1 AND eleve_id = $2"
            };
            exec(&pool, ordre, &[etab, efface]).await;
            sqlx::query_scalar::<_, bool>(
                "SELECT public.cons_eleve_present($1, $2, public.ent_aujourdhui())",
            )
            .bind(etab)
            .bind(efface)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert!(present(true).await);
    assert!(!present(false).await);

    // Sans session ni droit : rien.
    for uri in [
        "/rgpd/conservation",
        "/rgpd/conservation/lots",
        "/rgpd/archives",
        "/rgpd/requisitions",
    ] {
        assert_eq!(
            appel(&app, "GET", uri, None, None).await.0,
            StatusCode::UNAUTHORIZED,
            "{uri}"
        );
        assert_eq!(
            appel(&app, "GET", uri, Some(&cast.prof.token), None)
                .await
                .0,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }

    // Une réquisition protège aussitôt le dossier visé.
    let v = poste(
        &app,
        "/rgpd/requisitions",
        &d1.token,
        json!({"reference": "PV-2026-12", "autorite": "Tribunal judiciaire", "recue_le": jour, "eleve_id": garde,
               "piece": {"nom": "requisition.pdf", "contenu_base64": PDF}}),
    )
    .await;
    assert_eq!(v[0]["libelle"], "Zweig Ancien");

    let page = poste(&app, "/rgpd/conservation/mise-a-jour", &d1.token, json!({})).await;
    let dossier = page["categories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["code"] == "scol.dossier")
        .unwrap()
        .clone();
    assert_eq!(dossier["regle_validee"], true);
    assert_eq!(
        dossier["a_traiter"], 3,
        "le dossier protégé n'est pas compté : {dossier}"
    );
    assert!(
        !page.to_string().contains("Zola"),
        "la vue d'ensemble ne nomme personne"
    );

    let lot = poste(
        &app,
        "/rgpd/conservation/lots",
        &d1.token,
        json!({"categorie": "scol.dossier"}),
    )
    .await;
    let base = format!("/rgpd/conservation/lots/{}", lot["id"].as_str().unwrap());
    assert_eq!(
        (
            lot["objets"].as_i64(),
            lot["validations_requises"].as_i64(),
            &lot["sort"]
        ),
        (Some(3), Some(2), &json!("versement"))
    );

    // Aucun raccourci : ni validation avant relecture, ni exécution avant validation, ni mauvais mot de passe.
    let oui = json!({"confirmation": LABO_PASSWORD});
    let (st, _) = appel(
        &app,
        "POST",
        &format!("{base}/validation"),
        Some(&d1.token),
        Some(oui.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let e = poste(&app, &format!("{base}/echantillon"), &d1.token, json!({})).await;
    assert_eq!(e["total"], 3);
    let l = poste(
        &app,
        &format!("{base}/tri"),
        &d1.token,
        json!({"critere": "initiale", "pas": null, "initiales": "a"}),
    )
    .await;
    assert_eq!(l["objets_a_verser"], 1);
    let (st, _) = appel(
        &app,
        "POST",
        &format!("{base}/validation"),
        Some(&d1.token),
        Some(json!({"confirmation": "faux"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    poste(&app, &format!("{base}/validation"), &d1.token, oui.clone()).await;
    let (st, _) = appel(
        &app,
        "POST",
        &format!("{base}/validation"),
        Some(&d1.token),
        Some(oui.clone()),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::CONFLICT,
        "la même personne ne valide pas deux fois"
    );
    let (st, _) = appel(
        &app,
        "POST",
        &format!("{base}/tri"),
        Some(&d1.token),
        Some(json!({"critere": "aucun", "pas": null, "initiales": null})),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::CONFLICT,
        "le choix est fixé dès la première validation"
    );
    let l = poste(&app, &format!("{base}/validation"), &d2.token, oui.clone()).await;
    assert_eq!(l["etat"], "a_viser");
    let l = poste(
        &app,
        &format!("{base}/visa"),
        &d1.token,
        json!({"reference": "AD-2026-41", "date": jour, "service": "Archives départementales",
               "piece": {"nom": "visa.pdf", "contenu_base64": PDF}}),
    )
    .await;
    assert_eq!(l["etat"], "vise");
    assert!(l["blocage"].is_string(), "l'accusé des archives manque");
    let (st, _) = appel(
        &app,
        "POST",
        &format!("{base}/execution"),
        Some(&d1.token),
        Some(oui.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    // Versement : un paquet au format des archives publiques, puis transmission et accusé.
    let a = poste(
        &app,
        "/rgpd/archives",
        &d1.token,
        json!({"lot_id": lot["id"], "annee_id": null, "service": "Archives départementales"}),
    )
    .await;
    assert_eq!(a["objets"], 1);
    let va = format!("/rgpd/archives/{}", a["id"].as_str().unwrap());
    let (st, zip) = telecharger(&app, &format!("{va}/paquet.zip"), &d1.token).await;
    assert_eq!((st, &zip[..2]), (StatusCode::OK, &b"PK"[..]));
    let texte = String::from_utf8_lossy(&zip);
    assert!(texte.contains("manifest.xml") && texte.contains("content/d00000-fiche.pdf"));
    assert_eq!(
        telecharger(&app, &format!("{va}/paquet.zip"), &cast.prof.token)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let (st, _) = appel(
        &app,
        "POST",
        &format!("{va}/accuse"),
        Some(&d1.token),
        Some(json!({"reference": "AR-7", "le": jour, "piece": null})),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::CONFLICT,
        "pas d'accusé avant la transmission"
    );
    poste(
        &app,
        &format!("{va}/transmission"),
        &d1.token,
        json!({"le": jour}),
    )
    .await;
    poste(
        &app,
        &format!("{va}/accuse"),
        &d1.token,
        json!({"reference": "AR-7", "le": jour, "piece": {"nom": "ar.pdf", "contenu_base64": PDF}}),
    )
    .await;

    // Accepté par les archives : la copie nominative est retirée d'ici, le bordereau reste.
    assert_eq!(
        telecharger(&app, &format!("{va}/paquet.zip"), &d1.token)
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        telecharger(&app, &format!("{va}/bordereau.pdf"), &d1.token)
            .await
            .0,
        StatusCode::OK
    );
    let (en_attente, traces): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM cons_fichier_a_retirer f JOIN arc_versement v ON v.paquet_cle_objet = f.cle_objet
                  WHERE v.id = $1 AND f.retire_le IS NULL),
                (SELECT count(*) FROM ent_journal_modif WHERE eleve_id = $2 AND domaine = 'consultation'
                    AND action IN ('versement_prepare', 'versement_telecharge', 'conservation_echantillon'))",
    )
    .bind(Uuid::parse_str(a["id"].as_str().unwrap()).unwrap())
    .bind(verse)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(en_attente, 0, "le paquet a quitté le stockage");
    assert_eq!(
        traces, 3,
        "relecture, préparation, téléchargement : au nom de l'élève"
    );

    let l = poste(&app, &format!("{base}/execution"), &d2.token, oui).await;
    assert_eq!(l["etat"], "execute", "{l}");
    assert_eq!(
        (
            &l["resultat"]["verses"],
            &l["resultat"]["anonymises"],
            &l["resultat"]["refuses"]
        ),
        (&json!(1), &json!(2), &json!(0)),
        "{l}"
    );

    // Il ne reste ni nom, ni contact, ni document ; le dossier protégé est intact.
    for e in [verse, efface, complet] {
        let (nom, reste): (String, i64) = sqlx::query_as(
            "SELECT nom, (SELECT count(*) FROM ent_eleve_lien WHERE eleve_id = $1) + (SELECT count(*) FROM ent_eleve_coordonnee WHERE eleve_id = $1)
                       + (SELECT count(*) FROM ent_eleve_document WHERE eleve_id = $1)
                       + (SELECT count(*) FROM ent_journal_modif WHERE eleve_id = $1 AND payload <> '{}'::jsonb)
               FROM ent_eleve WHERE id = $1",
        )
        .bind(e)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((nom.as_str(), reste), ("Ancien élève", 0));
    }
    let nom: String = sqlx::query_scalar("SELECT nom FROM ent_eleve WHERE id = $1")
        .bind(garde)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(nom, "Zweig");

    // R-RG22 : le registre est copié hors de la base ; elle a tout appliqué, il n'y a rien à refaire. Le retour d'une vraie
    // sauvegarde est joué par `restauration_effacements`.
    let rejeu = state
        .ent
        .conservation_rejouer_registre(etab, false)
        .await
        .unwrap();
    assert_eq!(rejeu, Default::default());

    // Les preuves : bordereau et certificat, sans aucun nom.
    for f in ["bordereau.pdf", "certificat.pdf"] {
        let (st, o) = telecharger(&app, &format!("{base}/{f}"), &d1.token).await;
        assert_eq!((st, &o[..4]), (StatusCode::OK, &b"%PDF"[..]), "{f}");
    }
    let (st, o) = telecharger(&app, &format!("{base}/bordereau.csv"), &d1.token).await;
    let csv = String::from_utf8(o).unwrap();
    assert!(
        st == StatusCode::OK && csv.contains("AD-2026-41") && !csv.contains("Zola"),
        "{csv}"
    );

    // Un versement accepté est figé ; hors d'un lot, les gardes de la base tiennent toujours.
    assert!(
        sqlx::query("DELETE FROM arc_versement WHERE lot_id = $1::uuid")
            .bind(lot["id"].as_str().unwrap())
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_journal_modif SET libelle = 'x' WHERE eleve_id = $1")
            .bind(garde)
            .execute(&pool)
            .await
            .is_err()
            || sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM ent_journal_modif WHERE eleve_id = $1"
            )
            .bind(garde)
            .fetch_one(&pool)
            .await
            .unwrap()
                == 0
    );
}

#[tokio::test]
async fn l26_http_gel_registre_annuel_et_cloisonnement() {
    let Some(url) = url_locale() else {
        eprintln!("skip L26 HTTP: ENT_DATABASE_URL");
        return;
    };
    let ent = PgEnt::connect(&url).await.unwrap();
    ent.migrate().await.unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let state = AppState::nouveau(ent);
    let cast = state.ent.seed_labo_cast().await.expect("cast");
    let autre = state
        .ent
        .seed_labo_cast()
        .await
        .expect("autre établissement");
    let app = app(state.clone());
    let etab = cast.etablissement_id;
    let dir = &cast.direction.token;
    let revue = (state.ent.aujourdhui_etablissement(etab).await.unwrap() + chrono::Days::new(120))
        .to_string();
    let corps = |e: Uuid| json!({"eleve_id": e, "motif": "contentieux", "note": "recours", "revue_le": revue});
    let v = poste(
        &app,
        "/rgpd/conservation/gels",
        dir,
        corps(cast.eleve_lea_id),
    )
    .await;
    let gel = v
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["motif"] == "contentieux")
        .unwrap()
        .clone();
    assert_eq!(gel["levable"], true);
    if autre.etablissement_id != etab {
        let (st, _) = appel(
            &app,
            "POST",
            "/rgpd/conservation/gels",
            Some(dir),
            Some(corps(autre.eleve_lea_id)),
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND, "élève d'un autre établissement");
        let uri = format!(
            "/rgpd/conservation/gels/{}/levee",
            gel["id"].as_str().unwrap()
        );
        let (st, _) = appel(
            &app,
            "POST",
            &uri,
            Some(&autre.direction.token),
            Some(json!({"motif": "litige clos"})),
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);
    }
    let v = poste(
        &app,
        &format!(
            "/rgpd/conservation/gels/{}/levee",
            gel["id"].as_str().unwrap()
        ),
        dir,
        json!({"motif": "litige clos"}),
    )
    .await;
    assert!(v
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["id"] == gel["id"] && g["leve_motif"] == "litige clos"));

    // Registre d'une année close.
    let annee = Uuid::new_v4();
    exec(&pool, "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante)
                      VALUES ($1, $2, '1998-1999', '1998-09-01', '1999-07-04', false)", &[annee, etab]).await;
    let e = nouvel_eleve(&pool, etab, "=Registre").await;
    let sco: Uuid =
        sqlx::query_scalar("SELECT id FROM ent_eleve_scolarisation WHERE eleve_id = $1")
            .bind(e)
            .fetch_one(&pool)
            .await
            .unwrap();
    exec(&pool, "INSERT INTO ent_eleve_inscription (id, etablissement_id, eleve_id, scolarisation_id, annee_id, etat, date_debut, source)
                      VALUES (gen_random_uuid(), $1, $2, $3, $4, 'terminee', '1998-09-01', 'reprise')", &[etab, e, sco, annee]).await;
    let v = poste(
        &app,
        "/rgpd/archives",
        dir,
        json!({"lot_id": null, "annee_id": annee, "service": "Archives départementales"}),
    )
    .await;
    let (st, zip) = telecharger(
        &app,
        &format!("/rgpd/archives/{}/paquet.zip", v["id"].as_str().unwrap()),
        dir,
    )
    .await;
    assert!(st == StatusCode::OK && String::from_utf8_lossy(&zip).contains("content/registre.csv"));
    let (st, _) = appel(
        &app,
        "POST",
        "/rgpd/archives",
        Some(dir),
        Some(json!({"lot_id": null, "annee_id": annee, "service": "Archives départementales"})),
    )
    .await;
    assert_eq!(
        st,
        StatusCode::CONFLICT,
        "une année ne se verse pas deux fois"
    );
    let v = poste(
        &app,
        &format!("/rgpd/archives/{}/annulation", v["id"].as_str().unwrap()),
        dir,
        json!({"motif": "mauvais service"}),
    )
    .await;
    assert_eq!(v["etat"], "annule");
}
