//! Socles 42 et 48 (migration 8693) : factures fournisseurs rattachées à une sortie (lot V13) et imputation analytique « séjour »
//! (VOY-232). La comptabilité rattache ; le total des factures sert de proposition pour le coût réel du bilan, qui reste saisi à la
//! main (un cas particulier se corrige). L'imputation se fait quand la facture est comptabilisée (bon à payer) : une écriture déjà
//! validée ne se réécrit pas.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::comptabilite_analytique::poser_part;
use crate::ref_commun::{conflit, db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_argent_repo::peut_argent;
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, tx, Acces, Fait};

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct FactureSortieVue {
    pub id: Uuid,
    pub numero: String,
    pub fournisseur: String,
    pub reference_fournisseur: String,
    pub date_facture: NaiveDate,
    /// Toutes taxes comprises ; négatif pour un avoir.
    pub ttc_centimes: i64,
    pub etat: String,
    /// La charge porte la section analytique « séjour » de cette sortie.
    pub imputee: bool,
    /// L'écriture de reclassement au séjour est créée.
    pub reclassee: bool,
    /// Écriture déjà validée sans section « séjour » : un reclassement peut être proposé.
    pub reclassable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FacturesSortieVue {
    pub rattachees: Vec<FactureSortieVue>,
    /// Factures encore libres (vide si l'appelant ne peut pas rattacher ou si la sortie est close).
    pub disponibles: Vec<FactureSortieVue>,
    pub total_centimes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RattachementFacture {
    pub facture_id: Uuid,
}

const COLONNES: &str = "f.id, f.numero, fo.raison_sociale AS fournisseur, f.reference_fournisseur, f.date_facture, \
    CASE WHEN f.nature = 'avoir' THEN -f.total_ttc_centimes ELSE f.total_ttc_centimes END AS ttc_centimes, f.etat";

const IMPUTEE: &str = "EXISTS (SELECT 1 FROM ent_cg_ecriture_ligne l \
    JOIN ent_cg_ecriture_analytique a ON a.etablissement_id = l.etablissement_id AND a.ligne_id = l.id \
    JOIN ent_cg_section s ON s.etablissement_id = a.etablissement_id AND s.id = a.section_id \
   WHERE l.etablissement_id = f.etablissement_id AND l.ecriture_id = f.ecriture_id AND s.source_type = 'sortie' AND s.source_id = x.sortie_id)";

const RECLASSEE: &str = "EXISTS (SELECT 1 FROM ent_cg_ecriture r \
   WHERE r.etablissement_id = x.etablissement_id AND r.id = x.reclassement_ecriture_id)";

const VALIDEE: &str = "EXISTS (SELECT 1 FROM ent_cg_ecriture e \
   WHERE e.etablissement_id = f.etablissement_id AND e.id = f.ecriture_id AND e.etat <> 'brouillard')";

fn voit(acces: &Acces) -> bool {
    peut_argent(acces) || acces.a(Action::VoyagesValider)
}

async fn vue(conn: &mut PgConnection, etab: Uuid, sortie: Uuid, peut_rattacher: bool) -> Result<FacturesSortieVue, EntDbError> {
    let rattachees: Vec<FactureSortieVue> = sqlx::query_as(&format!(
        "SELECT {COLONNES}, {IMPUTEE} AS imputee, {RECLASSEE} AS reclassee, \
            ({VALIDEE} AND NOT {IMPUTEE} AND NOT {RECLASSEE} AND f.etat <> 'annulee') AS reclassable FROM ent_sortie_facture x \
           JOIN ent_cg_facture_fournisseur f ON f.etablissement_id = x.etablissement_id AND f.id = x.facture_id \
           JOIN ent_cg_fournisseur fo ON fo.etablissement_id = f.etablissement_id AND fo.id = f.fournisseur_id \
          WHERE x.etablissement_id = $1 AND x.sortie_id = $2 ORDER BY f.date_facture, f.numero"
    ))
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let disponibles = if peut_rattacher {
        sqlx::query_as(&format!(
            "SELECT {COLONNES}, false AS imputee, false AS reclassee, false AS reclassable FROM ent_cg_facture_fournisseur f \
               JOIN ent_cg_fournisseur fo ON fo.etablissement_id = f.etablissement_id AND fo.id = f.fournisseur_id \
              WHERE f.etablissement_id = $1 AND f.etat <> 'annulee' \
                AND NOT EXISTS (SELECT 1 FROM ent_sortie_facture x WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id) \
              ORDER BY f.date_facture DESC, f.numero DESC LIMIT 100"
        ))
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
    } else {
        Vec::new()
    };
    let total_centimes = rattachees.iter().filter(|f| f.etat != "annulee").map(|f| f.ttc_centimes).sum();
    Ok(FacturesSortieVue { rattachees, disponibles, total_centimes })
}

/// Section « séjour » de la sortie dans l'entité (créée au premier besoin ; le titre de la sortie, sans nom de personne).
pub(crate) async fn section_sejour(conn: &mut PgConnection, etab: Uuid, entite: Uuid, sortie: Uuid, le: DateTime<Utc>) -> Result<Uuid, EntDbError> {
    let existante: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_cg_section WHERE etablissement_id = $1 AND entite_id = $2 AND source_type = 'sortie' AND source_id = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(sortie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(id) = existante {
        return Ok(id);
    }
    crate::comptabilite_analytique::semer_axes(conn, etab, entite, le).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_section (id, etablissement_id, entite_id, axe_id, code, libelle, source_type, source_id, cree_le) \
         SELECT $1, $2, $3, a.id, 'sortie_' || substr(replace($4::text, '-', ''), 1, 20), \
                left(COALESCE(NULLIF(btrim(s.titre), ''), 'Sortie'), 120), 'sortie', $4, $5 \
           FROM ent_cg_axe a, ent_sortie s \
          WHERE a.etablissement_id = $2 AND a.entite_id = $3 AND a.code = 'sejour' AND s.etablissement_id = $2 AND s.id = $4",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(sortie)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(id)
}

/// Pose la section « séjour » sur les lignes de charge encore en brouillard d'une écriture de facture rattachée.
pub(crate) async fn imputer_sejour(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    facture: Uuid,
    ecriture: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let sortie: Option<Uuid> =
        sqlx::query_scalar("SELECT sortie_id FROM ent_sortie_facture WHERE etablissement_id = $1 AND facture_id = $2")
            .bind(etab)
            .bind(facture)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let Some(sortie) = sortie else { return Ok(()) };
    let lignes: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT l.id, l.debit_centimes + l.credit_centimes FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'brouillard' \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id AND c.classe IN (6, 7) \
          WHERE l.etablissement_id = $1 AND l.ecriture_id = $2 AND l.debit_centimes + l.credit_centimes > 0",
    )
    .bind(etab)
    .bind(ecriture)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if lignes.is_empty() {
        return Ok(());
    }
    let section = section_sejour(conn, etab, entite, sortie, le).await?;
    for (ligne, montant) in lignes {
        poser_part(conn, etab, ligne, section, montant, Some("sejour"), le).await?;
    }
    Ok(())
}

impl PgEnt {
    /// Les factures de la sortie (comptabilité et direction).
    pub async fn voyage_factures(&self, a: &Acteur<'_>, id: Uuid) -> Result<FacturesSortieVue, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !voit(&acces) {
            return Err(interdit());
        }
        let v = vue(&mut t, a.etablissement_id, id, peut_argent(&acces) && s.etat != "close").await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Rattacher une facture fournisseur à la sortie (comptabilité).
    pub async fn voyage_facture_rattacher(&self, a: &Acteur<'_>, id: Uuid, saisie: RattachementFacture) -> Result<FacturesSortieVue, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_argent(&acces) {
            return Err(interdit());
        }
        if s.etat == "close" {
            return Err(conflit());
        }
        let facture: Option<(String, String)> = sqlx::query_as(
            "SELECT numero, etat FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(saisie.facture_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let (numero, etat) = facture.ok_or_else(introuvable)?;
        if etat == "annulee" {
            return Err(conflit());
        }
        let n = sqlx::query(
            "INSERT INTO ent_sortie_facture (id, etablissement_id, sortie_id, facture_id, rattache_par_user_id) \
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, facture_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.facture_id)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        journaliser(&mut t, a, id, Fait { apres: Some(numero), ..Fait::simple("facture_rattachee") }).await?;
        let v = vue(&mut t, a.etablissement_id, id, true).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Retirer un rattachement saisi par erreur (comptabilité), tant que la charge n'est pas imputée.
    pub async fn voyage_facture_retirer(&self, a: &Acteur<'_>, id: Uuid, facture: Uuid) -> Result<FacturesSortieVue, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_argent(&acces) {
            return Err(interdit());
        }
        if s.etat == "close" {
            return Err(conflit());
        }
        let avant = vue(&mut t, a.etablissement_id, id, false).await?;
        let cible = avant.rattachees.iter().find(|f| f.id == facture).ok_or_else(introuvable)?;
        if cible.imputee || cible.reclassee {
            return Err(conflit());
        }
        sqlx::query("DELETE FROM ent_sortie_facture WHERE etablissement_id = $1 AND sortie_id = $2 AND facture_id = $3")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(facture)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journaliser(&mut t, a, id, Fait { apres: Some(cible.numero.clone()), ..Fait::simple("facture_retiree") }).await?;
        let v = vue(&mut t, a.etablissement_id, id, true).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }
}
