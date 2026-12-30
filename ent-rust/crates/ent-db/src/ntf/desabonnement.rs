//! Socle 8, lot N6 : désabonnement en un clic (RFC 8058) pour les personnes **sans compte**.
//!
//! Le jeton vit dans `ent_ntf_lien`, sous une empreinte propre au désabonnement : il n'ouvre aucun contenu, et un
//! lien d'ouverture ne désabonne pas. Le geste coupe **l'e-mail de la catégorie de l'avis** pour cette personne ; les
//! avis qu'on ne peut pas refuser (U2, U3) continuent d'arriver et ne portent donc pas de lien.

use chrono::{DateTime, Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::catalogue::nature;
use super::reglages::{definir_pref_categorie, lire_pref_categorie};
use crate::ref_commun::db;
use crate::service::EntDbError;
use crate::tenant_tx::TenantTx;

const VALIDITE_JOURS: i64 = 365;

fn empreinte(jeton: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"desabonnement\n");
    h.update(jeton.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Crée le jeton d'un destinataire. Le clair n'existe que dans la valeur rendue (et le message envoyé).
pub async fn creer(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    destinataire_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<String, sqlx::Error> {
    let jeton = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO ent_ntf_lien (id, etablissement_id, destinataire_id, jeton_hash, code_requis, expire_le, ouvertures_max)
         VALUES ($1,$2,$3,$4,false,$5,1)",
    )
    .bind(Uuid::new_v4())
    .bind(etablissement_id)
    .bind(destinataire_id)
    .bind(empreinte(&jeton))
    .bind(maintenant + Duration::days(VALIDITE_JOURS))
    .execute(&mut *conn)
    .await?;
    Ok(jeton)
}

/// Applique le désabonnement. `false` : jeton inconnu, expiré ou révoqué (rien n'est dit de plus). Rejouable.
pub async fn appliquer(
    pool: &PgPool,
    etablissement_id: Uuid,
    jeton: &str,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let mut tx = TenantTx::begin(pool, etablissement_id).await.map_err(db)?;
    let cible: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT d.personne_id, a.nature
           FROM ent_ntf_lien l
           JOIN ent_ntf_destinataire d ON d.etablissement_id = l.etablissement_id AND d.id = l.destinataire_id
           JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
          WHERE l.etablissement_id = $1 AND l.jeton_hash = $2 AND l.revoque_le IS NULL AND l.expire_le > $3
            AND d.personne_id IS NOT NULL",
    )
    .bind(etablissement_id)
    .bind(empreinte(jeton))
    .bind(maintenant)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let Some((personne, code)) = cible else {
        return Ok(false);
    };
    let Some(n) = nature(&code) else {
        return Ok(false);
    };
    let mut pref = lire_pref_categorie(&mut tx, etablissement_id, personne, n.categorie)
        .await
        .map_err(db)?;
    pref.email = false;
    definir_pref_categorie(
        &mut tx,
        etablissement_id,
        personne,
        n.categorie,
        pref,
        maintenant,
    )
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(true)
}
