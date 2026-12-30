//! Socle 36, service social : **entretiens et accompagnements** de l'assistante sociale (SOC-190, SOC-191) et **aide
//! d'urgence en nature** sans facture ni libellé révélateur (SOC-317, R-SOC37). Migration 8641.
//!
//! * Niveau 1 requis. Entretiens et accompagnements : assistante sociale membre du cercle social, et elle seule ; aucune note.
//! * Aide en nature : accordée par l'assistante sociale ou le chef ; le gestionnaire voit le nom, la nature et la quantité
//!   restante au moment de la remise, jamais un motif.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

pub const NATURES_ENTRETIEN: [&str; 3] = ["eleve", "famille", "partenaire"];
pub const DEMARCHES: [&str; 8] = [
    "bourse",
    "cantine",
    "transport",
    "sante",
    "logement",
    "aide_financiere",
    "handicap",
    "autre",
];
pub const MOTIFS_CLOTURE_ACCOMPAGNEMENT: [&str; 4] = ["abouti", "depart", "refus", "autre"];
pub const NATURES_AIDE: [&str; 4] = ["repas", "transport", "fournitures", "autre"];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
            conflit("un accompagnement est déjà ouvert pour cet élève")
        }
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        _ => db(e),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct EntretienSocial {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub le: NaiveDate,
    pub duree_minutes: i32,
    pub nature_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct Accompagnement {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub ouvert_le: NaiveDate,
    pub clos_le: Option<NaiveDate>,
    pub motif_cloture_code: Option<String>,
    /// Codes des démarches, séparés par des virgules.
    pub demarches: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SuiviSocial {
    pub entretiens: Vec<EntretienSocial>,
    pub accompagnements: Vec<Accompagnement>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, sqlx::FromRow)]
pub struct AideNature {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub nature_code: String,
    pub quantite: i32,
    pub restant: i64,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

impl PgEnt {
    /// L'assistante sociale : droit d'instruire **et** membre actuel du cercle social ; jamais sur un proche.
    async fn social_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<TenantTx<'_>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsInstruire)
            .await?;
        if !Self::fs_membre(&mut tx, etab, acteur, "social").await? {
            return Err(EntDbError::Forbidden);
        }
        if let Some(e) = eleve {
            if Self::eleves_proches(&mut tx, etab, acteur)
                .await?
                .contains(&e)
            {
                return Err(introuvable());
            }
        }
        Ok(tx)
    }

    pub async fn social_entretien_saisir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        le: NaiveDate,
        duree: i32,
        nature: &str,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES_ENTRETIEN.contains(&nature) || !(5..=480).contains(&duree) {
            return Err(refus("nature ou durée invalide (5 à 480 minutes)"));
        }
        let mut tx = self.social_ouvrir(etab, acteur, role, Some(eleve)).await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        if le > jour || (jour - le).num_days() > 60 {
            return Err(refus("date dans le futur ou de plus de 60 jours"));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_sui_social_entretien (id, etablissement_id, eleve_id, le, duree_minutes, nature_code, par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(le)
            .bind(duree)
            .bind(nature)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "entretien_social",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn social_accompagnement_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self.social_ouvrir(etab, acteur, role, Some(eleve)).await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_sui_accompagnement (id, etablissement_id, eleve_id, ouvert_le, ouvert_par_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(jour)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "accompagnement_ouvert",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn social_demarche_noter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        accompagnement: Uuid,
        code: &str,
    ) -> Result<(), EntDbError> {
        if !DEMARCHES.contains(&code) {
            return Err(refus("démarche inconnue"));
        }
        let mut tx = self.social_ouvrir(etab, acteur, role, None).await?;
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let n = sqlx::query(
            "INSERT INTO ent_sui_accompagnement_demarche (id, etablissement_id, accompagnement_id, code, le, par_user_id) \
             SELECT $1, $2, a.id, $4, $5, $6 FROM ent_sui_accompagnement a WHERE a.etablissement_id = $2 AND a.id = $3 AND a.clos_le IS NULL \
                AND NOT (a.eleve_id = ANY ($7))",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(accompagnement)
        .bind(code)
        .bind(jour)
        .bind(acteur)
        .bind(&proches)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "demarche",
            Some(accompagnement),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn social_accompagnement_clore(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        accompagnement: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        if !MOTIFS_CLOTURE_ACCOMPAGNEMENT.contains(&motif) {
            return Err(refus("motif de clôture inconnu"));
        }
        let mut tx = self.social_ouvrir(etab, acteur, role, None).await?;
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let n = sqlx::query("UPDATE ent_sui_accompagnement SET clos_le = $3, motif_cloture_code = $4 WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL AND NOT (eleve_id = ANY ($5))")
            .bind(etab)
            .bind(accompagnement)
            .bind(jour)
            .bind(motif)
            .bind(&proches)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "accompagnement_clos",
            Some(accompagnement),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Entretiens de l'année écoulée et accompagnements (ouverts d'abord).
    pub async fn social_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<SuiviSocial, EntDbError> {
        let mut tx = self.social_ouvrir(etab, acteur, role, None).await?;
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let entretiens = sqlx::query_as::<_, EntretienSocial>(
            "SELECT id, eleve_id, le, duree_minutes, nature_code FROM ent_sui_social_entretien \
              WHERE etablissement_id = $1 AND NOT (eleve_id = ANY ($2)) AND le > ent_aujourdhui_etab($1) - 365 ORDER BY le DESC, id",
        )
        .bind(etab)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let accompagnements = sqlx::query_as::<_, Accompagnement>(
            "SELECT a.id, a.eleve_id, a.ouvert_le, a.clos_le, a.motif_cloture_code, \
                    COALESCE((SELECT string_agg(d.code, ',' ORDER BY d.le, d.id) FROM ent_sui_accompagnement_demarche d \
                               WHERE d.etablissement_id = a.etablissement_id AND d.accompagnement_id = a.id), '') AS demarches \
               FROM ent_sui_accompagnement a WHERE a.etablissement_id = $1 AND NOT (a.eleve_id = ANY ($2)) \
              ORDER BY (a.clos_le IS NOT NULL), a.ouvert_le DESC, a.id",
        )
        .bind(etab)
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "suivi_social_lecture",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SuiviSocial {
            entretiens,
            accompagnements,
        })
    }

    // ─────────────────────────── Aide en nature ───────────────────────────

    /// Accorde une aide en nature (SOC-317) : l'assistante sociale, ou le chef qui décide les urgences.
    pub async fn aide_nature_accorder(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        nature: &str,
        quantite: i32,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES_AIDE.contains(&nature) || !(1..=200).contains(&quantite) || au < du {
            return Err(refus("nature, quantité (1 à 200) ou période invalide"));
        }
        let chef = self
            .a_action_etablissement(etab, acteur, role, Action::SuiviFondsDecider)
            .await?;
        let mut tx = if chef {
            self.psy_ouvrir(etab, acteur, role, Action::SuiviFondsDecider)
                .await?
        } else {
            self.social_ouvrir(etab, acteur, role, None).await?
        };
        if Self::eleves_proches(&mut tx, etab, acteur)
            .await?
            .contains(&eleve)
        {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fs_aide_nature (id, etablissement_id, eleve_id, nature_code, quantite, du, au, accordee_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(nature)
        .bind(quantite)
        .bind(du)
        .bind(au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            if chef { "direction" } else { "social" },
            "aide_nature",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les aides encore à servir aujourd'hui, pour qui les remet.
    pub async fn aides_nature_a_servir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AideNature>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsAppliquer)
            .await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let v = sqlx::query_as::<_, AideNature>(
            "SELECT * FROM (SELECT a.id, a.eleve_id, btrim(e.prenom || ' ' || e.nom) AS eleve, a.nature_code, a.quantite, \
                    a.quantite - COALESCE((SELECT sum(r.quantite) FROM ent_fs_aide_nature_remise r \
                                            WHERE r.etablissement_id = a.etablissement_id AND r.aide_id = a.id), 0)::bigint AS restant, a.du, a.au \
               FROM ent_fs_aide_nature a JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id \
              WHERE a.etablissement_id = $1 AND a.du <= $2 AND a.au >= $2) x WHERE x.restant > 0 ORDER BY x.eleve, x.id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "aide_nature_liste",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Note une remise (un repas servi…), sans dépasser ce qui est accordé.
    pub async fn aide_nature_remettre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        aide: Uuid,
        quantite: i32,
    ) -> Result<(), EntDbError> {
        if !(1..=200).contains(&quantite) {
            return Err(refus("quantité invalide"));
        }
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsAppliquer)
            .await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        // Verrou : deux caisses ne servent pas deux fois le dernier repas.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 36))")
            .bind(aide)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let restant: Option<i64> = sqlx::query_scalar(
            "SELECT a.quantite - COALESCE((SELECT sum(r.quantite) FROM ent_fs_aide_nature_remise r \
                     WHERE r.etablissement_id = a.etablissement_id AND r.aide_id = a.id), 0)::bigint \
               FROM ent_fs_aide_nature a WHERE a.etablissement_id = $1 AND a.id = $2 AND a.du <= $3 AND a.au >= $3",
        )
        .bind(etab)
        .bind(aide)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if restant.ok_or_else(introuvable)? < i64::from(quantite) {
            return Err(conflit("il ne reste pas assez sur cette aide"));
        }
        sqlx::query("INSERT INTO ent_fs_aide_nature_remise (id, etablissement_id, aide_id, quantite, le, par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(aide)
            .bind(quantite)
            .bind(jour)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "aide_nature_remise",
            Some(aide),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
