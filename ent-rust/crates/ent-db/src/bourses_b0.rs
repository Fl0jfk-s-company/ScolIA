//! Socle 26 (bourses), lot B0 : campagnes et dossiers de bourse (`docs/socles/26_BOURSES.md` §4 à §6). Migration 2610.
//!
//! - **Campagne** : une par année scolaire ; close, elle n'accepte plus de nouveau dossier (les dossiers en cours se décident).
//! - **Dossier** : demande → instruction → accordée ou refusée ; annulation possible avec motif tant que le dossier n'est pas
//!   refusé. Au plus un dossier actif par élève et par campagne. L'accord fixe l'échelon, le montant annuel et le mode de versement
//!   (déduction de la facture ou versement à la famille) ; le refus et l'annulation portent un motif.
//! - **Historique** : un état par version, en ajout seul. Modification concurrente refusée (version lue).
//!
//! Droit : `bourses.gerer` (direction, administrateur, comptabilité). Aucune lecture par la famille ni l'élève à ce lot (B1).
//! Hors de ce lot : barème par échelon et déduction automatique (le barème de la facturation F2 reste la source), fonds social,
//! aides locales, versement, pièces justificatives, lecture par la famille.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const DOSSIER_OUVERT: &str = "bourses.dossier_ouvert";
    pub const DOSSIER_DECIDE: &str = "bourses.dossier_decide";
}

const LIBELLE_MAX: usize = 120;
const MOTIF_MAX: usize = 300;
const REFERENCE_MAX: usize = 80;
const MONTANT_MAX: i64 = 500_000;
const LISTE_MAX: i64 = 1000;

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct CampagneVue {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub libelle: String,
    pub ouverture: NaiveDate,
    pub cloture_prevue: NaiveDate,
    pub close: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierVue {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub echelon: Option<i16>,
    pub montant_annuel_centimes: Option<i64>,
    pub mode_versement: Option<String>,
    pub motif: Option<String>,
    /// Motif codé (lot B1) : seule forme que la famille lit.
    pub motif_code: Option<String>,
    pub reference_externe: Option<String>,
    /// Cycle retenu à l'accord (`college` ou `lycee`, lot B2b) ; absent pour un accord sans cycle.
    pub cycle: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoriqueDossierVue {
    pub version: i32,
    pub geste: String,
    pub statut: String,
    pub echelon: Option<i16>,
    pub montant_annuel_centimes: Option<i64>,
    pub mode_versement: Option<String>,
    pub motif: Option<String>,
    pub motif_code: Option<String>,
    pub auteur_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct CreerCampagne {
    /// `2026-2027`.
    pub annee_scolaire: String,
    pub libelle: String,
    pub ouverture: NaiveDate,
    pub cloture_prevue: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirDossier {
    pub campagne_id: Uuid,
    pub eleve_id: Uuid,
    /// Numéro de dossier de l'administration, s'il existe.
    pub reference_externe: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InstruireDossier {
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccorderDossier {
    pub version: i32,
    pub echelon: i16,
    pub montant_annuel_centimes: i64,
    /// `deduction` (versée à l'établissement, déduite de la facture) ou `famille`.
    pub mode_versement: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MotiverDossier {
    pub version: i32,
    pub motif: String,
    /// Motif codé (lot B1, Q5) : ce que la famille lira à la place du texte libre. Absent : la famille ne voit qu'un motif générique.
    #[serde(default)]
    pub motif_code: Option<String>,
}

/// L'année scolaire s'écrit `AAAA-AAAA` avec deux années consécutives.
pub fn annee_scolaire_valide(a: &str) -> bool {
    let Some((d, f)) = a.split_once('-') else {
        return false;
    };
    if d.len() != 4
        || f.len() != 4
        || !d.chars().all(|c| c.is_ascii_digit())
        || !f.chars().all(|c| c.is_ascii_digit())
    {
        return false;
    }
    match (d.parse::<i32>(), f.parse::<i32>()) {
        (Ok(d), Ok(f)) => f == d + 1 && (1990..=2200).contains(&d),
        _ => false,
    }
}

fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let m = m.trim();
    if texte_ligne(m, 1, MOTIF_MAX) {
        Ok(m.to_string())
    } else {
        Err(refus(
            RefusMetier::Invalide,
            "motif obligatoire (300 caractères au plus, sur une ligne)",
        ))
    }
}

/// Transition permise du dossier : `(statut actuel, geste) → statut suivant`.
pub fn transition(statut: &str, geste: &str) -> Option<&'static str> {
    match (statut, geste) {
        ("demande", "instruction") => Some("instruction"),
        ("demande" | "instruction", "accord") => Some("accordee"),
        ("demande" | "instruction", "refus") => Some("refusee"),
        ("demande" | "instruction" | "accordee", "annulation") => Some("annulee"),
        _ => None,
    }
}

impl PgEnt {
    pub(crate) async fn b0_droit(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::BoursesGerer)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Un agent parent de l'élève (ou en conflit déclaré) ne décide pas de ce dossier. `sql` rend l'élève de `id` ($2) :
    /// littéral des appelants. Un identifiant inconnu passe : le geste répond ensuite « introuvable ».
    pub(crate) async fn b0_sans_conflit(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sql: &'static str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar(sql)
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if let Some(e) = eleve {
            self.exiger_pas_de_conflit(etab, acteur, role, e).await?;
        }
        Ok(())
    }

    pub async fn bourses_campagne_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerCampagne,
    ) -> Result<CampagneVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let libelle = cmd.libelle.trim().to_string();
        if !annee_scolaire_valide(&cmd.annee_scolaire)
            || !texte_ligne(&libelle, 1, LIBELLE_MAX)
            || cmd.cloture_prevue < cmd.ouverture
        {
            return Err(refus(
                RefusMetier::Invalide,
                "année (AAAA-AAAA), libellé ou dates de campagne invalides",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_campagne (id, etablissement_id, annee_scolaire, libelle, ouverture, cloture_prevue, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, annee_scolaire) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&cmd.annee_scolaire)
        .bind(&libelle)
        .bind(cmd.ouverture)
        .bind(cmd.cloture_prevue)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "une campagne existe déjà pour cette année",
            ));
        }
        let vue = b0_campagne(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn bourses_campagnes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CampagneVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id FROM brs_campagne WHERE etablissement_id = $1 ORDER BY annee_scolaire DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(b0_campagne(&mut tx, etab, r.get("id")).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Clôt la campagne : plus aucun dossier ne s'y ouvre. Idempotent.
    pub async fn bourses_campagne_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<CampagneVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE brs_campagne SET close_le = COALESCE(close_le, now()) WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let vue = b0_campagne(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn bourses_dossier_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: OuvrirDossier,
    ) -> Result<DossierVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let reference = match cmd
            .reference_externe
            .as_deref()
            .map(str::trim)
            .filter(|x| !x.is_empty())
        {
            None => None,
            Some(t) if texte_ligne(t, 1, REFERENCE_MAX) => Some(t.to_string()),
            Some(_) => return Err(refus(RefusMetier::Invalide, "référence invalide")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let camp = sqlx::query(
            "SELECT close_le FROM brs_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cmd.campagne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if camp.get::<Option<DateTime<Utc>>, _>("close_le").is_some() {
            return Err(refus(RefusMetier::Conflit, "la campagne est close"));
        }
        let eleve: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(cmd.eleve_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if eleve.is_none() {
            return Err(introuvable());
        }
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM brs_dossier WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND statut <> 'annulee' FOR UPDATE",
        )
        .bind(etab)
        .bind(cmd.campagne_id)
        .bind(cmd.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if deja.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "cet élève a déjà un dossier actif dans cette campagne",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO brs_dossier (id, etablissement_id, campagne_id, eleve_id, reference_externe, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.campagne_id)
        .bind(cmd.eleve_id)
        .bind(&reference)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        b0_historique(&mut tx, etab, id, 1, "demande", acteur).await?;
        b0_evenement(
            &mut tx,
            etab,
            types::DOSSIER_OUVERT,
            id,
            cmd.eleve_id,
            acteur,
        )
        .await?;
        let vue = b0_dossier(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn bourses_dossier_instruire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: InstruireDossier,
    ) -> Result<DossierVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        self.b0_geste(
            etab,
            acteur,
            id,
            cmd.version,
            "instruction",
            None,
            None,
            None,
        )
        .await
    }

    pub async fn bourses_dossier_accorder_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AccorderDossier,
    ) -> Result<DossierVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !(1..=6).contains(&cmd.echelon) {
            return Err(refus(RefusMetier::Invalide, "échelon entre 1 et 6"));
        }
        if !(1..=MONTANT_MAX).contains(&cmd.montant_annuel_centimes) {
            return Err(refus(RefusMetier::Invalide, "montant annuel hors bornes"));
        }
        if !matches!(cmd.mode_versement.as_str(), "deduction" | "famille") {
            return Err(refus(
                RefusMetier::Invalide,
                "mode de versement : deduction ou famille",
            ));
        }
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b0_geste(
            etab,
            acteur,
            id,
            cmd.version,
            "accord",
            None,
            None,
            Some((
                cmd.echelon,
                cmd.montant_annuel_centimes,
                cmd.mode_versement,
                None,
            )),
        )
        .await
    }

    /// Accord avec cycle (lot B2b) : voir `bourses_b2b`.
    pub(crate) async fn b0_accord_cycle(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        cmd: AccorderDossier,
        cycle: String,
    ) -> Result<DossierVue, EntDbError> {
        self.b0_geste(
            etab,
            acteur,
            id,
            cmd.version,
            "accord",
            None,
            None,
            Some((
                cmd.echelon,
                cmd.montant_annuel_centimes,
                cmd.mode_versement,
                Some(cycle),
            )),
        )
        .await
    }

    pub async fn bourses_dossier_refuser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: MotiverDossier,
    ) -> Result<DossierVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let motif = motif_valide(&cmd.motif)?;
        let code = crate::bourses_b1::motif_code_valide(cmd.motif_code.as_deref())?;
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b0_geste(
            etab,
            acteur,
            id,
            cmd.version,
            "refus",
            Some(motif),
            code,
            None,
        )
        .await
    }

    pub async fn bourses_dossier_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: MotiverDossier,
    ) -> Result<DossierVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let motif = motif_valide(&cmd.motif)?;
        let code = crate::bourses_b1::motif_code_valide(cmd.motif_code.as_deref())?;
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
            id,
        )
        .await?;
        self.b0_geste(
            etab,
            acteur,
            id,
            cmd.version,
            "annulation",
            Some(motif),
            code,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn b0_geste(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
        version: i32,
        geste: &str,
        motif: Option<String>,
        motif_code: Option<String>,
        accord: Option<(i16, i64, String, Option<String>)>,
    ) -> Result<DossierVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query("SELECT statut, version, eleve_id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let statut: String = cur.get("statut");
        let eleve: Uuid = cur.get("eleve_id");
        if cur.get::<i32, _>("version") != version {
            return Err(refus(
                RefusMetier::Conflit,
                "le dossier a changé depuis votre lecture",
            ));
        }
        let Some(suivant) = transition(&statut, geste) else {
            return Err(refus(
                RefusMetier::Conflit,
                "ce geste n'est pas permis dans l'état actuel du dossier",
            ));
        };
        let (echelon, montant, mode, cycle) = match &accord {
            Some((e, m, mode, c)) => (Some(*e), Some(*m), Some(mode.clone()), c.clone()),
            None => (None, None, None, None),
        };
        let decide = matches!(geste, "accord" | "refus" | "annulation");
        sqlx::query(
            "UPDATE brs_dossier SET statut = $3, version = version + 1, modifie_le = now(),
                    echelon = CASE WHEN $3 IN ('accordee') THEN $4 ELSE echelon END,
                    montant_annuel_centimes = $5, mode_versement = $6, motif = $7, motif_code = $10,
                    cycle = CASE WHEN $3 = 'accordee' THEN $11 ELSE cycle END,
                    decide_par = CASE WHEN $8 THEN $9 ELSE decide_par END, decide_le = CASE WHEN $8 THEN now() ELSE decide_le END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(suivant)
        .bind(echelon)
        .bind(montant)
        .bind(&mode)
        .bind(&motif)
        .bind(decide)
        .bind(acteur)
        .bind(&motif_code)
        .bind(&cycle)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        b0_historique(&mut tx, etab, id, version + 1, geste, acteur).await?;
        if geste == "annulation" {
            // Lot B4 : les échéances encore prévues s'annulent avec le dossier ; celles déjà versées restent (trace).
            sqlx::query("UPDATE brs_echeance SET statut = 'annulee' WHERE etablissement_id = $1 AND dossier_id = $2 AND statut = 'prevue'")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if decide {
            let evt = b0_evenement(&mut tx, etab, types::DOSSIER_DECIDE, id, eleve, acteur).await?;
            if matches!(geste, "accord" | "refus") {
                crate::bourses_b1::notifier_decision(
                    &mut tx,
                    etab,
                    id,
                    eleve,
                    evt,
                    geste == "accord",
                )
                .await?;
            }
        }
        let vue = b0_dossier(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    pub async fn bourses_dossiers_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne_id: Uuid,
        statut: Option<String>,
    ) -> Result<Vec<DossierVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if statut.as_deref().is_some_and(|s| {
            !matches!(
                s,
                "demande" | "instruction" | "accordee" | "refusee" | "annulee"
            )
        }) {
            return Err(refus(RefusMetier::Invalide, "statut inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id FROM brs_dossier WHERE etablissement_id = $1 AND campagne_id = $2 AND ($3::text IS NULL OR statut = $3)
              ORDER BY cree_le, id LIMIT $4",
        )
        .bind(etab)
        .bind(campagne_id)
        .bind(&statut)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(b0_dossier(&mut tx, etab, r.get("id")).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn bourses_dossiers_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<DossierVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query("SELECT id FROM brs_dossier WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY cree_le DESC, id")
            .bind(etab)
            .bind(eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(b0_dossier(&mut tx, etab, r.get("id")).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn bourses_dossier_historique_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<HistoriqueDossierVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        b0_dossier(&mut tx, etab, id).await?;
        let rows = sqlx::query(
            "SELECT version, geste, statut, echelon, montant_annuel_centimes, mode_versement, motif, motif_code, auteur_user_id, cree_le
               FROM brs_dossier_historique WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY version",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| HistoriqueDossierVue {
                version: r.get("version"),
                geste: r.get("geste"),
                statut: r.get("statut"),
                echelon: r.get("echelon"),
                montant_annuel_centimes: r.get("montant_annuel_centimes"),
                mode_versement: r.get("mode_versement"),
                motif: r.get("motif"),
                motif_code: r.get("motif_code"),
                auteur_user_id: r.get("auteur_user_id"),
                cree_le: r.get("cree_le"),
            })
            .collect())
    }
}

async fn b0_campagne(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CampagneVue, EntDbError> {
    let r = sqlx::query("SELECT id, annee_scolaire, libelle, ouverture, cloture_prevue, close_le FROM brs_campagne WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    Ok(CampagneVue {
        id: r.get("id"),
        annee_scolaire: r.get("annee_scolaire"),
        libelle: r.get("libelle"),
        ouverture: r.get("ouverture"),
        cloture_prevue: r.get("cloture_prevue"),
        close: r.get::<Option<DateTime<Utc>>, _>("close_le").is_some(),
    })
}

async fn b0_dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DossierVue, EntDbError> {
    let r = sqlx::query(
        "SELECT id, campagne_id, eleve_id, statut, echelon, montant_annuel_centimes, mode_versement, motif, motif_code, reference_externe, cycle, version
           FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(DossierVue {
        id: r.get("id"),
        campagne_id: r.get("campagne_id"),
        eleve_id: r.get("eleve_id"),
        statut: r.get("statut"),
        echelon: r.get("echelon"),
        montant_annuel_centimes: r.get("montant_annuel_centimes"),
        mode_versement: r.get("mode_versement"),
        motif: r.get("motif"),
        motif_code: r.get("motif_code"),
        reference_externe: r.get("reference_externe"),
        cycle: r.get("cycle"),
        version: r.get("version"),
    })
}

async fn b0_historique(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    version: i32,
    geste: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO brs_dossier_historique (id, etablissement_id, dossier_id, version, geste, statut, echelon, montant_annuel_centimes,
                mode_versement, motif, motif_code, auteur_user_id)
         SELECT $1, etablissement_id, id, $3, $4, statut, echelon, montant_annuel_centimes, mode_versement, motif, motif_code, $5
           FROM brs_dossier WHERE etablissement_id = $2 AND id = $6",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(version)
    .bind(geste)
    .bind(acteur)
    .bind(id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Enveloppe neutre : identifiants seulement, jamais un statut ni une somme.
pub(crate) async fn b0_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    eleve: Uuid,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    let evt = conn
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: type_name.to_string(),
            aggregate: AggregateKind::Bourse,
            aggregate_id: id,
            eleve_id: Some(eleve),
            payload: serde_json::json!({ "id": id }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
    Ok(evt.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_annee_scolaire_porte_deux_annees_consecutives() {
        assert!(annee_scolaire_valide("2026-2027"));
        assert!(!annee_scolaire_valide("2026-2028"));
        assert!(!annee_scolaire_valide("2026/2027"));
        assert!(!annee_scolaire_valide("26-27"));
        assert!(!annee_scolaire_valide("2026-202a"));
    }

    #[test]
    fn les_transitions_du_dossier_sont_fermees() {
        assert_eq!(transition("demande", "instruction"), Some("instruction"));
        assert_eq!(transition("instruction", "accord"), Some("accordee"));
        assert_eq!(transition("demande", "refus"), Some("refusee"));
        assert_eq!(transition("accordee", "annulation"), Some("annulee"));
        assert_eq!(transition("accordee", "refus"), None);
        assert_eq!(transition("refusee", "annulation"), None);
        assert_eq!(transition("annulee", "accord"), None);
        assert_eq!(transition("instruction", "instruction"), None);
    }
}
