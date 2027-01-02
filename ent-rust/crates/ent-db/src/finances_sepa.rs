//! Finances reliées (S2-9), suite : prélèvements SEPA (FIN-11), pré-notification,
//! rejets (FIN-12), règlements manuels et lettrage (FIN-08), relances graduées
//! avec confirmation humaine (FIN-13), export comptable (FIN-16).
//!
//! Règles :
//! * un prélèvement par **échéance** non couverte arrivée à terme, pour les
//!   foyers en paiement par prélèvement avec un mandat actif ; **pré-notification**
//!   au moins `jours_prenotification` jours avant l'exécution (paramètre) ;
//! * fichier `pain.008.001.02` (CORE) ou CSV ; seuls les prélèvements
//!   pré-notifiés partent ; l'IBAN complet ne sort que dans ce fichier ;
//! * **rejet** : échéance rouverte (re-présentée au lot suivant), frais
//!   éventuels facturés, payeur notifié ; motif définitif ou trop de rejets →
//!   **retour au paiement manuel** ;
//! * **règlement manuel** imputé sur les factures les plus anciennes, trop-perçu
//!   gardé au crédit du foyer ; une facture soldée reçoit un **code de lettrage** ;
//! * **relances** : proposées par le système (jamais avant l'échéance), envoyées
//!   seulement après confirmation d'une personne habilitée ;
//! * **export comptable** `scolia_ecritures_v1` d'une période close ; chaque pièce
//!   n'est exportée qu'une fois ; empreinte SHA-256 conservée.

#![allow(clippy::type_complexity, clippy::too_many_arguments)]

use crate::facturation_comptes_eleve::mandat_a_prelever;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::{
    masquer_iban, plan_sepa_crediteur, render_sepa_csv, render_sepa_pain008, PrelevementSepa,
    PrelevementStatut, SepaLigneExport,
};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::finances::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, echeances_couvertes, euros, facture_row,
    introuvable, invalide, mode_paiement, notifier_payeurs, paliers_tx,
    params_tx, prochain_numero, publier_finance, verrou_foyer, FactureRow,
    SELECT_FACTURE,
};
use crate::finances_calcul::{self as calcul, Ecriture};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

const T_MANDAT: &str = "ent_fac_sepa_mandat";

/// Solde la facture si plus rien n'est dû ; pose alors le code de lettrage sur
/// toutes ses imputations. Renvoie le code posé.
pub(crate) async fn solder_si_paye(
    conn: &mut PgConnection,
    etab: Uuid,
    facture: Uuid,
) -> Result<Option<String>, EntDbError> {
    // Toute somme posée sur une facture (encaissement, avoir) met à jour ses relances proposées.
    crate::finances_auto::actualiser_relances_facture(conn, etab, facture).await?;
    let f = facture_row(conn, etab, facture).await?;
    if f.statut != "emise" || f.type_piece != "facture" || f.reste() > 0 {
        return Ok(None);
    }
    let n = prochain_numero(conn, etab, "lettrage").await?;
    let code = format!("L{n:06}");
    sqlx::query(
        "UPDATE ent_fac_facture SET statut = 'soldee', soldee_at = now() WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(facture)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "UPDATE ent_fin_lettrage SET code = $3 WHERE etablissement_id = $1 AND facture_id = $2 AND code IS NULL",
    )
    .bind(etab)
    .bind(facture)
    .bind(&code)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    publier_finance(
        conn,
        etab,
        types::FAC_FACTURE_SOLDEE,
        AggregateKind::Facture,
        facture,
        None,
        json!({ "facture_id": facture, "foyer_id": f.foyer_id, "lettrage": code }),
        None,
        Causalite::default(),
    )
    .await?;
    journaliser_tx(
        conn,
        &Acte::systeme(etab, Chemin::Systeme, "facture.solder", "facture")
            .objet(facture)
            .foyer(f.foyer_id)
            .detail(&format!("pièce soldée, lettrage {code}")),
    )
    .await?;
    Ok(Some(code))
}

/// Encaissement imputé sur une facture (+ trace d'imputation pour le lettrage).
pub(crate) async fn encaisser_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    facture: Uuid,
    montant: i64,
    moyen: &str,
    reference: Option<&str>,
    encaisse_le: NaiveDate,
    reglement: Option<Uuid>,
    actor: Option<Uuid>,
) -> Result<(Uuid, Option<String>), EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen, reference,
                encaisse_at, created_by_user_id, reglement_id)
         VALUES ($1, $2, $3, $4, $5, $6, ($7::DATE)::TIMESTAMPTZ + interval '12 hours', $8, $9)",
    )
    .bind(id)
    .bind(etab)
    .bind(facture)
    .bind(montant)
    .bind(moyen)
    .bind(reference)
    .bind(encaisse_le)
    .bind(actor)
    .bind(reglement)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_fin_lettrage (id, etablissement_id, facture_id, piece, piece_id, montant_centimes)
         VALUES ($1, $2, $3, 'encaissement', $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(facture)
    .bind(id)
    .bind(montant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let code = solder_si_paye(conn, etab, facture).await?;
    Ok((id, code))
}

/// Facture de frais (rejet, relance) — **désactivée** (F0, FD-13, R-P16).
///
/// Aucun frais de recouvrement ne se facture à la famille (CPCE L. 111-8 ; frais de
/// rejet à qualifier par un juriste, question Q-F21). La fonction reste l'unique
/// point d'entrée (rejet et relance l'appellent) et ne crée jamais de pièce : le
/// jour où la décision est prise, elle se réactive ici et nulle part ailleurs.
async fn facturer_frais(
    _conn: &mut PgConnection,
    _etab: Uuid,
    _foyer: Uuid,
    _montant: i64,
    _libelle: &str,
    _source: &str,
    _actor: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    Ok(None)
}

/// Point d'entrée des R-transactions (lot P4) vers la facturation de frais : désactivée tant que Q-F21 n'est pas tranchée.
pub(crate) async fn facturer_frais_rtr(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    montant: i64,
    libelle: &str,
    source: &str,
    actor: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    facturer_frais(conn, etab, foyer, montant, libelle, source, actor).await
}

#[derive(sqlx::FromRow)]
struct PrelevementRow {
    id: Uuid,
    foyer_id: Uuid,
    foyer: Option<String>,
    facture_id: Uuid,
    facture_numero: String,
    echeance_id: Option<Uuid>,
    montant_centimes: i64,
    date_execution: NaiveDate,
    statut: String,
    presentation: i16,
    end_to_end_id: String,
    mandat_id: Uuid,
    rum: String,
    iban: String,
    bic: Option<String>,
    titulaire: String,
    signe_at: DateTime<Utc>,
    prenotification_id: Option<Uuid>,
    motif_rejet: Option<String>,
    created_at: DateTime<Utc>,
}

/// Date jusqu'à laquelle la comptabilité a retiré ce foyer des prélèvements (EQ048), tous circuits confondus.
pub(crate) async fn reporte_jusqu_au(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<Option<NaiveDate>, EntDbError> {
    let r: Option<(NaiveDate,)> = sqlx::query_as(
        "SELECT jusqu_au FROM ent_fin_lot_report WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.map(|r| r.0))
}

/// Lignes prévues d'une date dont le montant dépasse ce qui reste dû, ce qui est déjà parti à la banque compris.
async fn ecarts_du_lot(
    conn: &mut PgConnection,
    etab: Uuid,
    date: NaiveDate,
) -> Result<Vec<AjustementLotDto>, EntDbError> {
    let factures: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT DISTINCT foyer_id, facture_id FROM ent_fac_sepa_prelevement
          WHERE etablissement_id = $1 AND statut = 'prevu' AND date_execution = $2 AND echeance_id IS NOT NULL AND lot_id IS NULL
          ORDER BY foyer_id, facture_id",
    )
    .bind(etab)
    .bind(date)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut ecarts = Vec::new();
    for (foyer, facture) in factures {
        verrou_foyer(&mut *conn, etab, foyer).await?;
        let f: FactureRow = sqlx::query_as(&format!("{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.id = $2"))
            .bind(etab)
            .bind(facture)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let (en_banque,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(SUM(montant_centimes), 0)::bigint FROM ent_fac_sepa_prelevement
              WHERE etablissement_id = $1 AND facture_id = $2 AND statut = 'exporte'",
        )
        .bind(etab)
        .bind(facture)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let mut budget = if f.statut == "annulee" { 0 } else { (f.reste() - en_banque).max(0) };
        for (e, couvert) in echeances_couvertes(conn, etab, &f).await? {
            let lignes: Vec<(Uuid, i64, Option<String>)> = sqlx::query_as(
                "SELECT p.id, p.montant_centimes, fo.libelle FROM ent_fac_sepa_prelevement p
                   LEFT JOIN ent_foyer fo ON fo.id = p.foyer_id AND fo.etablissement_id = p.etablissement_id
                  WHERE p.etablissement_id = $1 AND p.echeance_id = $2 AND p.statut = 'prevu' AND p.date_execution = $3 AND p.lot_id IS NULL",
            )
            .bind(etab)
            .bind(e.id)
            .bind(date)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for (id, montant, libelle) in lignes {
                let nouveau = montant.min(e.montant_centimes - couvert).min(budget).max(0);
                budget -= nouveau;
                if nouveau != montant {
                    ecarts.push(AjustementLotDto {
                        prelevement_id: id,
                        foyer: libelle
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| format!("Foyer {}", &foyer.simple().to_string()[..8])),
                        facture_numero: f.numero.clone(),
                        montant_centimes: montant,
                        nouveau_centimes: nouveau,
                    });
                }
            }
        }
    }
    Ok(ecarts)
}

const SELECT_PRELEVEMENT: &str = "SELECT p.id, p.foyer_id, fo.libelle AS foyer, p.facture_id, f.numero AS facture_numero,
        p.echeance_id, p.montant_centimes, p.date_execution, p.statut, p.presentation, p.end_to_end_id,
        p.mandat_id, m.rum, m.iban, m.bic, m.titulaire, m.signe_at, p.prenotification_id, p.motif_rejet, p.created_at
   FROM ent_fac_sepa_prelevement p
   JOIN ent_fac_sepa_mandat m ON m.id = p.mandat_id AND m.etablissement_id = p.etablissement_id
   JOIN ent_fac_facture f ON f.id = p.facture_id AND f.etablissement_id = p.etablissement_id
   LEFT JOIN ent_foyer fo ON fo.id = p.foyer_id AND fo.etablissement_id = p.etablissement_id";

impl PrelevementRow {
    fn dto(
        &self,
        champs: &crate::champs_chiffres::ChampsSensibles,
    ) -> Result<PrelevementDto, EntDbError> {
        let iban = champs.ouvrir(T_MANDAT, "iban", self.mandat_id, &self.iban)?;
        Ok(PrelevementDto {
            id: self.id,
            foyer_id: self.foyer_id,
            foyer: self
                .foyer
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Foyer {}", &self.foyer_id.simple().to_string()[..8])),
            facture_id: self.facture_id,
            facture_numero: self.facture_numero.clone(),
            echeance_id: self.echeance_id,
            montant_centimes: self.montant_centimes,
            date_execution: self.date_execution,
            statut: self.statut.clone(),
            presentation: self.presentation,
            end_to_end_id: self.end_to_end_id.clone(),
            rum: self.rum.clone(),
            iban_masque: masquer_iban(&iban),
            prenotifie: self.prenotification_id.is_some(),
            motif_rejet: self.motif_rejet.clone(),
        })
    }
}

impl PgEnt {
    // -- Prélèvements (FIN-11) ---------------------------------------------------
    /// Créancier SEPA de l'établissement, lu **côté serveur** dans les paramètres
    /// financiers (IBAN déchiffré le temps de construire le fichier bancaire).
    pub(crate) async fn crediteur_sepa(
        &self,
        etab: Uuid,
    ) -> Result<domain_eleve::SepaCrediteur, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let p = params_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        domain_eleve::plan_sepa_crediteur(
            p.crediteur_nom.as_deref().unwrap_or(""),
            p.crediteur_iban.as_deref().unwrap_or(""),
            p.crediteur_bic.as_deref().unwrap_or(""),
            p.crediteur_ics.as_deref().unwrap_or(""),
        )
        .map_err(|_| {
            invalide("créancier SEPA incomplet : nom, IBAN, BIC et ICS dans les paramètres")
        })
    }

    // -- F0 : pré-notification du chemin historique (R-P6, FD-03, FD-14) ----------

    /// Vérifie, **avant** de planifier un prélèvement historique, que la
    /// pré-notification pourra être remise : délai de l'établissement respecté et au
    /// moins un compte payeur joignable (sinon le payeur serait prélevé sans être prévenu).
    pub(crate) async fn verifier_prenotifiable(
        &self,
        etab: Uuid,
        foyer: Uuid,
        date_execution: NaiveDate,
    ) -> Result<(), EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let p = params_tx(&mut tx, etab).await?;
        if (date_execution - aujourd_hui()).num_days() < p.jours_prenotification as i64 {
            return Err(invalide(
                "date d'exécution trop proche : délai de pré-notification non respecté",
            ));
        }
        if crate::finances::payeurs_joignables_conn(&mut tx, etab, foyer).await?.is_empty() {
            return Err(invalide(
                "aucun payeur joignable : la pré-notification ne peut pas être remise",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Remet la pré-notification d'un prélèvement planifié par le chemin historique et
    /// la trace sur le prélèvement : sans elle, ni l'export ni la base ne le laissent partir.
    pub(crate) async fn prenotifier_prelevement_historique(
        &self,
        etab: Uuid,
        actor: Uuid,
        prelevement: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, mandat, date_execution, montant, rum): (Uuid, Uuid, NaiveDate, i64, String) =
            sqlx::query_as(
                "SELECT p.foyer_id, p.mandat_id, p.date_execution, p.montant_centimes, m.rum
                   FROM ent_fac_sepa_prelevement p
                   JOIN ent_fac_sepa_mandat m ON m.id = p.mandat_id AND m.etablissement_id = p.etablissement_id
                  WHERE p.etablissement_id = $1 AND p.id = $2 AND p.statut = 'prevu'",
            )
            .bind(etab)
            .bind(prelevement)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (prenotif,): (Uuid,) = sqlx::query_as(
            "INSERT INTO ent_fin_prenotification (id, etablissement_id, foyer_id, mandat_id, date_execution,
                    montant_centimes, nb_prelevements, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, 1, $7)
             ON CONFLICT (etablissement_id, foyer_id, date_execution) DO UPDATE
                SET montant_centimes = ent_fin_prenotification.montant_centimes + EXCLUDED.montant_centimes,
                    nb_prelevements = ent_fin_prenotification.nb_prelevements + 1,
                    envoyee_le = now()
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(foyer)
        .bind(mandat)
        .bind(date_execution)
        .bind(montant)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_fac_sepa_prelevement SET prenotification_id = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(prelevement)
        .bind(prenotif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let evt = publier_finance(
            &mut tx,
            etab,
            types::FAC_SEPA_PRENOTIFICATION,
            AggregateKind::Facture,
            foyer,
            None,
            json!({ "foyer_id": foyer, "date_execution": date_execution, "montant_centimes": montant,
                    "prelevements": 1, "rum": rum }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let n = notifier_payeurs(
            &mut tx,
            etab,
            foyer,
            evt.id,
            "fin.prenotification",
            "Prélèvement à venir",
            &format!(
                "Un prélèvement de {} sera présenté le {} sur le mandat {rum}.",
                euros(montant),
                date_execution.format("%d/%m/%Y")
            ),
        )
        .await?;
        if n == 0 {
            // Rien n'a été remis à personne : on ne laisse pas partir ce prélèvement.
            return Err(invalide(
                "aucun payeur joignable : la pré-notification ne peut pas être remise",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }


    /// Prépare les prélèvements des échéances arrivées à terme à `date_execution`
    /// et envoie les pré-notifications. Idempotent (une échéance n'a qu'un
    /// prélèvement en cours).
    pub async fn preparer_prelevements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparationBody,
    ) -> Result<RapportPreparationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        self.lot_prelevements(etab, actor, role, b, false).await
    }

    /// Ce que la préparation donnerait, sans rien créer ni prévenir personne.
    pub async fn apercu_prelevements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparationBody,
    ) -> Result<RapportPreparationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        self.lot_prelevements(etab, actor, role, b, true).await
    }

    /// La préparation elle-même ; `a_blanc` annule la transaction (lignes, pré-notifications, journal).
    async fn lot_prelevements(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparationBody,
        a_blanc: bool,
    ) -> Result<RapportPreparationDto, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let p = params_tx(&mut tx, etab).await?;
        let today = aujourd_hui();
        if (b.date_execution - today).num_days() < p.jours_prenotification as i64 {
            return Err(invalide(
                "date d'exécution trop proche : délai de pré-notification non respecté",
            ));
        }
        let foyers: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT DISTINCT f.foyer_id, fo.libelle FROM ent_fac_facture f
               LEFT JOIN ent_foyer fo ON fo.id = f.foyer_id AND fo.etablissement_id = f.etablissement_id
              WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture'
              ORDER BY f.foyer_id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut rapport = RapportPreparationDto {
            date_execution: Some(b.date_execution),
            ..Default::default()
        };
        for (foyer, libelle) in foyers {
            verrou_foyer(&mut tx, etab, foyer).await?;
            let factures: Vec<FactureRow> = sqlx::query_as(&format!(
                "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise'
                   AND f.type_piece = 'facture' ORDER BY f.emise_at, f.created_at"
            ))
            .bind(etab)
            .bind(foyer)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut dues = Vec::new();
            let mut gelees = 0_i64;
            let mut arretees = 0_i64;
            for f in &factures {
                // F0 (FD-04) : un prélèvement historique (par facture) encore ouvert sur
                // cette facture empêche d'en préparer un second par échéance : sinon, la
                // même somme serait prélevée deux fois.
                let (historique,): (i64,) = sqlx::query_as(
                    "SELECT COALESCE(SUM(montant_centimes), 0)::bigint FROM ent_fac_sepa_prelevement
                      WHERE etablissement_id = $1 AND facture_id = $2 AND echeance_id IS NULL
                        AND statut IN ('prevu', 'exporte')",
                )
                .bind(etab)
                .bind(f.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if historique > 0 {
                    rapport.ecartes.push(FoyerEcarteDto {
                        foyer_id: foyer,
                        foyer: libelle
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| format!("Foyer {}", &foyer.simple().to_string()[..8])),
                        motif: format!(
                            "facture {} : prélèvement historique déjà ouvert",
                            f.numero
                        ),
                        retour_propose: false,
                    });
                    continue;
                }
                for (e, couvert) in echeances_couvertes(&mut tx, etab, f).await? {
                    if e.date_echeance <= b.date_execution
                        && couvert < e.montant_centimes
                        && e.prelevement.is_none()
                        // Une échéance effacée est aussi gelée : elle reste comptée comme écartée, avec son motif.
                        && (!e.perdue || e.gelee)
                    {
                        // Départ de l'élève : l'arrêt tient jusqu'à l'avoir de sortie (7290).
                        if crate::finances::echeance_arretee(&mut tx, etab, f.id, e.date_echeance).await? {
                            arretees += 1;
                            continue;
                        }
                        // Surendettement : une échéance gelée ne se prélève jamais (même règle que les lots, 5514).
                        if crate::paiements_lots::echeance_gelee(&mut tx, etab, foyer, e.date_echeance).await? {
                            gelees += 1;
                            continue;
                        }
                        dues.push((f.id, f.numero.clone(), e.id, e.montant_centimes - couvert));
                    }
                }
            }
            let nom = libelle
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Foyer {}", &foyer.simple().to_string()[..8]));
            if arretees > 0 {
                rapport.ecartes.push(FoyerEcarteDto {
                    foyer_id: foyer,
                    foyer: nom.clone(),
                    motif: format!("{arretees} échéance(s) arrêtée(s) au départ de l'élève, avoir de sortie à valider"),
                    retour_propose: false,
                });
            }
            if gelees > 0 {
                rapport.ecartes.push(FoyerEcarteDto {
                    foyer_id: foyer,
                    foyer: nom.clone(),
                    motif: format!("{gelees} échéance(s) antérieure(s) à la recevabilité d'une procédure de surendettement"),
                    retour_propose: false,
                });
            }
            if dues.is_empty() {
                continue;
            }
            let (suspendu,): (Option<String>,) = sqlx::query_as("SELECT public.ent_pay_prelevement_suspendu($1, $2)")
                .bind(etab)
                .bind(foyer)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if let Some(code) = suspendu {
                rapport.ecartes.push(FoyerEcarteDto {
                    foyer_id: foyer,
                    foyer: nom,
                    motif: if code == "plan_apurement" {
                        "un plan d'apurement est en cours".into()
                    } else {
                        "une situation ouverte suspend les prélèvements de ce foyer".into()
                    },
                    retour_propose: false,
                });
                continue;
            }
            let report: Option<(String,)> = sqlx::query_as(
                "SELECT motif FROM ent_fin_lot_report WHERE etablissement_id = $1 AND foyer_id = $2 AND jusqu_au >= $3",
            )
            .bind(etab)
            .bind(foyer)
            .bind(b.date_execution)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some((motif,)) = report {
                rapport.ecartes.push(FoyerEcarteDto {
                    foyer_id: foyer,
                    foyer: nom,
                    motif: format!("reporté par la comptabilité : {motif}"),
                    retour_propose: false,
                });
                continue;
            }
            if mode_paiement(&mut tx, etab, foyer).await? == "manuel" {
                // Un foyer mis en manuel par choix n'est jamais proposé : seul le rejet pose le mode dans sa transaction.
                let (retour,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM ent_fin_compte_payeur cp
                       JOIN ent_fin_rejet r ON r.etablissement_id = cp.etablissement_id AND r.foyer_id = cp.foyer_id
                        AND r.suite = 'manuel' AND r.traite_le = cp.depuis
                       JOIN ent_fac_sepa_mandat m ON m.etablissement_id = cp.etablissement_id AND m.foyer_id = cp.foyer_id
                      WHERE cp.etablissement_id = $1 AND cp.foyer_id = $2
                        AND m.statut = 'actif' AND m.created_at > cp.depuis)",
                )
                .bind(etab)
                .bind(foyer)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                rapport.ecartes.push(FoyerEcarteDto {
                    foyer_id: foyer,
                    foyer: nom,
                    motif: if retour {
                        "paiement manuel après un rejet ; un nouveau mandat est actif".into()
                    } else {
                        "paiement manuel".into()
                    },
                    retour_propose: retour,
                });
                continue;
            }
            let (mandat_id, rum) = match mandat_a_prelever(&mut tx, etab, foyer).await? {
                Ok(m) => m,
                Err(motif) => {
                    rapport.ecartes.push(FoyerEcarteDto {
                        foyer_id: foyer,
                        foyer: nom,
                        motif: motif.into(),
                        retour_propose: false,
                    });
                    continue;
                }
            };
            // F0 (FD-14, R-P6) : aucun prélèvement sans pré-notification remise. Sans
            // compte payeur joignable, la pré-notification ne peut pas être remise :
            // le foyer est écarté (tâche : obtenir un canal de contact) plutôt que prélevé.
            if crate::finances::payeurs_joignables_conn(&mut tx, etab, foyer).await?.is_empty() {
                rapport.ecartes.push(FoyerEcarteDto {
                    foyer_id: foyer,
                    foyer: nom,
                    motif: "aucun payeur joignable : pré-notification impossible".into(),
                    retour_propose: false,
                });
                continue;
            }
            let mut ids = Vec::new();
            let mut total = 0;
            for (facture_id, numero, echeance_id, montant) in dues {
                let (rejets,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_fac_sepa_prelevement
                      WHERE etablissement_id = $1 AND echeance_id = $2 AND statut = 'rejete'",
                )
                .bind(etab)
                .bind(echeance_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                let id = Uuid::new_v4();
                let e2e = format!(
                    "{}-{}",
                    numero.chars().take(20).collect::<String>(),
                    &id.simple().to_string()[..10]
                );
                sqlx::query(
                    "INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id,
                            montant_centimes, date_execution, end_to_end_id, statut, created_by_user_id,
                            echeance_id, presentation)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'prevu', $9, $10, $11)",
                )
                .bind(id)
                .bind(etab)
                .bind(mandat_id)
                .bind(facture_id)
                .bind(foyer)
                .bind(montant)
                .bind(b.date_execution)
                .bind(&e2e)
                .bind(actor)
                .bind(echeance_id)
                .bind((rejets + 1) as i16)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                ids.push(id);
                total += montant;
            }
            let (prenotif,): (Uuid,) = sqlx::query_as(
                "INSERT INTO ent_fin_prenotification (id, etablissement_id, foyer_id, mandat_id, date_execution,
                        montant_centimes, nb_prelevements, created_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 ON CONFLICT (etablissement_id, foyer_id, date_execution) DO UPDATE
                    SET montant_centimes = ent_fin_prenotification.montant_centimes + EXCLUDED.montant_centimes,
                        nb_prelevements = ent_fin_prenotification.nb_prelevements + EXCLUDED.nb_prelevements,
                        envoyee_le = now()
                 RETURNING id",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(foyer)
            .bind(mandat_id)
            .bind(b.date_execution)
            .bind(total)
            .bind(ids.len() as i32)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_fac_sepa_prelevement SET prenotification_id = $3
                  WHERE etablissement_id = $1 AND id = ANY($2)",
            )
            .bind(etab)
            .bind(&ids)
            .bind(prenotif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let evt = publier_finance(
                &mut tx,
                etab,
                types::FAC_SEPA_PRENOTIFICATION,
                AggregateKind::Facture,
                foyer,
                None,
                json!({ "foyer_id": foyer, "date_execution": b.date_execution, "montant_centimes": total,
                        "prelevements": ids.len(), "rum": rum }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
            notifier_payeurs(
                &mut tx,
                etab,
                foyer,
                evt.id,
                "fin.prenotification",
                "Prélèvement à venir",
                &format!(
                    "Un prélèvement de {} sera présenté le {} sur le mandat {rum}.",
                    euros(total),
                    b.date_execution.format("%d/%m/%Y")
                ),
            )
            .await?;
            rapport.lignes.push(FoyerLotDto {
                foyer_id: foyer,
                foyer: nom.clone(),
                montant_centimes: total,
            });
            rapport.prelevements_crees += ids.len() as i64;
            rapport.prenotifications += 1;
            rapport.montant_centimes += total;
        }
        if rapport.prelevements_crees > 0 {
            journaliser_tx(
                &mut tx,
                &Acte::new(etab, Some(actor), role, Chemin::Finances, "prelevements.preparer", "prelevement")
                    .montant(rapport.montant_centimes)
                    .detail(&format!(
                        "{} prélèvements préparés pour le {}, {} pré-notifications",
                        rapport.prelevements_crees, b.date_execution, rapport.prenotifications
                    )),
            )
            .await?;
            publier_finance(
                &mut tx,
                etab,
                types::FAC_SEPA_PRELEVEMENT,
                AggregateKind::Facture,
                etab,
                None,
                json!({ "date_execution": b.date_execution, "prelevements": rapport.prelevements_crees,
                        "montant_centimes": rapport.montant_centimes }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        if a_blanc {
            tx.rollback().await.map_err(db)?;
        } else {
            tx.commit().await.map_err(db)?;
        }
        Ok(rapport)
    }

    pub async fn reporter_du_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReportLotBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = b.motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(invalide("motif obligatoire (3 à 300 caractères)"));
        }
        if b.jusqu_au < aujourd_hui() {
            return Err(invalide("date de report passée"));
        }
        let mut tx = self.fin_tx(etab).await?;
        crate::finances::foyer_existe(&mut tx, etab, b.foyer_id).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        // Un prélèvement déjà créé partirait quand même : ne jamais répondre « retiré » dans ce cas.
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND foyer_id = $2
                AND statut IN ('prevu', 'exporte') AND date_execution BETWEEN $3 AND $4)",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(aujourd_hui())
        .bind(b.jusqu_au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit(
                "un prélèvement de ce foyer est déjà préparé ou parti à la banque sur cette période : il ne peut plus être retiré ici",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_fin_lot_report (etablissement_id, foyer_id, jusqu_au, motif, cree_par)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, foyer_id) DO UPDATE
                SET jusqu_au = $3, motif = $4, cree_par = $5, cree_le = now()",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(b.jusqu_au)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "prelevements.reporter", "compte")
                .foyer(b.foyer_id)
                .detail(&format!("jusqu'au {}", b.jusqu_au.format("%d/%m/%Y")))
                .motif(motif),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passe quotidienne (EQ048) : à partir du jour choisi, une fois par mois, la comptabilité est prévenue du lot à
    /// valider. Rien n'est créé : familles et banque n'apprennent rien avant sa validation.
    pub(crate) async fn annoncer_lot_prelevement(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<(Option<i16>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT lot_prelevement_jour, lot_prelevement_annonce_le FROM ent_fin_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((Some(choisi), deja)) = r else {
            return Ok(false);
        };
        if jour.day() < choisi as u32 || deja.is_some_and(|d| (d.year(), d.month()) == (jour.year(), jour.month())) {
            return Ok(false);
        }
        let p = params_tx(&mut tx, etab).await?;
        let (date,): (Option<NaiveDate>,) = sqlx::query_as(
            "SELECT min(e.date_echeance) FROM ent_fac_echeance e
               JOIN ent_fac_facture f ON f.etablissement_id = e.etablissement_id AND f.id = e.facture_id
              WHERE e.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture'
                AND e.date_echeance BETWEEN $2 AND $2 + 45",
        )
        .bind(etab)
        .bind(jour + chrono::Duration::days(i64::from(p.jours_prenotification)))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let comptes = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::FacturationGerer)
            .await?;
        tx.commit().await.map_err(db)?;
        let (Some(date), Some(&premier)) = (date, comptes.first()) else {
            return Ok(false);
        };
        // L'aperçu s'annule : l'auteur technique ne laisse aucune trace.
        let apercu = self
            .lot_prelevements(etab, premier, "compta", &PreparationBody { date_execution: date }, true)
            .await?;
        if apercu.lignes.is_empty() {
            return Ok(false);
        }
        let mut tx = self.fin_tx(etab).await?;
        let corps = format!(
            "{} famille(s), {}, à prélever le {} : vérifiez le lot puis validez-le dans Facturation.",
            apercu.lignes.len(),
            euros(apercu.montant_centimes),
            date.format("%d/%m/%Y")
        );
        let avis = crate::notif_modules::Avis {
            etablissement_id: etab,
            kind: "fin.lot_a_valider",
            titre: "Lot de prélèvements à valider",
            corps: &corps,
            eleve_id: None,
            objet_id: etab,
            cle: format!("fin.lot:{etab}:{}", jour.format("%Y-%m")),
        };
        crate::notif_modules::notifier_comptes(&mut tx, &avis, &comptes).await?;
        sqlx::query("UPDATE ent_fin_parametres SET lot_prelevement_annonce_le = $2 WHERE etablissement_id = $1")
            .bind(etab)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(true)
    }

    pub async fn prelevements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        statut: Option<String>,
        date: Option<NaiveDate>,
    ) -> Result<Vec<PrelevementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<PrelevementRow> = sqlx::query_as(&format!(
            "{SELECT_PRELEVEMENT} WHERE p.etablissement_id = $1 AND ($2::TEXT IS NULL OR p.statut = $2)
               AND ($3::DATE IS NULL OR p.date_execution = $3)
             ORDER BY p.date_execution DESC, p.created_at DESC LIMIT 2000"
        ))
        .bind(etab)
        .bind(statut)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let champs = crate::champs_chiffres::ChampsSensibles::depuis_env();
        rows.iter().map(|r| r.dto(&champs)).collect()
    }

    /// Fichier de prélèvements d'une date d'exécution (pré-notifiés seulement).
    /// Ce que la création du fichier retirera ou réduira, sans rien modifier.
    pub async fn controler_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date: NaiveDate,
    ) -> Result<Vec<AjustementLotDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        ecarts_du_lot(&mut tx, etab, date).await
    }

    /// Renvoie (contenu, type `pain008` ou `csv`). Les lignes passent à `exporte`.
    pub async fn exporter_prelevements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ExportPrelevementsBody,
    ) -> Result<(Vec<u8>, &'static str), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let format = b
            .format
            .as_deref()
            .unwrap_or("pain008")
            .trim()
            .to_ascii_lowercase();
        let pain = match format.as_str() {
            "pain008" | "pain.008" | "xml" => true,
            "csv" => false,
            _ => return Err(invalide("format : pain008 ou csv")),
        };
        let mut tx = self.fin_tx(etab).await?;
        let p = params_tx(&mut tx, etab).await?;
        let crediteur = if pain {
            Some(
                plan_sepa_crediteur(
                    p.crediteur_nom.as_deref().unwrap_or(""),
                    p.crediteur_iban.as_deref().unwrap_or(""),
                    p.crediteur_bic.as_deref().unwrap_or(""),
                    p.crediteur_ics.as_deref().unwrap_or(""),
                )
                .map_err(|_| {
                    invalide("créancier SEPA incomplet : nom, IBAN, BIC et ICS dans les paramètres")
                })?,
            )
        } else {
            None
        };
        crate::paiements_creancier::exiger_creancier_valide(&mut tx, etab, crediteur.as_ref().map(|c| c.iban.as_str())).await?;
        // Recontrôle juste avant le fichier : rien de déjà réglé ne part à la banque.
        let ecarts = ecarts_du_lot(&mut tx, etab, b.date_execution).await?;
        for e in &ecarts {
            sqlx::query(
                "UPDATE ent_fac_sepa_prelevement
                    SET statut = CASE WHEN $3 = 0 THEN 'annule' ELSE statut END,
                        montant_centimes = CASE WHEN $3 = 0 THEN montant_centimes ELSE $3 END
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'prevu'",
            )
            .bind(etab)
            .bind(e.prelevement_id)
            .bind(e.nouveau_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let geste = if e.nouveau_centimes == 0 { "prelevement.retirer" } else { "prelevement.reduire" };
            journaliser_tx(
                &mut tx,
                &Acte::new(etab, Some(actor), role, Chemin::Finances, geste, "prelevement")
                    .objet(e.prelevement_id)
                    .montant(e.montant_centimes - e.nouveau_centimes)
                    .detail(&format!("facture {} déjà couverte en tout ou partie", e.facture_numero)),
            )
            .await?;
        }
        let rows: Vec<PrelevementRow> = sqlx::query_as(&format!(
            "{SELECT_PRELEVEMENT} WHERE p.etablissement_id = $1 AND p.statut = 'prevu' AND p.date_execution = $2
               AND p.prenotification_id IS NOT NULL AND m.statut = 'actif' AND p.lot_id IS NULL
               AND p.echeance_id IS NOT NULL
               AND public.ent_pay_prelevement_suspendu(p.etablissement_id, p.foyer_id) IS NULL
               AND NOT EXISTS (SELECT 1 FROM ent_fac_echeance g WHERE g.etablissement_id = p.etablissement_id AND g.id = p.echeance_id
                                AND public.ent_pay_echeance_gelee(p.etablissement_id, p.foyer_id, g.date_echeance))
             ORDER BY p.created_at FOR UPDATE OF p"
        ))
        .bind(etab)
        .bind(b.date_execution)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Échéance ou facture réglée autrement depuis la planification (guichet) : la ligne ne part pas.
        let mut dues = Vec::with_capacity(rows.len());
        for r in rows {
            let f = facture_row(&mut tx, etab, r.facture_id).await?;
            let reste_echeance = echeances_couvertes(&mut tx, etab, &f)
                .await?
                .into_iter()
                .find(|(e, _)| Some(e.id) == r.echeance_id)
                .map_or(0, |(e, couvert)| e.montant_centimes - couvert);
            if f.reste() >= r.montant_centimes && reste_echeance >= r.montant_centimes {
                dues.push(r);
            }
        }
        let rows = dues;
        if rows.is_empty() {
            // Les retraits restent acquis même quand il ne reste rien à envoyer.
            tx.commit().await.map_err(db)?;
            return Err(conflit(
                "aucun prélèvement pré-notifié à exporter pour cette date",
            ));
        }
        let champs = crate::champs_chiffres::ChampsSensibles::depuis_env();
        let mut lignes = Vec::new();
        let mut seq: HashMap<Uuid, &'static str> = HashMap::new();
        for r in &rows {
            if let std::collections::hash_map::Entry::Vacant(place) = seq.entry(r.mandat_id) {
                let (avant,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_fac_sepa_prelevement
                      WHERE etablissement_id = $1 AND mandat_id = $2 AND statut IN ('exporte', 'execute')",
                )
                .bind(etab)
                .bind(r.mandat_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                place.insert(if avant == 0 { "FRST" } else { "RCUR" });
            }
            lignes.push(SepaLigneExport {
                prelevement: PrelevementSepa {
                    id: r.id,
                    etablissement_id: etab,
                    mandat_id: r.mandat_id,
                    facture_id: r.facture_id,
                    foyer_id: r.foyer_id,
                    montant_centimes: r.montant_centimes,
                    date_execution: r.date_execution,
                    end_to_end_id: r.end_to_end_id.clone(),
                    statut: PrelevementStatut::Prevu,
                    encaissement_id: None,
                    motif_rejet: None,
                    rejete_at: None,
                    created_by_user_id: None,
                    created_at: r.created_at,
                },
                rum: r.rum.clone(),
                iban: champs.ouvrir(T_MANDAT, "iban", r.mandat_id, &r.iban)?,
                bic: champs.ouvrir_opt(T_MANDAT, "bic", r.mandat_id, r.bic.clone())?,
                titulaire: champs.ouvrir(T_MANDAT, "titulaire", r.mandat_id, &r.titulaire)?,
                mandat_signe_at: r.signe_at,
                facture_numero: r.facture_numero.clone(),
            });
        }
        let (contenu, nature) = match &crediteur {
            Some(c) => {
                let n = prochain_numero(&mut tx, etab, "sepa-lot").await?;
                let msg_id = format!("SDD-{}-{n:06}", aujourd_hui().format("%Y%m%d"));
                (
                    render_sepa_pain008(c, &lignes, &msg_id, Utc::now(), &seq)?,
                    "pain008",
                )
            }
            None => (render_sepa_csv(&lignes), "csv"),
        };
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        sqlx::query(
            "UPDATE ent_fac_sepa_prelevement SET statut = 'exporte'
              WHERE etablissement_id = $1 AND id = ANY($2) AND statut = 'prevu'",
        )
        .bind(etab)
        .bind(&ids)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier_finance(
            &mut tx,
            etab,
            types::FAC_SEPA_EXPORT,
            AggregateKind::Facture,
            etab,
            None,
            json!({ "date_execution": b.date_execution, "nb": ids.len(), "format": nature,
                    "montant_centimes": rows.iter().map(|r| r.montant_centimes).sum::<i64>() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "prelevements.exporter", "prelevement")
                .montant(rows.iter().map(|r| r.montant_centimes).sum::<i64>())
                .detail(&format!("export {nature} de {} prélèvements (exécution le {})", ids.len(), b.date_execution)),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok((contenu, nature))
    }

    /// Constate l'exécution des prélèvements exportés d'une date passée (aucun
    /// rejet reçu) : encaissements, lettrage.
    pub async fn constater_execution_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ExecutionBody,
    ) -> Result<RapportExecutionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if b.date_execution > aujourd_hui() {
            return Err(invalide(
                "exécution constatée seulement à partir de la date d'échéance",
            ));
        }
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(Uuid, Uuid, Uuid, i64, String)> = sqlx::query_as(
            "SELECT id, foyer_id, facture_id, montant_centimes, end_to_end_id FROM ent_fac_sepa_prelevement
              WHERE etablissement_id = $1 AND statut = 'exporte' AND date_execution = $2 AND lot_id IS NULL
              ORDER BY foyer_id, created_at FOR UPDATE",
        )
        .bind(etab)
        .bind(b.date_execution)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut rapport = RapportExecutionDto::default();
        for (id, foyer, facture, montant, e2e) in rows {
            verrou_foyer(&mut tx, etab, foyer).await?;
            // La pièce a pu être réglée entre-temps : la banque a prélevé le montant plein, l'excédent est dû au foyer.
            let en_trop = montant - facture_row(&mut tx, etab, facture).await?.reste();
            let (enc, _) = encaisser_tx(
                &mut tx,
                etab,
                facture,
                montant,
                "prelevement",
                Some(&e2e),
                b.date_execution,
                None,
                Some(actor),
            )
            .await?;
            sqlx::query(
                "UPDATE ent_fac_sepa_prelevement SET statut = 'execute', encaissement_id = $3
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(enc)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if en_trop > 0 {
                crate::paiements_recouvrement::credit_prelevement_en_trop(
                    &mut tx, etab, actor, foyer, id, en_trop,
                )
                .await?;
            }
            // Reçu : le payeur sait que le prélèvement est passé (une notification par encaissement, rejouable sans doublon).
            notifier_payeurs(
                &mut tx,
                etab,
                foyer,
                enc,
                "fin.recu",
                "Paiement reçu",
                "Votre prélèvement a bien été encaissé. Le paiement figure dans vos factures.",
            )
            .await?;
            rapport.executes += 1;
            rapport.montant_centimes += montant;
        }
        if rapport.executes > 0 {
            journaliser_tx(
                &mut tx,
                &Acte::new(etab, Some(actor), role, Chemin::Finances, "prelevements.executer", "prelevement")
                    .montant(rapport.montant_centimes)
                    .detail(&format!("{} prélèvements constatés exécutés (date {})", rapport.executes, b.date_execution)),
            )
            .await?;
            publier_finance(
                &mut tx,
                etab,
                types::FAC_SEPA_EXECUTE,
                AggregateKind::Facture,
                etab,
                None,
                json!({ "date_execution": b.date_execution, "nb": rapport.executes,
                        "montant_centimes": rapport.montant_centimes }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(rapport)
    }

    // -- Rejets (FIN-12) ---------------------------------------------------------

    /// Traite le rejet d'un prélèvement exporté : échéance rouverte, frais,
    /// notification, retour au paiement manuel si motif définitif ou rejets répétés.
    /// Depuis le lot P4, c'est une R-transaction « reject » (`paiements_rtransactions.rs`) : même effet, motif du référentiel
    /// versionné, fait conservé et expliqué au payeur.
    pub async fn traiter_rejet_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        prelevement: Uuid,
        b: &RejetBody,
    ) -> Result<RejetDto, EntDbError> {
        let r = self
            .enregistrer_rtransaction_for_actor(
                etab,
                actor,
                role,
                &ent_types::paiements_rtransactions::EnregistrerRtransactionBody {
                    type_rtransaction: "reject".into(),
                    prelevement_id: prelevement,
                    code: b.code.clone(),
                    recue_le: None,
                    motif: None,
                },
            )
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (id, facture_frais, traite_le): (Uuid, Option<Uuid>, DateTime<Utc>) = sqlx::query_as(
            "SELECT id, facture_frais_id, traite_le FROM ent_fin_rejet WHERE etablissement_id = $1 AND prelevement_id = $2",
        )
        .bind(etab)
        .bind(prelevement)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(RejetDto {
            id,
            prelevement_id: prelevement,
            foyer_id: r.foyer_id,
            foyer: r.foyer,
            facture_id: r.facture_id,
            code_motif: r.code_motif,
            libelle_motif: r.libelle_motif,
            montant_centimes: r.montant_centimes,
            frais_centimes: r.frais_centimes,
            facture_frais_id: facture_frais,
            suite: if r.suite == "paiement_manuel" { "manuel".into() } else { "representation".into() },
            traite_le,
        })
    }

    pub async fn rejets_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RejetDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(Uuid, Uuid, Uuid, Option<String>, Uuid, String, String, i64, i64, Option<Uuid>, String, DateTime<Utc>)> =
            sqlx::query_as(
                "SELECT r.id, r.prelevement_id, r.foyer_id, fo.libelle, r.facture_id, r.code_motif, r.libelle_motif,
                        r.montant_centimes, r.frais_centimes, r.facture_frais_id, r.suite, r.traite_le
                   FROM ent_fin_rejet r
                   LEFT JOIN ent_foyer fo ON fo.id = r.foyer_id AND fo.etablissement_id = r.etablissement_id
                  WHERE r.etablissement_id = $1 ORDER BY r.traite_le DESC LIMIT 500",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| RejetDto {
                id: r.0,
                prelevement_id: r.1,
                foyer_id: r.2,
                foyer: r
                    .3
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("Foyer {}", &r.2.simple().to_string()[..8])),
                facture_id: r.4,
                code_motif: r.5,
                libelle_motif: r.6,
                montant_centimes: r.7,
                frais_centimes: r.8,
                facture_frais_id: r.9,
                suite: r.10,
                traite_le: r.11,
            })
            .collect())
    }

    // -- Règlements manuels et lettrage (FIN-08) : `paiements_reglement.rs` (P1d) --

    // -- Relances graduées (FIN-13) -----------------------------------------------

    /// Propose les relances dues (aucun envoi) : un palier par facture en retard,
    /// le plus haut atteint et pas encore proposé ; jamais avant l'échéance ni
    /// pendant un prélèvement en cours.
    pub async fn proposer_relances_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<RapportRelancesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let nouvelles = proposer_relances_tx(&mut tx, etab, Some(actor)).await?;
        let proposees = relances_tx(&mut tx, etab, None)
            .await?
            .into_iter()
            .filter(|r| nouvelles.contains(&r.id))
            .collect();
        if !nouvelles.is_empty() {
            journaliser_tx(
                &mut tx,
                &Acte::new(etab, Some(actor), role, Chemin::Finances, "relances.proposer", "relance")
                    .detail(&format!("{} relances proposées (aucun envoi sans confirmation humaine)", nouvelles.len())),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RapportRelancesDto { proposees })
    }

    pub async fn relances_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        statut: Option<String>,
    ) -> Result<Vec<RelanceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = relances_tx(&mut tx, etab, statut.as_deref()).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Confirmation humaine ★ : envoi de la relance (notification au payeur),
    /// frais éventuels du palier facturés. `confirmer = false` : annulation.
    pub async fn decider_relance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        confirmer: bool,
    ) -> Result<RelanceDto, EntDbError> {
        self.decider_relance_au(etab, actor, role, id, confirmer, aujourd_hui()).await
    }

    /// Comme [`Self::decider_relance_for_actor`], pour un jour donné : la règle S-176 (pas de relance un vendredi ni la
    /// veille d'un jour non ouvré) dépend du jour ; les tests le fixent au lieu de dépendre de l'horloge.
    pub(crate) async fn decider_relance_au(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        confirmer: bool,
        jour: chrono::NaiveDate,
    ) -> Result<RelanceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<(Uuid, Uuid, i16, String, i64, i64, String)> = sqlx::query_as(
            "SELECT facture_id, foyer_id, palier, libelle, montant_du_centimes, frais_centimes, statut
               FROM ent_fin_relance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (facture, foyer, palier, libelle, du, frais, statut) = r.ok_or_else(introuvable)?;
        // Déjà retirée d'elle-même (somme réglée) : confirmer depuis un écran ancien n'est pas une erreur.
        let retiree_seule: bool = statut == "annulee"
            && sqlx::query_scalar(
                "SELECT annulation_motif IS NOT NULL FROM ent_fin_relance WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if retiree_seule {
            return relances_tx(&mut tx, etab, None).await?.into_iter().find(|r| r.id == id).ok_or_else(introuvable);
        }
        if statut != "proposee" {
            return Err(conflit("relance déjà traitée"));
        }
        if confirmer && crate::paiements_rtransactions::relances_suspendues(&mut tx, etab, foyer, jour).await? {
            return Err(conflit("relances suspendues : remboursement récent (10 jours sans relance) ou situation ouverte sur ce foyer"));
        }
        if confirmer {
            // P6a : un palier 3 ou 4 est une décision de la direction (N3) ; jamais un vendredi ni la veille d'un jour non ouvré.
            if crate::paiements_recouvrement::palier_exige_n3(palier) {
                self.fin_exiger(etab, actor, role, Action::FacturationExporter).await?;
            }
            if !crate::paiements_recouvrement::jour_relance_autorise(palier, jour) {
                return Err(conflit("pas de relance de ce palier un vendredi ni la veille d'un jour non ouvré : confirmer un autre jour"));
            }
        }
        // Le montant est recalculé à l'envoi : un paiement reçu depuis la proposition le réduit, ou annule la relance. Une
        // procédure de surendettement déclarée depuis gèle des échéances : `retard_de` les écarte, la relance s'annule s'il ne reste rien.
        let piece = facture_row(&mut tx, etab, facture).await?;
        let (du_actuel, _) = retard_de(&mut tx, etab, &piece).await?;
        if confirmer && du_actuel == 0 {
            // La procédure a pu être déclarée (et la dette effacée) après la proposition : la relance ne réclame que les échéances
            // en retard **non gelées**. Il n'en reste aucune par le seul effet du gel : la confirmer est refusé, il faut l'annuler
            // (un paiement reçu depuis, lui, l'annule d'office).
            let mut gelee = false;
            for (e, c) in echeances_couvertes(&mut tx, etab, &piece).await? {
                gelee |= e.gelee && c < e.montant_centimes && e.date_echeance < jour;
            }
            if gelee {
                return Err(conflit(
                    "cette relance porte sur une échéance gelée par une procédure de surendettement : l'annuler",
                ));
            }
        }
        let envoyer = confirmer && du_actuel > 0;
        let du = if envoyer { du_actuel } else { du };
        if envoyer {
            let frais_facture = facturer_frais(
                &mut tx,
                etab,
                foyer,
                frais,
                &format!("Frais de relance ({libelle})"),
                &format!("relance:{id}:frais"),
                actor,
            )
            .await?;
            sqlx::query(
                "UPDATE ent_fin_relance SET statut = 'envoyee', decide_par = $3, decide_le = now(), facture_frais_id = $4,
                        montant_du_centimes = $5
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(frais_facture)
            .bind(du)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let numero = piece.numero;
            let evt = publier_finance(
                &mut tx,
                etab,
                types::FAC_RAPPEL_ENVOYE,
                AggregateKind::Facture,
                facture,
                None,
                json!({ "relance_id": id, "facture_id": facture, "foyer_id": foyer, "palier": palier,
                        "montant_du_centimes": du }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
            notifier_payeurs(
                &mut tx,
                etab,
                foyer,
                evt.id,
                "fin.relance",
                &libelle,
                &format!(
                    "Sauf erreur de notre part, {} restent dus sur la facture {numero}. Merci de régulariser ou de contacter le service comptable.",
                    euros(du)
                ),
            )
            .await?;
        } else {
            sqlx::query(
                "UPDATE ent_fin_relance SET statut = 'annulee', decide_par = $3, decide_le = now(),
                        annulation_motif = CASE WHEN $4 THEN 'réglé avant l''envoi' END
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(confirmer)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            publier_finance(
                &mut tx,
                etab,
                types::FAC_RELANCE_ANNULEE,
                AggregateKind::Facture,
                facture,
                None,
                json!({ "relance_id": id, "facture_id": facture, "palier": palier }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        let r = relances_tx(&mut tx, etab, None)
            .await?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(introuvable)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                if envoyer { "relance.confirmer" } else { "relance.annuler" },
                "relance",
            )
            .objet(id)
            .foyer(foyer)
            .detail(&format!("palier {palier}")),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    // -- Export comptable (FIN-16 ★) ---------------------------------------------

    pub async fn exporter_comptabilite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ExportComptableBody,
    ) -> Result<ExportComptableDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        if b.fin < b.debut || (b.fin - b.debut).num_days() > 366 {
            return Err(invalide("période : un an au plus, fin après début"));
        }
        if b.fin >= aujourd_hui() {
            return Err(invalide("période close seulement (fin avant aujourd'hui)"));
        }
        let mut tx = self.fin_tx(etab).await?;
        // Deux exports simultanés choisiraient les mêmes pièces : le second échouerait sur l'index
        // unique des pièces actives. On sérialise les exports d'un établissement.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_fin_export:' || $1::TEXT, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let p = params_tx(&mut tx, etab).await?;
        // KD-06 : les dates sont celles du fuseau de l'établissement (Europe/Paris par défaut).
        let fuseau: String = sqlx::query_scalar(
            "SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                             'Europe/Paris')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // (id, type, numéro, foyer, clé du tiers, total, date)
        let pieces: Vec<(Uuid, String, String, Uuid, Uuid, i64, NaiveDate)> = sqlx::query_as(
            "SELECT f.id, f.type_piece, f.numero, f.foyer_id, COALESCE(f.compte_id, f.foyer_id), f.total_centimes,
                    (f.emise_at AT TIME ZONE $4)::DATE
               FROM ent_fac_facture f
              WHERE f.etablissement_id = $1 AND f.statut <> 'brouillon' AND f.emise_at IS NOT NULL
                AND (f.emise_at AT TIME ZONE $4)::DATE BETWEEN $2 AND $3
                AND NOT EXISTS (SELECT 1 FROM ent_fin_export_piece x WHERE x.etablissement_id = f.etablissement_id
                                AND x.piece_type = f.type_piece AND x.piece_id = f.id AND x.annule_le IS NULL)
              ORDER BY f.emise_at, f.numero",
        )
        .bind(etab)
        .bind(b.debut)
        .bind(b.fin)
        .bind(&fuseau)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Montant négatif : contre-passation d'un règlement annulé (P1d) ou reprise d'un crédit déjà sorti (P7), sans pièce de rejet :
        // écriture inverse.
        // La contre-passation d'une R-transaction (P4) reste exclue : c'est son rejet qui la porte (KD-02).
        // (id, numéro de facture, foyer, tiers, montant, date, moyen, lettrage, date de lettrage)
        let encs: Vec<(Uuid, String, Uuid, Uuid, i64, NaiveDate, String, Option<String>, Option<NaiveDate>)> =
            sqlx::query_as(
                "SELECT e.id, f.numero, f.foyer_id, COALESCE(f.compte_id, f.foyer_id), e.montant_centimes,
                        (e.encaisse_at AT TIME ZONE $4)::DATE, e.moyen,
                        (SELECT x.code FROM ent_fin_lettrage x WHERE x.etablissement_id = e.etablissement_id
                          AND x.facture_id = e.facture_id AND x.code IS NOT NULL LIMIT 1),
                        (SELECT (x.created_at AT TIME ZONE $4)::DATE FROM ent_fin_lettrage x
                          WHERE x.etablissement_id = e.etablissement_id
                            AND x.facture_id = e.facture_id AND x.code IS NOT NULL LIMIT 1)
                   FROM ent_fac_encaissement e
                   JOIN ent_fac_facture f ON f.id = e.facture_id AND f.etablissement_id = e.etablissement_id
                  WHERE e.etablissement_id = $1 AND (e.montant_centimes > 0 OR e.contrepasse_encaissement_id IS NULL) AND (e.encaisse_at AT TIME ZONE $4)::DATE BETWEEN $2 AND $3
                    -- L'imputation d'un crédit (avoir, prélèvement en trop, crédit saisi à la main) ne fait entrer aucun argent ;
                    -- seul le trop-perçu d'un règlement n'avait pas été exporté.
                    AND NOT EXISTS (SELECT 1 FROM ent_pay_credit_mouvement m
                                      JOIN ent_pay_credit k ON k.etablissement_id = m.etablissement_id AND k.id = m.credit_id
                                     WHERE m.etablissement_id = e.etablissement_id AND m.encaissement_id = e.id
                                       AND m.type IN ('imputation', 'reprise') AND k.origine <> 'trop_percu')
                    AND NOT EXISTS (SELECT 1 FROM ent_fin_export_piece x WHERE x.etablissement_id = e.etablissement_id
                                    AND x.piece_type = 'encaissement' AND x.piece_id = e.id AND x.annule_le IS NULL)
                  ORDER BY e.encaisse_at, e.id",
            )
            .bind(etab)
            .bind(b.debut)
            .bind(b.fin)
            .bind(&fuseau)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        // KD-02 : un rejet dont le prélèvement avait déjà donné lieu à un encaissement annule
        // cet encaissement (411 au débit, 512 au crédit). Un rejet reçu avant l'exécution n'a
        // laissé aucune écriture : il n'en produit pas.
        // (id, numéro de facture, foyer, tiers, montant, date)
        let rejets: Vec<(Uuid, String, Uuid, Uuid, i64, NaiveDate)> = sqlx::query_as(
            "SELECT r.id, f.numero, f.foyer_id, COALESCE(f.compte_id, f.foyer_id), r.montant_centimes,
                    (r.traite_le AT TIME ZONE $4)::DATE
               FROM ent_fin_rejet r
               JOIN ent_fac_sepa_prelevement pr ON pr.id = r.prelevement_id AND pr.etablissement_id = r.etablissement_id
               JOIN ent_fac_facture f ON f.id = r.facture_id AND f.etablissement_id = r.etablissement_id
              WHERE r.etablissement_id = $1 AND pr.encaissement_id IS NOT NULL
                AND (r.traite_le AT TIME ZONE $4)::DATE BETWEEN $2 AND $3
                AND NOT EXISTS (SELECT 1 FROM ent_fin_export_piece x WHERE x.etablissement_id = r.etablissement_id
                                AND x.piece_type = 'rejet' AND x.piece_id = r.id AND x.annule_le IS NULL)
              ORDER BY r.traite_le, r.id",
        )
        .bind(etab)
        .bind(b.debut)
        .bind(b.fin)
        .bind(&fuseau)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if pieces.is_empty() && encs.is_empty() && rejets.is_empty() {
            return Err(conflit("aucune pièce à exporter sur cette période"));
        }
        let mut tiers: BTreeMap<Uuid, String> = BTreeMap::new();
        for cle in pieces
            .iter()
            .map(|x| x.4)
            .chain(encs.iter().map(|x| x.3))
            .chain(rejets.iter().map(|x| x.3))
        {
            if let std::collections::btree_map::Entry::Vacant(v) = tiers.entry(cle) {
                v.insert(tiers_tx(&mut tx, etab, cle).await?);
            }
        }
        let mut ecritures: Vec<Ecriture> = Vec::new();
        // Numéro provisoire par pièce ; remplacé plus bas par le numéro continu persisté (KD-03).
        let mut num = 0_u32;
        for (id, type_piece, numero, _foyer, cle, total, date) in &pieces {
            num += 1;
            let date = *date;
            let comptes: Vec<(String, i64)> = sqlx::query_as(
                "SELECT CASE WHEN l.categorie = 'reduction' THEN '709000'
                             WHEN l.categorie = 'bourse' THEN '441000'
                             ELSE coalesce(a.compte_produit, '706000') END AS compte,
                        sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT
                   FROM ent_fac_ligne l
                   LEFT JOIN ent_fac_ligne o ON o.id = l.ligne_origine_id AND o.etablissement_id = l.etablissement_id
                   LEFT JOIN ent_fin_article a ON a.id = coalesce(l.article_id, o.article_id)
                        AND a.etablissement_id = l.etablissement_id
                  WHERE l.etablissement_id = $1 AND l.facture_id = $2
                  GROUP BY 1 ORDER BY 1",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let lettrage: Option<(Option<String>, Option<NaiveDate>)> = sqlx::query_as(
                "SELECT code, (created_at AT TIME ZONE $3)::DATE FROM ent_fin_lettrage
                  WHERE etablissement_id = $1 AND facture_id = $2 AND code IS NOT NULL LIMIT 1",
            )
            .bind(etab)
            .bind(id)
            .bind(&fuseau)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let libelle = if type_piece == "avoir" {
                format!("Avoir {numero}")
            } else {
                format!("Facture {numero}")
            };
            let aux = tiers.get(cle).cloned();
            let (code, date_let) = lettrage.map(|l| (l.0, l.1)).unwrap_or((None, None));
            let ligne = |compte: &str,
                         aux: Option<String>,
                         debit: i64,
                         credit: i64,
                         lettre: bool| Ecriture {
                journal: p.journal_ventes.clone(),
                numero: num,
                date,
                compte: compte.into(),
                auxiliaire: aux,
                piece: numero.clone(),
                libelle: libelle.clone(),
                debit,
                credit,
                lettrage: if lettre { code.clone() } else { None },
                date_lettrage: if lettre { date_let } else { None },
            };
            // Client : débit pour une facture, crédit pour un avoir.
            if *total >= 0 {
                ecritures.push(ligne(&p.compte_clients, aux, *total, 0, true));
            } else {
                ecritures.push(ligne(&p.compte_clients, aux, 0, -*total, true));
            }
            for (compte, s) in comptes {
                if s > 0 {
                    ecritures.push(ligne(&compte, None, 0, s, false));
                } else if s < 0 {
                    ecritures.push(ligne(&compte, None, -s, 0, false));
                }
            }
        }
        for (_, numero, _foyer, cle, montant, le, moyen, code, date_let) in &encs {
            num += 1;
            let annule = *montant < 0;
            let montant = montant.abs();
            let libelle = if annule { format!("Annulation du règlement {numero} ({moyen})") } else { format!("Règlement {numero} ({moyen})") };
            let tresorerie = calcul::compte_tresorerie(moyen, &p.compte_banque, &p.compte_cheques, &p.compte_caisse);
            let aux = tiers.get(cle).cloned();
            let (d, c) = if annule { (0, montant) } else { (montant, 0) };
            for (compte, aux_, debit, credit, lettre) in [
                (tresorerie.to_string(), None, d, c, false),
                (p.compte_clients.clone(), aux, c, d, true),
            ] {
                ecritures.push(Ecriture {
                    journal: p.journal_banque.clone(),
                    numero: num,
                    date: *le,
                    compte,
                    auxiliaire: aux_,
                    piece: numero.clone(),
                    libelle: libelle.clone(),
                    debit,
                    credit,
                    lettrage: if lettre { code.clone() } else { None },
                    date_lettrage: if lettre { *date_let } else { None },
                });
            }
        }
        for (_, numero, _foyer, cle, montant, le) in &rejets {
            num += 1;
            let libelle = format!("Rejet de prélèvement {numero}");
            let aux = tiers.get(cle).cloned();
            for (compte, aux_, debit, credit) in [
                (p.compte_clients.clone(), aux, *montant, 0),
                (p.compte_banque.clone(), None, 0, *montant),
            ] {
                ecritures.push(Ecriture {
                    journal: p.journal_banque.clone(),
                    numero: num,
                    date: *le,
                    compte,
                    auxiliaire: aux_,
                    piece: numero.clone(),
                    libelle: libelle.clone(),
                    debit,
                    credit,
                    lettrage: None,
                    date_lettrage: None,
                });
            }
        }
        let (debit, credit) = calcul::equilibre(&ecritures)
            .map_err(|_| conflit("écritures déséquilibrées : export refusé"))?;
        // KD-03 : numéro continu par (établissement, journal, exercice), alloué dans la transaction.
        let mut alloues: BTreeMap<u32, u32> = BTreeMap::new();
        for e in ecritures.iter_mut() {
            let definitif = match alloues.get(&e.numero) {
                Some(n) => *n,
                None => {
                    let n = numero_continu_tx(&mut tx, etab, &e.journal, calcul::exercice_de(e.date)).await?;
                    alloues.insert(e.numero, n);
                    n
                }
            };
            e.numero = definitif;
        }
        let contenu = calcul::rendre_ecritures(&ecritures, aujourd_hui());
        let empreinte = format!("{:x}", Sha256::digest(contenu.as_bytes()));
        let n = prochain_numero(&mut tx, etab, &format!("export-{}", aujourd_hui().year())).await?;
        let numero = format!("EXP{}-{n:04}", aujourd_hui().year());
        let id = Uuid::new_v4();
        let (created_at,): (DateTime<Utc>,) = sqlx::query_as(
            "INSERT INTO ent_fin_export (id, etablissement_id, numero, debut, fin, format, nb_ecritures,
                    total_debit_centimes, total_credit_centimes, empreinte, created_by, contenu)
             VALUES ($1, $2, $3, $4, $5, 'scolia_ecritures_v1', $6, $7, $8, $9, $10, $11) RETURNING created_at",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(b.debut)
        .bind(b.fin)
        .bind(ecritures.len() as i32)
        .bind(debit)
        .bind(credit)
        .bind(&empreinte)
        .bind(actor)
        .bind(&contenu)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut marques: BTreeMap<(String, Uuid), ()> = BTreeMap::new();
        for (pid, type_piece, ..) in &pieces {
            marques.insert((type_piece.clone(), *pid), ());
        }
        for (eid, ..) in &encs {
            marques.insert(("encaissement".into(), *eid), ());
        }
        for (rid, ..) in &rejets {
            marques.insert(("rejet".into(), *rid), ());
        }
        for (piece_type, piece_id) in marques.keys() {
            sqlx::query(
                "INSERT INTO ent_fin_export_piece (etablissement_id, export_id, piece_type, piece_id)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(etab)
            .bind(id)
            .bind(piece_type)
            .bind(piece_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        publier_finance(
            &mut tx,
            etab,
            types::FAC_EXPORT_COMPTABLE,
            AggregateKind::Facture,
            etab,
            None,
            json!({ "export_id": id, "numero": numero, "debut": b.debut, "fin": b.fin,
                    "ecritures": ecritures.len(), "empreinte": empreinte }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "export_comptable.produire", "export")
                .objet(id)
                .detail(&format!("{} écritures du {} au {}", ecritures.len(), b.debut, b.fin)),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportComptableDto {
            id,
            numero,
            debut: b.debut,
            fin: b.fin,
            format: "scolia_ecritures_v1".into(),
            nb_ecritures: ecritures.len() as i32,
            total_debit_centimes: debit,
            total_credit_centimes: credit,
            empreinte,
            created_at,
            annule_le: None,
            contenu: Some(contenu),
        })
    }

    /// KD-01 : re-téléchargement à l'identique du fichier d'un export déjà produit.
    pub async fn export_comptable_contenu_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        export: Uuid,
    ) -> Result<ExportComptableDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<ExportRow> = sqlx::query_as(
            "SELECT id, numero, debut, fin, format, nb_ecritures, total_debit_centimes, total_credit_centimes,
                    empreinte, created_at, annule_le, contenu
               FROM ent_fin_export WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(export)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let r = r.ok_or_else(introuvable)?;
        // Un fichier sans contenu conservé (export antérieur à CG0) ne peut pas être resservi.
        let contenu = r
            .contenu
            .clone()
            .ok_or_else(|| conflit("contenu non conservé pour cet export (antérieur à CG0)"))?;
        if format!("{:x}", Sha256::digest(contenu.as_bytes())) != r.empreinte {
            return Err(conflit("empreinte du fichier conservé différente : export altéré"));
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "export_comptable.retelecharger", "export")
                .objet(export),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(r.into_dto(true))
    }

    /// R-CG14 : annulation tracée d'un export (motif obligatoire) ; ses pièces redeviennent
    /// exportables. Le fichier et l'empreinte de l'export annulé restent consultables.
    pub async fn annuler_export_comptable_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        export: Uuid,
        motif: &str,
    ) -> Result<ExportComptableDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let motif = motif.trim();
        if motif.chars().count() < 5 || motif.chars().count() > 500 {
            return Err(invalide("motif d'annulation : de 5 à 500 caractères"));
        }
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_fin_export:' || $1::TEXT, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r: Option<(Option<DateTime<Utc>>,)> = sqlx::query_as(
            "SELECT annule_le FROM ent_fin_export WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(export)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match r {
            None => return Err(introuvable()),
            Some((Some(_),)) => return Err(conflit("export déjà annulé")),
            Some((None,)) => {}
        }
        sqlx::query(
            "UPDATE ent_fin_export SET annule_le = now(), annule_par = $3, annule_motif = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(export)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_fin_export_piece SET annule_le = now()
              WHERE etablissement_id = $1 AND export_id = $2 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(export)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "export_comptable.annuler", "export")
                .objet(export)
                .detail(motif),
        )
        .await?;
        let r: ExportRow = sqlx::query_as(
            "SELECT id, numero, debut, fin, format, nb_ecritures, total_debit_centimes, total_credit_centimes,
                    empreinte, created_at, annule_le, contenu
               FROM ent_fin_export WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(export)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.into_dto(false))
    }

    pub async fn exports_comptables_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ExportComptableDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<ExportRow> = sqlx::query_as(
            "SELECT id, numero, debut, fin, format, nb_ecritures, total_debit_centimes, total_credit_centimes,
                    empreinte, created_at, annule_le, NULL::TEXT AS contenu
               FROM ent_fin_export WHERE etablissement_id = $1 ORDER BY created_at DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(|r| r.into_dto(false)).collect())
    }
}

#[derive(sqlx::FromRow)]
struct ExportRow {
    id: Uuid,
    numero: String,
    debut: NaiveDate,
    fin: NaiveDate,
    format: String,
    nb_ecritures: i32,
    total_debit_centimes: i64,
    total_credit_centimes: i64,
    empreinte: String,
    created_at: DateTime<Utc>,
    annule_le: Option<DateTime<Utc>>,
    contenu: Option<String>,
}

impl ExportRow {
    fn into_dto(self, avec_contenu: bool) -> ExportComptableDto {
        ExportComptableDto {
            id: self.id,
            numero: self.numero,
            debut: self.debut,
            fin: self.fin,
            format: self.format,
            nb_ecritures: self.nb_ecritures,
            total_debit_centimes: self.total_debit_centimes,
            total_credit_centimes: self.total_credit_centimes,
            empreinte: self.empreinte,
            created_at: self.created_at,
            annule_le: self.annule_le,
            contenu: if avec_contenu { self.contenu } else { None },
        }
    }
}

/// KD-03 : prochain numéro d'écriture, continu par (établissement, journal, exercice).
async fn numero_continu_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    journal: &str,
    exercice: i16,
) -> Result<u32, EntDbError> {
    let n: i64 = sqlx::query_scalar(
        "INSERT INTO ent_fin_export_compteur (etablissement_id, journal, exercice, dernier)
         VALUES ($1, $2, $3, 1)
         ON CONFLICT (etablissement_id, journal, exercice)
         DO UPDATE SET dernier = ent_fin_export_compteur.dernier + 1, modifie_le = now()
         RETURNING dernier",
    )
    .bind(etab)
    .bind(journal)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    u32::try_from(n).map_err(|_| conflit("compteur d'écritures épuisé"))
}

/// KD-05 : numéro de tiers lisible (`C000123`) porté par le compte débiteur (à défaut, le foyer).
pub(crate) async fn tiers_tx(conn: &mut PgConnection, etab: Uuid, cle: Uuid) -> Result<String, EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_fin_tiers:' || $1::TEXT, 0))")
        .bind(etab)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let existant: Option<String> = sqlx::query_scalar(
        "SELECT numero FROM ent_fin_tiers WHERE etablissement_id = $1 AND compte_id = $2",
    )
    .bind(etab)
    .bind(cle)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(n) = existant {
        return Ok(n);
    }
    let (rang,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(max(substr(numero, 2)::BIGINT), 0) + 1 FROM ent_fin_tiers WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let numero = calcul::numero_tiers(rang);
    sqlx::query("INSERT INTO ent_fin_tiers (etablissement_id, compte_id, numero) VALUES ($1, $2, $3)")
        .bind(etab)
        .bind(cle)
        .bind(&numero)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(numero)
}

#[derive(sqlx::FromRow)]
struct RelanceRow {
    id: Uuid,
    facture_id: Uuid,
    numero: String,
    foyer_id: Uuid,
    foyer: Option<String>,
    palier: i16,
    libelle: String,
    montant_du_centimes: i64,
    jours_retard: i32,
    frais_centimes: i64,
    statut: String,
    proposee_le: DateTime<Utc>,
    decide_le: Option<DateTime<Utc>>,
}

/// Montant qu'une créance peut passer en perte : ce qui est réclamable aujourd'hui à la famille, prélèvement en cours
/// ou non. Comme la relance, il exclut les échéances gelées, ce qu'un organisme doit régler, et toute la pièce tant
/// qu'un report est demandé ou accepté et non échu.
pub(crate) async fn retard_total(conn: &mut PgConnection, etab: Uuid, f: &FactureRow) -> Result<i64, EntDbError> {
    let today = aujourd_hui();
    let (reporte,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_pay_demande d WHERE d.etablissement_id = $1 AND d.facture_id = $2
                AND (d.statut = 'en_attente'
                     OR (d.statut = 'acceptee' AND COALESCE(d.date_retenue, d.date_souhaitee) >= $3)))",
    )
    .bind(etab)
    .bind(f.id)
    .bind(today)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if reporte {
        return Ok(0);
    }
    let du: i64 = echeances_couvertes(conn, etab, f)
        .await?
        .into_iter()
        .filter(|(e, c)| e.date_echeance < today && *c < e.montant_centimes && !e.gelee)
        .map(|(e, c)| e.montant_centimes - c)
        .sum();
    let (attendu,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_centimes), 0)::BIGINT FROM ent_pay_organisme_attente
          WHERE etablissement_id = $1 AND facture_id = $2 AND recu_le IS NULL",
    )
    .bind(etab)
    .bind(f.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok((du - attendu).max(0))
}

/// Montant en retard d'une facture (hors échéances en cours de prélèvement et sommes attendues d'un organisme) et plus grand retard en jours.
pub(crate) async fn retard_de(conn: &mut PgConnection, etab: Uuid, f: &FactureRow) -> Result<(i64, i64), EntDbError> {
    let today = aujourd_hui();
    let (mut du, mut retard_max) = (0_i64, 0_i64);
    for (e, c) in echeances_couvertes(conn, etab, f).await? {
        if e.date_echeance < today
            && c < e.montant_centimes
            && !matches!(e.prelevement.as_deref(), Some("prevu") | Some("exporte"))
            // Une échéance gelée par un surendettement (en cours, effacée ou rétablie) ne se relance plus.
            && !e.gelee
            && !e.perdue
        {
            retard_max = retard_max.max((today - e.date_echeance).num_days());
            du += e.montant_centimes - c;
        }
    }
    if du > 0 {
        // R-P31 : ce qu'un organisme doit régler n'est réclamé à la famille ni à la proposition, ni à l'actualisation, ni à l'envoi.
        let (attendu,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(sum(montant_centimes), 0)::BIGINT FROM ent_pay_organisme_attente
              WHERE etablissement_id = $1 AND facture_id = $2 AND recu_le IS NULL",
        )
        .bind(etab)
        .bind(f.id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        du = (du - attendu).max(0);
    }
    Ok((du, retard_max))
}

/// Palier 0 : quelques jours (réglable, trois par défaut) avant une échéance que la famille règle elle-même, un avis dans l'application, une
/// seule fois. Rien pour ce qui sera prélevé, gelé, passé en perte, attendu d'un organisme, en demande de
/// report ou sous pause de relance.
pub(crate) async fn informer_echeances_proches_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<i64, EntDbError> {
    let avance = crate::structure_etab::structure::entier(conn, etab, "finances.information_echeance_jours").await?;
    let limite = jour + chrono::Duration::days(avance);
    let factures: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture'
            AND EXISTS (SELECT 1 FROM ent_fac_echeance e WHERE e.etablissement_id = f.etablissement_id
                   AND e.facture_id = f.id AND e.date_echeance BETWEEN $2 AND $3)
            AND NOT EXISTS (SELECT 1 FROM ent_fin_relance_pause p WHERE p.etablissement_id = f.etablissement_id
                   AND p.foyer_id = f.foyer_id AND p.levee_le IS NULL AND p.jusqu_au >= $2)
            AND NOT EXISTS (SELECT 1 FROM ent_pay_demande d WHERE d.etablissement_id = f.etablissement_id
                   AND d.facture_id = f.id AND (d.statut = 'en_attente'
                        OR (d.statut = 'acceptee' AND COALESCE(d.date_retenue, d.date_souhaitee) >= $2)))
          ORDER BY f.emise_at"
    ))
    .bind(etab)
    .bind(jour)
    .bind(limite)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut envois = 0;
    for f in factures {
        if crate::paiements_rtransactions::relances_suspendues(conn, etab, f.foyer_id, jour).await? {
            continue;
        }
        let preleve = crate::finances_famille_vue::sera_preleve(conn, etab, f.foyer_id).await?;
        let (attendu,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(sum(montant_centimes), 0)::BIGINT FROM ent_pay_organisme_attente
              WHERE etablissement_id = $1 AND facture_id = $2 AND recu_le IS NULL",
        )
        .bind(etab)
        .bind(f.id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let mut a_la_charge = (f.reste() - attendu).max(0);
        for (e, couvert) in echeances_couvertes(conn, etab, &f).await? {
            let du = (e.montant_centimes - couvert).min(a_la_charge);
            a_la_charge -= du.max(0);
            let pris = match e.rejet_suite.as_deref() {
                Some(suite) => suite == "representation",
                None => preleve || matches!(e.prelevement.as_deref(), Some("prevu" | "exporte")),
            };
            if du <= 0 || pris || e.gelee || e.perdue || e.date_echeance < jour || e.date_echeance > limite {
                continue;
            }
            let corps = format!("Échéance du {} : {}", e.date_echeance.format("%d/%m"), crate::finances::euros(du));
            envois += crate::finances::notifier_payeurs(
                conn,
                etab,
                f.foyer_id,
                e.id,
                "fin.echeance_proche",
                "Échéance à venir",
                &corps,
            )
            .await?;
        }
    }
    Ok(envois)
}

/// Propose les relances dues (aucun envoi) : un palier par facture en retard, hors foyers en pause.
pub(crate) async fn proposer_relances_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Option<Uuid>,
) -> Result<Vec<Uuid>, EntDbError> {
    let paliers = paliers_tx(conn, etab).await?;
    let seuils: Vec<(i16, i16)> = paliers.iter().map(|p| (p.rang, p.jours_retard)).collect();
    let factures: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture'
            AND NOT EXISTS (SELECT 1 FROM ent_fin_relance_pause p WHERE p.etablissement_id = f.etablissement_id
                   AND p.foyer_id = f.foyer_id AND p.levee_le IS NULL AND p.jusqu_au >= $2)
            AND NOT EXISTS (SELECT 1 FROM ent_pay_demande d WHERE d.etablissement_id = f.etablissement_id
                   AND d.facture_id = f.id AND (d.statut = 'en_attente'
                        OR (d.statut = 'acceptee' AND COALESCE(d.date_retenue, d.date_souhaitee) >= $2)))
          ORDER BY f.emise_at"
    ))
    .bind(etab)
    .bind(aujourd_hui())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut nouvelles = Vec::new();
    for f in factures {
        // P4 : aucune relance pendant 10 jours après un remboursement, ni pendant une situation qui les suspend.
        if crate::paiements_rtransactions::relances_suspendues(conn, etab, f.foyer_id, aujourd_hui()).await? {
            continue;
        }
        // `retard_de` ne compte pas les échéances gelées par un surendettement (en cours, effacé ou rétabli).
        let (du, retard_max) = retard_de(conn, etab, &f).await?;
        if du <= 0 {
            continue;
        }
        // Une relance retirée seule (réglée, puis de nouveau due, ou foyer sorti de pause) se rouvre.
        sqlx::query(
            "UPDATE ent_fin_relance SET statut = 'proposee', decide_par = NULL, decide_le = NULL, annulation_motif = NULL,
                    montant_du_centimes = $3, jours_retard = $4
              WHERE etablissement_id = $1 AND facture_id = $2 AND statut = 'annulee' AND annulation_motif IS NOT NULL",
        )
        .bind(etab)
        .bind(f.id)
        .bind(du)
        .bind(retard_max as i32)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        let deja: Vec<i16> = sqlx::query_as::<_, (i16,)>(
            "SELECT palier FROM ent_fin_relance WHERE etablissement_id = $1 AND facture_id = $2",
        )
        .bind(etab)
        .bind(f.id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| r.0)
        .collect();
        let Some(rang) = calcul::palier_a_proposer(retard_max, &seuils, &deja) else {
            continue;
        };
        let palier = paliers.iter().find(|p| p.rang == rang).expect("palier connu");
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_fin_relance (id, etablissement_id, facture_id, foyer_id, palier, libelle,
                    montant_du_centimes, jours_retard, frais_centimes)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (etablissement_id, facture_id, palier) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(f.id)
        .bind(f.foyer_id)
        .bind(rang)
        .bind(&palier.libelle)
        .bind(du)
        .bind(retard_max as i32)
        .bind(palier.frais_centimes)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        if r.rows_affected() == 1 {
            publier_finance(
                conn,
                etab,
                types::FAC_RELANCE_PROPOSEE,
                AggregateKind::Facture,
                f.id,
                None,
                json!({ "relance_id": id, "facture_id": f.id, "foyer_id": f.foyer_id, "palier": rang,
                        "montant_du_centimes": du }),
                actor,
                Causalite::default(),
            )
            .await?;
            nouvelles.push(id);
        }
    }
    Ok(nouvelles)
}

/// Déduit un crédit (trop-perçu ou avoir) d'une facture ouverte du même foyer.
pub(crate) async fn imputer_credit_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    facture: Uuid,
    piece: &str,
    piece_id: Uuid,
    montant: i64,
    actor: Uuid,
) -> Result<(), EntDbError> {
    if piece == "reglement" {
        let r: Option<(String, Option<String>, NaiveDate)> = sqlx::query_as(
            "UPDATE ent_fin_reglement SET non_impute_centimes = non_impute_centimes - $3
              WHERE etablissement_id = $1 AND id = $2 AND non_impute_centimes >= $3
                AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a
                     WHERE a.etablissement_id = $1 AND a.reglement_id = $2)
              RETURNING moyen, reference, recu_le",
        )
        .bind(etab)
        .bind(piece_id)
        .bind(montant)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (moyen, reference, recu_le) = r.ok_or_else(|| conflit("ce crédit n'est plus disponible"))?;
        encaisser_tx(conn, etab, facture, montant, &moyen, reference.as_deref(), recu_le, Some(piece_id), Some(actor)).await?;
    } else {
        sqlx::query(
            "INSERT INTO ent_fin_lettrage (id, etablissement_id, facture_id, piece, piece_id, montant_centimes)
             VALUES ($1, $2, $3, 'avoir', $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(piece_id)
        .bind(montant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        solder_si_paye(conn, etab, facture).await?;
    }
    Ok(())
}

async fn relances_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    statut: Option<&str>,
) -> Result<Vec<RelanceDto>, EntDbError> {
    let rows: Vec<RelanceRow> = sqlx::query_as(
        "SELECT r.id, r.facture_id, f.numero, r.foyer_id, fo.libelle AS foyer, r.palier, r.libelle,
                r.montant_du_centimes, r.jours_retard, r.frais_centimes, r.statut, r.proposee_le, r.decide_le
           FROM ent_fin_relance r
           JOIN ent_fac_facture f ON f.id = r.facture_id AND f.etablissement_id = r.etablissement_id
           LEFT JOIN ent_foyer fo ON fo.id = r.foyer_id AND fo.etablissement_id = r.etablissement_id
          WHERE r.etablissement_id = $1 AND ($2::TEXT IS NULL OR r.statut = $2)
          ORDER BY r.proposee_le DESC LIMIT 1000",
    )
    .bind(etab)
    .bind(statut)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| RelanceDto {
            id: r.id,
            facture_id: r.facture_id,
            facture_numero: r.numero,
            foyer_id: r.foyer_id,
            foyer: r
                .foyer
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Foyer {}", &r.foyer_id.simple().to_string()[..8])),
            palier: r.palier,
            libelle: r.libelle,
            montant_du_centimes: r.montant_du_centimes,
            jours_retard: r.jours_retard,
            frais_centimes: r.frais_centimes,
            statut: r.statut,
            proposee_le: r.proposee_le,
            decide_le: r.decide_le,
        })
        .collect())
}
