//! Paiements, lot P10 : attestations (`25_PAIEMENTS.md` §8, §15 ; PAY-180 à PAY-182, PAY-220 ; migration 5513).
//!
//! | Type          | Contenu                                                                                           |
//! |---------------|---------------------------------------------------------------------------------------------------|
//! | `paiement`    | montants payés sur la période, **par élève et par catégorie** (employeur, comité d'entreprise, CAF)  |
//! | `frais_garde` | montants payés pour la **garde seule** (garderie, étude, périscolaire) des enfants de moins de 6 ans ; la cantine est exclue |
//! | `quitus`      | « aucune somme due au … » : refusé tant qu'une seule facture garde un reste dû                      |
//! | `releve`      | factures émises et paiements de la période, dans l'ordre du temps                                  |
//!
//! Garanties : **montants seulement** (aucune adresse, aucun IBAN, aucune note) ; un payeur ne délivre que les attestations des
//! comptes dont il est payeur, le guichet celles de n'importe quel compte (droit `paiements.attestation`) ; chaque attestation est
//! **numérotée et scellée** (empreinte SHA-256, ajout seul) ; aucune « attestation fiscale de frais de scolarité » (non exigée).
//! Un paiement porte sur une pièce entière : sa part par élève et par catégorie est répartie **au prorata des lignes** de la pièce
//! (plus grand reste, somme exacte). Limites assumées : le règlement ne retient pas qui a payé en tant que personne (PAY-220, « ma
//! part » d'un payeur précis) : l'attestation est celle du compte ; la garde se reconnaît à la catégorie de la ligne de facture
//! (`garderie`, `etude`, `periscolaire`, `garde`) et un élève sans date de naissance connue en est exclu.

use chrono::{Datelike, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::paiements_attestation::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, foyer_existe, introuvable, invalide, prochain_numero, publier_finance,
};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

/// Catégories de ligne de facture qui relèvent de la garde (CGI 200 quater B) ; la nourriture n'en fait jamais partie.
pub const CATEGORIES_GARDE: [&str; 4] = ["garderie", "etude", "periscolaire", "garde"];
const LIGNES_MAX: usize = 500;

/// Répartit `montant` au prorata de `poids` (plus grand reste, somme exacte). Un montant négatif se répartit comme son opposé.
pub fn repartir_proportionnel(montant: i64, poids: &[i64]) -> Vec<i64> {
    let total: i64 = poids.iter().sum();
    if poids.is_empty() || total <= 0 {
        return vec![0; poids.len()];
    }
    let signe = if montant < 0 { -1 } else { 1 };
    let m = montant.abs() as i128;
    let mut parts: Vec<(usize, i64, i128)> = poids
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            (
                i,
                (m * p as i128 / total as i128) as i64,
                m * p as i128 % total as i128,
            )
        })
        .collect();
    let mut reste = montant.abs() - parts.iter().map(|p| p.1).sum::<i64>();
    let mut ordre: Vec<usize> = (0..parts.len()).collect();
    ordre.sort_by(|&a, &b| parts[b].2.cmp(&parts[a].2).then(a.cmp(&b)));
    for i in ordre {
        if reste == 0 {
            break;
        }
        parts[i].1 += 1;
        reste -= 1;
    }
    parts.into_iter().map(|p| p.1 * signe).collect()
}

/// Un enfant est « de moins de 6 ans » (CGI 200 quater B) s'il n'avait pas 6 ans au 1ᵉʳ janvier de l'année du paiement.
pub fn moins_de_six_ans(naissance: NaiveDate, annee: i32) -> bool {
    NaiveDate::from_ymd_opt(annee - 6, 1, 1).is_some_and(|seuil| naissance > seuil)
}

fn empreinte(
    numero: &str,
    foyer: Uuid,
    t: &str,
    eleve: Option<Uuid>,
    debut: NaiveDate,
    fin: NaiveDate,
    total: i64,
    lignes: &[LigneAttestationDto],
) -> String {
    let mut s = format!(
        "scolia-attestation-v1|{numero}|{foyer}|{t}|{}|{debut}|{fin}|{total}",
        eleve.map(|u| u.to_string()).unwrap_or_default()
    );
    for l in lignes {
        s.push_str(&format!(
            "|{}:{}:{}:{}:{}",
            l.rang,
            l.eleve_id.map(|u| u.to_string()).unwrap_or_default(),
            l.categorie,
            l.jour.map(|d| d.to_string()).unwrap_or_default(),
            l.montant_centimes
        ));
    }
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Foyers dont `user` est payeur (lien payeur, ou élève majeur payeur de son propre compte).
async fn foyers_payeur(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    let mut f: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
        // Comptes réglés par la personne (`ent_fin_payeur_compte`, droits des parents §4) : l'attestation de paiement reste au payeur,
        // elle n'est pas partagée avec l'autre adulte du foyer.
        "SELECT DISTINCT foyer_id FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|x| x.0)
    .collect();
    f.extend(crate::facturation_comptes::foyers_eleve_majeur_payeur(conn, etab, user).await?);
    f.sort();
    f.dedup();
    Ok(f)
}

type LigneBrute = (Option<Uuid>, String, Option<NaiveDate>, i64);

/// Encaissement `e` né de l'imputation (ou de la reprise, chèque impayé) d'un crédit dont l'argent est **déjà** compté ailleurs : avoir (payé avec la pièce d'origine),
/// prélèvement en trop (encaissé en entier), bourse, voyage, caution. Le trop-perçu d'un règlement, lui, n'est compté qu'à son imputation.
const IMPUTATION_DEJA_COMPTEE: &str = "EXISTS (SELECT 1 FROM ent_pay_credit_mouvement m JOIN ent_pay_credit c ON c.etablissement_id = m.etablissement_id AND c.id = m.credit_id
             WHERE m.etablissement_id = e.etablissement_id AND m.type IN ('imputation', 'reprise') AND m.encaissement_id = e.id AND c.origine <> 'trop_percu')";

/// Argent rendu au foyer dans la période, avec la pièce dont il vient : l'avoir, ou la facture du prélèvement en trop.
async fn remboursements(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Vec<(Uuid, i64, NaiveDate, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT f.id, r.montant_centimes, r.execute_le, f.numero FROM ent_pay_remboursement r
           JOIN ent_pay_credit c ON c.etablissement_id = r.etablissement_id AND c.id = r.credit_id
           LEFT JOIN ent_fac_sepa_prelevement p ON p.etablissement_id = c.etablissement_id AND p.id = c.source_prelevement_id
           JOIN ent_fac_facture f ON f.etablissement_id = c.etablissement_id AND f.id = COALESCE(c.source_avoir_id, p.facture_id)
          WHERE r.etablissement_id = $1 AND r.foyer_id = $2 AND r.statut = 'execute' AND r.execute_le BETWEEN $3 AND $4
            AND c.origine IN ('avoir', 'trop_percu_prelevement') ORDER BY r.execute_le, r.numero",
    )
    .bind(etab)
    .bind(foyer)
    .bind(debut)
    .bind(fin)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Paiements nets de la période répartis par (élève, catégorie), pièce par pièce, au prorata des lignes : ce que le foyer a **versé**
/// (jamais l'imputation d'un avoir), moins ce qui lui a été remboursé.
async fn paiements_repartis(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Vec<(Option<Uuid>, String, i64)>, EntDbError> {
    let mut flux: Vec<(Uuid, i64)> = sqlx::query_as(&format!(
        "SELECT e.facture_id, sum(e.montant_centimes)::bigint FROM ent_fac_encaissement e
           JOIN ent_fac_facture f ON f.id = e.facture_id AND f.etablissement_id = e.etablissement_id
          WHERE e.etablissement_id = $1 AND f.foyer_id = $2
            AND (e.encaisse_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $3 AND $4
            AND NOT {IMPUTATION_DEJA_COMPTEE}
          GROUP BY e.facture_id"
    ))
    .bind(etab)
    .bind(foyer)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    flux.extend(
        remboursements(conn, etab, foyer, debut, fin)
            .await?
            .into_iter()
            .map(|r| (r.0, -r.1)),
    );
    let mut cumul: BTreeMap<(Option<Uuid>, String), i64> = BTreeMap::new();
    for (piece, montant) in flux {
        if montant == 0 {
            continue;
        }
        // Les lignes d'un avoir sont négatives : leur poids est leur valeur absolue.
        let lignes: Vec<(Option<Uuid>, String, i64)> = sqlx::query_as(
            "SELECT l.eleve_id, COALESCE(l.categorie, 'autre'), abs(l.quantite * l.montant_unitaire_centimes)::bigint FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.id = l.facture_id AND f.etablissement_id = l.etablissement_id
              WHERE l.etablissement_id = $1 AND l.facture_id = $2
                AND l.quantite * l.montant_unitaire_centimes * (CASE f.type_piece WHEN 'avoir' THEN -1 ELSE 1 END) > 0 ORDER BY l.id",
        )
        .bind(etab)
        .bind(piece)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        if lignes.is_empty() {
            *cumul.entry((None, "autre".into())).or_default() += montant;
            continue;
        }
        let poids: Vec<i64> = lignes.iter().map(|l| l.2).collect();
        for (l, part) in lignes.iter().zip(repartir_proportionnel(montant, &poids)) {
            *cumul.entry((l.0, l.1.clone())).or_default() += part;
        }
    }
    Ok(cumul
        .into_iter()
        .filter(|(_, m)| *m != 0)
        .map(|((e, c), m)| (e, c, m))
        .collect())
}

async fn eleve_libelles(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<BTreeMap<Uuid, (String, Option<NaiveDate>)>, EntDbError> {
    let rows: Vec<(Uuid, String, Option<NaiveDate>)> =
        sqlx::query_as("SELECT id, prenom || ' ' || nom, date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)")
            .bind(etab)
            .bind(ids)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
    Ok(rows.into_iter().map(|r| (r.0, (r.1, r.2))).collect())
}

impl PgEnt {
    /// Le foyer visé et si c'est le guichet qui délivre. Un payeur : un compte dont il est payeur, jamais un autre.
    async fn attestation_foyer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conn: &mut PgConnection,
        demande: Option<Uuid>,
        action: Action,
    ) -> Result<(Uuid, bool), EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, action)
            .await?
        {
            let f = demande.ok_or_else(|| invalide("compte (foyer) obligatoire"))?;
            foyer_existe(conn, etab, f).await?;
            // Une attestation se lit : sans `paiements.lire`, seulement pour le compte ouvert au guichet (ou le sien, plus bas).
            match self
                .exiger_lecture_paiements(etab, actor, role, Some(f))
                .await
            {
                Ok(()) => return Ok((f, true)),
                Err(EntDbError::Forbidden) => {}
                Err(e) => return Err(e),
            }
        }
        let mes = foyers_payeur(conn, etab, actor).await?;
        match demande {
            Some(f) if mes.contains(&f) => Ok((f, false)),
            Some(_) => Err(EntDbError::Forbidden),
            None if mes.len() == 1 => Ok((mes[0], false)),
            None if mes.is_empty() => Err(EntDbError::Forbidden),
            None => Err(invalide("plusieurs comptes : précisez lequel")),
        }
    }

    /// PAY-180 à PAY-182 : délivre, numérote et scelle une attestation.
    pub async fn attestation_delivrer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        d: &AttestationDemande,
    ) -> Result<AttestationDto, EntDbError> {
        let t = d.type_attestation.as_str();
        if !["paiement", "frais_garde", "quitus", "releve"].contains(&t) {
            return Err(invalide("type : paiement, frais_garde, quitus, releve"));
        }
        let aujourdhui = aujourd_hui();
        let fin = d.fin.unwrap_or(aujourdhui);
        let debut = if t == "quitus" {
            fin
        } else {
            d.debut
                .ok_or_else(|| invalide("début de période obligatoire"))?
        };
        if fin < debut {
            return Err(invalide("la fin précède le début"));
        }
        if fin > aujourdhui {
            return Err(invalide("date dans le futur"));
        }
        if (fin - debut).num_days() > 3 * 366 {
            return Err(invalide("période de trois ans au plus"));
        }
        if t == "frais_garde" && debut.year() != fin.year() {
            return Err(invalide("frais de garde : une seule année civile"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, _guichet) = self
            .attestation_foyer(
                etab,
                actor,
                role,
                &mut tx,
                d.foyer_id,
                Action::PaiementsAttestation,
            )
            .await?;
        crate::finances::verrou_foyer(&mut tx, etab, foyer).await?;

        let mut brut: Vec<LigneBrute> = Vec::new();
        match t {
            "paiement" | "frais_garde" => {
                let mut rep = paiements_repartis(&mut tx, etab, foyer, debut, fin).await?;
                if let Some(e) = d.eleve_id {
                    rep.retain(|r| r.0 == Some(e));
                }
                if t == "frais_garde" {
                    rep.retain(|r| CATEGORIES_GARDE.contains(&r.1.as_str()));
                    let ids: Vec<Uuid> = rep.iter().filter_map(|r| r.0).collect();
                    let n = eleve_libelles(&mut tx, etab, &ids).await?;
                    rep.retain(|r| {
                        r.0.and_then(|e| n.get(&e))
                            .and_then(|x| x.1)
                            .is_some_and(|nais| moins_de_six_ans(nais, fin.year()))
                    });
                }
                if rep.iter().map(|r| r.2).sum::<i64>() <= 0 {
                    return Err(conflit("aucun paiement correspondant sur cette période"));
                }
                brut = rep.into_iter().map(|r| (r.0, r.1, None, r.2)).collect();
            }
            "quitus" => {
                let (du,): (i64,) = sqlx::query_as(
                    // Pièce par pièce : un avoir (imputé, remboursé ou libre) ne masque jamais une autre facture impayée.
                    "SELECT COALESCE(sum(GREATEST(f.total_centimes
                              - COALESCE((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e
                                           WHERE e.etablissement_id = f.etablissement_id AND e.facture_id = f.id
                                             AND (e.encaisse_at AT TIME ZONE 'Europe/Paris')::date <= $3), 0)
                              - COALESCE((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x
                                           WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id AND x.piece = 'avoir'
                                             AND (x.created_at AT TIME ZONE 'Europe/Paris')::date <= $3), 0), 0)), 0)::bigint
                       FROM ent_fac_facture f
                      WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.type_piece = 'facture' AND f.statut IN ('emise', 'soldee')
                        AND (f.emise_at AT TIME ZONE 'Europe/Paris')::date <= $3",
                )
                .bind(etab)
                .bind(foyer)
                .bind(fin)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if du > 0 {
                    return Err(EntDbError::ConflitDossierDetail(format!(
                        "attestation impossible : {},{:02} € restent dus à cette date",
                        du / 100,
                        du % 100
                    )));
                }
            }
            _ => {
                let fac: Vec<(String, NaiveDate, i64)> = sqlx::query_as(
                    "SELECT f.numero, (f.emise_at AT TIME ZONE 'Europe/Paris')::date, f.total_centimes FROM ent_fac_facture f
                      WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut IN ('emise', 'soldee')
                        AND (f.emise_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $3 AND $4 ORDER BY f.emise_at, f.numero",
                )
                .bind(etab)
                .bind(foyer)
                .bind(debut)
                .bind(fin)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let enc: Vec<(NaiveDate, i64, String)> = sqlx::query_as(
                    "SELECT (e.encaisse_at AT TIME ZONE 'Europe/Paris')::date, e.montant_centimes, f.numero FROM ent_fac_encaissement e
                       JOIN ent_fac_facture f ON f.id = e.facture_id AND f.etablissement_id = e.etablissement_id
                      WHERE e.etablissement_id = $1 AND f.foyer_id = $2
                        AND (e.encaisse_at AT TIME ZONE 'Europe/Paris')::date BETWEEN $3 AND $4
                        AND NOT EXISTS (SELECT 1 FROM ent_pay_credit_mouvement m
                              JOIN ent_pay_credit c ON c.etablissement_id = m.etablissement_id AND c.id = m.credit_id
                             WHERE m.etablissement_id = e.etablissement_id AND m.encaissement_id = e.id AND c.origine IN ('avoir', 'trop_percu_prelevement'))
                      ORDER BY e.encaisse_at, e.id",
                )
                .bind(etab)
                .bind(foyer)
                .bind(debut)
                .bind(fin)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                for f in fac {
                    brut.push((None, format!("Facture {}", f.0), Some(f.1), f.2));
                }
                for e in enc {
                    brut.push((None, format!("Paiement ({})", e.2), Some(e.0), -e.1));
                }
                // L'avoir figure déjà parmi les pièces : son remboursement le compense, son imputation n'est pas un paiement.
                for r in remboursements(&mut tx, etab, foyer, debut, fin).await? {
                    brut.push((None, format!("Remboursement ({})", r.3), Some(r.2), r.1));
                }
                brut.sort_by_key(|a| a.2);
                if brut.is_empty() {
                    return Err(conflit("aucun mouvement sur cette période"));
                }
            }
        }
        if brut.len() > LIGNES_MAX {
            return Err(invalide("trop de lignes : réduisez la période"));
        }
        let ids: Vec<Uuid> = brut.iter().filter_map(|r| r.0).collect();
        let noms = eleve_libelles(&mut tx, etab, &ids).await?;
        let lignes: Vec<LigneAttestationDto> = brut
            .into_iter()
            .enumerate()
            .map(|(i, r)| LigneAttestationDto {
                rang: (i + 1) as i16,
                eleve_id: r.0,
                eleve_libelle: r.0.and_then(|e| noms.get(&e)).map(|n| n.0.clone()),
                categorie: r.1,
                jour: r.2,
                montant_centimes: r.3,
            })
            .collect();
        // Le total d'un relevé est le solde de la période (factures moins paiements) ; ailleurs, la somme des montants payés.
        let total: i64 = lignes.iter().map(|l| l.montant_centimes).sum();
        let id = Uuid::new_v4();
        let numero = format!(
            "AT{:06}",
            prochain_numero(&mut tx, etab, "attestation").await?
        );
        let sceau = empreinte(&numero, foyer, t, d.eleve_id, debut, fin, total, &lignes);
        sqlx::query(
            "INSERT INTO ent_fin_attestation (id, etablissement_id, foyer_id, type, eleve_id, periode_debut, periode_fin, numero, total_centimes, empreinte, delivre_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(foyer)
        .bind(t)
        .bind(d.eleve_id)
        .bind(debut)
        .bind(fin)
        .bind(&numero)
        .bind(total)
        .bind(&sceau)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for l in &lignes {
            sqlx::query(
                "INSERT INTO ent_fin_attestation_ligne (etablissement_id, attestation_id, rang, eleve_id, eleve_libelle, categorie, jour, montant_centimes)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(etab)
            .bind(id)
            .bind(l.rang)
            .bind(l.eleve_id)
            .bind(&l.eleve_libelle)
            .bind(&l.categorie)
            .bind(l.jour)
            .bind(l.montant_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_ATTESTATION_DELIVREE,
            AggregateKind::Bank,
            id,
            None,
            json!({ "attestation_id": id, "foyer_id": foyer, "type": t }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "attestation.delivrer",
                "attestation",
            )
            .objet(id)
            .foyer(foyer)
            .detail(&format!("{t} {numero}")),
        )
        .await?;
        let delivre_le = Utc::now();
        tx.commit().await.map_err(db)?;
        Ok(AttestationDto {
            id,
            numero,
            foyer_id: foyer,
            type_attestation: t.to_string(),
            eleve_id: d.eleve_id,
            periode_debut: debut,
            periode_fin: fin,
            total_centimes: total,
            empreinte: sceau,
            delivre_le,
            lignes,
            conforme: true,
        })
    }

    async fn attestations_charger(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        filtre_foyers: &[Uuid],
        id: Option<Uuid>,
    ) -> Result<Vec<AttestationDto>, EntDbError> {
        type Ligne = (
            Uuid,
            String,
            Uuid,
            String,
            Option<Uuid>,
            NaiveDate,
            NaiveDate,
            i64,
            String,
            chrono::DateTime<Utc>,
        );
        let rows: Vec<Ligne> = sqlx::query_as(
            "SELECT id, numero, foyer_id, type, eleve_id, periode_debut, periode_fin, total_centimes, empreinte, delivre_le
               FROM ent_fin_attestation WHERE etablissement_id = $1 AND foyer_id = ANY($2) AND ($3::uuid IS NULL OR id = $3)
              ORDER BY delivre_le DESC, numero DESC LIMIT 200",
        )
        .bind(etab)
        .bind(filtre_foyers)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for r in rows {
            let ls: Vec<(i16, Option<Uuid>, Option<String>, String, Option<NaiveDate>, i64)> = sqlx::query_as(
                "SELECT rang, eleve_id, eleve_libelle, categorie, jour, montant_centimes FROM ent_fin_attestation_ligne
                  WHERE etablissement_id = $1 AND attestation_id = $2 ORDER BY rang",
            )
            .bind(etab)
            .bind(r.0)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let lignes: Vec<LigneAttestationDto> = ls
                .into_iter()
                .map(|l| LigneAttestationDto {
                    rang: l.0,
                    eleve_id: l.1,
                    eleve_libelle: l.2,
                    categorie: l.3,
                    jour: l.4,
                    montant_centimes: l.5,
                })
                .collect();
            let conforme = empreinte(&r.1, r.2, &r.3, r.4, r.5, r.6, r.7, &lignes) == r.8;
            v.push(AttestationDto {
                id: r.0,
                numero: r.1,
                foyer_id: r.2,
                type_attestation: r.3,
                eleve_id: r.4,
                periode_debut: r.5,
                periode_fin: r.6,
                total_centimes: r.7,
                empreinte: r.8,
                delivre_le: r.9,
                lignes,
                conforme,
            });
        }
        Ok(v)
    }

    /// Attestations déjà délivrées d'un compte (`paiements.lire`, ou le compte ouvert au guichet ; famille : ses comptes via `mes_attestations`).
    pub async fn attestations_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<Vec<AttestationDto>, EntDbError> {
        self.exiger_lecture_paiements(etab, actor, role, Some(foyer))
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let v = self
            .attestations_charger(&mut tx, etab, &[foyer], None)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Une attestation : `paiements.lire`, le guichet (compte ouvert) ou un payeur du compte.
    pub async fn attestation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<AttestationDto, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let (foyer,): (Uuid,) = sqlx::query_as(
            "SELECT foyer_id FROM ent_fin_attestation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let action = if self
            .a_action_etablissement(etab, actor, role, Action::PaiementsLire)
            .await?
        {
            Action::PaiementsLire
        } else {
            Action::PaiementsAttestation
        };
        self.attestation_foyer(etab, actor, role, &mut tx, Some(foyer), action)
            .await?;
        let mut v = self
            .attestations_charger(&mut tx, etab, &[foyer], Some(id))
            .await?;
        tx.commit().await.map_err(db)?;
        v.pop().ok_or_else(introuvable)
    }

    /// Les attestations des seuls comptes dont la personne est payeuse.
    pub async fn mes_attestations(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<AttestationDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let foyers = foyers_payeur(&mut tx, etab, user).await?;
        let v = self
            .attestations_charger(&mut tx, etab, &foyers, None)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_repartition_est_exacte_et_proportionnelle() {
        assert_eq!(repartir_proportionnel(100, &[1, 1, 1]), vec![34, 33, 33]);
        assert_eq!(
            repartir_proportionnel(10_000, &[30_000, 10_000]),
            vec![7_500, 2_500]
        );
        assert_eq!(
            repartir_proportionnel(-100, &[1, 1, 1]),
            vec![-34, -33, -33]
        );
        assert_eq!(repartir_proportionnel(5, &[]), Vec::<i64>::new());
        for m in [1, 7, 999, 12_345] {
            assert_eq!(
                repartir_proportionnel(m, &[3, 5, 11, 2])
                    .iter()
                    .sum::<i64>(),
                m
            );
        }
    }

    #[test]
    fn moins_de_six_ans_au_premier_janvier() {
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
        assert!(moins_de_six_ans(d(2021, 3, 1), 2026));
        assert!(moins_de_six_ans(d(2020, 1, 2), 2026));
        assert!(!moins_de_six_ans(d(2020, 1, 1), 2026));
        assert!(!moins_de_six_ans(d(2015, 6, 1), 2026));
    }

    #[test]
    fn l_empreinte_change_si_un_montant_change() {
        let l = |m| {
            vec![LigneAttestationDto {
                rang: 1,
                eleve_id: None,
                eleve_libelle: None,
                categorie: "scolarite".into(),
                jour: None,
                montant_centimes: m,
            }]
        };
        let (f, a) = (
            Uuid::from_u128(1),
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        );
        assert_ne!(
            empreinte("AT000001", f, "paiement", None, a, a, 100, &l(100)),
            empreinte("AT000001", f, "paiement", None, a, a, 101, &l(101))
        );
        assert_eq!(
            empreinte("AT000001", f, "paiement", None, a, a, 100, &l(100)),
            empreinte("AT000001", f, "paiement", None, a, a, 100, &l(100))
        );
    }
}
