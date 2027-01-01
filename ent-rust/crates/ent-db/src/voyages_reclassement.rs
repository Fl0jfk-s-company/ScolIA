//! VOY-232 : une facture rattachée après la validation de son écriture n'est pas réécrite. On propose une opération
//! diverse de reclassement (même compte au débit, avec la section « séjour », et au crédit), montrée avant d'être créée
//! **en brouillard** : la comptabilité la relit et la valide.

use chrono::{NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::{LigneOdBody, SaisirOdBody};
use serde::Serialize;
use uuid::Uuid;

use crate::comptabilite::entite_id;
use crate::comptabilite_analytique::poser_part;
use crate::ref_commun::{conflit, db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_factures::section_sejour;
use crate::voyages_repo::{charger_avec_acces, journaliser, tx, Fait};

#[derive(Debug, Clone, Serialize)]
pub struct LigneReclassement {
    pub compte_numero: String,
    /// Charge à porter au séjour (négative pour un avoir).
    pub montant_centimes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReclassementVue {
    pub facture_numero: String,
    pub lignes: Vec<LigneReclassement>,
    /// Renseigné une fois l'écriture créée.
    pub ecriture_id: Option<Uuid>,
}

impl PgEnt {
    pub async fn voyage_facture_reclasser(
        &self,
        a: &Acteur<'_>,
        sortie: Uuid,
        facture: Uuid,
        confirme: bool,
        date: NaiveDate,
    ) -> Result<ReclassementVue, EntDbError> {
        self.fin_exiger(a.etablissement_id, a.user_id, a.role, Action::ComptabiliteSaisir).await?;
        let mut t = tx(self, a).await?;
        charger_avec_acces(self, &mut t, a, sortie, false).await?;
        type F = (String, Option<Uuid>, Option<Uuid>, String);
        let (numero, ecriture, deja, etat): F = sqlx::query_as(
            "SELECT f.numero, f.ecriture_id, x.reclassement_ecriture_id, f.etat FROM ent_sortie_facture x
               JOIN ent_cg_facture_fournisseur f ON f.etablissement_id = x.etablissement_id AND f.id = x.facture_id
              WHERE x.etablissement_id = $1 AND x.sortie_id = $2 AND x.facture_id = $3 FOR UPDATE OF x",
        )
        .bind(a.etablissement_id)
        .bind(sortie)
        .bind(facture)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // Une facture annulée n'a plus de charge à porter au séjour.
        if deja.is_some() || etat == "annulee" {
            return Err(conflit());
        }
        let ecriture = ecriture.ok_or_else(conflit)?;
        // Seules les charges validées sans section « séjour » se reclassent (le brouillard s'impute directement).
        let lignes: Vec<(String, i64)> = sqlx::query_as(
            "SELECT c.numero, SUM(l.debit_centimes - l.credit_centimes)::bigint FROM ent_cg_ecriture_ligne l
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat <> 'brouillard'
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id AND c.classe = 6
              WHERE l.etablissement_id = $1 AND l.ecriture_id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture_analytique an JOIN ent_cg_section s
                      ON s.etablissement_id = an.etablissement_id AND s.id = an.section_id
                     WHERE an.etablissement_id = l.etablissement_id AND an.ligne_id = l.id AND s.source_type = 'sortie')
              GROUP BY c.numero HAVING SUM(l.debit_centimes - l.credit_centimes) <> 0 ORDER BY c.numero",
        )
        .bind(a.etablissement_id)
        .bind(ecriture)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        if lignes.is_empty() {
            return Err(conflit());
        }
        let lignes: Vec<LigneReclassement> = lignes
            .into_iter()
            .map(|(compte_numero, montant_centimes)| LigneReclassement { compte_numero, montant_centimes })
            .collect();
        if !confirme {
            t.commit().await.map_err(db)?;
            return Ok(ReclassementVue { facture_numero: numero, lignes, ecriture_id: None });
        }
        let mut od = Vec::new();
        for l in &lignes {
            let m = l.montant_centimes.abs();
            // Charge : débit (séjour) puis crédit du même compte ; un avoir s'inverse.
            for debit in [true, false] {
                od.push(LigneOdBody {
                    compte_numero: l.compte_numero.clone(),
                    section_activite_id: None,
                    tiers_id: None,
                    libelle: Some(format!("Reclassement séjour, facture {numero}")),
                    debit_centimes: if debit { m } else { 0 },
                    credit_centimes: if debit { 0 } else { m },
                    echeance: None,
                });
            }
        }
        let ecr = self
            .cg_saisir_od_tx(
                &mut t,
                a.etablissement_id,
                a.user_id,
                &SaisirOdBody {
                    journal_code: None,
                    date_ecriture: date,
                    date_piece: None,
                    piece_ref: Some(numero.clone()),
                    libelle: format!("Reclassement au séjour de la facture {numero}"),
                    lignes: od,
                },
                Utc::now(),
            )
            .await?;
        let entite = entite_id(&mut t, a.etablissement_id).await?;
        let section = section_sejour(&mut t, a.etablissement_id, entite, sortie, Utc::now()).await?;
        for (i, l) in lignes.iter().enumerate() {
            // La ligne qui porte la charge au séjour : le débit (charge) ou le crédit (avoir).
            let cible = ecr.lignes.iter().find(|x| x.ordre == (2 * i as i16) + if l.montant_centimes > 0 { 1 } else { 2 });
            let ligne = cible.ok_or_else(introuvable)?;
            poser_part(&mut t, a.etablissement_id, ligne.id, section, l.montant_centimes.abs(), Some("sejour"), Utc::now()).await?;
        }
        sqlx::query(
            "UPDATE ent_sortie_facture SET reclassement_ecriture_id = $3 WHERE etablissement_id = $1 AND facture_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(facture)
        .bind(ecr.id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, sortie, Fait { apres: Some(numero.clone()), ..Fait::simple("facture_reclassee") }).await?;
        t.commit().await.map_err(db)?;
        Ok(ReclassementVue { facture_numero: numero, lignes, ecriture_id: Some(ecr.id) })
    }
}
