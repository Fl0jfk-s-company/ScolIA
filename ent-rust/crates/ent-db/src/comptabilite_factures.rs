//! Socle 48 (comptabilité), lot CG6 : **factures fournisseurs** et avoirs (`§11.4`, migration 2971).
//!
//! Dépôt (action `factures_fournisseurs.deposer`) : lignes figées, doublon bloquant (R-CG25), IBAN imprimé différent de l'IBAN validé
//! bloquant (R-CG26, l'IBAN imprimé ne sert jamais à payer), rapprochement à trois voies automatique avec la commande et ses
//! réceptions (ou rattachement au contrat). Un écart hors tolérance place la facture « à rapprocher » : un gestionnaire l'accepte avec
//! motif, ou ouvre un litige (la facture sort alors des échéances). Le **bon à payer** (`factures_fournisseurs.valider`) est donné par
//! une autre personne que le déposant (R-CG23), puis par la direction (`budget.voter`, une troisième personne) au-delà du seuil. Au
//! bon à payer final naît **une et une seule** écriture d'achat validée, l'engagement de la commande se consomme (ajusté et alerté en
//! cas d'écart de prix) et la commande se solde quand elle est facturée en totalité. La fusion de fournisseurs est dans
//! `comptabilite_fusions.rs`.

use crate::comptabilite::{entite_id, geste, valider_une};
use crate::comptabilite_commandes::{engagement_ajuster, engagement_consommer, solder};
use crate::comptabilite_demandes::{base_engagement, fournisseur_actif, introuvable};
use crate::comptabilite_fournisseurs::{compteur, jour_paris_db, parametres};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::paie_rh::{iban_masque, iban_valide};
use ent_auth::Action;
use ent_types::comptabilite::{FaitComptable, ImputationFait};
use ent_types::comptabilite_achats::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

fn texte(t: &Option<String>, max: usize, msg: &'static str) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() > max => Err(refus(msg)),
        Some(s) => Ok(Some(s.to_string())),
    }
}

fn motif_obligatoire(t: &Option<String>) -> Result<String, EntDbError> {
    texte(t, 300, "motif : 300 caractères au plus")?.ok_or_else(|| refus("motif obligatoire"))
}

/// Forme canonique d'une référence de facture : lettres et chiffres en majuscules (R-CG25).
fn normaliser_reference(r: &str) -> String {
    r.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

// ───────────────────────── Lecture ─────────────────────────

#[derive(sqlx::FromRow)]
struct FactureBrute {
    id: Uuid,
    numero: String,
    nature: String,
    facture_origine_id: Option<Uuid>,
    fournisseur_id: Uuid,
    fournisseur_numero: String,
    fournisseur_nom: String,
    commande_id: Option<Uuid>,
    contrat_id: Option<Uuid>,
    reference_fournisseur: String,
    date_facture: NaiveDate,
    date_echeance: NaiveDate,
    total_ht_centimes: i64,
    total_tva_centimes: i64,
    total_ttc_centimes: i64,
    iban_imprime_masque: Option<String>,
    piece_reference: Option<String>,
    etat: String,
    blocage_motif: Option<String>,
    blocage_detail: Option<String>,
    niveau_bap: String,
    depose_par_user_id: Uuid,
    depose_le: DateTime<Utc>,
    bap_1_par_user_id: Option<Uuid>,
    bap_1_le: Option<DateTime<Utc>>,
    bap_2_par_user_id: Option<Uuid>,
    bap_2_le: Option<DateTime<Utc>>,
    ecriture_id: Option<Uuid>,
    annulee_motif: Option<String>,
}

const COLONNES_FACTURE: &str = "f.id, f.numero, f.nature, f.facture_origine_id, f.fournisseur_id, fo.numero AS fournisseur_numero, fo.raison_sociale AS fournisseur_nom, \
     f.commande_id, f.contrat_id, f.reference_fournisseur, f.date_facture, f.date_echeance, f.total_ht_centimes, f.total_tva_centimes, f.total_ttc_centimes, \
     f.iban_imprime_masque, f.piece_reference, f.etat, f.blocage_motif, f.blocage_detail, f.niveau_bap, f.depose_par_user_id, f.depose_le, f.bap_1_par_user_id, \
     f.bap_1_le, f.bap_2_par_user_id, f.bap_2_le, f.ecriture_id, f.annulee_motif";

const SOURCE_FACTURE: &str =
    "FROM ent_cg_facture_fournisseur f JOIN ent_cg_fournisseur fo ON fo.etablissement_id = f.etablissement_id AND fo.id = f.fournisseur_id";

fn vers_facture(r: FactureBrute) -> FactureFournisseurDto {
    FactureFournisseurDto {
        id: r.id,
        numero: r.numero,
        nature: r.nature,
        facture_origine_id: r.facture_origine_id,
        fournisseur_id: r.fournisseur_id,
        fournisseur_numero: r.fournisseur_numero,
        fournisseur_nom: r.fournisseur_nom,
        commande_id: r.commande_id,
        contrat_id: r.contrat_id,
        reference_fournisseur: r.reference_fournisseur,
        date_facture: r.date_facture,
        date_echeance: r.date_echeance,
        total_ht_centimes: r.total_ht_centimes,
        total_tva_centimes: r.total_tva_centimes,
        total_ttc_centimes: r.total_ttc_centimes,
        iban_imprime_masque: r.iban_imprime_masque,
        piece_reference: r.piece_reference,
        etat: r.etat,
        blocage_motif: r.blocage_motif,
        blocage_detail: r.blocage_detail,
        niveau_bap: r.niveau_bap,
        depose_par_user_id: r.depose_par_user_id,
        depose_le: r.depose_le,
        bap_1_par_user_id: r.bap_1_par_user_id,
        bap_1_le: r.bap_1_le,
        bap_2_par_user_id: r.bap_2_par_user_id,
        bap_2_le: r.bap_2_le,
        ecriture_id: r.ecriture_id,
        annulee_motif: r.annulee_motif,
    }
}

async fn facture_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<FactureFournisseurDto, EntDbError> {
    let r: Option<FactureBrute> = sqlx::query_as(&format!(
        "SELECT {COLONNES_FACTURE} {SOURCE_FACTURE} WHERE f.etablissement_id = $1 AND f.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(vers_facture).ok_or_else(introuvable)
}

async fn detail(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<FactureDetailDto, EntDbError> {
    let facture = facture_dto(conn, etab, id).await?;
    let l: Vec<(Uuid, i32, String, i32, i64, i32, i64, i64, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT l.id, l.ordre::INT, l.designation, l.quantite, l.prix_unitaire_ht_centimes, l.tva_bp, l.total_ht_centimes, l.total_tva_centimes, k.numero, l.commande_ligne_id \
           FROM ent_cg_facture_fournisseur_ligne l JOIN ent_cg_compte k ON k.etablissement_id = l.etablissement_id AND k.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND l.facture_id = $2 ORDER BY l.ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let lignes = l
        .into_iter()
        .map(
            |(
                id,
                ordre,
                designation,
                quantite,
                pu,
                tva_bp,
                ht,
                tva,
                compte_numero,
                commande_ligne_id,
            )| LigneFactureDto {
                id,
                ordre,
                designation,
                quantite,
                prix_unitaire_ht_centimes: pu,
                tva_bp,
                total_ht_centimes: ht,
                total_tva_centimes: tva,
                compte_numero,
                commande_ligne_id,
            },
        )
        .collect();
    let p = parametres(conn, etab, entite).await?;
    let r: Option<(String, i64, i32, i32, Option<Uuid>, Option<DateTime<Utc>>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT resultat, ecart_prix_centimes, lignes_hors_commande, lignes_non_recues, accepte_par_user_id, accepte_le, accepte_motif, calcule_le \
           FROM ent_cg_rapprochement WHERE etablissement_id = $1 AND facture_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let rapprochement = r.map(
        |(resultat, ecart, hors, non_recues, par, le, motif, calcule_le)| {
            let tolerance = p
                .tolerance_ecart_centimes
                .max(facture.total_ht_centimes * i64::from(p.tolerance_ecart_pct_bp) / 10_000);
            RapprochementDto {
                dans_tolerance: ecart <= tolerance
                    && hors == 0
                    && non_recues == 0
                    && (facture.commande_id.is_some() || facture.contrat_id.is_some()),
                resultat,
                ecart_prix_centimes: ecart,
                lignes_hors_commande: hors,
                lignes_non_recues: non_recues,
                tolerance_centimes: tolerance,
                accepte_par_user_id: par,
                accepte_le: le,
                accepte_motif: motif,
                calcule_le,
            }
        },
    );
    let lits: Vec<(Uuid, String, Option<i64>, Uuid, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
        "SELECT id, motif, avoir_attendu_centimes, ouvert_par_user_id, ouvert_le, clos_le, resolution FROM ent_cg_litige \
          WHERE etablissement_id = $1 AND facture_id = $2 ORDER BY ouvert_le",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut litiges = Vec::new();
    for (lid, motif, avoir, par, ouvert_le, clos_le, resolution) in lits {
        let e: Vec<(Uuid, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT auteur_user_id, le, message FROM ent_cg_litige_echange WHERE etablissement_id = $1 AND litige_id = $2 ORDER BY le",
        )
        .bind(etab)
        .bind(lid)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        litiges.push(LitigeDto {
            id: lid,
            motif,
            avoir_attendu_centimes: avoir,
            ouvert_par_user_id: par,
            ouvert_le,
            clos_le,
            resolution,
            echanges: e
                .into_iter()
                .map(|(auteur_user_id, le, message)| EchangeLitigeDto {
                    auteur_user_id,
                    le,
                    message,
                })
                .collect(),
        });
    }
    let d: Vec<(String, Uuid, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT etape, par_user_id, le, motif FROM ent_cg_facture_decision WHERE etablissement_id = $1 AND facture_id = $2 ORDER BY le, id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let decisions = d
        .into_iter()
        .map(|(etape, par_user_id, le, motif)| DecisionFactureDto {
            etape,
            par_user_id,
            le,
            motif,
        })
        .collect();
    Ok(FactureDetailDto {
        facture,
        lignes,
        rapprochement,
        litiges,
        decisions,
    })
}

async fn decision(
    conn: &mut PgConnection,
    etab: Uuid,
    facture: Uuid,
    etape: &str,
    par: Uuid,
    le: DateTime<Utc>,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_cg_facture_decision (id, etablissement_id, facture_id, etape, par_user_id, le, motif) VALUES ($1, $2, $3, $4, $5, $6, $7)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(etape)
        .bind(par)
        .bind(le)
        .bind(motif)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

// ───────────────────────── Rapprochement à trois voies ─────────────────────────

struct Calcul {
    resultat: &'static str,
    rapprochable: bool,
}

/// Calcule (et enregistre) le rapprochement de la facture ; rend si elle peut passer « rapprochée » sans décision humaine.
async fn calculer_rapprochement(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    facture: Uuid,
    le: DateTime<Utc>,
) -> Result<Calcul, EntDbError> {
    let (commande, contrat, fournisseur, nature, ht): (Option<Uuid>, Option<Uuid>, Uuid, String, i64) = sqlx::query_as(
        "SELECT commande_id, contrat_id, fournisseur_id, nature, total_ht_centimes FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(facture)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let p = parametres(conn, etab, entite).await?;
    let tolerance = p
        .tolerance_ecart_centimes
        .max(ht * i64::from(p.tolerance_ecart_pct_bp) / 10_000);
    let (mut ecart, mut hors, mut non_recues) = (0i64, 0i32, 0i32);
    let resultat: &'static str;
    if nature == "avoir" {
        resultat = "sans_commande";
    } else if commande.is_some() {
        let lignes: Vec<(Option<Uuid>, i32, i64, i64)> = sqlx::query_as(
            "SELECT commande_ligne_id, quantite, prix_unitaire_ht_centimes, total_ht_centimes FROM ent_cg_facture_fournisseur_ligne WHERE etablissement_id = $1 AND facture_id = $2",
        )
        .bind(etab)
        .bind(facture)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut vues: Vec<Uuid> = Vec::new();
        for (cl, quantite, pu, total) in lignes {
            let Some(cl) = cl else {
                hors += 1;
                ecart += total;
                continue;
            };
            let (pu_c, conforme): (i64, i32) =
                sqlx::query_as("SELECT prix_unitaire_ht_centimes, quantite_conforme FROM ent_cg_commande_ligne WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(cl)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
            ecart += (pu - pu_c).abs() * i64::from(quantite);
            if !vues.contains(&cl) {
                vues.push(cl);
                let facture_cumul: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(sum(l.quantite), 0)::BIGINT FROM ent_cg_facture_fournisseur_ligne l JOIN ent_cg_facture_fournisseur f \
                       ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id \
                      WHERE l.etablissement_id = $1 AND l.commande_ligne_id = $2 AND f.nature = 'facture' AND f.etat <> 'annulee'",
                )
                .bind(etab)
                .bind(cl)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                if facture_cumul > i64::from(conforme) {
                    non_recues += 1;
                }
            }
        }
        resultat = if ecart <= tolerance && hors == 0 && non_recues == 0 {
            "conforme"
        } else {
            "ecart"
        };
    } else if let Some(ct) = contrat {
        let (f_ct, etat_ct): (Uuid, String) = sqlx::query_as("SELECT fournisseur_id, etat FROM ent_cg_contrat WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(ct)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let proche: Option<i64> = sqlx::query_scalar(
            "SELECT min(abs(montant_ht_centimes - $3))::BIGINT FROM ent_cg_contrat_echeance WHERE etablissement_id = $1 AND contrat_id = $2 AND etat <> 'annulee'",
        )
        .bind(etab)
        .bind(ct)
        .bind(ht)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        ecart = proche.unwrap_or(ht);
        if f_ct != fournisseur || etat_ct != "actif" {
            hors += 1;
        }
        resultat = "sans_commande";
    } else {
        resultat = "sans_commande";
    }
    let rapprochable = match (nature.as_str(), commande.is_some(), contrat.is_some()) {
        ("avoir", _, _) => true,
        (_, true, _) => resultat == "conforme",
        (_, false, true) => ecart <= tolerance && hors == 0,
        _ => false,
    };
    sqlx::query(
        "INSERT INTO ent_cg_rapprochement (id, etablissement_id, facture_id, resultat, ecart_prix_centimes, lignes_hors_commande, lignes_non_recues, calcule_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (etablissement_id, facture_id) DO UPDATE SET resultat = EXCLUDED.resultat, ecart_prix_centimes = EXCLUDED.ecart_prix_centimes, \
            lignes_hors_commande = EXCLUDED.lignes_hors_commande, lignes_non_recues = EXCLUDED.lignes_non_recues, calcule_le = EXCLUDED.calcule_le, \
            accepte_par_user_id = NULL, accepte_le = NULL, accepte_motif = NULL",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(facture)
    .bind(resultat)
    .bind(ecart)
    .bind(hors)
    .bind(non_recues)
    .bind(le)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(Calcul {
        resultat,
        rapprochable,
    })
}

// ───────────────────────── Écritures ─────────────────────────

/// Schéma d'écriture de l'avoir fournisseur, posé à la demande pour les entités qui ne l'ont pas (le plan livré ne l'a pas).
async fn assurer_schema_avoir(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_schema WHERE etablissement_id = $1 AND entite_id = $2 AND type_fait = 'avoir_fournisseur')")
        .bind(etab)
        .bind(entite)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if existe {
        return Ok(());
    }
    let tva: Uuid = sqlx::query_scalar("SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = '445660'")
        .bind(etab)
        .bind(entite)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("compte 445660 absent du plan : avoir impossible à comptabiliser"))?;
    let sid = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_schema (id, etablissement_id, entite_id, type_fait, libelle, journal_type, version, du, cree_le) \
         VALUES ($1, $2, $3, 'avoir_fournisseur', 'Avoir fournisseur', 'achats', 1, DATE '2000-01-01', $4)",
    )
    .bind(sid)
    .bind(etab)
    .bind(entite)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (ordre, role, sens, source, compte, optionnel) in [
        (1i16, "ttc", "D", "tiers", None, false),
        (2, "ht", "C", "fait", None, false),
        (3, "tva", "C", "fixe", Some(tva), true),
    ] {
        sqlx::query(
            "INSERT INTO ent_cg_schema_ligne (id, etablissement_id, schema_id, ordre, role_montant, sens, source_compte, compte_id, optionnel) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(sid)
        .bind(ordre)
        .bind(role)
        .bind(sens)
        .bind(source)
        .bind(compte)
        .bind(optionnel)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Écritures d'achat de la facture (charge, immobilisation ou avoir), validées dans la foulée ; rend (écriture, écriture d'immobilisation).
async fn comptabiliser_facture(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    actor: Uuid,
    f: &FactureFournisseurDto,
    le: DateTime<Utc>,
) -> Result<(Uuid, Option<Uuid>), EntDbError> {
    let regime: String = sqlx::query_scalar(
        "SELECT tva_regime FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let tiers: Uuid = sqlx::query_scalar(
        "SELECT tiers_id FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(f.fournisseur_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let lignes: Vec<(String, i16, i64, i64)> = sqlx::query_as(
        "SELECT k.numero, k.classe, l.total_ht_centimes, l.total_tva_centimes FROM ent_cg_facture_fournisseur_ligne l \
           JOIN ent_cg_compte k ON k.etablissement_id = l.etablissement_id AND k.id = l.compte_id WHERE l.etablissement_id = $1 AND l.facture_id = $2 ORDER BY l.ordre",
    )
    .bind(etab)
    .bind(f.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let recuperable = regime == "recuperable";
    let mut faits: Vec<(&'static str, Vec<ImputationFait>)> = Vec::new();
    for (type_fait, classe) in [
        (
            if f.nature == "avoir" {
                "avoir_fournisseur"
            } else {
                "facture_fournisseur_charge"
            },
            6i16,
        ),
        ("facture_fournisseur_immobilisation", 2),
    ] {
        let part: Vec<&(String, i16, i64, i64)> = lignes.iter().filter(|l| l.1 == classe).collect();
        if part.is_empty() {
            continue;
        }
        if classe == 2 && f.nature == "avoir" {
            return Err(conflit("avoir sur immobilisation : écriture manuelle"));
        }
        let mut imp: Vec<ImputationFait> = Vec::new();
        let (mut ttc, mut tva_tot) = (0i64, 0i64);
        for (numero, _, ht, tva) in &part {
            ttc += ht + tva;
            tva_tot += tva;
            imp.push(ImputationFait {
                role: "ht".into(),
                montant_centimes: base_engagement(
                    if recuperable {
                        "recuperable"
                    } else {
                        "non_recuperable"
                    },
                    *ht,
                    *tva,
                ),
                compte_numero: Some(numero.clone()),
                tiers_id: None,
            });
        }
        if recuperable && tva_tot > 0 {
            imp.push(ImputationFait {
                role: "tva".into(),
                montant_centimes: tva_tot,
                compte_numero: None,
                tiers_id: None,
            });
        }
        imp.push(ImputationFait {
            role: "ttc".into(),
            montant_centimes: ttc,
            compte_numero: None,
            tiers_id: if classe == 6 { Some(tiers) } else { None },
        });
        faits.push((type_fait, imp));
    }
    if f.nature == "avoir" {
        assurer_schema_avoir(conn, etab, entite, le).await?;
    }
    let mut ids: Vec<Uuid> = Vec::new();
    for (type_fait, imputations) in faits {
        let fait = FaitComptable {
            type_fait: type_fait.into(),
            fait_id: f.id,
            version: 1,
            date_fait: f.date_facture,
            date_piece: Some(f.date_facture),
            piece_ref: Some(f.numero.clone()),
            libelle: format!(
                "{} {} {}",
                if f.nature == "avoir" {
                    "Avoir"
                } else {
                    "Facture"
                },
                f.fournisseur_nom,
                f.reference_fournisseur
            )
            .chars()
            .take(200)
            .collect(),
            journal_code: None,
            parallele: false,
            imputations,
        };
        let e = ent
            .cg_comptabiliser_conn(conn, etab, actor, &fait, false, le)
            .await?;
        // L'échéance de la facture suit la ligne fournisseur (401) : le prévisionnel de trésorerie la lit sur le grand livre.
        sqlx::query(
            "UPDATE ent_cg_ecriture_ligne l SET echeance = $3 FROM ent_cg_compte c \
              WHERE l.etablissement_id = $1 AND l.ecriture_id = $2 AND c.etablissement_id = l.etablissement_id \
                AND c.id = l.compte_id AND c.numero LIKE '401%'",
        )
        .bind(etab)
        .bind(e.id)
        .bind(f.date_echeance)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        valider_une(conn, etab, actor, e.id, le).await?;
        ids.push(e.id);
    }
    let premier = *ids
        .first()
        .ok_or_else(|| refus("facture sans ligne comptabilisable"))?;
    Ok((premier, ids.get(1).copied()))
}

/// Consomme l'engagement de la commande à la facture (ajusté si le prix a changé), puis solde la commande facturée en totalité.
async fn consommer_engagement(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    actor: Uuid,
    f: &FactureFournisseurDto,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let Some(commande) = f.commande_id else {
        return Ok(());
    };
    if f.nature != "facture" {
        return Ok(());
    }
    let regime: String = sqlx::query_scalar(
        "SELECT tva_regime FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let l: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "SELECT compte_id, total_ht_centimes, total_tva_centimes FROM ent_cg_facture_fournisseur_ligne WHERE etablissement_id = $1 AND facture_id = $2",
    )
    .bind(etab)
    .bind(f.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut par_compte: BTreeMap<Uuid, i64> = BTreeMap::new();
    for (c, ht, tva) in l {
        *par_compte.entry(c).or_insert(0) += base_engagement(&regime, ht, tva);
    }
    for (compte, base) in par_compte {
        let courant: Option<i64> = sqlx::query_scalar(
            "SELECT montant_courant_centimes FROM ent_cg_engagement WHERE etablissement_id = $1 AND commande_id = $2 AND compte_id = $3 AND libere_le IS NULL",
        )
        .bind(etab)
        .bind(commande)
        .bind(compte)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some(courant) = courant else { continue };
        if base > courant {
            engagement_ajuster(
                conn,
                etab,
                entite,
                commande,
                compte,
                base,
                "écart de prix à la facture",
                actor,
                le,
            )
            .await?;
        }
        engagement_consommer(conn, etab, commande, compte, base, actor, le).await?;
    }
    let (etat, total_ttc): (String, i64) =
        sqlx::query_as("SELECT etat, total_ht_centimes + total_tva_centimes FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(commande)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    let facture_avant: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(total_ttc_centimes), 0)::BIGINT FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND commande_id = $2 AND nature = 'facture' \
            AND etat IN ('bon_a_payer', 'payee') AND id <> $3",
    )
    .bind(etab)
    .bind(commande)
    .bind(f.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if etat != "close" && etat != "annulee" && facture_avant + f.total_ttc_centimes >= total_ttc {
        solder(
            conn,
            etab,
            entite,
            actor,
            commande,
            "Facturée en totalité",
            le,
        )
        .await?;
    }
    Ok(())
}

// ───────────────────────── Services ─────────────────────────

struct LigneResolueFacture {
    designation: String,
    quantite: i32,
    pu: i64,
    tva_bp: i32,
    ht: i64,
    tva: i64,
    compte: Uuid,
    commande_ligne: Option<Uuid>,
}

impl PgEnt {
    async fn facture_a_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, a).await
    }

    /// Dépose une facture ou un avoir fournisseur (`factures_fournisseurs.deposer`).
    pub async fn cg_deposer_facture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DeposerFactureBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursDeposer])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = self
            .deposer_facture_conn(&mut tx, etab, actor, b, maintenant)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Dépôt d'une facture dans la transaction de l'appelant (validation d'une pièce : tout ou rien). L'appelant a déjà exigé
    /// `factures_fournisseurs.deposer` et pose l'établissement sur la connexion.
    pub(crate) async fn deposer_facture_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        b: &DeposerFactureBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        let nature = b.nature.as_deref().unwrap_or("facture");
        if nature != "facture" && nature != "avoir" {
            return Err(refus("nature : facture ou avoir"));
        }
        let reference = b.reference_fournisseur.trim();
        let ref_norm = normaliser_reference(reference);
        if reference.is_empty() || reference.chars().count() > 80 || ref_norm.is_empty() {
            return Err(refus("référence de la facture : 1 à 80 caractères"));
        }
        if b.lignes.is_empty() || b.lignes.len() > 300 {
            return Err(refus("une facture a de 1 à 300 lignes"));
        }
        if nature == "avoir" && (b.facture_origine_id.is_none() || b.commande_id.is_some()) {
            return Err(refus(
                "un avoir se rattache à sa facture d'origine, pas à une commande",
            ));
        }
        if nature == "facture" && b.facture_origine_id.is_some() {
            return Err(refus("seul un avoir a une facture d'origine"));
        }
        if b.commande_id.is_some() && b.contrat_id.is_some() {
            return Err(refus(
                "une facture se rattache à une commande ou à un contrat, pas aux deux",
            ));
        }
        let piece = texte(
            &b.piece_reference,
            160,
            "référence de la pièce : 160 caractères au plus",
        )?;
        let iban = match b
            .iban_imprime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(s) => Some(iban_valide(s).map_err(refus)?),
        };
        let entite = entite_id(conn, etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_facture:' || $1::TEXT, 0))")
            .bind(b.fournisseur_id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        fournisseur_actif(conn, etab, b.fournisseur_id).await?;
        let jour = jour_paris_db(conn, maintenant).await?;
        if b.date_facture > jour {
            return Err(refus("la date de la facture n'est pas dans le futur"));
        }
        let (delai, fin_de_mois): (i32, bool) = sqlx::query_as("SELECT delai_reglement_jours, fin_de_mois FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(b.fournisseur_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let echeance = match b.date_echeance {
            Some(e) => e,
            None => {
                let d = b.date_facture + Duration::days(i64::from(delai));
                if fin_de_mois {
                    let (a, m) = if d.month() == 12 {
                        (d.year() + 1, 1)
                    } else {
                        (d.year(), d.month() + 1)
                    };
                    NaiveDate::from_ymd_opt(a, m, 1)
                        .map(|p| p - Duration::days(1))
                        .unwrap_or(d)
                } else {
                    d
                }
            }
        };
        if echeance < b.date_facture {
            return Err(refus("l'échéance n'est pas antérieure à la facture"));
        }
        // Commande et lignes.
        if let Some(c) = b.commande_id {
            let l: Option<(Uuid, String)> = sqlx::query_as("SELECT fournisseur_id, etat FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3")
                .bind(etab)
                .bind(c)
                .bind(entite)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
            let (f, etat) = l.ok_or_else(introuvable)?;
            if f != b.fournisseur_id {
                return Err(conflit("la commande est celle d'un autre fournisseur"));
            }
            if etat == "annulee" {
                return Err(conflit("commande annulée"));
            }
        }
        if let Some(ct) = b.contrat_id {
            let f: Uuid = sqlx::query_scalar("SELECT fournisseur_id FROM ent_cg_contrat WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3")
                .bind(etab)
                .bind(ct)
                .bind(entite)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
            if f != b.fournisseur_id {
                return Err(conflit("le contrat est celui d'un autre fournisseur"));
            }
        }
        let mut lignes: Vec<LigneResolueFacture> = Vec::new();
        for l in &b.lignes {
            let designation = l.designation.trim();
            if designation.is_empty() || designation.chars().count() > 200 {
                return Err(refus("désignation : 1 à 200 caractères"));
            }
            if !(1..=1_000_000).contains(&l.quantite)
                || !(0..=100_000_000_000).contains(&l.prix_unitaire_ht_centimes)
            {
                return Err(refus(
                    "quantité de 1 à 1 000 000, prix de 0 à 1 milliard d'euros",
                ));
            }
            let tva_bp = l.tva_bp.unwrap_or(2000);
            if !(0..=3000).contains(&tva_bp) {
                return Err(refus("taux de TVA : de 0 à 30 %"));
            }
            let ht = i64::from(l.quantite) * l.prix_unitaire_ht_centimes;
            let (compte, commande_ligne) = match l.commande_ligne_id {
                Some(cl) => {
                    let c = b
                        .commande_id
                        .ok_or_else(|| refus("ligne de commande sans commande"))?;
                    let compte: Uuid = sqlx::query_scalar("SELECT compte_id FROM ent_cg_commande_ligne WHERE etablissement_id = $1 AND id = $2 AND commande_id = $3")
                        .bind(etab)
                        .bind(cl)
                        .bind(c)
                        .fetch_optional(&mut *conn)
                        .await
                        .map_err(db)?
                        .ok_or_else(|| refus("ligne étrangère à la commande"))?;
                    (compte, Some(cl))
                }
                None => {
                    let n = l
                        .compte_numero
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| refus("compte d'imputation obligatoire hors commande"))?;
                    let compte: Uuid = sqlx::query_scalar("SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif AND classe IN (2, 6)")
                        .bind(etab)
                        .bind(entite)
                        .bind(n)
                        .fetch_optional(&mut *conn)
                        .await
                        .map_err(db)?
                        .ok_or_else(|| refus("compte d'imputation inconnu, inactif ou ni charge (6) ni immobilisation (2)"))?;
                    (compte, None)
                }
            };
            lignes.push(LigneResolueFacture {
                designation: designation.to_string(),
                quantite: l.quantite,
                pu: l.prix_unitaire_ht_centimes,
                tva_bp,
                ht,
                tva: crate::comptabilite_demandes::tva_de(ht, tva_bp),
                compte,
                commande_ligne,
            });
        }
        let ht: i64 = lignes.iter().map(|l| l.ht).sum();
        let tva: i64 = lignes.iter().map(|l| l.tva).sum();
        if ht <= 0 || ht > 100_000_000_000 {
            return Err(refus("total HT : de 0,01 € à 1 milliard d'euros"));
        }
        let ttc = ht + tva;
        // Avoir : jamais supérieur à ce qui reste de la facture d'origine.
        if let Some(o) = b.facture_origine_id {
            let (f, nat, etat, total): (Uuid, String, String, i64) = sqlx::query_as(
                "SELECT fournisseur_id, nature, etat, total_ttc_centimes FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
            )
            .bind(etab)
            .bind(o)
            .bind(entite)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
            if f != b.fournisseur_id || nat != "facture" || etat == "annulee" {
                return Err(conflit("facture d'origine : du même fournisseur, non annulée, et une facture (pas un avoir)"));
            }
            let deja: i64 = sqlx::query_scalar(
                "SELECT COALESCE(sum(total_ttc_centimes), 0)::BIGINT FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND facture_origine_id = $2 AND etat <> 'annulee'",
            )
            .bind(etab)
            .bind(o)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if ttc > total - deja {
                return Err(conflit(
                    "avoir supérieur au restant de la facture d'origine",
                ));
            }
        }
        // Doublon (R-CG25) puis IBAN imprimé (R-CG26).
        let doublon: Option<String> = sqlx::query_scalar(
            "SELECT numero FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND fournisseur_id = $2 AND nature = $3 AND etat <> 'annulee' \
                AND (reference_normalisee = $4 OR (date_facture = $5 AND total_ttc_centimes = $6)) ORDER BY depose_le LIMIT 1",
        )
        .bind(etab)
        .bind(b.fournisseur_id)
        .bind(nature)
        .bind(&ref_norm)
        .bind(b.date_facture)
        .bind(ttc)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (iban_masque_v, iban_empreinte) = match &iban {
            Some(i) => (
                Some(iban_masque(i)),
                Some(
                    ent_auth::SecretBox::from_env()?
                        .hmac_hex("fournisseur-iban-v1", i.as_bytes())?,
                ),
            ),
            None => (None, None),
        };
        let mut blocage: Option<(&'static str, String)> =
            doublon.map(|n| ("doublon", format!("doublon probable de {n}")));
        if blocage.is_none() {
            if let Some(emp) = &iban_empreinte {
                let connu: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'valide' AND iban_empreinte = $3)",
                )
                .bind(etab)
                .bind(b.fournisseur_id)
                .bind(emp)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                if !connu {
                    blocage = Some(("iban_different", "l'IBAN imprimé n'est pas l'IBAN validé du fournisseur (jamais utilisé pour payer)".into()));
                }
            }
        }
        let annee = jour.year();
        let n = compteur(
            conn,
            etab,
            entite,
            &format!(
                "{}:{annee}",
                if nature == "avoir" {
                    "avoir_fournisseur"
                } else {
                    "facture_fournisseur"
                }
            ),
        )
        .await?;
        let numero = format!(
            "{}-{annee}-{n:05}",
            if nature == "avoir" { "AVF" } else { "FF" }
        );
        let id = Uuid::new_v4();
        let seuil = parametres(conn, etab, entite)
            .await?
            .seuil_direction_centimes;
        sqlx::query(
            "INSERT INTO ent_cg_facture_fournisseur (id, etablissement_id, entite_id, numero, nature, facture_origine_id, fournisseur_id, commande_id, contrat_id, \
                reference_fournisseur, reference_normalisee, date_facture, date_echeance, total_ht_centimes, total_tva_centimes, total_ttc_centimes, iban_imprime_masque, \
                iban_imprime_empreinte, piece_reference, etat, blocage_motif, blocage_detail, niveau_bap, depose_par_user_id, depose_le, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $25)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(nature)
        .bind(b.facture_origine_id)
        .bind(b.fournisseur_id)
        .bind(b.commande_id)
        .bind(b.contrat_id)
        .bind(reference)
        .bind(&ref_norm)
        .bind(b.date_facture)
        .bind(echeance)
        .bind(ht)
        .bind(tva)
        .bind(ttc)
        .bind(&iban_masque_v)
        .bind(&iban_empreinte)
        .bind(&piece)
        .bind(if blocage.is_some() { "bloquee" } else { "a_rapprocher" })
        .bind(blocage.as_ref().map(|b| b.0))
        .bind(blocage.as_ref().map(|b| b.1.clone()))
        .bind(if ttc > seuil { "direction" } else { "comptable" })
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        for (i, l) in lignes.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_cg_facture_fournisseur_ligne (id, etablissement_id, facture_id, ordre, designation, quantite, prix_unitaire_ht_centimes, tva_bp, \
                    total_ht_centimes, total_tva_centimes, compte_id, commande_ligne_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
            .bind(&l.designation)
            .bind(l.quantite)
            .bind(l.pu)
            .bind(l.tva_bp)
            .bind(l.ht)
            .bind(l.tva)
            .bind(l.compte)
            .bind(l.commande_ligne)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        decision(
            conn,
            etab,
            id,
            "depot",
            actor,
            maintenant,
            blocage.as_ref().map(|b| b.1.as_str()),
        )
        .await?;
        geste(
            conn,
            etab,
            actor,
            "facture_fournisseur_deposee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let calcul = calculer_rapprochement(conn, etab, entite, id, maintenant).await?;
        if blocage.is_none() && calcul.rapprochable {
            sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'rapprochee', maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(maintenant)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            decision(
                conn,
                etab,
                id,
                "rapprochement",
                actor,
                maintenant,
                Some(calcul.resultat),
            )
            .await?;
            self.cg_apres_decision(conn, etab, id, "rapprochement", actor, maintenant)
                .await?;
        }
        detail(conn, etab, entite, id).await
    }

    async fn peut_lire_factures(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        for a in [
            Action::FacturesFournisseursDeposer,
            Action::FacturesFournisseursGerer,
            Action::FacturesFournisseursValider,
            Action::BudgetVoter,
        ] {
            if self.facture_a_droit(etab, actor, role, a).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub async fn cg_factures_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreFactures,
    ) -> Result<Vec<FactureFournisseurDto>, EntDbError> {
        if !self.peut_lire_factures(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        if f.etat.as_deref().is_some_and(|e| {
            ![
                "a_rapprocher",
                "rapprochee",
                "bloquee",
                "litige",
                "bon_a_payer_1",
                "bon_a_payer",
                "payee",
                "annulee",
            ]
            .contains(&e)
        }) {
            return Err(refus("état inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<FactureBrute> = sqlx::query_as(&format!(
            "SELECT {COLONNES_FACTURE} {SOURCE_FACTURE} WHERE f.etablissement_id = $1 AND ($2::text IS NULL OR f.etat = $2) AND ($3::uuid IS NULL OR f.fournisseur_id = $3) \
              ORDER BY f.depose_le DESC, f.numero DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(&f.etat)
        .bind(f.fournisseur_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vers_facture).collect())
    }

    pub async fn cg_facture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<FactureDetailDto, EntDbError> {
        if !self.peut_lire_factures(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Facture verrouillée : (état, déposant, niveau, bap_1, total TTC).
    async fn facture_verrouillee(
        conn: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
        id: Uuid,
    ) -> Result<(String, Uuid, Option<Uuid>), EntDbError> {
        sqlx::query_as("SELECT etat, depose_par_user_id, bap_1_par_user_id FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .bind(entite)
            .fetch_optional(conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)
    }

    /// Recalcule le rapprochement d'une facture « à rapprocher » (après une réception ou un avoir) ; elle passe « rapprochée » si elle est conforme.
    pub async fn cg_rapprocher_facture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursGerer])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, _, _) = Self::facture_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "a_rapprocher" {
            return Err(conflit(
                "seule une facture « à rapprocher » se rapproche à nouveau",
            ));
        }
        let calcul = calculer_rapprochement(&mut tx, etab, entite, id, maintenant).await?;
        if calcul.rapprochable {
            sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'rapprochee', maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            decision(
                &mut tx,
                etab,
                id,
                "rapprochement",
                actor,
                maintenant,
                Some(calcul.resultat),
            )
            .await?;
            self.cg_apres_decision(&mut tx, etab, id, "rapprochement", actor, maintenant)
                .await?;
            geste(
                &mut tx,
                etab,
                actor,
                "facture_fournisseur_rapprochee",
                Some(id),
                None,
                maintenant,
            )
            .await?;
        }
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Accepte l'écart d'une facture « à rapprocher » (motif obligatoire) : elle passe « rapprochée ».
    pub async fn cg_accepter_ecart_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursGerer])
            .await?;
        let motif = motif_obligatoire(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, _, _) = Self::facture_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "a_rapprocher" {
            return Err(conflit(
                "seule une facture « à rapprocher » s'accepte avec son écart",
            ));
        }
        sqlx::query("UPDATE ent_cg_rapprochement SET accepte_par_user_id = $3, accepte_le = $4, accepte_motif = $5 WHERE etablissement_id = $1 AND facture_id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'rapprochee', maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        decision(
            &mut tx,
            etab,
            id,
            "acceptation_ecart",
            actor,
            maintenant,
            Some(&motif),
        )
        .await?;
        self.cg_apres_decision(&mut tx, etab, id, "acceptation_ecart", actor, maintenant)
            .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "facture_fournisseur_rapprochee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Débloque une facture bloquée (doublon écarté, IBAN imprimé expliqué) : motif obligatoire, une autre personne que le déposant.
    pub async fn cg_debloquer_facture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursValider])
            .await?;
        let motif = motif_obligatoire(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, depose, _) = Self::facture_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "bloquee" {
            return Err(conflit("la facture n'est pas bloquée"));
        }
        if crate::individu::meme_individu(&mut tx, etab, depose, actor).await? {
            return Err(conflit(
                "le déposant ne débloque pas sa propre facture (R-CG23)",
            ));
        }
        let calcul = calculer_rapprochement(&mut tx, etab, entite, id, maintenant).await?;
        sqlx::query(
            "UPDATE ent_cg_facture_fournisseur SET etat = CASE WHEN $3 THEN 'rapprochee' ELSE 'a_rapprocher' END, blocage_motif = NULL, blocage_detail = NULL, maj_le = $4 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(calcul.rapprochable)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        decision(
            &mut tx,
            etab,
            id,
            "deblocage",
            actor,
            maintenant,
            Some(&motif),
        )
        .await?;
        self.cg_apres_decision(&mut tx, etab, id, "deblocage", actor, maintenant)
            .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "facture_fournisseur_debloquee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Ouvre un litige : la facture sort des échéances payables jusqu'à sa clôture.
    pub async fn cg_ouvrir_litige_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &OuvrirLitigeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursGerer])
            .await?;
        let motif = texte(
            &Some(b.motif.clone()),
            500,
            "motif : 500 caractères au plus",
        )?
        .ok_or_else(|| refus("motif obligatoire"))?;
        if b.avoir_attendu_centimes.is_some_and(|a| a <= 0) {
            return Err(refus("avoir attendu : montant positif"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, _, _) = Self::facture_verrouillee(&mut tx, etab, entite, id).await?;
        if !["a_rapprocher", "rapprochee", "bloquee", "bon_a_payer_1"].contains(&etat.as_str()) {
            return Err(conflit("litige impossible dans cet état (après le bon à payer final, on corrige par un avoir)"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_litige (id, etablissement_id, facture_id, motif, avoir_attendu_centimes, ouvert_par_user_id, ouvert_le) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .bind(b.avoir_attendu_centimes)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'litige', etat_avant_litige = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&etat)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        decision(&mut tx, etab, id, "litige", actor, maintenant, Some(&motif)).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "litige_ouvert",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Ajoute un échange au litige ouvert de la facture.
    pub async fn cg_echange_litige_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &EchangeLitigeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursGerer])
            .await?;
        let message = texte(
            &Some(b.message.clone()),
            1000,
            "message : 1 000 caractères au plus",
        )?
        .ok_or_else(|| refus("message obligatoire"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let lit: Uuid = sqlx::query_scalar("SELECT id FROM ent_cg_litige WHERE etablissement_id = $1 AND facture_id = $2 AND clos_le IS NULL")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| conflit("aucun litige ouvert sur cette facture"))?;
        sqlx::query("INSERT INTO ent_cg_litige_echange (id, etablissement_id, litige_id, auteur_user_id, le, message) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lit)
            .bind(actor)
            .bind(maintenant)
            .bind(&message)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Clôt le litige : la facture retrouve son état d'avant, à rapprocher de nouveau si le litige a changé les montants attendus.
    pub async fn cg_clore_litige_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ClorreLitigeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursGerer])
            .await?;
        if !["avoir", "accord", "maintenue"].contains(&b.resolution.as_str()) {
            return Err(refus("résolution : avoir, accord ou maintenue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, _, _) = Self::facture_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "litige" {
            return Err(conflit("la facture n'est pas en litige"));
        }
        let lit: Uuid = sqlx::query_scalar("SELECT id FROM ent_cg_litige WHERE etablissement_id = $1 AND facture_id = $2 AND clos_le IS NULL FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(m) = texte(&b.message, 1000, "message : 1 000 caractères au plus")? {
            sqlx::query("INSERT INTO ent_cg_litige_echange (id, etablissement_id, litige_id, auteur_user_id, le, message) VALUES ($1, $2, $3, $4, $5, $6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(lit)
                .bind(actor)
                .bind(maintenant)
                .bind(m)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query("UPDATE ent_cg_litige SET clos_par_user_id = $3, clos_le = $4, resolution = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lit)
            .bind(actor)
            .bind(maintenant)
            .bind(&b.resolution)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_cg_facture_fournisseur SET etat = COALESCE(etat_avant_litige, 'a_rapprocher'), etat_avant_litige = NULL, maj_le = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        decision(
            &mut tx,
            etab,
            id,
            "fin_litige",
            actor,
            maintenant,
            Some(&b.resolution),
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "litige_clos",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule une facture non encore au bon à payer final (motif obligatoire) ; après, on corrige par un avoir.
    pub async fn cg_annuler_facture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::FacturesFournisseursGerer])
            .await?;
        let motif = motif_obligatoire(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, _, _) = Self::facture_verrouillee(&mut tx, etab, entite, id).await?;
        if ![
            "a_rapprocher",
            "rapprochee",
            "bloquee",
            "litige",
            "bon_a_payer_1",
        ]
        .contains(&etat.as_str())
        {
            return Err(conflit("facture au bon à payer final, payée ou déjà annulée : elle se corrige par un avoir"));
        }
        sqlx::query("UPDATE ent_cg_litige SET clos_par_user_id = $3, clos_le = $4, resolution = 'accord' WHERE etablissement_id = $1 AND facture_id = $2 AND clos_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'annulee', annulee_motif = $3, etat_avant_litige = NULL, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        decision(
            &mut tx,
            etab,
            id,
            "annulation",
            actor,
            maintenant,
            Some(&motif),
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "facture_fournisseur_annulee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Après une décision qui change l'état d'une facture fournisseur : remet à jour l'à-faire (comptable, direction) et prévient
    /// par le service de notifications (ENT, e-mail, push) ceux qui doivent agir ou être informés. Texte neutre : ni fournisseur ni
    /// montant. Dans la transaction de la décision ; idempotent (clé métier par facture, étape et instant).
    async fn cg_apres_decision(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        facture: Uuid,
        etape: &str,
        par: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        use crate::afaire::MotifClotureAfaire;
        use crate::notif_modules::{notifier_comptes, Avis};
        for code in ["compta.bap_comptable", "compta.bap_direction"] {
            crate::afaire_service::resynchroniser_objet(
                conn,
                etab,
                code,
                facture,
                MotifClotureAfaire::SansObjet,
                Some(par),
                maintenant,
            )
            .await?;
        }
        let r: Option<(String, Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT etat, depose_par_user_id, bap_1_par_user_id FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(facture)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some((etat, depose, bap_1)) = r else {
            return Ok(());
        };
        let cle = format!("compta:{facture}:{etape}:{}", maintenant.timestamp_micros());
        match (etape, etat.as_str()) {
            ("rapprochement" | "acceptation_ecart" | "deblocage", "rapprochee") => {
                let comptes: Vec<Uuid> = self
                    .porteurs_du_droit_conn(conn, etab, Action::FacturesFournisseursValider)
                    .await?
                    .into_iter()
                    .filter(|u| *u != depose)
                    .collect();
                let avis = Avis {
                    etablissement_id: etab,
                    kind: "compta.bap_a_donner",
                    titre: "Facture fournisseur à valider",
                    corps: "Une facture fournisseur attend votre bon à payer. Elle figure dans « À faire ».",
                    eleve_id: None,
                    objet_id: facture,
                    cle,
                };
                notifier_comptes(conn, &avis, &comptes).await?;
            }
            ("bon_a_payer_1", "bon_a_payer_1") => {
                let comptes: Vec<Uuid> = self
                    .porteurs_du_droit_conn(conn, etab, Action::BudgetVoter)
                    .await?
                    .into_iter()
                    .filter(|u| Some(*u) != bap_1 && *u != depose)
                    .collect();
                let avis = Avis {
                    etablissement_id: etab,
                    kind: "compta.bap_direction",
                    titre: "Bon à payer de la direction",
                    corps: "Une facture fournisseur au-delà du seuil attend le bon à payer de la direction. Elle figure dans « À faire ».",
                    eleve_id: None,
                    objet_id: facture,
                    cle,
                };
                notifier_comptes(conn, &avis, &comptes).await?;
            }
            ("bon_a_payer_1" | "bon_a_payer_2", "bon_a_payer") => {
                let avis = Avis {
                    etablissement_id: etab,
                    kind: "compta.bap_donne",
                    titre: "Bon à payer donné",
                    corps: "Une facture fournisseur que vous avez déposée a reçu le bon à payer : elle peut être payée.",
                    eleve_id: None,
                    objet_id: facture,
                    cle,
                };
                notifier_comptes(conn, &avis, &[depose]).await?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Bon à payer : par le comptable (`factures_fournisseurs.valider`), puis par la direction (`budget.voter`) au-delà du seuil. Jamais
    /// par le déposant, jamais deux fois par la même personne (R-CG23). Le bon à payer final crée l'écriture d'achat validée.
    pub async fn cg_bon_a_payer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FactureDetailDto, EntDbError> {
        if !self
            .facture_a_droit(etab, actor, role, Action::FacturesFournisseursValider)
            .await?
            && !self
                .facture_a_droit(etab, actor, role, Action::BudgetVoter)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, depose, bap_1) = Self::facture_verrouillee(&mut tx, etab, entite, id).await?;
        let droit = if etat == "bon_a_payer_1" {
            Action::BudgetVoter
        } else {
            Action::FacturesFournisseursValider
        };
        if !self.facture_a_droit(etab, actor, role, droit).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "rapprochee" && etat != "bon_a_payer_1" {
            return Err(conflit(
                "seule une facture rapprochée (hors litige, hors blocage) reçoit le bon à payer",
            ));
        }
        if crate::individu::meme_individu(&mut tx, etab, depose, actor).await? {
            return Err(conflit("le déposant ne donne pas le bon à payer (R-CG23)"));
        }
        let f = facture_dto(&mut tx, etab, id).await?;
        fournisseur_actif(&mut tx, etab, f.fournisseur_id).await?;
        let seuil = parametres(&mut tx, etab, entite)
            .await?
            .seuil_direction_centimes;
        let direction = f.nature == "facture" && f.total_ttc_centimes > seuil;
        if etat == "bon_a_payer_1" {
            if crate::individu::meme_individu_opt(&mut tx, etab, bap_1, actor).await? {
                return Err(conflit(
                    "la direction est une autre personne que le comptable (R-CG23)",
                ));
            }
        } else if direction {
            sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'bon_a_payer_1', niveau_bap = 'direction', bap_1_par_user_id = $3, bap_1_le = $4, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            decision(&mut tx, etab, id, "bon_a_payer_1", actor, maintenant, None).await?;
            self.cg_apres_decision(&mut tx, etab, id, "bon_a_payer_1", actor, maintenant)
                .await?;
            geste(
                &mut tx,
                etab,
                actor,
                "facture_fournisseur_bon_a_payer",
                Some(id),
                None,
                maintenant,
            )
            .await?;
            let d = detail(&mut tx, etab, entite, id).await?;
            tx.commit().await.map_err(db)?;
            return Ok(d);
        }
        // Bon à payer final : une écriture d'achat validée, l'engagement consommé.
        let (ecriture, immo) =
            comptabiliser_facture(self, &mut tx, etab, entite, actor, &f, maintenant).await?;
        consommer_engagement(&mut tx, etab, entite, actor, &f, maintenant).await?;
        if etat == "bon_a_payer_1" {
            sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'bon_a_payer', bap_2_par_user_id = $3, bap_2_le = $4, ecriture_id = $5, ecriture_immo_id = $6, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(maintenant)
                .bind(ecriture)
                .bind(immo)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            decision(&mut tx, etab, id, "bon_a_payer_2", actor, maintenant, None).await?;
            self.cg_apres_decision(&mut tx, etab, id, "bon_a_payer_2", actor, maintenant)
                .await?;
        } else {
            sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'bon_a_payer', bap_1_par_user_id = $3, bap_1_le = $4, ecriture_id = $5, ecriture_immo_id = $6, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(maintenant)
                .bind(ecriture)
                .bind(immo)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            decision(&mut tx, etab, id, "bon_a_payer_1", actor, maintenant, None).await?;
            self.cg_apres_decision(&mut tx, etab, id, "bon_a_payer_1", actor, maintenant)
                .await?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "facture_fournisseur_bon_a_payer",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}
