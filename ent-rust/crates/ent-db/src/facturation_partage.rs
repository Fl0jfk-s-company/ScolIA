//! Lecture des factures par un adulte à qui le payeur de son foyer a ouvert ses données financières (6456, 6457).
//!
//! Le partage se décide enfant par enfant : un compte peut porter les enfants de plusieurs unions. Le payeur voit tout son
//! compte ; l'adulte en partage ne voit que les factures dont tous les enfants lui sont partagés. La règle est dans une seule
//! fonction SQL, `ent_fac_ouverte_en_partage`, relue à chaque lecture.

use std::collections::{HashMap, HashSet};

use sqlx::PgConnection;
use uuid::Uuid;

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Parmi ces factures d'un compte ouvert en partage, celles que l'utilisateur peut lire.
pub(crate) async fn ouvertes_en_partage_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    factures: &[Uuid],
) -> Result<HashSet<Uuid>, EntDbError> {
    if factures.is_empty() {
        return Ok(HashSet::new());
    }
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT f FROM unnest($3::uuid[]) AS f WHERE ent_fac_ouverte_en_partage($1, $2, f)",
    )
    .bind(etab)
    .bind(user)
    .bind(factures)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(ids.into_iter().collect())
}

/// Groupe de partage d'une ligne à préparer, mémorisé par (compte, enfant) le temps d'une préparation.
pub(crate) async fn groupe_partage_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    eleve: Option<Uuid>,
    deja: &mut HashMap<(Uuid, Uuid), Option<String>>,
) -> Result<Option<String>, EntDbError> {
    let Some(eleve) = eleve else {
        return Ok(None);
    };
    if let Some(g) = deja.get(&(foyer, eleve)) {
        return Ok(g.clone());
    }
    let g: Option<String> = sqlx::query_scalar("SELECT ent_fin_groupe_partage($1, $2, $3)")
        .bind(etab)
        .bind(foyer)
        .bind(eleve)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    deja.insert((foyer, eleve), g.clone());
    Ok(g)
}

impl PgEnt {
    /// Filtre des pièces `(facture, compte)` d'une famille : tout ce qui est sur un compte qu'elle règle, et sur un compte
    /// ouvert en partage les seules factures qui ne portent que des enfants partagés.
    pub(crate) async fn factures_lisibles_famille(
        &self,
        etab: Uuid,
        user: Uuid,
        pieces: &[(Uuid, Uuid)],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        let regles: HashSet<Uuid> = self
            .foyer_ids_parent(etab, user)
            .await?
            .into_iter()
            .collect();
        let mut lisibles: HashSet<Uuid> = HashSet::new();
        let mut a_verifier = Vec::new();
        for (facture, foyer) in pieces {
            if regles.contains(foyer) {
                lisibles.insert(*facture);
            } else {
                a_verifier.push(*facture);
            }
        }
        if !a_verifier.is_empty() {
            let ouverts: HashSet<Uuid> = self
                .foyer_ids_finances(etab, user)
                .await?
                .into_iter()
                .collect();
            a_verifier.retain(|f| {
                pieces
                    .iter()
                    .any(|(x, foyer)| x == f && ouverts.contains(foyer))
            });
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            lisibles.extend(ouvertes_en_partage_tx(&mut tx, etab, user, &a_verifier).await?);
            tx.commit().await.map_err(db)?;
        }
        Ok(lisibles)
    }
}
