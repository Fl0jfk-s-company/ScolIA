//! Socle 42, lot V8a (suite, migration 7411) : premier degré (taux, délais, IEN) et note d'organisation DSDEN.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//! Aucun test ne lit l'horloge directement : les dates de départ sont posées relativement au jour métier de Paris.

use crate::tests_voyages_v0a::{personne_de, Cadre};
use crate::voyages_premier_degre_repo::{
    exiger_a_l_autorisation, exiger_encadrement, IenSaisie, Reglage, TransmissionDsdenSaisie,
};
use crate::voyages_repo::{charger_avec_acces, tx};
use chrono::{Duration, TimeZone, Utc};
use ent_auth::Role;
use uuid::Uuid;

async fn profil(c: &Cadre, degres: &[&str]) {
    sqlx::query(
        "INSERT INTO ent_etablissement_profil (etablissement_id, nom_officiel, secteur, degres)
         VALUES ($1, 'École de test', 'public', $2)
         ON CONFLICT (etablissement_id) DO UPDATE SET degres = EXCLUDED.degres",
    )
    .bind(c.etab)
    .bind(degres.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
}

async fn niveau_classe(c: &Cadre, niveau: &str) {
    sqlx::query("UPDATE ent_classe SET niveau = $2 WHERE id = $1")
        .bind(c.classe)
        .bind(niveau)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
}

/// Départ dans `jours` jours (jour de Paris), de 10 h à 16 h UTC (même jour civil à Paris).
async fn depart(c: &Cadre, sortie: Uuid, jours: i64) {
    let j = domain_eleve::horloge::jour_paris() + Duration::days(jours);
    let debut = Utc.from_utc_datetime(&j.and_hms_opt(10, 0, 0).unwrap());
    sqlx::query("UPDATE ent_sortie SET debut = $2, fin = $3 WHERE id = $1")
        .bind(sortie)
        .bind(debut)
        .bind(debut + Duration::hours(6))
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
}

async fn participants(c: &Cadre, sortie: Uuid) {
    sqlx::query(
        "INSERT INTO ent_sortie_participant (id, etablissement_id, sortie_id, eleve_id, etat)
         SELECT gen_random_uuid(), $1, $2, e, 'inscrit' FROM unnest($3::uuid[]) e
         ON CONFLICT (sortie_id, eleve_id) DO UPDATE SET etat = 'inscrit'",
    )
    .bind(c.etab)
    .bind(sortie)
    .bind(&c.eleves)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
}

async fn adultes(c: &Cadre, sortie: Uuid, comptes: &[(Uuid, &str)]) {
    sqlx::query("DELETE FROM ent_sortie_encadrant WHERE sortie_id = $1")
        .bind(sortie)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    for (user, role) in comptes {
        let personne = personne_de(&c.ent, c.etab, *user).await;
        sqlx::query("INSERT INTO ent_sortie_encadrant (id, etablissement_id, sortie_id, personne_id, role) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(c.etab)
            .bind(sortie)
            .bind(personne)
            .bind(*role)
            .execute(c.ent.pool_verif())
            .await
            .unwrap();
    }
}

async fn etat(c: &Cadre, sortie: Uuid, etat: &str) {
    sqlx::query("UPDATE ent_sortie SET etat = $2 WHERE id = $1")
        .bind(sortie)
        .bind(etat)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
}

async fn garde_encadrement(c: &Cadre, sortie: Uuid) -> bool {
    let dir = c.a(c.dir, Role::Direction);
    let mut t = tx(&c.ent, &dir).await.unwrap();
    let (s, _) = charger_avec_acces(&c.ent, &mut t, &dir, sortie, false)
        .await
        .unwrap();
    let ok = exiger_encadrement(&mut t, &dir, &s).await.is_ok();
    if ok {
        t.commit().await.unwrap();
    }
    ok
}

async fn garde_autorisation(c: &Cadre, sortie: Uuid) -> bool {
    let dir = c.a(c.dir, Role::Direction);
    let mut t = tx(&c.ent, &dir).await.unwrap();
    let (s, _) = charger_avec_acces(&c.ent, &mut t, &dir, sortie, false)
        .await
        .unwrap();
    let ok = exiger_a_l_autorisation(&mut t, &dir, &s).await.is_ok();
    if ok {
        t.commit().await.unwrap();
    }
    ok
}

async fn nb_journal(c: &Cadre, sortie: Uuid, action: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_sortie_journal WHERE etablissement_id = $1 AND sortie_id = $2 AND action = $3")
        .bind(c.etab)
        .bind(sortie)
        .bind(action)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap()
}

async fn regler(c: &Cadre, application: &str, taux: bool, delai: bool, ien: bool) {
    c.ent
        .voyage_premier_degre_reglage_ecrire(
            &c.a(c.dir, Role::Direction),
            Reglage {
                application: application.into(),
                taux_bloquant: taux,
                delai_bloquant: delai,
                ien_reponse_bloquante: ien,
            },
        )
        .await
        .unwrap();
}

/// Taux : bloquant par défaut, avertissement (journalisé) si l'établissement le décide, sans effet hors premier degré.
#[tokio::test]
async fn taux_d_encadrement_bloquant_ou_avertissement() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let sortie = c.creer("Musée", "sans_nuitee").await;
    participants(&c, sortie.id).await;
    niveau_classe(&c, "CE2").await;
    adultes(&c, sortie.id, &[(c.prof, "responsable")]).await;
    // Sans profil d'établissement : aucune règle.
    assert!(garde_encadrement(&c, sortie.id).await, "sans profil");
    // Second degré seul : aucune règle.
    profil(&c, &["second"]).await;
    assert!(garde_encadrement(&c, sortie.id).await, "second degré");
    // Premier degré : 3 élèves de CE2 exigent 2 adultes.
    profil(&c, &["premier"]).await;
    assert!(!garde_encadrement(&c, sortie.id).await, "un seul adulte");
    adultes(
        &c,
        sortie.id,
        &[(c.prof, "responsable"), (c.prof2, "non_compte")],
    )
    .await;
    assert!(
        !garde_encadrement(&c, sortie.id).await,
        "un adulte non compté ne compte pas"
    );
    adultes(
        &c,
        sortie.id,
        &[(c.prof, "responsable"), (c.prof2, "encadrant")],
    )
    .await;
    assert!(garde_encadrement(&c, sortie.id).await, "deux adultes");
    // Avertissement : le réglage rend la règle non bloquante, la trace reste au journal (sans nom).
    adultes(&c, sortie.id, &[(c.prof, "responsable")]).await;
    assert!(!garde_encadrement(&c, sortie.id).await);
    regler(&c, "auto", false, true, true).await;
    assert!(garde_encadrement(&c, sortie.id).await, "avertissement");
    assert_eq!(
        nb_journal(&c, sortie.id, "premier_degre_avertissement").await,
        1
    );
    // Correction manuelle : « non » écarte la règle, « oui » l'impose même sans profil premier degré.
    regler(&c, "non", true, true, true).await;
    assert!(garde_encadrement(&c, sortie.id).await);
    profil(&c, &["second"]).await;
    regler(&c, "oui", true, true, true).await;
    assert!(!garde_encadrement(&c, sortie.id).await);
    // Niveau inconnu : le taux ne se calcule pas, c'est signalé.
    niveau_classe(&c, "4e").await;
    adultes(
        &c,
        sortie.id,
        &[(c.prof, "responsable"), (c.prof2, "encadrant")],
    )
    .await;
    assert!(!garde_encadrement(&c, sortie.id).await, "niveau inconnu");
}

/// Délai du directeur (sortie sans nuitée) : 3 jours, 15 jours pour un pays frontalier ; en jours calendaires.
#[tokio::test]
async fn delai_d_autorisation_du_directeur() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    profil(&c, &["premier"]).await;
    let sortie = c.creer("Piscine", "sans_nuitee").await;
    depart(&c, sortie.id, 2).await;
    assert!(!garde_autorisation(&c, sortie.id).await, "2 jours");
    depart(&c, sortie.id, 3).await;
    assert!(garde_autorisation(&c, sortie.id).await, "3 jours");
    sqlx::query(
        "UPDATE ent_sortie SET destination = 'frontalier', pays = 'Belgique' WHERE id = $1",
    )
    .bind(sortie.id)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    depart(&c, sortie.id, 14).await;
    assert!(
        !garde_autorisation(&c, sortie.id).await,
        "frontalier à 14 jours"
    );
    depart(&c, sortie.id, 15).await;
    assert!(
        garde_autorisation(&c, sortie.id).await,
        "frontalier à 15 jours"
    );
    // Avertissement : plus de blocage, une trace au journal.
    depart(&c, sortie.id, 5).await;
    assert!(!garde_autorisation(&c, sortie.id).await);
    regler(&c, "auto", true, false, true).await;
    assert!(garde_autorisation(&c, sortie.id).await);
    assert_eq!(
        nb_journal(&c, sortie.id, "premier_degre_avertissement").await,
        1
    );
}

/// Voyage : la réponse de l'IEN est un suivi saisi par la direction (ajout seul) ; réservée à la direction.
#[tokio::test]
async fn suivi_de_l_ien_pour_un_voyage() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    profil(&c, &["premier"]).await;
    let voyage = c.creer("Classe de mer", "voyage").await;
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    depart(&c, voyage.id, 60).await;
    assert!(
        !garde_autorisation(&c, voyage.id).await,
        "pas de réponse de l'IEN"
    );
    let j = domain_eleve::horloge::jour_paris();
    let saisie = |ev: &str, jours: i64| IenSaisie {
        evenement: ev.into(),
        le: j - Duration::days(jours),
        reference: Some("IEN-1".into()),
    };
    assert!(
        c.ent
            .voyage_ien_suivi_ajouter(&prof, voyage.id, saisie("depose", 1))
            .await
            .is_err(),
        "direction seule"
    );
    assert!(
        c.ent
            .voyage_ien_suivi_ajouter(&dir, voyage.id, saisie("depose", -1))
            .await
            .is_err(),
        "pas de date future"
    );
    assert!(c
        .ent
        .voyage_ien_suivi_ajouter(&dir, voyage.id, saisie("autre", 1))
        .await
        .is_err());
    c.ent
        .voyage_ien_suivi_ajouter(&dir, voyage.id, saisie("depose", 3))
        .await
        .unwrap();
    assert!(
        !garde_autorisation(&c, voyage.id).await,
        "déposé mais sans réponse"
    );
    c.ent
        .voyage_ien_suivi_ajouter(&dir, voyage.id, saisie("reponse_defavorable", 2))
        .await
        .unwrap();
    assert!(
        !garde_autorisation(&c, voyage.id).await,
        "réponse défavorable"
    );
    let h = c
        .ent
        .voyage_ien_suivi_ajouter(&dir, voyage.id, saisie("reponse_favorable", 1))
        .await
        .unwrap();
    assert_eq!(h.len(), 3);
    assert!(
        garde_autorisation(&c, voyage.id).await,
        "la réponse la plus récente fait foi"
    );
    let e = c
        .ent
        .voyage_premier_degre_etat(&dir, voyage.id)
        .await
        .unwrap();
    assert!(
        e.applicable
            && e.ien.is_some()
            && e.delai_directeur.is_none()
            && e.ien_historique.len() == 3
    );
    let r = sqlx::query("DELETE FROM ent_sortie_ien_suivi WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    // Réglage « avertissement » : sans réponse, l'autorisation passe.
    let autre = c.creer("Classe verte", "voyage").await;
    depart(&c, autre.id, 60).await;
    assert!(!garde_autorisation(&c, autre.id).await);
    regler(&c, "auto", true, true, false).await;
    assert!(garde_autorisation(&c, autre.id).await);
}

/// Réglage : réservé à la direction, valeurs fermées.
#[tokio::test]
async fn reglage_droits_et_valeurs() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let defaut = c
        .ent
        .voyage_premier_degre_reglage_lire(&c.a(c.dir, Role::Direction))
        .await
        .unwrap();
    assert!(
        defaut.application == "auto"
            && defaut.taux_bloquant
            && defaut.delai_bloquant
            && defaut.ien_reponse_bloquante
    );
    assert!(c
        .ent
        .voyage_premier_degre_reglage_lire(&prof)
        .await
        .is_err());
    let r = Reglage {
        application: "oui".into(),
        taux_bloquant: true,
        delai_bloquant: true,
        ien_reponse_bloquante: true,
    };
    assert!(c
        .ent
        .voyage_premier_degre_reglage_ecrire(&prof, r.clone())
        .await
        .is_err());
    let faux = Reglage {
        application: "peut-etre".into(),
        ..r
    };
    assert!(c
        .ent
        .voyage_premier_degre_reglage_ecrire(&c.a(c.dir, Role::Direction), faux)
        .await
        .is_err());
}

/// Note d'organisation : direction seule, journalisée sans nom, non conservée ; transmission tracée par un geste humain.
#[tokio::test]
async fn note_d_organisation_dsden() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let voyage = c.creer("Séjour à Annecy", "voyage").await;
    participants(&c, voyage.id).await;
    adultes(
        &c,
        voyage.id,
        &[(c.prof, "responsable"), (c.prof2, "encadrant")],
    )
    .await;
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    // Trop tôt : le dossier n'est pas prêt à autoriser.
    assert!(c
        .ent
        .voyage_note_organisation(&dir, voyage.id)
        .await
        .is_err());
    etat(&c, voyage.id, "ouverte").await;
    assert!(
        c.ent
            .voyage_note_organisation(&prof, voyage.id)
            .await
            .is_err(),
        "direction seule"
    );
    let documents_avant: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_sortie_document WHERE sortie_id = $1")
            .bind(voyage.id)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    let (nom, pdf) = c
        .ent
        .voyage_note_organisation(&dir, voyage.id)
        .await
        .unwrap();
    assert!(nom.ends_with(".pdf") && pdf.starts_with(b"%PDF"));
    let (_, pdf2) = c
        .ent
        .voyage_note_organisation(&dir, voyage.id)
        .await
        .unwrap();
    assert_eq!(pdf, pdf2, "régénérable à l'identique");
    let documents_apres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_sortie_document WHERE sortie_id = $1")
            .bind(voyage.id)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(
        documents_avant, documents_apres,
        "le document n'est pas conservé"
    );
    assert_eq!(
        nb_journal(&c, voyage.id, "note_organisation_generee").await,
        2
    );
    let traces: Vec<Option<String>> = sqlx::query_scalar("SELECT apres FROM ent_sortie_journal WHERE sortie_id = $1 AND action = 'note_organisation_generee'")
        .bind(voyage.id)
        .fetch_all(c.ent.pool_verif())
        .await
        .unwrap();
    assert!(
        traces
            .iter()
            .flatten()
            .all(|t| !t.contains("Alpha") && !t.contains("Bravo") && !t.contains("Prénom")),
        "aucun nom au journal"
    );
    // Transmission : geste humain, daté, ajout seul, direction seule.
    let j = domain_eleve::horloge::jour_paris();
    let saisie = |n: i64| TransmissionDsdenSaisie {
        transmise_le: j - Duration::days(n),
        reference: Some("DSDEN-7".into()),
    };
    assert!(c
        .ent
        .voyage_dsden_transmission_poser(&prof, voyage.id, saisie(0))
        .await
        .is_err());
    assert!(
        c.ent
            .voyage_dsden_transmission_poser(&dir, voyage.id, saisie(-1))
            .await
            .is_err(),
        "pas de date future"
    );
    let h = c
        .ent
        .voyage_dsden_transmission_poser(&dir, voyage.id, saisie(1))
        .await
        .unwrap();
    assert_eq!(h.len(), 1);
    let e = c
        .ent
        .voyage_premier_degre_etat(&dir, voyage.id)
        .await
        .unwrap();
    assert_eq!(e.transmissions_dsden.len(), 1);
    let r = sqlx::query("DELETE FROM ent_sortie_dsden_transmission WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    // Un parent n'y accède pas.
    assert!(c
        .ent
        .voyage_note_organisation(&c.a(c.parent, Role::Parent), voyage.id)
        .await
        .is_err());
}
