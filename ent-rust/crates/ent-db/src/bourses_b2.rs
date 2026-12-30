//! Socle 26 (bourses), lot B2 : pièces justificatives d'un dossier (`docs/socles/26_BOURSES.md` §6). Migration 2612.
//!
//! La pièce est un **lien** vers un document de l'élève (socle 7) : le fichier reste dans le tiroir de l'élève. Droit `bourses.gerer`.
//! Le document doit appartenir au même élève que le dossier. Un document se joint une fois par dossier ; une pièce se retire (geste
//! daté), jamais elle ne s'efface. Les pièces d'un dossier annulé ou refusé ne se modifient plus.

use base64::Engine;
use chrono::{DateTime, Utc};
use domain_eleve::{DeposerDocument, DocConfidentialite, DocTiroir, EleveDocument};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub const NATURES: [&str; 6] = [
    "avis_imposition",
    "justificatif_domicile",
    "attestation_allocations",
    "rib",
    "decision_precedente",
    "autre",
];

pub fn nature_libelle(nature: &str) -> &'static str {
    match nature {
        "avis_imposition" => "Avis d'imposition",
        "justificatif_domicile" => "Justificatif de domicile",
        "attestation_allocations" => "Attestation d'allocations",
        "rib" => "Relevé d'identité bancaire",
        "decision_precedente" => "Décision de l'année précédente",
        _ => "Autre pièce",
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PieceVue {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub document_id: Uuid,
    pub nature: String,
    pub nature_libelle: String,
    pub depose_par: Uuid,
    pub cree_le: DateTime<Utc>,
    pub retiree: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JoindrePiece {
    pub document_id: Uuid,
    pub nature: String,
}

/// Scan déposé directement au dossier de bourse.
#[derive(Debug, Clone, Deserialize)]
pub struct DeposerPiece {
    pub nature: String,
    #[serde(default)]
    pub mime_type: Option<String>,
    pub contenu_base64: String,
}

const SELECT_PIECE: &str =
    "SELECT id, dossier_id, document_id, nature, depose_par, cree_le, retire_le FROM brs_piece";

fn vue(r: &sqlx::postgres::PgRow) -> PieceVue {
    let nature: String = r.get("nature");
    PieceVue {
        id: r.get("id"),
        dossier_id: r.get("dossier_id"),
        document_id: r.get("document_id"),
        nature_libelle: nature_libelle(&nature).to_string(),
        nature,
        depose_par: r.get("depose_par"),
        cree_le: r.get("cree_le"),
        retiree: r.get::<Option<DateTime<Utc>>, _>("retire_le").is_some(),
    }
}

impl PgEnt {
    /// Dépose un scan dans le tiroir administratif de l'élève (accès restreint) et le joint au dossier. Le droit est
    /// `bourses.gerer` : la comptabilité instruit les bourses sans avoir accès au reste des documents de l'élève.
    pub async fn bourses_piece_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        cmd: DeposerPiece,
    ) -> Result<PieceVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !NATURES.contains(&cmd.nature.as_str()) {
            return Err(refus(RefusMetier::Invalide, "nature de pièce inconnue"));
        }
        let octets = base64::engine::general_purpose::STANDARD
            .decode(cmd.contenu_base64.trim())
            .map_err(|_| refus(RefusMetier::Invalide, "fichier illisible"))?;
        if octets.is_empty() {
            return Err(refus(RefusMetier::Invalide, "fichier vide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT eleve_id, statut FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (eleve_id, statut) = d.ok_or_else(introuvable)?;
        if matches!(statut.as_str(), "refusee" | "annulee") {
            return Err(refus(
                RefusMetier::Conflit,
                "le dossier est clos : plus de pièce à joindre",
            ));
        }
        let doc = self
            .deposer_document_with_contenu(
                DeposerDocument {
                    etablissement_id: etab,
                    eleve_id,
                    tiroir: DocTiroir::Administratif,
                    titre: format!("Bourse : {}", nature_libelle(&cmd.nature)),
                    code: None,
                    mime_type: cmd.mime_type,
                    storage_key: None,
                    confidentialite: DocConfidentialite::Restreint,
                    actor_user_id: acteur,
                },
                Some(&octets),
            )
            .await?;
        self.bourses_piece_joindre_for_actor(
            etab,
            acteur,
            role,
            dossier,
            JoindrePiece {
                document_id: doc.id,
                nature: cmd.nature,
            },
        )
        .await
    }

    /// Le fichier d'une pièce jointe : lisible par qui gère les bourses, tant qu'elle n'est pas retirée.
    pub async fn bourses_piece_fichier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        piece: Uuid,
    ) -> Result<(EleveDocument, Vec<u8>), EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let document: Option<Uuid> = sqlx::query_scalar(
            "SELECT p.document_id FROM brs_piece p JOIN ent_eleve_document d ON d.etablissement_id = p.etablissement_id AND d.id = p.document_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.retire_le IS NULL AND d.tiroir <> 'sante' AND d.confidentialite <> 'sante'",
        )
            .bind(etab)
            .bind(piece)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let doc = self
            .documents
            .get_document(etab, document.ok_or_else(introuvable)?)
            .await?
            .ok_or_else(introuvable)?;
        self.octets_du_document(role, doc).await
    }

    /// Joint un document de l'élève au dossier.
    pub async fn bourses_piece_joindre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
        cmd: JoindrePiece,
    ) -> Result<PieceVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        if !NATURES.contains(&cmd.nature.as_str()) {
            return Err(refus(RefusMetier::Invalide, "nature de pièce inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query("SELECT eleve_id, statut FROM brs_dossier WHERE etablissement_id = $1 AND id = $2 FOR SHARE")
            .bind(etab)
            .bind(dossier)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (eleve, statut): (Uuid, String) = (d.get("eleve_id"), d.get("statut"));
        if matches!(statut.as_str(), "refusee" | "annulee") {
            return Err(refus(
                RefusMetier::Conflit,
                "le dossier est clos : plus de pièce à joindre",
            ));
        }
        let doc: Option<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_eleve_document
              WHERE etablissement_id = $1 AND id = $2 AND tiroir <> 'sante' AND confidentialite <> 'sante'",
        )
            .bind(etab)
            .bind(cmd.document_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        // Un document de santé ne passe jamais par la bourse. Un document d'un autre élève ou d'un autre établissement n'est pas révélé : même réponse qu'un document absent.
        if doc.map(|x| x.0) != Some(eleve) {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO brs_piece (id, etablissement_id, dossier_id, eleve_id, document_id, nature, depose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, dossier_id, document_id) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(dossier)
        .bind(eleve)
        .bind(cmd.document_id)
        .bind(&cmd.nature)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "ce document est déjà joint à ce dossier",
            ));
        }
        let row = sqlx::query(&format!(
            "{SELECT_PIECE} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(&row))
    }

    /// Retire une pièce (geste daté, idempotent refusé : une pièce retirée ne change plus).
    pub async fn bourses_piece_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        piece: Uuid,
    ) -> Result<PieceVue, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = sqlx::query("SELECT retire_le, dossier_id FROM brs_piece WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(piece)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if cur.get::<Option<DateTime<Utc>>, _>("retire_le").is_some() {
            return Err(refus(RefusMetier::Conflit, "cette pièce est déjà retirée"));
        }
        let dossier: Uuid = cur.get("dossier_id");
        let statut: String = sqlx::query_scalar(
            "SELECT statut FROM brs_dossier WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if matches!(statut.as_str(), "refusee" | "annulee") {
            return Err(refus(
                RefusMetier::Conflit,
                "le dossier est clos : ses pièces ne changent plus",
            ));
        }
        sqlx::query("UPDATE brs_piece SET retire_par = $3, retire_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(piece)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let row = sqlx::query(&format!(
            "{SELECT_PIECE} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(piece)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(&row))
    }

    /// Pièces d'un dossier, retirées comprises (traçabilité), plus anciennes d'abord.
    pub async fn bourses_pieces_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<PieceVue>, EntDbError> {
        self.b0_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM brs_dossier WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(dossier)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if existe.is_none() {
            return Err(introuvable());
        }
        let rows = sqlx::query(&format!("{SELECT_PIECE} WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY cree_le, id LIMIT 200"))
            .bind(etab)
            .bind(dossier)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(vue).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_nature_a_un_libelle_propre() {
        for n in NATURES {
            assert!(!nature_libelle(n).is_empty());
        }
        assert_eq!(nature_libelle("inconnue"), "Autre pièce");
        assert_ne!(nature_libelle("rib"), nature_libelle("autre"));
    }
}
