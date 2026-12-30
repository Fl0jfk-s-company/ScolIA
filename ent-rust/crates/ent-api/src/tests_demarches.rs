//! Libre-service des familles, réémission, annulation et circuit de signature, bout en bout sur les routes.

use super::*;
use crate::tests_l3::{appel, etat, inscrire};
use axum::http::StatusCode;
use domain_eleve::CreateEleve;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn libre_service_reemission_annulation_et_signature() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let pool = sqlx::PgPool::connect(&crate::tests_l3::url_locale().expect("ENT_DATABASE_URL"))
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'Collège Test') ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(format!("demarches-{}", etab.simple()))
        .execute(&pool)
        .await
        .unwrap();
    let dir = inscrire(&app, etab, "direction").await;
    let famille = inscrire(&app, etab, "parent").await;
    let autre = inscrire(&app, etab, "parent").await;
    let jour = domain_eleve::horloge::jour_paris();
    let eleve = ent
        .create_eleve(CreateEleve {
            etablissement_id: etab,
            nom: format!("Demarche{}", Uuid::new_v4().simple()),
            prenom: "Lou".into(),
            ine: None,
            sexe: None,
            date_naissance: chrono::NaiveDate::from_ymd_opt(2013, 3, 14),
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(jour - chrono::Duration::days(100)),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, user_id) VALUES ($1, $2, 'Demarche', 'Camille', $3)")
        .bind(personne)
        .bind(etab)
        .bind(famille.id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, user_id) VALUES (gen_random_uuid(), $1, $2, $3, 'mere', $4)")
        .bind(etab)
        .bind(eleve)
        .bind(personne)
        .bind(famille.id)
        .execute(&pool)
        .await
        .unwrap();

    // Aîné majeur, même mère : elle ne demande rien pour lui (ses documents lui sont adressés).
    let aine = ent
        .create_eleve(CreateEleve {
            etablissement_id: etab,
            nom: format!("Majeur{}", Uuid::new_v4().simple()),
            prenom: "Sam".into(),
            ine: None,
            sexe: None,
            date_naissance: Some(jour - chrono::Duration::days(19 * 366)),
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(jour - chrono::Duration::days(100)),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, user_id) VALUES (gen_random_uuid(), $1, $2, $3, 'mere', $4)")
        .bind(etab)
        .bind(aine)
        .bind(personne)
        .bind(famille.id)
        .execute(&pool)
        .await
        .unwrap();

    // Sans session : refus.
    let (st, _) = appel(&app, "GET", "/documents/libre-service", None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    // La mère voit son enfant ; un autre parent ne voit rien.
    let (st, b) = appel(
        &app,
        "GET",
        "/documents/libre-service",
        Some(&famille.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["enfants"][0]["eleve_id"], eleve.to_string());
    assert_eq!(b["enfants"].as_array().unwrap().len(), 1, "{b}");
    assert_eq!(b["natures"].as_array().unwrap().len(), 3);
    let (_, b) = appel(
        &app,
        "GET",
        "/documents/libre-service",
        Some(&autre.jeton),
        None,
    )
    .await;
    assert!(b["enfants"].as_array().unwrap().is_empty(), "{b}");

    let (st, _) = appel(
        &app,
        "POST",
        "/documents/libre-service",
        Some(&famille.jeton),
        Some(json!({"nature_code": "eleve.certificat_scolarite", "eleve_id": aine})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN, "enfant majeur");
    let demande = json!({"nature_code": "eleve.certificat_scolarite", "eleve_id": eleve});
    let (st, _) = appel(
        &app,
        "POST",
        "/documents/libre-service",
        Some(&autre.jeton),
        Some(demande.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/libre-service",
        Some(&famille.jeton),
        Some(demande.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let doc = b["document_id"].as_str().unwrap().to_string();
    let (_, b) = appel(
        &app,
        "POST",
        "/documents/libre-service",
        Some(&famille.jeton),
        Some(demande.clone()),
    )
    .await;
    assert_eq!(b["document_id"], doc, "même jour, même document");
    let (_, b) = appel(&app, "GET", "/documents/coffre", Some(&famille.jeton), None).await;
    assert_eq!(b.as_array().unwrap().len(), 1, "{b}");

    // La famille n'a pas ouvert : l'établissement relance, une seule fois tous les trois jours.
    let relance = json!({"famille": "eleve."});
    let (st, _) = appel(
        &app,
        "POST",
        "/documents/non-ouverts/relance",
        Some(&famille.jeton),
        Some(relance.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/non-ouverts/relance",
        Some(&dir.jeton),
        Some(relance.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["relances"], 1, "{b}");
    let (_, b) = appel(
        &app,
        "POST",
        "/documents/non-ouverts/relance",
        Some(&dir.jeton),
        Some(relance),
    )
    .await;
    assert_eq!(
        (b["relances"].clone(), b["deja_relances"].clone()),
        (json!(0), json!(1)),
        "{b}"
    );

    // L'établissement ferme ce libre-service : réponse claire, la nature disparaît de l'offre.
    let reglage = json!({"nature_code": "eleve.certificat_scolarite", "actif": false});
    let (st, _) = appel(
        &app,
        "PUT",
        "/documents/libre-service/reglages",
        Some(&famille.jeton),
        Some(reglage.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = appel(
        &app,
        "PUT",
        "/documents/libre-service/reglages",
        Some(&dir.jeton),
        Some(reglage),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (st, _) = appel(
        &app,
        "POST",
        "/documents/libre-service",
        Some(&famille.jeton),
        Some(demande),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    let (_, b) = appel(
        &app,
        "GET",
        "/documents/libre-service",
        Some(&famille.jeton),
        None,
    )
    .await;
    assert_eq!(b["natures"].as_array().unwrap().len(), 2, "{b}");

    // Réémission et annulation : réservées au personnel.
    let motif = json!({"motif": "classe corrigée au dossier"});
    let uri = format!("/documents/{doc}/reemission");
    let (st, _) = appel(
        &app,
        "POST",
        &uri,
        Some(&famille.jeton),
        Some(motif.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(&app, "POST", &uri, Some(&dir.jeton), Some(motif.clone())).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["document_id"], doc);

    // Circuit de signature sur une attestation d'inscription.
    let (st, b) = appel(
        &app,
        "POST",
        &format!("/documents/attestations-inscription/{eleve}"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let attestation = b["document_id"].as_str().unwrap().to_string();
    let lancer = json!({"titulaires": true});
    let uri = format!("/documents/{attestation}/circuits");
    let (st, _) = appel(
        &app,
        "POST",
        &uri,
        Some(&famille.jeton),
        Some(lancer.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(&app, "POST", &uri, Some(&dir.jeton), Some(lancer)).await;
    assert_eq!(st, StatusCode::CREATED, "{b}");
    let circuit = b["circuit_id"].as_str().unwrap().to_string();

    let (st, b) = appel(
        &app,
        "GET",
        "/signatures/a-signer",
        Some(&famille.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let signataire = b[0]["signataire_id"].as_str().unwrap().to_string();
    let (_, b) = appel(
        &app,
        "GET",
        "/signatures/a-signer",
        Some(&autre.jeton),
        None,
    )
    .await;
    assert!(b.as_array().unwrap().is_empty());
    let (_, b) = appel(
        &app,
        "GET",
        "/signatures/parapheur",
        Some(&famille.jeton),
        None,
    )
    .await;
    assert!(b.as_array().unwrap().is_empty());

    let version = format!("/signatures/signataires/{signataire}/document");
    let (st, _) = appel(&app, "GET", &version, Some(&autre.jeton), None).await;
    assert_ne!(st, StatusCode::OK);
    let (st, _) = appel(&app, "GET", &version, Some(&famille.jeton), None).await;
    assert_eq!(st, StatusCode::OK);
    let (st, b) = appel(
        &app,
        "GET",
        &format!("/signatures/circuits/{circuit}"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["complet"], false);
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/signatures/signataires/{signataire}/refus"),
        Some(&famille.jeton),
        Some(json!({"motif": "nom mal orthographié"})),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, _) = appel(
        &app,
        "POST",
        &format!("/documents/{doc}/annulation"),
        Some(&dir.jeton),
        Some(motif),
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Attestation d'assiduité (PBA-161) : refusée sans année scolaire en cours, délivrée ensuite.
    let assiduite = json!({"nature_code": "assiduite.attestation", "eleve_id": eleve});
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES (gen_random_uuid(), $1, 'assiduite', $2, $3) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(jour - chrono::Duration::days(60))
        .bind(jour + chrono::Duration::days(60))
        .execute(&pool)
        .await
        .unwrap();
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/libre-service",
        Some(&famille.jeton),
        Some(assiduite),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
}

#[tokio::test]
async fn envoi_par_lot_apercu_emission_et_plis() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let pool = sqlx::PgPool::connect(&crate::tests_l3::url_locale().expect("ENT_DATABASE_URL"))
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'Collège Test') ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(format!("lots-{}", etab.simple()))
        .execute(&pool)
        .await
        .unwrap();
    let dir = inscrire(&app, etab, "direction").await;
    let famille = inscrire(&app, etab, "parent").await;
    let jour = domain_eleve::horloge::jour_paris();
    let classe = format!("5e{}", &etab.simple().to_string()[..6]);
    let mut eleves = Vec::new();
    // Deux élèves complets et un sans date de naissance (écarté à l'aperçu).
    for (prenom, naissance) in [
        ("Lou", chrono::NaiveDate::from_ymd_opt(2013, 3, 14)),
        ("Noa", chrono::NaiveDate::from_ymd_opt(2013, 6, 2)),
        ("Sam", None),
    ] {
        let id = ent
            .create_eleve(CreateEleve {
                etablissement_id: etab,
                nom: format!("Lot{}", Uuid::new_v4().simple()),
                prenom: prenom.into(),
                ine: None,
                sexe: None,
                date_naissance: naissance,
                numero_badge: None,
                redoublant: false,
                classe: Some(classe.clone()),
                regime: None,
                mef: None,
                site: None,
                date_entree: Some(jour - chrono::Duration::days(100)),
                date_sortie: None,
                motif_sortie: None,
                actor_user_id: None,
            })
            .await
            .unwrap()
            .id;
        eleves.push(id);
    }
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, adresse) VALUES ($1, $2, 'Lot', 'Camille', '3 rue des Lilas, 75001 Paris')")
        .bind(personne)
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    for e in &eleves {
        sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien) VALUES (gen_random_uuid(), $1, $2, $3, 'mere')")
            .bind(etab)
            .bind(e)
            .bind(personne)
            .execute(&pool)
            .await
            .unwrap();
    }

    let demande = json!({"nature_code": "eleve.certificat_scolarite", "classe": classe});
    let (st, _) = appel(
        &app,
        "POST",
        "/documents/lots/apercu",
        Some(&famille.jeton),
        Some(demande.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/lots/apercu",
        Some(&dir.jeton),
        Some(demande.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(b["prets"].as_array().unwrap().len(), 2, "{b}");
    assert_eq!(b["ecartes"].as_array().unwrap().len(), 1, "{b}");

    let (st, b) = appel(
        &app,
        "POST",
        "/documents/lots",
        Some(&dir.jeton),
        Some(demande),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let lot = b["id"].as_str().unwrap().to_string();
    let (st, b) = appel(
        &app,
        "POST",
        &format!("/documents/lots/{lot}/traitement"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!(
        (b["emis"].clone(), b["restants"].clone()),
        (json!(2), json!(0)),
        "{b}"
    );
    // Rejouer ne réémet rien.
    let (_, b) = appel(
        &app,
        "POST",
        &format!("/documents/lots/{lot}/traitement"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(b["emis"], 0, "{b}");
    let (_, b) = appel(
        &app,
        "GET",
        &format!("/documents/lots/{lot}"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(b["lot"]["etat"], "termine", "{b}");
    assert_eq!(b["lot"]["emis"], 2, "{b}");

    // Impression : un pli par document et les étiquettes.
    let zip = ent
        .imprimer_envoi_for_actor(
            &ent_db::Acteur {
                etablissement_id: etab,
                user_id: dir.id,
                role: "direction",
            },
            lot.parse().unwrap(),
            true,
        )
        .await
        .unwrap();
    let noms: Vec<String> = ent_db::documents_zip::lire_zip_stored(&zip)
        .unwrap()
        .into_iter()
        .map(|x| x.0)
        .collect();
    assert_eq!(
        noms.iter().filter(|n| n.starts_with("plis/")).count(),
        2,
        "{noms:?}"
    );
    assert!(noms.iter().any(|n| n == "etiquettes.pdf"), "{noms:?}");

    // Le compte qui a préparé un envoi est retiré : plus rien ne part en son nom.
    let parti = inscrire(&app, etab, "direction").await;
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/lots",
        Some(&parti.jeton),
        Some(json!({"nature_code": "eleve.certificat_scolarite", "eleve_ids": [eleves[1]]})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let orphelin = b["id"].as_str().unwrap().to_string();
    sqlx::query("DELETE FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(parti.id)
        .execute(&pool)
        .await
        .unwrap();
    let (_, b) = appel(
        &app,
        "POST",
        &format!("/documents/lots/{orphelin}/traitement"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(
        (b["emis"].clone(), b["ecartes"].clone()),
        (json!(0), json!(1)),
        "{b}"
    );

    // Un envoi programmé attend sa date.
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/lots",
        Some(&dir.jeton),
        Some(
            json!({"nature_code": "eleve.certificat_scolarite", "eleve_ids": [eleves[0]],
                    "programme_le": chrono::Utc::now() + chrono::Duration::days(2)}),
        ),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let plus_tard = b["id"].as_str().unwrap().to_string();
    let (_, b) = appel(
        &app,
        "POST",
        &format!("/documents/lots/{plus_tard}/traitement"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(b["emis"], 0, "{b}");
    let (st, _) = appel(
        &app,
        "POST",
        &format!("/documents/lots/{plus_tard}/annulation"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Une date passée est refusée, pas envoyée aussitôt.
    let (st, _) = appel(
        &app,
        "POST",
        "/documents/lots",
        Some(&dir.jeton),
        Some(
            json!({"nature_code": "eleve.certificat_scolarite", "eleve_ids": [eleves[0]],
                    "programme_le": chrono::Utc::now() - chrono::Duration::days(3)}),
        ),
    )
    .await;
    assert!(st.is_client_error(), "{st}");

    // Le compte qui a préparé l'envoi a été fermé entre-temps : rien ne part en son nom, et le motif est noté.
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/lots",
        Some(&dir.jeton),
        Some(json!({"nature_code": "eleve.certificat_scolarite", "eleve_ids": [eleves[0]]})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let orphelin: Uuid = b["id"].as_str().unwrap().parse().unwrap();
    sqlx::query(
        "UPDATE ent_membership SET etat = 'ferme' WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(dir.id)
    .execute(&pool)
    .await
    .unwrap();
    let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
    let bilan = ent
        .traiter_envoi(etab, orphelin, 25, &moteur.moteur())
        .await
        .unwrap();
    assert_eq!((bilan.emis, bilan.ecartes, bilan.restants), (0, 1, 0));
}

#[tokio::test]
async fn acces_temporaire_filigrane_et_dossier_de_controle() {
    let Some((state, ent)) = etat().await else {
        return;
    };
    let app = app(state);
    let etab = Uuid::new_v4();
    let pool = sqlx::PgPool::connect(&crate::tests_l3::url_locale().expect("ENT_DATABASE_URL"))
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'Collège Test') ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(format!("acces-{}", etab.simple()))
        .execute(&pool)
        .await
        .unwrap();
    let dir = inscrire(&app, etab, "direction").await;
    let invite = inscrire(&app, etab, "parent").await;
    let autre = inscrire(&app, etab, "parent").await;
    let jour = domain_eleve::horloge::jour_paris();
    let eleve = ent
        .create_eleve(CreateEleve {
            etablissement_id: etab,
            nom: format!("Acces{}", Uuid::new_v4().simple()),
            prenom: "Lou".into(),
            ine: None,
            sexe: None,
            date_naissance: chrono::NaiveDate::from_ymd_opt(2013, 3, 14),
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(jour - chrono::Duration::days(100)),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom) VALUES ($1, $2, 'Acces', 'Camille')")
        .bind(personne)
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien) VALUES (gen_random_uuid(), $1, $2, $3, 'mere')")
        .bind(etab)
        .bind(eleve)
        .bind(personne)
        .execute(&pool)
        .await
        .unwrap();
    let (st, b) = appel(
        &app,
        "POST",
        &format!("/documents/certificats-scolarite/{eleve}"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert!(st.is_success(), "{st} {b}");
    let (_, reg) = appel(&app, "GET", "/documents/registre", Some(&dir.jeton), None).await;
    let doc = reg[0]["document_id"].as_str().unwrap().to_string();

    let (email,): (String,) = sqlx::query_as("SELECT email FROM ent_user WHERE id = $1")
        .bind(invite.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let demande = json!({"motif": "controle", "libelle": "Contrôle de rentrée", "emails": [email],
        "documents": [doc], "jusqu_au": chrono::Utc::now() + chrono::Duration::days(3)});
    let (st, _) = appel(
        &app,
        "POST",
        "/documents/acces",
        Some(&autre.jeton),
        Some(demande.clone()),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, b) = appel(
        &app,
        "POST",
        "/documents/acces",
        Some(&dir.jeton),
        Some(demande),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{b}");
    let acces = b["id"].as_str().unwrap().to_string();

    let (_, b) = appel(&app, "GET", "/documents/acces", Some(&invite.jeton), None).await;
    assert_eq!(b[0]["documents"][0]["document_id"], doc, "{b}");
    let (_, b) = appel(&app, "GET", "/documents/acces", Some(&autre.jeton), None).await;
    assert!(b.as_array().unwrap().is_empty(), "{b}");

    let pdf = ent
        .consulter_acces_temporaire_for_actor(
            &ent_db::Acteur {
                etablissement_id: etab,
                user_id: invite.id,
                role: "parent",
            },
            acces.parse().unwrap(),
            doc.parse().unwrap(),
        )
        .await
        .unwrap();
    assert!(pdf.windows(9).any(|w| w == b"/ca 0.3 >"), "filigrane posé");
    let refus = ent
        .consulter_acces_temporaire_for_actor(
            &ent_db::Acteur {
                etablissement_id: etab,
                user_id: autre.id,
                role: "parent",
            },
            acces.parse().unwrap(),
            doc.parse().unwrap(),
        )
        .await;
    assert!(refus.is_err());

    let zip = ent
        .dossier_de_controle_for_actor(
            &ent_db::Acteur {
                etablissement_id: etab,
                user_id: dir.id,
                role: "direction",
            },
            "Contrôle de rentrée",
            &[doc.parse().unwrap()],
        )
        .await
        .unwrap();
    assert_eq!(
        ent_db::documents_zip::lire_zip_stored(&zip).unwrap().len(),
        2
    );

    // Un document annulé disparaît de l'accès : ni proposé ni consultable.
    let (st, b) = appel(
        &app,
        "POST",
        &format!("/documents/{doc}/annulation"),
        Some(&dir.jeton),
        Some(json!({"motif": "erreur de date"})),
    )
    .await;
    assert!(st.is_success(), "{st} {b}");
    let (_, b) = appel(&app, "GET", "/documents/acces", Some(&invite.jeton), None).await;
    assert!(b[0]["documents"].as_array().unwrap().is_empty(), "{b}");

    let (st, _) = appel(
        &app,
        "POST",
        &format!("/documents/acces/{acces}/cloture"),
        Some(&dir.jeton),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let (_, b) = appel(&app, "GET", "/documents/acces", Some(&invite.jeton), None).await;
    assert!(b.as_array().unwrap().is_empty(), "{b}");
}
