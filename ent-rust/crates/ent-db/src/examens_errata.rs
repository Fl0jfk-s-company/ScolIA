//! Socle 38 examens, EXA-422 « erratum reçu en salle » (`38_EXAMENS.md` §20.10). Migration 2776.
//!
//! - **Publier** (gestion, `examens.session_gerer`) : une correction du sujet, numérotée par épreuve, qui ne se modifie jamais
//!   (une erreur se corrige par un nouvel erratum). Elle émet `examens.erratum` pour les surveillants (notification).
//! - **Recevoir** : les personnes affectées à une salle de l'épreuve (surveillant, secrétaire, lecteur, appariteur, responsable de
//!   salle) lisent les errata de **leurs** épreuves et accusent réception ; l'accusé est unique et rejouable sans effet.
//! - **Suivre** : la gestion voit, par erratum, combien de personnes sur les attendues l'ont lu (jamais le contenu d'une copie).
//!
//! Aucune donnée de candidat dans un erratum (R-EX12 : les mesures d'aménagement n'y figurent jamais).

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ERRATUM: &str = "examens.erratum";
}

pub const TEXTE_MAX: usize = 600;

#[derive(Debug, Clone, Serialize)]
pub struct ErratumVue {
    pub id: Uuid,
    pub epreuve_id: Uuid,
    pub libelle_epreuve: String,
    pub numero: i16,
    pub texte: String,
    pub publie_le: DateTime<Utc>,
    /// Vrai si la personne connectée a accusé réception.
    pub lu: bool,
    /// Gestion seulement : personnes qui ont lu, et personnes affectées à l'épreuve (attendues).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nb_lus: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nb_attendus: Option<i64>,
}

type Ligne = (Uuid, Uuid, String, i16, String, DateTime<Utc>, bool);

fn vue(l: Ligne, nb: Option<(i64, i64)>) -> ErratumVue {
    ErratumVue {
        id: l.0,
        epreuve_id: l.1,
        libelle_epreuve: l.2,
        numero: l.3,
        texte: l.4,
        publie_le: l.5,
        lu: l.6,
        nb_lus: nb.map(|n| n.0),
        nb_attendus: nb.map(|n| n.1),
    }
}

impl PgEnt {
    /// Vrai si `acteur` est affecté (surveillance ou responsable) à une salle de l'épreuve.
    async fn exa_affecte_epreuve(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        epreuve: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_salle s WHERE s.etablissement_id = $1 AND s.epreuve_id = $3 AND (s.responsable_user_id = $2
                 OR EXISTS (SELECT 1 FROM ent_exa_surveillance x WHERE x.etablissement_id = s.etablissement_id AND x.salle_epreuve_id = s.id AND x.user_id = $2)))")
            .bind(etab).bind(acteur).bind(epreuve).fetch_one(conn).await.map_err(db)
    }

    /// Publie un erratum (gestion). Le texte est limité à 600 caractères ; l'épreuve doit être prévue.
    pub async fn examens_erratum_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        texte: &str,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Rédigez l'erratum en 600 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le verrou de l'épreuve sérialise la numérotation.
        let etat: Option<String> = sqlx::query_scalar("SELECT etat FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(epreuve).fetch_optional(&mut *tx).await.map_err(db)?;
        if etat.ok_or_else(introuvable)? != "prevue" {
            return Err(refus(
                RefusMetier::Conflit,
                "L'épreuve n'est plus prévue : aucun erratum.",
            ));
        }
        let numero: i16 = sqlx::query_scalar("SELECT (COALESCE(MAX(numero), 0) + 1)::smallint FROM ent_exa_erratum WHERE etablissement_id = $1 AND epreuve_id = $2")
            .bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        if numero > 99 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cent errata publiés : contactez le responsable des examens.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_erratum (id, etablissement_id, epreuve_id, numero, texte, publie_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(epreuve).bind(numero).bind(texte).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::ERRATUM, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Errata d'une épreuve, du plus récent au plus ancien : la gestion (avec le suivi de lecture) ou une personne affectée à l'épreuve.
    pub async fn examens_errata_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<ErratumVue>, EntDbError> {
        let gestion = match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !gestion
            && !self
                .exa_affecte_epreuve(&mut tx, etab, acteur, epreuve)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT a.id, a.epreuve_id, ep.libelle, a.numero, a.texte, a.publie_le,
                    EXISTS (SELECT 1 FROM ent_exa_erratum_lu u WHERE u.etablissement_id = a.etablissement_id AND u.erratum_id = a.id AND u.user_id = $3)
               FROM ent_exa_erratum a JOIN ent_exa_epreuve ep ON ep.etablissement_id = a.etablissement_id AND ep.id = a.epreuve_id
              WHERE a.etablissement_id = $1 AND a.epreuve_id = $2 ORDER BY a.numero DESC LIMIT 100")
            .bind(etab).bind(epreuve).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        let suivi = if gestion {
            Some(suivi_lecture(&mut tx, etab, epreuve).await?)
        } else {
            None
        };
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|x| {
                let nb = suivi.as_ref().map(|(attendus, lus)| {
                    (
                        lus.iter().find(|(id, _)| *id == x.0).map_or(0, |p| p.1),
                        *attendus,
                    )
                });
                vue(x, nb)
            })
            .collect())
    }

    /// Errata reçus en salle : ceux des épreuves où l'on est affecté (épreuves prévues, jusqu'à la veille), les non lus d'abord.
    pub async fn examens_mes_errata_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<ErratumVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT a.id, a.epreuve_id, ep.libelle, a.numero, a.texte, a.publie_le,
                    EXISTS (SELECT 1 FROM ent_exa_erratum_lu u WHERE u.etablissement_id = a.etablissement_id AND u.erratum_id = a.id AND u.user_id = $2) AS lu
               FROM ent_exa_erratum a
               JOIN ent_exa_epreuve ep ON ep.etablissement_id = a.etablissement_id AND ep.id = a.epreuve_id AND ep.etat = 'prevue'
              WHERE a.etablissement_id = $1
                AND EXISTS (SELECT 1 FROM ent_exa_salle s WHERE s.etablissement_id = a.etablissement_id AND s.epreuve_id = a.epreuve_id
                              AND s.fin_prevue >= now() - interval '1 day'
                              AND (s.responsable_user_id = $2 OR EXISTS (SELECT 1 FROM ent_exa_surveillance x
                                    WHERE x.etablissement_id = s.etablissement_id AND x.salle_epreuve_id = s.id AND x.user_id = $2)))
              ORDER BY lu, a.publie_le DESC, a.id LIMIT 200")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|x| vue(x, None)).collect())
    }

    /// Accuse réception d'un erratum (personne affectée à l'épreuve). Rejouable : le second accusé ne change rien.
    pub async fn examens_erratum_lu_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        erratum: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Option<Uuid> = sqlx::query_scalar(
            "SELECT epreuve_id FROM ent_exa_erratum WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(erratum)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let epreuve = epreuve.ok_or_else(introuvable)?;
        if !self
            .exa_affecte_epreuve(&mut tx, etab, acteur, epreuve)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("INSERT INTO ent_exa_erratum_lu (id, etablissement_id, erratum_id, user_id) VALUES ($1, $2, $3, $4)
                     ON CONFLICT (etablissement_id, erratum_id, user_id) DO NOTHING")
            .bind(Uuid::new_v4()).bind(etab).bind(erratum).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// (nombre de personnes attendues, [(erratum, nombre de lectures)]) pour une épreuve.
async fn suivi_lecture(
    conn: &mut PgConnection,
    etab: Uuid,
    epreuve: Uuid,
) -> Result<(i64, Vec<(Uuid, i64)>), EntDbError> {
    let attendus: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT p) FROM (
            SELECT s.responsable_user_id AS p FROM ent_exa_salle s WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 AND s.responsable_user_id IS NOT NULL
            UNION ALL
            SELECT x.user_id FROM ent_exa_surveillance x JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
             WHERE x.etablissement_id = $1 AND s.epreuve_id = $2) t")
        .bind(etab).bind(epreuve).fetch_one(&mut *conn).await.map_err(db)?;
    let lus: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT u.erratum_id, COUNT(*) FROM ent_exa_erratum_lu u JOIN ent_exa_erratum a ON a.etablissement_id = u.etablissement_id AND a.id = u.erratum_id
          WHERE u.etablissement_id = $1 AND a.epreuve_id = $2 GROUP BY u.erratum_id")
        .bind(etab).bind(epreuve).fetch_all(conn).await.map_err(db)?;
    Ok((attendus, lus))
}
