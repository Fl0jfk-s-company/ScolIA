//! Socle 37 (orientation), lot OR2 : plan d'orientation de l'année, activités, public visé, encadrants, intervenants extérieurs,
//! participations et pointage (`docs/socles/37_ORIENTATION.md` §7, §19.1, §19.2, §23). Migrations 2742 et 2743.
//!
//! - **Plan** (ORI-100) : un plan par année ; par niveau, des objectifs et les demi-journées prévues (préréglage 4, R-OR8).
//!   Publication du plan, reprise des niveaux depuis l'année précédente (ORI-101).
//! - **Couverture** (R-OR8) : demi-journées planifiées par niveau (activités non annulées dont le type compte pour une demi-journée ;
//!   une activité de six heures ou plus compte deux demi-journées) comparées au prévu. Aucun calcul de barème (R-OR13).
//! - **Activités** (ORI-102 à ORI-104) : brouillon → publiée → tenue → bilan, ou annulée avec motif (jamais effacée une fois publiée,
//!   R-OR7). Public visé par niveau, classe ou groupe. À la publication d'une activité **imposée**, les participants sont calculés
//!   **à la date de l'activité** depuis les affectations (R-OR5). Capacité et liste d'attente pour les activités à volontaires.
//! - **Encadrants** (personnes de l'établissement) et **intervenants extérieurs** (sans compte, aucune donnée d'élève, R-OR6).
//! - **Pointage** : par un encadrant de l'activité ou un porteur de `orientation.plan_gerer`.
//!
//! Droits : `orientation.plan_gerer` écrit tout ; la lecture est ouverte aussi à `orientation.catalogue_gerer` et aux encadrants de
//! l'activité. Hors de ce lot : inscription par l'élève ou la famille, rattachement à l'agenda et aux sorties (suite d'OR2).

use chrono::{DateTime, Utc};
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
    pub const PLAN_PUBLIE: &str = "orientation.plan_publie";
    pub const ACTIVITE_PUBLIEE: &str = "orientation.activite_publiee";
    pub const ACTIVITE_ANNULEE: &str = "orientation.activite_annulee";
}

const LISTE_MAX: i64 = 500;
/// Durée à partir de laquelle une activité compte deux demi-journées (convention de la couverture, R-OR8).
pub const MINUTES_DEUX_DEMI_JOURNEES: i64 = 360;

// ───────────────────────────── Règles pures ─────────────────────────────

/// Demi-journées qu'une activité de cette durée représente : une en dessous de six heures, deux au-delà.
pub fn demi_journees_de(minutes: i64) -> i32 {
    if minutes >= MINUTES_DEUX_DEMI_JOURNEES {
        2
    } else {
        1
    }
}

/// `(prévu, planifié)` → écart signé : négatif = il manque des demi-journées.
pub fn ecart_couverture(prevu: i32, planifie: i32) -> i32 {
    planifie - prevu
}

fn texte_opt(
    t: Option<&str>,
    max: usize,
    quoi: &'static str,
) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(x) if texte_ligne(x, 1, max) => Ok(Some(x.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, quoi)),
    }
}

fn bloc_opt(t: Option<&str>, max: usize, quoi: &'static str) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim).filter(|x| !x.is_empty()) {
        None => Ok(None),
        Some(x) if x.chars().count() <= max => Ok(Some(x.to_string())),
        Some(_) => Err(refus(RefusMetier::Invalide, quoi)),
    }
}

// ───────────────────────────── Vues ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct PlanNiveauVue {
    pub niveau_id: Uuid,
    pub niveau_code: String,
    pub niveau_libelle: String,
    pub objectifs: Option<String>,
    pub demi_journees_prevues: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanVue {
    pub annee_id: Uuid,
    /// `false` : aucun plan enregistré (version 0, état brouillon).
    pub existe: bool,
    pub etat: String,
    pub publie_le: Option<DateTime<Utc>>,
    pub version: i32,
    pub niveaux: Vec<PlanNiveauVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CouvertureNiveauVue {
    pub niveau_id: Uuid,
    pub niveau_code: String,
    pub niveau_libelle: String,
    pub prevues: i32,
    pub planifiees: i32,
    pub activites: i32,
    /// Négatif : il manque des demi-journées.
    pub ecart: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicVue {
    pub id: Uuid,
    pub niveau_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EncadrantVue {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntervenantVue {
    pub id: Uuid,
    pub nom: String,
    pub structure: Option<String>,
    pub domaine: Option<String>,
    pub courriel_pro: Option<String>,
    pub telephone_pro: Option<String>,
    pub archive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiviteIntervenantVue {
    pub intervenant: IntervenantVue,
    pub confirme_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiviteResume {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub capacite: Option<i32>,
    pub mode_public: String,
    pub etat: String,
    pub inscrits: i64,
    pub en_attente: i64,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiviteVue {
    #[serde(flatten)]
    pub resume: ActiviteResume,
    pub description: Option<String>,
    pub motif_annulation: Option<String>,
    pub bilan: Option<String>,
    pub compte_demi_journee: bool,
    pub public: Vec<PublicVue>,
    pub encadrants: Vec<EncadrantVue>,
    pub intervenants: Vec<ActiviteIntervenantVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParticipationVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub inscription: String,
    pub presence: String,
    pub source: Option<String>,
    pub pointe_le: Option<DateTime<Utc>>,
}

// ───────────────────────────── Commandes ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct EcrirePlanNiveau {
    #[serde(default)]
    pub objectifs: Option<String>,
    pub demi_journees_prevues: i16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VersionLue {
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcrireActivite {
    pub type_id: Uuid,
    pub titre: String,
    #[serde(default)]
    pub description: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    #[serde(default)]
    pub lieu: Option<String>,
    #[serde(default)]
    pub capacite: Option<i32>,
    /// `impose` ou `volontaires`.
    pub mode_public: String,
    /// Ignorée à la création.
    #[serde(default)]
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterPublic {
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnnulerActivite {
    pub motif: String,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcrireBilan {
    pub bilan: String,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pointage {
    /// `present`, `absent`, `excuse` ou `inconnue` (annule le pointage).
    pub presence: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcrireIntervenant {
    pub nom: String,
    #[serde(default)]
    pub structure: Option<String>,
    #[serde(default)]
    pub domaine: Option<String>,
    #[serde(default)]
    pub courriel_pro: Option<String>,
    #[serde(default)]
    pub telephone_pro: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltreActivites {
    #[serde(default)]
    pub etat: Option<String>,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
}

const ETATS: [&str; 5] = ["brouillon", "publiee", "tenue", "bilan", "annulee"];

fn est_doublon(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

struct ActiviteEtat {
    etat: String,
    mode_public: String,
    capacite: Option<i32>,
    annee_id: Uuid,
    debut: DateTime<Utc>,
    version: i32,
}

impl PgEnt {
    /// Écriture : `orientation.plan_gerer`.
    async fn or2_ecriture(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Lecture du plan et des activités : plan_gerer, catalogue_gerer, ou encadrant d'au moins une activité.
    async fn or2_lecture(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::OrientationCatalogueGerer)
                .await?
        {
            return Ok(());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok = est_encadrant_quelconque(&mut tx, etab, acteur).await?;
        tx.commit().await.map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ───────────── Plan ─────────────

    pub async fn orientation_plan_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<PlanVue, EntDbError> {
        self.or2_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_existe(&mut tx, etab, annee).await?;
        let v = plan_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Écrit (crée ou remplace) la ligne d'un niveau du plan. Le plan publié reste modifiable : la version monte.
    pub async fn orientation_plan_niveau_ecrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        niveau: Uuid,
        cmd: EcrirePlanNiveau,
    ) -> Result<PlanVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        if !(0..=40).contains(&cmd.demi_journees_prevues) {
            return Err(refus(
                RefusMetier::Invalide,
                "demi-journées prévues : entre 0 et 40",
            ));
        }
        let objectifs = bloc_opt(
            cmd.objectifs.as_deref(),
            1500,
            "objectifs : 1500 caractères au plus",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_existe(&mut tx, etab, annee).await?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_niveau WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(niveau)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        let plan = plan_assurer(&mut tx, etab, annee, acteur).await?;
        sqlx::query(
            "INSERT INTO ori_plan_niveau (id, etablissement_id, plan_id, niveau_id, objectifs, demi_journees_prevues)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, plan_id, niveau_id)
             DO UPDATE SET objectifs = EXCLUDED.objectifs, demi_journees_prevues = EXCLUDED.demi_journees_prevues, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(plan)
        .bind(niveau)
        .bind(&objectifs)
        .bind(cmd.demi_journees_prevues)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ori_plan SET version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(plan)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = plan_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retire un niveau du plan.
    pub async fn orientation_plan_niveau_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        niveau: Uuid,
    ) -> Result<PlanVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_existe(&mut tx, etab, annee).await?;
        let r = sqlx::query(
            "DELETE FROM ori_plan_niveau n USING ori_plan p
              WHERE p.etablissement_id = $1 AND p.annee_id = $2 AND n.etablissement_id = p.etablissement_id
                AND n.plan_id = p.id AND n.niveau_id = $3",
        )
        .bind(etab)
        .bind(annee)
        .bind(niveau)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = plan_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// ORI-101 : reprend les niveaux (objectifs, demi-journées prévues) du plan d'une autre année dans un plan encore **vide**.
    pub async fn orientation_plan_reprendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        source: Uuid,
    ) -> Result<PlanVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        if source == annee {
            return Err(refus(
                RefusMetier::Invalide,
                "l'année source est l'année cible",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_existe(&mut tx, etab, annee).await?;
        annee_existe(&mut tx, etab, source).await?;
        let plan = plan_assurer(&mut tx, etab, annee, acteur).await?;
        let (deja,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ori_plan_niveau WHERE etablissement_id = $1 AND plan_id = $2",
        )
        .bind(etab)
        .bind(plan)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "le plan de cette année contient déjà des niveaux",
            ));
        }
        let r = sqlx::query(
            "INSERT INTO ori_plan_niveau (id, etablissement_id, plan_id, niveau_id, objectifs, demi_journees_prevues)
             SELECT gen_random_uuid(), $1, $2, n.niveau_id, n.objectifs, n.demi_journees_prevues
               FROM ori_plan_niveau n JOIN ori_plan p ON p.etablissement_id = n.etablissement_id AND p.id = n.plan_id
              WHERE p.etablissement_id = $1 AND p.annee_id = $3",
        )
        .bind(etab)
        .bind(plan)
        .bind(source)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "aucun plan à reprendre pour l'année source",
            ));
        }
        let v = plan_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Publie le plan (brouillon → publié). Il faut au moins un niveau. Idempotent si déjà publié à cette version.
    pub async fn orientation_plan_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        cmd: VersionLue,
    ) -> Result<PlanVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_existe(&mut tx, etab, annee).await?;
        let ligne: Option<(Uuid, String, i32)> =
            sqlx::query_as("SELECT id, etat, version FROM ori_plan WHERE etablissement_id = $1 AND annee_id = $2 FOR UPDATE")
                .bind(etab)
                .bind(annee)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (plan, etat, version) =
            ligne.ok_or_else(|| refus(RefusMetier::Conflit, "aucun plan à publier"))?;
        if version != cmd.version {
            return Err(refus(
                RefusMetier::Conflit,
                "le plan a été modifié entre-temps : rechargez",
            ));
        }
        if etat == "publie" {
            return Err(refus(RefusMetier::Conflit, "le plan est déjà publié"));
        }
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ori_plan_niveau WHERE etablissement_id = $1 AND plan_id = $2",
        )
        .bind(etab)
        .bind(plan)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n == 0 {
            return Err(refus(
                RefusMetier::Invalide,
                "ajoutez au moins un niveau au plan avant de le publier",
            ));
        }
        sqlx::query(
            "UPDATE ori_plan SET etat = 'publie', publie_le = now(), publie_par = $3, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(plan)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            acteur,
            types::PLAN_PUBLIE,
            plan,
            serde_json::json!({ "annee_id": annee }),
        )
        .await?;
        let v = plan_vue(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// R-OR8 : demi-journées planifiées par niveau face au prévu.
    pub async fn orientation_couverture_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<CouvertureNiveauVue>, EntDbError> {
        self.or2_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_existe(&mut tx, etab, annee).await?;
        let niveaux = sqlx::query(
            "SELECT n.id, n.code, n.libelle, pn.demi_journees_prevues
               FROM ori_plan p
               JOIN ori_plan_niveau pn ON pn.etablissement_id = p.etablissement_id AND pn.plan_id = p.id
               JOIN ent_niveau n ON n.etablissement_id = pn.etablissement_id AND n.id = pn.niveau_id
              WHERE p.etablissement_id = $1 AND p.annee_id = $2
              ORDER BY n.ordre, n.code",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Une ligne par couple (activité, niveau touché) ; l'activité compte une fois par niveau.
        let activites = sqlx::query(
            "SELECT DISTINCT a.id, COALESCE(p.niveau_id, c.niveau_id, gc.niveau_id) AS niveau_id,
                    (EXTRACT(EPOCH FROM (a.fin - a.debut)) / 60)::bigint AS minutes
               FROM ori_activite a
               JOIN ori_type_activite t ON t.etablissement_id = a.etablissement_id AND t.id = a.type_id AND t.compte_demi_journee
               JOIN ori_activite_public p ON p.etablissement_id = a.etablissement_id AND p.activite_id = a.id
               LEFT JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.id = p.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = p.etablissement_id AND g.id = p.groupe_id
               LEFT JOIN ent_classe gc ON gc.etablissement_id = g.etablissement_id AND gc.id = g.classe_id
              WHERE a.etablissement_id = $1 AND a.annee_id = $2 AND a.etat IN ('publiee', 'tenue', 'bilan')",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut sortie = Vec::new();
        for n in &niveaux {
            let id: Uuid = n.get("id");
            let prevues = i32::from(n.get::<i16, _>("demi_journees_prevues"));
            let (mut planifiees, mut nb) = (0, 0);
            for a in &activites {
                if a.get::<Option<Uuid>, _>("niveau_id") == Some(id) {
                    planifiees += demi_journees_de(a.get::<i64, _>("minutes"));
                    nb += 1;
                }
            }
            sortie.push(CouvertureNiveauVue {
                niveau_id: id,
                niveau_code: n.get("code"),
                niveau_libelle: n.get("libelle"),
                prevues,
                planifiees,
                activites: nb,
                ecart: ecart_couverture(prevues, planifiees),
            });
        }
        Ok(sortie)
    }

    // ───────────── Activités ─────────────

    pub async fn orientation_activites_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        f: FiltreActivites,
    ) -> Result<Vec<ActiviteResume>, EntDbError> {
        self.or2_lecture(etab, acteur, role).await?;
        if let Some(e) = f.etat.as_deref() {
            if !ETATS.contains(&e) {
                return Err(refus(RefusMetier::Invalide, "état inconnu"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        annee_existe(&mut tx, etab, annee).await?;
        let seul_encadrant = !self
            .a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer)
            .await?
            && !self
                .a_action_etablissement(etab, acteur, role, Action::OrientationCatalogueGerer)
                .await?;
        let rows = sqlx::query(&format!(
            "{SELECT_ACTIVITE} WHERE a.etablissement_id = $1 AND a.annee_id = $2 AND ($3::text IS NULL OR a.etat = $3)
               AND ($4::uuid IS NULL OR EXISTS (
                    SELECT 1 FROM ori_activite_public p
                      LEFT JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.id = p.classe_id
                      LEFT JOIN ent_groupe g ON g.etablissement_id = p.etablissement_id AND g.id = p.groupe_id
                      LEFT JOIN ent_classe gc ON gc.etablissement_id = g.etablissement_id AND gc.id = g.classe_id
                     WHERE p.etablissement_id = a.etablissement_id AND p.activite_id = a.id
                       AND COALESCE(p.niveau_id, c.niveau_id, gc.niveau_id) = $4))
               AND (NOT $5 OR EXISTS (
                    SELECT 1 FROM ori_activite_encadrant e JOIN ent_personne pe ON pe.etablissement_id = e.etablissement_id AND pe.id = e.personne_id
                     WHERE e.etablissement_id = a.etablissement_id AND e.activite_id = a.id AND pe.user_id = $6))
             ORDER BY a.debut, a.titre LIMIT {LISTE_MAX}"
        ))
        .bind(etab)
        .bind(annee)
        .bind(f.etat.as_deref())
        .bind(f.niveau_id)
        .bind(seul_encadrant)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(resume_ligne).collect())
    }

    pub async fn orientation_activite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ActiviteVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gerant = self
            .or2_lire_activite_droit(&mut tx, etab, acteur, role, id)
            .await?;
        let _ = gerant;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_activite_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
        cmd: EcrireActivite,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let c = activite_valide(&cmd)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (debut_annee, fin_annee) = annee_bornes(&mut tx, etab, annee).await?;
        borner_dates(cmd.debut, cmd.fin, debut_annee, fin_annee)?;
        type_utilisable(&mut tx, etab, cmd.type_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ori_activite (id, etablissement_id, annee_id, type_id, titre, description, debut, fin, lieu, capacite, mode_public, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(annee)
        .bind(cmd.type_id)
        .bind(&c.titre)
        .bind(&c.description)
        .bind(cmd.debut)
        .bind(cmd.fin)
        .bind(&c.lieu)
        .bind(cmd.capacite)
        .bind(&cmd.mode_public)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Modifie une activité en brouillon ou publiée. Changer le mode du public ou ses dates d'une activité publiée est refusé
    /// quand des participations existent : on annule et on recrée (R-OR5, R-OR7).
    pub async fn orientation_activite_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: EcrireActivite,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let c = activite_valide(&cmd)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if !matches!(a.etat.as_str(), "brouillon" | "publiee") {
            return Err(refus(
                RefusMetier::Conflit,
                "seule une activité en brouillon ou publiée se modifie",
            ));
        }
        let (debut_annee, fin_annee) = annee_bornes(&mut tx, etab, a.annee_id).await?;
        borner_dates(cmd.debut, cmd.fin, debut_annee, fin_annee)?;
        type_utilisable(&mut tx, etab, cmd.type_id).await?;
        if a.etat == "publiee" {
            let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ori_participation WHERE etablissement_id = $1 AND activite_id = $2")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if n > 0
                && (cmd.mode_public != a.mode_public
                    || cmd.debut.date_naive() != a.debut.date_naive())
            {
                return Err(refus(RefusMetier::Conflit, "le jour et le mode du public ne changent plus une fois les participants établis : annulez et recréez"));
            }
            if let Some(cap) = cmd.capacite {
                let (inscrits,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND inscription <> 'attente'",
                )
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if i64::from(cap) < inscrits && cmd.mode_public == "volontaires" {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "la capacité est inférieure au nombre d'inscrits",
                    ));
                }
            }
        }
        sqlx::query(
            "UPDATE ori_activite SET type_id = $3, titre = $4, description = $5, debut = $6, fin = $7, lieu = $8, capacite = $9,
                    mode_public = $10, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(cmd.type_id)
        .bind(&c.titre)
        .bind(&c.description)
        .bind(cmd.debut)
        .bind(cmd.fin)
        .bind(&c.lieu)
        .bind(cmd.capacite)
        .bind(&cmd.mode_public)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Supprime une activité encore en brouillon (aucune participation possible à ce stade).
    pub async fn orientation_activite_supprimer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ori_activite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat {
            None => return Err(introuvable()),
            Some((e,)) if e != "brouillon" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "une activité publiée ne s'efface pas : annulez-la avec un motif",
                ))
            }
            Some(_) => {}
        }
        sqlx::query("DELETE FROM ori_activite WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_public_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AjouterPublic,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        if [
            cmd.niveau_id.is_some(),
            cmd.classe_id.is_some(),
            cmd.groupe_id.is_some(),
        ]
        .iter()
        .filter(|b| **b)
        .count()
            != 1
        {
            return Err(refus(
                RefusMetier::Invalide,
                "indiquez un niveau, une classe ou un groupe",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if a.etat != "brouillon" {
            return Err(refus(
                RefusMetier::Conflit,
                "le public se fixe avant la publication : annulez et recréez",
            ));
        }
        let r = sqlx::query(
            "INSERT INTO ori_activite_public (id, etablissement_id, activite_id, niveau_id, classe_id, groupe_id)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(cmd.niveau_id)
        .bind(cmd.classe_id)
        .bind(cmd.groupe_id)
        .execute(&mut *tx)
        .await;
        match r {
            Ok(_) => {}
            Err(e) if est_doublon(&e) => {
                return Err(refus(RefusMetier::Conflit, "ce public est déjà visé"))
            }
            Err(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23503") => {
                return Err(introuvable())
            }
            Err(e) => return Err(db(e)),
        }
        // Le public d'une activité tient dans l'année de l'activité.
        let (hors,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ori_activite_public p
               LEFT JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.id = p.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = p.etablissement_id AND g.id = p.groupe_id
              WHERE p.etablissement_id = $1 AND p.activite_id = $2
                AND ((c.id IS NOT NULL AND c.annee_id <> $3) OR (g.id IS NOT NULL AND g.annee_id <> $3))",
        )
        .bind(etab)
        .bind(id)
        .bind(a.annee_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if hors > 0 {
            return Err(refus(
                RefusMetier::Invalide,
                "la classe ou le groupe n'appartient pas à l'année de l'activité",
            ));
        }
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_public_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        public_id: Uuid,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if a.etat != "brouillon" {
            return Err(refus(
                RefusMetier::Conflit,
                "le public se fixe avant la publication : annulez et recréez",
            ));
        }
        let r = sqlx::query("DELETE FROM ori_activite_public WHERE etablissement_id = $1 AND activite_id = $2 AND id = $3")
            .bind(etab)
            .bind(id)
            .bind(public_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_encadrant_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        personne: Uuid,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if matches!(a.etat.as_str(), "annulee" | "bilan") {
            return Err(refus(RefusMetier::Conflit, "cette activité est close"));
        }
        let (ok,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_personne WHERE etablissement_id = $1 AND id = $2 AND fusionnee_dans IS NULL")
            .bind(etab)
            .bind(personne)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if ok == 0 {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ori_activite_encadrant (id, etablissement_id, activite_id, personne_id) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, activite_id, personne_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_encadrant_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        personne: Uuid,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if matches!(a.etat.as_str(), "annulee" | "bilan") {
            return Err(refus(RefusMetier::Conflit, "cette activité est close"));
        }
        let r = sqlx::query("DELETE FROM ori_activite_encadrant WHERE etablissement_id = $1 AND activite_id = $2 AND personne_id = $3")
            .bind(etab)
            .bind(id)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Publie l'activité. Pour une activité **imposée**, crée les participations des élèves affectés à la date de l'activité
    /// (R-OR5). Exige un public visé, et une capacité pour une activité à volontaires.
    pub async fn orientation_activite_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: VersionLue,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if a.etat != "brouillon" {
            return Err(refus(
                RefusMetier::Conflit,
                "seule une activité en brouillon se publie",
            ));
        }
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ori_activite_public WHERE etablissement_id = $1 AND activite_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if n == 0 {
            return Err(refus(
                RefusMetier::Invalide,
                "indiquez le public visé avant de publier",
            ));
        }
        if a.mode_public == "volontaires" && a.capacite.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "une activité à volontaires a une capacité",
            ));
        }
        let crees = if a.mode_public == "impose" {
            sqlx::query(
                "INSERT INTO ori_participation (id, etablissement_id, activite_id, eleve_id, inscription)
                 SELECT gen_random_uuid(), $1, $2, e.eleve_id, 'imposee' FROM (
                     SELECT DISTINCT af.eleve_id
                       FROM ori_activite_public p
                       LEFT JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.niveau_id = p.niveau_id AND c.annee_id = $3
                       LEFT JOIN ent_groupe g ON g.etablissement_id = p.etablissement_id AND g.id = p.groupe_id
                       JOIN ent_affectation af ON af.etablissement_id = p.etablissement_id AND af.annee_id = $3
                            AND (af.classe_id = p.classe_id OR af.classe_id = c.id OR af.groupe_id = g.id)
                      WHERE p.etablissement_id = $1 AND p.activite_id = $2
                        AND af.date_debut <= $4 AND (af.date_fin IS NULL OR af.date_fin >= $4)
                 ) e
                 ON CONFLICT (etablissement_id, activite_id, eleve_id) DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(a.annee_id)
            .bind(a.debut.date_naive())
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected()
        } else {
            0
        };
        sqlx::query("UPDATE ori_activite SET etat = 'publiee', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            acteur,
            types::ACTIVITE_PUBLIEE,
            id,
            serde_json::json!({ "annee_id": a.annee_id, "participants": crees }),
        )
        .await?;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Annule une activité brouillon ou publiée, avec un motif (R-OR7). Les participations restent comme trace.
    pub async fn orientation_activite_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: AnnulerActivite,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let motif = cmd.motif.trim().to_string();
        if !texte_ligne(&motif, 1, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "motif d'annulation obligatoire (300 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if !matches!(a.etat.as_str(), "brouillon" | "publiee") {
            return Err(refus(
                RefusMetier::Conflit,
                "seule une activité en brouillon ou publiée s'annule",
            ));
        }
        sqlx::query(
            "UPDATE ori_activite SET etat = 'annulee', motif_annulation = $3, version = version + 1, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if a.etat == "publiee" {
            evenement(
                &mut tx,
                etab,
                acteur,
                types::ACTIVITE_ANNULEE,
                id,
                serde_json::json!({ "annee_id": a.annee_id }),
            )
            .await?;
        }
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Publiée → tenue, une fois l'activité commencée.
    pub async fn orientation_activite_tenir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: VersionLue,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if a.etat != "publiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "seule une activité publiée peut être tenue",
            ));
        }
        if a.debut > Utc::now() {
            return Err(refus(
                RefusMetier::Conflit,
                "l'activité n'a pas encore commencé",
            ));
        }
        sqlx::query("UPDATE ori_activite SET etat = 'tenue', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Tenue → bilan : retour sur l'activité, texte libre (2000 caractères). Un encadrant de l'activité peut l'écrire.
    pub async fn orientation_activite_bilan_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: EcrireBilan,
    ) -> Result<ActiviteVue, EntDbError> {
        let bilan = bloc_opt(Some(&cmd.bilan), 2000, "bilan : 2000 caractères au plus")?
            .ok_or_else(|| refus(RefusMetier::Invalide, "le bilan est vide"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.or2_pointeur_droit(&mut tx, etab, acteur, role, id)
            .await?;
        let a = activite_verrouiller(&mut tx, etab, id, cmd.version).await?;
        if !matches!(a.etat.as_str(), "tenue" | "bilan") {
            return Err(refus(
                RefusMetier::Conflit,
                "le bilan se rédige une fois l'activité tenue",
            ));
        }
        sqlx::query("UPDATE ori_activite SET etat = 'bilan', bilan = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&bilan)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Mobile : mes activités (publiées, tenues ou au bilan) sans choisir d'année. Un encadrant voit les siennes ; un porteur de
    /// `orientation.plan_gerer` ou `orientation.catalogue_gerer` voit celles de l'année courante. Aucun droit requis : un compte
    /// sans lien reçoit une liste vide.
    pub async fn orientation_mes_activites_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<ActiviteResume>, EntDbError> {
        let gestion = self.a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer).await?
            || self.a_action_etablissement(etab, acteur, role, Action::OrientationCatalogueGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "{SELECT_ACTIVITE} WHERE a.etablissement_id = $1 AND a.etat IN ('publiee', 'tenue', 'bilan')
               AND (EXISTS (
                    SELECT 1 FROM ori_activite_encadrant e JOIN ent_personne pe ON pe.etablissement_id = e.etablissement_id AND pe.id = e.personne_id
                     WHERE e.etablissement_id = a.etablissement_id AND e.activite_id = a.id AND pe.user_id = $3 AND pe.fusionnee_dans IS NULL)
                    OR ($2 AND EXISTS (SELECT 1 FROM ent_annee_scolaire y WHERE y.etablissement_id = a.etablissement_id AND y.id = a.annee_id AND y.courante)))
             ORDER BY a.debut DESC, a.titre LIMIT 100"
        ))
        .bind(etab)
        .bind(gestion)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(resume_ligne).collect())
    }

    // ───────────── Participations ─────────────

    pub async fn orientation_participations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<ParticipationVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.or2_lire_activite_droit(&mut tx, etab, acteur, role, id)
            .await?;
        let v = participations_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Inscrit un élève à une activité **à volontaires** (par le secrétariat ou l'encadrant) : « volontaire » tant qu'il reste de la
    /// place, sinon « attente ». Idempotent.
    pub async fn orientation_inscrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<ParticipationVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.or2_pointeur_droit(&mut tx, etab, acteur, role, id)
            .await?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if a.mode_public != "volontaires" {
            return Err(refus(
                RefusMetier::Conflit,
                "les participants d'une activité imposée viennent de leurs affectations",
            ));
        }
        if a.etat != "publiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "les inscriptions se font sur une activité publiée",
            ));
        }
        let (ok,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ok == 0 {
            return Err(introuvable());
        }
        let (inscrits,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND inscription <> 'attente'",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let plein = a.capacite.is_some_and(|c| inscrits >= i64::from(c));
        sqlx::query(
            "INSERT INTO ori_participation (id, etablissement_id, activite_id, eleve_id, inscription) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, activite_id, eleve_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(if plein { "attente" } else { "volontaire" })
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = participations_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Désinscrit un volontaire non pointé ; la première personne en attente prend la place.
    pub async fn orientation_desinscrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<ParticipationVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.or2_pointeur_droit(&mut tx, etab, acteur, role, id)
            .await?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if a.etat != "publiee" {
            return Err(refus(
                RefusMetier::Conflit,
                "les désinscriptions se font sur une activité publiée",
            ));
        }
        let ligne: Option<(String, String)> = sqlx::query_as(
            "SELECT inscription, presence FROM ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (inscription, presence) = ligne.ok_or_else(introuvable)?;
        if inscription == "imposee" {
            return Err(refus(
                RefusMetier::Conflit,
                "un élève affecté à une activité imposée ne se désinscrit pas",
            ));
        }
        if presence != "inconnue" {
            return Err(refus(RefusMetier::Conflit, "la présence est déjà pointée"));
        }
        sqlx::query("DELETE FROM ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3")
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if inscription == "volontaire" {
            sqlx::query(
                "UPDATE ori_participation SET inscription = 'volontaire', modifie_le = now()
                  WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = (
                      SELECT eleve_id FROM ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND inscription = 'attente'
                       ORDER BY cree_le, id LIMIT 1)",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let v = participations_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Pointe la présence d'un élève (encadrant de l'activité ou `orientation.plan_gerer`). Activité publiée, commencée, ou tenue.
    pub async fn orientation_pointer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        eleve: Uuid,
        cmd: Pointage,
    ) -> Result<ParticipationVue, EntDbError> {
        if !matches!(
            cmd.presence.as_str(),
            "present" | "absent" | "excuse" | "inconnue"
        ) {
            return Err(refus(
                RefusMetier::Invalide,
                "présence : present, absent, excuse ou inconnue",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.or2_pointeur_droit(&mut tx, etab, acteur, role, id)
            .await?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        match a.etat.as_str() {
            "publiee" if a.debut <= Utc::now() => {}
            "tenue" => {}
            "publiee" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "l'activité n'a pas encore commencé",
                ))
            }
            _ => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "le pointage se fait sur une activité publiée et commencée, ou tenue",
                ))
            }
        }
        let r = sqlx::query(
            "UPDATE ori_participation
                SET presence = $4, source = CASE WHEN $4 = 'inconnue' THEN NULL ELSE 'pointage' END,
                    pointe_par = CASE WHEN $4 = 'inconnue' THEN NULL ELSE $5 END,
                    pointe_le = CASE WHEN $4 = 'inconnue' THEN NULL ELSE now() END, modifie_le = now()
              WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 AND inscription <> 'attente'",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(&cmd.presence)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = participations_vue(&mut tx, etab, id)
            .await?
            .into_iter()
            .find(|p| p.eleve_id == eleve)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────── Intervenants extérieurs ─────────────

    pub async fn orientation_intervenants_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        archives: bool,
    ) -> Result<Vec<IntervenantVue>, EntDbError> {
        self.or2_lecture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "{SELECT_INTERVENANT} WHERE etablissement_id = $1 AND ($2 OR archive_le IS NULL) ORDER BY lower(nom) LIMIT {LISTE_MAX}"
        ))
        .bind(etab)
        .bind(archives)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(intervenant_ligne).collect())
    }

    pub async fn orientation_intervenant_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: EcrireIntervenant,
    ) -> Result<IntervenantVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let c = intervenant_valide(&cmd)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ori_intervenant (id, etablissement_id, nom, structure, domaine, courriel_pro, telephone_pro) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(&c.0)
        .bind(&c.1)
        .bind(&c.2)
        .bind(&c.3)
        .bind(&c.4)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = intervenant_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_intervenant_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: EcrireIntervenant,
    ) -> Result<IntervenantVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let c = intervenant_valide(&cmd)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ori_intervenant SET nom = $3, structure = $4, domaine = $5, courriel_pro = $6, telephone_pro = $7, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&c.0)
        .bind(&c.1)
        .bind(&c.2)
        .bind(&c.3)
        .bind(&c.4)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = intervenant_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_intervenant_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        archiver: bool,
    ) -> Result<IntervenantVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ori_intervenant SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(archiver)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = intervenant_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_intervenant_lier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        intervenant: Uuid,
        confirme: bool,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if matches!(a.etat.as_str(), "annulee" | "bilan") {
            return Err(refus(RefusMetier::Conflit, "cette activité est close"));
        }
        let iv = intervenant_vue(&mut tx, etab, intervenant).await?;
        if iv.archive {
            return Err(refus(RefusMetier::Conflit, "cet intervenant est archivé"));
        }
        sqlx::query(
            "INSERT INTO ori_activite_intervenant (id, etablissement_id, activite_id, intervenant_id, confirme_le)
             VALUES ($1, $2, $3, $4, CASE WHEN $5 THEN now() END)
             ON CONFLICT (etablissement_id, activite_id, intervenant_id)
             DO UPDATE SET confirme_le = CASE WHEN $5 THEN COALESCE(ori_activite_intervenant.confirme_le, now()) END, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(intervenant)
        .bind(confirme)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn orientation_intervenant_delier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        intervenant: Uuid,
    ) -> Result<ActiviteVue, EntDbError> {
        self.or2_ecriture(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_lire_verrou(&mut tx, etab, id).await?;
        if matches!(a.etat.as_str(), "annulee" | "bilan") {
            return Err(refus(RefusMetier::Conflit, "cette activité est close"));
        }
        let r = sqlx::query("DELETE FROM ori_activite_intervenant WHERE etablissement_id = $1 AND activite_id = $2 AND intervenant_id = $3")
            .bind(etab)
            .bind(id)
            .bind(intervenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = activite_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────── Droits sur une activité ─────────────

    /// Lecture d'une activité : gestionnaire (plan ou catalogue) ou encadrant de **cette** activité.
    async fn or2_lire_activite_droit(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<bool, EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::OrientationCatalogueGerer)
                .await?
        {
            return Ok(true);
        }
        if est_encadrant_de(tx, etab, acteur, id).await? {
            return Ok(false);
        }
        Err(EntDbError::Forbidden)
    }

    /// Pointage, inscription, bilan : `orientation.plan_gerer` ou encadrant de cette activité.
    async fn or2_pointeur_droit(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::OrientationPlanGerer)
            .await?
            || est_encadrant_de(tx, etab, acteur, id).await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }
}

// ───────────────────────────── Aides ─────────────────────────────

struct ActiviteValidee {
    titre: String,
    description: Option<String>,
    lieu: Option<String>,
}

fn activite_valide(c: &EcrireActivite) -> Result<ActiviteValidee, EntDbError> {
    let titre = c.titre.trim().to_string();
    if !texte_ligne(&titre, 1, 200) {
        return Err(refus(
            RefusMetier::Invalide,
            "titre : 1 à 200 caractères sur une ligne",
        ));
    }
    if c.fin <= c.debut {
        return Err(refus(RefusMetier::Invalide, "la fin suit le début"));
    }
    if (c.fin - c.debut).num_days() > 14 {
        return Err(refus(
            RefusMetier::Invalide,
            "une activité dure 14 jours au plus",
        ));
    }
    if !matches!(c.mode_public.as_str(), "impose" | "volontaires") {
        return Err(refus(
            RefusMetier::Invalide,
            "public : impose ou volontaires",
        ));
    }
    if c.capacite.is_some_and(|x| !(1..=5000).contains(&x)) {
        return Err(refus(RefusMetier::Invalide, "capacité : entre 1 et 5000"));
    }
    Ok(ActiviteValidee {
        titre,
        description: bloc_opt(
            c.description.as_deref(),
            3000,
            "description : 3000 caractères au plus",
        )?,
        lieu: texte_opt(
            c.lieu.as_deref(),
            300,
            "lieu : 300 caractères sur une ligne",
        )?,
    })
}

/// L'activité commence et finit dans l'année scolaire.
fn borner_dates(
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    debut_annee: chrono::NaiveDate,
    fin_annee: chrono::NaiveDate,
) -> Result<(), EntDbError> {
    if debut.date_naive() < debut_annee || fin.date_naive() > fin_annee {
        return Err(refus(
            RefusMetier::Invalide,
            "l'activité tient dans l'année scolaire",
        ));
    }
    Ok(())
}

type IntervenantValide = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn intervenant_valide(c: &EcrireIntervenant) -> Result<IntervenantValide, EntDbError> {
    let nom = c.nom.trim().to_string();
    if !texte_ligne(&nom, 1, 150) {
        return Err(refus(
            RefusMetier::Invalide,
            "nom : 1 à 150 caractères sur une ligne",
        ));
    }
    let courriel = texte_opt(c.courriel_pro.as_deref(), 254, "courriel invalide")?;
    if let Some(m) = &courriel {
        let ok = m.split_once('@').is_some_and(|(l, d)| {
            !l.is_empty() && !d.is_empty() && !d.contains('@') && !m.contains(char::is_whitespace)
        });
        if !ok {
            return Err(refus(RefusMetier::Invalide, "courriel invalide"));
        }
    }
    let tel = texte_opt(
        c.telephone_pro.as_deref(),
        30,
        "téléphone : 3 à 30 caractères",
    )?;
    if tel.as_ref().is_some_and(|t| t.chars().count() < 3) {
        return Err(refus(
            RefusMetier::Invalide,
            "téléphone : 3 à 30 caractères",
        ));
    }
    Ok((
        nom,
        texte_opt(
            c.structure.as_deref(),
            200,
            "structure : 200 caractères sur une ligne",
        )?,
        texte_opt(
            c.domaine.as_deref(),
            200,
            "domaine : 200 caractères sur une ligne",
        )?,
        courriel,
        tel,
    ))
}

async fn annee_existe(conn: &mut PgConnection, etab: Uuid, annee: Uuid) -> Result<(), EntDbError> {
    annee_bornes(conn, etab, annee).await.map(|_| ())
}

async fn annee_bornes(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<(chrono::NaiveDate, chrono::NaiveDate), EntDbError> {
    let r: Option<(chrono::NaiveDate, chrono::NaiveDate)> =
        sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(annee)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    r.ok_or_else(introuvable)
}

async fn type_utilisable(
    conn: &mut PgConnection,
    etab: Uuid,
    type_id: Uuid,
) -> Result<(), EntDbError> {
    let r: Option<(Option<DateTime<Utc>>,)> = sqlx::query_as(
        "SELECT archive_le FROM ori_type_activite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(type_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match r {
        None => Err(introuvable()),
        Some((Some(_),)) => Err(refus(
            RefusMetier::Conflit,
            "ce type d'activité est archivé",
        )),
        Some((None,)) => Ok(()),
    }
}

async fn est_encadrant_de(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    activite: Uuid,
) -> Result<bool, EntDbError> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ori_activite_encadrant e JOIN ent_personne p ON p.etablissement_id = e.etablissement_id AND p.id = e.personne_id
          WHERE e.etablissement_id = $1 AND e.activite_id = $2 AND p.user_id = $3 AND p.fusionnee_dans IS NULL",
    )
    .bind(etab)
    .bind(activite)
    .bind(acteur)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

async fn est_encadrant_quelconque(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<bool, EntDbError> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ori_activite_encadrant e JOIN ent_personne p ON p.etablissement_id = e.etablissement_id AND p.id = e.personne_id
          WHERE e.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL",
    )
    .bind(etab)
    .bind(acteur)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

async fn plan_assurer(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    acteur: Uuid,
) -> Result<Uuid, EntDbError> {
    sqlx::query("INSERT INTO ori_plan (id, etablissement_id, annee_id, cree_par) VALUES ($1, $2, $3, $4) ON CONFLICT (etablissement_id, annee_id) DO NOTHING")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ori_plan WHERE etablissement_id = $1 AND annee_id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(annee)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(id)
}

async fn plan_vue(conn: &mut PgConnection, etab: Uuid, annee: Uuid) -> Result<PlanVue, EntDbError> {
    let p: Option<(Uuid, String, Option<DateTime<Utc>>, i32)> =
        sqlx::query_as("SELECT id, etat, publie_le, version FROM ori_plan WHERE etablissement_id = $1 AND annee_id = $2")
            .bind(etab)
            .bind(annee)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let Some((plan, etat, publie_le, version)) = p else {
        return Ok(PlanVue {
            annee_id: annee,
            existe: false,
            etat: "brouillon".into(),
            publie_le: None,
            version: 0,
            niveaux: vec![],
        });
    };
    let rows = sqlx::query(
        "SELECT n.id, n.code, n.libelle, pn.objectifs, pn.demi_journees_prevues
           FROM ori_plan_niveau pn JOIN ent_niveau n ON n.etablissement_id = pn.etablissement_id AND n.id = pn.niveau_id
          WHERE pn.etablissement_id = $1 AND pn.plan_id = $2 ORDER BY n.ordre, n.code",
    )
    .bind(etab)
    .bind(plan)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(PlanVue {
        annee_id: annee,
        existe: true,
        etat,
        publie_le,
        version,
        niveaux: rows
            .iter()
            .map(|r| PlanNiveauVue {
                niveau_id: r.get("id"),
                niveau_code: r.get("code"),
                niveau_libelle: r.get("libelle"),
                objectifs: r.get("objectifs"),
                demi_journees_prevues: r.get("demi_journees_prevues"),
            })
            .collect(),
    })
}

const SELECT_ACTIVITE: &str = "SELECT a.id, a.annee_id, a.type_id, t.libelle AS type_libelle, a.titre, a.debut, a.fin, a.lieu, a.capacite, a.mode_public,
       a.etat, a.version,
       (SELECT count(*) FROM ori_participation p WHERE p.etablissement_id = a.etablissement_id AND p.activite_id = a.id AND p.inscription <> 'attente') AS inscrits,
       (SELECT count(*) FROM ori_participation p WHERE p.etablissement_id = a.etablissement_id AND p.activite_id = a.id AND p.inscription = 'attente') AS en_attente
  FROM ori_activite a JOIN ori_type_activite t ON t.etablissement_id = a.etablissement_id AND t.id = a.type_id";

fn resume_ligne(r: &sqlx::postgres::PgRow) -> ActiviteResume {
    ActiviteResume {
        id: r.get("id"),
        annee_id: r.get("annee_id"),
        type_id: r.get("type_id"),
        type_libelle: r.get("type_libelle"),
        titre: r.get("titre"),
        debut: r.get("debut"),
        fin: r.get("fin"),
        lieu: r.get("lieu"),
        capacite: r.get("capacite"),
        mode_public: r.get("mode_public"),
        etat: r.get("etat"),
        inscrits: r.get("inscrits"),
        en_attente: r.get("en_attente"),
        version: r.get("version"),
    }
}

async fn activite_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ActiviteVue, EntDbError> {
    let r = sqlx::query(&format!(
        "SELECT x.*, a2.description, a2.motif_annulation, a2.bilan, t2.compte_demi_journee FROM ({SELECT_ACTIVITE} WHERE a.etablissement_id = $1 AND a.id = $2) x
           JOIN ori_activite a2 ON a2.etablissement_id = $1 AND a2.id = x.id
           JOIN ori_type_activite t2 ON t2.etablissement_id = $1 AND t2.id = x.type_id"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let public = sqlx::query(
        "SELECT p.id, p.niveau_id, p.classe_id, p.groupe_id,
                COALESCE(n.libelle, 'Classe ' || c.libelle, 'Groupe ' || g.libelle) AS libelle
           FROM ori_activite_public p
           LEFT JOIN ent_niveau n ON n.etablissement_id = p.etablissement_id AND n.id = p.niveau_id
           LEFT JOIN ent_classe c ON c.etablissement_id = p.etablissement_id AND c.id = p.classe_id
           LEFT JOIN ent_groupe g ON g.etablissement_id = p.etablissement_id AND g.id = p.groupe_id
          WHERE p.etablissement_id = $1 AND p.activite_id = $2 ORDER BY libelle",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let encadrants = sqlx::query(
        "SELECT p.id, p.nom, p.prenom FROM ori_activite_encadrant e
           JOIN ent_personne p ON p.etablissement_id = e.etablissement_id AND p.id = e.personne_id
          WHERE e.etablissement_id = $1 AND e.activite_id = $2 ORDER BY lower(p.nom), lower(p.prenom)",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let intervenants = sqlx::query(&format!(
        "SELECT i.id, i.nom, i.structure, i.domaine, i.courriel_pro, i.telephone_pro, i.archive_le, ai.confirme_le
           FROM ori_activite_intervenant ai JOIN ori_intervenant i ON i.etablissement_id = ai.etablissement_id AND i.id = ai.intervenant_id
          WHERE ai.etablissement_id = $1 AND ai.activite_id = $2 ORDER BY lower(i.nom) LIMIT {LISTE_MAX}"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(ActiviteVue {
        resume: resume_ligne(&r),
        description: r.get("description"),
        motif_annulation: r.get("motif_annulation"),
        bilan: r.get("bilan"),
        compte_demi_journee: r.get("compte_demi_journee"),
        public: public
            .iter()
            .map(|p| PublicVue {
                id: p.get("id"),
                niveau_id: p.get("niveau_id"),
                classe_id: p.get("classe_id"),
                groupe_id: p.get("groupe_id"),
                libelle: p.get("libelle"),
            })
            .collect(),
        encadrants: encadrants
            .iter()
            .map(|p| EncadrantVue {
                personne_id: p.get("id"),
                nom: p.get("nom"),
                prenom: p.get("prenom"),
            })
            .collect(),
        intervenants: intervenants
            .iter()
            .map(|i| ActiviteIntervenantVue {
                intervenant: intervenant_ligne(i),
                confirme_le: i.get("confirme_le"),
            })
            .collect(),
    })
}

async fn activite_lire_verrou(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ActiviteEtat, EntDbError> {
    let r = sqlx::query(
        "SELECT etat, mode_public, capacite, annee_id, debut, version FROM ori_activite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(ActiviteEtat {
        etat: r.get("etat"),
        mode_public: r.get("mode_public"),
        capacite: r.get("capacite"),
        annee_id: r.get("annee_id"),
        debut: r.get("debut"),
        version: r.get("version"),
    })
}

async fn activite_verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    version_lue: i32,
) -> Result<ActiviteEtat, EntDbError> {
    let a = activite_lire_verrou(conn, etab, id).await?;
    if a.version != version_lue {
        return Err(refus(
            RefusMetier::Conflit,
            "l'activité a été modifiée entre-temps : rechargez",
        ));
    }
    Ok(a)
}

async fn participations_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<ParticipationVue>, EntDbError> {
    let rows = sqlx::query(&format!(
        "SELECT p.eleve_id, e.nom, e.prenom, p.inscription, p.presence, p.source, p.pointe_le,
                (SELECT c.libelle FROM ent_affectation af JOIN ent_classe c ON c.etablissement_id = af.etablissement_id AND c.id = af.classe_id
                  WHERE af.etablissement_id = p.etablissement_id AND af.eleve_id = p.eleve_id AND af.annee_id = a.annee_id
                    AND af.date_debut <= a.debut::date AND (af.date_fin IS NULL OR af.date_fin >= a.debut::date)
                  ORDER BY af.date_debut DESC LIMIT 1) AS classe
           FROM ori_participation p
           JOIN ori_activite a ON a.etablissement_id = p.etablissement_id AND a.id = p.activite_id
           JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
          WHERE p.etablissement_id = $1 AND p.activite_id = $2
          ORDER BY (p.inscription = 'attente'), lower(e.nom), lower(e.prenom) LIMIT {LISTE_MAX}"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| ParticipationVue {
            eleve_id: r.get("eleve_id"),
            nom: r.get("nom"),
            prenom: r.get("prenom"),
            classe: r.get("classe"),
            inscription: r.get("inscription"),
            presence: r.get("presence"),
            source: r.get("source"),
            pointe_le: r.get("pointe_le"),
        })
        .collect())
}

const SELECT_INTERVENANT: &str = "SELECT id, nom, structure, domaine, courriel_pro, telephone_pro, archive_le FROM ori_intervenant";

fn intervenant_ligne(r: &sqlx::postgres::PgRow) -> IntervenantVue {
    IntervenantVue {
        id: r.get("id"),
        nom: r.get("nom"),
        structure: r.get("structure"),
        domaine: r.get("domaine"),
        courriel_pro: r.get("courriel_pro"),
        telephone_pro: r.get("telephone_pro"),
        archive: r.get::<Option<DateTime<Utc>>, _>("archive_le").is_some(),
    }
}

async fn intervenant_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<IntervenantVue, EntDbError> {
    let r = sqlx::query(&format!(
        "{SELECT_INTERVENANT} WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(intervenant_ligne(&r))
}

async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    type_name: &str,
    aggregate_id: Uuid,
    payload: serde_json::Value,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Orientation,
        aggregate_id,
        eleve_id: None,
        payload,
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demi_journees_selon_la_duree() {
        assert_eq!(demi_journees_de(90), 1);
        assert_eq!(demi_journees_de(359), 1);
        assert_eq!(demi_journees_de(360), 2);
        assert_eq!(demi_journees_de(480), 2);
    }

    #[test]
    fn ecart_negatif_quand_il_manque() {
        assert_eq!(ecart_couverture(4, 3), -1);
        assert_eq!(ecart_couverture(4, 6), 2);
        assert_eq!(ecart_couverture(0, 0), 0);
    }

    #[test]
    fn intervenant_courriel_et_nom() {
        let ok = EcrireIntervenant {
            nom: "Mme Durand".into(),
            structure: None,
            domaine: None,
            courriel_pro: Some("a@b.fr".into()),
            telephone_pro: None,
        };
        assert!(intervenant_valide(&ok).is_ok());
        let mauvais = EcrireIntervenant {
            courriel_pro: Some("pas un courriel".into()),
            ..ok.clone()
        };
        assert!(intervenant_valide(&mauvais).is_err());
        let vide = EcrireIntervenant {
            nom: "  ".into(),
            ..ok
        };
        assert!(intervenant_valide(&vide).is_err());
    }
}
