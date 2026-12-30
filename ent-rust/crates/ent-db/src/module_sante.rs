//! Module « santé » activable par établissement (S2-11).
//!
//! Règle produit : **pas de données de santé tant que l'hébergement n'est pas certifié HDS**.
//! Le module est donc **désactivé par défaut** pour chaque établissement. Socle 34, lot S1 : l'état est le **niveau**
//! (`ent_san_niveau`, `sante_s1.rs`) ; N-1 exige l'avis favorable du DPO, attesté, et la direction le gère par
//! `sante.module.gerer` (plus l'administrateur par `securite.politique`, R-S1). Le refus des routes de santé est
//! appliqué côté serveur par `ent-api` (`sante::exiger_module`), et une erreur de lecture refuse aussi.

use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};

impl PgEnt {
    /// Le module santé est-il actif pour cet établissement ? Fermé par défaut. Socle 34, lot S1 : vrai seulement en
    /// N-1 ou plus, avec l'attestation favorable du DPO en vigueur (`ent_san_niveau`) ; le booléen historique de
    /// `ent_module_etablissement` n'est plus lu.
    pub async fn module_sante_actif(&self, etablissement_id: Uuid) -> Result<bool, EntDbError> {
        self.sante_niveau_actif(etablissement_id).await
    }

    /// Ancienne bascule du module (`PUT /sante/module`), gardée pour l'interface historique. Socle 34, lot S1 : elle
    /// passe par les niveaux (`sante.module.gerer`, plus `securite.politique`, R-S1) ; activer = N-1, qui exige l'avis
    /// favorable du DPO et un cercle non vide ; désactiver = retour en N-0.
    pub async fn definir_module_sante(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        actif: bool,
    ) -> Result<bool, EntDbError> {
        if actif {
            self.sante_module_activer_for_actor(etablissement_id, acteur, role, "n1")
                .await?;
        } else {
            self.sante_module_desactiver_for_actor(
                etablissement_id,
                acteur,
                role,
                "Désactivation du module",
            )
            .await?;
        }
        self.module_sante_actif(etablissement_id).await
    }
}

impl PgEnt {
    /// Verrou « pas de santé sans HDS » **dans la couche métier** (audit D-02) : toute fonction
    /// qui lit ou écrit une donnée de santé, d'accompagnement ou de psychologie l'appelle en
    /// premier, de sorte qu'une nouvelle route HTTP ou un autre module ne puisse pas y échapper.
    /// Module inactif (ou absent) : `Forbidden`. Erreur de lecture : refus (fermé par défaut).
    pub async fn exiger_module_sante(&self, etablissement_id: Uuid) -> Result<(), EntDbError> {
        if self.module_sante_actif(etablissement_id).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }
}

#[cfg(test)]
impl PgEnt {
    /// Tests : active le module santé d'un établissement sans acteur (le verrou D-02 le demande).
    pub(crate) async fn activer_module_sante_test(&self, etablissement_id: Uuid) {
        self.sante_niveau_labo(etablissement_id, true)
            .await
            .expect("activation module santé (N-1 fictif)");
    }
}
