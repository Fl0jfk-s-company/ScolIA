//! **Tâche de fond de la conformité** (socle 27, palier G12) : ce qui avance tout seul entre deux gestes humains.
//!
//! Chaque passage, par établissement : gels des demandes de droit posés et levés, retours d'élèves constatés, étapes de sortie
//! échues, effacements **déjà validés par une personne** qui avaient échoué, recensement des durées atteintes et préparation des
//! relectures de janvier et juillet. Rien d'autre ne détruit : un lot ne s'exécute que relu, validé et lancé par des personnes
//! (R-RG4) ; la tâche ne fait que finir une exécution interrompue, sauf pour les
//! documents quand l'établissement a allumé leur élimination (lot D9). Un établissement en échec n'arrête pas les suivants.

use crate::conservation_effacement_ent::ExecuteurEffacementEnt;
use crate::conservation_ports_ent::PortsSortieEnt;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, signaler_echec_etablissement, ContexteSysteme};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BilanConformite {
    pub retours: usize,
    pub sorties_traitees: usize,
    pub effacements: usize,
    pub relectures_preparees: usize,
    pub echecs: usize,
}

impl PgEnt {
    pub async fn tache_conformite(&self) -> Result<BilanConformite, EntDbError> {
        let mut bilan = BilanConformite::default();
        for etab in
            etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("conformite")).await?
        {
            match self.tache_conformite_etablissement(etab).await {
                Ok(b) => {
                    bilan.retours += b.retours;
                    bilan.sorties_traitees += b.sorties_traitees;
                    bilan.effacements += b.effacements;
                    bilan.relectures_preparees += b.relectures_preparees;
                    bilan.echecs += b.echecs;
                }
                Err(e) => {
                    bilan.echecs += 1;
                    signaler_echec_etablissement("conformite", &e);
                }
            }
        }
        Ok(bilan)
    }

    pub async fn tache_conformite_etablissement(
        &self,
        etab: Uuid,
    ) -> Result<BilanConformite, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        self.conservation_synchroniser_gels_demandes(etab, jour)
            .await?;
        // Les retours d'abord : un élève revenu ne perd pas son accès dans le même passage.
        let retours = self.sortie_constater_retours(etab, None).await?;
        let sorties = self
            .conservation_executer_sorties(etab, jour, &PortsSortieEnt::new(self.pool().clone()))
            .await?;
        let effacements = self
            .conservation_executer_effacements(etab, &ExecuteurEffacementEnt)
            .await?;
        let relectures_preparees = self.conservation_tache(etab, jour).await?;
        let documents = self.documents_elimination_passer(etab, jour).await?;
        Ok(BilanConformite {
            retours,
            relectures_preparees,
            sorties_traitees: sorties.sorties_appliquees,
            effacements: effacements.executes,
            echecs: sorties.etapes_en_echec + effacements.echecs + documents.refuses,
        })
    }
}
