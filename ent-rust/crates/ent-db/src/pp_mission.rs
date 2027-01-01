//! La case « professeur principal » de la structure des cours et la mission que lisent « Ma classe », l'orientation
//! ou les stages ne font qu'un : cocher nomme la mission, décocher la retire. La case ne touche jamais à une mission
//! posée à la main (elle ne retire que les siennes, d'origine `structure`).

use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

use ent_types::personnels_missions::PerimetreMissionDto;

use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::agent_du_user_tx;
use crate::personnels_missions::{annuler_tx, nommer_structure_tx, terminer_tx};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use crate::{EntDbError, PgEnt};

/// L'ENT lui-même (rattrapage) : les colonnes « par qui » restent vides.
const SYSTEME: Uuid = Uuid::nil();

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Les professeurs cochés sur une classe, à relever avant d'écrire.
pub(crate) async fn coches_tx(conn: &mut PgConnection, etab: Uuid, classe: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT prof_user_id FROM ent_service_enseignement
          WHERE etablissement_id = $1 AND classe_id = $2 AND professeur_principal AND prof_user_id IS NOT NULL",
    )
    .bind(etab)
    .bind(classe)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// L'année de la classe, ou rien si elle est finie (l'historique ne bouge plus).
async fn annee_ouverte_tx(conn: &mut PgConnection, etab: Uuid, classe: Uuid, jour: NaiveDate) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT y.id FROM ent_classe c
           JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id
          WHERE c.etablissement_id = $1 AND c.id = $2 AND y.date_fin >= $3",
    )
    .bind(etab)
    .bind(classe)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

/// Nomme la mission d'un professeur coché, sauf si une mission (de toute origine) couvre déjà la classe pour lui, si
/// la classe a déjà tous ses professeurs principaux nommés à la main, ou si le type est désactivé : la case ne doit
/// jamais être refusée pour cela.
async fn nommer_si_absente_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    actor: Uuid,
    classe: Uuid,
    annee: Uuid,
    prof: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    let Some(agent) = agent_du_user_tx(tx, etab, prof).await? else {
        return Ok(false);
    };
    let (deja, autres, maximum, actif): (bool, i64, Option<i16>, bool) = sqlx::query_as(
        "SELECT COALESCE(bool_or(m.agent_id = $3), false), count(m.id), max(t.cardinalite_max), bool_and(t.actif)
           FROM ent_mission_type t
           LEFT JOIN (ent_mission m
                JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                     AND p.nature = 'classe' AND p.cible_id = $2)
                ON m.type_id = t.id AND m.etablissement_id = $1 AND m.annule_le IS NULL
                   AND (m.au IS NULL OR m.au >= $4)
          WHERE t.code = 'professeur_principal' AND (t.etablissement_id IS NULL OR t.etablissement_id = $1)",
    )
    .bind(etab)
    .bind(classe)
    .bind(agent)
    .bind(jour)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    if deja || !actif || maximum.is_some_and(|m| autres >= i64::from(m)) {
        return Ok(false);
    }
    let perimetre = [PerimetreMissionDto { nature: "classe".into(), cible_id: Some(classe), discipline_code: None }];
    nommer_structure_tx(tx, etab, actor, agent, &perimetre, annee, jour).await?;
    Ok(true)
}

/// Aligne les missions sur ce qui vient de changer dans les cases d'une classe (`avant` : relevé avant l'écriture).
/// Un professeur décoché perd la mission venue de la case : annulée si elle commençait aujourd'hui ou plus tard,
/// sinon terminée la veille, pour garder l'historique de l'année.
pub(crate) async fn appliquer_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    actor: Uuid,
    classe: Uuid,
    avant: &[Uuid],
) -> Result<(), EntDbError> {
    let jour = aujourdhui_tx(tx, etab).await?;
    let Some(annee) = annee_ouverte_tx(tx, etab, classe, jour).await? else {
        return Ok(());
    };
    let apres = coches_tx(tx, etab, classe).await?;
    for prof in avant.iter().filter(|p| !apres.contains(p)) {
        let Some(agent) = agent_du_user_tx(tx, etab, *prof).await? else {
            continue;
        };
        let missions: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT m.id, m.du FROM ent_mission m
               JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
               JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                    AND p.nature = 'classe' AND p.cible_id = $2
              WHERE m.etablissement_id = $1 AND m.agent_id = $3 AND m.origine = 'structure' AND m.annule_le IS NULL
                AND (m.au IS NULL OR m.au >= $4)",
        )
        .bind(etab)
        .bind(classe)
        .bind(agent)
        .bind(jour)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        for (mission, du) in missions {
            match jour.pred_opt() {
                Some(veille) if du <= veille => terminer_tx(tx, etab, actor, mission, veille).await?,
                _ => annuler_tx(tx, etab, actor, mission, jour).await?,
            }
        }
    }
    for prof in apres.iter().filter(|p| !avant.contains(p)) {
        nommer_si_absente_tx(tx, etab, actor, classe, annee, *prof, jour).await?;
    }
    Ok(())
}

impl PgEnt {
    /// `pp_rattraper` sur chaque établissement, une fois au démarrage.
    pub async fn pp_rattraper_partout(&self) -> Result<usize, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("pp_mission"))
            .await
            .map_err(db)?;
        let mut nommes = 0;
        for etab in etabs {
            match self.pp_rattraper(etab).await {
                Ok(n) => nommes += n,
                Err(e) => tracing::warn!("rattrapage des professeurs principaux ({etab}) : {e}"),
            }
        }
        Ok(nommes)
    }

    /// Cases cochées avant que la case ne nomme la mission. Rejouable : seul un couple professeur-classe qui n'a
    /// **jamais** eu de mission est nommé (une mission retirée à la main ne revient pas). Retourne le nombre nommé.
    pub async fn pp_rattraper(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let manquants: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT s.classe_id, y.id, s.prof_user_id
               FROM ent_service_enseignement s
               JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
               JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id
               JOIN ent_personne pe ON pe.etablissement_id = s.etablissement_id AND pe.user_id = s.prof_user_id
               JOIN ent_agent a ON a.etablissement_id = pe.etablissement_id AND a.personne_id = pe.id
                    AND a.fusionne_dans_agent_id IS NULL
              WHERE s.etablissement_id = $1 AND s.professeur_principal AND s.etat <> 'annule'
                AND (s.au IS NULL OR s.au >= $2) AND y.date_fin >= $2
                AND NOT EXISTS (SELECT 1 FROM ent_mission m
                        JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                        JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                             AND p.nature = 'classe' AND p.cible_id = s.classe_id
                       WHERE m.etablissement_id = $1 AND m.agent_id = a.id)",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut nommes = 0;
        // Une transaction par professeur : un cas refusé ne bloque pas les autres.
        for (classe, annee, prof) in manquants {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            match nommer_si_absente_tx(&mut tx, etab, SYSTEME, classe, annee, prof, jour).await {
                Ok(fait) => {
                    tx.commit().await.map_err(db)?;
                    nommes += usize::from(fait);
                }
                Err(e) => tracing::warn!("professeur principal non rattrapé (classe {classe}) : {e}"),
            }
        }
        Ok(nommes)
    }
}
