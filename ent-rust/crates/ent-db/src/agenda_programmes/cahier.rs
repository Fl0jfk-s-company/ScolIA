//! AG6b : inscrire une intervention validée au cahier de textes, sur une séance de la classe ce jour-là.
//! L'écriture passe par le cahier : seul qui peut renseigner la séance peut l'y inscrire.

use chrono::NaiveDate;
use ent_types::cahier::SeanceCahierDto;
use uuid::Uuid;

use super::{conflit, introuvable};
use crate::notifications::db;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

impl PgEnt {
    async fn intervention_a_inscrire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(Uuid, NaiveDate, String), EntDbError> {
        self.exiger_programmes_lire(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Option<NaiveDate>, String, String, Option<String>)> = sqlx::query_as(
            "SELECT p.classe_id, p.jour, p.statut, s.theme, COALESCE(p.intervenant_externe, u.display_name)
               FROM ent_agenda_positionnement p
               JOIN ent_agenda_seance_type s
                 ON s.etablissement_id = p.etablissement_id AND s.id = p.seance_type_id
               LEFT JOIN ent_user u ON u.id = p.intervenant_user_id
              WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (classe, jour, statut, theme, nom) = r.ok_or_else(introuvable)?;
        let jour = jour.ok_or_else(|| conflit("fixez d'abord la date de l'intervention"))?;
        if statut != "valide" {
            return Err(conflit("seule une intervention validée s'inscrit au cahier de textes"));
        }
        let ligne = match nom {
            Some(n) => format!("Intervention : {theme} ({n})"),
            None => format!("Intervention : {theme}"),
        };
        Ok((classe, jour, ligne))
    }

    /// Mes séances avec la classe le jour de l'intervention (celles que je peux renseigner).
    pub async fn programme_cahier_seances(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<SeanceCahierDto>, EntDbError> {
        let (classe, jour, _) = self.intervention_a_inscrire(etab, user, role, id).await?;
        let a = Acteur { etablissement_id: etab, user_id: user, role };
        let mut l = self.cahier_seances(&a, None, jour, jour).await?;
        l.retain(|s| s.classe_id == Some(classe) && s.statut != "annulee");
        Ok(l)
    }

    /// Ajoute la ligne de l'intervention au contenu de la séance, sans écraser ce qui y est ; une seconde
    /// fois ne change rien.
    pub async fn programme_cahier_inscrire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        seance_id: Uuid,
    ) -> Result<(), EntDbError> {
        let (classe, jour, ligne) = self.intervention_a_inscrire(etab, user, role, id).await?;
        let a = Acteur { etablissement_id: etab, user_id: user, role };
        let s = self
            .cahier_seances(&a, None, jour, jour)
            .await?
            .into_iter()
            .find(|s| s.seance_id == seance_id && s.classe_id == Some(classe))
            .ok_or_else(introuvable)?;
        let (contenu, ressources) = s.contenu.map(|c| (c.contenu, c.ressources)).unwrap_or_default();
        if contenu.lines().any(|l| l == ligne) {
            return Ok(());
        }
        let nouveau = if contenu.is_empty() { ligne } else { format!("{contenu}\n{ligne}") };
        self.cahier_renseigner_seance(&a, seance_id, &nouveau, &ressources).await?;
        Ok(())
    }
}
