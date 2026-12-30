//! Continuité pédagogique (socle 33, §13.1), lot VI6 : le plan de l'année, reconduit et validé (R-VI26).
//!
//! Un plan par année, versionné : un brouillon au plus, un plan validé au plus ; valider remplace le précédent. Seul un
//! brouillon se modifie. La validation est le geste du chef d'établissement (rôle `direction`), avec deux scénarios au
//! moins (distance et hybride, guide éduscol). Aucune donnée de santé ni motif.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::horloge::date_paris;
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

pub const TYPES_SCENARIO: [&str; 4] = [
    "hybride_demi_groupes",
    "hybride_niveaux",
    "distance_totale",
    "classe_fermee",
];
pub const CODES_SECTION: [&str; 6] = [
    "outils",
    "communication",
    "materiel",
    "evaluation",
    "bilan",
    "autre",
];
pub const FONCTIONS_CELLULE: [&str; 6] = [
    "chef",
    "adjoint",
    "cpe",
    "referent_numerique",
    "gestion",
    "autre",
];

/// Trame ScolIA (D-023) : sections pré-remplies d'un premier plan.
const TRAME_SECTIONS: [(&str, &str); 3] = [
    ("outils", "Espaces de cours, cahier de textes, classe virtuelle et messagerie de ScolIA. Aucun autre outil par défaut."),
    ("communication", "Familles informées aussitôt que possible ; contact de chaque élève au moins une fois par semaine."),
    ("materiel", "Prêt de matériel par l'établissement ou la collectivité ; à défaut, accueil dans l'établissement."),
];

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PlanContinuite {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub version: i32,
    pub etat: String,
    pub valide_le: Option<DateTime<Utc>>,
    pub publie_personnels_le: Option<DateTime<Utc>>,
    pub resume_familles: Option<String>,
    pub publie_familles_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MembreCellule {
    pub personne_id: Uuid,
    pub fonction: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioContinuite {
    pub type_scenario: String,
    pub part_synchrone_pct: i16,
    pub contact_hebdo_min: i16,
    pub priorites_texte: Option<String>,
    pub accueil_texte: Option<String>,
    /// Ajustements par niveau du repère de temps synchrone.
    #[serde(default)]
    pub niveaux: Vec<(Uuid, i16)>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct SectionPlan {
    pub code: String,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanDetail {
    pub plan: PlanContinuite,
    pub cellule: Vec<MembreCellule>,
    pub scenarios: Vec<ScenarioContinuite>,
    pub sections: Vec<SectionPlan>,
}

/// VIS-204 : contrôles de préparation, en nombres (les listes relèvent des socles propriétaires).
#[derive(Debug, Clone, Default, Serialize)]
pub struct ControlesPreparation {
    pub plan_valide: bool,
    pub eleves_sans_responsable_relie: i64,
    pub eleves_sans_equipement_declare: i64,
    pub personnels_sans_compte: i64,
    pub classes_sans_espace: i64,
}

const COLONNES_PLAN: &str =
    "id, annee_id, version, etat, valide_le, publie_personnels_le, resume_familles, publie_familles_le";

pub(crate) async fn annee_en_cours(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Uuid, EntDbError> {
    let a: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND date_debut <= $2 AND date_fin >= $2 \
          ORDER BY date_debut DESC LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    a.ok_or_else(|| conflit("aucune année scolaire en cours"))
}

pub(crate) async fn journal_continuite(
    c: &mut PgConnection,
    etab: Uuid,
    plan: Option<Uuid>,
    activation: Option<Uuid>,
    acteur: Uuid,
    action: &str,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_continuite_journal (etablissement_id, plan_id, activation_id, acteur_personne_id, action_code, le) \
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(etab)
    .bind(plan)
    .bind(activation)
    .bind(acteur)
    .bind(action)
    .bind(le)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn plan_par_id(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<PlanContinuite, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLONNES_PLAN} FROM ent_continuite_plan WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))
}

/// Brouillon verrouillé : seul un brouillon se modifie.
async fn brouillon(c: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<(), EntDbError> {
    let etat: Option<String> = sqlx::query_scalar(
        "SELECT etat FROM ent_continuite_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    match etat.as_deref() {
        None => Err(EntDbError::Domain(DomainError::NotFound)),
        Some("brouillon") => Ok(()),
        Some(_) => Err(conflit(
            "ce plan est validé : préparez une nouvelle version",
        )),
    }
}

async fn detail(
    c: &mut PgConnection,
    etab: Uuid,
    plan: PlanContinuite,
) -> Result<PlanDetail, EntDbError> {
    let cellule = sqlx::query_as(
        "SELECT personne_id, fonction FROM ent_continuite_cellule WHERE etablissement_id = $1 AND plan_id = $2 ORDER BY fonction, personne_id",
    )
    .bind(etab)
    .bind(plan.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let lignes: Vec<(Uuid, String, i16, i16, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, type, part_synchrone_pct, contact_hebdo_min, priorites_texte, accueil_texte FROM ent_continuite_scenario \
          WHERE etablissement_id = $1 AND plan_id = $2 ORDER BY type",
    )
    .bind(etab)
    .bind(plan.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mut scenarios = Vec::with_capacity(lignes.len());
    for (id, type_scenario, part, contact, priorites, accueil) in lignes {
        let niveaux: Vec<(Uuid, i16)> = sqlx::query_as(
            "SELECT niveau_id, part_synchrone_pct FROM ent_continuite_scenario_niveau WHERE etablissement_id = $1 AND scenario_id = $2 ORDER BY niveau_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        scenarios.push(ScenarioContinuite {
            type_scenario,
            part_synchrone_pct: part,
            contact_hebdo_min: contact,
            priorites_texte: priorites,
            accueil_texte: accueil,
            niveaux,
        });
    }
    let sections = sqlx::query_as(
        "SELECT code, texte FROM ent_continuite_section WHERE etablissement_id = $1 AND plan_id = $2 ORDER BY code",
    )
    .bind(etab)
    .bind(plan.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(PlanDetail {
        plan,
        cellule,
        scenarios,
        sections,
    })
}

async fn copier(c: &mut PgConnection, etab: Uuid, de: Uuid, vers: Uuid) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_continuite_cellule (etablissement_id, plan_id, personne_id, fonction) \
         SELECT etablissement_id, $3, personne_id, fonction FROM ent_continuite_cellule WHERE etablissement_id = $1 AND plan_id = $2",
    )
    .bind(etab)
    .bind(de)
    .bind(vers)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    let scenarios: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_continuite_scenario WHERE etablissement_id = $1 AND plan_id = $2",
    )
    .bind(etab)
    .bind(de)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for ancien in scenarios {
        let nouveau = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_continuite_scenario (id, etablissement_id, plan_id, type, part_synchrone_pct, contact_hebdo_min, priorites_texte, accueil_texte) \
             SELECT $4, etablissement_id, $3, type, part_synchrone_pct, contact_hebdo_min, priorites_texte, accueil_texte \
               FROM ent_continuite_scenario WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ancien)
        .bind(vers)
        .bind(nouveau)
        .execute(&mut *c)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_continuite_scenario_niveau (etablissement_id, scenario_id, niveau_id, part_synchrone_pct) \
             SELECT etablissement_id, $3, niveau_id, part_synchrone_pct FROM ent_continuite_scenario_niveau WHERE etablissement_id = $1 AND scenario_id = $2",
        )
        .bind(etab)
        .bind(ancien)
        .bind(nouveau)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    sqlx::query(
        "INSERT INTO ent_continuite_section (etablissement_id, plan_id, code, texte) \
         SELECT etablissement_id, $3, code, texte FROM ent_continuite_section WHERE etablissement_id = $1 AND plan_id = $2",
    )
    .bind(etab)
    .bind(de)
    .bind(vers)
    .execute(c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn trame(c: &mut PgConnection, etab: Uuid, plan: Uuid) -> Result<(), EntDbError> {
    for type_scenario in ["distance_totale", "hybride_demi_groupes", "classe_fermee"] {
        sqlx::query(
            "INSERT INTO ent_continuite_scenario (id, etablissement_id, plan_id, type) VALUES ($1,$2,$3,$4)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(plan)
        .bind(type_scenario)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    for (code, texte) in TRAME_SECTIONS {
        sqlx::query("INSERT INTO ent_continuite_section (etablissement_id, plan_id, code, texte) VALUES ($1,$2,$3,$4)")
            .bind(etab)
            .bind(plan)
            .bind(code)
            .bind(texte)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    Ok(())
}

impl PgEnt {
    /// VIS-200 : le brouillon de l'année en cours, créé au premier appel en reconduisant le dernier plan validé
    /// (ou avec la trame).
    pub async fn continuite_preparer_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PlanDetail, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_en_cours(&mut tx, etab, date_paris(maintenant)).await?;
        // Deux préparations simultanées : la seconde attend puis relit le brouillon de la première.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('continuite_plan:' || $1::text, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let existant: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_continuite_plan WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'brouillon'",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existant {
            Some(id) => id,
            None => {
                let source: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM ent_continuite_plan WHERE etablissement_id = $1 AND etat = 'valide' \
                      ORDER BY (annee_id = $2) DESC, valide_le DESC LIMIT 1",
                )
                .bind(etab)
                .bind(annee)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_continuite_plan (id, etablissement_id, annee_id, version, reconduit_de, cree_par, created_at, updated_at) \
                     VALUES ($1,$2,$3, (SELECT COALESCE(max(version),0)+1 FROM ent_continuite_plan WHERE etablissement_id = $2 AND annee_id = $3), $4,$5,$6,$6)",
                )
                .bind(id)
                .bind(etab)
                .bind(annee)
                .bind(source)
                .bind(acteur)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                match source {
                    Some(s) => copier(&mut tx, etab, s, id).await?,
                    None => trame(&mut tx, etab, id).await?,
                }
                id
            }
        };
        let plan = plan_par_id(&mut tx, etab, id).await?;
        let d = detail(&mut tx, etab, plan).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le plan de l'année : le validé, sinon le brouillon. La direction voit les deux ; les personnels ne voient que le
    /// plan validé **et publié** (VIS-207).
    pub async fn continuite_plan_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<PlanDetail>, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        if !gere && !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_en_cours(&mut tx, etab, date_paris(maintenant)).await?;
        let plan: Option<PlanContinuite> = sqlx::query_as(&format!(
            "SELECT {COLONNES_PLAN} FROM ent_continuite_plan WHERE etablissement_id = $1 AND annee_id = $2 \
                AND (($3 AND etat <> 'remplace') OR (etat = 'valide' AND publie_personnels_le IS NOT NULL)) \
              ORDER BY (etat = 'valide') DESC, version DESC LIMIT 1"
        ))
        .bind(etab)
        .bind(annee)
        .bind(gere)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let d = match plan {
            Some(p) => Some(detail(&mut tx, etab, p).await?),
            None => None,
        };
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// VIS-202 : désigner la cellule (liste complète remplacée ; personnels de l'établissement seulement).
    pub async fn continuite_cellule_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
        membres: &[MembreCellule],
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        if membres.len() > 30
            || membres
                .iter()
                .any(|m| !FONCTIONS_CELLULE.contains(&m.fonction.as_str()))
        {
            return Err(EntDbError::SaisieInvalide(
                "cellule : fonction inconnue ou liste trop longue",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        brouillon(&mut tx, etab, plan_id).await?;
        sqlx::query(
            "DELETE FROM ent_continuite_cellule WHERE etablissement_id = $1 AND plan_id = $2",
        )
        .bind(etab)
        .bind(plan_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for m in membres {
            let n = sqlx::query(
                "INSERT INTO ent_continuite_cellule (etablissement_id, plan_id, personne_id, fonction) \
                 SELECT $1,$2,$3,$4 WHERE EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $3 \
                        AND role NOT IN ('parent', 'eleve')) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(plan_id)
            .bind(m.personne_id)
            .bind(&m.fonction)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(EntDbError::SaisieInvalide(
                    "la cellule se compose de personnels de l'établissement, chacun une fois",
                ));
            }
        }
        tx.commit().await.map_err(db)
    }

    /// VIS-203 : décrire un scénario (créé ou remplacé) et ses repères par niveau.
    pub async fn continuite_scenario_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
        s: &ScenarioContinuite,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        let pct = 0..=100;
        if !TYPES_SCENARIO.contains(&s.type_scenario.as_str())
            || !pct.contains(&s.part_synchrone_pct)
            || !(1..=7).contains(&s.contact_hebdo_min)
            || s.niveaux.iter().any(|(_, p)| !pct.contains(p))
            || [&s.priorites_texte, &s.accueil_texte]
                .iter()
                .any(|t| t.as_ref().is_some_and(|t| t.chars().count() > 4000))
        {
            return Err(EntDbError::SaisieInvalide("scénario : valeur hors bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        brouillon(&mut tx, etab, plan_id).await?;
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_continuite_scenario (id, etablissement_id, plan_id, type, part_synchrone_pct, contact_hebdo_min, priorites_texte, accueil_texte) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT (etablissement_id, plan_id, type) DO UPDATE SET \
               part_synchrone_pct = EXCLUDED.part_synchrone_pct, contact_hebdo_min = EXCLUDED.contact_hebdo_min, \
               priorites_texte = EXCLUDED.priorites_texte, accueil_texte = EXCLUDED.accueil_texte, updated_at = now() RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(plan_id)
        .bind(&s.type_scenario)
        .bind(s.part_synchrone_pct)
        .bind(s.contact_hebdo_min)
        .bind(&s.priorites_texte)
        .bind(&s.accueil_texte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("DELETE FROM ent_continuite_scenario_niveau WHERE etablissement_id = $1 AND scenario_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (niveau, pct) in &s.niveaux {
            let n = sqlx::query(
                "INSERT INTO ent_continuite_scenario_niveau (etablissement_id, scenario_id, niveau_id, part_synchrone_pct) \
                 SELECT $1,$2,$3,$4 WHERE EXISTS (SELECT 1 FROM ent_niveau WHERE etablissement_id = $1 AND id = $3) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(niveau)
            .bind(pct)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(EntDbError::SaisieInvalide("niveau inconnu ou répété"));
            }
        }
        tx.commit().await.map_err(db)
    }

    /// Une section de texte du plan.
    pub async fn continuite_section_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
        code: &str,
        texte: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        if !CODES_SECTION.contains(&code) || texte.chars().count() > 8000 {
            return Err(EntDbError::SaisieInvalide(
                "section inconnue ou texte trop long",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        brouillon(&mut tx, etab, plan_id).await?;
        sqlx::query(
            "INSERT INTO ent_continuite_section (etablissement_id, plan_id, code, texte) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id, plan_id, code) DO UPDATE SET texte = EXCLUDED.texte, updated_at = now()",
        )
        .bind(etab)
        .bind(plan_id)
        .bind(code)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// VIS-201, R-VI26 : le chef d'établissement valide ; la version devient figée et remplace la précédente.
    pub async fn continuite_valider_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        if Role::parse(role) != Some(Role::Direction) {
            return Err(refus("seul le chef d'établissement valide le plan"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        brouillon(&mut tx, etab, plan_id).await?;
        let (distance, hybride): (bool, bool) = sqlx::query_as(
            "SELECT bool_or(type = 'distance_totale') IS TRUE, bool_or(type LIKE 'hybride%') IS TRUE \
               FROM ent_continuite_scenario WHERE etablissement_id = $1 AND plan_id = $2",
        )
        .bind(etab)
        .bind(plan_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !(distance && hybride) {
            return Err(conflit(
                "le plan doit décrire au moins l'enseignement à distance et un scénario hybride",
            ));
        }
        sqlx::query(
            "UPDATE ent_continuite_plan SET etat = 'remplace', updated_at = $3 WHERE etablissement_id = $1 AND etat = 'valide' \
               AND annee_id = (SELECT annee_id FROM ent_continuite_plan WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(plan_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_continuite_plan SET etat = 'valide', valide_par = $3, valide_le = $4, updated_at = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(plan_id)
        .bind(acteur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_continuite(
            &mut tx,
            etab,
            Some(plan_id),
            None,
            acteur,
            "plan_valide",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// VIS-207 : publier le plan validé aux personnels, et un résumé aux familles (facultatif).
    pub async fn continuite_publier_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        plan_id: Uuid,
        resume_familles: Option<&str>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        let resume = resume_familles.map(str::trim).filter(|r| !r.is_empty());
        if resume.is_some_and(|r| r.chars().count() > 4000) {
            return Err(EntDbError::SaisieInvalide("résumé trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_continuite_plan SET publie_personnels_le = COALESCE(publie_personnels_le, $3), \
               resume_familles = COALESCE($4, resume_familles), \
               publie_familles_le = CASE WHEN $4::text IS NULL THEN publie_familles_le ELSE $3 END, updated_at = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'valide'",
        )
        .bind(etab)
        .bind(plan_id)
        .bind(maintenant)
        .bind(resume)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("seul un plan validé se publie"));
        }
        journal_continuite(
            &mut tx,
            etab,
            Some(plan_id),
            None,
            acteur,
            "plan_publie",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// VIS-204, VIS-251 : état de préparation (nombres seulement).
    pub async fn continuite_controles_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<ControlesPreparation, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::ContinuiteGerer)
            .await?;
        let jour = date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_en_cours(&mut tx, etab, jour).await?;
        let eleves: Vec<Uuid> =
            crate::campagnes::eleves_de_audience(&mut tx, etab, "etablissement", &[], jour)
                .await?
                .into_iter()
                .collect();
        let (plan_valide, sans_responsable, sans_equipement, sans_compte, sans_espace): (bool, i64, i64, i64, i64) =
            sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_continuite_plan WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'valide'), \
                   (SELECT count(*) FROM unnest($3::uuid[]) e(id) WHERE NOT EXISTS (SELECT 1 FROM ent_eleve_lien_famille l \
                       WHERE l.etablissement_id = $1 AND l.eleve_id = e.id AND l.user_id IS NOT NULL)), \
                   (SELECT count(*) FROM ent_continuite_sans_equipement WHERE etablissement_id = $1 AND eleve_id = ANY($3)), \
                   (SELECT count(*) FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                     WHERE a.etablissement_id = $1 AND p.user_id IS NULL), \
                   (SELECT count(*) FROM ent_classe c WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND NOT EXISTS \
                       (SELECT 1 FROM ent_espace_ancrage an JOIN ent_espace s ON s.etablissement_id = an.etablissement_id AND s.id = an.espace_id \
                         WHERE an.etablissement_id = $1 AND s.etat = 'ouvert' AND (an.classe_id = c.id OR an.cours_id IN \
                           (SELECT v.cours_id FROM ent_service_enseignement v WHERE v.etablissement_id = $1 AND v.classe_id = c.id))))",
            )
            .bind(etab)
            .bind(annee)
            .bind(&eleves)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ControlesPreparation {
            plan_valide,
            eleves_sans_responsable_relie: sans_responsable,
            eleves_sans_equipement_declare: sans_equipement,
            personnels_sans_compte: sans_compte,
            classes_sans_espace: sans_espace,
        })
    }
}
