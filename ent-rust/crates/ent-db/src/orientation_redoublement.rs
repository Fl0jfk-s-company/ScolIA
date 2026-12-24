//! Le redoublement (D. 331-62) : décidé après un dialogue tracé et l'avis du conseil, avec un dispositif
//! d'accompagnement ; un second redoublement au collège exige l'accord du DASEN. La direction ne peut pas passer outre.

use ent_types::orientation::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Refuse une décision de maintien dont le dossier n'est pas complet.
pub(crate) async fn exiger_dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    fiche: Uuid,
    destination: Uuid,
) -> Result<(), EntDbError> {
    let (maintien, dialogue, avis, dossier, accord, college, deja): (bool, bool, bool, bool, bool, bool, bool) = sqlx::query_as(
        "SELECT
           EXISTS (SELECT 1 FROM orn_destination WHERE etablissement_id = $1 AND id = $3 AND nature = 'maintien'),
           EXISTS (SELECT 1 FROM orn_entretien WHERE etablissement_id = $1 AND fiche_id = $2),
           EXISTS (SELECT 1 FROM orn_avis WHERE etablissement_id = $1 AND fiche_id = $2 AND publie_le IS NOT NULL),
           EXISTS (SELECT 1 FROM orn_redoublement WHERE etablissement_id = $1 AND fiche_id = $2),
           EXISTS (SELECT 1 FROM orn_redoublement WHERE etablissement_id = $1 AND fiche_id = $2 AND document_id IS NOT NULL),
           c.gabarit_code LIKE 'college%'
             OR EXISTS (SELECT 1 FROM ent_niveau n WHERE n.etablissement_id = $1 AND n.id = c.niveau_id
                          AND upper(n.code) IN ('6E','5E','4E','3E','6EME','5EME','4EME','3EME')),
           e.redoublant OR EXISTS (SELECT 1 FROM ent_eleve_inscription i WHERE i.etablissement_id = $1 AND i.eleve_id = e.id AND i.redoublement)
         FROM orn_fiche f
         JOIN orn_campagne c ON c.etablissement_id = f.etablissement_id AND c.id = f.campagne_id
         JOIN ent_eleve e ON e.etablissement_id = f.etablissement_id AND e.id = f.eleve_id
        WHERE f.etablissement_id = $1 AND f.id = $2",
    )
    .bind(etab)
    .bind(fiche)
    .bind(destination)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if !maintien {
        return Ok(());
    }
    if !dialogue {
        return Err(refus("redoublement : tracez d'abord le dialogue avec l'élève et ses responsables (entretien)"));
    }
    if !avis {
        return Err(refus(
            "redoublement : l'avis du conseil de classe doit être publié",
        ));
    }
    if !dossier {
        return Err(refus(
            "redoublement : indiquez le dispositif d'accompagnement",
        ));
    }
    if college && deja && !accord {
        return Err(refus(
            "second redoublement au collège : joignez l'accord du DASEN",
        ));
    }
    Ok(())
}

impl PgEnt {
    pub async fn orientation_redoublement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fiche: Uuid,
        s: RedoublementSaisieDto,
    ) -> Result<(), EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        let texte = s.accompagnement.trim();
        if !(3..=2000).contains(&texte.chars().count()) {
            return Err(refus(
                "dispositif d'accompagnement : de 3 à 2000 caractères",
            ));
        }
        let octets = s
            .accord_dasen
            .as_deref()
            .map(crate::orientation_fiches::octets_pdf)
            .transpose()?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = crate::orientation_fiches::charger_fiche(&mut tx, etab, fiche, true).await?;
        if f.retiree_le.is_some() || !matches!(f.campagne_etat.as_str(), "active" | "gelee") {
            return Err(refus("fiche retirée ou campagne fermée"));
        }
        // Le dossier qui fonde un maintien décidé ne se réécrit plus ; un avenant vers un maintien le complète avant.
        let decide: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orn_decision x JOIN orn_destination d ON d.etablissement_id = x.etablissement_id AND d.id = x.destination_id
              WHERE x.etablissement_id = $1 AND x.fiche_id = $2 AND x.remplacee_le IS NULL AND d.nature = 'maintien')",
        )
        .bind(etab)
        .bind(f.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if decide {
            return Err(refus(
                "le redoublement est décidé : son dossier ne se modifie plus",
            ));
        }
        let document = match octets {
            Some(o) => Some(
                self.orn_ranger_piece(
                    &mut tx,
                    etab,
                    f.eleve_id,
                    "Accord du DASEN pour un redoublement",
                    &o,
                    acteur,
                )
                .await?,
            ),
            None => None,
        };
        sqlx::query(
            "INSERT INTO orn_redoublement (id, etablissement_id, fiche_id, accompagnement, document_id, saisi_par)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, fiche_id) DO UPDATE SET accompagnement = excluded.accompagnement,
                 document_id = coalesce(excluded.document_id, orn_redoublement.document_id),
                 saisi_par = excluded.saisi_par, saisi_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(f.id)
        .bind(texte)
        .bind(document)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }
}
