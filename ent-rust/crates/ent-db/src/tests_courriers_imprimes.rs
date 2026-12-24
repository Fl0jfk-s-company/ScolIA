use super::*;
use uuid::Uuid;

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("imprimes-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(
        &email,
        "MotDePasse-C0-Aa9!",
        Some("Compte Test"),
        etab,
        role,
    )
    .await
    .expect("compte")
    .id
}

async fn eleve(ent: &PgEnt, etab: Uuid, nom: &str) {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance)
         VALUES ($1, $2, $3, 'Lou', 'actif', '3C', '2013-05-02')",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_periode (id, etablissement_id, eleve_id, kind, valeur, date_debut)
         VALUES (gen_random_uuid(), $1, $2, 'classe', '3C', '2020-09-01')",
    )
    .bind(etab)
    .bind(id)
    .execute(ent.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn impression_de_classe_cloisonnee_et_reservee_au_personnel() {
    let Some(ent) = connecter().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let dir = compte(&ent, a, "direction").await;
    let dir_b = compte(&ent, b, "direction").await;
    let famille = compte(&ent, a, "parent").await;
    eleve(&ent, a, "Petit").await;

    let liste = ent
        .trombinoscope_imprime_for_actor(a, dir, "direction", "3C")
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
    assert!(liste[0].photo.is_none());
    assert!(ent
        .trombinoscope_imprime_for_actor(b, dir_b, "direction", "3C")
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .trombinoscope_imprime_for_actor(a, famille, "parent", "3C")
        .await
        .is_err());
    assert!(ent
        .fiches_urgence_classe_for_actor(a, famille, "parent", "3C", "sortie")
        .await
        .is_err());
    // Module santé non activé : le refus le dit et nomme qui l'ouvre.
    let e = ent
        .fiches_urgence_classe_for_actor(a, dir, "direction", "3C", "sortie")
        .await
        .unwrap_err();
    assert!(e.to_string().contains("La direction l'active"), "{e}");
}

#[tokio::test]
async fn cartes_reservees_a_la_scolarite_avec_le_badge_existant() {
    let Some(ent) = connecter().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let dir = compte(&ent, a, "direction").await;
    let dir_b = compte(&ent, b, "direction").await;
    let prof = compte(&ent, a, "prof").await;
    eleve(&ent, a, "Petit").await;
    eleve(&ent, a, "Durand").await;
    sqlx::query(
        "UPDATE ent_eleve SET numero_badge = 'B0042' WHERE etablissement_id = $1 AND nom = 'Petit'",
    )
    .bind(a)
    .execute(ent.pool())
    .await
    .unwrap();

    let (annee, cartes) = ent
        .cartes_eleves_for_actor(a, dir, "direction", "3C", None)
        .await
        .unwrap();
    assert_eq!(annee.len(), 9);
    assert_eq!(cartes.len(), 2);
    let badges: Vec<_> = cartes
        .iter()
        .map(|c| (c.nom.as_str(), c.badge.as_deref()))
        .collect();
    assert!(badges.contains(&("Petit", Some("B0042"))));
    assert!(badges.contains(&("Durand", None)));
    let (_, une) = ent
        .cartes_eleves_for_actor(a, dir, "direction", "3C", Some("dur"))
        .await
        .unwrap();
    assert_eq!(une.len(), 1);
    // Deux cartes puis une : trois impressions tracées.
    let traces: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_journal_modif WHERE etablissement_id = $1 AND action = 'carte_eleve'",
    )
    .bind(a)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(traces, 3);
    assert!(ent
        .cartes_eleves_for_actor(a, prof, "prof", "3C", None)
        .await
        .is_err());
    let (_, ailleurs) = ent
        .cartes_eleves_for_actor(b, dir_b, "direction", "3C", None)
        .await
        .unwrap();
    assert!(ailleurs.is_empty());
}
