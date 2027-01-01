//! Socle 46, lot DEM4 : éco-délégués, délégués d'internat et ambassadeurs (désignation libre, IVD-174 et IVD-302), et
//! enchaînement des élections de l'année (IVD-289).

use chrono::NaiveDate;
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const NATURES_REFERENT: [&str; 3] = ["eco_delegue", "delegue_internat", "ambassadeur"];

#[derive(Debug, Clone, PartialEq, serde::Serialize, sqlx::FromRow)]
pub struct Referent {
    pub id: Uuid,
    pub nature: String,
    pub nom: String,
    pub classe: Option<String>,
    pub designe_le: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Referents {
    pub liste: Vec<Referent>,
    /// Classes avec des élèves et sans éco-délégué (au moins un par classe).
    pub classes_sans_eco_delegue: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct EtapeElection {
    pub libelle: String,
    pub fait: bool,
    pub detail: String,
}

async fn annee_courante(conn: &mut PgConnection, etab: Uuid, jour: NaiveDate) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar("SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin ORDER BY courante DESC, date_debut DESC LIMIT 1")
        .bind(etab)
        .bind(jour)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("aucune année scolaire en cours"))
}

impl PgEnt {
    async fn referent_lecture(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, Action::InstancesLire).await?
            || self.a_action_etablissement(etab, acteur, role, Action::ElectionsOrganiser).await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn referent_designer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, nature: &str, eleve_id: Uuid) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        if !NATURES_REFERENT.contains(&nature) {
            return Err(refus("rôle inconnu"));
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_courante(&mut tx, etab, jour).await?;
        let classe: Uuid = sqlx::query_scalar(
            "SELECT a.classe_id FROM ent_affectation a JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id \
              WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND c.annee_id = $3 AND a.date_debut <= $4 \
                AND (a.date_fin IS NULL OR a.date_fin >= $4) LIMIT 1",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(annee)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("cet élève n'est dans aucune classe de l'année"))?;
        let n = sqlx::query(
            "INSERT INTO ent_referent_eleve (id, etablissement_id, annee_id, nature, eleve_id, classe_id, designe_le, designe_par) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(nature)
        .bind(eleve_id)
        .bind(classe)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("cet élève tient déjà ce rôle"));
        }
        tx.commit().await.map_err(db)
    }

    pub async fn referent_retirer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_referent_eleve SET retire_le = $3 WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(domain_eleve::horloge::jour_paris())
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(refus("désignation introuvable"));
        }
        tx.commit().await.map_err(db)
    }

    pub async fn referents_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Referents, EntDbError> {
        self.referent_lecture(etab, acteur, role).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_courante(&mut tx, etab, jour).await?;
        let liste = sqlx::query_as(
            "SELECT r.id, r.nature, btrim(e.nom || ' ' || COALESCE(e.prenom, '')) AS nom, c.libelle AS classe, r.designe_le \
               FROM ent_referent_eleve r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id \
               LEFT JOIN ent_classe c ON c.etablissement_id = r.etablissement_id AND c.id = r.classe_id \
              WHERE r.etablissement_id = $1 AND r.annee_id = $2 AND r.retire_le IS NULL ORDER BY r.nature, c.libelle, e.nom",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let classes_sans_eco_delegue: Vec<String> = sqlx::query_scalar(
            "SELECT c.libelle FROM ent_classe c WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.archivee_le IS NULL \
                AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id \
                              AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)) \
                AND NOT EXISTS (SELECT 1 FROM ent_referent_eleve r WHERE r.etablissement_id = c.etablissement_id AND r.classe_id = c.id \
                                  AND r.nature = 'eco_delegue' AND r.retire_le IS NULL) ORDER BY c.libelle",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(Referents { liste, classes_sans_eco_delegue })
    }

    /// Ce qui doit précéder quoi : délégués de classe, puis assemblée des délégués, puis élèves au conseil d'administration,
    /// au conseil de discipline et au conseil de la vie lycéenne. Une instance absente de l'établissement n'est pas listée.
    pub async fn elections_enchainement_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<EtapeElection>, EntDbError> {
        self.referent_lecture(etab, acteur, role).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_courante(&mut tx, etab, jour).await?;
        let mut etapes = Vec::new();
        let (classes, proclamees): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_classe c WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.archivee_le IS NULL \
                       AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id \
                                     AND (a.date_fin IS NULL OR a.date_fin >= $3))), \
                    (SELECT count(DISTINCT s.classe_id) FROM ent_scrutin s JOIN ent_instance i ON i.etablissement_id = s.etablissement_id AND i.id = s.instance_id \
                      WHERE s.etablissement_id = $1 AND i.annee_id = $2 AND s.etat = 'proclame')",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        etapes.push(EtapeElection {
            libelle: "Délégués de classe".into(),
            fait: classes > 0 && proclamees >= classes,
            detail: format!("{proclamees} classe(s) sur {classes} ont proclamé leurs délégués"),
        });
        let instances: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT rt.code, i.libelle, (SELECT count(*) FROM ent_instance_siege sg JOIN ent_mandat m ON m.etablissement_id = sg.etablissement_id AND m.siege_id = sg.id \
                     WHERE sg.etablissement_id = i.etablissement_id AND sg.instance_id = i.id AND m.du <= $3 \
                       AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR $3 < COALESCE(m.clos_le, m.au_prevu))) \
               FROM ent_instance i JOIN ref_instance_type rt ON rt.id = i.type_id \
              WHERE i.etablissement_id = $1 AND i.annee_id = $2 AND rt.code IN ('ag_delegues', 'ca', 'conseil_discipline', 'cvl') \
              ORDER BY array_position(ARRAY['ag_delegues', 'ca', 'conseil_discipline', 'cvl'], rt.code)",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (code, libelle, mandats) in instances {
            let precedent_fait = etapes[0].fait;
            let attente = if precedent_fait { "" } else { " (après les délégués de classe)" };
            etapes.push(EtapeElection {
                libelle: match code.as_str() {
                    "ca" => "Membres du conseil d'administration".into(),
                    _ => libelle,
                },
                fait: mandats > 0,
                detail: format!("{mandats} mandat(s) en cours{}", if mandats > 0 { "" } else { attente }),
            });
        }
        Ok(etapes)
    }
}
