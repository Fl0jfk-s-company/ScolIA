//! Socle 26 (bourses), lot B4 : versement de la bourse à la famille en trois échéances trimestrielles.
//!
//! La base crée les trois échéances quand un dossier est accordé en mode `famille` (migration 2523) : ici, la comptabilité
//! (`bourses.gerer`) lit les échéances et note qu'une échéance a été versée (date, référence de virement) ; la famille lit les
//! siennes. Aucun montant ne se recalcule : il se lit sur l'échéance. Le rapprochement bancaire relève du socle 25.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const LISTE_MAX: i64 = 1000;
pub const STATUTS_ECHEANCE: [&str; 3] = ["prevue", "versee", "annulee"];

pub fn libelle_statut_echeance(statut: &str) -> &'static str {
    match statut {
        "prevue" => "À verser",
        "versee" => "Versée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

/// Une échéance telle que la comptabilité la lit (identité comprise : il faut savoir à qui verser).
#[derive(Debug, Clone, Serialize)]
pub struct EcheanceVue {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub annee_scolaire: String,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub statut_libelle: String,
    pub versee_le: Option<NaiveDate>,
    pub reference_versement: Option<String>,
}

/// Une échéance telle que la famille la lit.
#[derive(Debug, Clone, Serialize)]
pub struct EcheanceFamilleVue {
    pub eleve_prenom: String,
    pub annee_scolaire: String,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub statut_libelle: String,
    pub versee_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VerserEcheance {
    pub versee_le: NaiveDate,
    pub reference_versement: String,
}

/// Règle pure : le versement ne se date pas dans le futur (`jour` = aujourd'hui) ; la référence est une ligne de 1 à 60 signes.
pub fn versement_valide(cmd: &VerserEcheance, jour: NaiveDate) -> bool {
    cmd.versee_le <= jour && texte_ligne(&cmd.reference_versement, 1, 60)
}

const SELECT_ECHEANCE: &str = "SELECT x.id, x.dossier_id, x.eleve_id, e.nom, e.prenom, c.annee_scolaire, x.trimestre, x.montant_centimes,
        x.statut, x.versee_le, x.reference_versement
   FROM brs_echeance x
   JOIN brs_dossier d ON d.etablissement_id = x.etablissement_id AND d.id = x.dossier_id
   JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
   JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id";

fn vue(r: &sqlx::postgres::PgRow) -> EcheanceVue {
    let statut: String = r.get("statut");
    EcheanceVue {
        id: r.get("id"),
        dossier_id: r.get("dossier_id"),
        eleve_id: r.get("eleve_id"),
        eleve_nom: r.get("nom"),
        eleve_prenom: r.get("prenom"),
        annee_scolaire: r.get("annee_scolaire"),
        trimestre: r.get("trimestre"),
        montant_centimes: r.get("montant_centimes"),
        statut_libelle: libelle_statut_echeance(&statut).to_string(),
        statut,
        versee_le: r.get("versee_le"),
        reference_versement: r.get("reference_versement"),
    }
}

impl PgEnt {
    /// Échéances de l'établissement, filtrées par état (`prevue`, `versee`, `annulee`) et par trimestre (1 à 3), les plus anciennes d'abord.
    pub async fn bourses_echeances_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, statut: Option<&str>, trimestre: Option<i16>) -> Result<Vec<EcheanceVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if statut.is_some_and(|s| !STATUTS_ECHEANCE.contains(&s)) || trimestre.is_some_and(|t| !(1..=3).contains(&t)) {
            return Err(refus(RefusMetier::Invalide, "état ou trimestre inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "{SELECT_ECHEANCE}
              WHERE x.etablissement_id = $1 AND ($2::text IS NULL OR x.statut = $2) AND ($3::smallint IS NULL OR x.trimestre = $3)
              ORDER BY c.annee_scolaire DESC, x.trimestre, e.nom, e.prenom LIMIT $4"
        ))
        .bind(etab)
        .bind(statut)
        .bind(trimestre)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(vue).collect())
    }

    /// Note qu'une échéance a été versée à la famille. Une échéance versée ou annulée ne change plus (la base le garde aussi).
    pub async fn bourses_echeance_verser_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, cmd: VerserEcheance) -> Result<EcheanceVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(&mut *tx).await.map_err(db)?;
        if !versement_valide(&cmd, jour) {
            return Err(refus(RefusMetier::Invalide, "date future ou référence de virement invalide"));
        }
        let statut: String = sqlx::query_scalar("SELECT statut FROM brs_echeance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "prevue" {
            return Err(refus(RefusMetier::Conflit, "cette échéance n'est plus à verser"));
        }
        sqlx::query("UPDATE brs_echeance SET statut = 'versee', versee_le = $3, reference_versement = btrim($4), versee_par = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(cmd.versee_le)
            .bind(&cmd.reference_versement)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r = sqlx::query(&format!("{SELECT_ECHEANCE} WHERE x.etablissement_id = $1 AND x.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(&r))
    }

    /// Échéances des enfants de la personne connectée (parent avec autorité ou payeur, élève majeur).
    pub async fn bourses_mes_echeances_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<EcheanceFamilleVue>, EntDbError> {
        if !matches!(ent_auth::Role::parse(role), Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "SELECT e.prenom, c.annee_scolaire, x.trimestre, x.montant_centimes, x.statut, x.versee_le
               FROM brs_echeance x
               JOIN brs_dossier d ON d.etablissement_id = x.etablissement_id AND d.id = x.dossier_id
               JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND {}
              ORDER BY c.annee_scolaire DESC, e.prenom, x.trimestre LIMIT 200",
            crate::bourses_b6::LIEN_FAMILLE
        ))
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let statut: String = r.get("statut");
                EcheanceFamilleVue {
                    eleve_prenom: r.get("prenom"),
                    annee_scolaire: r.get("annee_scolaire"),
                    trimestre: r.get("trimestre"),
                    montant_centimes: r.get("montant_centimes"),
                    statut_libelle: libelle_statut_echeance(&statut).to_string(),
                    statut,
                    versee_le: r.get("versee_le"),
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_versement_ne_se_date_pas_dans_le_futur_et_porte_une_reference() {
        let jour = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        let ok = |d, r: &str| versement_valide(&VerserEcheance { versee_le: d, reference_versement: r.into() }, jour);
        assert!(ok(jour, "VIR-2026-001"));
        assert!(!ok(jour.succ_opt().unwrap(), "VIR-2026-001"));
        assert!(!ok(jour, "  "));
        assert!(!ok(jour, "a\nb"));
        assert!(!ok(jour, &"x".repeat(61)));
        assert_eq!(libelle_statut_echeance("prevue"), "À verser");
    }
}
