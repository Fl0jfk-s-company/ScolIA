//! Socle 24, F9 (FAC-239) : dossier de pièces d'une période, pour le cabinet ou le contrôleur. Une archive des PDF
//! conservés des pièces émises et leur index avec empreintes.

use chrono::NaiveDate;
use ent_auth::Action;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{db, invalide};
use crate::service::{EntDbError, PgEnt};

const PIECES_MAX: usize = 1000;

fn cellule(s: &str) -> String {
    s.replace(['"', ';', '\n', '\r'], " ")
        .trim_start_matches(['=', '+', '-', '@', '\t', ' '])
        .to_string()
}

impl PgEnt {
    pub async fn dossier_pieces_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        if du > au {
            return Err(invalide("la période commence après sa fin"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let pieces: Vec<(Uuid, String, String, NaiveDate, Option<String>, i64)> = sqlx::query_as(
            "SELECT f.id, f.numero, f.type_piece, (f.emise_at AT TIME ZONE 'Europe/Paris')::date, fo.libelle, f.total_centimes
               FROM ent_fac_facture f
               LEFT JOIN ent_foyer fo ON fo.etablissement_id = f.etablissement_id AND fo.id = f.foyer_id
              WHERE f.etablissement_id = $1 AND f.emise_at IS NOT NULL
                AND (f.emise_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3
              ORDER BY f.emise_at, f.numero LIMIT $4",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(PIECES_MAX as i64 + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if pieces.is_empty() {
            return Err(invalide("aucune pièce émise sur cette période"));
        }
        if pieces.len() > PIECES_MAX {
            return Err(invalide("plus de 1 000 pièces : choisissez une période plus courte"));
        }
        let mut index = String::from("Numéro;Type;Date;Compte;Total;Empreinte SHA-256\n");
        let mut entrees = Vec::with_capacity(pieces.len() + 1);
        for (id, numero, type_piece, date, compte, total) in &pieces {
            let Some(f) = self.facturation.get_facture(etab, *id).await? else {
                continue;
            };
            let lignes = self.facturation.list_lignes(etab, *id).await?;
            let pdf = self.pdf_facture_original(&f, &lignes).await?;
            let nom: String = numero
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
                .collect();
            let signe = if *total < 0 { "-" } else { "" };
            index.push_str(&format!(
                "{};{type_piece};{};{};{signe}{},{:02};{:x}\n",
                cellule(numero),
                date.format("%d/%m/%Y"),
                cellule(compte.as_deref().unwrap_or("")),
                total.unsigned_abs() / 100,
                total.unsigned_abs() % 100,
                Sha256::digest(&pdf)
            ));
            entrees.push((format!("{nom}.pdf"), pdf));
        }
        entrees.push(("index.csv".to_string(), format!("\u{feff}{index}").into_bytes()));
        let archive = ent_object::zip::ecrire(&entrees)
            .ok_or_else(|| invalide("archive trop volumineuse : choisissez une période plus courte"))?;
        let mut tx = self.fin_tx(etab).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "dossier.exporter", "dossier").detail(&format!(
                "{} pièces du {} au {}",
                entrees.len() - 1,
                du.format("%d/%m/%Y"),
                au.format("%d/%m/%Y")
            )),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(archive)
    }
}
