//! Socle 47 (pilotage), lot PI5 (première tranche) : commentaires de contexte sur une période et export agrégé tracé. Les chiffres exportés
//! sortent de la porte unique `pilotage_valeur` : droits, seuil et masquage sont les mêmes qu'à l'écran, une cellule masquée ne porte aucun
//! nombre dans le fichier. Le journal des exports ne garde jamais les valeurs.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::csv_travail::cellule_csv;
use domain_eleve::pilotage::Diffusion;
use domain_eleve::DomainError;
use ent_auth::Action;
use std::collections::HashMap;
use uuid::Uuid;

const TEXTE_MAX: usize = 1000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct Commentaire {
    pub id: Uuid,
    pub indicateur_code: Option<String>,
    pub texte: String,
    pub auteur: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct ExportTrace {
    pub indicateur_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub auteur: String,
    pub cree_le: DateTime<Utc>,
    pub destinataire: Option<String>,
}

/// Nom affiché d'un auteur, à joindre sur `x.user_id`.
pub(crate) const NOM_AUTEUR: &str = "COALESCE((SELECT NULLIF(trim(concat_ws(' ', p.prenom, p.nom)), '') FROM ent_personne p \
    WHERE p.etablissement_id = x.etablissement_id AND p.user_id = x.user_id LIMIT 1), 'Agent')";

impl PgEnt {
    async fn pi5_exiger(&self, etab: Uuid, acteur: Uuid, role: &str, action: Action) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Commente une période, éventuellement pour un indicateur précis (que l'auteur doit pouvoir lire).
    pub async fn pilotage_commenter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        periode: Uuid,
        indicateur: Option<&str>,
        texte: &str,
    ) -> Result<Uuid, EntDbError> {
        self.pi5_exiger(etab, acteur, role, Action::PilotageCommenter).await?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > TEXTE_MAX {
            return Err(refus("un commentaire de 1 000 caractères au plus est requis"));
        }
        if let Some(code) = indicateur {
            if !self.pilotage_catalogue(etab, acteur, role).await?.iter().any(|i| i.code == code) {
                return Err(introuvable());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO pil_commentaire (id, etablissement_id, periode_id, indicateur_code, texte, auteur_user_id) \
             SELECT $1, $2, p.id, $4, $5, $6 FROM pil_periode p WHERE p.etablissement_id = $2 AND p.id = $3",
        )
        .bind(id)
        .bind(etab)
        .bind(periode)
        .bind(indicateur)
        .bind(texte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Commentaires d'une période. Ceux d'un indicateur que le lecteur ne voit pas ne sortent pas.
    pub async fn pilotage_commentaires(&self, etab: Uuid, acteur: Uuid, role: &str, periode: Uuid) -> Result<Vec<Commentaire>, EntDbError> {
        let visibles = self.pilotage_catalogue(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<Commentaire> = sqlx::query_as(&format!(
            "SELECT x.id, x.indicateur_code, x.texte, {NOM_AUTEUR} AS auteur, x.cree_le \
               FROM (SELECT *, auteur_user_id AS user_id FROM pil_commentaire) x \
              WHERE x.etablissement_id = $1 AND x.periode_id = $2 AND x.retire_le IS NULL ORDER BY x.cree_le"
        ))
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .filter(|c| c.indicateur_code.as_ref().is_none_or(|code| visibles.iter().any(|i| &i.code == code)))
            .collect())
    }

    /// Retire un commentaire (il reste en base).
    pub async fn pilotage_commentaire_retirer(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(), EntDbError> {
        self.pi5_exiger(etab, acteur, role, Action::PilotageCommenter).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE pil_commentaire SET retire_le = now(), retire_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Fichier CSV d'un indicateur sur une période, et trace de l'export. Droit `pilotage.exporter`, en plus de ceux de lecture.
    pub async fn pilotage_exporter(&self, etab: Uuid, acteur: Uuid, role: &str, code: &str, periode: Uuid, destinataire: Option<Uuid>) -> Result<String, EntDbError> {
        self.pi5_exiger(etab, acteur, role, Action::PilotageExporter).await?;
        let valeurs = self.pilotage_valeur(etab, acteur, role, code, periode).await?;
        let libelle = self
            .pilotage_catalogue(etab, acteur, role)
            .await?
            .into_iter()
            .find(|i| i.code == code)
            .map(|i| i.libelle)
            .ok_or_else(introuvable)?;
        let ids: Vec<Uuid> = valeurs.iter().filter_map(|v| v.modalite_1).collect();
        let noms: HashMap<Uuid, String> = self.pilotage_modalites_libelles(etab, acteur, role, &ids).await?.into_iter().collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (debut, fin): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT debut, fin FROM pil_periode WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(periode)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let mut csv = String::from("indicateur;début;fin;cellule;valeur;taux;calculé le\n");
        let nombre = |x: f64| format!("{x}").replace('.', ",");
        for v in &valeurs {
            let publiable = v.diffusion == Diffusion::Publiable;
            let cellule = v.modalite_1.and_then(|m| noms.get(&m).cloned()).unwrap_or_else(|| "Établissement".into());
            let valeur = match v.numerateur {
                Some(n) if publiable => nombre(n),
                _ => "non diffusé".into(),
            };
            let taux = v.taux.as_ref().filter(|_| publiable).map(|t| t.texte()).unwrap_or_default();
            let ligne = [
                cellule_csv(&libelle),
                debut.format("%d/%m/%Y").to_string(),
                fin.format("%d/%m/%Y").to_string(),
                cellule_csv(&cellule),
                cellule_csv(&valeur),
                cellule_csv(&taux),
                v.calcule_le.format("%d/%m/%Y").to_string(),
            ];
            csv.push_str(&ligne.join(";"));
            csv.push('\n');
        }
        if let Some(d) = destinataire {
            let actif: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pil_destinataire WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL)")
                .bind(etab)
                .bind(d)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !actif {
                return Err(refus("ce destinataire n'est pas dans la liste"));
            }
        }
        sqlx::query("INSERT INTO pil_export (id, etablissement_id, user_id, indicateur_code, periode_id, destinataire_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(acteur)
            .bind(code)
            .bind(periode)
            .bind(destinataire)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(csv)
    }

    /// Journal des exports : les siens avec `pilotage.exporter`, ceux de tous avec `pilotage.parametrer`.
    pub async fn pilotage_exports(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<ExportTrace>, EntDbError> {
        let tous = self.a_action_etablissement(etab, acteur, role, Action::PilotageParametrer).await?;
        if !tous {
            self.pi5_exiger(etab, acteur, role, Action::PilotageExporter).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(&format!(
            "SELECT x.indicateur_code, p.debut, p.fin, {NOM_AUTEUR} AS auteur, x.cree_le, \
                    (SELECT d.libelle FROM pil_destinataire d WHERE d.etablissement_id = x.etablissement_id AND d.id = x.destinataire_id) AS destinataire \
               FROM pil_export x JOIN pil_periode p ON p.etablissement_id = x.etablissement_id AND p.id = x.periode_id \
              WHERE x.etablissement_id = $1 AND ($2 OR x.user_id = $3) ORDER BY x.cree_le DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(tous)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }
}
