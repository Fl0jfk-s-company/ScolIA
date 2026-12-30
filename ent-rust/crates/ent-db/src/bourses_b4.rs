//! Socle 26 (bourses), lot B4 : échéances de versement à la famille (`docs/socles/26_BOURSES.md` §6). Migration 2613.
//!
//! Un accord en mode `famille` se verse en **trois échéances**, une par trimestre. Le montant annuel de l'accord se répartit au
//! centime près (le reste va aux premiers trimestres). Génération une seule fois par dossier ; versement = geste daté avec une
//! référence ; échéance versée définitive. L'annulation du dossier annule les échéances encore prévues, jamais celles déjà versées.
//! Droit `bourses.gerer`. Le mode `deduction` n'a pas d'échéance : l'accord se déduit de la facture (lot B3).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Répartit un montant annuel en trois trimestres, au centime près ; le reste va aux premiers trimestres.
pub fn repartir_trimestres(annuel_centimes: i64) -> [i64; 3] {
    let base = annuel_centimes / 3;
    let reste = annuel_centimes % 3;
    [
        base + i64::from(reste > 0),
        base + i64::from(reste > 1),
        base,
    ]
}

#[derive(Debug, Clone, Serialize)]
pub struct EcheanceVue {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub versee_le: Option<NaiveDate>,
    pub reference_versement: Option<String>,
    /// Élève du dossier, rempli par la liste de l'établissement seulement (la comptabilité sait qui payer).
    pub eleve_prenom: Option<String>,
    pub eleve_nom: Option<String>,
}

/// Ce que la famille lit d'une échéance : jamais la référence du versement ni l'agent qui l'a posé.
#[derive(Debug, Clone, Serialize)]
pub struct EcheanceFamilleVue {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_prenom: String,
    pub eleve_nom: String,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub statut_libelle: String,
    pub versee_le: Option<NaiveDate>,
}

pub fn statut_echeance_libelle(statut: &str) -> &'static str {
    match statut {
        "prevue" => "À venir",
        "versee" => "Versée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct VerserEcheance {
    pub versee_le: NaiveDate,
    pub reference: String,
}

const SELECT_ECHEANCE: &str = "SELECT id, dossier_id, trimestre, montant_centimes, statut, versee_le, reference_versement FROM brs_echeance";

fn vue(r: &sqlx::postgres::PgRow) -> EcheanceVue {
    EcheanceVue {
        id: r.get("id"),
        dossier_id: r.get("dossier_id"),
        trimestre: r.get("trimestre"),
        montant_centimes: r.get("montant_centimes"),
        statut: r.get("statut"),
        versee_le: r.get("versee_le"),
        reference_versement: r.get("reference_versement"),
        eleve_prenom: None,
        eleve_nom: None,
    }
}

impl PgEnt {
    /// Génère les trois échéances d'un accord en mode `famille` (une seule fois par dossier).
    pub async fn bourses_echeances_generer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<EcheanceVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query("SELECT eleve_id, statut, mode_versement, montant_annuel_centimes FROM brs_dossier WHERE etablissement_id = $1 AND id = $2 FOR SHARE")
            .bind(etab)
            .bind(dossier)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let statut: String = d.get("statut");
        let mode: Option<String> = d.get("mode_versement");
        let annuel: Option<i64> = d.get("montant_annuel_centimes");
        if statut != "accordee" {
            return Err(refus(
                RefusMetier::Conflit,
                "seul un dossier accordé se verse",
            ));
        }
        if mode.as_deref() != Some("famille") {
            return Err(refus(
                RefusMetier::Conflit,
                "cet accord se déduit de la facture : pas d'échéance de versement",
            ));
        }
        let Some(annuel) = annuel.filter(|m| *m > 0) else {
            return Err(refus(RefusMetier::Invalide, "accord sans montant"));
        };
        let eleve: Uuid = d.get("eleve_id");
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM brs_echeance WHERE etablissement_id = $1 AND dossier_id = $2 LIMIT 1",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "les échéances de ce dossier sont déjà générées",
            ));
        }
        for (i, montant) in repartir_trimestres(annuel).into_iter().enumerate() {
            if montant == 0 {
                continue;
            }
            sqlx::query(
                "INSERT INTO brs_echeance (id, etablissement_id, dossier_id, eleve_id, trimestre, montant_centimes, genere_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(dossier)
            .bind(eleve)
            .bind((i + 1) as i16)
            .bind(montant)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let rows = sqlx::query(&format!(
            "{SELECT_ECHEANCE} WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY trimestre"
        ))
        .bind(etab)
        .bind(dossier)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(vue).collect())
    }

    /// Verse une échéance prévue : date et référence obligatoires ; définitif.
    pub async fn bourses_echeance_verser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        echeance: Uuid,
        cmd: VerserEcheance,
    ) -> Result<EcheanceVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let reference = cmd.reference.trim().to_string();
        if reference.is_empty() || reference.chars().count() > 80 {
            return Err(refus(
                RefusMetier::Invalide,
                "référence du versement : 1 à 80 caractères",
            ));
        }
        self.b0_sans_conflit(etab, acteur, role, "SELECT d.eleve_id FROM brs_echeance x JOIN brs_dossier d ON d.etablissement_id = x.etablissement_id AND d.id = x.dossier_id WHERE x.etablissement_id = $1 AND x.id = $2", echeance).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query("SELECT statut, dossier_id FROM brs_echeance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(echeance)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if cur.get::<String, _>("statut") != "prevue" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette échéance est déjà versée ou annulée",
            ));
        }
        let dossier: Uuid = cur.get("dossier_id");
        let statut: String = sqlx::query_scalar(
            "SELECT statut FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if statut != "accordee" {
            return Err(refus(RefusMetier::Conflit, "le dossier n'est plus accordé"));
        }
        sqlx::query("UPDATE brs_echeance SET statut = 'versee', versee_le = $3, reference_versement = $4, versee_par = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(echeance)
            .bind(cmd.versee_le)
            .bind(&reference)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let row = sqlx::query(&format!(
            "{SELECT_ECHEANCE} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(echeance)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(&row))
    }

    /// Liste des échéances de l'établissement pour la comptabilité, filtrable par état et par trimestre (500 au plus).
    pub async fn bourses_echeances_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        statut: Option<String>,
        trimestre: Option<i16>,
    ) -> Result<Vec<EcheanceVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if statut
            .as_deref()
            .is_some_and(|s| !matches!(s, "prevue" | "versee" | "annulee"))
        {
            return Err(refus(RefusMetier::Invalide, "état d'échéance inconnu"));
        }
        if trimestre.is_some_and(|t| !(1..=3).contains(&t)) {
            return Err(refus(RefusMetier::Invalide, "trimestre : 1 à 3"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT x.id, x.dossier_id, x.trimestre, x.montant_centimes, x.statut, x.versee_le, x.reference_versement,
                    e.prenom AS eleve_prenom, e.nom AS eleve_nom
               FROM brs_echeance x
               LEFT JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND ($2::text IS NULL OR x.statut = $2) AND ($3::smallint IS NULL OR x.trimestre = $3)
              ORDER BY e.nom, e.prenom, x.dossier_id, x.trimestre LIMIT 500",
        )
        .bind(etab)
        .bind(&statut)
        .bind(trimestre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| EcheanceVue {
                eleve_prenom: r.get("eleve_prenom"),
                eleve_nom: r.get("eleve_nom"),
                ..vue(r)
            })
            .collect())
    }

    /// Échéances des enfants dont la personne connectée voit les montants (`ent_brs_montants_visibles`), ou les siennes si élève
    /// majeure. Jamais la référence du versement.
    pub async fn bourses_mes_echeances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EcheanceFamilleVue>, EntDbError> {
        if !matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
        ) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT x.id, x.dossier_id, x.eleve_id, e.prenom, e.nom, x.trimestre, x.montant_centimes, x.statut, x.versee_le
               FROM brs_echeance x
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1
                AND ent_brs_montants_visibles(x.etablissement_id, x.eleve_id, $2)
              ORDER BY e.nom, e.prenom, x.dossier_id, x.trimestre
              LIMIT 200",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| {
                let statut: String = r.get("statut");
                EcheanceFamilleVue {
                    id: r.get("id"),
                    dossier_id: r.get("dossier_id"),
                    eleve_id: r.get("eleve_id"),
                    eleve_prenom: r.get("prenom"),
                    eleve_nom: r.get("nom"),
                    trimestre: r.get("trimestre"),
                    montant_centimes: r.get("montant_centimes"),
                    statut_libelle: statut_echeance_libelle(&statut).to_string(),
                    statut,
                    versee_le: r.get("versee_le"),
                }
            })
            .collect())
    }

    /// Échéances d'un dossier, par trimestre.
    pub async fn bourses_echeances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<EcheanceVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(dossier)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let rows = sqlx::query(&format!(
            "{SELECT_ECHEANCE} WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY trimestre"
        ))
        .bind(etab)
        .bind(dossier)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(vue).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_repartition_est_exacte_au_centime() {
        for annuel in [1, 2, 3, 4, 5, 100_000, 120_001, 120_002, 499_999, 500_000] {
            let t = repartir_trimestres(annuel);
            assert_eq!(t.iter().sum::<i64>(), annuel, "annuel {annuel}");
            assert!(
                t[0] >= t[1] && t[1] >= t[2] && t[0] - t[2] <= 1,
                "écart d'un centime au plus : {t:?}"
            );
        }
        assert_eq!(repartir_trimestres(120_000), [40_000, 40_000, 40_000]);
        assert_eq!(repartir_trimestres(2), [1, 1, 0]);
    }

    #[test]
    fn la_famille_lit_un_libelle_propre_a_chaque_etat() {
        assert_eq!(statut_echeance_libelle("prevue"), "À venir");
        assert_eq!(statut_echeance_libelle("versee"), "Versée");
        assert_eq!(statut_echeance_libelle("x"), "Inconnu");
    }
}
