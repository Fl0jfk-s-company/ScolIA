//! **Effacements accordés** (socle 27, palier G6c ; `27_RGPD_ARCHIVES.md` §8.3, RGP-157, RGP-158, R-RG22).
//!
//! La **décision** d'effacer est prise par la direction (G3a, `droits.arbitrer`) ; ce module en porte
//! l'**exécution**, par les socles propriétaires derrière un port ([`ExecuteurEffacement`]) :
//!
//! * le socle propriétaire (ou le guichet) **planifie** les objets à effacer pour une demande dont le droit
//!   « effacement » est accordé ou partiel ; sans décision accordée, rien n'est planifié ;
//! * **une autre personne valide** ce qui a été préparé (`droits.arbitrer`) : sans elle, la passe ignore la ligne et la base
//!   refuse son exécution ;
//! * la passe d'exécution est **idempotente** et reprenable : un échec laisse la ligne à retenter (cinq
//!   tentatives), un succès est une **preuve** que la base refuse de modifier ou de supprimer ;
//! * un objet porteur d'un **autre gel** que celui de sa propre demande n'est pas effacé (contentieux,
//!   créance ouverte, signalement) : la ligne passe « refusé » avec la raison `gele` ; la gel de la demande
//!   elle-même ne bloque pas son effacement ; une autre demande ouverte sur la même personne le bloque ;
//! * gel, demandes et décision sont relus **sous verrou, dans la transaction de l'effacement** : la pose d'un gel et la
//!   destruction s'attendent l'une l'autre, jamais de gel posé sur une donnée en cours de destruction ;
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
use sqlx::{PgConnection, Row};
use std::future::Future;
use std::pin::Pin;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Nombre maximal de tentatives avant de laisser une ligne en échec pour un humain.
pub const TENTATIVES_MAX: i32 = 5;

pub type PortFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Exécuteur d'un socle propriétaire. **Idempotent** : effacer un objet déjà effacé réussit. Il écrit dans la transaction
/// reçue, celle qui tient le verrou et la preuve : une erreur annule tout.
pub trait ExecuteurEffacement: Sync {
    fn effacer<'a>(
        &'a self,
        conn: &'a mut PgConnection,
        etab: Uuid,
        categorie: &'a str,
        objet_type: &'a str,
        objet_id: Uuid,
    ) -> PortFuture<'a>;
}

/// Verrou exclusif de ce qui détruit : la pose d'un gel ou l'arrivée d'une demande attend, ou est attendue. L'attente est
/// bornée : mieux vaut réessayer plus tard que retenir l'établissement.
pub(crate) async fn verrouiller_destruction(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("SELECT set_config('lock_timeout', '15s', true)")
        .execute(&mut *c)
        .await
        .map_err(db)?;
    sqlx::query("SELECT cons_verrou_destruction($1)")
        .bind(etab)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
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

enum Issue {
    Execute,
    Refuse,
    DejaTraite,
}

/// Appelle l'exécuteur en désignant la ligne en cours : les gardes de la base n'admettent la suppression que pour elle.
async fn effacer_dans(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    cat: &str,
    ot: &str,
    oi: Uuid,
    executeur: &dyn ExecuteurEffacement,
) -> Result<(), EntDbError> {
    sqlx::query("SELECT set_config('ent.effacement_rgpd', $1, true)")
        .bind(id.to_string())
        .execute(&mut *c)
        .await
        .map_err(db)?;
    executeur
        .effacer(c, etab, cat, ot, oi)
        .await
        .map_err(|raison| {
            tracing::warn!(raison, objet_type = ot, "exécuteur d'effacement en échec");
            EntDbError::ConflitDossier("l'effacement a échoué : rien n'a été changé")
        })
}

async fn marquer(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    etat: &str,
    raison: Option<&str>,
) -> Result<(), EntDbError> {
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
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Planifie l'effacement d'objets pour une demande de droit. Appel système (socle propriétaire). Refusé si le droit
    /// « effacement » de la demande n'est pas **accordé** ou **partiel**. Idempotent ; replanifier un objet « refusé » (gel levé
    /// depuis) ou « annulé » le remet à exécuter, à valider de nouveau. Renvoie le nombre de lignes créées ou rouvertes.
    pub async fn conservation_planifier_effacements(
        &self,
        etab: Uuid,
        demande_id: Uuid,
        objets: Vec<ObjetAEffacer>,
    ) -> Result<usize, EntDbError> {
        self.planifier_effacements(etab, demande_id, objets, None)
            .await
    }

    pub(crate) async fn planifier_effacements(
        &self,
        etab: Uuid,
        demande_id: Uuid,
        objets: Vec<ObjetAEffacer>,
        prepare_par: Option<Uuid>,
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
                "INSERT INTO cons_effacement (id, etablissement_id, demande_id, categorie_code, objet_type, objet_id, prepare_par_compte_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 ON CONFLICT (etablissement_id, demande_id, categorie_code, objet_type, objet_id)
                 DO UPDATE SET etat = 'a_executer', raison_code = NULL, tentatives = 0, modifie_le = now(),
                               prepare_par_compte_id = EXCLUDED.prepare_par_compte_id, valide_par_compte_id = NULL, valide_le = NULL,
                               annule_par_compte_id = NULL, annule_motif = NULL
                    WHERE cons_effacement.etat IN ('refuse', 'annule')",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(demande_id)
            .bind(&o.categorie)
            .bind(&o.objet_type)
            .bind(o.objet_id)
            .bind(prepare_par)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            n += r.rows_affected() as usize;
        }
        tx.commit().await?;
        Ok(n)
    }

    /// Valide les effacements préparés d'une demande (droit `droits.arbitrer`) : une autre personne que celle qui les a
    /// préparés. Rien n'est effacé ici. Renvoie le nombre de lignes validées.
    pub async fn conservation_valider_effacements(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande_id: Uuid,
    ) -> Result<usize, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, ent_auth::Action::DroitsArbitrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Une fiche de personne identifie celui qui valide : deux comptes de la même personne n'en font pas deux.
        let personne: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 AND fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Forbidden)?;
        let lignes: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT e.id, e.prepare_par_compte_id,
                    (SELECT COALESCE(p.fusionnee_dans, p.id) FROM ent_personne p
                      WHERE p.etablissement_id = e.etablissement_id AND p.user_id = e.prepare_par_compte_id)
               FROM cons_effacement e
              WHERE e.etablissement_id = $1 AND e.demande_id = $2 AND e.etat IN ('a_executer', 'echec') AND e.valide_le IS NULL
              ORDER BY e.id FOR UPDATE",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "aucun effacement préparé à valider",
            ));
        }
        if lignes
            .iter()
            .any(|(_, par, p)| *par == Some(acteur) || *p == Some(personne))
        {
            return Err(EntDbError::ConflitDossier(
                "la personne qui a préparé l'effacement ne le valide pas : une seconde personne est exigée",
            ));
        }
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
        sqlx::query(
            "UPDATE cons_effacement SET valide_par_compte_id = $3, valide_le = now(), tentatives = 0, modifie_le = now()
              WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(ids.len())
    }

    /// RGP-158 — exécute les effacements **validés**. Appel système (tâche de fond).
    pub async fn conservation_executer_effacements(
        &self,
        etab: Uuid,
        executeur: &dyn ExecuteurEffacement,
    ) -> Result<CompteRenduEffacements, EntDbError> {
        self.executer_effacements(etab, None, executeur).await
    }

    pub(crate) async fn executer_effacements(
        &self,
        etab: Uuid,
        demande: Option<Uuid>,
        executeur: &dyn ExecuteurEffacement,
    ) -> Result<CompteRenduEffacements, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM cons_effacement
              WHERE etablissement_id = $1 AND etat IN ('a_executer', 'echec') AND tentatives < $2 AND valide_le IS NOT NULL
                AND ($3::uuid IS NULL OR demande_id = $3)
              ORDER BY cree_le, id LIMIT 500",
        )
        .bind(etab)
        .bind(TENTATIVES_MAX)
        .bind(demande)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut cr = CompteRenduEffacements::default();
        for (id,) in lignes {
            match self.executer_effacement(etab, id, executeur).await {
                Ok(Issue::Execute) => cr.executes += 1,
                Ok(Issue::Refuse) => cr.refuses_geles += 1,
                Ok(Issue::DejaTraite) => {}
                // Transaction annulée en entier : la ligne reste à refaire, l'échec est compté à part.
                Err(e) => {
                    tracing::warn!(error = %e, "effacement en échec : repris à la passe suivante");
                    let mut tx = TenantTx::begin(self.pool(), etab).await?;
                    marquer(&mut tx, etab, id, "echec", Some("executeur")).await?;
                    tx.commit().await?;
                    cr.echecs += 1;
                }
            }
        }
        if cr.executes > 0 {
            // Tout de suite hors de la base (R-RG22) ; une panne du stockage est reprise par la tâche de fond.
            if let Err(e) = self.conservation_copier_registre(etab).await {
                tracing::warn!(etablissement = %etab, erreur = %e, "registre des suppressions non copié, repris par la tâche");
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

    /// Un effacement : verrou, relecture, destruction et preuve dans une seule transaction.
    async fn executer_effacement(
        &self,
        etab: Uuid,
        id: Uuid,
        executeur: &dyn ExecuteurEffacement,
    ) -> Result<Issue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        verrouiller_destruction(&mut tx, etab).await?;
        let ligne: Option<(Uuid, String, String, Uuid)> = sqlx::query_as(
            "SELECT demande_id, categorie_code, objet_type, objet_id FROM cons_effacement
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('a_executer', 'echec') AND valide_le IS NOT NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((demande, cat, ot, oi)) = ligne else {
            return Ok(Issue::DejaTraite);
        };
        let blocage: Option<String> =
            sqlx::query_scalar("SELECT cons_effacement_blocage($1, $2, $3, $4)")
                .bind(etab)
                .bind(demande)
                .bind(&ot)
                .bind(oi)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if let Some(raison) = blocage {
            marquer(&mut tx, etab, id, "refuse", Some(&raison)).await?;
            tx.commit().await?;
            return Ok(Issue::Refuse);
        }
        effacer_dans(&mut tx, etab, id, &cat, &ot, oi, executeur).await?;
        marquer(&mut tx, etab, id, "execute", None).await?;
        tx.commit().await?;
        Ok(Issue::Execute)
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
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            if effacer_dans(&mut tx, etab, id, &cat, &ot, oi, executeur)
                .await
                .is_err()
            {
                drop(tx);
                self.noter_execution(etab, "rejeu", n, 1).await?;
                return Err(EntDbError::ConflitDossier(
                    "le rejeu d'un effacement a échoué : ne pas rouvrir la base",
                ));
            }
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
