//! Socle 36, lot SO6 : **fonds social** (niveau 1, derrière l'attestation du DPO). Conception : `docs/socles/36_SUIVI_SOCIAL.md` §14.6
//! (SOC-193 à SOC-203, SOC-317) ; R-SOC21 (commission anonymisée), R-SOC22 (remise neutre) ; CSOC-14, CSOC-16, CSOC-45.
//!
//! * La famille (titulaire à autorité parentale) ou l'assistante sociale dépose une demande ; seule l'assistante sociale (membre du
//!   cercle social) instruit : ressources par tranche, composition du foyer, avis.
//! * La commission (membres du cercle « commission ») ne lit que des dossiers **anonymes** : numéro, nature, montant, tranche,
//!   composition, avis. Jamais l'identité (R-SOC21). Elle décide dans la limite des crédits de l'exercice.
//! * Entre deux séances, le chef décide en urgence ; la commission ratifie ensuite (une fois).
//! * Le gestionnaire applique une décision (identité révélée à ce seul moment) ; la remise sur facture (socle 24) s'y rattache par
//!   `facture_ref`, avec un libellé neutre. Montants en centimes.
//! * Hors du lot : déclaration de lien d'un membre avec une famille (SOC-318), pièces justificatives, procès-verbal, remise effective
//!   sur la facture (liaison SO9 avec le socle 24), entretiens et démarches de l'assistante sociale.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

pub const NATURES_AIDE: [&str; 5] = ["cantine", "internat", "voyage", "fournitures", "transport"];
pub const TRANCHES: [&str; 5] = ["t1", "t2", "t3", "t4", "t5"];
pub const COMPOSITIONS: [&str; 5] = [
    "parent_seul",
    "couple",
    "famille_nombreuse",
    "garde_alternee",
    "autre",
];
pub const AVIS: [&str; 3] = ["favorable", "defavorable", "reserve"];
const MONTANT_MAX: i64 = 10_000_000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
            conflit("déjà enregistré")
        }
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        _ => db(e),
    }
}

/// Crédits, engagés et appliqués d'un exercice.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BudgetLigne {
    pub exercice_id: Uuid,
    pub annee: i32,
    pub credit_cantine_centimes: i64,
    pub credit_general_centimes: i64,
    pub engage_cantine_centimes: i64,
    pub engage_general_centimes: i64,
    pub applique_centimes: i64,
}

/// Une demande vue par l'assistante sociale (nominative).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DemandeNominative {
    pub id: Uuid,
    pub numero_anonyme: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub deposee_le: DateTime<Utc>,
    pub instruite: bool,
    pub montant_accorde_centimes: Option<i64>,
}

/// Un dossier vu par la commission : **aucune identité**.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DossierAnonyme {
    pub demande_id: Uuid,
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub tranche_ressources_code: String,
    pub composition_code: String,
    pub avis_ass: String,
    pub decide: bool,
}

/// Ligne du procès-verbal anonyme.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LignePv {
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FactureAImputer {
    pub facture_id: Uuid,
    pub numero: String,
    pub foyer: String,
    pub restant_centimes: i64,
}

/// Une décision à appliquer (identité révélée au seul gestionnaire).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AAppliquer {
    pub decision_id: Uuid,
    pub numero_anonyme: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature_code: String,
    pub montant_accorde_centimes: i64,
    /// Factures sur lesquelles la remise peut s'imputer.
    pub factures: Vec<FactureAImputer>,
}

/// Une aide vue par la famille.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MonAide {
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub deposee_le: DateTime<Utc>,
    pub etat: String,
    pub montant_accorde_centimes: Option<i64>,
}

/// Une séance de la commission, pour choisir celle où inscrire ou décider.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct CommissionLigne {
    pub id: Uuid,
    pub exercice_id: Uuid,
    pub annee: i32,
    pub tenue_le: NaiveDate,
    pub dossiers: i64,
}

/// Un dossier instruit et non décidé (aucune identité) : pour l'inscrire à une séance ou le décider en urgence.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct DossierEnAttente {
    pub demande_id: Uuid,
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    /// L'avis social, pour le seul chef qui peut décider en urgence.
    pub avis_ass: Option<String>,
}

/// Une décision d'urgence qui attend le regard de la commission (aucune identité).
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct UrgenceARatifier {
    pub decision_id: Uuid,
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_accorde_centimes: i64,
}

impl PgEnt {
    /// Séances de la commission, la plus récente d'abord (gestion ou commissaire).
    pub async fn so6_commissions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CommissionLigne>, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, acteur, role, Action::SuiviFondsGerer)
            .await?;
        let action = if gere {
            Action::SuiviFondsGerer
        } else {
            Action::SuiviFondsDecider
        };
        let mut tx = self.psy_ouvrir(etab, acteur, role, action).await?;
        if !gere && !Self::fs_commissaire(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let l = sqlx::query_as::<_, CommissionLigne>(
            "SELECT c.id, c.exercice_id, x.annee, c.tenue_le, \
                    (SELECT count(*) FROM ent_fs_commission_demande d WHERE d.etablissement_id = c.etablissement_id AND d.commission_id = c.id) AS dossiers \
               FROM ent_fs_commission c JOIN ent_fs_exercice x ON x.etablissement_id = c.etablissement_id AND x.id = c.exercice_id \
              WHERE c.etablissement_id = $1 ORDER BY c.tenue_le DESC, c.id LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Les dossiers instruits et non décidés, anonymes : la gestion les inscrit à une séance, le chef décide en urgence. Ni l'un
    /// ni l'autre ne lit la liste nominative, réservée à l'assistante sociale.
    pub async fn so6_en_attente(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DossierEnAttente>, EntDbError> {
        let urgence = role == "direction"
            && self
                .a_action_etablissement(etab, acteur, role, Action::SuiviFondsDecider)
                .await?;
        let action = if urgence {
            Action::SuiviFondsDecider
        } else {
            Action::SuiviFondsGerer
        };
        let mut tx = self.psy_ouvrir(etab, acteur, role, action).await?;
        let l = sqlx::query_as::<_, DossierEnAttente>(
            "SELECT d.id AS demande_id, d.numero_anonyme, d.nature_code, d.montant_demande_centimes, \
                    CASE WHEN $2 THEN i.avis_ass END AS avis_ass \
               FROM ent_fs_demande d JOIN ent_fs_instruction i ON i.etablissement_id = d.etablissement_id AND i.demande_id = d.id \
              WHERE d.etablissement_id = $1 \
                AND NOT EXISTS (SELECT 1 FROM ent_fs_decision c WHERE c.etablissement_id = d.etablissement_id AND c.demande_id = d.id) \
              ORDER BY d.deposee_le, d.id LIMIT 300",
        )
        .bind(etab)
        .bind(urgence)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Les décisions d'urgence non ratifiées (commissaires).
    pub async fn so6_urgences_a_ratifier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<UrgenceARatifier>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsDecider)
            .await?;
        if !Self::fs_commissaire(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let l = sqlx::query_as::<_, UrgenceARatifier>(
            "SELECT c.id AS decision_id, d.numero_anonyme, c.nature_code, c.montant_accorde_centimes \
               FROM ent_fs_decision c JOIN ent_fs_demande d ON d.etablissement_id = c.etablissement_id AND d.id = c.demande_id \
              WHERE c.etablissement_id = $1 AND c.urgence AND c.ratifiee_le IS NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_fs_retrait r WHERE r.etablissement_id = d.etablissement_id AND r.demande_id = d.id \
                    AND r.membre_user_id = ANY (public.ent_individu_comptes($1, $2))) \
              ORDER BY d.numero_anonyme LIMIT 100",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    pub(crate) async fn fs_membre(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        cercle: &str,
    ) -> Result<bool, EntDbError> {
        let Some(agent) = Self::suivi_agent_de(&mut *conn, etab, acteur).await? else {
            return Ok(false);
        };
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = $2 AND agent_id = $3 AND au IS NULL)",
        )
        .bind(etab)
        .bind(cercle)
        .bind(agent)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
    }

    /// Vérifie qu'un montant respecte les crédits restants de l'exercice de la demande.
    async fn fs_credit_ok(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        demande: Uuid,
        nature: &str,
        montant: i64,
    ) -> Result<(), EntDbError> {
        let (cantine, general, engage_cantine, engage_general): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT x.credit_cantine_centimes, x.credit_general_centimes, \
                    COALESCE((SELECT sum(dc.montant_accorde_centimes) FROM ent_fs_decision dc JOIN ent_fs_demande dm ON dm.etablissement_id = dc.etablissement_id AND dm.id = dc.demande_id \
                               WHERE dm.etablissement_id = x.etablissement_id AND dm.exercice_id = x.id AND dc.nature_code = 'cantine'), 0)::bigint, \
                    COALESCE((SELECT sum(dc.montant_accorde_centimes) FROM ent_fs_decision dc JOIN ent_fs_demande dm ON dm.etablissement_id = dc.etablissement_id AND dm.id = dc.demande_id \
                               WHERE dm.etablissement_id = x.etablissement_id AND dm.exercice_id = x.id AND dc.nature_code <> 'cantine'), 0)::bigint \
               FROM ent_fs_exercice x JOIN ent_fs_demande d ON d.etablissement_id = x.etablissement_id AND d.exercice_id = x.id \
              WHERE d.etablissement_id = $1 AND d.id = $2",
        )
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| match e {
            sqlx::Error::RowNotFound => introuvable(),
            e => db(e),
        })?;
        let (credit, engage) = if nature == "cantine" {
            (cantine, engage_cantine)
        } else {
            (general, engage_general)
        };
        if engage + montant > credit {
            return Err(conflit("les crédits de l'exercice sont dépassés"));
        }
        Ok(())
    }

    /// Ouvre l'exercice d'une année (crédits cantine et général).
    pub async fn so6_exercice_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: i32,
        credit_cantine_centimes: i64,
        credit_general_centimes: i64,
    ) -> Result<Uuid, EntDbError> {
        if !(0..=MONTANT_MAX * 100).contains(&credit_cantine_centimes)
            || !(0..=MONTANT_MAX * 100).contains(&credit_general_centimes)
        {
            return Err(refus("crédit invalide"));
        }
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsGerer)
            .await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_fs_exercice (id, etablissement_id, annee, credit_cantine_centimes, credit_general_centimes, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id).bind(etab).bind(annee).bind(credit_cantine_centimes).bind(credit_general_centimes).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "fonds_exercice",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Budget du fonds : agrégats seulement (SOC-203).
    pub async fn so6_budget(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<BudgetLigne>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsGerer)
            .await?;
        let l: Vec<(Uuid, i32, i64, i64, i64, i64, i64)> = sqlx::query_as(
            "SELECT x.id, x.annee, x.credit_cantine_centimes, x.credit_general_centimes, \
                    COALESCE(sum(dc.montant_accorde_centimes) FILTER (WHERE dc.nature_code = 'cantine'), 0)::bigint, \
                    COALESCE(sum(dc.montant_accorde_centimes) FILTER (WHERE dc.nature_code <> 'cantine'), 0)::bigint, \
                    COALESCE(sum(ap.montant_centimes), 0)::bigint \
               FROM ent_fs_exercice x \
               LEFT JOIN ent_fs_demande dm ON dm.etablissement_id = x.etablissement_id AND dm.exercice_id = x.id \
               LEFT JOIN ent_fs_decision dc ON dc.etablissement_id = dm.etablissement_id AND dc.demande_id = dm.id \
               LEFT JOIN ent_fs_application ap ON ap.etablissement_id = dc.etablissement_id AND ap.decision_id = dc.id \
              WHERE x.etablissement_id = $1 GROUP BY x.id ORDER BY x.annee DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(exercice_id, annee, a, b, c, d, e)| BudgetLigne {
                exercice_id,
                annee,
                credit_cantine_centimes: a,
                credit_general_centimes: b,
                engage_cantine_centimes: c,
                engage_general_centimes: d,
                applique_centimes: e,
            })
            .collect())
    }

    /// Dépose une demande d'aide (SOC-193, SOC-194) : l'assistante sociale (cercle social) pour une famille, ou un titulaire pour son
    /// enfant. Renvoie le numéro anonyme. L'exercice est celui de l'année en cours.
    pub async fn so6_demande_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        nature: &str,
        montant_centimes: i64,
    ) -> Result<(Uuid, String), EntDbError> {
        if !NATURES_AIDE.contains(&nature) || !(1..=MONTANT_MAX).contains(&montant_centimes) {
            return Err(refus("nature ou montant invalide"));
        }
        let ass = self
            .a_action_etablissement(etab, acteur, role, Action::SuiviFondsInstruire)
            .await?;
        let action = if ass {
            Action::SuiviFondsInstruire
        } else {
            Action::SuiviAideDemander
        };
        let mut tx = self.psy_ouvrir(etab, acteur, role, action).await?;
        if ass {
            if !Self::fs_membre(&mut tx, etab, acteur, "social").await? {
                return Err(EntDbError::Forbidden);
            }
        } else if !Self::psy_titulaire(&mut tx, etab, eleve, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let annee = Utc::now().year();
        let exercice: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_fs_exercice WHERE etablissement_id = $1 AND annee = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let exercice = exercice.ok_or_else(|| refus("aucun exercice ouvert pour cette année"))?;
        let rang: i64 = sqlx::query_scalar(
            "SELECT count(*) + 1 FROM ent_fs_demande WHERE etablissement_id = $1 AND exercice_id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let numero = format!("FS-{annee}-{rang:04}");
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_fs_demande (id, etablissement_id, exercice_id, numero_anonyme, eleve_id, nature_code, montant_demande_centimes, deposee_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(id).bind(etab).bind(exercice).bind(&numero).bind(eleve).bind(nature).bind(montant_centimes).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "aide_demandee",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok((id, numero))
    }

    /// Les demandes, nominatives, pour l'assistante sociale (cercle social).
    pub async fn so6_demandes_nominatives(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeNominative>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsInstruire)
            .await?;
        if !Self::fs_membre(&mut tx, etab, acteur, "social").await? {
            return Err(EntDbError::Forbidden);
        }
        let l: Vec<(Uuid, String, Uuid, String, String, i64, DateTime<Utc>, bool, Option<i64>)> = sqlx::query_as(
            "SELECT d.id, d.numero_anonyme, d.eleve_id, trim(e.prenom || ' ' || e.nom), d.nature_code, d.montant_demande_centimes, d.deposee_le, \
                    EXISTS (SELECT 1 FROM ent_fs_instruction i WHERE i.etablissement_id = d.etablissement_id AND i.demande_id = d.id), \
                    (SELECT c.montant_accorde_centimes FROM ent_fs_decision c WHERE c.etablissement_id = d.etablissement_id AND c.demande_id = d.id) \
               FROM ent_fs_demande d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id \
              WHERE d.etablissement_id = $1 ORDER BY d.deposee_le DESC, d.id LIMIT 300",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "aides_lues",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    numero_anonyme,
                    eleve_id,
                    eleve_nom,
                    nature_code,
                    montant_demande_centimes,
                    deposee_le,
                    instruite,
                    montant_accorde_centimes,
                )| DemandeNominative {
                    id,
                    numero_anonyme,
                    eleve_id,
                    eleve_nom,
                    nature_code,
                    montant_demande_centimes,
                    deposee_le,
                    instruite,
                    montant_accorde_centimes,
                },
            )
            .collect())
    }

    /// Instruit une demande (SOC-195) : tranche de ressources, composition, avis. Une seule fois.
    pub async fn so6_instruire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        tranche: &str,
        composition: &str,
        avis: &str,
    ) -> Result<(), EntDbError> {
        if !TRANCHES.contains(&tranche)
            || !COMPOSITIONS.contains(&composition)
            || !AVIS.contains(&avis)
        {
            return Err(refus("tranche, composition ou avis inconnu"));
        }
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM ent_fs_demande WHERE etablissement_id = $1 AND id = $2",
            demande,
        )
        .await?;
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsInstruire)
            .await?;
        if !Self::fs_membre(&mut tx, etab, acteur, "social").await? {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("INSERT INTO ent_fs_instruction (id, etablissement_id, demande_id, tranche_ressources_code, composition_code, avis_ass, instruit_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4()).bind(etab).bind(demande).bind(tranche).bind(composition).bind(avis).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "social",
            "aide_instruite",
            Some(demande),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Crée une séance de commission.
    pub async fn so6_commission_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        exercice: Uuid,
        tenue_le: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsGerer)
            .await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_fs_commission (id, etablissement_id, exercice_id, tenue_le, cree_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id).bind(etab).bind(exercice).bind(tenue_le).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "commission_creee",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Inscrit un dossier instruit et non décidé à l'ordre du jour (SOC-197).
    pub async fn so6_commission_inscrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commission: Uuid,
        demande: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsGerer)
            .await?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fs_instruction i WHERE i.etablissement_id = $1 AND i.demande_id = $2) \
               AND NOT EXISTS (SELECT 1 FROM ent_fs_decision c WHERE c.etablissement_id = $1 AND c.demande_id = $2)",
        )
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(conflit("le dossier doit être instruit et non décidé"));
        }
        sqlx::query("INSERT INTO ent_fs_commission_demande (id, etablissement_id, commission_id, demande_id, inscrite_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4()).bind(etab).bind(commission).bind(demande).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "commission_inscription",
            Some(demande),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Membre de la commission, ou chef (rôle direction) : seuls à décider.
    async fn fs_commissaire(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<bool, EntDbError> {
        Self::fs_membre(conn, etab, acteur, "commission").await
    }

    /// Retrait d'un commissaire pour lien avec la famille (SOC-318, CSOC-15) : le dossier disparaît de sa vue et il ne le décide ni
    /// ne le ratifie plus. Définitif.
    pub async fn so6_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsDecider)
            .await?;
        if !Self::fs_commissaire(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let inscrit: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fs_commission_demande WHERE etablissement_id = $1 AND demande_id = $2)",
        )
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !inscrit {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_fs_retrait (id, etablissement_id, demande_id, membre_user_id) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(demande)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "commission",
            "retrait_declare",
            Some(demande),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le commissaire s'est-il retiré de ce dossier ?
    async fn fs_retire(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        demande: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fs_retrait WHERE etablissement_id = $1 AND demande_id = $2 \
                 AND membre_user_id = ANY (public.ent_individu_comptes($1, $3)))",
        )
        .bind(etab)
        .bind(demande)
        .bind(acteur)
        .fetch_one(conn)
        .await
        .map_err(db)
    }

    /// Procès-verbal anonyme d'une séance (SOC-319) : numéro, nature, montant accordé. Aucune identité.
    pub async fn so6_proces_verbal(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commission: Uuid,
    ) -> Result<Vec<LignePv>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsGerer)
            .await?;
        let l: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT d.numero_anonyme, c.nature_code, d.montant_demande_centimes, c.montant_accorde_centimes \
               FROM ent_fs_commission_demande cd \
               JOIN ent_fs_demande d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.demande_id \
               JOIN ent_fs_decision c ON c.etablissement_id = d.etablissement_id AND c.demande_id = d.id \
              WHERE cd.etablissement_id = $1 AND cd.commission_id = $2 ORDER BY d.numero_anonyme",
        )
        .bind(etab)
        .bind(commission)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "pv_exporte",
            Some(commission),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    numero_anonyme,
                    nature_code,
                    montant_demande_centimes,
                    montant_accorde_centimes,
                )| LignePv {
                    numero_anonyme,
                    nature_code,
                    montant_demande_centimes,
                    montant_accorde_centimes,
                },
            )
            .collect())
    }

    /// Les dossiers anonymes d'une séance (SOC-196) : **aucune identité** (R-SOC21).
    pub async fn so6_commission_dossiers(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commission: Uuid,
    ) -> Result<Vec<DossierAnonyme>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsDecider)
            .await?;
        if !Self::fs_commissaire(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let l: Vec<(Uuid, String, String, i64, String, String, String, bool)> = sqlx::query_as(
            "SELECT d.id, d.numero_anonyme, d.nature_code, d.montant_demande_centimes, i.tranche_ressources_code, i.composition_code, i.avis_ass, \
                    EXISTS (SELECT 1 FROM ent_fs_decision c WHERE c.etablissement_id = d.etablissement_id AND c.demande_id = d.id) \
               FROM ent_fs_commission_demande cd \
               JOIN ent_fs_demande d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.demande_id \
               JOIN ent_fs_instruction i ON i.etablissement_id = d.etablissement_id AND i.demande_id = d.id \
              WHERE cd.etablissement_id = $1 AND cd.commission_id = $2 \
                AND NOT EXISTS (SELECT 1 FROM ent_fs_retrait r WHERE r.etablissement_id = d.etablissement_id AND r.demande_id = d.id \
                    AND r.membre_user_id = ANY (public.ent_individu_comptes($1, $3))) \
              ORDER BY d.numero_anonyme",
        )
        .bind(etab)
        .bind(commission)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "commission",
            "dossiers_lus",
            Some(commission),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    demande_id,
                    numero_anonyme,
                    nature_code,
                    montant_demande_centimes,
                    tranche_ressources_code,
                    composition_code,
                    avis_ass,
                    decide,
                )| DossierAnonyme {
                    demande_id,
                    numero_anonyme,
                    nature_code,
                    montant_demande_centimes,
                    tranche_ressources_code,
                    composition_code,
                    avis_ass,
                    decide,
                },
            )
            .collect())
    }

    /// Décision de la commission (SOC-198) sur un dossier inscrit à sa séance, dans la limite des crédits.
    pub async fn so6_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commission: Uuid,
        demande: Uuid,
        montant_centimes: i64,
        nature: &str,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES_AIDE.contains(&nature) || !(0..=MONTANT_MAX).contains(&montant_centimes) {
            return Err(refus("nature ou montant invalide"));
        }
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM ent_fs_demande WHERE etablissement_id = $1 AND id = $2",
            demande,
        )
        .await?;
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsDecider)
            .await?;
        if !Self::fs_commissaire(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let inscrit: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fs_commission_demande WHERE etablissement_id = $1 AND commission_id = $2 AND demande_id = $3)",
        )
        .bind(etab)
        .bind(commission)
        .bind(demande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !inscrit {
            return Err(introuvable());
        }
        if Self::fs_retire(&mut tx, etab, acteur, demande).await? {
            return Err(EntDbError::Forbidden);
        }
        Self::fs_credit_ok(&mut tx, etab, demande, nature, montant_centimes).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_fs_decision (id, etablissement_id, demande_id, commission_id, urgence, montant_accorde_centimes, nature_code, decide_par) VALUES ($1,$2,$3,$4,false,$5,$6,$7)")
            .bind(id).bind(etab).bind(demande).bind(commission).bind(montant_centimes).bind(nature).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "commission",
            "aide_decidee",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Décision d'urgence du chef entre deux séances (SOC-199, CSOC-45), à ratifier ensuite par la commission.
    pub async fn so6_decision_urgence(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        montant_centimes: i64,
        nature: &str,
    ) -> Result<Uuid, EntDbError> {
        if role != "direction" {
            return Err(EntDbError::Forbidden);
        }
        if !NATURES_AIDE.contains(&nature) || !(0..=MONTANT_MAX).contains(&montant_centimes) {
            return Err(refus("nature ou montant invalide"));
        }
        self.b0_sans_conflit(
            etab,
            acteur,
            role,
            "SELECT eleve_id FROM ent_fs_demande WHERE etablissement_id = $1 AND id = $2",
            demande,
        )
        .await?;
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsDecider)
            .await?;
        let instruite: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fs_instruction WHERE etablissement_id = $1 AND demande_id = $2)",
        )
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !instruite {
            return Err(conflit("le dossier doit être instruit"));
        }
        if Self::fs_retire(&mut tx, etab, acteur, demande).await? {
            return Err(EntDbError::Forbidden);
        }
        Self::fs_credit_ok(&mut tx, etab, demande, nature, montant_centimes).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_fs_decision (id, etablissement_id, demande_id, commission_id, urgence, montant_accorde_centimes, nature_code, decide_par) VALUES ($1,$2,$3,NULL,true,$4,$5,$6)")
            .bind(id).bind(etab).bind(demande).bind(montant_centimes).bind(nature).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "aide_decidee_urgence",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// La commission ratifie une décision d'urgence (une seule fois).
    pub async fn so6_ratifier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        decision: Uuid,
    ) -> Result<(), EntDbError> {
        self.b0_sans_conflit(etab, acteur, role, "SELECT d.eleve_id FROM ent_fs_decision c JOIN ent_fs_demande d ON d.etablissement_id = c.etablissement_id AND d.id = c.demande_id WHERE c.etablissement_id = $1 AND c.id = $2", decision).await?;
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsDecider)
            .await?;
        if !Self::fs_commissaire(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        // La ratification est le regard d'une autre personne (comptes du même individu compris), relu sous verrou.
        let meme: Option<bool> = sqlx::query_scalar::<_, Option<bool>>(
            "SELECT decide_par = ANY (public.ent_individu_comptes($1, $3)) FROM ent_fs_decision
              WHERE etablissement_id = $1 AND id = $2 AND urgence AND ratifiee_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(decision)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        if meme == Some(true) {
            return Err(conflit(
                "la ratification revient à une autre personne que celle qui a décidé",
            ));
        }
        let demande: Option<Uuid> = sqlx::query_scalar(
            "SELECT demande_id FROM ent_fs_decision WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(decision)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(demande) = demande {
            if Self::fs_retire(&mut tx, etab, acteur, demande).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        let r = sqlx::query("UPDATE ent_fs_decision SET ratifiee_le = now() WHERE etablissement_id = $1 AND id = $2 AND urgence AND ratifiee_le IS NULL")
            .bind(etab).bind(decision)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "commission",
            "aide_ratifiee",
            Some(decision),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Décisions accordées pas encore appliquées (SOC-200) : l'identité n'est révélée qu'ici, au gestionnaire. Une décision d'urgence
    /// non ratifiée ne s'applique pas.
    pub async fn so6_a_appliquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AAppliquer>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsAppliquer)
            .await?;
        let l: Vec<(Uuid, String, Uuid, String, String, i64)> = sqlx::query_as(
            "SELECT c.id, d.numero_anonyme, d.eleve_id, trim(e.prenom || ' ' || e.nom), c.nature_code, c.montant_accorde_centimes \
               FROM ent_fs_decision c JOIN ent_fs_demande d ON d.etablissement_id = c.etablissement_id AND d.id = c.demande_id \
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id \
              WHERE c.etablissement_id = $1 AND c.montant_accorde_centimes > 0 AND (NOT c.urgence OR c.ratifiee_le IS NOT NULL) \
                AND NOT EXISTS (SELECT 1 FROM ent_fs_application a WHERE a.etablissement_id = c.etablissement_id AND a.decision_id = c.id) \
              ORDER BY c.decide_le, c.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "aides_a_appliquer_lues",
            None,
            None,
        )
        .await?;
        let mut sortie = Vec::with_capacity(l.len());
        for (
            decision_id,
            numero_anonyme,
            eleve_id,
            eleve_nom,
            nature_code,
            montant_accorde_centimes,
        ) in l
        {
            let factures = Self::so6_factures(&mut tx, etab, decision_id).await?;
            sortie.push(AAppliquer {
                decision_id,
                numero_anonyme,
                eleve_id,
                eleve_nom,
                nature_code,
                montant_accorde_centimes,
                factures,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    /// Factures émises portant l'élève et encore créditables. Si la demande vient d'un responsable de l'élève, seuls ses foyers sont
    /// proposés (CSOC-16 : l'aide va au foyer demandeur, l'autre foyer n'en sait rien). Déposée par le service social ou par
    /// l'élève, elle peut aller à chacun de ses foyers.
    async fn so6_factures(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        decision: Uuid,
    ) -> Result<Vec<FactureAImputer>, EntDbError> {
        let (eleve, demandeur): (Uuid, Uuid) = sqlx::query_as(
            "SELECT d.eleve_id, d.deposee_par FROM ent_fs_decision c JOIN ent_fs_demande d \
                 ON d.etablissement_id = c.etablissement_id AND d.id = c.demande_id \
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(decision)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let liens: Vec<Option<Uuid>> = sqlx::query_scalar(
            "SELECT foyer_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(demandeur)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let foyers: Option<Vec<Uuid>> = if liens.is_empty() {
            None
        } else {
            let mut f = crate::finances_ajustements::foyers_payeurs(conn, etab, demandeur).await?;
            f.extend(liens.into_iter().flatten());
            Some(f)
        };
        let l: Vec<(Uuid, String, String, i64)> = sqlx::query_as(
            "SELECT f.id, f.numero, COALESCE(y.libelle, 'Foyer sans nom'), \
                    (f.total_centimes - COALESCE((SELECT -SUM(a.total_centimes) FROM ent_fac_facture a \
                        WHERE a.etablissement_id = f.etablissement_id AND a.facture_origine_id = f.id AND a.type_piece = 'avoir'), 0))::bigint \
               FROM ent_fac_facture f LEFT JOIN ent_foyer y ON y.id = f.foyer_id \
              WHERE f.etablissement_id = $1 AND f.type_piece = 'facture' AND f.statut <> 'brouillon' \
                AND ($3::uuid[] IS NULL OR f.foyer_id = ANY($3)) \
                AND EXISTS (SELECT 1 FROM ent_fac_ligne li WHERE li.etablissement_id = $1 AND li.facture_id = f.id AND li.eleve_id = $2) \
              ORDER BY f.created_at DESC LIMIT 12",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&foyers)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .filter(|(.., restant)| *restant > 0)
            .map(
                |(facture_id, numero, foyer, restant_centimes)| FactureAImputer {
                    facture_id,
                    numero,
                    foyer,
                    restant_centimes,
                },
            )
            .collect())
    }

    /// Enregistre l'application d'une décision (une seule fois). Avec `facture_ref`, un avoir en brouillon, au libellé neutre
    /// (R-SOC22), est préparé sur cette facture : la facturation reste à émettre par une personne.
    pub async fn so6_appliquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        decision: Uuid,
        facture_ref: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.b0_sans_conflit(etab, acteur, role, "SELECT d.eleve_id FROM ent_fs_decision c JOIN ent_fs_demande d ON d.etablissement_id = c.etablissement_id AND d.id = c.demande_id WHERE c.etablissement_id = $1 AND c.id = $2", decision).await?;
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviFondsAppliquer)
            .await?;
        let r = sqlx::query(
            "INSERT INTO ent_fs_application (id, etablissement_id, decision_id, facture_ref, montant_centimes, applique_par) \
             SELECT $3, c.etablissement_id, c.id, $4, c.montant_accorde_centimes, $5 FROM ent_fs_decision c \
              WHERE c.etablissement_id = $1 AND c.id = $2 AND c.montant_accorde_centimes > 0 AND (NOT c.urgence OR c.ratifiee_le IS NOT NULL)",
        )
        .bind(etab)
        .bind(decision)
        .bind(Uuid::new_v4())
        .bind(facture_ref)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        if let Some(facture) = facture_ref {
            let montant: i64 = sqlx::query_scalar(
                "SELECT montant_centimes FROM ent_fs_application WHERE etablissement_id = $1 AND decision_id = $2",
            )
            .bind(etab)
            .bind(decision)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let possible = Self::so6_factures(&mut tx, etab, decision)
                .await?
                .into_iter()
                .any(|f| f.facture_id == facture && f.restant_centimes >= montant);
            if !possible {
                return Err(conflit(
                    "cette facture ne peut pas recevoir l'aide : autre foyer, autre élève ou reste à créditer insuffisant",
                ));
            }
            // L'avoir valide sa propre transaction : en cas de refus, l'application est annulée avec `tx`.
            self.creer_avoir_for_actor(
                etab,
                acteur,
                role,
                facture,
                &ent_types::finances::AvoirBody {
                    motif: "Participation exceptionnelle".into(),
                    montant_centimes: Some(montant),
                    lignes: Vec::new(),
                },
            )
            .await?;
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "aide_appliquee",
            Some(decision),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les demandes de la famille (SOC-193) : état et montant accordé, sans le détail de l'instruction.
    pub async fn so6_mes_aides(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MonAide>, EntDbError> {
        let mut tx = self
            .psy_ouvrir(etab, acteur, role, Action::SuiviAideDemander)
            .await?;
        let l: Vec<(String, String, i64, DateTime<Utc>, bool, Option<i64>, bool)> = sqlx::query_as(
            "SELECT d.numero_anonyme, d.nature_code, d.montant_demande_centimes, d.deposee_le, \
                    EXISTS (SELECT 1 FROM ent_fs_instruction i WHERE i.etablissement_id = d.etablissement_id AND i.demande_id = d.id), \
                    (SELECT c.montant_accorde_centimes FROM ent_fs_decision c WHERE c.etablissement_id = d.etablissement_id AND c.demande_id = d.id \
                        AND (NOT c.urgence OR c.ratifiee_le IS NOT NULL)), \
                    EXISTS (SELECT 1 FROM ent_fs_decision c JOIN ent_fs_application a ON a.etablissement_id = c.etablissement_id AND a.decision_id = c.id \
                             WHERE c.etablissement_id = d.etablissement_id AND c.demande_id = d.id) \
               FROM ent_fs_demande d WHERE d.etablissement_id = $1 AND d.deposee_par = $2 ORDER BY d.deposee_le DESC, d.id LIMIT 100",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    numero_anonyme,
                    nature_code,
                    montant_demande_centimes,
                    deposee_le,
                    instruite,
                    accorde,
                    appliquee,
                )| MonAide {
                    numero_anonyme,
                    nature_code,
                    montant_demande_centimes,
                    deposee_le,
                    etat: match (appliquee, accorde.is_some(), instruite) {
                        (true, _, _) => "appliquee",
                        (_, true, _) => "decidee",
                        (_, _, true) => "en_commission",
                        _ => "deposee",
                    }
                    .to_string(),
                    montant_accorde_centimes: accorde,
                },
            )
            .collect())
    }
}
