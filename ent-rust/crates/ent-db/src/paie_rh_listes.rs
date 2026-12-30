//! Socle 49 (paie) : listes nommées des écrans RH (RH23 à RH26). Les routes d'origine ne rendent que des
//! identifiants ; ces lectures donnent les noms, **limités à ce que le droit du lecteur justifie**.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::paie_rh_listes::{EleveNommeDto, EngagementNommeDto};
use uuid::Uuid;

impl PgEnt {
    /// Engagements non annulés et nom des agents. Régimes et états : tous ; contrats de l'EPLE seuls : AED, AESH,
    /// vacataires, intervenants et contractuels ; collectivité seule : ses agents. Aucun de ces droits : refus.
    pub async fn rh_engagements_nommes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<EngagementNommeDto>, EntDbError> {
        let mut tout = false;
        for a in [
            Action::RhRegimeConfirmer,
            Action::RhRegimeLire,
            Action::RhEtatsExporter,
            Action::RhEtatArreter,
        ] {
            if self.fin_exiger(etab, actor, role, a).await.is_ok() {
                tout = true;
                break;
            }
        }
        let mut public = false;
        let mut collectivite = false;
        if !tout {
            public = self
                .fin_exiger(etab, actor, role, Action::RhPublicGerer)
                .await
                .is_ok();
            let c = self
                .fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
                .await;
            collectivite = c.is_ok();
            if !public {
                c?;
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT e.id, e.agent_id, btrim(coalesce(p.prenom || ' ', '') || p.nom), e.nature, e.du, e.au \
               FROM ent_agent_engagement e \
               JOIN ent_agent a ON a.etablissement_id = e.etablissement_id AND a.id = e.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE e.etablissement_id = $1 AND e.annule_le IS NULL \
                AND ($2 \
                  OR ($3 AND e.nature IN ('aed', 'aesh', 'vacataire', 'intervenant', 'contractuel')) \
                  OR ($4 AND (e.nature = 'agent_collectivite' OR EXISTS (SELECT 1 FROM ent_rh_regime_engagement r \
                        WHERE r.etablissement_id = e.etablissement_id AND r.engagement_id = e.id \
                          AND r.etat = 'confirme' AND r.payeur_type = 'collectivite')))) \
              ORDER BY p.nom, p.prenom, e.du, e.id LIMIT 3000",
        )
        .bind(etab)
        .bind(tout)
        .bind(public)
        .bind(collectivite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(engagement_id, agent_id, nom, nature, du, au)| EngagementNommeDto {
                    engagement_id,
                    agent_id,
                    nom,
                    nature,
                    du,
                    au,
                },
            )
            .collect())
    }

    /// Noms des élèves affectés à un suivi d'AESH (`rh.public.gerer` seulement, plus strict que la liste des heures).
    pub async fn rh_aesh_noms_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        suivi: Uuid,
    ) -> Result<Vec<EleveNommeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhPublicGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT e.id, btrim(e.prenom || ' ' || e.nom) FROM ent_rh_aesh_eleve a \
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id \
              WHERE a.etablissement_id = $1 AND a.suivi_id = $2",
        )
        .bind(etab)
        .bind(suivi)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // La liste dit quels élèves ont un accompagnant : la consultation laisse une trace.
        crate::paie_rh1::journaliser_detail(
            &mut tx,
            etab,
            actor,
            "aesh_noms_lus",
            None,
            Some(suivi),
            None,
            chrono::Utc::now(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(eleve_id, nom)| EleveNommeDto { eleve_id, nom })
            .collect())
    }
}
