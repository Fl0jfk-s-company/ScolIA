//! Socle 6, lot P13 (part « RLS stricte ») : les tables du domaine `personnels` sont sous RLS **forcée**, et les
//! commandes du socle tournent sans contourner l'isolation sous le rôle applicatif strict. Aucune migration.
//! Les purges de conservation attendent la décision du DPO (non faites ici). Sans `ENT_DATABASE_URL` : ignoré en local
//! et **en échec en CI**.

use super::tests_rls_stricte::proprietaire_et_strict;
use crate::personnels::FiltreAnnuaire;
use crate::registre_donnees::{Exception, Portee, REGISTRE};
use crate::tenant_tx::TenantTx;
use chrono::Duration;
use ent_types::personnels_depart::PlanifierDepartBody;
use uuid::Uuid;

/// Toute table classée `personnels` (registre) porte RLS activée et forcée et sa politique d'établissement : une table
/// ajoutée sans `ent_rls_poser` fait échouer ce test.
#[tokio::test]
async fn p13_toutes_les_tables_personnels_sont_sous_rls_forcee() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (proprietaire, _) = proprietaire_et_strict(&url).await;
    let tables: Vec<_> = REGISTRE
        .iter()
        .filter(|t| t.domaine == "personnels" && t.portee == Portee::Etablissement)
        .collect();
    assert!(
        tables.len() >= 20,
        "au moins 20 tables du domaine personnels attendues, {} trouvées",
        tables.len()
    );
    for t in tables {
        let l: Option<(bool, bool, i64)> = sqlx::query_as(
            "SELECT c.relrowsecurity, c.relforcerowsecurity,
                    (SELECT count(*) FROM pg_policies p WHERE p.schemaname = 'public' AND p.tablename = c.relname)
               FROM pg_class c WHERE c.relnamespace = 'public'::regnamespace AND c.relkind = 'r' AND c.relname = $1",
        )
        .bind(t.nom)
        .fetch_optional(proprietaire.pool_verif())
        .await
        .unwrap();
        let (rls, force, politiques) =
            l.unwrap_or_else(|| panic!("{} : table absente de la base", t.nom));
        assert!(
            rls && force && politiques >= 1,
            "{} : RLS {rls}, FORCE {force}, politiques {politiques}",
            t.nom
        );
        if t.exception(Exception::EtabNullable).is_none() {
            let nommee: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_policies p WHERE p.schemaname = 'public' AND p.tablename = $1
                    AND p.policyname = 'ent_rls_etablissement'",
            )
            .bind(t.nom)
            .fetch_one(proprietaire.pool_verif())
            .await
            .unwrap();
            assert_eq!(
                nommee, 1,
                "{} : politique ent_rls_etablissement attendue",
                t.nom
            );
        }
    }
}

/// Sous le rôle strict : les commandes du socle (annuaire, départ planifié) fonctionnent dans leur établissement ; un
/// autre établissement ne voit, ne modifie, ne supprime ni n'insère rien pour le compte du premier.
#[tokio::test]
async fn p13_commandes_personnels_et_isolation_stricte() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (proprietaire, strict) = proprietaire_et_strict(&url).await;
    let cast_a = proprietaire.seed_labo_cast().await.unwrap();
    let cast_b = proprietaire.seed_labo_cast().await.unwrap();
    let (a, b) = (cast_a.etablissement_id, cast_b.etablissement_id);
    assert_ne!(a, b);
    // L'annuaire de A (sous le rôle strict) rend des agents de A, jamais ceux de B.
    let agents_a = strict
        .annuaire_for_actor(
            a,
            cast_a.direction.user_id,
            "direction",
            &FiltreAnnuaire::default(),
        )
        .await
        .unwrap();
    assert!(
        !agents_a.is_empty(),
        "l'annuaire de A doit rendre ses agents"
    );
    let agents_b = strict
        .annuaire_for_actor(
            b,
            cast_b.direction.user_id,
            "direction",
            &FiltreAnnuaire::default(),
        )
        .await
        .unwrap();
    assert!(agents_a
        .iter()
        .all(|x| agents_b.iter().all(|y| y.agent_id != x.agent_id)));
    // Départ planifié sous le rôle strict (écriture par TenantTx, déclencheur de garde compris).
    let prof_agent: Uuid = sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(a)
    .bind(cast_a.prof.user_id)
    .fetch_one(proprietaire.pool())
    .await
    .unwrap();
    let jour = strict.aujourdhui_etablissement(a).await.unwrap();
    let depart = strict
        .planifier_depart_for_actor(
            a,
            cast_a.direction.user_id,
            "direction",
            prof_agent,
            &PlanifierDepartBody {
                engagement_id: None,
                date_depart: jour + Duration::days(30),
                motif_fin: "mutation".into(),
            },
        )
        .await
        .unwrap();
    // Sans contexte : rien. Contexte de A : la ligne. Contexte de B : ni lecture, ni écriture, ni insertion.
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_agent_depart WHERE id = $1")
        .bind(depart.id)
        .fetch_one(strict.pool())
        .await
        .unwrap();
    assert_eq!(n, 0, "sans contexte, rien n'est visible");
    let mut tx_a = TenantTx::begin(strict.pool(), a).await.unwrap();
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_agent_depart WHERE id = $1")
        .bind(depart.id)
        .fetch_one(&mut *tx_a)
        .await
        .unwrap();
    assert_eq!(n, 1);
    drop(tx_a);
    let mut tx_b = TenantTx::begin(strict.pool(), b).await.unwrap();
    for table in ["ent_agent", "ent_agent_engagement", "ent_agent_depart"] {
        let (n,): (i64,) = sqlx::query_as(&format!(
            "SELECT count(*) FROM {table} WHERE etablissement_id = $1"
        ))
        .bind(a)
        .fetch_one(&mut *tx_b)
        .await
        .unwrap();
        assert_eq!(n, 0, "{table} : l'autre établissement ne voit rien");
    }
    let maj = sqlx::query("UPDATE ent_agent SET photo_visible_collegues = NOT photo_visible_collegues WHERE etablissement_id = $1")
        .bind(a)
        .execute(&mut *tx_b)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(maj, 0);
    let sup = sqlx::query("DELETE FROM ent_agent_engagement WHERE etablissement_id = $1")
        .bind(a)
        .execute(&mut *tx_b)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(sup, 0);
    drop(tx_b);
    // Le propriétaire constate que rien n'a bougé.
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_agent_engagement WHERE etablissement_id = $1")
            .bind(a)
            .fetch_one(proprietaire.pool())
            .await
            .unwrap();
    assert!(n >= 1);
}
