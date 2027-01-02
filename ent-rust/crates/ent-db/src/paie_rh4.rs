//! Socle 49 (paie), lot RH4a (`docs/socles/49_PAIE.md` §11 ; RHP-161 à 164, 169, 175 ; R-RH14, R-RH15, R-RH17) : période de
//! paie, collecte **idempotente** des variables depuis les faits (éléments de paie des absences et heures du socle 15, heures
//! validées du socle 49), validation, annulation.
//!
//! * une période par (employeur, mois) ; l'ouvrir deux fois rend la même ;
//! * la collecte rejouée ne crée **aucune** ligne de plus : l'index unique de la base impose un fait, une version, une rubrique ;
//! * un fait tardif (mois déjà **arrêté**) devient une variable de **régularisation** de la période ouverte ;
//! * une heure annulée après collecte annule sa variable ; une variable s'**annule**, elle ne se supprime jamais ;
//! * une période arrêtée fige ses variables **dans la base** (déclencheurs de 2988) ;
//! * droit `paie.variables.gerer` (lecture : aussi `paie.arreter`).
//!
//! Hors de ce lot : décisions, variables manuelles, contrôles, contestations (RH4b) ; arrêté et réouverture (RH4c).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh3b::{est_soi_meme, jour_etab};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

pub(crate) fn premier_du_mois(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

pub(crate) type LignePeriode = (Uuid, Uuid, NaiveDate, String);

pub(crate) fn periode_dto(l: LignePeriode) -> PeriodeDto {
    PeriodeDto {
        id: l.0,
        employeur_id: l.1,
        mois: l.2,
        etat: l.3,
    }
}

/// Faits à collecter pour une période : mois de la période, ou mois **déjà arrêté** (fait tardif). `$1` établissement,
/// `$2` employeur, `$3` mois de la période.
const ELEMENTS_A_COLLECTER: &str = "\
    FROM ent_absp_element_paie e \
    JOIN ent_rh_salarie s ON s.etablissement_id = e.etablissement_id AND s.agent_id = e.agent_id AND s.employeur_id = $2 \
   WHERE e.etablissement_id = $1 \
     AND (e.mois = $3 OR (e.mois < $3 AND EXISTS (SELECT 1 FROM ent_rh_periode q WHERE q.etablissement_id = e.etablissement_id \
            AND q.employeur_id = $2 AND q.mois = e.mois AND q.etat = 'arretee'))) \
     AND NOT EXISTS (SELECT 1 FROM ent_rh_variable v WHERE v.etablissement_id = e.etablissement_id \
            AND v.source_type = 'absp_element' AND v.source_id = e.id)";

const HEURES_A_COLLECTER: &str = "\
    FROM ent_rh_heure h \
    JOIN ent_rh_salarie s ON s.etablissement_id = h.etablissement_id AND s.id = h.salarie_id AND s.employeur_id = $2 \
   WHERE h.etablissement_id = $1 AND h.etat = 'validee' \
     AND (date_trunc('month', h.le)::date = $3 OR (date_trunc('month', h.le)::date < $3 AND EXISTS (SELECT 1 FROM ent_rh_periode q \
            WHERE q.etablissement_id = h.etablissement_id AND q.employeur_id = $2 AND q.mois = date_trunc('month', h.le)::date \
              AND q.etat = 'arretee'))) \
     AND NOT EXISTS (SELECT 1 FROM ent_rh_variable v WHERE v.etablissement_id = h.etablissement_id \
            AND v.source_type = 'rh_heure' AND v.source_id = h.id)";

impl PgEnt {
    pub(crate) async fn rh_gerer_ou_arreter_pub(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.rh_gerer_ou_arreter(etab, actor, role).await
    }

    async fn rh_gerer_ou_arreter(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::PaieArreter)
                .await?;
        }
        Ok(())
    }

    /// Ouvre la période d'un mois (`paie.variables.gerer`) ; idempotent. Un mois futur est refusé.
    pub async fn rh_ouvrir_periode_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &OuvrirPeriodeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PeriodeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        self.rh_ouvrir_periode(etab, Some(actor), s, maintenant).await
    }

    /// Le geste lui-même, sans contrôle de droit ; `actor` vide : fait par le passage automatique.
    pub(crate) async fn rh_ouvrir_periode(
        &self,
        etab: Uuid,
        actor: Option<Uuid>,
        s: &OuvrirPeriodeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PeriodeDto, EntDbError> {
        let mois = premier_du_mois(s.mois);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if mois > premier_du_mois(jour_etab(&mut tx, etab, maintenant).await?) {
            return Err(refus("une période future ne s'ouvre pas"));
        }
        let existe: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        let cree = sqlx::query(
            "INSERT INTO ent_rh_periode (id, etablissement_id, employeur_id, mois, ouverte_le, ouverte_par_user_id) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, employeur_id, mois) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(s.employeur_id)
        .bind(mois)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let l: LignePeriode = sqlx::query_as(
            "SELECT id, employeur_id, mois, etat FROM ent_rh_periode \
              WHERE etablissement_id = $1 AND employeur_id = $2 AND mois = $3",
        )
        .bind(etab)
        .bind(s.employeur_id)
        .bind(mois)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if cree > 0 {
            let mut detail = mois.format("%Y-%m").to_string();
            if actor.is_none() {
                detail.push_str(".automatique");
            }
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                "periode_ouverte",
                None,
                Some(l.0),
                Some(&detail),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(periode_dto(l))
    }

    /// Périodes de l'établissement, la plus récente d'abord.
    pub async fn rh_periodes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PeriodeDto>, EntDbError> {
        self.rh_gerer_ou_arreter(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LignePeriode> = sqlx::query_as(
            "SELECT id, employeur_id, mois, etat FROM ent_rh_periode WHERE etablissement_id = $1 ORDER BY mois DESC, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(periode_dto).collect())
    }

    /// Collecte les variables d'une période ouverte (`paie.variables.gerer`) depuis les faits ; **rejouable sans effet**.
    pub async fn rh_importer_variables_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ImportVariablesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        self.rh_importer_variables(etab, Some(actor), periode, maintenant).await
    }

    /// La reprise elle-même, sans contrôle de droit ; `actor` vide : faite par le passage automatique.
    pub(crate) async fn rh_importer_variables(
        &self,
        etab: Uuid,
        actor: Option<Uuid>,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ImportVariablesDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (employeur, mois, etat): (Uuid, NaiveDate, String) = sqlx::query_as(
            "SELECT employeur_id, mois, etat FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "ouverte" {
            return Err(conflit(
                "la période est arrêtée : ses variables sont figées",
            ));
        }
        // 1. Rubriques nécessaires (créées à la demande, une par nature codée et unité).
        sqlx::query(&format!(
            "INSERT INTO ent_rh_rubrique (id, etablissement_id, code, libelle, origine, unite) \
             SELECT gen_random_uuid(), $1, c, replace(c, '_', ' '), o, u FROM ( \
                SELECT DISTINCT 'absp_' || e.nature_code || '_' || CASE e.unite WHEN 'heure' THEN 'h' ELSE 'j' END AS c, \
                       CASE WHEN e.absence_id IS NOT NULL THEN 'absence' ELSE 'heure' END AS o, \
                       CASE e.unite WHEN 'heure' THEN 'heure' ELSE 'jour' END AS u {ELEMENTS_A_COLLECTER}) x \
             ON CONFLICT (etablissement_id, code) DO NOTHING"
        ))
        .bind(etab)
        .bind(employeur)
        .bind(mois)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(&format!(
            "INSERT INTO ent_rh_rubrique (id, etablissement_id, code, libelle, origine, unite) \
             SELECT gen_random_uuid(), $1, c, replace(c, '_', ' '), 'heure', 'heure' FROM ( \
                SELECT DISTINCT 'rh_heure_' || h.nature AS c {HEURES_A_COLLECTER}) x \
             ON CONFLICT (etablissement_id, code) DO NOTHING"
        ))
        .bind(etab)
        .bind(employeur)
        .bind(mois)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // 2. Variables : un fait, une version, une rubrique (index unique ; ON CONFLICT en cas de concurrence).
        let faits: Vec<(Uuid, Uuid, NaiveDate, String, String, bool, String)> = sqlx::query_as(&format!(
            "SELECT e.id, s.id, COALESCE((SELECT o.mois FROM ent_absp_element_paie o WHERE o.etablissement_id = e.etablissement_id \
                    AND o.id = e.regularise_de_id), e.mois), e.nature_code, e.unite, e.absence_id IS NOT NULL, e.quantite::text \
             {ELEMENTS_A_COLLECTER} AND e.quantite <> 0 ORDER BY e.id"
        ))
        .bind(etab)
        .bind(employeur)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut creees = 0u32;
        for (id, salarie, mois_fait, nature, unite, _absence, quantite) in faits {
            let suffixe = if unite == "heure" { "h" } else { "j" };
            let code = format!("absp_{nature}_{suffixe}");
            let facteur: i64 = if unite == "demi_jour" { 500 } else { 1000 };
            let q = decimal_en_milli(&quantite, facteur)?;
            creees += inserer_variable(
                &mut tx,
                etab,
                periode,
                salarie,
                &code,
                q,
                mois_fait,
                "absp_element",
                id,
                actor,
                maintenant,
            )
            .await?;
        }
        let heures: Vec<(Uuid, Uuid, NaiveDate, String, i32)> = sqlx::query_as(&format!(
            "SELECT h.id, s.id, date_trunc('month', h.le)::date, h.nature, h.duree_centi {HEURES_A_COLLECTER} ORDER BY h.id"
        ))
        .bind(etab)
        .bind(employeur)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id, salarie, mois_fait, nature, centi) in heures {
            creees += inserer_variable(
                &mut tx,
                etab,
                periode,
                salarie,
                &format!("rh_heure_{nature}"),
                i64::from(centi) * 10,
                mois_fait,
                "rh_heure",
                id,
                actor,
                maintenant,
            )
            .await?;
        }
        // 2 bis. Une absence annulée ou raccourcie après la collecte : la variable de la période ouverte est remplacée ; ce qui est
        // figé dans un mois arrêté se corrige par une variable de différence. Une variable annulée à la main reste annulée.
        type Ecart = (Uuid, Uuid, Uuid, i64, i64, i32, NaiveDate);
        let ecarts: Vec<Ecart> = sqlx::query_as(
            "WITH c AS ( \
                SELECT v.source_id, v.salarie_id, v.rubrique_id, \
                       COALESCE(sum(v.quantite) FILTER (WHERE v.etat <> 'annulee' AND v.periode_id <> $3), 0)::BIGINT AS ailleurs, \
                       COALESCE(sum(v.quantite) FILTER (WHERE v.etat <> 'annulee' AND v.periode_id = $3), 0)::BIGINT AS ouvert, \
                       max(v.source_version) AS version, min(v.mois_fait) AS mois_fait \
                  FROM ent_rh_variable v \
                  JOIN ent_rh_periode p ON p.etablissement_id = v.etablissement_id AND p.id = v.periode_id \
                 WHERE v.etablissement_id = $1 AND p.employeur_id = $2 AND v.source_type = 'absp_element' \
                   AND NOT EXISTS (SELECT 1 FROM ent_rh_variable m WHERE m.etablissement_id = v.etablissement_id \
                         AND m.source_type = v.source_type AND m.source_id = v.source_id AND m.etat = 'annulee' \
                         AND m.motif IS DISTINCT FROM 'absence corrigée') \
                 GROUP BY v.source_id, v.salarie_id, v.rubrique_id), \
             d AS ( \
                SELECT c.*, CASE \
                         WHEN e.id IS NULL THEN 0 \
                         WHEN e.regularise_de_id IS NULL AND a.etat = 'annulee' AND NOT EXISTS (SELECT 1 FROM ent_absp_element_paie g \
                              WHERE g.etablissement_id = e.etablissement_id AND g.regularise_de_id = e.id) THEN 0 \
                         ELSE round(e.quantite * CASE e.unite WHEN 'demi_jour' THEN 500 ELSE 1000 END)::BIGINT END AS cible \
                  FROM c \
                  LEFT JOIN ent_absp_element_paie e ON e.etablissement_id = $1 AND e.id = c.source_id \
                  LEFT JOIN ent_absp_absence a ON a.etablissement_id = $1 AND a.id = e.absence_id) \
             SELECT source_id, salarie_id, rubrique_id, ailleurs, cible, version, mois_fait FROM d \
              WHERE ailleurs + ouvert <> cible ORDER BY source_id",
        )
        .bind(etab)
        .bind(employeur)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut corrigees = 0u32;
        for (source, salarie, rubrique, ailleurs, cible, version, mois_fait) in ecarts {
            corrigees += sqlx::query(
                "UPDATE ent_rh_variable SET etat = 'annulee', motif = 'absence corrigée', modifie_le = $5 \
                  WHERE etablissement_id = $1 AND periode_id = $2 AND source_id = $3 AND rubrique_id = $4 \
                    AND source_type = 'absp_element' AND etat <> 'annulee'",
            )
            .bind(etab)
            .bind(periode)
            .bind(source)
            .bind(rubrique)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected() as u32;
            if cible != ailleurs {
                creees += sqlx::query(
                    "INSERT INTO ent_rh_variable (id, etablissement_id, periode_id, salarie_id, rubrique_id, quantite, mois_fait, \
                            source_type, source_id, source_version, cree_par_user_id, cree_le, modifie_le) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, 'absp_element', $8, $9, $10, $11, $11)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(periode)
                .bind(salarie)
                .bind(rubrique)
                .bind(cible - ailleurs)
                .bind(mois_fait)
                .bind(source)
                .bind(version + 1)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected() as u32;
            }
        }
        // 3. Une heure annulée après collecte annule sa variable (jamais de suppression).
        let annulees = sqlx::query(
            "UPDATE ent_rh_variable v SET etat = 'annulee', motif = 'heure annulée', modifie_le = $3 \
              WHERE v.etablissement_id = $1 AND v.periode_id = $2 AND v.source_type = 'rh_heure' AND v.etat <> 'annulee' \
                AND EXISTS (SELECT 1 FROM ent_rh_heure h WHERE h.etablissement_id = v.etablissement_id AND h.id = v.source_id \
                              AND h.etat = 'annulee')",
        )
        .bind(etab)
        .bind(periode)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected() as u32
            + corrigees;
        // 4. Nuits, astreintes et temps partiel thérapeutique (R-RH50, RHP-277).
        let (n_creees, n_annulees) = crate::paie_rh_garanties::importer_nuits_et_tpt(
            &mut tx, etab, employeur, mois, periode, actor, maintenant,
        )
        .await?;
        let creees = creees + n_creees;
        let annulees = annulees + n_annulees;
        if creees + annulees > 0 {
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                "variables_importees",
                None,
                Some(periode),
                actor.is_none().then_some("automatique"),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(ImportVariablesDto { creees, annulees })
    }

    /// Variables d'une période (`paie.variables.gerer` ou `paie.arreter`).
    pub async fn rh_variables_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
    ) -> Result<Vec<VariableDto>, EntDbError> {
        self.rh_gerer_ou_arreter(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(introuvable());
        }
        let l = variables_de(&mut tx, etab, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Valide les variables en brouillon d'une période ouverte (`paie.variables.gerer`) ; rend le nombre validé. Les variables
    /// de l'acteur lui-même restent en brouillon (R-RH41) ; s'il n'y a qu'elles à valider, le geste est interdit.
    pub async fn rh_valider_variables_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u32, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "ouverte" {
            return Err(conflit("la période est arrêtée"));
        }
        let concernes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT salarie_id FROM ent_rh_variable WHERE etablissement_id = $1 AND periode_id = $2 AND etat = 'brouillon'",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut les_miens: Vec<Uuid> = Vec::new();
        for s in concernes {
            if est_soi_meme(&mut tx, etab, s, actor).await? {
                les_miens.push(s);
            }
        }
        let n = sqlx::query(
            "UPDATE ent_rh_variable SET etat = 'validee', modifie_le = $3 \
              WHERE etablissement_id = $1 AND periode_id = $2 AND etat = 'brouillon' AND NOT (salarie_id = ANY($4))",
        )
        .bind(etab)
        .bind(periode)
        .bind(maintenant)
        .bind(&les_miens)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected() as u32;
        if n == 0 && !les_miens.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        if n > 0 {
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                "variable_validee",
                None,
                Some(periode),
                None,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Annule une variable (`paie.variables.gerer`), motif obligatoire ; jamais de suppression (R-RH17).
    pub async fn rh_annuler_variable_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        variable: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        let m = motif.trim();
        if m.chars().count() < 3 || m.chars().count() > 200 || m.chars().any(char::is_control) {
            return Err(refus("motif de 3 à 200 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, etat, per): (Uuid, String, String) = sqlx::query_as(
            "SELECT v.salarie_id, v.etat, p.etat FROM ent_rh_variable v \
               JOIN ent_rh_periode p ON p.etablissement_id = v.etablissement_id AND p.id = v.periode_id \
              WHERE v.etablissement_id = $1 AND v.id = $2 FOR UPDATE OF v",
        )
        .bind(etab)
        .bind(variable)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if per != "ouverte" {
            return Err(conflit("la période est arrêtée"));
        }
        if etat == "annulee" {
            return Err(conflit("cette variable est déjà annulée"));
        }
        sqlx::query(
            "UPDATE ent_rh_variable SET etat = 'annulee', motif = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(variable)
        .bind(m)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "variable_annulee",
            Some(salarie),
            Some(variable),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// `"12.50"` → milli × `facteur`/1000 : 12,50 avec facteur 1000 donne 12 500 ; avec facteur 500 (demi-jours) 6 250.
fn decimal_en_milli(txt: &str, facteur: i64) -> Result<i64, EntDbError> {
    let (neg, abs) = match txt.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, txt),
    };
    let (ent, dec) = abs.split_once('.').unwrap_or((abs, ""));
    let ent: i64 = ent.parse().map_err(|_| refus("quantité illisible"))?;
    let dec2: i64 = format!("{:0<2}", &dec[..dec.len().min(2)])
        .parse()
        .map_err(|_| refus("quantité illisible"))?;
    let centi = ent * 100 + dec2;
    let v = centi * facteur / 100;
    Ok(if neg { -v } else { v })
}

#[allow(clippy::too_many_arguments)]
async fn inserer_variable(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    periode: Uuid,
    salarie: Uuid,
    code_rubrique: &str,
    quantite: i64,
    mois_fait: NaiveDate,
    source_type: &str,
    source_id: Uuid,
    actor: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<u32, EntDbError> {
    if quantite == 0 {
        return Ok(0);
    }
    let n = sqlx::query(
        "INSERT INTO ent_rh_variable (id, etablissement_id, periode_id, salarie_id, rubrique_id, quantite, mois_fait, \
                source_type, source_id, cree_par_user_id, cree_le, modifie_le) \
         SELECT $1, $2, $3, $4, r.id, $6, $7, $8, $9, $10, $11, $11 FROM ent_rh_rubrique r \
          WHERE r.etablissement_id = $2 AND r.code = $5 \
         ON CONFLICT (etablissement_id, source_type, source_id, source_version, rubrique_id) WHERE source_id IS NOT NULL DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(periode)
    .bind(salarie)
    .bind(code_rubrique)
    .bind(quantite)
    .bind(mois_fait)
    .bind(source_type)
    .bind(source_id)
    .bind(actor)
    .bind(maintenant)
    .execute(conn)
    .await
    .map_err(db)?
    .rows_affected();
    Ok(n as u32)
}

pub(crate) async fn variables_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    periode: Uuid,
) -> Result<Vec<VariableDto>, EntDbError> {
    let l: Vec<(Uuid, Uuid, String, String, String, i64, NaiveDate, NaiveDate, String, String)> =
        sqlx::query_as(
            "SELECT v.id, v.salarie_id, r.code, r.libelle, r.unite, v.quantite, v.mois_fait, p.mois, v.source_type, v.etat \
               FROM ent_rh_variable v \
               JOIN ent_rh_rubrique r ON r.etablissement_id = v.etablissement_id AND r.id = v.rubrique_id \
               JOIN ent_rh_periode p ON p.etablissement_id = v.etablissement_id AND p.id = v.periode_id \
              WHERE v.etablissement_id = $1 AND v.periode_id = $2 ORDER BY v.salarie_id, r.code, v.cree_le, v.id",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| VariableDto {
            id: r.0,
            salarie_id: r.1,
            rubrique_code: r.2,
            rubrique_libelle: r.3,
            unite: r.4,
            quantite: r.5,
            mois_fait: r.6,
            regularisation: r.6 != r.7,
            source_type: r.8,
            etat: r.9,
        })
        .collect())
}

#[cfg(test)]
mod tests_purs {
    use super::decimal_en_milli;

    #[test]
    fn decimaux_en_milliemes() {
        assert_eq!(decimal_en_milli("12.50", 1000).unwrap(), 12_500);
        assert_eq!(decimal_en_milli("1.00", 1000).unwrap(), 1_000);
        assert_eq!(decimal_en_milli("2", 500).unwrap(), 1_000);
        assert_eq!(decimal_en_milli("0.50", 1000).unwrap(), 500);
        assert_eq!(decimal_en_milli("-3.25", 1000).unwrap(), -3_250);
        assert_eq!(decimal_en_milli("5.5", 1000).unwrap(), 5_500);
        assert!(decimal_en_milli("abc", 1000).is_err());
    }
}
