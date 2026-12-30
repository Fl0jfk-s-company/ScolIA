//! Avis du socle 37 aux élèves et aux familles (§18) : activité publiée ou annulée, rencontre proposée, suites à lire. Les textes ne
//! disent ni l'élève ni le contenu (écran verrouillé) ; le détail se lit dans l'ENT, derrière les droits.

use crate::notif_modules::{comptes_convoques, notifier_comptes, Avis};
use crate::service::EntDbError;
use sqlx::PgConnection;
use uuid::Uuid;

/// Prévient l'élève et ses responsables ; `cle` distingue les faits (une même clé n'est jamais renvoyée).
pub(crate) async fn prevenir_famille(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
    objet: Uuid,
    cle: String,
) -> Result<(), EntDbError> {
    // Année tenue en doublon sans accord de la direction : rien ne part aux familles (R-OR32).
    if crate::orientation_or1::avis_familles_suspendus(conn, etab).await? {
        return Ok(());
    }
    let comptes = comptes_convoques(conn, etab, eleve).await?;
    let avis = Avis {
        etablissement_id: etab,
        kind,
        titre,
        corps,
        eleve_id: None,
        objet_id: objet,
        cle,
    };
    notifier_comptes(conn, &avis, &comptes).await?;
    Ok(())
}

/// Prévient les familles des élèves inscrits à une activité.
pub(crate) async fn prevenir_participants(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(activite)
    .fetch_all(&mut *conn)
    .await
    .map_err(crate::ref_commun::db)?;
    for eleve in eleves {
        prevenir_famille(
            conn,
            etab,
            eleve,
            kind,
            titre,
            corps,
            activite,
            format!("{kind}:{activite}:{eleve}"),
        )
        .await?;
    }
    Ok(())
}
