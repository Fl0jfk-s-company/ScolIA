//! Socle 42, lot V8a (migration 733) : délibération du CA et délai exécutoire (public, voyage).
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v0a::Cadre;
use crate::voyages_deliberation::{exiger_executoire, DeliberationSaisie};
use crate::voyages_repo::{charger_avec_acces, tx};
use chrono::Duration;
use ent_auth::Role;
use uuid::Uuid;

async fn secteur(c: &Cadre, valeur: &str) {
    sqlx::query(
        "INSERT INTO ent_etablissement_profil (etablissement_id, nom_officiel, secteur) VALUES ($1, 'Établissement de test', $2)
         ON CONFLICT (etablissement_id) DO UPDATE SET secteur = EXCLUDED.secteur",
    )
    .bind(c.etab)
    .bind(valeur)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
}

async fn garde(c: &Cadre, sortie: Uuid) -> bool {
    let dir = c.a(c.dir, Role::Direction);
    let mut t = tx(&c.ent, &dir).await.unwrap();
    let (s, _) = charger_avec_acces(&c.ent, &mut t, &dir, sortie, false)
        .await
        .unwrap();
    exiger_executoire(&mut t, &dir, &s).await.is_ok()
}

fn saisie(decision: &str, delib_jours: i64, transmise_jours: Option<i64>) -> DeliberationSaisie {
    let j = domain_eleve::horloge::jour_paris();
    DeliberationSaisie {
        decision: decision.into(),
        deliberation_le: j - Duration::days(delib_jours),
        reference: Some("CA-2026-07".into()),
        transmise_le: transmise_jours.map(|n| j - Duration::days(n)),
    }
}

/// Public + voyage : la garde exige une délibération favorable, transmise depuis 15 jours ; la plus récente fait foi.
#[tokio::test]
async fn garde_publique_exige_une_deliberation_favorable_et_executoire() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let voyage = c.creer("Rome", "voyage").await;
    let dir = c.a(c.dir, Role::Direction);
    // Sans profil (ou privé) : aucune garde.
    assert!(garde(&c, voyage.id).await, "sans profil");
    secteur(&c, "prive_sous_contrat").await;
    assert!(garde(&c, voyage.id).await, "privé");
    secteur(&c, "public").await;
    assert!(!garde(&c, voyage.id).await, "public sans délibération");
    // Défavorable, puis favorable non transmise, puis transmise depuis 10 jours : toujours refusé.
    c.ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("defavorable", 20, Some(18)))
        .await
        .unwrap();
    assert!(!garde(&c, voyage.id).await);
    c.ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("favorable", 20, None))
        .await
        .unwrap();
    assert!(!garde(&c, voyage.id).await);
    let e = c
        .ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("favorable", 20, Some(10)))
        .await
        .unwrap();
    assert!(!e.executoire && e.circuit_public);
    assert!(!garde(&c, voyage.id).await);
    // Transmise depuis 15 jours : exécutoire.
    let e = c
        .ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("favorable", 20, Some(15)))
        .await
        .unwrap();
    assert!(e.executoire);
    assert!(garde(&c, voyage.id).await);
    // Une délibération plus récente et défavorable reprend la main.
    c.ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("defavorable", 1, Some(0)))
        .await
        .unwrap();
    assert!(!garde(&c, voyage.id).await);
    assert_eq!(
        c.ent
            .voyage_deliberation(&dir, voyage.id)
            .await
            .unwrap()
            .historique
            .len(),
        5
    );
    // Une sortie sans nuitée n'est pas concernée.
    let sortie = c.creer("Musée", "sans_nuitee").await;
    assert!(garde(&c, sortie.id).await);
}

/// Droits, dates et historique : un professeur n'enregistre pas ; pas de date future ni de transmission avant la délibération ;
/// l'historique est en ajout seul.
#[tokio::test]
async fn deliberation_droits_dates_et_ajout_seul() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let voyage = c.creer("Berlin", "voyage").await;
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    assert!(c
        .ent
        .voyage_deliberation_enregistrer(&prof, voyage.id, saisie("favorable", 5, Some(3)))
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("favorable", -2, None))
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("favorable", 5, Some(8)))
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("peut-etre", 5, None))
        .await
        .is_err());
    c.ent
        .voyage_deliberation_enregistrer(&dir, voyage.id, saisie("favorable", 5, Some(3)))
        .await
        .unwrap();
    let r = sqlx::query("DELETE FROM ent_sortie_deliberation WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    let parent = c.a(c.parent, Role::Parent);
    assert!(c.ent.voyage_deliberation(&parent, voyage.id).await.is_err());
}
