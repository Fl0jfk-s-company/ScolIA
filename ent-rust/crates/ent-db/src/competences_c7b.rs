//! Socle 22 (compétences), lot C7b : éléments adaptés d'un dispositif (`22_COMPETENCES.md` §12.3 ; CMP-110, CMP-136, CMP-258).
//! Migration 2452.
//!
//! Le **coordonnateur d'un dispositif ouvert** (ULIS, SEGPA, UPE2A), ou la gestion des référentiels, crée dans un **brouillon**
//! un élément adapté rattaché à un élément ordinaire : même composante du socle, même parent, mêmes niveaux. Le libellé
//! famille, à défaut, est celui de l'élément ordinaire : le mot « adapté » n'est jamais imprimé à un tiers. Le coordonnateur
//! **positionne** ensuite les élèves de son dispositif sur ces éléments adaptés (voir `competences_c2`), jamais sur un autre
//! élément ni sur un élève qui n'est pas dans son dispositif. Le lien suit l'élément dans la version suivante.

use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::competences_c1::{
    c1_exiger_brouillon, c1_famille, c1_version_de_element, code_valide, LIBELLE_ELEMENT_MAX,
};
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ELEMENT_ADAPTE_CREE: &str = "competences.element_adapte_cree";
}

#[derive(Debug, Clone, Deserialize)]
pub struct AdapterElement {
    pub code: String,
    pub libelle_officiel: String,
    /// À défaut : le libellé famille de l'élément ordinaire (jamais le mot « adapté »).
    #[serde(default)]
    pub libelle_famille: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElementAdapteVue {
    pub id: Uuid,
    pub ordinaire_element_id: Uuid,
    pub code: String,
    pub libelle_officiel: String,
    pub libelle_famille: Option<String>,
    pub composante: Option<String>,
}

/// L'acteur est coordonnateur d'un dispositif ouvert, de n'importe quelle nature (agent non fusionné).
pub(crate) async fn est_coordonnateur_dispositif(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_inc_collectif c
                          JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.coordonnateur_agent_id
                          JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                         WHERE c.etablissement_id = $1 AND c.ferme_le IS NULL
                           AND a.fusionne_dans_agent_id IS NULL AND p.user_id = $2)",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// L'acteur coordonne un dispositif ouvert dont l'élève est membre en cours.
pub(crate) async fn coordonne_l_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_inc_collectif c
                          JOIN ent_inc_collectif_eleve m ON m.etablissement_id = c.etablissement_id AND m.collectif_id = c.id
                          JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.coordonnateur_agent_id
                          JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                         WHERE c.etablissement_id = $1 AND c.ferme_le IS NULL AND m.eleve_id = $3 AND m.au IS NULL
                           AND a.fusionne_dans_agent_id IS NULL AND p.user_id = $2)",
    )
    .bind(etab)
    .bind(user)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Crée, dans un brouillon, l'élément adapté d'un élément ordinaire (CMP-110, CMP-258).
    pub async fn competences_element_adapter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ordinaire_id: Uuid,
        cmd: AdapterElement,
    ) -> Result<ElementAdapteVue, EntDbError> {
        let code = cmd.code.trim().to_string();
        let officiel = cmd.libelle_officiel.trim().to_string();
        let famille = c1_famille(&cmd.libelle_famille)?;
        if !code_valide(&code) || !texte_ligne(&officiel, 1, LIBELLE_ELEMENT_MAX) {
            return Err(refus(
                RefusMetier::Invalide,
                "code ou libellé d'élément invalide",
            ));
        }
        let gestion = self
            .a_action_etablissement(etab, acteur, role, Action::CompetencesReferentielsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !gestion {
            let staff = ent_auth::Role::parse(role).is_some_and(|r| r.is_staff());
            if !staff || !est_coordonnateur_dispositif(&mut tx, etab, acteur).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        let version = c1_version_de_element(&mut tx, etab, ordinaire_id).await?;
        c1_exiger_brouillon(&mut tx, etab, version).await?;
        let (parent, nature, composante, ordre, adapte, retire, famille_ord): (Option<Uuid>, String, Option<Uuid>, i32, bool, bool, Option<String>) = sqlx::query_as(
            "SELECT parent_id, nature, composante_id, ordre, adapte, retire_le IS NOT NULL, libelle_famille
               FROM cmp_element WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ordinaire_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if nature == "bloc" || adapte || retire {
            return Err(refus(
                RefusMetier::Invalide,
                "un élément adapté se rattache à un élément ordinaire positionnable et non retiré",
            ));
        }
        let doublon: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_element WHERE etablissement_id = $1 AND version_id = $2 AND code = $3")
            .bind(etab)
            .bind(version)
            .bind(&code)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if doublon.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "un élément porte déjà ce code dans cette version",
            ));
        }
        let id = Uuid::new_v4();
        let famille = famille.or(famille_ord);
        sqlx::query(
            "INSERT INTO cmp_element (id, etablissement_id, version_id, parent_id, nature, code, libelle_officiel, libelle_famille, composante_id, adapte, ordre)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, true, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(version)
        .bind(parent)
        .bind(&nature)
        .bind(&code)
        .bind(&officiel)
        .bind(famille.as_deref())
        .bind(composante)
        .bind(ordre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO cmp_element_niveau (etablissement_id, element_id, niveau_id)
             SELECT etablissement_id, $3, niveau_id FROM cmp_element_niveau WHERE etablissement_id = $1 AND element_id = $2",
        )
        .bind(etab)
        .bind(ordinaire_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO cmp_element_adapte_de (etablissement_id, element_id, ordinaire_element_id, cree_par) VALUES ($1, $2, $3, $4)")
            .bind(etab)
            .bind(id)
            .bind(ordinaire_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // L'échelle propre de l'élément ordinaire (CECRL, LSL, acquis) suit l'élément adapté.
        sqlx::query(
            "INSERT INTO cmp_element_echelle (etablissement_id, element_id, echelle_code, defini_par)
             SELECT etablissement_id, $3, echelle_code, defini_par FROM cmp_element_echelle WHERE etablissement_id = $1 AND element_id = $2",
        )
        .bind(etab)
        .bind(ordinaire_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        (*tx)
            .publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::ELEMENT_ADAPTE_CREE.to_string(),
                aggregate: AggregateKind::Competence,
                aggregate_id: id,
                eleve_id: None,
                payload: serde_json::json!({ "id": id }),
                actor_user_id: Some(acteur.to_string()),
            })
            .await?;
        let comp: Option<String> = match composante {
            Some(c) => sqlx::query_scalar("SELECT code FROM ref_cmp_composante WHERE id = $1")
                .bind(c)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
            None => None,
        };
        tx.commit().await.map_err(db)?;
        Ok(ElementAdapteVue {
            id,
            ordinaire_element_id: ordinaire_id,
            code,
            libelle_officiel: officiel,
            libelle_famille: famille,
            composante: comp,
        })
    }
}
