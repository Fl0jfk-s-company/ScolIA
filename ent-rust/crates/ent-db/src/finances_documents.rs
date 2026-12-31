//! Socle 24, lot F5 (R-F16) : le PDF d'une pièce émise est rendu une fois, gardé avec son empreinte, et toute
//! relecture sert ce même document. Il ne porte ni « encaissé » ni « reste à payer » : la situation se lit à l'écran.

use domain_eleve::{Facture, FactureLigne, FactureStatut};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::finances::db;
use crate::service::{EntDbError, PgEnt};

/// Note qui émet la pièce, au moment où elle est émise.
pub(crate) async fn figer_emetteur_tx(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    facture: Uuid,
) -> Result<(), EntDbError> {
    let nom = crate::voyages_prestataires_repo::nom_etablissement(conn, etab).await?;
    let (coordonnees, pied) = crate::documents_habillage::coordonnees_emetteur_tx(conn, etab).await?;
    sqlx::query(
        "INSERT INTO ent_fin_emetteur_piece (facture_id, etablissement_id, nom, coordonnees, mentions_pied, siren)
         VALUES ($1, $2, $3, $4, $5, COALESCE((SELECT siren FROM ent_fin_entite_facturation WHERE etablissement_id = $2),
                 (SELECT siren FROM ent_cg_entite WHERE etablissement_id = $2)))
         ON CONFLICT (facture_id) DO NOTHING",
    )
    .bind(facture)
    .bind(etab)
    .bind(nom)
    .bind(coordonnees.join("\n"))
    .bind(pied)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// PDF d'une pièce émise. L'appelant a déjà vérifié le droit de lire la facture.
    pub async fn pdf_facture_original(
        &self,
        facture: &Facture,
        lignes: &[FactureLigne],
    ) -> Result<Vec<u8>, EntDbError> {
        let etab = facture.etablissement_id;
        let mut mentions = self.mentions_facture(etab, facture.id).await?;
        let mut tx = self.fin_tx(etab).await?;
        let garde: Option<(Vec<u8>, Option<String>)> = sqlx::query_as(
            "SELECT contenu, adresse FROM ent_fin_document WHERE etablissement_id = $1 AND facture_id = $2",
        )
        .bind(etab)
        .bind(facture.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        mentions.original = true;
        mentions.avoirs_imputes_centimes = 0;
        if let Some((contenu, adresse)) = &garde {
            // Une adresse devenue privée (nouveau payeur, adresse protégée) ne ressort pas d'un vieux document.
            if adresse.is_none() || *adresse == mentions.adresse {
                return Ok(contenu.clone());
            }
            mentions.adresse = None;
        }
        // La situation de paiement n'entre pas dans le document : il ne dépend que de ce qui a été émis.
        let mut emise = facture.clone();
        emise.statut = FactureStatut::Emise;
        let mut habillage = self.habillage_finances(etab).await?;
        let mut tx = self.fin_tx(etab).await?;
        let emetteur: Option<(String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT nom, coordonnees, mentions_pied, siren FROM ent_fin_emetteur_piece
              WHERE etablissement_id = $1 AND facture_id = $2",
        )
        .bind(etab)
        .bind(facture.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // L'allure (logo, couleur) suit les réglages du jour ; qui émet, celui de l'émission.
        if let Some((nom, coordonnees, pied, siren)) = emetteur {
            habillage.etablissement = nom;
            habillage.coordonnees = coordonnees.lines().map(str::to_string).collect();
            habillage.mentions_pied = pied;
            mentions.siren = siren;
        }
        let contenu = domain_eleve::render_facture_pdf(&habillage, &emise, lignes, 0, &mentions);
        if garde.is_some() {
            return Ok(contenu);
        }
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "INSERT INTO ent_fin_document (facture_id, etablissement_id, contenu, empreinte, adresse)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (facture_id) DO NOTHING",
        )
        .bind(facture.id)
        .bind(etab)
        .bind(&contenu)
        .bind(format!("{:x}", Sha256::digest(&contenu)))
        .bind(&mentions.adresse)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Deux premières lectures simultanées : tout le monde sert celle qui est conservée.
        let (conserve,): (Vec<u8>,) = sqlx::query_as(
            "SELECT contenu FROM ent_fin_document WHERE etablissement_id = $1 AND facture_id = $2",
        )
        .bind(etab)
        .bind(facture.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(conserve)
    }

    /// Passe quotidienne : les pièces émises qui n'ont pas encore leur document (au plus 200 par passage).
    pub async fn figer_documents_manquants(&self, etab: Uuid) -> Result<i64, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT f.id FROM ent_fac_facture f
              WHERE f.etablissement_id = $1 AND f.emise_at IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM ent_fin_document d WHERE d.facture_id = f.id)
              ORDER BY f.emise_at DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut n = 0;
        for id in ids {
            let Some(f) = self.facturation.get_facture(etab, id).await? else {
                continue;
            };
            let lignes = self.facturation.list_lignes(etab, id).await?;
            self.pdf_facture_original(&f, &lignes).await?;
            n += 1;
        }
        Ok(n)
    }
}
