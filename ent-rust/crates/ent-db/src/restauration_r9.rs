//! Socle 40 (restauration), lot R9 : gaspillage et indicateurs. Pesées des restes, registre des dons, parts EGalim,
//! indicateurs **agrégés** (aucun nom, aucun élève) et diagnostic annuel prérempli (C. env. L. 541-15-3).

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::{
    egalim_valide, grammes_par_convive, information_egalim, pesee_valide, DomainError, GRAMMES_MAX,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct PeseeVue {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub jour: NaiveDate,
    pub nature: String,
    pub grammes: i32,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DonVue {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub association: String,
    pub grammes: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct EgalimVue {
    pub annee: i16,
    pub durable_dixiemes: i32,
    pub bio_dixiemes: i32,
    pub source: String,
    /// Texte d'information annuelle des convives, prêt à diffuser.
    pub information: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IndicateursRepas {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub repas_servis: i64,
    /// `(nature, grammes)`.
    pub grammes_par_nature: Vec<(String, i64)>,
    pub grammes_total: i64,
    /// Sur les seuls services pesés.
    pub grammes_par_repas: Option<i64>,
    pub repas_prevus_compares: i64,
    pub repas_servis_compares: i64,
    pub reservations: i64,
    pub reservations_non_honorees: i64,
    pub dons_grammes: i64,
}

impl IndicateursRepas {
    /// Diagnostic du gaspillage prérempli (RES-222) : à compléter avec les actions menées.
    pub fn diagnostic(&self) -> String {
        let mut t = format!(
            "Diagnostic du gaspillage alimentaire, du {} au {}\nRepas servis : {}\nRestes pesés : {} kg\n",
            self.du.format("%d/%m/%Y"),
            self.au.format("%d/%m/%Y"),
            self.repas_servis,
            self.grammes_total / 1000
        );
        for (n, g) in &self.grammes_par_nature {
            t.push_str(&format!("- {n} : {} kg\n", g / 1000));
        }
        match self.grammes_par_repas {
            Some(g) => t.push_str(&format!(
                "Restes par repas servi (services pesés) : {g} g\n"
            )),
            None => t.push_str("Restes par repas servi : aucune pesée exploitable.\n"),
        }
        t.push_str(&format!(
            "Écart prévu / servi : {} prévus, {} servis\nRéservations non honorées : {} sur {}\nDons : {} kg\n\
             Actions menées et prévues : à compléter.\n",
            self.repas_prevus_compares,
            self.repas_servis_compares,
            self.reservations_non_honorees,
            self.reservations,
            self.dons_grammes / 1000
        ));
        t
    }
}

fn periode(du: NaiveDate, au: NaiveDate) -> Result<(), EntDbError> {
    if au < du || (au - du).num_days() > 366 {
        return Err(EntDbError::Refus(
            RefusMetier::Invalide,
            "période invalide (un an au plus)",
        ));
    }
    Ok(())
}

impl PgEnt {
    /// Saisit une pesée de fin de service (RES-220).
    #[allow(clippy::too_many_arguments)]
    pub async fn repas_pesee_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        nature: &str,
        grammes: i32,
    ) -> Result<Uuid, EntDbError> {
        Self::exiger_self(role)?;
        if !pesee_valide(nature, grammes) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "nature ou poids de la pesée invalide",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "INSERT INTO ent_repas_pesee (id, etablissement_id, activite_id, jour, nature, grammes, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .bind(nature)
        .bind(grammes)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        match r {
            Ok(_) => {}
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(EntDbError::Domain(DomainError::NotFound));
            }
            Err(e) => return Err(db(e)),
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Annule une pesée saisie par erreur : la ligne reste.
    pub async fn repas_pesee_annuler_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        pesee: Uuid,
    ) -> Result<(), EntDbError> {
        Self::exiger_self(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repas_pesee SET annule_le = now(), annule_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(pesee)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn repas_pesees_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<PeseeVue>, EntDbError> {
        Self::exiger_self(role)?;
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT id, activite_id, jour, nature, grammes, cree_le FROM ent_repas_pesee
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND annule_le IS NULL
              ORDER BY jour DESC, cree_le DESC",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| PeseeVue {
            id: r.get("id"),
            activite_id: r.get("activite_id"),
            jour: r.get("jour"),
            nature: r.get("nature"),
            grammes: r.get("grammes"),
            cree_le: r.get("cree_le"),
        })
        .collect())
    }

    /// Registre des dons (RES-223), facultatif.
    pub async fn repas_don_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        jour: NaiveDate,
        association: &str,
        grammes: i32,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        let association = association.trim();
        if association.is_empty()
            || association.chars().count() > 200
            || !(1..=GRAMMES_MAX).contains(&grammes)
        {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "association ou poids du don invalide",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_don (id, etablissement_id, jour, association, grammes, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(jour)
        .bind(association)
        .bind(grammes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn repas_dons_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<DonVue>, EntDbError> {
        Self::exiger_restauration(role)?;
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT id, jour, association, grammes FROM ent_repas_don
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 ORDER BY jour DESC, cree_le DESC",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| DonVue {
            id: r.get("id"),
            jour: r.get("jour"),
            association: r.get("association"),
            grammes: r.get("grammes"),
        })
        .collect())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn repas_egalim_poser_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        annee: i16,
        durable_dixiemes: i32,
        bio_dixiemes: i32,
        source: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        if !(2020..=2100).contains(&annee)
            || !egalim_valide(durable_dixiemes, bio_dixiemes)
            || !matches!(source, "achats" | "teledeclaration")
        {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "année, parts ou source invalides (la part bio est comprise dans la part durable)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_egalim (id, etablissement_id, annee, durable_dixiemes, bio_dixiemes, source, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, annee) DO UPDATE SET durable_dixiemes = EXCLUDED.durable_dixiemes,
                 bio_dixiemes = EXCLUDED.bio_dixiemes, source = EXCLUDED.source, saisi_par = EXCLUDED.saisi_par,
                 modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(durable_dixiemes)
        .bind(bio_dixiemes)
        .bind(source)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn repas_egalim_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<EgalimVue>, EntDbError> {
        Self::exiger_self(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT annee, durable_dixiemes, bio_dixiemes, source FROM ent_repas_egalim
              WHERE etablissement_id = $1 ORDER BY annee DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| {
            let (annee, d, b): (i16, i32, i32) = (
                r.get("annee"),
                r.get("durable_dixiemes"),
                r.get("bio_dixiemes"),
            );
            EgalimVue {
                annee,
                durable_dixiemes: d,
                bio_dixiemes: b,
                source: r.get("source"),
                information: information_egalim(i32::from(annee), d, b),
            }
        })
        .collect())
    }

    /// Indicateurs d'une période (RES-221) : des nombres, jamais de nom.
    pub async fn repas_indicateurs_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<IndicateursRepas, EntDbError> {
        Self::exiger_restauration(role)?;
        periode(du, au)?;
        let aujourdhui = domain_eleve::horloge::date_paris(maintenant);
        // Un repas servi est le comptage de fin de service s'il est saisi, sinon le nombre de passages.
        const SERVIS: &str = "WITH p AS (
                 SELECT activite_id, jour, count(*) AS n FROM ent_repas_passage
                  WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND NOT annule GROUP BY 1, 2),
             s AS (SELECT activite_id, jour, servis FROM ent_repas_servi
                  WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3),
             t AS (SELECT activite_id, jour, COALESCE(s.servis::bigint, p.n) AS n
                     FROM p FULL JOIN s USING (activite_id, jour))";
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etab)
            .await
            .map_err(db)?;
        let repas_servis: i64 = sqlx::query_scalar(&format!(
            "{SERVIS} SELECT COALESCE(SUM(n), 0)::bigint FROM t"
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let pese = sqlx::query(&format!(
            "{SERVIS}, g AS (SELECT activite_id, jour, SUM(grammes)::bigint AS g FROM ent_repas_pesee
                              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND annule_le IS NULL GROUP BY 1, 2)
             SELECT COALESCE(SUM(g.g), 0)::bigint AS g, COALESCE(SUM(t.n), 0)::bigint AS n
               FROM g JOIN t USING (activite_id, jour)"
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (g_pese, n_pese): (i64, i64) = (pese.get("g"), pese.get("n"));
        let par_nature: Vec<(String, i64)> = sqlx::query_as(
            "SELECT nature, SUM(grammes)::bigint FROM ent_repas_pesee
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND annule_le IS NULL
              GROUP BY nature ORDER BY nature",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let compare = sqlx::query(
            "SELECT COALESCE(SUM(x.prevu), 0)::bigint AS prevu, COALESCE(SUM(x.servis), 0)::bigint AS servis FROM (
                 SELECT s.servis, (SELECT p.total FROM ent_repas_prevision p
                                    WHERE p.etablissement_id = s.etablissement_id AND p.activite_id = s.activite_id
                                      AND p.jour = s.jour AND p.instant IN ('j_moins_1', 'j0')
                                    ORDER BY p.instant DESC LIMIT 1) AS prevu
                   FROM ent_repas_servi s WHERE s.etablissement_id = $1 AND s.jour BETWEEN $2 AND $3
             ) x WHERE x.prevu IS NOT NULL",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let resa = sqlx::query(
            "SELECT count(*) AS total,
                    count(*) FILTER (WHERE NOT EXISTS (
                        SELECT 1 FROM ent_repas_passage p
                         WHERE p.etablissement_id = r.etablissement_id AND p.eleve_id = r.eleve_id
                           AND p.activite_id = r.activite_id AND p.jour = r.jour AND NOT p.annule)) AS manquees
               FROM ent_repas_reservation r
              WHERE r.etablissement_id = $1 AND r.jour BETWEEN $2 AND $3 AND r.jour < $4 AND r.annule_le IS NULL",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(aujourdhui)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let dons_grammes: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(grammes), 0)::bigint FROM ent_repas_don
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(IndicateursRepas {
            du,
            au,
            repas_servis,
            grammes_total: par_nature.iter().map(|(_, g)| g).sum(),
            grammes_par_nature: par_nature,
            grammes_par_repas: grammes_par_convive(g_pese, n_pese),
            repas_prevus_compares: compare.get("prevu"),
            repas_servis_compares: compare.get("servis"),
            reservations: resa.get("total"),
            reservations_non_honorees: resa.get("manquees"),
            dons_grammes,
        })
    }
}
