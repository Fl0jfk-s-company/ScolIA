//! Socle 35 inclusion, lot IN12 (migration 2718 du plan, sans migration ici) : **RLS stricte** des tables d'inclusion.
//! Éprouvé contre PostgreSQL (feature `labo`) ; sans `ENT_DATABASE_URL`, ignoré. Le retrait des tables héritées (2719) est
//! destructif et reste sur décision : il n'est pas fait ici.

use super::tests_rls_stricte::proprietaire_et_strict;
use crate::inclusion_in8a::NouveauCollectif;
use crate::tenant_tx::TenantTx;
use uuid::Uuid;

/// Toute table `ent_inc_*` porte RLS activée **et forcée** et la politique d'établissement : une table ajoutée plus tard
/// sans `ent_rls_poser` fait échouer ce test (garde contre l'oubli).
#[tokio::test]
async fn in12_toutes_les_tables_d_inclusion_sont_sous_rls_forcee() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (proprietaire, _) = proprietaire_et_strict(&url).await;
    let l: Vec<(String, bool, bool, i64)> = sqlx::query_as(
        "SELECT c.relname::text, c.relrowsecurity, c.relforcerowsecurity,
                (SELECT count(*) FROM pg_policies p WHERE p.schemaname = 'public' AND p.tablename = c.relname AND p.policyname = 'ent_rls_etablissement')
           FROM pg_class c
          WHERE c.relnamespace = 'public'::regnamespace AND c.relkind = 'r' AND c.relname LIKE 'ent\\_inc\\_%'
          ORDER BY c.relname")
        .fetch_all(proprietaire.pool_verif()).await.unwrap();
    assert!(
        l.len() >= 39,
        "au moins 39 tables d'inclusion attendues, {} trouvées",
        l.len()
    );
    for (table, rls, force, politiques) in &l {
        assert!(
            *rls && *force && *politiques == 1,
            "{table} : RLS {rls}, FORCE {force}, politiques {politiques}"
        );
    }
}

/// Sous le rôle strict : sans contexte, aucune ligne ; avec le contexte d'un autre établissement, ni lecture, ni
/// modification, ni suppression, ni insertion pour le compte d'autrui.
#[tokio::test]
async fn in12_isolation_stricte_entre_etablissements() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (proprietaire, strict) = proprietaire_et_strict(&url).await;
    let cast_a = proprietaire.seed_labo_cast().await.unwrap();
    let cast_b = proprietaire.seed_labo_cast().await.unwrap();
    assert_ne!(cast_a.etablissement_id, cast_b.etablissement_id);
    let (a, b) = (cast_a.etablissement_id, cast_b.etablissement_id);
    let libelle = format!("RLS-{}", Uuid::new_v4().simple());
    let id = strict
        .inclusion_collectif_creer_for_actor(
            a,
            cast_a.direction.user_id,
            "direction",
            NouveauCollectif {
                nature: "ulis".into(),
                libelle: libelle.clone(),
                coordonnateur_agent_id: None,
            },
        )
        .await
        .unwrap();

    // Sans contexte : le rôle strict ne voit rien.
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_inc_collectif WHERE id = $1")
        .bind(id)
        .fetch_one(strict.pool())
        .await
        .unwrap();
    assert_eq!(n, 0, "sans contexte, rien n'est visible");

    // Contexte de l'établissement propriétaire : la ligne est là.
    let mut tx_a = TenantTx::begin(strict.pool(), a).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_inc_collectif WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *tx_a)
        .await
        .unwrap();
    assert_eq!(n, 1);
    drop(tx_a);

    // Contexte d'un autre établissement : ni lecture, ni modification, ni suppression.
    let mut tx_b = TenantTx::begin(strict.pool(), b).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_inc_collectif WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *tx_b)
        .await
        .unwrap();
    assert_eq!(n, 0, "l'autre établissement ne voit pas la ligne");
    let maj = sqlx::query("UPDATE ent_inc_collectif SET libelle = 'piraté' WHERE id = $1")
        .bind(id)
        .execute(&mut *tx_b)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(maj, 0);
    let sup = sqlx::query("DELETE FROM ent_inc_collectif WHERE id = $1")
        .bind(id)
        .execute(&mut *tx_b)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(sup, 0);
    // Insertion au nom de l'établissement A depuis le contexte B : refusée par la politique (WITH CHECK).
    let ins = sqlx::query("INSERT INTO ent_inc_collectif (id, etablissement_id, nature, libelle, cree_par) VALUES ($1, $2, 'ulis', 'intrus', $3)")
        .bind(Uuid::new_v4()).bind(a).bind(cast_b.direction.user_id).execute(&mut *tx_b).await;
    assert!(
        ins.is_err(),
        "écrire pour un autre établissement doit être refusé"
    );
    drop(tx_b);

    // Vérification par le propriétaire : la ligne est intacte.
    let (lib,): (String,) = sqlx::query_as("SELECT libelle FROM ent_inc_collectif WHERE id = $1")
        .bind(id)
        .fetch_one(proprietaire.pool())
        .await
        .unwrap();
    assert_eq!(lib, libelle);
}
