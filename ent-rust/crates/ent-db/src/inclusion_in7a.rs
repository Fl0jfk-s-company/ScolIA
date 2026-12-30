//! Socle 35 inclusion, lot IN7a : PPRE — ouverture par le professeur principal, objectifs, actions, bilan, lecture par la
//! famille (`35_INCLUSION.md` §9.4 ; INC-150, 153). Migration 6425.
//!
//! - **Ouvrir un PPRE** (INC-150) : le référent, la direction ou le **professeur principal de l'élève** ouvre un dossier de
//!   piste PPRE (un seul ouvert par élève) ; événement `inclusion.ppre_ouvert`.
//! - **Objectifs** : compétence du socle (code libre), texte court, action, échéance ; au plus 8 objectifs actifs ; refusés
//!   s'ils nomment un trouble ; jamais modifiés : on retire (avant tout bilan) et on en ajoute un autre.
//! - **Bilan** (INC-153) : par objectif, une fois (atteint, en progrès, non atteint) ; événement `inclusion.ppre_bilan`.
//!   La clôture du dossier reste celle d'IN2 (référent, direction).
//! - **Famille et élève** : le titulaire d'un élève mineur, ou l'élève, lit les objectifs et les bilans (autorité relue à
//!   chaque lecture) ; lecture tracée.
//!
//! Aucune proposition automatique d'objectifs (l'IA viendra avec ses garde-fous). Un PPRE n'est pas une donnée de santé.

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer, inc_tracer_lecture};
use crate::inclusion_in2::{eleve_actif, nomme_un_diagnostic};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const PPRE_OUVERT: &str = "inclusion.ppre_ouvert";
    pub const PPRE_BILAN: &str = "inclusion.ppre_bilan";
}

const BILANS: [&str; 3] = ["atteint", "en_progres", "non_atteint"];
const OBJECTIFS_ACTIFS_MAX: i64 = 8;
const OBJECTIFS_TOTAL_MAX: i64 = 40;
const TEXTE_MAX: usize = 300;
const COMPETENCE_MAX: usize = 40;

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirPpre {
    pub eleve_id: Uuid,
    pub echeance: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelObjectif {
    pub competence: Option<String>,
    pub texte: String,
    pub action: Option<String>,
    pub echeance: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BilanObjectif {
    /// `atteint`, `en_progres` ou `non_atteint`.
    pub bilan: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ObjectifVue {
    pub id: Uuid,
    pub competence: Option<String>,
    pub texte: String,
    pub action: Option<String>,
    pub echeance: NaiveDate,
    pub bilan: Option<String>,
    pub bilan_le: Option<DateTime<Utc>>,
    pub retire: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PpreVue {
    pub dossier_id: Uuid,
    pub clos: bool,
    pub echeance: Option<NaiveDate>,
    pub objectifs: Vec<ObjectifVue>,
}

fn propre(s: &Option<String>, max: usize, msg: &'static str) -> Result<Option<String>, EntDbError> {
    match s.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) if t.chars().count() <= max => Ok(Some(t.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, msg)),
    }
}

/// Droit d'agir sur le PPRE d'un élève : référent, direction, ou professeur principal de sa classe. Sans droit : `None`.
pub(crate) async fn peut_agir(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    if !Role::parse(role).is_some_and(|r| r.is_staff()) {
        return Err(EntDbError::Forbidden);
    }
    // Élève protégé : sans droit pour un tiers, quelle que soit sa fonction.
    match ent
        .exiger_eleve_visible_conn(&mut *conn, etab, acteur, role, eleve)
        .await
    {
        Ok(()) => {}
        Err(EntDbError::Domain(DomainError::NotFound)) => return Ok(false),
        Err(e) => return Err(e),
    }
    match ent.in1_gestionnaire(&mut *conn, etab, acteur, role).await {
        Ok(_) => return Ok(true),
        Err(EntDbError::Forbidden) => {}
        Err(e) => return Err(e),
    }
    let jour = jour_etab(&mut *conn, etab).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_service_enseignement s
                          JOIN ent_affectation af ON af.etablissement_id = s.etablissement_id AND af.classe_id = s.classe_id
                         WHERE s.etablissement_id = $1 AND s.professeur_principal AND af.eleve_id = $2 AND s.prof_user_id = $3
                           AND af.date_debut <= $4 AND (af.date_fin IS NULL OR af.date_fin >= $4))")
        .bind(etab).bind(eleve).bind(acteur).bind(jour).fetch_one(conn).await.map_err(db)
}

impl PgEnt {
    /// Ouvre un PPRE pour un élève (INC-150) ; renvoie l'identifiant du dossier.
    pub async fn inclusion_ppre_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvrirPpre,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !peut_agir(self, &mut tx, etab, acteur, role, o.eleve_id).await? {
            return Err(introuvable());
        }
        eleve_actif(&mut tx, etab, o.eleve_id).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 3502))")
            .bind(format!("{etab}:{}", o.eleve_id))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        if o.echeance.is_some_and(|e| e < jour) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'échéance ne peut pas être dans le passé.",
            ));
        }
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inc_dossier WHERE etablissement_id = $1 AND eleve_id = $2 AND piste = 'ppre' AND etape <> 'clos')")
            .bind(etab).bind(o.eleve_id).fetch_one(&mut *tx).await.map_err(db)?;
        if existe {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève a déjà un PPRE ouvert.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_inc_dossier (id, etablissement_id, eleve_id, piste, echeance, ouvert_par) VALUES ($1, $2, $3, 'ppre', $4, $5)")
            .bind(id).bind(etab).bind(o.eleve_id).bind(o.echeance).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_inc_dossier_etape (id, etablissement_id, dossier_id, etape, par) VALUES ($1, $2, $3, 'preparation', $4)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(o.eleve_id),
            "dossier",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::PPRE_OUVERT,
            id,
            Some(o.eleve_id),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Charge l'élève d'un PPRE (dossier de piste ppre) et contrôle le droit d'agir ; sans droit ou inconnu : introuvable.
    async fn in7_ppre(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<(Uuid, bool), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let (eleve, clos): (Uuid, bool) = sqlx::query_as(
            "SELECT eleve_id, etape = 'clos' FROM ent_inc_dossier WHERE etablissement_id = $1 AND id = $2 AND piste = 'ppre' FOR SHARE")
            .bind(etab).bind(dossier).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        if !peut_agir(self, conn, etab, acteur, role, eleve).await? {
            return Err(introuvable());
        }
        Ok((eleve, clos))
    }

    pub async fn inclusion_ppre_objectif_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        n: NouvelObjectif,
    ) -> Result<Uuid, EntDbError> {
        let texte = n.texte.trim().to_string();
        if texte.is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "L'objectif tient en 300 caractères au plus.",
            ));
        }
        let action = propre(
            &n.action,
            TEXTE_MAX,
            "L'action tient en 300 caractères au plus.",
        )?;
        let competence = propre(
            &n.competence,
            COMPETENCE_MAX,
            "La compétence tient en 40 caractères au plus.",
        )?;
        if nomme_un_diagnostic(&texte)
            || action.as_deref().is_some_and(nomme_un_diagnostic)
            || competence.as_deref().is_some_and(nomme_un_diagnostic)
        {
            return Err(refus(RefusMetier::Invalide, "Décrivez ce qui est visé et les actions prévues, sans nommer de trouble ni de diagnostic."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, clos) = self.in7_ppre(&mut tx, etab, acteur, role, dossier).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if clos {
            return Err(refus(RefusMetier::Conflit, "Ce PPRE est clos."));
        }
        if n.echeance < jour || n.echeance > jour + chrono::Duration::days(366) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'échéance se place entre aujourd'hui et un an.",
            ));
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 3507))")
            .bind(format!("{etab}:{dossier}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let actifs: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_inc_ppre_objectif WHERE etablissement_id = $1 AND dossier_id = $2 AND retire_le IS NULL AND bilan_code IS NULL")
            .bind(etab).bind(dossier).fetch_one(&mut *tx).await.map_err(db)?;
        let total: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_ppre_objectif WHERE etablissement_id = $1 AND dossier_id = $2")
            .bind(etab).bind(dossier).fetch_one(&mut *tx).await.map_err(db)?;
        if total >= OBJECTIFS_TOTAL_MAX {
            return Err(refus(RefusMetier::Conflit, "Quarante objectifs au plus par PPRE : ouvrez un nouveau PPRE pour la période suivante."));
        }
        if actifs >= OBJECTIFS_ACTIFS_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Huit objectifs actifs au plus : faites le bilan des objectifs en cours.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_inc_ppre_objectif (id, etablissement_id, dossier_id, competence, texte, action, echeance, cree_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(dossier).bind(competence).bind(&texte).bind(action).bind(n.echeance).bind(acteur)
            .execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire un objectif sans bilan (une erreur de saisie) ; l'objectif reste en base.
    pub async fn inclusion_ppre_objectif_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        objectif: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, clos) = self
            .in7_objectif(&mut tx, etab, acteur, role, objectif)
            .await?;
        if clos {
            return Err(refus(RefusMetier::Conflit, "Ce PPRE est clos."));
        }
        let n = sqlx::query("UPDATE ent_inc_ppre_objectif SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND bilan_code IS NULL AND retire_le IS NULL")
            .bind(etab).bind(objectif).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet objectif a déjà un bilan ou a été retiré.",
            ));
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "retirer",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fait le bilan d'un objectif, une fois (INC-153).
    pub async fn inclusion_ppre_bilan_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        objectif: Uuid,
        b: BilanObjectif,
    ) -> Result<(), EntDbError> {
        if !BILANS.contains(&b.bilan.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Bilan : atteint, en_progres ou non_atteint.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, eleve, clos) = self
            .in7_objectif(&mut tx, etab, acteur, role, objectif)
            .await?;
        if clos {
            return Err(refus(RefusMetier::Conflit, "Ce PPRE est clos."));
        }
        let n = sqlx::query("UPDATE ent_inc_ppre_objectif SET bilan_code = $3, bilan_le = now(), bilan_par = $4
                              WHERE etablissement_id = $1 AND id = $2 AND bilan_code IS NULL AND retire_le IS NULL")
            .bind(etab).bind(objectif).bind(&b.bilan).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet objectif a déjà un bilan ou a été retiré.",
            ));
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::PPRE_BILAN,
            objectif,
            Some(eleve),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// (dossier, élève) d'un objectif, droit d'agir contrôlé ; sans droit ou inconnu : introuvable.
    async fn in7_objectif(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        objectif: Uuid,
    ) -> Result<(Uuid, Uuid, bool), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let dossier: Uuid = sqlx::query_scalar(
            "SELECT dossier_id FROM ent_inc_ppre_objectif WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(objectif)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (eleve, clos) = self.in7_ppre(conn, etab, acteur, role, dossier).await?;
        Ok((dossier, eleve, clos))
    }

    /// Les objectifs d'un PPRE, pour ceux qui peuvent agir dessus.
    pub async fn inclusion_ppre_objectifs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<PpreVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = self.in7_ppre(&mut tx, etab, acteur, role, dossier).await?;
        let v = Self::in7_vue(&mut tx, etab, dossier).await?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, eleve, "dossier").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Le PPRE de l'élève vu de la famille (titulaire d'un élève mineur) ou de l'élève : objectifs et bilans (INC-153).
    pub async fn inclusion_mon_ppre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<PpreVue>, EntDbError> {
        self.in3_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_inc_dossier WHERE etablissement_id = $1 AND eleve_id = $2 AND piste = 'ppre' ORDER BY ouvert_le DESC LIMIT 10")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(ids.len());
        for id in ids {
            v.push(Self::in7_vue(&mut tx, etab, id).await?);
        }
        for p in &mut v {
            p.objectifs.retain(|o| !o.retire);
        }
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "dossier", "lire").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    async fn in7_vue(
        conn: &mut PgConnection,
        etab: Uuid,
        dossier: Uuid,
    ) -> Result<PpreVue, EntDbError> {
        let (echeance, clos): (Option<NaiveDate>, bool) = sqlx::query_as("SELECT echeance, etape = 'clos' FROM ent_inc_dossier WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(dossier).fetch_one(&mut *conn).await.map_err(db)?;
        let l: Vec<(Uuid, Option<String>, String, Option<String>, NaiveDate, Option<String>, Option<DateTime<Utc>>, bool)> = sqlx::query_as(
            "SELECT id, competence, texte, action, echeance, bilan_code, bilan_le, retire_le IS NOT NULL
               FROM ent_inc_ppre_objectif WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY cree_le LIMIT 100")
            .bind(etab).bind(dossier).fetch_all(conn).await.map_err(db)?;
        Ok(PpreVue {
            dossier_id: dossier,
            clos,
            echeance,
            objectifs: l
                .into_iter()
                .map(
                    |(id, competence, texte, action, echeance, bilan, bilan_le, retire)| {
                        ObjectifVue {
                            id,
                            competence,
                            texte,
                            action,
                            echeance,
                            bilan,
                            bilan_le,
                            retire,
                        }
                    },
                )
                .collect(),
        })
    }
}
