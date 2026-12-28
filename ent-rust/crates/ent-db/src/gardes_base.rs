//! Suspendre les gardes « ajout seul » de la base, le temps d'une transaction d'exploitation (suppression d'un établissement, rejeu
//! après une restauration). Jamais depuis une route web.
//!
//! Deux façons :
//! * `session_replication_role = replica` : aucun verrou de table, les autres établissements continuent d'écrire. Demande un droit
//!   qu'une base gérée par un hébergeur peut refuser (`GRANT SET ON PARAMETER session_replication_role`) ;
//! * à défaut, déclencheurs désactivés table par table : le propriétaire des tables suffit, mais **toute écriture dans ces tables
//!   attend la fin**. Seulement si l'appelant l'a permis.

use sqlx::PgConnection;

pub(crate) fn motif(table: &str, e: &sqlx::Error) -> String {
    match e {
        sqlx::Error::Database(d) => format!(
            "{table} : code {} (contrainte {})",
            d.code().as_deref().unwrap_or("?"),
            d.constraint().unwrap_or("-")
        ),
        _ => format!("{table} : erreur de base"),
    }
}

pub(crate) fn ident(n: &str) -> String {
    format!("\"{}\"", n.replace('"', "\"\""))
}

pub(crate) async fn sql(c: &mut PgConnection, ordre: &str) -> Result<(), String> {
    sqlx::query(ordre)
        .execute(c)
        .await
        .map(|_| ())
        .map_err(|e| motif(ordre, &e))
}

/// De quoi remettre les gardes dans leur état d'origine.
pub(crate) enum Suspension {
    /// Clés étrangères suspendues aussi.
    SansVerrou,
    /// `(table, déclencheur, mode)`. Les clés étrangères restent contrôlées.
    Verrou(Vec<(String, String, String)>),
}

/// Suspend les gardes de `tables`. Sans le droit PostgreSQL et sans `verrou_permis` : refus, rien n'est changé.
pub(crate) async fn suspendre(
    c: &mut PgConnection,
    tables: &[String],
    verrou_permis: bool,
) -> Result<Suspension, String> {
    // La sentinelle des inscriptions, toujours active, a son propre réglage de purge.
    sql(
        &mut *c,
        "SELECT set_config('ent.purge_etablissement', 'on', true)",
    )
    .await?;
    sql(&mut *c, "SAVEPOINT gardes").await?;
    match sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *c)
        .await
    {
        Ok(_) => {
            sql(&mut *c, "RELEASE SAVEPOINT gardes").await?;
            return Ok(Suspension::SansVerrou);
        }
        Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("42501") => {
            sql(&mut *c, "ROLLBACK TO SAVEPOINT gardes").await?;
        }
        Err(e) => return Err(motif("session_replication_role", &e)),
    }
    if !verrou_permis {
        return Err(
            "ce rôle ne peut pas suspendre les gardes sans bloquer les autres établissements. Un administrateur PostgreSQL peut \
             l'accorder (GRANT SET ON PARAMETER session_replication_role TO <ce rôle>) ; sinon, relancez en maintenance avec \
             --bloquer-les-ecritures"
                .into(),
        );
    }
    sql(&mut *c, "SET CONSTRAINTS ALL IMMEDIATE").await?;
    let declencheurs: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT r.relname::text, t.tgname::text, t.tgenabled::text
           FROM pg_trigger t
           JOIN pg_class r ON r.oid = t.tgrelid
           JOIN pg_namespace n ON n.oid = r.relnamespace
          WHERE NOT t.tgisinternal AND n.nspname = 'public' AND r.relname::text = ANY($1)
            AND t.tgenabled <> 'D' AND (t.tgtype & 24) <> 0 AND NOT r.relispartition
          ORDER BY 1, 2",
    )
    .bind(tables)
    .fetch_all(&mut *c)
    .await
    .map_err(|e| motif("pg_trigger", &e))?;
    for (table, nom, _) in &declencheurs {
        sql(
            &mut *c,
            &format!(
                "ALTER TABLE public.{} DISABLE TRIGGER {}",
                ident(table),
                ident(nom)
            ),
        )
        .await?;
    }
    sql(&mut *c, "SET CONSTRAINTS ALL DEFERRED").await?;
    Ok(Suspension::Verrou(declencheurs))
}

/// Remet les gardes, dans la même transaction. Les contrôles différés tombent ici.
pub(crate) async fn retablir(c: &mut PgConnection, s: Suspension) -> Result<(), String> {
    let Suspension::Verrou(liste) = s else {
        return sql(c, "SET LOCAL session_replication_role = origin").await;
    };
    sql(&mut *c, "SET CONSTRAINTS ALL IMMEDIATE").await?;
    for (table, nom, mode) in &liste {
        let verbe = match mode.as_str() {
            "R" => "ENABLE REPLICA TRIGGER",
            "A" => "ENABLE ALWAYS TRIGGER",
            _ => "ENABLE TRIGGER",
        };
        sql(
            &mut *c,
            &format!("ALTER TABLE public.{} {verbe} {}", ident(table), ident(nom)),
        )
        .await?;
    }
    Ok(())
}
