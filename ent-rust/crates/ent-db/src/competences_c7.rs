//! Socle 22 (compétences), lot C7a : échelles propres à un élément (`22_COMPETENCES.md` §12.1, §12.2) ; le motif interne d'un
//! « non évaluable » (CC-17) vit dans `competences_c2`. Migration 2451.
//!
//! Une langue vivante se positionne sur l'échelle du **CECRL**, une compétence du lycée sur l'échelle du **LSL** (quatre degrés
//! « non maîtrisées → bien maîtrisées »), un référentiel de diplôme souvent sur « acquis / non acquis » : l'échelle d'un
//! élément peut donc différer de celle de l'année du niveau de l'élève. Elle se règle **sur un brouillon** (une version
//! publiée ne change plus, R-C3) et suit l'élément dans les versions suivantes. Sans réglage, l'élément suit l'échelle de
//! l'année (comportement du lot C2). Les niveaux du CECRL n'ont pas d'équivalent de maîtrise : ils n'entrent jamais dans la
//! proposition d'une synthèse de période.

use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::competences_c1::{c1_exiger_brouillon, c1_version_de_element};
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ECHELLE_ELEMENT_DEFINIE: &str = "competences.echelle_element_definie";
}

/// Échelles qu'un élément peut imposer (la maîtrise de l'année reste le défaut, sans réglage).
pub const ECHELLES_ELEMENT: [&str; 3] = ["cecrl", "lsl", "acquis"];

#[derive(Debug, Clone, Serialize)]
pub struct EchelleElement {
    pub element_id: Uuid,
    /// `None` : l'élément suit l'échelle de l'année du niveau de l'élève.
    pub echelle: Option<String>,
}

impl PgEnt {
    /// Impose (ou retire, avec `None`) l'échelle d'un élément d'une version en **brouillon**. Droit : gestion des référentiels.
    pub async fn competences_element_echelle_definir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        element_id: Uuid,
        echelle: Option<String>,
    ) -> Result<EchelleElement, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        if let Some(e) = echelle.as_deref() {
            if !ECHELLES_ELEMENT.contains(&e) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "échelle inconnue (cecrl, lsl ou acquis)",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version = c1_version_de_element(&mut tx, etab, element_id).await?;
        c1_exiger_brouillon(&mut tx, etab, version).await?;
        let (nature, retire): (String, bool) = sqlx::query_as("SELECT nature, retire_le IS NOT NULL FROM cmp_element WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(element_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if nature == "bloc" || retire {
            return Err(refus(
                RefusMetier::Invalide,
                "seul un élément positionnable et non retiré a une échelle propre",
            ));
        }
        match echelle.as_deref() {
            Some(e) => {
                sqlx::query(
                    "INSERT INTO cmp_element_echelle (etablissement_id, element_id, echelle_code, defini_par) VALUES ($1, $2, $3, $4)
                     ON CONFLICT (etablissement_id, element_id) DO UPDATE SET echelle_code = EXCLUDED.echelle_code, defini_par = EXCLUDED.defini_par, modifie_le = now()",
                )
                .bind(etab)
                .bind(element_id)
                .bind(e)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            None => {
                sqlx::query("DELETE FROM cmp_element_echelle WHERE etablissement_id = $1 AND element_id = $2")
                    .bind(etab)
                    .bind(element_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        evenement(&mut tx, etab, element_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(EchelleElement {
            element_id,
            echelle,
        })
    }

    /// Échelle propre d'un élément, pour qui peut lire les référentiels.
    pub async fn competences_element_echelle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        element_id: Uuid,
    ) -> Result<EchelleElement, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        c1_version_de_element(&mut tx, etab, element_id)
            .await
            .map_err(|_| introuvable())?;
        let echelle: Option<String> = sqlx::query_scalar("SELECT echelle_code FROM cmp_element_echelle WHERE etablissement_id = $1 AND element_id = $2")
            .bind(etab)
            .bind(element_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        Ok(EchelleElement {
            element_id,
            echelle,
        })
    }
}

async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    element_id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: types::ECHELLE_ELEMENT_DEFINIE.to_string(),
        aggregate: AggregateKind::Competence,
        aggregate_id: element_id,
        eleve_id: None,
        payload: serde_json::json!({ "id": element_id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}
