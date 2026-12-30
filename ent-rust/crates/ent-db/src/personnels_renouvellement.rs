//! Personnels, lot P16a : renouveler un engagement en un geste (`06_PERSONNELS.md` §10.3 ; PRS-121, R-P9).
//!
//! Droit : `personnels.gerer`. Le renouvellement **réutilise** la prolongation existante (mêmes contrôles : nature
//! limitée à un an, dates plausibles, journal, événement) puis, si l'accès a été fermé depuis 30 jours au plus
//! (R-P9), le **rouvre** par la commande existante, sans nouvelle invitation. Un accès suspendu ou fermé depuis plus
//! longtemps n'est pas touché. Services, missions, responsabilités de groupes et équipes qui prenaient fin à la même
//! date sont **comptés** dans l'aperçu (`a_renouveler`) et restent à prolonger par leurs commandes : aucune écriture
//! d'élément n'est faite ici (leurs déclencheurs recalculent les droits, ils gardent leurs contrôles).
//! Reprenable : si la réouverture échoue après la prolongation, un nouvel appel (même fin) la rejoue.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::personnels::ProlongerEngagementBody;
use ent_types::personnels_renouvellement::*;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::{conflit, db, engagement_tx, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

impl PgEnt {
    pub async fn renouveler_engagement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        engagement_id: Uuid,
        b: &RenouvelerEngagementBody,
    ) -> Result<RenouvellementDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let (agent, au_avant, user, acces_avant, a_renouveler, jour, deja) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let jour = aujourdhui_tx(&mut tx, etab).await?;
            let e = engagement_tx(&mut tx, etab, engagement_id, false).await?;
            let Some(au_avant) = e.au else {
                return Err(invalide(
                    "Cet engagement n'a pas de fin : rien à renouveler.",
                ));
            };
            // Reprise : la prolongation a déjà eu lieu avec cette même fin ; seule la réouverture reste.
            let deja = au_avant == b.au;
            if b.au <= au_avant && !deja {
                return Err(invalide("La nouvelle fin doit suivre l'ancienne."));
            }
            let user: Option<(Option<Uuid>,)> = sqlx::query_as(
                "SELECT p.user_id FROM ent_agent a
                   JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                  WHERE a.etablissement_id = $1 AND a.id = $2",
            )
            .bind(etab).bind(e.agent_id).fetch_optional(&mut *tx).await.map_err(db)?;
            let user = user.and_then(|(u,)| u);
            let acces = match user {
                None => "sans_compte".to_string(),
                Some(u) => sqlx::query_as::<_, (String,)>(
                    "SELECT etat FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
                )
                .bind(etab)
                .bind(u)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .map_or_else(|| "sans_compte".to_string(), |(s,)| s),
            };
            // Éléments qui prenaient fin à la même date que l'engagement (la veille du lendemain : `au` inclusif).
            let ancienne = if deja { None } else { Some(au_avant) };
            let (i, m, r, q): (i64, i64, i64, i64) = sqlx::query_as(
                "SELECT (SELECT count(*) FROM ent_service_intervenant WHERE etablissement_id = $1 AND agent_id = $2 AND annule_le IS NULL AND au = $3),
                        (SELECT count(*) FROM ent_mission WHERE etablissement_id = $1 AND agent_id = $2 AND annule_le IS NULL AND au = $3),
                        (SELECT count(*) FROM ent_groupe_responsable WHERE etablissement_id = $1 AND agent_id = $2 AND au = $3),
                        (SELECT count(*) FROM ent_equipe_membre WHERE etablissement_id = $1 AND agent_id = $2 AND au = $3)",
            )
            .bind(etab).bind(e.agent_id).bind(ancienne).fetch_one(&mut *tx).await.map_err(db)?;
            (
                e.agent_id,
                au_avant,
                user,
                acces,
                ARenouvelerDto {
                    interventions: i,
                    missions: m,
                    responsabilites_groupes: r,
                    equipes: q,
                },
                jour,
                deja,
            )
        };
        let rouvrir = acces_avant == "ferme" && jour <= au_avant + Duration::days(30);
        let cible: Option<NaiveDate> = Some(b.au);
        if !b.apercu {
            if !deja {
                self.prolonger_engagement_for_actor(
                    etab,
                    actor,
                    role,
                    engagement_id,
                    &ProlongerEngagementBody { au: cible },
                )
                .await?;
            }
            if rouvrir {
                let u = user.ok_or_else(|| conflit("Aucun compte à rouvrir."))?;
                self.acces_rouvrir_for_actor(etab, actor, role, u).await?;
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let _ = agent;
        let dto =
            crate::personnels::engagement_dto_tx(&mut tx, etab, agent, engagement_id, jour).await?;
        Ok(RenouvellementDto {
            engagement: dto,
            au_avant,
            au: b.au,
            applique: !b.apercu,
            acces_avant,
            acces_rouvert: !b.apercu && rouvrir,
            a_renouveler,
        })
    }
}
