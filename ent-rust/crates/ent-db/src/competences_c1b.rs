//! Socle 22, lot C1 (suite) : correspondance entre deux versions d'un référentiel (CMP-114). L'import par collage
//! (CMP-105) se fait à l'écran des versions. Droit : `competences.referentiels_gerer`.

use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::competences_c1::c1_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const ELEMENTS_MAX: usize = 2000;

#[derive(Debug, Clone, Serialize)]
pub struct ElementRef {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Correspondance {
    pub ancien: ElementRef,
    /// Proposition calculée (même code, sinon même libellé) : jamais enregistrée d'office.
    pub propose: Option<Uuid>,
    pub retenu: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CorrespondanceVue {
    pub depuis_version_id: Uuid,
    pub lignes: Vec<Correspondance>,
    pub nouveaux: Vec<ElementRef>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Paire {
    pub ancien: Uuid,
    pub nouveau: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoserCorrespondance {
    pub paires: Vec<Paire>,
}

fn comparable(t: &str) -> String {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" ")
}

impl PgEnt {
    /// CMP-114 : les éléments de la version précédente face à ceux de `version_id`, avec les propositions.
    pub async fn competences_correspondance_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, version_id: Uuid) -> Result<CorrespondanceVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let depuis = version_precedente(&mut tx, etab, version_id).await?;
        let anciens = elements(&mut tx, etab, depuis).await?;
        let nouveaux = elements(&mut tx, etab, version_id).await?;
        let retenus: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT c.ancien_element_id, c.nouveau_element_id FROM cmp_correspondance c
               JOIN cmp_element n ON n.etablissement_id = c.etablissement_id AND n.id = c.nouveau_element_id
              WHERE c.etablissement_id = $1 AND n.version_id = $2",
        )
        .bind(etab)
        .bind(version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lignes = anciens
            .into_iter()
            .map(|a| {
                let propose = nouveaux
                    .iter()
                    .find(|n| n.code == a.code && comparable(&n.libelle) == comparable(&a.libelle))
                    .or_else(|| nouveaux.iter().find(|n| comparable(&n.libelle) == comparable(&a.libelle)))
                    .or_else(|| nouveaux.iter().find(|n| n.code == a.code))
                    .map(|n| n.id);
                let retenu = retenus.iter().find(|r| r.0 == a.id).map(|r| r.1);
                Correspondance { ancien: a, propose, retenu }
            })
            .collect();
        Ok(CorrespondanceVue { depuis_version_id: depuis, lignes, nouveaux })
    }

    /// Enregistre les paires validées : elles remplacent celles déjà posées vers cette version.
    pub async fn competences_correspondance_poser_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, version_id: Uuid, cmd: PoserCorrespondance) -> Result<u32, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesReferentielsGerer).await?;
        if cmd.paires.len() > ELEMENTS_MAX {
            return Err(refus(RefusMetier::Invalide, "trop de paires"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let depuis = version_precedente(&mut tx, etab, version_id).await?;
        let anciens: Vec<Uuid> = elements(&mut tx, etab, depuis).await?.into_iter().map(|e| e.id).collect();
        let nouveaux: Vec<Uuid> = elements(&mut tx, etab, version_id).await?.into_iter().map(|e| e.id).collect();
        if cmd.paires.iter().any(|p| !anciens.contains(&p.ancien) || !nouveaux.contains(&p.nouveau)) {
            return Err(introuvable());
        }
        sqlx::query("DELETE FROM cmp_correspondance WHERE etablissement_id = $1 AND nouveau_element_id = ANY($2)")
            .bind(etab)
            .bind(&nouveaux)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut n = 0u32;
        for p in &cmd.paires {
            n += sqlx::query(
                "INSERT INTO cmp_correspondance (etablissement_id, ancien_element_id, nouveau_element_id, cree_par)
                 VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(p.ancien)
            .bind(p.nouveau)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected() as u32;
        }
        c1_evenement(&mut tx, etab, "competences.correspondance_etablie", version_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

/// La version du même référentiel qui précède `version_id` (la plus récente des autres, publiées ou retirées).
async fn version_precedente(conn: &mut sqlx::PgConnection, etab: Uuid, version_id: Uuid) -> Result<Uuid, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT a.id FROM cmp_referentiel_version v
           JOIN cmp_referentiel_version a ON a.etablissement_id = v.etablissement_id AND a.referentiel_id = v.referentiel_id
                AND a.numero < v.numero AND a.etat <> 'brouillon'
          WHERE v.etablissement_id = $1 AND v.id = $2 ORDER BY a.numero DESC LIMIT 1",
    )
    .bind(etab)
    .bind(version_id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(|x| x.0).ok_or_else(|| refus(RefusMetier::Conflit, "ce référentiel n'a pas de version précédente"))
}

async fn elements(conn: &mut sqlx::PgConnection, etab: Uuid, version: Uuid) -> Result<Vec<ElementRef>, EntDbError> {
    let l: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, code, libelle_officiel FROM cmp_element
          WHERE etablissement_id = $1 AND version_id = $2 AND retire_le IS NULL ORDER BY ordre, code",
    )
    .bind(etab)
    .bind(version)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|(id, code, libelle)| ElementRef { id, code, libelle }).collect())
}
