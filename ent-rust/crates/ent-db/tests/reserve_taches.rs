//! Au démarrage, des dizaines de tâches de fond partent ensemble, et chacune travaille avec la base en gardant la
//! connexion de son verrou. Elles ne doivent jamais prendre toute la réserve : les requêtes finissaient en erreur 500.

use std::sync::Arc;
use std::time::Duration;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn des_passages_simultanes_laissent_des_connexions_libres() {
    let Some(url) = ent_db::url_base_de_test() else {
        eprintln!("SKIP : ENT_DATABASE_URL absent");
        return;
    };
    ent_db::assert_local_postgres_url(&url).expect("base de test locale uniquement");
    let ent = Arc::new(ent_db::PgEnt::connect(&url).await.expect("connexion"));
    ent.migrate().await.expect("migrations");
    let max = ent.pool.options().get_max_connections() as usize;
    let mut lances = tokio::task::JoinSet::new();
    for tache in ent_db::auto_taches::TACHES.iter().take(max + 4) {
        let ent = ent.clone();
        lances.spawn(async move {
            ent.tache_de_fond(tache.code, "essai-reserve", || async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                sqlx::query("SELECT 1")
                    .execute(&ent.pool)
                    .await
                    .map_err(|_| ent_db::EntDbError::Forbidden)?;
                Ok(0)
            })
            .await
        });
    }
    while let Some(r) = lances.join_next().await {
        r.expect("passage")
            .expect("connexion disponible pendant le passage");
    }
}
