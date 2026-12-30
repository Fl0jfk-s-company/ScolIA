//! Socle 39, ST12 (STG-304, 305) : purge des données de stage qui n'ont plus d'utilité (§21.3) et aperçu de ce qu'elle
//! retirerait. Liens de tuteur échus depuis plus de 30 jours, coordonnées des contacts sans stage depuis la durée réglée
//! par l'établissement, ni sollicitation récente (la fiche reste, anonymisée : les conventions figées la citent), offres échues depuis plus d'un an
//! et jamais utilisées pour un stage.

use ent_auth::Action;
use ent_types::stages::PurgeStagesDto as PurgeStages;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::stage_repo::ecriture;
use crate::stages_st1::{fin, tenant};

fn total(r: PurgeStages) -> u64 {
    (r.liens_tuteur + r.contacts + r.offres).max(0) as u64
}

const LIENS: &str = "expire_le < now() - interval '30 days'";

const CONTACTS: &str = "c.nom <> '(effacé)'
    AND GREATEST(c.modifie_le::date, c.dernier_stage_le) < (ent_aujourdhui_etab($1) - make_interval(years =>
        COALESCE((SELECT p.conservation_contacts_annees FROM ent_stage_parametre p WHERE p.etablissement_id = $1), 3)))::date
    AND NOT EXISTS (SELECT 1 FROM ent_stage s WHERE s.etablissement_id = $1
          AND (s.tuteur_contact_id = c.id OR s.signataire_contact_id = c.id)
          AND (s.etat NOT IN ('clos', 'annule') OR COALESCE(s.au, s.modifie_le::date) >=
               (ent_aujourdhui_etab($1) - make_interval(years => COALESCE((SELECT p.conservation_contacts_annees
                  FROM ent_stage_parametre p WHERE p.etablissement_id = $1), 3)))::date))
    AND NOT EXISTS (SELECT 1 FROM ent_stage_avenant a WHERE a.etablissement_id = $1 AND a.nouveau_tuteur_contact_id = c.id
          AND a.etat IN ('demande', 'a_signer'))
    AND NOT EXISTS (SELECT 1 FROM ent_stage_sollicitation q WHERE q.etablissement_id = $1 AND q.contact_id = c.id
          AND GREATEST(q.envoyee_le, q.modifie_le::date) >= (ent_aujourdhui_etab($1) - make_interval(years =>
               COALESCE((SELECT p.conservation_contacts_annees FROM ent_stage_parametre p WHERE p.etablissement_id = $1), 3)))::date)";

/// Fragments sans le filtre d'établissement : chaque requête l'écrit elle-même.
/// Une offre sans dates reste ouverte tant que personne ne la ferme : elle ne périme pas toute seule.
const OFFRES: &str = "(o.au IS NOT NULL OR o.etat IN ('pourvue', 'close', 'refusee'))
    AND GREATEST(o.modifie_le::date, o.au) < (ent_aujourdhui_etab($1) - interval '1 year')::date
    AND NOT EXISTS (SELECT 1 FROM ent_stage_candidature k WHERE k.etablissement_id = $1 AND k.offre_id = o.id
          AND (k.stage_id IS NOT NULL OR k.modifie_le > now() - interval '1 year'))";

async fn compter(conn: &mut PgConnection, etab: Uuid) -> Result<PurgeStages, EntDbError> {
    let mut n = [0i64; 3];
    for (i, sql) in [
        format!("SELECT count(*) FROM ent_stage_lien_tuteur WHERE etablissement_id = $1 AND {LIENS}"),
        format!("SELECT count(*) FROM ent_entreprise_contact c WHERE c.etablissement_id = $1 AND {CONTACTS}"),
        format!("SELECT count(*) FROM ent_stage_offre o WHERE o.etablissement_id = $1 AND {OFFRES}"),
    ]
    .iter()
    .enumerate()
    {
        n[i] = sqlx::query_scalar(sql).bind(etab).fetch_one(&mut *conn).await.map_err(ecriture)?;
    }
    Ok(PurgeStages {
        liens_tuteur: n[0],
        contacts: n[1],
        offres: n[2],
    })
}

async fn purger(conn: &mut PgConnection, etab: Uuid) -> Result<PurgeStages, EntDbError> {
    let mut n = [0i64; 4];
    for (i, sql) in [
        format!("DELETE FROM ent_stage_lien_tuteur WHERE etablissement_id = $1 AND {LIENS}"),
        format!(
            "UPDATE ent_entreprise_contact c SET nom = '(effacé)', prenom = '(effacé)', fonction = NULL, email = NULL,
                    telephone = NULL, est_signataire = false, actif = false,
                    desactive_le = COALESCE(c.desactive_le, now()), modifie_le = now(), version = c.version + 1
              WHERE c.etablissement_id = $1 AND {CONTACTS}"
        ),
        format!(
            "DELETE FROM ent_stage_candidature x WHERE x.etablissement_id = $1
                AND x.offre_id IN (SELECT o.id FROM ent_stage_offre o WHERE o.etablissement_id = $1 AND {OFFRES})"
        ),
        // Les candidatures viennent de partir : la condition reste vraie pour les mêmes offres.
        format!("DELETE FROM ent_stage_offre o WHERE o.etablissement_id = $1 AND {OFFRES}"),
    ]
    .iter()
    .enumerate()
    {
        n[i] = sqlx::query(sql).bind(etab).execute(&mut *conn).await.map_err(ecriture)?.rows_affected() as i64;
    }
    Ok(PurgeStages {
        liens_tuteur: n[0],
        contacts: n[1],
        offres: n[3],
    })
}

impl PgEnt {
    /// STG-305 : ce que la prochaine purge retirerait, pour la direction, sans rien modifier.
    pub async fn stages_purge_simuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<PurgeStages, EntDbError> {
        self.exiger_stage(etab, acteur, role, Action::StagesParametrer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = compter(&mut tx, etab).await?;
        fin(tx).await?;
        Ok(r)
    }

    pub async fn stages_purger(&self, etab: Uuid) -> Result<PurgeStages, EntDbError> {
        let mut tx = tenant(self.pool(), etab).await?;
        let r = purger(&mut tx, etab).await?;
        fin(tx).await?;
        if r != PurgeStages::default() {
            tracing::info!(%etab, ?r, "purge des données de stage");
        }
        Ok(r)
    }

    pub async fn stages_purge_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("stages_purge"),
            "SELECT DISTINCT etablissement_id FROM ent_entreprise",
        )
        .await
        .map_err(ecriture)?;
        let borne = crate::service::etablissements_du_test();
        let mut somme = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            match self.stages_purger(etab).await {
                Ok(r) => somme += total(r),
                Err(e) => tracing::warn!(%etab, erreur = %e, "purge des données de stage"),
            }
        }
        Ok(somme)
    }
}
