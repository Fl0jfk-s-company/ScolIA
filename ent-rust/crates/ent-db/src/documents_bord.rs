//! Socle 7, DCT-126 : le tableau de bord des documents. Chacun n'y voit que les blocs qui relèvent de ses droits
//! d'établissement ; il ne rend que des nombres (aucun nom, aucune nature de pièce).

use ent_auth::{Action, Role};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents_coffre::jour_etab;
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Un bloc non nul du tableau de bord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneBord {
    pub code: &'static str,
    pub nombre: i64,
}

async fn compter(
    conn: &mut PgConnection,
    sql: &str,
    etab: Uuid,
    jour: chrono::NaiveDate,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(sql)
        .bind(etab)
        .bind(jour)
        .fetch_one(conn)
        .await
        .map_err(db)
}

impl PgEnt {
    pub async fn documents_bord_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<LigneBord>, EntDbError> {
        if !Role::parse(a.role).ok_or(EntDbError::Forbidden)?.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        let droit =
            |action| self.a_action_etablissement(a.etablissement_id, a.user_id, a.role, action);
        let controle = droit(Action::DocumentsPiecesControler).await?;
        let demande = controle || droit(Action::DocumentsPiecesDemander).await?;
        let signatures = droit(Action::DocumentsSignaturesGerer).await?;
        let identite = droit(Action::DocumentsModelesParametrer).await?;
        if !(demande || signatures || identite) {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        let mut blocs: Vec<(&'static str, i64)> = Vec::new();
        // La file de contrôle tient déjà compte de la sensibilité de chaque pièce.
        if controle {
            blocs.push((
                "pieces_a_controler",
                self.pieces_a_controler_for_actor(a, 500).await?.len() as i64,
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        if controle {
            blocs.push((
                "pieces_en_analyse",
                compter(
                    &mut tx,
                    "SELECT count(*) FROM ent_doc_piece WHERE etablissement_id = $1 AND etat = 'en_quarantaine'
                        AND deposee_le < $2::date + 1",
                    etab,
                    jour,
                )
                .await?,
            ));
            blocs.push((
                "pieces_ecartees",
                compter(
                    &mut tx,
                    "SELECT count(*) FROM ent_doc_piece WHERE etablissement_id = $1 AND etat IN ('infectee', 'rejetee')
                        AND deposee_le >= $2::date - 30",
                    etab,
                    jour,
                )
                .await?,
            ));
        }
        if demande {
            blocs.push((
                "demandes_en_retard",
                compter(
                    &mut tx,
                    "SELECT count(*) FROM ent_doc_piece_demande
                      WHERE etablissement_id = $1 AND etat = 'ouverte' AND echeance < $2",
                    etab,
                    jour,
                )
                .await?,
            ));
        }
        if signatures {
            blocs.push((
                "signatures_bientot",
                compter(
                    &mut tx,
                    "SELECT count(*) FROM ent_doc_circuit
                      WHERE etablissement_id = $1 AND etat = 'ouvert' AND echeance <= $2::date + 7",
                    etab,
                    jour,
                )
                .await?,
            ));
            blocs.push((
                "signatures_sans_suite",
                compter(
                    &mut tx,
                    "SELECT count(*) FROM ent_doc_circuit
                      WHERE etablissement_id = $1 AND etat IN ('refuse', 'expire') AND clos_le >= $2::date - 30",
                    etab,
                    jour,
                )
                .await?,
            ));
        }
        if identite {
            // Il faut, sur l'entité « établissement » : une adresse et un numéro UAI.
            let complete = compter(
                &mut tx,
                "SELECT count(*) FROM ent_doc_entite e
                  WHERE e.etablissement_id = $1 AND e.type = 'etablissement' AND $2::date IS NOT NULL
                    AND coalesce(btrim(e.adresse), '') <> ''
                    AND EXISTS (SELECT 1 FROM ent_doc_entite_identifiant i
                                 WHERE i.etablissement_id = e.etablissement_id AND i.entite_id = e.id AND i.type = 'uai')",
                etab,
                jour,
            )
            .await?;
            blocs.push(("identite_incomplete", i64::from(complete == 0)));
        }
        tx.commit().await.map_err(db)?;
        Ok(blocs
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(code, nombre)| LigneBord { code, nombre })
            .collect())
    }
}
