//! Le pool de l'application n'utilise pas la compilation JIT de PostgreSQL : sur les requêtes à gros plan (accès aux cours,
//! périmètre d'un professeur) elle coûtait ~1,5 s pour une exécution de ~40 ms. Base locale de test (feature `labo`).

use super::*;

#[tokio::test]
async fn le_pool_desactive_le_jit() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let ent = PgEnt::connect(&url).await.expect("connect");
    let jit: String = sqlx::query_scalar("SHOW jit")
        .fetch_one(ent.pool())
        .await
        .expect("show jit");
    assert_eq!(jit, "off");
}
