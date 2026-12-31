//! Socle 45 (CDI), lot BIB1 : fusionner deux notices en double (CDI-117) et deux auteurs en double (CDI-119, CDI-263).
//! La notice absorbée n'est jamais supprimée : elle est retirée et pointe vers celle qui reste.

use ent_auth::Action;
use uuid::Uuid;

use crate::cdi_pret::conflit;
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Rattachements simples : (table, colonne). Les tables à doublon possible sont traitées à part.
const SIMPLES: [(&str, &str); 5] = [
    ("ent_cdi_abonnement", "notice_id"),
    ("ent_cdi_numero", "numero_notice_id"),
    ("ent_cdi_commande_ligne", "notice_id"),
    ("ent_cdi_notice", "parent_notice_id"),
    ("ent_cdi_notice", "fusionnee_dans"),
];

/// Liens uniques par (notice, porteur) : on garde celui de la notice qui reste.
const LIENS: [(&str, &str); 5] = [
    (
        "ent_cdi_selection_notice",
        "x.selection_id = g.selection_id",
    ),
    ("ent_cdi_liste_notice", "x.liste_id = g.liste_id"),
    ("ent_cdi_avis", "x.auteur_user_id = g.auteur_user_id"),
    ("ent_cdi_notice_sujet", "x.sujet_id = g.sujet_id"),
    (
        "ent_cdi_notice_auteur",
        "x.autorite_id = g.autorite_id AND x.role_code = g.role_code",
    ),
];

impl PgEnt {
    /// Fusion de notices : exemplaires, réservations, abonnements, sélections et avis passent sur `garder`.
    pub async fn cdi_notices_fusionner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        garder: Uuid,
        absorbee: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        if garder == absorbee {
            return Err(conflit("choisissez deux notices différentes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actives: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM (SELECT id FROM ent_cdi_notice WHERE etablissement_id = $1 AND id IN ($2, $3) AND etat = 'active' FOR UPDATE) n",
        )
        .bind(etab)
        .bind(garder)
        .bind(absorbee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actives != 2 {
            return Err(conflit(
                "les deux notices doivent exister et ne pas être retirées",
            ));
        }
        let serie: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_pret_serie WHERE etablissement_id = $1 AND notice_id = $2 AND close_le IS NULL)")
            .bind(etab)
            .bind(absorbee)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if serie {
            return Err(conflit("une série de classe de la notice en double est encore prêtée : attendez son retour"));
        }
        sqlx::query(
            "UPDATE ent_exemplaire SET notice_id = $3, version = version + 1, modifie_le = now(), modifie_par = $4
             WHERE etablissement_id = $1 AND notice_id = $2 AND statut <> 'retire'",
        )
        .bind(etab)
        .bind(absorbee)
        .bind(garder)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // La notice d'une réservation est figée : on la clôt et on la rouvre sur l'autre, à la même place dans la file.
        let resas: Vec<(Uuid, Uuid, String, Option<Uuid>, Option<chrono::DateTime<chrono::Utc>>, Option<chrono::DateTime<chrono::Utc>>, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT id, personne_id, etat, exemplaire_id, disponible_le, expire_le, cree_le FROM ent_reservation
             WHERE etablissement_id = $1 AND notice_id = $2 AND etat IN ('en_attente', 'disponible') FOR UPDATE",
        )
        .bind(etab)
        .bind(absorbee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id, personne, etat, exemplaire, dispo, expire, cree) in resas {
            sqlx::query(
                "UPDATE ent_reservation SET etat = 'annulee', personne_id = NULL, cloturee_le = now(), version = version + 1, modifie_le = now()
                 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            // Déjà dans la file de la notice gardée : une seule place par personne.
            sqlx::query(
                "INSERT INTO ent_reservation (id, etablissement_id, notice_id, personne_id, etat, exemplaire_id, disponible_le, expire_le, cree_le)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
                 ON CONFLICT (etablissement_id, notice_id, personne_id) WHERE etat IN ('en_attente', 'disponible') DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(garder)
            .bind(personne)
            .bind(etat)
            .bind(exemplaire)
            .bind(dispo)
            .bind(expire)
            .bind(cree)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for (table, meme) in LIENS {
            sqlx::query(&format!(
                "DELETE FROM {table} x USING {table} g WHERE x.etablissement_id = $1 AND g.etablissement_id = $1 AND x.notice_id = $2 AND g.notice_id = $3 AND {meme}"
            ))
            .bind(etab)
            .bind(absorbee)
            .bind(garder)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(&format!(
                "UPDATE {table} SET notice_id = $3 WHERE etablissement_id = $1 AND notice_id = $2"
            ))
            .bind(etab)
            .bind(absorbee)
            .bind(garder)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Manuels : un titre ne se déplace que si le niveau n'est pas déjà tenu par la notice gardée.
        sqlx::query(
            "UPDATE ent_manuel_titre x SET notice_id = $3 WHERE x.etablissement_id = $1 AND x.notice_id = $2
               AND NOT EXISTS (SELECT 1 FROM ent_manuel_titre g WHERE g.etablissement_id = $1 AND g.notice_id = $3 AND g.niveau = x.niveau AND g.retire_le IS NULL)",
        )
        .bind(etab)
        .bind(absorbee)
        .bind(garder)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (table, colonne) in SIMPLES {
            sqlx::query(&format!("UPDATE {table} SET {colonne} = $3 WHERE etablissement_id = $1 AND {colonne} = $2 AND id <> $3"))
                .bind(etab)
                .bind(absorbee)
                .bind(garder)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_cdi_notice SET etat = 'retiree', retiree_le = now(), fusionnee_dans = $3, version = version + 1, modifie_le = now(), modifie_par = $4
             WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(absorbee)
        .bind(garder)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Fusion d'auteurs : les notices de `absorbee` passent sous `garder`.
    pub async fn cdi_autorites_fusionner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        garder: Uuid,
        absorbee: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        if garder == absorbee {
            return Err(conflit("choisissez deux auteurs différents"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actives: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM (SELECT id FROM ent_cdi_autorite WHERE etablissement_id = $1 AND id IN ($2, $3) AND fusionnee_dans IS NULL FOR UPDATE) a",
        )
        .bind(etab)
        .bind(garder)
        .bind(absorbee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actives != 2 {
            return Err(conflit(
                "les deux auteurs doivent exister et ne pas être déjà fusionnés",
            ));
        }
        for sql in [
            "DELETE FROM ent_cdi_notice_auteur x USING ent_cdi_notice_auteur g WHERE x.etablissement_id = $1 AND g.etablissement_id = $1
               AND x.autorite_id = $2 AND g.autorite_id = $3 AND x.notice_id = g.notice_id AND x.role_code = g.role_code",
            "UPDATE ent_cdi_notice_auteur SET autorite_id = $3 WHERE etablissement_id = $1 AND autorite_id = $2",
            "UPDATE ent_cdi_autorite SET fusionnee_dans = $3 WHERE etablissement_id = $1 AND fusionnee_dans = $2",
            "UPDATE ent_cdi_autorite SET fusionnee_dans = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        ] {
            sqlx::query(sql).bind(etab).bind(absorbee).bind(garder).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }
}
