//! Courriers et convocations : droits, pré-remplissage et réglage, contre la base locale de test.

use super::*;
use crate::courriers::CibleCourrier;
use chrono::NaiveDate;
use ent_courriers::{composer, modele, Reglage};
use uuid::Uuid;

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("courriers-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(
        &email,
        "MotDePasse-C0-Aa9!",
        Some("Direction Test"),
        etab,
        role,
    )
    .await
    .expect("compte")
    .id
}

async fn eleve(ent: &PgEnt, etab: Uuid, nom: &str, classe: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance)
         VALUES ($1, $2, $3, 'Lou', 'actif', $4, '2013-05-02')",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .bind(classe)
    .execute(ent.pool())
    .await
    .unwrap();
    id
}

async fn parent(ent: &PgEnt, etab: Uuid, eleve: Uuid, nom: &str, adresse: &str) -> Uuid {
    let user = compte(ent, etab, "parent").await;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, civilite, adresse, user_id) VALUES ($1, $2, $3, 'Camille', 'mme', $4, $5)")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .bind(adresse)
        .bind(user)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, lien) VALUES ($1, $2, $3, $4, $5, 'mere')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    id
}

fn cible(eleve: Uuid) -> CibleCourrier {
    CibleCourrier {
        eleve_id: Some(eleve),
        ..CibleCourrier::default()
    }
}

#[tokio::test]
async fn prepare_adresse_le_courrier_au_responsable_et_cloisonne() {
    let Some(ent) = connecter().await else { return };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Martin", "5B").await;
    parent(&ent, a, e, "Martin", "3 rue des Lilas\n75012 Paris").await;
    let m = modele("convocation_entretien_famille").unwrap();

    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &cible(e))
        .await
        .unwrap();
    assert_eq!(p.champs["eleve"], "Lou MARTIN");
    assert_eq!(p.champs["classe"], "5B");
    assert_eq!(
        p.destinataire,
        vec!["Madame Camille MARTIN", "3 rue des Lilas", "75012 Paris"]
    );
    // Seuls les champs du document sortent.
    assert!(!p.champs.contains_key("naissance") && !p.champs.contains_key("responsables"));

    // Ni un autre établissement ni une famille.
    let dir_b = compte(&ent, b, "direction").await;
    assert!(ent
        .courrier_preparer_for_actor(b, dir_b, "direction", m, &cible(e))
        .await
        .is_err());
    let famille = compte(&ent, a, "parent").await;
    assert!(matches!(
        ent.courrier_preparer_for_actor(a, famille, "parent", m, &cible(e))
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn une_adresse_protegee_n_est_jamais_ecrite() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Durand", "4A").await;
    let p1 = parent(&ent, a, e, "Durand", "1 impasse Secrète\n69000 Lyon").await;
    sqlx::query("INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine) VALUES ($1, $2, $3, 'enc:v1:x', 'saisie')")
        .bind(Uuid::new_v4())
        .bind(a)
        .bind(p1)
        .execute(ent.pool())
        .await
        .unwrap();
    for code in ["avis_absence", "fiche_signalement_absenteisme"] {
        let p = ent
            .courrier_preparer_for_actor(a, dir, "direction", modele(code).unwrap(), &cible(e))
            .await
            .unwrap();
        let tout = format!("{p:?}");
        assert!(!tout.contains("Secrète"), "{code} : {tout}");
        assert!(p.destinataires[0].adresse_protegee);
    }
}

#[tokio::test]
async fn absences_et_retards_de_la_periode_remplissent_les_tableaux() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let e = eleve(&ent, a, "Petit", "3C").await;
    sqlx::query("INSERT INTO ent_absence_motif (code, libelle) VALUES ('non_justifiee', 'Non justifiée') ON CONFLICT DO NOTHING")
        .execute(ent.pool())
        .await
        .ok();
    let motif: String =
        sqlx::query_scalar("SELECT code FROM ent_absence_motif ORDER BY code LIMIT 1")
            .fetch_one(ent.pool())
            .await
            .unwrap();
    for (jour, statut) in [
        ("2026-11-03", "a_traiter"),
        ("2026-11-05", "justifiee"),
        ("2026-11-06", "annulee_present"),
    ] {
        sqlx::query("INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif, statut) VALUES ($1, $2, $3, $4::date, $4::date, $5, $6)")
            .bind(Uuid::new_v4())
            .bind(a)
            .bind(e)
            .bind(jour)
            .bind(&motif)
            .bind(statut)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    let mut c = cible(e);
    c.du = NaiveDate::from_ymd_opt(2026, 11, 1);
    c.au = NaiveDate::from_ymd_opt(2026, 11, 30);
    let avis = ent
        .courrier_preparer_for_actor(a, dir, "direction", modele("avis_absence").unwrap(), &c)
        .await
        .unwrap();
    assert_eq!(
        avis.tables["absences"],
        vec![vec!["03/11/2026".to_string(), String::new(), String::new()]]
    );
    let releve = ent
        .courrier_preparer_for_actor(a, dir, "direction", modele("releve_absences").unwrap(), &c)
        .await
        .unwrap();
    assert_eq!(
        releve.tables["absences"].len(),
        2,
        "le « présent finalement » n'apparaît nulle part"
    );
    assert_eq!(releve.champs["periode"], "du 01/11/2026 au 30/11/2026");
}

#[tokio::test]
async fn liste_de_classe_complete_et_composable() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    for n in ["Zola", "Aubert"] {
        eleve(&ent, a, n, "6A").await;
    }
    let m = modele("liste_classe").unwrap();
    let c = CibleCourrier {
        classe: Some("6A".into()),
        ..CibleCourrier::default()
    };
    let p = ent
        .courrier_preparer_for_actor(a, dir, "direction", m, &c)
        .await
        .unwrap();
    assert_eq!(p.champs["effectif"], "2");
    assert_eq!(p.tables["eleves"][0][1], "AUBERT");
    assert_eq!(p.tables["eleves"][0].len(), m.tables[0].colonnes.len());
    let v = ent_courriers::Valeurs {
        champs: p.champs,
        tables: p.tables,
    };
    composer(m, &v, &Reglage::default()).expect("composition");
}

#[tokio::test]
async fn le_reglage_reste_dans_son_etablissement_et_exige_le_droit() {
    let Some(ent) = connecter().await else { return };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let admin = compte(&ent, a, "admin").await;
    let admin_b = compte(&ent, b, "admin").await;
    let prof = compte(&ent, a, "prof").await;
    let m = modele("convocation_entretien_famille").unwrap();
    let r = Reglage {
        corps: None,
        ajout: Some("Parking rue des Écoles.".into()),
    };
    assert!(matches!(
        ent.courrier_regler_for_actor(a, prof, "prof", m, &r).await,
        Err(EntDbError::Forbidden)
    ));
    ent.courrier_regler_for_actor(a, admin, "admin", m, &r)
        .await
        .unwrap();
    let lu = ent
        .courrier_reglage_for_actor(a, admin, "admin", m)
        .await
        .unwrap();
    assert_eq!(lu.ajout.as_deref(), Some("Parking rue des Écoles."));
    let autre = ent
        .courrier_reglage_for_actor(b, admin_b, "admin", m)
        .await
        .unwrap();
    assert!(autre.ajout.is_none());
    // Un texte qui retire une mention obligatoire est refusé.
    let sans = Reglage {
        corps: Some("Venez.".into()),
        ajout: None,
    };
    assert!(ent
        .courrier_regler_for_actor(a, admin, "admin", m, &sans)
        .await
        .is_err());
    // Effacer les deux textes revient au texte fourni.
    ent.courrier_regler_for_actor(a, admin, "admin", m, &Reglage::default())
        .await
        .unwrap();
    assert!(ent
        .courrier_reglage_for_actor(a, admin, "admin", m)
        .await
        .unwrap()
        .ajout
        .is_none());
}
