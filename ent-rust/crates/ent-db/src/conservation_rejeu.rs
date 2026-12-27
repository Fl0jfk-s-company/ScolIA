//! **Après une restauration** (socle 27, L26 ; R-RG22, RGP-283) : une sauvegarde ancienne ramène des données déjà supprimées.
//!
//! La liste de ce qui a été supprimé (des identifiants, jamais un nom) est donc aussi gardée **hors de la base**, dans le stockage
//! d'objets, une copie numérotée par établissement après chaque suppression. L'outil `ent-api rejouer-suppressions` la relit
//! **avant la réouverture** : il remet les lots exécutés dans la base restaurée, puis refait les suppressions postérieures.

use crate::conservation_effacement::ExecuteurEffacement;
use crate::conservation_effacement_ent::ExecuteurEffacementEnt;
use crate::conservation_socles::ExecuteurSocles;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_object::ObjectStore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Un objet du stockage ne se réécrit pas : chaque copie a son numéro, la dernière fait foi.
fn cle(etab: Uuid, numero: u128) -> String {
    ObjectStore::key_for(
        etab,
        "conservation_registre",
        Uuid::from_u128(numero),
        "json",
    )
}

/// Contenu du fichier : lignes brutes des lots exécutés et effacements exécutés.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Registre {
    lots: Value,
    objets: Value,
    effacements: Vec<Effacement>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Effacement {
    id: Uuid,
    categorie: String,
    objet_type: String,
    objet_id: Uuid,
    execute_le: DateTime<Utc>,
}

/// Ce qui serait, ou a été, refait pour un établissement.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BilanRejeu {
    pub lots: usize,
    pub dossiers: usize,
    pub effacements: usize,
}

impl PgEnt {
    /// Dernière copie du registre et son numéro (0 : aucune). Une panne du stockage est une erreur, jamais une absence.
    async fn conservation_derniere_copie(&self, etab: Uuid) -> Result<(u128, Vec<u8>), EntDbError> {
        let (mut n, mut derniere) = (0, Vec::new());
        loop {
            match self.objet_get(&cle(etab, n + 1)).await {
                Ok(o) => (n, derniere) = (n + 1, o),
                Err(EntDbError::Object(ent_object::ObjectStoreError::NotFound(_))) => {
                    return Ok((n, derniere))
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// Écrit une nouvelle copie du registre dans le stockage. À appeler après toute suppression.
    pub async fn conservation_copier_registre(&self, etab: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Les comptes et les pièces n'y figurent pas : la base restaurée peut ne pas les connaître.
        let lots: Value = sqlx::query_scalar(
            "SELECT COALESCE(jsonb_agg(to_jsonb(l) - ARRAY['propose_par_compte_id', 'annule_par_compte_id',
                                                           'certificat_document_id', 'bordereau_document_id'] ORDER BY l.id), '[]'::jsonb)
               FROM cons_lot l WHERE l.etablissement_id = $1 AND l.etat IN ('en_execution', 'execute')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let objets: Value = sqlx::query_scalar(
            "SELECT COALESCE(jsonb_agg(to_jsonb(o) - ARRAY['retire_par_compte_id', 'retire_motif'] ORDER BY o.id), '[]'::jsonb)
               FROM cons_lot_objet o JOIN cons_lot l ON l.etablissement_id = $1 AND l.id = o.lot_id
              WHERE o.etablissement_id = $1 AND l.etat IN ('en_execution', 'execute')
                AND o.resultat IN ('detruit', 'anonymise', 'verse')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let effacements = sqlx::query_as::<_, (Uuid, String, String, Uuid, DateTime<Utc>)>(
            "SELECT id, categorie_code, objet_type, objet_id, execute_le FROM cons_effacement
              WHERE etablissement_id = $1 AND etat = 'execute' AND execute_le IS NOT NULL ORDER BY execute_le, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(id, categorie, objet_type, objet_id, execute_le)| Effacement { id, categorie, objet_type, objet_id, execute_le })
        .collect();
        tx.commit().await?;
        let json = serde_json::to_vec(&Registre {
            lots,
            objets,
            effacements,
        })
        .map_err(|_| EntDbError::ConflitDossier("registre des suppressions illisible"))?;
        let (n, derniere) = self.conservation_derniere_copie(etab).await?;
        if derniere != json {
            self.objet_put(&cle(etab, n + 1), &json).await?;
        }
        Ok(())
    }

    /// Copie le registre si une suppression a eu lieu depuis deux heures (filet de la tâche de fond).
    pub(crate) async fn conservation_copier_registre_si_change(
        &self,
        etab: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let change: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cons_lot_objet WHERE etablissement_id = $1 AND traite_le > now() - interval '2 hours')
                 OR EXISTS (SELECT 1 FROM cons_effacement WHERE etablissement_id = $1 AND execute_le > now() - interval '2 hours')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        if change {
            self.conservation_copier_registre(etab).await?;
        }
        Ok(())
    }

    /// Refait, dans une base restaurée à l'instant `depuis`, les suppressions postérieures. `executer = false` : compte seulement.
    /// Exige une connexion d'administration (elle remet des lignes que les gardes de la base protègent). Un échec est renvoyé : la
    /// base ne doit pas être rouverte.
    pub async fn conservation_rejouer_registre(
        &self,
        etab: Uuid,
        depuis: DateTime<Utc>,
        executer: bool,
    ) -> Result<BilanRejeu, EntDbError> {
        let (n, octets) = self.conservation_derniere_copie(etab).await?;
        if n == 0 {
            return Ok(BilanRejeu::default());
        }
        let r: Registre = serde_json::from_slice(&octets)
            .map_err(|_| EntDbError::ConflitDossier("registre des suppressions illisible"))?;
        let apres = |v: &Value| {
            v["traite_le"]
                .as_str()
                .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                .is_none_or(|t| t.with_timezone(&Utc) > depuis)
        };
        let objets: Vec<Value> = r
            .objets
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| apres(o))
            .cloned()
            .collect();
        let lots: Vec<Value> = r
            .lots
            .as_array()
            .into_iter()
            .flatten()
            .filter(|l| objets.iter().any(|o| o["lot_id"] == l["id"]))
            .cloned()
            .collect();
        let effacements: Vec<&Effacement> = r
            .effacements
            .iter()
            .filter(|e| e.execute_le > depuis)
            .collect();
        let bilan = BilanRejeu {
            lots: lots.len(),
            dossiers: objets.len(),
            effacements: effacements.len(),
        };
        if !executer || bilan == BilanRejeu::default() {
            return Ok(bilan);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Gardes et clés étrangères suspendues pour cette seule transaction : le lot restauré peut être dans un état antérieur.
        sqlx::query("SET LOCAL session_replication_role = replica")
            .execute(&mut *tx)
            .await
            .map_err(|_| {
                EntDbError::ConflitDossier(
                    "connexion d'administration exigée (ENT_ADMIN_DATABASE_URL)",
                )
            })?;
        for l in &lots {
            sqlx::query(
                "DELETE FROM cons_lot WHERE etablissement_id = $1 AND id = ($2->>'id')::uuid",
            )
            .bind(etab)
            .bind(l)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query("INSERT INTO cons_lot SELECT * FROM jsonb_populate_recordset(NULL::cons_lot, $1) WHERE etablissement_id = $2")
            .bind(Value::Array(lots))
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "DELETE FROM cons_lot_objet o USING jsonb_populate_recordset(NULL::cons_lot_objet, $1) n
              WHERE o.etablissement_id = $2 AND n.etablissement_id = $2 AND (o.id = n.id
                    OR (o.lot_id = n.lot_id AND o.objet_type = n.objet_type AND o.objet_id = n.objet_id))",
        )
        .bind(Value::Array(objets.clone()))
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO cons_lot_objet SELECT * FROM jsonb_populate_recordset(NULL::cons_lot_objet, $1) WHERE etablissement_id = $2")
            .bind(Value::Array(objets))
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // Les effacements accordés se refont ici : la demande qui les portait peut manquer à la base restaurée.
        for e in &effacements {
            ExecuteurEffacementEnt
                .effacer(&mut tx, etab, &e.categorie, &e.objet_type, e.objet_id)
                .await
                .map_err(|_| {
                    EntDbError::ConflitDossier(
                        "le rejeu d'un effacement a échoué : ne pas rouvrir la base",
                    )
                })?;
        }
        tx.commit().await?;
        self.conservation_rejouer_lots(etab, depuis, &ExecuteurSocles::new(self.pool().clone()))
            .await?;
        self.conservation_retirer_fichiers(etab).await?;
        Ok(bilan)
    }

    /// Établissements de la base, pour l'outil d'exploitation.
    pub async fn conservation_etablissements(&self) -> Result<Vec<(Uuid, String)>, EntDbError> {
        sqlx::query_as("SELECT id, nom FROM ent_etablissement ORDER BY nom, id")
            .fetch_all(self.pool())
            .await
            .map_err(db)
    }
}
