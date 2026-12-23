//! **Effacements accordés** (socle 27, palier G6c ; `27_RGPD_ARCHIVES.md` §8.3, RGP-157, RGP-158, R-RG22).
//!
//! La **décision** d'effacer est prise par la direction (G3a, `droits.arbitrer`) ; ce module en porte
//! l'**exécution**, par les socles propriétaires derrière un port ([`ExecuteurEffacement`]) :
//!
//! * le socle propriétaire (ou le guichet) **planifie** les objets à effacer pour une demande dont le droit
//!   « effacement » est accordé ou partiel ; sans décision accordée, rien n'est planifié ;
//! * la passe d'exécution est **idempotente** et reprenable : un échec laisse la ligne à retenter (cinq
//!   tentatives), un succès est une **preuve** que la base refuse de modifier ou de supprimer ;
//! * un objet porteur d'un **autre gel** que celui de sa propre demande n'est pas effacé (contentieux,
//!   créance ouverte, signalement) : la ligne passe « refusé » avec la raison `gele` ; la gel de la demande
//!   elle-même ne bloque pas son effacement ;
//! * le **rejeu après restauration** (R-RG22) rappelle l'exécuteur pour chaque effacement exécuté après
//!   l'instant restauré, avant la réouverture.
//!
//! Le registre ne contient que des identifiants : jamais le contenu effacé.

use crate::conservation::categorie;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use serde::Serialize;
use sqlx::Row;
use std::future::Future;
use std::pin::Pin;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Nombre maximal de tentatives avant de laisser une ligne en échec pour un humain.
pub const TENTATIVES_MAX: i32 = 5;

pub type PortFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Exécuteur d'un socle propriétaire. **Idempotent** : effacer un objet déjà effacé réussit.
pub trait ExecuteurEffacement: Sync {
    fn effacer(
        &self,
        etab: Uuid,
        categorie: &str,
        objet_type: &str,
        objet_id: Uuid,
    ) -> PortFuture<'_>;
}

/// Un objet à effacer pour une demande.
#[derive(Clone, Debug)]
pub struct ObjetAEffacer {
    pub categorie: String,
    pub objet_type: String,
    pub objet_id: Uuid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CompteRenduEffacements {
    pub executes: usize,
    pub refuses_geles: usize,
    pub echecs: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CompteursEffacements {
    pub a_executer: i64,
    pub executes: i64,
    pub refuses: i64,
    pub echecs: i64,
}

fn type_valide(t: &str) -> bool {
    let mut c = t.chars();
    matches!(c.next(), Some('a'..='z'))
        && (2..=40).contains(&t.len())
        && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
}

impl PgEnt {
    /// Planifie l'effacement d'objets pour une demande de droit. Appel système (socle propriétaire ou
    /// guichet). Refusé si le droit « effacement » de la demande n'est pas **accordé** ou **partiel**.
    /// Idempotent ; replanifier un objet « refusé » (gel levé depuis) le remet à exécuter. Renvoie le nombre de
    /// lignes créées ou rouvertes.
    pub async fn conservation_planifier_effacements(
        &self,
        etab: Uuid,
        demande_id: Uuid,
        objets: Vec<ObjetAEffacer>,
    ) -> Result<usize, EntDbError> {
        if objets.is_empty() || objets.len() > 1000 {
            return Err(EntDbError::SaisieInvalide(
                "entre 1 et 1 000 objets par appel",
            ));
        }
        for o in &objets {
            if categorie(&o.categorie).is_none() {
                return Err(EntDbError::SaisieInvalide("catégorie inconnue"));
            }
            if !type_valide(&o.objet_type) {
                return Err(EntDbError::SaisieInvalide("type d'objet invalide"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let decision: Option<String> = sqlx::query_scalar(
            "SELECT decision FROM rgp_demande_droit
              WHERE etablissement_id = $1 AND demande_id = $2 AND droit = 'effacement'",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match decision.as_deref() {
            None => return Err(EntDbError::Domain(DomainError::NotFound)),
            Some("accorde" | "partiel") => {}
            Some(_) => {
                return Err(EntDbError::ConflitDossier(
                    "l'effacement n'est pas accordé pour cette demande",
                ))
            }
        }
        let mut n = 0usize;
        for o in &objets {
            let r = sqlx::query(
                "INSERT INTO cons_effacement (id, etablissement_id, demande_id, categorie_code, objet_type, objet_id)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (etablissement_id, demande_id, categorie_code, objet_type, objet_id)
                 DO UPDATE SET etat = 'a_executer', raison_code = NULL, tentatives = 0, modifie_le = now()
                    WHERE cons_effacement.etat = 'refuse'",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(demande_id)
            .bind(&o.categorie)
            .bind(&o.objet_type)
            .bind(o.objet_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            n += r.rows_affected() as usize;
        }
        tx.commit().await?;
        Ok(n)
    }

    /// RGP-158 — exécute les effacements planifiés. Appel système (tâche de fond).
    pub async fn conservation_executer_effacements(
        &self,
        etab: Uuid,
        executeur: &dyn ExecuteurEffacement,
    ) -> Result<CompteRenduEffacements, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes = sqlx::query(
            "SELECT id, demande_id, categorie_code, objet_type, objet_id FROM cons_effacement
              WHERE etablissement_id = $1 AND etat IN ('a_executer', 'echec') AND tentatives < $2
              ORDER BY cree_le, id LIMIT 500",
        )
        .bind(etab)
        .bind(TENTATIVES_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut cr = CompteRenduEffacements::default();
        for l in &lignes {
            let id: Uuid = l.try_get("id").map_err(db)?;
            let demande: Uuid = l.try_get("demande_id").map_err(db)?;
            let cat: String = l.try_get("categorie_code").map_err(db)?;
            let ot: String = l.try_get("objet_type").map_err(db)?;
            let oi: Uuid = l.try_get("objet_id").map_err(db)?;
            // Garde : tout gel ouvert SAUF celui de la demande elle-même.
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let autres: i64 = sqlx::query_scalar(
                // `ent_dis_eleve_gele` compterait aussi le gel de la demande : on lit `ent_dis_gel` seul.
                "SELECT (SELECT count(*) FROM cons_gel
                          WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3 AND leve_le IS NULL
                            AND NOT (motif = 'demande_droit' AND reference_id = $4))
                        + CASE WHEN $2 = 'eleve' AND EXISTS (SELECT 1 FROM ent_dis_gel
                              WHERE etablissement_id = $1 AND eleve_id = $3 AND leve_le IS NULL)
                          THEN 1 ELSE 0 END",
            )
            .bind(etab)
            .bind(&ot)
            .bind(oi)
            .bind(demande)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await?;
            if autres > 0 {
                self.marquer(etab, id, "refuse", Some("gele")).await?;
                cr.refuses_geles += 1;
                continue;
            }
            match executeur.effacer(etab, &cat, &ot, oi).await {
                Ok(()) => {
                    self.marquer(etab, id, "execute", None).await?;
                    cr.executes += 1;
                }
                Err(raison) => {
                    tracing::warn!(raison, "effacement en échec : repris à la passe suivante");
                    self.marquer(etab, id, "echec", Some("executeur")).await?;
                    cr.echecs += 1;
                }
            }
        }
        if cr.executes + cr.refuses_geles + cr.echecs > 0 {
            self.noter_execution(
                etab,
                "effacement_droit",
                cr.executes,
                cr.refuses_geles + cr.echecs,
            )
            .await?;
        }
        Ok(cr)
    }

    async fn marquer(
        &self,
        etab: Uuid,
        id: Uuid,
        etat: &str,
        raison: Option<&str>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "UPDATE cons_effacement
                SET etat = $3, raison_code = $4, tentatives = tentatives + 1, modifie_le = now(),
                    execute_le = CASE WHEN $3 = 'execute' THEN now() ELSE NULL END
              WHERE etablissement_id = $1 AND id = $2 AND etat <> 'execute'",
        )
        .bind(etab)
        .bind(id)
        .bind(etat)
        .bind(raison)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    async fn noter_execution(
        &self,
        etab: Uuid,
        nature: &str,
        objets: usize,
        erreurs: usize,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO cons_execution (id, etablissement_id, nature, fin_le, objets, erreurs)
             VALUES ($1, $2, $3, now(), $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(nature)
        .bind(i32::try_from(objets).unwrap_or(i32::MAX))
        .bind(i32::try_from(erreurs).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// R-RG22 — rejoue, **avant la réouverture** d'une base restaurée à l'instant `apres`, chaque effacement
    /// exécuté depuis : l'exécuteur est rappelé (idempotent) et la ligne datée `rejoue_le`. Un échec ne
    /// s'ignore pas : l'erreur est renvoyée, la réouverture ne doit pas avoir lieu. Appel système (PRA).
    pub async fn conservation_rejouer_effacements(
        &self,
        etab: Uuid,
        apres: DateTime<Utc>,
        executeur: &dyn ExecuteurEffacement,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes = sqlx::query(
            "SELECT id, categorie_code, objet_type, objet_id FROM cons_effacement
              WHERE etablissement_id = $1 AND etat = 'execute' AND execute_le > $2
              ORDER BY execute_le, id",
        )
        .bind(etab)
        .bind(apres)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut n = 0usize;
        for l in &lignes {
            let id: Uuid = l.try_get("id").map_err(db)?;
            let cat: String = l.try_get("categorie_code").map_err(db)?;
            let ot: String = l.try_get("objet_type").map_err(db)?;
            let oi: Uuid = l.try_get("objet_id").map_err(db)?;
            if executeur.effacer(etab, &cat, &ot, oi).await.is_err() {
                self.noter_execution(etab, "rejeu", n, 1).await?;
                return Err(EntDbError::ConflitDossier(
                    "le rejeu d'un effacement a échoué : ne pas rouvrir la base",
                ));
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query("UPDATE cons_effacement SET rejoue_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await?;
            n += 1;
        }
        self.noter_execution(etab, "rejeu", n, 0).await?;
        Ok(n)
    }

    /// Compteurs du registre des effacements (RGP-284 ; compteurs seulement, R-RG32).
    pub async fn conservation_compteurs_effacements(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<CompteursEffacements, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, ent_auth::Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(
            "SELECT count(*) FILTER (WHERE etat = 'a_executer') AS a,
                    count(*) FILTER (WHERE etat = 'execute') AS e,
                    count(*) FILTER (WHERE etat = 'refuse') AS r,
                    count(*) FILTER (WHERE etat = 'echec') AS f
               FROM cons_effacement WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(CompteursEffacements {
            a_executer: r.try_get("a").map_err(db)?,
            executes: r.try_get("e").map_err(db)?,
            refuses: r.try_get("r").map_err(db)?,
            echecs: r.try_get("f").map_err(db)?,
        })
    }
}
