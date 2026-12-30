//! Socle 34 santé, lot S6 (N-1) : statut vaccinal d'admission (`34_SANTE.md` §10.9, §14.11 ; SAN-250, SAN-251 ;
//! CSP R3111-8). Migration 6441.
//!
//! - **Statut** : conforme, provisoire jusqu'au [date, 3 mois au plus] ou non conforme, d'après le carnet. **Aucune
//!   valence ni date de vaccin** (N-2, hébergement HDS). Ajout seul : le dernier statut fait foi, l'historique reste.
//! - **Qui écrit** : le secrétariat (`inscriptions.gerer`) ou l'infirmerie du cercle. **Qui lit** : eux, et la direction
//!   (module santé) pour les échéances. Chaque lecture est tracée avant d'être servie.
//! - **Échéances** (SAN-251) : admissions provisoires échues ou à moins de 14 jours, et non conformes.

use chrono::{Duration, Months, NaiveDate, Utc};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2::exiger_n1;
use crate::sante_s2c::{self as s2c, INFIRMERIE};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const VACCINATION_ADMISSION: &str = "sante.vaccination_admission";
}

pub const STATUTS: [&str; 3] = ["conforme", "provisoire", "non_conforme"];
/// Préavis (jours) de l'alerte avant l'échéance d'une admission provisoire.
pub const PREAVIS_JOURS: i64 = 14;

pub mod regles_vaccin {
    use super::*;

    /// Échéance admise : de aujourd'hui à 3 mois au plus (R3111-8).
    pub fn echeance_valide(echeance: NaiveDate, jour: NaiveDate) -> bool {
        echeance >= jour && echeance <= jour.checked_add_months(Months::new(3)).unwrap_or(jour)
    }

    /// Niveau d'alerte d'un statut courant : `echue`, `proche`, `non_conforme` ou rien.
    pub fn alerte(
        statut: &str,
        echeance: Option<NaiveDate>,
        jour: NaiveDate,
    ) -> Option<&'static str> {
        match (statut, echeance) {
            ("non_conforme", _) => Some("non_conforme"),
            ("provisoire", Some(e)) if e < jour => Some("echue"),
            ("provisoire", Some(e)) if e <= jour + Duration::days(PREAVIS_JOURS) => Some("proche"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AdmissionVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub echeance: Option<NaiveDate>,
    pub saisi_le: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AdmissionEleve {
    pub courant: Option<AdmissionVue>,
    pub historique: Vec<AdmissionVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EnregistrerAdmission {
    pub statut: String,
    pub echeance: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EcheanceVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub statut: String,
    pub echeance: Option<NaiveDate>,
    #[sqlx(skip)]
    pub alerte: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Qui {
    Ecrit,
    Lit,
}

impl PgEnt {
    /// Secrétariat ou infirmerie du cercle : écrit et lit. Direction (module santé) : lit seulement.
    async fn s6_acces(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Qui, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(conn, etab).await?;
        if self
            .a_action_etablissement_conn(conn, etab, acteur, role, Action::InscriptionsGerer)
            .await?
            || s2c::soignant_du_cercle(conn, etab, acteur, &INFIRMERIE).await?
        {
            return Ok(Qui::Ecrit);
        }
        if self
            .a_action_etablissement_conn(conn, etab, acteur, role, Action::SanteModuleLire)
            .await?
        {
            return Ok(Qui::Lit);
        }
        Err(EntDbError::Forbidden)
    }

    async fn s6_historique(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<AdmissionVue>, EntDbError> {
        sqlx::query_as(
            "SELECT id, eleve_id, statut, echeance, saisi_le FROM ent_san_vaccination_admission
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY saisi_le DESC, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(conn)
        .await
        .map_err(db)
    }

    /// Enregistrer le statut d'admission (SAN-250) : remplace le précédent sans l'effacer.
    pub async fn sante_vaccination_admission_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        e: EnregistrerAdmission,
    ) -> Result<AdmissionEleve, EntDbError> {
        if !STATUTS.contains(&e.statut.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Statut : conforme, provisoire ou non conforme.",
            ));
        }
        if (e.statut == "provisoire") != e.echeance.is_some() {
            return Err(refus(
                RefusMetier::Invalide,
                "Une admission provisoire a une échéance ; les autres statuts n'en ont pas.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if self.s6_acces(&mut tx, etab, acteur, role).await? != Qui::Ecrit {
            return Err(EntDbError::Forbidden);
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        if e.echeance
            .is_some_and(|d| !regles_vaccin::echeance_valide(d, jour))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "L'échéance est comprise entre aujourd'hui et 3 mois (R3111-8).",
            ));
        }
        // Verrou de l'élève : deux saisies ne se croisent pas.
        let ok: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND fusionne_dans IS NULL FOR UPDATE")
            .bind(etab)
            .bind(eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        ok.ok_or_else(introuvable)?;
        let actuel = Self::s6_historique(&mut tx, etab, eleve_id).await?;
        if actuel
            .first()
            .is_some_and(|c| c.statut == e.statut && c.echeance == e.echeance)
        {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce statut est déjà enregistré.",
            ));
        }
        sqlx::query("INSERT INTO ent_san_vaccination_admission (id, etablissement_id, eleve_id, statut, echeance, saisi_par)
                     VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve_id)
            .bind(&e.statut)
            .bind(e.echeance)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::VACCINATION_ADMISSION,
            eleve_id,
            Some(eleve_id),
            Some(acteur),
        )
        .await?;
        let historique = Self::s6_historique(&mut tx, etab, eleve_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(AdmissionEleve {
            courant: historique.first().cloned(),
            historique,
        })
    }

    /// Statut courant et historique d'un élève (secrétariat, infirmerie, direction) ; tracé.
    pub async fn sante_vaccination_admission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<AdmissionEleve, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s6_acces(&mut tx, etab, acteur, role).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(EntDbError::Forbidden);
        }
        let historique = Self::s6_historique(&mut tx, etab, eleve_id).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, Some(eleve_id), "vaccination")
            .await?;
        Ok(AdmissionEleve {
            courant: historique.first().cloned(),
            historique,
        })
    }

    /// Alertes (SAN-251) : provisoires échues ou proches, non conformes ; statut courant de chaque élève.
    pub async fn sante_vaccination_echeances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EcheanceVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s6_acces(&mut tx, etab, acteur, role).await?;
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let mut v: Vec<EcheanceVue> = sqlx::query_as(
            "SELECT c.eleve_id, e.nom, e.prenom, c.statut, c.echeance
               FROM (SELECT DISTINCT ON (eleve_id) eleve_id, statut, echeance FROM ent_san_vaccination_admission
                      WHERE etablissement_id = $1 ORDER BY eleve_id, saisi_le DESC, id) c
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = c.eleve_id
              WHERE e.fusionne_dans IS NULL AND (e.date_sortie IS NULL OR e.date_sortie > $2)
                AND (c.statut = 'non_conforme' OR (c.statut = 'provisoire' AND c.echeance <= $2 + $3::int))
              ORDER BY c.echeance NULLS LAST, e.nom, e.prenom")
            .bind(etab)
            .bind(jour)
            .bind(PREAVIS_JOURS as i32)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        for x in &mut v {
            x.alerte = regles_vaccin::alerte(&x.statut, x.echeance, jour).unwrap_or("");
        }
        self.tracer_acces_sante(etab, acteur, role, None, "vaccination")
            .await?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::regles_vaccin::*;
    use chrono::NaiveDate;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn echeance_et_alertes() {
        let j = d(2026, 12, 5);
        assert!(echeance_valide(j, j) && echeance_valide(d(2027, 3, 5), j));
        assert!(!echeance_valide(d(2027, 3, 6), j), "3 mois au plus");
        assert!(!echeance_valide(d(2026, 12, 4), j), "pas dans le passé");
        assert_eq!(alerte("provisoire", Some(d(2026, 12, 4)), j), Some("echue"));
        assert_eq!(
            alerte("provisoire", Some(d(2026, 12, 19)), j),
            Some("proche")
        );
        assert_eq!(alerte("provisoire", Some(d(2026, 12, 20)), j), None);
        assert_eq!(alerte("non_conforme", None, j), Some("non_conforme"));
        assert_eq!(alerte("conforme", None, j), None);
    }
}
