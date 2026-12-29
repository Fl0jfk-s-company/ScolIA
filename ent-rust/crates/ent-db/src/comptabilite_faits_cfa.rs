//! Socle 51 → socle 48 : factures, avoirs et règlements du CFA en écritures de brouillard, par le même rattrapage que les faits des
//! familles (`comptabilite_faits`). L'OPCO et chaque employeur sont des tiers « client » (411) ; le produit va au compte 706600.
//! Compte, tiers et schémas sont posés à la demande ; l'expert-comptable peut ensuite changer les schémas.

use crate::comptabilite::compte_par_numero;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, NaiveDate, Utc};
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use uuid::Uuid;

const COMPTE_PRODUIT: &str = "706600";

/// (type de fait, libellé, journal, rôle du tiers au débit, lignes : rôle, sens, source)
const SCHEMAS_CFA: [(&str, &str, &str, [(&str, &str, &str); 2]); 4] = [
    (
        "facture_cfa",
        "Facture de formation par apprentissage",
        "ventes",
        [("ttc", "D", "tiers"), ("produit", "C", "fait")],
    ),
    (
        "avoir_cfa",
        "Avoir de formation par apprentissage",
        "ventes",
        [("ttc", "C", "tiers"), ("produit", "D", "fait")],
    ),
    (
        "encaissement_cfa",
        "Règlement d'une facture du CFA",
        "banque",
        [("montant", "D", "banque"), ("montant", "C", "tiers")],
    ),
    (
        "annulation_encaissement_cfa",
        "Annulation d'un règlement du CFA",
        "banque",
        [("montant", "C", "banque"), ("montant", "D", "tiers")],
    ),
];

async fn preparer(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_compte (id, etablissement_id, entite_id, numero, libelle, nature, classe, cree_le) \
         SELECT gen_random_uuid(), $1, $2, $3, 'Formation par apprentissage (OPCO et employeurs)', s.nature, s.classe, $4 \
           FROM ent_cg_compte s WHERE s.etablissement_id = $1 AND s.entite_id = $2 AND s.numero = '706000' \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_compte x WHERE x.etablissement_id = $1 AND x.entite_id = $2 AND x.numero = $3)",
    )
    .bind(etab)
    .bind(entite)
    .bind(COMPTE_PRODUIT)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (type_fait, libelle, journal, lignes) in SCHEMAS_CFA {
        let sid = Uuid::new_v4();
        let pose = sqlx::query(
            "INSERT INTO ent_cg_schema (id, etablissement_id, entite_id, type_fait, libelle, journal_type, version, du, cree_le) \
             SELECT $1, $2, $3, $4, $5, $6, 1, DATE '2000-01-01', $7 \
              WHERE NOT EXISTS (SELECT 1 FROM ent_cg_schema WHERE etablissement_id = $2 AND entite_id = $3 AND type_fait = $4)",
        )
        .bind(sid)
        .bind(etab)
        .bind(entite)
        .bind(type_fait)
        .bind(libelle)
        .bind(journal)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        if pose.rows_affected() == 0 {
            continue;
        }
        for (ordre, (role, sens, source)) in lignes.into_iter().enumerate() {
            let fixe = if source == "banque" {
                Some(compte_par_numero(conn, etab, entite, "512000").await?.0)
            } else {
                None
            };
            sqlx::query(
                "INSERT INTO ent_cg_schema_ligne (id, etablissement_id, schema_id, ordre, role_montant, sens, source_compte, compte_id, optionnel) \
                 VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, $6, $7, false)",
            )
            .bind(etab)
            .bind(sid)
            .bind(ordre as i16 + 1)
            .bind(role)
            .bind(sens)
            .bind(if fixe.is_some() { "fixe" } else { source })
            .bind(fixe)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
    }
    Ok(())
}

async fn tiers(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    cle: &str,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT tiers_id FROM ent_cfa_cg_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND cle = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(cle)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(id) = existant {
        return Ok(id);
    }
    let (collectif, _, _) = compte_par_numero(conn, etab, entite, "411000").await?;
    let n = crate::comptabilite::compteur_suivant(conn, etab, entite, "tiers:L").await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_tiers (id, etablissement_id, entite_id, numero, type, compte_collectif_id, cree_le) \
         VALUES ($1, $2, $3, $4, 'client', $5, $6)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(format!("L{n:06}"))
    .bind(collectif)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query("INSERT INTO ent_cfa_cg_tiers (etablissement_id, entite_id, cle, tiers_id) VALUES ($1,$2,$3,$4)")
        .bind(etab)
        .bind(entite)
        .bind(cle)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(id)
}

#[derive(sqlx::FromRow)]
struct FaitCfa {
    id: Uuid,
    reglement: bool,
    annulation: bool,
    annee_civile: i16,
    numero: i32,
    montant: i64,
    le: NaiveDate,
    cle: String,
}

impl PgEnt {
    /// Comptabilise les pièces et règlements du CFA de la période qui n'ont pas encore d'écriture.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn comptabiliser_cfa(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        entite: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
        rapport: &mut RapportFaitsDto,
    ) -> Result<(), EntDbError> {
        // Les factures d'abord : un règlement de la même période suit toujours sa facture.
        let faits: Vec<FaitCfa> = sqlx::query_as(
            "WITH f AS (SELECT f.id, f.annee_civile, f.numero, f.montant_centimes, f.emise_le, \
                    CASE WHEN f.destinataire = 'opco' THEN 'opco' ELSE 'entreprise:' || c.employeur_entreprise_id::text END AS cle \
                   FROM ent_opco_facture f \
                   JOIN ent_opco_echeance e ON e.etablissement_id = f.etablissement_id AND e.id = f.echeance_id \
                   JOIN ent_opco_prise_en_charge p ON p.etablissement_id = e.etablissement_id AND p.id = e.prise_en_charge_id \
                   JOIN ent_apprentissage_contrat c ON c.etablissement_id = p.etablissement_id AND c.id = p.contrat_id \
                  WHERE f.etablissement_id = $1) \
             SELECT * FROM ( \
                SELECT f.id, false AS reglement, false AS annulation, f.annee_civile, f.numero, f.montant_centimes AS montant, f.emise_le AS le, f.cle \
                  FROM f WHERE f.emise_le BETWEEN $2 AND $3 \
                UNION ALL \
                SELECT s.id, true, s.nature = 'encaissement_annule', f.annee_civile, f.numero, s.montant_centimes, s.le, f.cle \
                  FROM ent_opco_facture_suivi s JOIN f ON f.id = s.facture_id \
                 WHERE s.etablissement_id = $1 AND s.nature IN ('encaissement', 'encaissement_annule') AND s.le BETWEEN $2 AND $3) t \
              WHERE NOT EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = $1 AND x.origine_id = t.id \
                    AND x.origine_type IN ('facture_cfa', 'avoir_cfa', 'encaissement_cfa', 'annulation_encaissement_cfa')) \
              ORDER BY reglement, le, numero LIMIT 5000",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        if faits.is_empty() {
            return Ok(());
        }
        for f in faits {
            let avoir = !f.reglement && f.montant < 0;
            let type_fait = match (f.reglement, avoir) {
                (true, _) if f.annulation => "annulation_encaissement_cfa",
                (true, _) => "encaissement_cfa",
                (false, true) => "avoir_cfa",
                (false, false) => "facture_cfa",
            };
            let piece = format!("CFA-{}-{:06}", f.annee_civile, f.numero);
            let mut sp = sqlx::Connection::begin(&mut *conn).await.map_err(db)?;
            let r = async {
                preparer(&mut sp, etab, entite, maintenant).await?;
                let t = tiers(&mut sp, etab, entite, &f.cle, maintenant).await?;
                let montant = f
                    .montant
                    .checked_abs()
                    .filter(|m| *m > 0)
                    .ok_or_else(|| refus("montant nul"))?;
                let ligne =
                    |role: &str, compte: Option<&str>, tiers: Option<Uuid>| ImputationFait {
                        role: role.into(),
                        montant_centimes: montant,
                        compte_numero: compte.map(str::to_string),
                        tiers_id: tiers,
                    };
                let fait = FaitComptable {
                    type_fait: type_fait.into(),
                    fait_id: f.id,
                    version: 1,
                    date_fait: f.le,
                    date_piece: Some(f.le),
                    piece_ref: Some(piece.clone()),
                    libelle: format!(
                        "{} {piece}",
                        match type_fait {
                            "encaissement_cfa" => "Règlement",
                            "annulation_encaissement_cfa" => "Annulation du règlement",
                            "avoir_cfa" => "Avoir",
                            _ => "Facture",
                        }
                    ),
                    journal_code: None,
                    parallele: false,
                    imputations: if f.reglement {
                        vec![ligne("montant", None, Some(t))]
                    } else {
                        vec![
                            ligne("ttc", None, Some(t)),
                            ligne("produit", Some(COMPTE_PRODUIT), None),
                        ]
                    },
                };
                self.cg_comptabiliser_conn(&mut sp, etab, actor, &fait, false, maintenant)
                    .await
            }
            .await;
            match r {
                Ok(_) => {
                    sp.commit().await.map_err(db)?;
                    match type_fait {
                        "encaissement_cfa" | "annulation_encaissement_cfa" => {
                            rapport.encaissements += 1
                        }
                        "avoir_cfa" => rapport.avoirs += 1,
                        _ => rapport.factures += 1,
                    }
                }
                Err(e) => {
                    let _ = sp.rollback().await;
                    rapport.refuses.push(FaitRefuseDto {
                        type_fait: type_fait.into(),
                        piece,
                        motif: match e {
                            EntDbError::Refus(_, m) => m.to_string(),
                            _ => "erreur interne : réessayer".to_string(),
                        },
                    });
                }
            }
        }
        Ok(())
    }
}
