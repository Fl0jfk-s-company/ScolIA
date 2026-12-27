//! Sorties exceptionnelles (socle 14, AS3) : suivi par la famille de ses demandes, et horloge du contrôle au portail
//! (DR-03 : le jour et l'heure sont ceux de l'établissement, jamais ceux envoyés par le client).

use crate::service::{EntDbError, PgEnt};
use chrono::{NaiveDate, NaiveTime};
use domain_eleve::DemandeSortieExceptionnelle;
use ent_auth::Role;
use uuid::Uuid;

impl PgEnt {
    /// Jour et heure murale de l'établissement.
    pub async fn horloge_sortie(&self, etab: Uuid) -> Result<(NaiveDate, NaiveTime), EntDbError> {
        let t = self.maintenant_etablissement(etab).await?;
        Ok((t.date(), t.time()))
    }

    /// Demandes de sortie d'un élève, tous statuts, les 50 plus récentes. Même règle d'accès que la demande.
    pub async fn demandes_sortie_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<DemandeSortieExceptionnelle>, EntDbError> {
        match Role::parse(role).ok_or(EntDbError::Forbidden)? {
            Role::Parent => {
                if !self
                    .lien_parent_eleve(etab, actor, eleve)
                    .await?
                    .is_some_and(|l| l.peut_autoriser_sorties)
                {
                    return Err(EntDbError::Forbidden);
                }
            }
            Role::Eleve => {
                let lie = self.eleve_comptes.eleve_id_for_user(etab, actor).await?;
                if lie != Some(eleve) {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ if Self::role_can_gerer_sorties(role) => {
                self.exiger_eleve_visible(etab, actor, role, eleve).await?;
            }
            _ => return Err(EntDbError::Forbidden),
        }
        let mut l = self.sorties.list_demandes_eleve(etab, eleve, false).await?;
        l.truncate(50);
        Ok(l)
    }
}
