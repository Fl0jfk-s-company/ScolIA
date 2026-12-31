//! DEM6 (IVD-208, IVD-209) : **ce qui s'applique a-t-il sa délibération exécutoire ?**
//!
//! Deux objets du cœur s'appliquent sur décision d'une instance : la grille tarifaire en vigueur et le budget voté.
//! L'alerte se calcule sur ces faits, sans file ni tâche : elle disparaît dès que la cause disparaît. Elle ne s'affiche
//! que pour un établissement qui tient ses délibérations dans l'ENT, et chaque type se coupe par une case.
//! Une grille rattachée à une délibération de l'ENT n'entre pas en vigueur avant que celle-ci soit exécutoire (R-IVD20).

use chrono::NaiveDate;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Les types d'actes suivis.
pub const TYPES_SUIVIS: [&str; 3] = ["tarif", "budget", "dbm"];

#[derive(Debug, Clone, Serialize)]
pub struct DeliberationCandidate {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActeApplique {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub libelle: String,
    pub applique_le: Option<NaiveDate>,
    /// `sans_deliberation` ou `pas_executoire`.
    pub motif: String,
    /// Délibérations adoptées de ce type qui n'ont pas encore d'objet.
    pub candidates: Vec<DeliberationCandidate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Surveillance {
    pub objet_type: String,
    pub surveiller: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActesAppliques {
    pub alertes: Vec<ActeApplique>,
    pub surveillances: Vec<Surveillance>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rattacher {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub deliberation_id: Option<Uuid>,
    /// Référence d'une décision prise hors de l'ENT.
    pub reference_externe: Option<String>,
}

/// Les objets appliqués : grilles en vigueur, budgets votés depuis dix-huit mois.
const APPLIQUES: &str = "SELECT 'tarif'::text AS objet_type, g.id AS objet_id, g.libelle || ' (' || g.annee_scolaire || ')' AS libelle, g.en_vigueur_du AS applique_le \
       FROM ent_fin_grille_version g WHERE g.etablissement_id = $1 AND g.statut = 'en_vigueur' \
     UNION ALL \
     SELECT CASE WHEN b.nature = 'initial' THEN 'budget' ELSE 'dbm' END, b.id, b.libelle, b.date_vote \
       FROM ent_cg_budget b WHERE b.etablissement_id = $1 AND b.etat = 'vote' AND b.date_vote >= $2::date - 548";

/// Les délibérations liées à un objet (à l'ordre du jour, ou rattachées ensuite) : `(exécutoire la plus proche, nombre)`.
async fn liees(conn: &mut PgConnection, etab: Uuid, objet_type: &str, objet_id: Uuid) -> Result<(Option<NaiveDate>, i64), EntDbError> {
    sqlx::query_as(
        "SELECT min(d.executoire_le), count(*) FROM ent_deliberation d \
          WHERE d.etablissement_id = $1 AND d.adoptee AND d.portee = 'decision' AND d.etat IN ('adoptee', 'transmise') \
            AND ((d.objet_type = $2 AND d.objet_id = $3) OR d.id IN (SELECT deliberation_id FROM ent_acte_rattachement \
                  WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3))",
    )
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// R-IVD20 : un objet lié à une délibération de l'ENT ne s'applique pas avant qu'elle soit exécutoire.
/// Sans délibération liée, rien n'est bloqué : l'alerte suffit. Un établissement qui ne surveille pas ce type d'acte
/// n'est pas bloqué non plus.
pub(crate) async fn exiger_executoire_si_liee(conn: &mut PgConnection, etab: Uuid, objet_type: &str, objet_id: Uuid, au: NaiveDate) -> Result<(), EntDbError> {
    let suivi: Option<bool> = sqlx::query_scalar("SELECT surveiller FROM ent_acte_delai WHERE etablissement_id = $1 AND objet_type = $2")
        .bind(etab)
        .bind(objet_type)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    if suivi == Some(false) {
        return Ok(());
    }
    let (executoire, nombre) = liees(conn, etab, objet_type, objet_id).await?;
    if nombre > 0 && executoire.is_none_or(|d| d > au) {
        return Err(refus(
            RefusMetier::Conflit,
            "la délibération liée n'est pas encore exécutoire à cette date : déclarez sa transmission ou reportez l'entrée en vigueur",
        ));
    }
    Ok(())
}

impl PgEnt {
    /// Ce qui s'applique sans délibération exécutoire, et les cases de suivi.
    pub async fn actes_appliques_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<ActesAppliques, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesLire).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let coupes: Vec<String> = sqlx::query_scalar("SELECT objet_type FROM ent_acte_delai WHERE etablissement_id = $1 AND NOT surveiller")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let surveillances = TYPES_SUIVIS
            .iter()
            .map(|t| Surveillance { objet_type: (*t).into(), surveiller: !coupes.iter().any(|c| c == t) })
            .collect();
        // Un établissement qui ne tient aucune délibération dans l'ENT n'est pas alerté.
        let tenues: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_deliberation WHERE etablissement_id = $1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let mut alertes = Vec::new();
        if tenues {
            let rows = sqlx::query(&format!(
                "SELECT x.* FROM ({APPLIQUES}) x WHERE NOT EXISTS (SELECT 1 FROM ent_acte_rattachement r \
                   WHERE r.etablissement_id = $1 AND r.objet_type = x.objet_type AND r.objet_id = x.objet_id AND r.reference_externe IS NOT NULL) \
                 ORDER BY x.objet_type, x.applique_le DESC NULLS LAST"
            ))
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for r in rows {
                let (objet_type, objet_id): (String, Uuid) = (r.get("objet_type"), r.get("objet_id"));
                if coupes.contains(&objet_type) {
                    continue;
                }
                let (executoire, nombre) = liees(&mut tx, etab, &objet_type, objet_id).await?;
                if executoire.is_some_and(|d| d <= jour) {
                    continue;
                }
                let candidates = if nombre > 0 {
                    Vec::new()
                } else {
                    let c: Vec<(Uuid, i32, i32, String)> = sqlx::query_as(
                        "SELECT id, exercice, numero, intitule FROM ent_deliberation d WHERE d.etablissement_id = $1 AND d.objet_type = $2 \
                            AND d.objet_id IS NULL AND d.adoptee AND d.portee = 'decision' AND d.etat IN ('adoptee', 'transmise') \
                            AND NOT EXISTS (SELECT 1 FROM ent_acte_rattachement x WHERE x.etablissement_id = $1 AND x.deliberation_id = d.id) \
                          ORDER BY exercice DESC, numero DESC LIMIT 20",
                    )
                    .bind(etab)
                    .bind(&objet_type)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
                    c.into_iter().map(|(id, e, n, i)| DeliberationCandidate { id, libelle: format!("{e}-{n} · {i}") }).collect()
                };
                alertes.push(ActeApplique {
                    motif: if nombre > 0 { "pas_executoire" } else { "sans_deliberation" }.into(),
                    libelle: r.get("libelle"),
                    applique_le: r.get("applique_le"),
                    objet_type,
                    objet_id,
                    candidates,
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(ActesAppliques { alertes, surveillances })
    }

    /// Rattache une délibération à un objet appliqué, ou note la référence d'une décision prise hors de l'ENT.
    pub async fn acte_rattacher_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: Rattacher) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer).await?;
        let reference = cmd.reference_externe.as_deref().map(str::trim).filter(|r| !r.is_empty());
        if reference.is_some_and(|r| !texte_ligne(r, 1, 200)) {
            return Err(refus(RefusMetier::Invalide, "référence de la décision : une ligne de 200 caractères au plus"));
        }
        if cmd.deliberation_id.is_some() == reference.is_some() {
            return Err(refus(RefusMetier::Invalide, "choisissez une délibération ou indiquez la référence de la décision, pas les deux"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM ({APPLIQUES}) x WHERE x.objet_type = $3 AND x.objet_id = $4)"))
            .bind(etab)
            .bind(domain_eleve::horloge::jour_paris())
            .bind(&cmd.objet_type)
            .bind(cmd.objet_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        if let Some(id) = cmd.deliberation_id {
            let bonne: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_deliberation WHERE etablissement_id = $1 AND id = $2 AND objet_type = $3 AND objet_id IS NULL \
                    AND adoptee AND portee = 'decision' AND etat IN ('adoptee', 'transmise'))",
            )
            .bind(etab)
            .bind(id)
            .bind(&cmd.objet_type)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !bonne {
                return Err(refus(RefusMetier::Invalide, "cette délibération ne porte pas sur ce type d'objet"));
            }
        }
        sqlx::query(
            "INSERT INTO ent_acte_rattachement (etablissement_id, objet_type, objet_id, deliberation_id, reference_externe, par) \
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, objet_type, objet_id) \
             DO UPDATE SET deliberation_id = EXCLUDED.deliberation_id, reference_externe = EXCLUDED.reference_externe, par = EXCLUDED.par, le = now()",
        )
        .bind(etab)
        .bind(&cmd.objet_type)
        .bind(cmd.objet_id)
        .bind(cmd.deliberation_id)
        .bind(reference)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Coupe ou rétablit le suivi d'un type d'acte. Le délai en place (ou le délai légal) est conservé.
    pub async fn actes_surveillance_regler_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, objet_type: &str, surveiller: bool) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer).await?;
        if !TYPES_SUIVIS.contains(&objet_type) {
            return Err(refus(RefusMetier::Invalide, "type d'acte non suivi"));
        }
        let delai = i16::try_from(crate::seances_instances::delai_par_defaut(objet_type)).map_err(|_| refus(RefusMetier::Invalide, "délai"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_acte_delai (etablissement_id, objet_type, delai_jours, surveiller, modifie_par) VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (etablissement_id, objet_type) DO UPDATE SET surveiller = EXCLUDED.surveiller, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(delai)
        .bind(surveiller)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }
}
