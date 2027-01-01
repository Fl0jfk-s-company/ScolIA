//! Socle 14, AS9 : référentiel du PPMS. Tout personnel lit les consignes ; la rubrique « aide à l'évacuation » (elle
//! peut désigner des élèves) et les écritures sont réservées aux porteurs de `accueil.alerte`.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::{Action, Role};
use ent_types::accueil::{PpmsElementDto, PpmsSaisieDto, RUBRIQUES_PPMS};
use uuid::Uuid;

fn controler(b: &PpmsSaisieDto) -> Result<(), EntDbError> {
    if !RUBRIQUES_PPMS.iter().any(|(c, _)| *c == b.rubrique) {
        return Err(refus("rubrique inconnue"));
    }
    if b.nature.as_deref().is_some_and(|n| !crate::accueil_ac4::KINDS_ALERTE.contains(&n)) {
        return Err(refus("nature d'alerte inconnue"));
    }
    let titre = b.titre.trim();
    if titre.is_empty() || titre.chars().count() > 120 || b.contenu.chars().count() > 4000 {
        return Err(refus("titre : 1 à 120 caractères ; contenu : 4000 au plus"));
    }
    Ok(())
}

impl PgEnt {
    pub async fn ppms_a(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<Vec<PpmsElementDto>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Refus(RefusMetier::Interdit, "réservé aux personnels"));
        }
        let gere = self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<String>, String, String, i32)> = sqlx::query_as(
            "SELECT id, rubrique, nature, titre, contenu, ordre FROM ent_accueil_ppms
              WHERE etablissement_id = $1 AND ($2 OR rubrique <> 'evacuation')
              ORDER BY rubrique, ordre, titre LIMIT 500",
        )
        .bind(etab)
        .bind(gere)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, rubrique, nature, titre, contenu, ordre)| PpmsElementDto { id, rubrique, nature, titre, contenu, ordre })
            .collect())
    }

    /// Crée (`id = None`) ou remplace un élément.
    pub async fn ppms_enregistrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Option<Uuid>,
        b: &PpmsSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        controler(b)?;
        let nouveau = id.is_none();
        let id = id.unwrap_or_else(Uuid::new_v4);
        let sql = if nouveau {
            "INSERT INTO ent_accueil_ppms (id, etablissement_id, rubrique, nature, titre, contenu, ordre, modifie_par, modifie_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)"
        } else {
            "UPDATE ent_accueil_ppms SET rubrique = $3, nature = $4, titre = $5, contenu = $6, ordre = $7,
                    modifie_par = $8, modifie_le = $9
              WHERE id = $1 AND etablissement_id = $2"
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(sql)
            .bind(id)
            .bind(etab)
            .bind(&b.rubrique)
            .bind(b.nature.as_deref())
            .bind(b.titre.trim())
            .bind(&b.contenu)
            .bind(b.ordre)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn ppms_supprimer_a(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid) -> Result<bool, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilAlerte).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Les plans joints partent avec l'élément (cascade) : leurs objets sont à retirer du stockage.
        let cles: Vec<String> = sqlx::query_scalar(
            "SELECT object_key FROM ent_accueil_ppms_fichier WHERE etablissement_id = $1 AND element_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for cle in &cles {
            crate::objets::marquer_objet_supprime(&mut *tx, etab, cle).await?;
        }
        let n = sqlx::query("DELETE FROM ent_accueil_ppms WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        for cle in &cles {
            if let Err(e) = self.objet_supprimer(cle).await {
                tracing::warn!(erreur = %e, "plan PPMS non retiré du stockage");
            }
        }
        Ok(n > 0)
    }
}
