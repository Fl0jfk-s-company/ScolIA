//! Socle 40 (restauration), lot R12 : public et hygiène. Plats témoins, relevés de température (avec l'action
//! corrective quand le seuil est dépassé), rapprochement mensuel avec le prestataire (RES-189, RES-238) et état
//! des droits constatés pour la saisie dans Op@le (RES-218, FX-74) : les **factures émises** de la restauration.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::{temoin_conserve_jusqu_au, temperature_conforme, DomainError};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::voyages::champ_csv;

#[derive(Debug, Clone, Serialize)]
pub struct TemoinVue {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub jour: NaiveDate,
    pub libelle: String,
    pub conserve_jusqu_au: NaiveDate,
    pub elimine_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TemperatureVue {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub point: String,
    pub equipement: String,
    pub dixiemes: i32,
    pub conforme: bool,
    pub action_corrective: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RapprochementVue {
    pub mois: NaiveDate,
    /// Repas comptés au self (comptage de fin de service, sinon passages).
    pub repas_comptes: i64,
    pub repas_factures: Option<i32>,
    /// Positif : le prestataire facture plus que le servi.
    pub ecart: Option<i64>,
    pub valide: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DroitConstate {
    pub facture: String,
    pub emise_le: NaiveDate,
    pub eleve: String,
    pub libelle: String,
    pub quantite: i32,
    pub montant_centimes: i64,
}

fn refus(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

fn premier_du_mois(j: NaiveDate) -> NaiveDate {
    j.with_day(1).unwrap_or(j)
}

/// Le tableau des droits constatés au format tableur.
pub fn droits_constates_csv(lignes: &[DroitConstate]) -> String {
    let mut s =
        String::from("\u{FEFF}facture;date_emission;eleve;libelle;quantite;montant_euros\n");
    for l in lignes {
        let signe = if l.montant_centimes < 0 { "-" } else { "" };
        let a = l.montant_centimes.unsigned_abs();
        s.push_str(&format!(
            "{};{};{};{};{};{signe}{},{:02}\n",
            champ_csv(&l.facture),
            l.emise_le.format("%d/%m/%Y"),
            champ_csv(&l.eleve),
            champ_csv(&l.libelle),
            l.quantite,
            a / 100,
            a % 100
        ));
    }
    s
}

impl PgEnt {
    /// Consigne le plat témoin d'un service (RES-229).
    pub async fn repas_temoin_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        libelle: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_self(role)?;
        let libelle = libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 200 {
            return Err(refus("nom du plat témoin : 1 à 200 caractères"));
        }
        let jours = u32::try_from(self.repas_reglage(etab).await?.temoin_jours).unwrap_or(5);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "INSERT INTO ent_repas_plat_temoin (id, etablissement_id, activite_id, jour, libelle, preleve_par,
                                                conserve_jusqu_au)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .bind(libelle)
        .bind(acteur)
        .bind(temoin_conserve_jusqu_au(jour, jours))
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
        Ok(())
    }

    /// Les plats témoins non éliminés, plus ceux des trente derniers jours.
    pub async fn repas_temoins_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        aujourdhui: NaiveDate,
    ) -> Result<Vec<TemoinVue>, EntDbError> {
        Self::exiger_self(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT id, activite_id, jour, libelle, conserve_jusqu_au, elimine_le FROM ent_repas_plat_temoin
              WHERE etablissement_id = $1 AND (elimine_le IS NULL OR jour >= $2::date - 30)
              ORDER BY jour DESC, cree_le DESC",
        )
        .bind(etab)
        .bind(aujourdhui)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| TemoinVue {
            id: r.get("id"),
            activite_id: r.get("activite_id"),
            jour: r.get("jour"),
            libelle: r.get("libelle"),
            conserve_jusqu_au: r.get("conserve_jusqu_au"),
            elimine_le: r.get("elimine_le"),
        })
        .collect())
    }

    /// Élimination d'un plat témoin : refusée avant la fin de la conservation.
    pub async fn repas_temoin_eliminer_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        temoin: Uuid,
        aujourdhui: NaiveDate,
    ) -> Result<(), EntDbError> {
        Self::exiger_self(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jusqu_au: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT conserve_jusqu_au FROM ent_repas_plat_temoin
              WHERE etablissement_id = $1 AND id = $2 AND elimine_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(temoin)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let jusqu_au = jusqu_au.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if aujourdhui <= jusqu_au {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "le plat témoin se conserve encore",
            ));
        }
        sqlx::query(
            "UPDATE ent_repas_plat_temoin SET elimine_le = now(), elimine_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(temoin)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Relevé de température ; hors seuil, l'action corrective est obligatoire.
    #[allow(clippy::too_many_arguments)]
    pub async fn repas_temperature_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        jour: NaiveDate,
        point: &str,
        equipement: &str,
        dixiemes: i32,
        action_corrective: Option<&str>,
    ) -> Result<bool, EntDbError> {
        Self::exiger_self(role)?;
        let equipement = equipement.trim();
        if equipement.is_empty()
            || equipement.chars().count() > 120
            || !(-500..=1500).contains(&dixiemes)
        {
            return Err(refus("équipement ou température invalide"));
        }
        let reglage = self.repas_reglage(etab).await?;
        let conforme = temperature_conforme(
            point,
            dixiemes,
            reglage.froid_max_dixiemes,
            reglage.chaud_min_dixiemes,
        )
        .ok_or_else(|| refus("point de contrôle inconnu"))?;
        let action = action_corrective.map(str::trim).filter(|a| !a.is_empty());
        if !conforme && action.is_none() {
            return Err(refus(
                "température hors seuil : indiquer l'action corrective",
            ));
        }
        if action.is_some_and(|a| a.chars().count() > 500) {
            return Err(refus("action corrective : 500 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_temperature (id, etablissement_id, jour, point, equipement, dixiemes, conforme,
                                                action_corrective, releve_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(jour)
        .bind(point)
        .bind(equipement)
        .bind(dixiemes)
        .bind(conforme)
        .bind(action)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(conforme)
    }

    pub async fn repas_temperatures_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<TemperatureVue>, EntDbError> {
        Self::exiger_self(role)?;
        if au < du || (au - du).num_days() > 366 {
            return Err(refus("période invalide (un an au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT id, jour, point, equipement, dixiemes, conforme, action_corrective, cree_le
               FROM ent_repas_temperature WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3
              ORDER BY jour DESC, cree_le DESC",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| TemperatureVue {
            id: r.get("id"),
            jour: r.get("jour"),
            point: r.get("point"),
            equipement: r.get("equipement"),
            dixiemes: r.get("dixiemes"),
            conforme: r.get("conforme"),
            action_corrective: r.get("action_corrective"),
            cree_le: r.get("cree_le"),
        })
        .collect())
    }

    /// Compare le servi du mois à la quantité facturée par le prestataire.
    pub async fn repas_rapprochement_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<RapprochementVue, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_lire_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        let mois = premier_du_mois(mois);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let comptes: i64 = sqlx::query_scalar(
            "WITH p AS (
                 SELECT activite_id, jour, count(*) AS n FROM ent_repas_passage
                  WHERE etablissement_id = $1 AND jour >= $2 AND jour < ($2::date + INTERVAL '1 month') AND NOT annule
                  GROUP BY 1, 2),
             s AS (SELECT activite_id, jour, servis FROM ent_repas_servi
                  WHERE etablissement_id = $1 AND jour >= $2 AND jour < ($2::date + INTERVAL '1 month'))
             SELECT COALESCE(SUM(COALESCE(s.servis::bigint, p.n)), 0)::bigint FROM p FULL JOIN s USING (activite_id, jour)",
        )
        .bind(etab)
        .bind(mois)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let saisi: Option<i32> = sqlx::query_scalar(
            "SELECT repas_factures FROM ent_repas_rapprochement WHERE etablissement_id = $1 AND mois = $2",
        )
        .bind(etab)
        .bind(mois)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(RapprochementVue {
            mois,
            repas_comptes: comptes,
            repas_factures: saisi,
            ecart: saisi.map(|f| i64::from(f) - comptes),
            valide: saisi.is_some(),
        })
    }

    /// Enregistre la quantité facturée et fige le servi du jour de la validation.
    pub async fn repas_rapprocher_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        mois: NaiveDate,
        repas_factures: i32,
    ) -> Result<(), EntDbError> {
        if repas_factures < 0 {
            return Err(refus("quantité facturée invalide"));
        }
        let vue = self.repas_rapprochement_for_actor(etab, role, mois).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_rapprochement (id, etablissement_id, mois, repas_factures, repas_servis, valide_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, mois) DO UPDATE SET repas_factures = EXCLUDED.repas_factures,
                 repas_servis = EXCLUDED.repas_servis, valide_par = EXCLUDED.valide_par, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(vue.mois)
        .bind(repas_factures)
        .bind(i32::try_from(vue.repas_comptes).unwrap_or(i32::MAX))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Factures de restauration émises sur la période. Une fiche protégée garde sa ligne (les totaux doivent être
    /// complets) mais pas son nom.
    pub async fn repas_droits_constates_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<DroitConstate>, EntDbError> {
        if !Self::role_can_lire_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        if au < du || (au - du).num_days() > 366 {
            return Err(refus("période invalide (un an au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT f.numero, (f.emise_at AT TIME ZONE 'Europe/Paris')::date AS emise_le, l.eleve_id,
                    e.nom, e.prenom, l.libelle, l.quantite, (l.quantite * l.montant_unitaire_centimes)::bigint AS montant
               FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
              WHERE l.etablissement_id = $1 AND l.categorie = 'restauration' AND f.statut IN ('emise', 'soldee')
                AND (f.emise_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3
              ORDER BY f.emise_at, f.numero, l.libelle",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = lignes
            .iter()
            .filter_map(|r| r.get::<Option<Uuid>, _>("eleve_id"))
            .collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        Ok(lignes
            .iter()
            .map(|r| {
                let id: Option<Uuid> = r.get("eleve_id");
                let eleve = match id {
                    Some(i) if caches.contains(&i) => "(fiche protégée)".to_string(),
                    _ => {
                        let nom: Option<String> = r.get("nom");
                        let prenom: Option<String> = r.get("prenom");
                        format!("{} {}", nom.unwrap_or_default(), prenom.unwrap_or_default())
                            .trim()
                            .to_string()
                    }
                };
                DroitConstate {
                    facture: r.get("numero"),
                    emise_le: r.get("emise_le"),
                    eleve,
                    libelle: r.get("libelle"),
                    quantite: r.get("quantite"),
                    montant_centimes: r.get("montant"),
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_des_droits_constates_neutralise_les_formules_et_formate_les_montants() {
        let csv = droits_constates_csv(&[DroitConstate {
            facture: "F-1".into(),
            emise_le: NaiveDate::from_ymd_opt(2027, 1, 31).unwrap(),
            eleve: "=CMD()".into(),
            libelle: "Repas; janvier".into(),
            quantite: 3,
            montant_centimes: -1205,
        }]);
        assert!(csv.contains("F-1;31/01/2027;'=CMD();\"Repas; janvier\";3;-12,05"));
    }
}
