//! Vérification **lancée à la main** : contacts sans autorité parentale repris d'un fichier avant
//! que leurs rubriques ne soient fermées d'office. Rien n'est fermé sans confirmation.

use serde_json::json;
use uuid::Uuid;

use crate::dossier_personnes::{self, MOTIF_DROITS_FERMES_IMPORT};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;

/// Un lien aux rubriques restées ouvertes.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ContactOuvert {
    pub lien_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub contact: String,
    pub qualite: Option<String>,
}

/// Lien créé par import, sans autorité parentale, sans notes ni vie scolaire et sans aucun réglage
/// (un réglage, humain ou posé à l'import, laisse une ligne dans `ent_eleve_lien_droit`).
const SQL_OUVERTS: &str =
    "SELECT l.id AS lien_id, e.id AS eleve_id, concat_ws(' ', e.prenom, e.nom) AS eleve,
        concat_ws(' ', p.prenom, p.nom) AS contact, l.lien AS qualite
   FROM ent_eleve_lien l
   JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
   JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
  WHERE l.etablissement_id = $1
    AND NOT l.autorite_parentale AND NOT l.peut_voir_notes AND NOT l.peut_voir_vs
    AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_droit d
                     WHERE d.etablissement_id = l.etablissement_id AND d.lien_id = l.id)
    AND EXISTS (SELECT 1 FROM ent_journal_modif j
                 WHERE j.etablissement_id = l.etablissement_id AND j.eleve_id = l.eleve_id
                   AND j.action = 'lien_cree' AND j.payload ->> 'lien_id' = l.id::text
                   AND j.payload ->> 'source' = 'import')
  ORDER BY e.nom, e.prenom, p.nom, p.prenom, l.id";

impl PgEnt {
    async fn exiger_verification_contacts(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<(), EntDbError> {
        let role: Option<(String,)> = sqlx::query_as(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(actor)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        let Some((role,)) = role else {
            return Err(EntDbError::Forbidden);
        };
        if self
            .a_action_etablissement(etab, actor, &role, Action::ImportsAppliquer)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Liste seule : n'écrit rien.
    pub async fn contacts_importes_ouverts(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<ContactOuvert>, EntDbError> {
        self.exiger_verification_contacts(etab, actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        Ok(sqlx::query_as(SQL_OUVERTS)
            .bind(etab)
            .fetch_all(&mut *tx)
            .await?)
    }

    /// Ferme les rubriques des liens **confirmés** qui répondent encore aux critères ; rend leur nombre.
    pub async fn fermer_contacts_importes(
        &self,
        etab: Uuid,
        actor: Uuid,
        confirmes: &[Uuid],
    ) -> Result<usize, EntDbError> {
        self.exiger_verification_contacts(etab, actor).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ouverts: Vec<ContactOuvert> = sqlx::query_as(SQL_OUVERTS)
            .bind(etab)
            .fetch_all(&mut *tx)
            .await?;
        let mut fermes = 0;
        for c in ouverts.iter().filter(|c| confirmes.contains(&c.lien_id)) {
            dossier_personnes::fermer_rubriques_tx(
                &mut tx,
                etab,
                c.lien_id,
                MOTIF_DROITS_FERMES_IMPORT,
                actor,
            )
            .await?;
            dossier_personnes::journal_tx(
                &mut tx,
                etab,
                Some(c.eleve_id),
                "droits_contact_fermes",
                "Rubriques fermées à un contact sans autorité parentale repris par import",
                json!({ "lien_id": c.lien_id }),
                false,
                actor,
            )
            .await?;
            fermes += 1;
        }
        tx.commit().await?;
        Ok(fermes)
    }
}
