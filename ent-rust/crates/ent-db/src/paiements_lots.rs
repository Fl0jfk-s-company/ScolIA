//! Paiements, lot P3b : préparation, validation, fichier pain.008.001.08 et remise des lots de prélèvements
//! (`25_PAIEMENTS.md` §7.4 ; R-P6, R-P9 ; S-173, S-174 ; migration 5506).
//!
//! | Commande / lecture              | Qui                               | Effet                                                                  |
//! |---------------------------------|-----------------------------------|------------------------------------------------------------------------|
//! | `preparer_lot_for_actor`        | `facturation.gerer`               | lot du mois : lignes, **écartés expliqués**, contrôle                   |
//! | `valider_lot_for_actor`         | N3 (`facturation.exporter`)       | validation ; seconde (autre personne) au-delà du seuil S-173            |
//! | `fichier_lot_for_actor`         | N3                                | fichier XML contrôlé, empreinte consignée ; **ne pose pas `remis`**     |
//! | `remettre_lot_for_actor`        | N3                                | geste de remise : prélèvements `exporte`, lot `remis`                   |
//! | `constater_lot_for_actor`       | N3                                | exécution constatée à J+5 ouvrés « sans relevé » (en attendant P5a)     |
//! | `annuler_lot_for_actor`         | N3                                | un lot se refait, il ne se modifie pas                                  |
//!
//! Garanties : un prélèvement n'entre au lot qu'avec un mandat **utilisable** et une pré-notification **prouvée** couvrant son
//! jour et son montant (déclencheurs SQL R-P9 et R-P6, pas seulement ce code) ; un lot validé est figé (déclencheur) ; le
//! créancier doit être actif et utilisable (24 h après un changement de compte) à la préparation, à la validation et à la
//! remise ; le fichier est **contrôlé avant toute remise** et se régénère à l'identique (date-heure consignée) ; `remis` n'est
//! posé que par la remise ; l'exécution constatée sans relevé porte sa mention au journal. Les instants sont injectés.
//!
//! Écartés réservés : `plan_apurement` et `dossier_suspendu` seront posés par le lot P6 (plans, situations) ; les codes existent déjà.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paiements_prelevements::*;
use sqlx::PgConnection;
use std::collections::HashMap;
use uuid::Uuid;

use crate::champs_chiffres::ChampsSensibles;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, echeance_arretee, echeances_couvertes, facture_row, introuvable,
    invalide, mode_paiement, params_tx, prochain_numero, verrou_foyer, FactureRow, SELECT_FACTURE,
};
use crate::finances_sepa::encaisser_tx;
use crate::paiements_creancier::{creancier_actif, creancier_par_id, evt, motif_valide, nom_foyer};
use crate::paiements_pain008::*;
use crate::service::{EntDbError, PgEnt};

const T_MANDAT: &str = "ent_fac_sepa_mandat";

pub const EVT_LOT_PREPARE: &str = "paiements.lot_prepare";
pub const EVT_LOT_VALIDE: &str = "paiements.lot_valide";
pub const EVT_LOT_FICHIER: &str = "paiements.lot_fichier";
pub const EVT_LOT_REMIS: &str = "paiements.lot_remis";
pub const EVT_LOT_ANNULE: &str = "paiements.lot_annule";
pub const EVT_LOT_EXECUTE: &str = "paiements.lot_execute";

/// Écart au mois précédent signalé au contrôle (pourcentage du total).
const ECART_MOIS_ALERTE_POURCENT: i64 = 20;
/// Une ligne plus grosse que ce multiple de la moyenne du lot est « hors norme ».
const HORS_NORME_MULTIPLE: i64 = 3;
/// Un jour ouvré de plus que le dépôt : la banque reçoit le fichier au plus tard la veille ouvrée de l'exécution.
const DELAI_DEPOT_JOURS_OUVRES: u32 = 1;
/// Exécution constatée sans relevé : J+5 ouvrés.
const CONSTAT_SANS_RELEVE_JOURS_OUVRES: u32 = 5;

#[derive(sqlx::FromRow)]
struct LigneLot {
    id: Uuid,
    numero: i64,
    serie: String,
    creancier_id: Uuid,
    mois: NaiveDate,
    statut: String,
    nb_lignes: i32,
    total_centimes: i64,
    nb_ecartes: i32,
    mois_precedent_total_centimes: Option<i64>,
    mois_precedent_nb: Option<i32>,
    premieres_presentations: i32,
    representations: i32,
    montants_hors_norme: i32,
    seuil_seconde_validation_centimes: i64,
    valide_1_par: Option<Uuid>,
    valide_2_par: Option<Uuid>,
    annule_motif: Option<String>,
    cree_le: DateTime<Utc>,
}

const COLS_LOT: &str = "id, numero, serie, creancier_id, mois, statut, nb_lignes, total_centimes, nb_ecartes, mois_precedent_total_centimes,
    mois_precedent_nb, premieres_presentations, representations, montants_hors_norme, seuil_seconde_validation_centimes, valide_1_par,
    valide_2_par, annule_motif, cree_le";

async fn lot_verrouille(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneLot, EntDbError> {
    sqlx::query_as::<_, LigneLot>(&format!(
        "SELECT {COLS_LOT} FROM ent_pay_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

#[derive(sqlx::FromRow)]
#[allow(dead_code)]
struct LigneRemise {
    id: Uuid,
    nom_fichier: String,
    msg_id: String,
    fichier_cree_le: chrono::NaiveDateTime,
    sha256: String,
    nb_transactions: i32,
    somme_centimes: i64,
    schema_version: String,
    controle: String,
    genere_le: DateTime<Utc>,
    remis_le: Option<DateTime<Utc>>,
    mode: Option<String>,
    reference_depot: Option<String>,
}

const COLS_REMISE: &str = "id, nom_fichier, msg_id, fichier_cree_le, sha256, nb_transactions, somme_centimes, schema_version, controle,
    genere_le, remis_le, mode, reference_depot";

async fn remise_du_lot(
    conn: &mut PgConnection,
    etab: Uuid,
    lot: Uuid,
) -> Result<Option<LigneRemise>, EntDbError> {
    sqlx::query_as::<_, LigneRemise>(&format!(
        "SELECT {COLS_REMISE} FROM ent_pay_remise WHERE etablissement_id = $1 AND lot_id = $2"
    ))
    .bind(etab)
    .bind(lot)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

fn remise_dto(r: &LigneRemise) -> RemiseDto {
    RemiseDto {
        id: r.id,
        nom_fichier: r.nom_fichier.clone(),
        sha256: r.sha256.clone(),
        nb_transactions: r.nb_transactions,
        somme_centimes: r.somme_centimes,
        schema_version: r.schema_version.clone(),
        controle: r.controle.clone(),
        genere_le: r.genere_le,
        remis_le: r.remis_le,
        mode: r.mode.clone(),
        reference_depot: r.reference_depot.clone(),
    }
}

fn controle_dto(l: &LigneLot) -> ControleLotDto {
    let mut alertes = Vec::new();
    if let Some(prec) = l.mois_precedent_total_centimes.filter(|p| *p > 0) {
        let ecart = (l.total_centimes - prec) * 100 / prec;
        if ecart.abs() >= ECART_MOIS_ALERTE_POURCENT {
            alertes.push(format!(
                "Total en écart de {ecart} % avec le mois précédent."
            ));
        }
    } else if l.mois_precedent_total_centimes.is_none() && l.nb_lignes > 0 {
        alertes.push("Aucun lot le mois précédent : pas de comparaison possible.".into());
    }
    if l.premieres_presentations > 0 {
        alertes.push(format!(
            "{} première(s) présentation(s) de mandat.",
            l.premieres_presentations
        ));
    }
    if l.representations > 0 {
        alertes.push(format!(
            "{} re-présentation(s) après rejet.",
            l.representations
        ));
    }
    if l.montants_hors_norme > 0 {
        alertes.push(format!(
            "{} montant(s) hors norme (plus de {HORS_NORME_MULTIPLE} fois la moyenne).",
            l.montants_hors_norme
        ));
    }
    ControleLotDto {
        total_centimes: l.total_centimes,
        nb_lignes: l.nb_lignes,
        mois_precedent_total_centimes: l.mois_precedent_total_centimes,
        mois_precedent_nb: l.mois_precedent_nb,
        premieres_presentations: l.premieres_presentations,
        representations: l.representations,
        montants_hors_norme: l.montants_hors_norme,
        alertes,
    }
}

async fn lot_dto(conn: &mut PgConnection, etab: Uuid, l: &LigneLot) -> Result<LotDto, EntDbError> {
    let (nom, ics): (String, String) = sqlx::query_as(
        "SELECT nom, ics FROM ent_pay_creancier WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(l.creancier_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let fichier = remise_du_lot(conn, etab, l.id)
        .await?
        .map(|r| remise_dto(&r));
    Ok(LotDto {
        id: l.id,
        numero: l.numero,
        serie: l.serie.clone(),
        mois: l.mois,
        statut: l.statut.clone(),
        creancier_nom: nom,
        creancier_ics: ics,
        nb_lignes: l.nb_lignes,
        total_centimes: l.total_centimes,
        nb_ecartes: l.nb_ecartes,
        seconde_validation_requise: l.total_centimes > l.seuil_seconde_validation_centimes,
        seuil_seconde_validation_centimes: l.seuil_seconde_validation_centimes,
        valide_1_par: l.valide_1_par,
        valide_2_par: l.valide_2_par,
        annule_motif: l.annule_motif.clone(),
        controle: controle_dto(l),
        fichier,
        cree_le: l.cree_le,
    })
}

fn parse_mois(m: &str) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let (a, mo) = m
        .trim()
        .split_once('-')
        .ok_or(invalide("mois attendu au format AAAA-MM"))?;
    let (a, mo): (i32, u32) = (
        a.parse()
            .map_err(|_| invalide("mois attendu au format AAAA-MM"))?,
        mo.parse()
            .map_err(|_| invalide("mois attendu au format AAAA-MM"))?,
    );
    let premier =
        NaiveDate::from_ymd_opt(a, mo, 1).ok_or(invalide("mois attendu au format AAAA-MM"))?;
    let suivant = if mo == 12 {
        NaiveDate::from_ymd_opt(a + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(a, mo + 1, 1)
    }
    .ok_or(invalide("mois invalide"))?;
    Ok((premier, suivant - Duration::days(1)))
}

fn mois_precedent(premier: NaiveDate) -> NaiveDate {
    let (a, m) = if premier.month() == 1 {
        (premier.year() - 1, 12)
    } else {
        (premier.year(), premier.month() - 1)
    };
    NaiveDate::from_ymd_opt(a, m, 1).unwrap_or(premier)
}

/// Ligne prévue, avant écriture.
struct Prevue {
    foyer: Uuid,
    facture: FactureRow,
    echeance: Uuid,
    mandat: Uuid,
    mandat_version: i32,
    prenotification: Uuid,
    montant: i64,
    date: NaiveDate,
    sequence: &'static str,
    presentation: i16,
    avenant: bool,
}

struct Ecarte {
    foyer: Uuid,
    facture: Option<Uuid>,
    echeance: Option<Uuid>,
    code: &'static str,
    motif: String,
}

#[derive(sqlx::FromRow)]
struct EcheanceCible {
    id: Uuid,
    libelle: String,
    reste: i64,
    date_cible: NaiveDate,
    prenotification: Option<Uuid>,
    prenotification_mandat: Option<Uuid>,
    prenotifiee: Option<Uuid>,
    prouvee: bool,
}

impl PgEnt {
    pub async fn lots_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LotDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lots: Vec<LigneLot> = sqlx::query_as(&format!("SELECT {COLS_LOT} FROM ent_pay_lot WHERE etablissement_id = $1 ORDER BY mois DESC, numero DESC LIMIT 100"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for l in &lots {
            out.push(lot_dto(&mut tx, etab, l).await?);
        }
        Ok(out)
    }

    pub async fn lot_detail_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LotDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l: LigneLot = sqlx::query_as(&format!(
            "SELECT {COLS_LOT} FROM ent_pay_lot WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let lignes: Vec<(Uuid, Uuid, Option<String>, String, String, String, Uuid, i64, NaiveDate, String, i16, bool)> = sqlx::query_as(
            "SELECT g.prelevement_id, g.foyer_id, fo.libelle, f.numero, m.rum, m.iban, m.id, g.montant_centimes, g.date_execution, g.sequence,
                    g.presentation, g.avenant
               FROM ent_pay_lot_ligne g
               JOIN ent_fac_facture f ON f.id = g.facture_id AND f.etablissement_id = g.etablissement_id
               JOIN ent_fac_sepa_mandat m ON m.id = g.mandat_id AND m.etablissement_id = g.etablissement_id
               LEFT JOIN ent_foyer fo ON fo.id = g.foyer_id AND fo.etablissement_id = g.etablissement_id
              WHERE g.etablissement_id = $1 AND g.lot_id = $2 ORDER BY g.ordre",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut dl = Vec::new();
        for (
            prelevement_id,
            foyer_id,
            libelle,
            facture_numero,
            rum,
            iban,
            mandat,
            montant,
            date,
            sequence,
            presentation,
            avenant,
        ) in lignes
        {
            let clair = champs.ouvrir(T_MANDAT, "iban", mandat, &iban)?;
            dl.push(LotLigneDto {
                prelevement_id,
                foyer_id,
                foyer: nom_foyer(&libelle, foyer_id),
                facture_numero,
                rum,
                iban_masque: domain_eleve::masquer_iban(&clair),
                montant_centimes: montant,
                date_execution: date,
                sequence,
                presentation,
                avenant,
            });
        }
        let ecartes: Vec<(Uuid, Option<String>, Option<String>, String, String)> = sqlx::query_as(
            "SELECT e.foyer_id, fo.libelle, f.numero, e.code, e.motif FROM ent_pay_lot_ecarte e
               LEFT JOIN ent_foyer fo ON fo.id = e.foyer_id AND fo.etablissement_id = e.etablissement_id
               LEFT JOIN ent_fac_facture f ON f.id = e.facture_id AND f.etablissement_id = e.etablissement_id
              WHERE e.etablissement_id = $1 AND e.lot_id = $2 ORDER BY fo.libelle, e.cree_le, e.id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lot = lot_dto(&mut tx, etab, &l).await?;
        Ok(LotDetailDto {
            lot,
            lignes: dl,
            ecartes: ecartes
                .into_iter()
                .map(
                    |(foyer_id, libelle, facture_numero, code, motif)| EcarteLotDto {
                        foyer_id,
                        foyer: nom_foyer(&libelle, foyer_id),
                        facture_numero,
                        code,
                        motif,
                    },
                )
                .collect(),
        })
    }

    pub async fn preparer_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparerLotBody,
    ) -> Result<LotDetailDto, EntDbError> {
        self.preparer_lot(etab, actor, role, b, aujourd_hui(), Utc::now())
            .await
    }

    /// Prépare le lot d'un mois. `jour` (Paris) et `maintenant` sont injectés (règle 33).
    pub async fn preparer_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparerLotBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let (premier, dernier) = parse_mois(&b.mois)?;
        let serie = b
            .serie
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("principale")
            .to_string();
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("lot:{etab}:{serie}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let creancier = creancier_actif(&mut tx, etab, &serie)
            .await?
            .ok_or(conflit(
                "aucun créancier SEPA actif : proposez-le et faites-le valider",
            ))?;
        if creancier.utilisable_des.is_none_or(|d| d > maintenant) {
            return Err(conflit(
                "le compte du créancier a changé : aucun lot avant 24 h après sa validation",
            ));
        }
        if serie != "principale" {
            return Err(conflit("les pièces ne sont pas encore rattachées à une série : seule la série principale a des lots"));
        }
        let (vivants,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_lot WHERE etablissement_id = $1 AND serie = $2 AND mois = $3 AND statut <> 'annule'")
            .bind(etab)
            .bind(&serie)
            .bind(premier)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if vivants > 0 {
            return Err(conflit(
                "un lot existe déjà pour ce mois : annulez-le pour le refaire",
            ));
        }
        let p = params_tx(&mut tx, etab).await?;
        let (seuil, frst_actif): (i64, bool) = sqlx::query_as(
            "SELECT COALESCE((SELECT lot_seuil_seconde_validation_centimes FROM ent_fin_parametres WHERE etablissement_id = $1), 5000000),
                    COALESCE((SELECT prelevement_frst_actif FROM ent_fin_parametres WHERE etablissement_id = $1), false)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let _ = p;
        // Première date d'exécution que la banque peut encore recevoir.
        let au_plus_tot =
            ajouter_jours_ouvres(jour_ouvre_suivant_ou_egal(jour), DELAI_DEPOT_JOURS_OUVRES);
        let foyers: Vec<Uuid> = sqlx::query_as::<_, (Uuid,)>(
            "SELECT DISTINCT foyer_id FROM ent_fac_facture WHERE etablissement_id = $1 AND statut = 'emise' AND type_piece = 'facture' ORDER BY foyer_id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| r.0)
        .collect();
        let mut prevues: Vec<Prevue> = Vec::new();
        let mut ecartes: Vec<Ecarte> = Vec::new();
        let mut premiere_par_mandat: HashMap<Uuid, bool> = HashMap::new();
        for foyer in foyers {
            verrou_foyer(&mut tx, etab, foyer).await?;
            let factures: Vec<FactureRow> = sqlx::query_as(&format!(
                "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise' AND f.type_piece = 'facture'
                   ORDER BY f.emise_at, f.created_at"
            ))
            .bind(etab)
            .bind(foyer)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            // Échéances du mois (jour cible = jour annoncé, à défaut le jour ouvré de l'échéance).
            let mut du: Vec<(FactureRow, EcheanceCible)> = Vec::new();
            for f in &factures {
                let (historique,): (i64,) = sqlx::query_as(
                    "SELECT COALESCE(SUM(montant_centimes), 0)::bigint FROM ent_fac_sepa_prelevement
                      WHERE etablissement_id = $1 AND facture_id = $2 AND echeance_id IS NULL AND statut IN ('prevu', 'exporte')",
                )
                .bind(etab)
                .bind(f.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                for (e, couvert) in echeances_couvertes(&mut tx, etab, f).await? {
                    if e.perdue {
                        continue;
                    }
                    let reste = e.montant_centimes - couvert;
                    if reste <= 0 || e.prelevement.is_some() {
                        continue;
                    }
                    // Surendettement : une créance née avant la recevabilité est gelée (C. consom. L.722-2) ; elle se
                    // déclare à la commission, jamais à la banque. Les échéances postérieures restent prélevables.
                    // Vaut aussi après un effacement ou un rétablissement personnel, qui éteignent la dette (règle unique, 5514).
                    if echeance_gelee(&mut tx, etab, foyer, e.date_echeance).await? {
                        ecartes.push(Ecarte {
                            foyer,
                            facture: Some(f.id),
                            echeance: Some(e.id),
                            code: "dossier_suspendu",
                            motif: format!(
                                "facture {} : échéance antérieure à la recevabilité d'une procédure de surendettement",
                                f.numero
                            ),
                        });
                        continue;
                    }
                    // Départ de l'élève : l'arrêt tient jusqu'à l'avoir de sortie (7290).
                    if e.date_echeance <= dernier
                        && echeance_arretee(&mut tx, etab, f.id, e.date_echeance).await?
                    {
                        ecartes.push(Ecarte {
                            foyer,
                            facture: Some(f.id),
                            echeance: Some(e.id),
                            code: "reporte_comptabilite",
                            motif: format!(
                                "facture {} : prélèvements arrêtés au départ de l'élève, avoir de sortie à valider",
                                f.numero
                            ),
                        });
                        continue;
                    }
                    let derniere: Option<(Uuid, Uuid, NaiveDate, bool)> = sqlx::query_as(
                        "SELECT p.id, p.mandat_id, l.date_prevue, p.remise_prouvee_le IS NOT NULL
                           FROM ent_pay_prenotification_echeance l
                           JOIN ent_pay_prenotification p ON p.etablissement_id = l.etablissement_id AND p.id = l.prenotification_id
                          WHERE l.etablissement_id = $1 AND l.echeance_id = $2 AND p.annulee_le IS NULL
                          ORDER BY p.cree_le DESC, p.id DESC LIMIT 1",
                    )
                    .bind(etab)
                    .bind(e.id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    // La famille a prévenu ou demandé un report (R-P26) : rien ne part avant la réponse ou la nouvelle date.
                    let due_le = match crate::paiements_demandes::suite_demande(&mut tx, etab, e.id)
                        .await?
                    {
                        crate::paiements_demandes::Suite::Libre => e.date_echeance,
                        crate::paiements_demandes::Suite::ReporteeAu(d) => d,
                        crate::paiements_demandes::Suite::Retenue => {
                            ecartes.push(Ecarte {
                                foyer,
                                facture: Some(f.id),
                                echeance: Some(e.id),
                                code: "demande_famille",
                                motif: format!(
                                    "facture {} : la famille a signalé une difficulté ou demandé un report",
                                    f.numero
                                ),
                            });
                            continue;
                        }
                    };
                    let date_cible = derniere
                        .map(|d| d.2)
                        .filter(|d| *d >= due_le || due_le == e.date_echeance)
                        .unwrap_or_else(|| jour_ouvre_suivant_ou_egal(due_le));
                    if date_cible > dernier {
                        continue;
                    }
                    if historique > 0 {
                        ecartes.push(Ecarte {
                            foyer,
                            facture: Some(f.id),
                            echeance: Some(e.id),
                            code: "prelevement_historique",
                            motif: format!(
                                "facture {} : un prélèvement historique est déjà ouvert",
                                f.numero
                            ),
                        });
                        continue;
                    }
                    let prenotifiee: Option<(Option<Uuid>,)> = sqlx::query_as(
                        "SELECT public.ent_pay_echeance_prenotifiee($1, $2, $3, $4)",
                    )
                    .bind(etab)
                    .bind(e.id)
                    .bind(date_cible)
                    .bind(reste)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    du.push((
                        f.clone(),
                        EcheanceCible {
                            id: e.id,
                            libelle: e.libelle.clone(),
                            reste,
                            date_cible,
                            prenotification: derniere.map(|d| d.0),
                            prenotification_mandat: derniere.map(|d| d.1),
                            prenotifiee: prenotifiee.and_then(|x| x.0),
                            prouvee: derniere.is_some_and(|d| d.3),
                        },
                    ));
                }
            }
            if du.is_empty() {
                continue;
            }
            if b.exclure_foyers.contains(&foyer) {
                ecartes.push(Ecarte {
                    foyer,
                    facture: None,
                    echeance: None,
                    code: "retire_a_la_main",
                    motif: "famille retirée de ce lot à la main".into(),
                });
                continue;
            }
            // Raisons qui valent pour tout le foyer.
            if mode_paiement(&mut tx, etab, foyer).await? == "manuel" {
                ecartes.push(Ecarte {
                    foyer,
                    facture: None,
                    echeance: None,
                    code: "paiement_manuel",
                    motif: "le foyer paie manuellement".into(),
                });
                continue;
            }
            // Situation ouverte qui suspend (deuil, procédure, contestation…) ou plan d'apurement en cours :
            // le foyer n'est jamais prélevé (R-F20, fiche P3b, échéancier dérogatoire du plan).
            let (suspension,): (Option<String>,) =
                sqlx::query_as("SELECT public.ent_pay_prelevement_suspendu($1, $2)")
                    .bind(etab)
                    .bind(foyer)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
            if let Some(code) = suspension {
                ecartes.push(Ecarte {
                    foyer,
                    facture: None,
                    echeance: None,
                    code: if code == "dossier_suspendu" {
                        "dossier_suspendu"
                    } else {
                        "plan_apurement"
                    },
                    motif: if code == "dossier_suspendu" {
                        "une situation ouverte suspend les prélèvements de ce foyer".into()
                    } else {
                        "un plan d'apurement est en cours".into()
                    },
                });
                continue;
            }
            let mandats: Vec<(Uuid, String, i32, bool)> = sqlx::query_as(
                "SELECT id, statut, version, ent_fin_mandat_utilisable(etablissement_id, id) FROM ent_fac_sepa_mandat
                  WHERE etablissement_id = $1 AND foyer_id = $2 ORDER BY created_at DESC",
            )
            .bind(etab)
            .bind(foyer)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let utilisables: Vec<&(Uuid, String, i32, bool)> =
                mandats.iter().filter(|m| m.3).collect();
            if utilisables.is_empty() {
                let (code, motif) = if mandats.iter().any(|m| m.1 == "suspendu") {
                    ("mandat_suspendu", "le mandat est suspendu")
                } else if mandats.iter().any(|m| m.1 == "caduc") {
                    (
                        "mandat_caduc",
                        "le mandat est caduc (36 mois sans prélèvement)",
                    )
                } else {
                    (
                        "mandat_absent",
                        "aucun mandat actif utilisable pour ce foyer",
                    )
                };
                ecartes.push(Ecarte {
                    foyer,
                    facture: None,
                    echeance: None,
                    code,
                    motif: motif.into(),
                });
                continue;
            }
            let report = crate::finances_sepa::reporte_jusqu_au(&mut tx, etab, foyer).await?;
            for (f, c) in du {
                if report.is_some_and(|j| c.date_cible <= j) {
                    ecartes.push(Ecarte {
                        foyer,
                        facture: Some(f.id),
                        echeance: Some(c.id),
                        code: "reporte_comptabilite",
                        motif: format!(
                            "facture {} : famille retirée du prélèvement par la comptabilité",
                            f.numero
                        ),
                    });
                    continue;
                }
                // Le mandat annoncé s'il sert encore, sinon un mandat utilisable du foyer.
                // Jamais un autre mandat que celui annoncé au payeur (R-P6) : sinon l'échéance est écartée.
                let annonce = c
                    .prenotification_mandat
                    .and_then(|m| utilisables.iter().find(|u| u.0 == m));
                if c.prenotification_mandat.is_some() && annonce.is_none() {
                    ecartes.push(Ecarte {
                        foyer,
                        facture: Some(f.id),
                        echeance: Some(c.id),
                        code: "prenotification_inadaptee",
                        motif: "le mandat annoncé dans la pré-notification ne sert plus".into(),
                    });
                    continue;
                }
                let mandat = annonce
                    .or_else(|| utilisables.first())
                    .map(|m| (m.0, m.2))
                    .unwrap_or((utilisables[0].0, utilisables[0].2));
                let ics_signe: Option<(String,)> = sqlx::query_as(
                    "SELECT creancier_ics FROM ent_fin_mandat_preuve WHERE etablissement_id = $1 AND mandat_id = $2 ORDER BY signe_le DESC LIMIT 1",
                )
                .bind(etab)
                .bind(mandat.0)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                if ics_signe.as_ref().is_some_and(|(i,)| *i != creancier.ics) {
                    ecartes.push(Ecarte { foyer, facture: Some(f.id), echeance: Some(c.id), code: "mandat_autre_creancier",
                        motif: format!("facture {} : le mandat a été signé pour un autre identifiant créancier", f.numero) });
                    continue;
                }
                let libelle = format!("facture {}, {}", f.numero, c.libelle);
                if c.prenotification.is_none() || !c.prouvee {
                    ecartes.push(Ecarte {
                        foyer,
                        facture: Some(f.id),
                        echeance: Some(c.id),
                        code: "sans_prenotification",
                        motif: format!(
                            "{libelle} : pré-notification non remise ou remise non prouvée"
                        ),
                    });
                    continue;
                }
                let Some(prenotif) = c.prenotifiee else {
                    ecartes.push(Ecarte { foyer, facture: Some(f.id), echeance: Some(c.id), code: "prenotification_inadaptee",
                        motif: format!("{libelle} : la pré-notification ne couvre plus ce jour, ce montant ou ce délai (en refaire une spécifique)") });
                    continue;
                };
                if c.date_cible < au_plus_tot {
                    ecartes.push(Ecarte { foyer, facture: Some(f.id), echeance: Some(c.id), code: "date_trop_proche",
                        motif: format!("{libelle} : le jour annoncé ({}) est trop proche pour la banque ; refaire une pré-notification", c.date_cible.format("%d/%m/%Y")) });
                    continue;
                }
                let (rejets_meme_annonce,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND echeance_id = $2 AND statut = 'rejete' AND prenotification_id = $3",
                )
                .bind(etab)
                .bind(c.id)
                .bind(prenotif)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if rejets_meme_annonce > 0 {
                    ecartes.push(Ecarte { foyer, facture: Some(f.id), echeance: Some(c.id), code: "deja_presentee",
                        motif: format!("{libelle} : déjà présentée sous cette annonce ; une pré-notification spécifique est nécessaire") });
                    continue;
                }
                let (rejets,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND echeance_id = $2 AND statut = 'rejete'")
                    .bind(etab)
                    .bind(c.id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                // Séquence : FRST seulement si le paramètre S-174 est actif et que le mandat n'a jamais servi.
                let jamais_servi = match premiere_par_mandat.get(&mandat.0) {
                    Some(v) => *v,
                    None => {
                        let (avant,): (i64,) = sqlx::query_as(
                            "SELECT count(*) FROM ent_fac_sepa_prelevement p WHERE p.etablissement_id = $1 AND p.mandat_id = $2 AND (p.statut IN ('exporte', 'execute') OR EXISTS (SELECT 1 FROM ent_pay_rtransaction r WHERE r.etablissement_id = p.etablissement_id AND r.prelevement_id = p.id))",
                        )
                        .bind(etab)
                        .bind(mandat.0)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db)?;
                        premiere_par_mandat.insert(mandat.0, avant == 0);
                        avant == 0
                    }
                };
                let mut sequence = if frst_actif && jamais_servi {
                    "FRST"
                } else {
                    "RCUR"
                };
                let (avenant, banque_changee) =
                    avenant_du_mandat(&mut tx, &champs, etab, mandat.0, None).await?;
                if banque_changee {
                    sequence = "FRST";
                }
                prevues.push(Prevue {
                    foyer,
                    facture: f,
                    echeance: c.id,
                    mandat: mandat.0,
                    mandat_version: mandat.1,
                    prenotification: prenotif,
                    montant: c.reste,
                    date: c.date_cible,
                    sequence,
                    presentation: (rejets + 1) as i16,
                    avenant: avenant.is_some(),
                });
            }
        }
        // Contrôle.
        let total: i64 = prevues.iter().map(|x| x.montant).sum();
        let nb = prevues.len() as i32;
        let premieres = prevues
            .iter()
            .filter(|x| premiere_par_mandat.get(&x.mandat).copied().unwrap_or(false))
            .count() as i32;
        let representations = prevues.iter().filter(|x| x.presentation > 1).count() as i32;
        let hors_norme = if nb > 0 {
            let moyenne = (total / i64::from(nb)).max(1);
            prevues
                .iter()
                .filter(|x| x.montant > moyenne * HORS_NORME_MULTIPLE)
                .count() as i32
        } else {
            0
        };
        let prec: Option<(i64, i32)> = sqlx::query_as(
            "SELECT total_centimes, nb_lignes FROM ent_pay_lot WHERE etablissement_id = $1 AND serie = $2 AND mois = $3 AND statut <> 'annule' ORDER BY numero DESC LIMIT 1",
        )
        .bind(etab)
        .bind(&serie)
        .bind(mois_precedent(premier))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let lot_id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "sepa-lot").await?;
        sqlx::query(
            "INSERT INTO ent_pay_lot (id, etablissement_id, numero, serie, creancier_id, mois, statut, nb_lignes, total_centimes, nb_ecartes,
                    mois_precedent_total_centimes, mois_precedent_nb, premieres_presentations, representations, montants_hors_norme,
                    seuil_seconde_validation_centimes, cree_par, cree_le)
             VALUES ($1,$2,$3,$4,$5,$6,'prepare',$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)",
        )
        .bind(lot_id)
        .bind(etab)
        .bind(numero)
        .bind(&serie)
        .bind(creancier.id)
        .bind(premier)
        .bind(nb)
        .bind(total)
        .bind(ecartes.len() as i32)
        .bind(prec.map(|p| p.0))
        .bind(prec.map(|p| p.1))
        .bind(premieres)
        .bind(representations)
        .bind(hors_norme)
        .bind(seuil)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, x) in prevues.iter().enumerate() {
            let prelevement = Uuid::new_v4();
            let e2e = format!(
                "{}-{}",
                x.facture
                    .numero
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .take(20)
                    .collect::<String>(),
                &prelevement.simple().to_string()[..10]
            );
            sqlx::query(
                "INSERT INTO ent_fac_sepa_prelevement (id, etablissement_id, mandat_id, facture_id, foyer_id, montant_centimes, date_execution, end_to_end_id,
                        statut, created_by_user_id, echeance_id, presentation, prenotification_id, lot_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'prevu',$9,$10,$11,$12,$13)",
            )
            .bind(prelevement)
            .bind(etab)
            .bind(x.mandat)
            .bind(x.facture.id)
            .bind(x.foyer)
            .bind(x.montant)
            .bind(x.date)
            .bind(&e2e)
            .bind(actor)
            .bind(x.echeance)
            .bind(x.presentation)
            .bind(x.prenotification)
            .bind(lot_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_pay_lot_ligne (id, etablissement_id, lot_id, ordre, prelevement_id, echeance_id, facture_id, foyer_id, mandat_id, mandat_version,
                        prenotification_id, montant_centimes, date_execution, sequence, presentation, avenant, cree_le)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lot_id)
            .bind(i as i32 + 1)
            .bind(prelevement)
            .bind(x.echeance)
            .bind(x.facture.id)
            .bind(x.foyer)
            .bind(x.mandat)
            .bind(x.mandat_version)
            .bind(x.prenotification)
            .bind(x.montant)
            .bind(x.date)
            .bind(x.sequence)
            .bind(x.presentation)
            .bind(x.avenant)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for e in &ecartes {
            sqlx::query(
                "INSERT INTO ent_pay_lot_ecarte (id, etablissement_id, lot_id, foyer_id, facture_id, echeance_id, code, motif, cree_le)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lot_id)
            .bind(e.foyer)
            .bind(e.facture)
            .bind(e.echeance)
            .bind(e.code)
            .bind(e.motif.chars().take(300).collect::<String>())
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        evt(
            &mut tx,
            etab,
            EVT_LOT_PREPARE,
            lot_id,
            Some(actor),
            &[("mois", premier.format("%Y-%m").to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "lot.preparer",
                "lot",
            )
            .objet(lot_id)
            .montant(total)
            .detail(&format!(
                "lot {numero} de {} : {nb} prélèvement(s), {} écarté(s)",
                premier.format("%Y-%m"),
                ecartes.len()
            )),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.lot_detail_for_actor(etab, actor, role, lot_id).await
    }

    pub async fn valider_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LotDto, EntDbError> {
        self.valider_lot(etab, actor, role, id, Utc::now()).await
    }

    /// N3 ; seconde validation par une autre personne au-delà du seuil (S-173). Le lot est revérifié à chaque validation.
    pub async fn valider_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        match l.statut.as_str() {
            "prepare" | "attente_seconde_validation" => {}
            _ => return Err(conflit("ce lot n'attend pas de validation")),
        }
        if l.nb_lignes == 0 {
            return Err(conflit("lot vide : rien à valider"));
        }
        let (signalees,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pay_lot_ligne g JOIN ent_pay_demande d
                    ON d.etablissement_id = g.etablissement_id AND d.echeance_id = g.echeance_id
                 JOIN ent_fac_sepa_prelevement p ON p.etablissement_id = g.etablissement_id AND p.id = g.prelevement_id
              WHERE g.etablissement_id = $1 AND g.lot_id = $2 AND d.statut NOT IN ('refusee', 'levee')
                AND (d.statut = 'en_attente' OR COALESCE(d.date_retenue, d.date_souhaitee) IS NULL
                     OR p.date_execution < COALESCE(d.date_retenue, d.date_souhaitee)))",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if signalees {
            return Err(conflit(
                "une famille a signalé une difficulté sur une ligne : refaites le lot (ou retirez la famille)",
            ));
        }
        verifier_lot(&mut tx, etab, &l, maintenant).await?;
        let seconde = l.statut == "attente_seconde_validation";
        if seconde {
            if crate::individu::meme_individu_opt(&mut tx, etab, l.valide_1_par, actor).await? {
                return Err(conflit(
                    "la seconde validation doit venir d'une autre personne",
                ));
            }
            sqlx::query("UPDATE ent_pay_lot SET valide_2_par = $3, valide_2_le = $4, statut = 'valide' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else if l.total_centimes > l.seuil_seconde_validation_centimes {
            sqlx::query("UPDATE ent_pay_lot SET valide_1_par = $3, valide_1_le = $4, statut = 'attente_seconde_validation' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query("UPDATE ent_pay_lot SET valide_1_par = $3, valide_1_le = $4, statut = 'valide' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        evt(
            &mut tx,
            etab,
            EVT_LOT_VALIDE,
            id,
            Some(actor),
            &[("seconde", seconde.to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                if seconde {
                    "lot.valider_seconde"
                } else {
                    "lot.valider"
                },
                "lot",
            )
            .objet(id)
            .montant(l.total_centimes),
        )
        .await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, &l).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn annuler_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<LotDto, EntDbError> {
        self.annuler_lot_atteste_for_actor(etab, actor, role, id, motif, false)
            .await
    }

    /// Annule un lot non remis. Dès que son fichier est produit, il a pu être déposé sans que la remise soit déclarée : la personne
    /// atteste alors (`non_depose`) qu'il ne l'a **pas** été, et l'attestation reste au journal avec l'empreinte du fichier.
    pub async fn annuler_lot_atteste_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
        non_depose: bool,
    ) -> Result<LotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let motif = motif_valide(motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if !matches!(
            l.statut.as_str(),
            "prepare" | "attente_seconde_validation" | "valide"
        ) {
            return Err(conflit(
                "seul un lot non remis s'annule (après remise : rejet ou révocation, lot P4)",
            ));
        }
        // Le fichier a déjà été produit : il a pu être déposé sur le portail de la banque sans que le geste « remis » soit posé.
        // Refaire un lot du même mois risquerait un double prélèvement : il faut attester qu'il n'a pas été déposé. S'il l'a été,
        // la remise se constate (`depose_le`), puis le lot se révoque au besoin (lot P4).
        let fichier = remise_du_lot(&mut tx, etab, id).await?;
        if fichier.is_some() && !non_depose {
            return Err(conflit(
                "le fichier de ce lot a été produit : attester qu'il n'a pas été déposé à la banque pour annuler le lot, ou constater le dépôt",
            ));
        }
        let attestation = fichier.map(|f| {
            format!(
                "fichier {} (empreinte {}) attesté non déposé à la banque",
                f.nom_fichier,
                &f.sha256[..12]
            )
        });
        sqlx::query("UPDATE ent_fac_sepa_prelevement SET statut = 'annule' WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'prevu'")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_pay_lot SET statut = 'annule', annule_par = $3, annule_le = now(), annule_motif = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(&mut tx, etab, EVT_LOT_ANNULE, id, Some(actor), &[]).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "lot.annuler",
                "lot",
            )
            .objet(id)
            .motif(&motif)
            .detail(attestation.as_deref().unwrap_or("aucun fichier produit")),
        )
        .await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, &l).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn fichier_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(Vec<u8>, String, RemiseDto), EntDbError> {
        self.fichier_lot(etab, actor, role, id, Utc::now()).await
    }

    /// Génère (ou régénère à l'identique) le fichier du lot validé. **Le statut `remis` n'est jamais posé ici.**
    pub async fn fichier_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(Vec<u8>, String, RemiseDto), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if !matches!(l.statut.as_str(), "valide" | "remis" | "execute") {
            return Err(conflit("le fichier ne se génère que pour un lot validé"));
        }
        let existante = remise_du_lot(&mut tx, etab, id).await?;
        let cdtr = creancier_par_id(&mut tx, etab, l.creancier_id).await?;
        if existante.is_none() {
            if cdtr.etat != "actif" || cdtr.utilisable_des.is_none_or(|d| d > maintenant) {
                return Err(conflit("le créancier du lot n'est plus actif ou pas encore utilisable : annulez le lot et refaites-le"));
            }
            verifier_lot(&mut tx, etab, &l, maintenant).await?;
        }
        let cree_le = existante
            .as_ref()
            .map(|r| r.fichier_cree_le)
            .unwrap_or_else(|| maintenant.naive_utc().with_nanosecond_zero());
        let msg_id = format!("SDD-{:06}-{}", l.numero, cree_le.format("%Y%m%d"));
        let lignes = lignes_fichier(&mut tx, &champs, etab, id).await?;
        let fichier_cdtr = CreancierFichier {
            nom: cdtr.nom.clone(),
            ics: cdtr.ics.clone(),
            iban: cdtr.iban.clone(),
            bic: cdtr.bic.clone(),
            adresse: AdresseFichier {
                rue: cdtr.rue.clone(),
                numero: cdtr.numero.clone(),
                code_postal: cdtr.code_postal.clone(),
                ville: cdtr.ville.clone(),
                pays: cdtr.pays.clone(),
            },
        };
        let xml = generer_pain008(&msg_id, cree_le, &fichier_cdtr, &lignes).map_err(|e| {
            tracing::error!(erreur = %e, "pain.008 : génération impossible");
            invalide("génération du fichier impossible")
        })?;
        let rapport = valider_pain008(&xml).map_err(|erreurs| {
            tracing::error!(
                ?erreurs,
                "pain.008 : fichier refusé par le contrôle de schéma"
            );
            invalide("le fichier pain.008 est refusé par le contrôle de schéma : rien n'est remis")
        })?;
        if rapport.nb_transactions as i32 != l.nb_lignes
            || rapport.somme_centimes != l.total_centimes
        {
            return Err(conflit("le fichier ne correspond pas au lot (nombre ou total) : annulez le lot et refaites-le"));
        }
        let sha = crate::documents_signature::sha256_hex(xml.as_bytes());
        let remise = match existante {
            Some(r) => {
                if r.sha256 != sha {
                    return Err(conflit("le fichier ne correspond plus à celui consigné (mandat ou créancier modifié) : annulez le lot et refaites-le"));
                }
                r
            }
            None => {
                let nom = format!(
                    "SDD_{}_{:06}_{}.xml",
                    nom_fichier_sur(&cdtr.ics),
                    l.numero,
                    cree_le.format("%Y%m%d")
                );
                let rid = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_pay_remise (id, etablissement_id, lot_id, nom_fichier, msg_id, fichier_cree_le, sha256, nb_transactions, somme_centimes,
                            schema_version, controle, genere_par, genere_le)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
                )
                .bind(rid)
                .bind(etab)
                .bind(id)
                .bind(&nom)
                .bind(&msg_id)
                .bind(cree_le)
                .bind(&sha)
                .bind(rapport.nb_transactions as i32)
                .bind(rapport.somme_centimes)
                .bind(VERSION_PAIN008)
                .bind(format!("contrôle structurel : {} bloc(s), totaux concordants", rapport.blocs))
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                evt(&mut tx, etab, EVT_LOT_FICHIER, id, Some(actor), &[]).await?;
                remise_du_lot(&mut tx, etab, id)
                    .await?
                    .ok_or_else(introuvable)?
            }
        };
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "lot.fichier",
                "lot",
            )
            .objet(id)
            .montant(l.total_centimes)
            .detail(&format!(
                "fichier {} téléchargé (empreinte {})",
                remise.nom_fichier,
                &remise.sha256[..12]
            )),
        )
        .await?;
        let dto = remise_dto(&remise);
        tx.commit().await.map_err(db)?;
        Ok((xml.into_bytes(), dto.nom_fichier.clone(), dto))
    }

    pub async fn remettre_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RemettreLotBody,
    ) -> Result<LotDto, EntDbError> {
        self.remettre_lot(etab, actor, role, id, b, aujourd_hui(), Utc::now())
            .await
    }

    /// Le geste de remise (dépôt sur le portail bancaire) : les prélèvements passent à `exporte`, le lot à `remis`. Avec `depose_le`,
    /// le dépôt est **déjà fait** : la banque a le fichier, on le constate sans revérifier le lot (une famille qui a payé ou révoqué
    /// entre-temps se traite ensuite : révocation, crédit de l'excédent).
    pub async fn remettre_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RemettreLotBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mode = b
            .mode
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or("portail")
            .to_string();
        match mode.as_str() {
            "portail" => {}
            "ebics" => {
                return Err(conflit(
                    "la remise EBICS n'est pas activée (question Q-P2 de la banque)",
                ))
            }
            _ => return Err(invalide("mode de remise : portail")),
        }
        let reference = b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(str::to_string);
        if reference.as_ref().is_some_and(|r| r.chars().count() > 120) {
            return Err(invalide("référence de dépôt trop longue"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.statut != "valide" {
            return Err(conflit("seul un lot validé se remet"));
        }
        let remise = remise_du_lot(&mut tx, etab, id)
            .await?
            .ok_or(conflit("générez et contrôlez le fichier avant la remise"))?;
        if remise.remis_le.is_some() {
            return Err(conflit("ce lot est déjà remis"));
        }
        let mut remis_le = maintenant;
        if let Some(d) = b.depose_le {
            if d > jour || d < crate::finances::date_paris(remise.genere_le) {
                return Err(invalide(
                    "date du dépôt : entre la production du fichier et aujourd'hui",
                ));
            }
            if d < jour {
                // Midi (UTC) du jour déclaré, jamais avant la production du fichier.
                remis_le =
                    d.and_time(chrono::NaiveTime::MIN).and_utc() + chrono::Duration::hours(12);
                remis_le = remis_le.max(remise.genere_le);
            }
            // Un mandat révoqué ou caduc après la production du fichier a annulé ses lignes ici, pas à la banque : elle prélève quand
            // même. Elles repartent avec le lot, pour être constatées (ou rejetées) comme les autres.
            let (reprise,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_fac_sepa_prelevement p WHERE p.etablissement_id = $1 AND p.lot_id = $2 AND p.statut = 'annule'
                    AND EXISTS (SELECT 1 FROM ent_fac_sepa_prelevement a WHERE a.etablissement_id = p.etablissement_id
                                   AND a.echeance_id = p.echeance_id AND a.id <> p.id AND a.statut IN ('prevu', 'exporte', 'execute'))",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if reprise > 0 {
                return Err(conflit(
                    "une échéance de ce lot est déjà reprise par un autre prélèvement : annulez-le avant de constater ce dépôt",
                ));
            }
        }
        if b.depose_le.is_none() {
            let cdtr = creancier_par_id(&mut tx, etab, l.creancier_id).await?;
            if cdtr.etat != "actif" || cdtr.utilisable_des.is_none_or(|d| d > maintenant) {
                return Err(conflit(
                    "le créancier du lot n'est plus actif : annulez le lot et refaites-le",
                ));
            }
            verifier_lot(&mut tx, etab, &l, maintenant).await?;
            let limite =
                ajouter_jours_ouvres(jour_ouvre_suivant_ou_egal(jour), DELAI_DEPOT_JOURS_OUVRES);
            let (trop_tard,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_lot_ligne WHERE etablissement_id = $1 AND lot_id = $2 AND date_execution < $3")
                .bind(etab)
                .bind(id)
                .bind(limite)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if trop_tard > 0 {
                return Err(conflit(
                    "une date d'exécution est dépassée pour la banque : annulez le lot et refaites-le",
                ));
            }
        }
        // Remise du jour : toutes les lignes sont `prevu` (vérifié plus haut).
        sqlx::query("UPDATE ent_fac_sepa_prelevement SET statut = 'exporte' WHERE etablissement_id = $1 AND lot_id = $2 AND (statut = 'prevu' OR ($3 AND statut = 'annule'))")
            .bind(etab)
            .bind(id)
            .bind(b.depose_le.is_some())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_pay_remise SET remis_par = $3, remis_le = $4, mode = $5, reference_depot = $6 WHERE etablissement_id = $1 AND lot_id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(remis_le)
            .bind(&mode)
            .bind(&reference)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // Les avenants sont partis avec ce fichier : plus à transmettre.
        sqlx::query(
            "UPDATE ent_fin_mandat_version SET amendement_a_transmettre = false
              WHERE etablissement_id = $1 AND amendement_a_transmettre
                AND mandat_id IN (SELECT mandat_id FROM ent_pay_lot_ligne WHERE etablissement_id = $1 AND lot_id = $2 AND avenant)",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_pay_lot SET statut = 'remis' WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            EVT_LOT_REMIS,
            id,
            Some(actor),
            &[("mode", mode.clone())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "lot.remettre",
                "lot",
            )
            .objet(id)
            .montant(l.total_centimes)
            .detail(&match b.depose_le {
                Some(d) => format!(
                    "lot {} : dépôt du {} par {mode} constaté après coup",
                    l.numero,
                    d.format("%d/%m/%Y")
                ),
                None => format!("lot {} remis par {mode}", l.numero),
            }),
        )
        .await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, &l).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn constater_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ExecutionLotDto, EntDbError> {
        self.constater_lot(etab, actor, role, id, aujourd_hui())
            .await
    }

    /// À défaut de relevé (camt.054, lot P5a), l'exécution se constate à J+5 jours ouvrés après la date d'exécution, avec la
    /// mention « constaté sans relevé » au journal. Encaissement, lettrage et date de dernière collecte du mandat suivent.
    pub async fn constater_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        jour: NaiveDate,
    ) -> Result<ExecutionLotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.statut != "remis" {
            return Err(conflit("seul un lot remis se constate"));
        }
        let lignes: Vec<(Uuid, Uuid, Uuid, Uuid, i64, NaiveDate, String)> = sqlx::query_as(
            "SELECT p.id, p.foyer_id, p.facture_id, p.mandat_id, p.montant_centimes, p.date_execution, p.end_to_end_id
               FROM ent_fac_sepa_prelevement p WHERE p.etablissement_id = $1 AND p.lot_id = $2 AND p.statut = 'exporte' ORDER BY p.foyer_id, p.created_at FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut rapport = ExecutionLotDto {
            sans_releve: true,
            ..Default::default()
        };
        for (prelevement, foyer, facture, mandat, montant, date, e2e) in lignes {
            if ajouter_jours_ouvres(date, CONSTAT_SANS_RELEVE_JOURS_OUVRES) > jour {
                continue;
            }
            verrou_foyer(&mut tx, etab, foyer).await?;
            // La pièce a pu être réglée après la remise : la banque a prélevé le montant plein, l'excédent est dû au foyer.
            let en_trop = montant - facture_row(&mut tx, etab, facture).await?.reste();
            let (enc, _) = encaisser_tx(
                &mut tx,
                etab,
                facture,
                montant,
                "prelevement",
                Some(&e2e),
                date,
                None,
                Some(actor),
            )
            .await?;
            sqlx::query("UPDATE ent_fac_sepa_prelevement SET statut = 'execute', encaissement_id = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(prelevement)
                .bind(enc)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE ent_fac_sepa_mandat SET derniere_collecte_le = GREATEST(COALESCE(derniere_collecte_le, $3), $3) WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(mandat)
                .bind(date)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            if en_trop > 0 {
                crate::paiements_recouvrement::credit_prelevement_en_trop(
                    &mut tx,
                    etab,
                    actor,
                    foyer,
                    prelevement,
                    en_trop,
                )
                .await?;
            }
            rapport.executes += 1;
            rapport.montant_centimes += montant;
        }
        if rapport.executes == 0 {
            return Err(conflit("aucune date d'exécution n'a atteint J+5 jours ouvrés : attendre le relevé ou ce délai"));
        }
        let (restantes,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'exporte'")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if restantes == 0 {
            sqlx::query("UPDATE ent_pay_lot SET statut = 'execute', executee_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        evt(
            &mut tx,
            etab,
            EVT_LOT_EXECUTE,
            id,
            Some(actor),
            &[("sans_releve", "true".to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "lot.constater",
                "lot",
            )
            .objet(id)
            .montant(rapport.montant_centimes)
            .detail(&format!(
                "{} prélèvement(s) constaté(s) exécutés sans relevé (J+5 ouvrés)",
                rapport.executes
            )),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(rapport)
    }
}

trait SansNanos {
    fn with_nanosecond_zero(self) -> Self;
}
impl SansNanos for chrono::NaiveDateTime {
    fn with_nanosecond_zero(self) -> Self {
        use chrono::Timelike;
        self.with_nanosecond(0).unwrap_or(self)
    }
}

fn nom_fichier_sur(ics: &str) -> String {
    ics.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(35)
        .collect()
}

/// Avenant à transmettre pour ce mandat : `(AvenantFichier absent ?, banque changée ?)`. Utilisé à la préparation.
async fn avenant_du_mandat(
    conn: &mut PgConnection,
    champs: &ChampsSensibles,
    etab: Uuid,
    mandat: Uuid,
    version: Option<i32>,
) -> Result<(Option<AvenantFichier>, bool), EntDbError> {
    // À la préparation : la dernière version signée dont l'avenant reste à transmettre. À la régénération : la version du lot.
    let v: Option<(i32, String)> = sqlx::query_as(
        "SELECT numero, iban FROM ent_fin_mandat_version WHERE etablissement_id = $1 AND mandat_id = $2 AND etat = 'signee'
            AND (($3::int IS NULL AND amendement_a_transmettre) OR numero = $3) ORDER BY numero DESC LIMIT 1",
    )
    .bind(etab)
    .bind(mandat)
    .bind(version)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((numero, _)) = v else {
        return Ok((None, false));
    };
    let precedente: Option<(String, Uuid)> = sqlx::query_as(
        "SELECT iban, id FROM ent_fin_mandat_version WHERE etablissement_id = $1 AND mandat_id = $2 AND etat = 'signee' AND numero < $3 ORDER BY numero DESC LIMIT 1",
    )
    .bind(etab)
    .bind(mandat)
    .bind(numero)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((ancien, ancien_id)) = precedente else {
        return Ok((None, false));
    };
    let ancien = champs.ouvrir("ent_fin_mandat_version", "iban", ancien_id, &ancien)?;
    let (actuel, actuel_id): (String, Uuid) = sqlx::query_as(
        "SELECT iban, id FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(mandat)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let actuel = champs.ouvrir(T_MANDAT, "iban", actuel_id, &actuel)?;
    let banque = banque_differente(&ancien, &actuel);
    Ok((
        Some(AvenantFichier {
            ancien_iban: ancien,
            banque_changee: banque,
        }),
        banque,
    ))
}

/// Règle **unique** du surendettement (5514) : une échéance antérieure ou égale à la recevabilité ne se réclame plus.
pub(crate) async fn echeance_gelee(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    echeance: NaiveDate,
) -> Result<bool, EntDbError> {
    let (g,): (bool,) = sqlx::query_as("SELECT public.ent_pay_echeance_gelee($1, $2, $3)")
        .bind(etab)
        .bind(foyer)
        .bind(echeance)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(g)
}

/// Un lot reste valable tant que ses prélèvements le sont : mandat utilisable et dans la version préparée (sinon l'IBAN du fichier
/// ne serait plus celui de l'avenant), pré-notification prouvée qui couvre toujours le jour et le montant, prélèvement toujours
/// `prevu`, **échéance** toujours due en entier et non gelée, foyer non suspendu, créancier du lot actif.
async fn verifier_lot(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneLot,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let cdtr = creancier_par_id(conn, etab, l.creancier_id).await?;
    if cdtr.etat != "actif" || cdtr.utilisable_des.is_none_or(|d| d > maintenant) {
        return Err(conflit("le créancier du lot n'est plus actif ou pas encore utilisable : annulez le lot et refaites-le"));
    }
    let lignes: Vec<(Uuid, Uuid, Uuid, bool, i64, NaiveDate, String)> = sqlx::query_as(
        "SELECT g.mandat_id, g.echeance_id, g.facture_id, m.version = g.mandat_version, g.montant_centimes, g.date_execution, p.statut
           FROM ent_pay_lot_ligne g JOIN ent_fac_sepa_prelevement p ON p.id = g.prelevement_id
           JOIN ent_fac_sepa_mandat m ON m.id = g.mandat_id AND m.etablissement_id = g.etablissement_id
          WHERE g.etablissement_id = $1 AND g.lot_id = $2",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (mandat, echeance, facture, meme_version, montant, date, statut) in lignes {
        let (utilisable, prenotifiee): (bool, Option<Uuid>) =
            sqlx::query_as("SELECT ent_fin_mandat_utilisable($1, $2), public.ent_pay_echeance_prenotifiee($1, $3, $4, $5)")
                .bind(etab)
                .bind(mandat)
                .bind(echeance)
                .bind(date)
                .bind(montant)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        let f = facture_row(conn, etab, facture).await?;
        // Le reste de l'échéance, pas celui de la facture : une échéance payée au guichet ne se prélève plus.
        let due = echeances_couvertes(conn, etab, &f)
            .await?
            .into_iter()
            .find(|(e, _)| e.id == echeance);
        let (reste, date_echeance) = due
            .map(|(e, couvert)| (e.montant_centimes - couvert, e.date_echeance))
            .unwrap_or((0, date));
        if !utilisable
            || !meme_version
            || prenotifiee.is_none()
            || statut != "prevu"
            || f.reste() < montant
            || reste < montant
        {
            return Err(conflit("le lot n'est plus valable (mandat, pré-notification ou solde modifiés) : annulez-le et refaites-le"));
        }
        let (suspendu,): (Option<String>,) =
            sqlx::query_as("SELECT public.ent_pay_prelevement_suspendu($1, $2)")
                .bind(etab)
                .bind(f.foyer_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        if suspendu.is_some() || echeance_gelee(conn, etab, f.foyer_id, date_echeance).await? {
            return Err(conflit(
                "le lot n'est plus valable (un foyer est suspendu, en plan d'apurement ou en surendettement) : annulez-le et refaites-le",
            ));
        }
    }
    Ok(())
}

async fn lignes_fichier(
    conn: &mut PgConnection,
    champs: &ChampsSensibles,
    etab: Uuid,
    lot: Uuid,
) -> Result<Vec<LigneFichier>, EntDbError> {
    #[derive(sqlx::FromRow)]
    struct LigneFic {
        end_to_end_id: String,
        montant_centimes: i64,
        date_execution: NaiveDate,
        sequence: String,
        rum: String,
        signe_at: DateTime<Utc>,
        mandat_id: Uuid,
        iban: String,
        bic: Option<String>,
        titulaire: String,
        facture_numero: String,
        avenant: bool,
        mandat_version: i32,
    }
    let rows: Vec<LigneFic> = sqlx::query_as(
        "SELECT p.end_to_end_id, g.montant_centimes, g.date_execution, g.sequence, m.rum, m.signe_at, m.id AS mandat_id, m.iban, m.bic, m.titulaire,
                f.numero AS facture_numero, g.avenant, g.mandat_version
           FROM ent_pay_lot_ligne g
           JOIN ent_fac_sepa_prelevement p ON p.id = g.prelevement_id
           JOIN ent_fac_sepa_mandat m ON m.id = g.mandat_id AND m.etablissement_id = g.etablissement_id
           JOIN ent_fac_facture f ON f.id = g.facture_id AND f.etablissement_id = g.etablissement_id
          WHERE g.etablissement_id = $1 AND g.lot_id = $2 ORDER BY g.ordre",
    )
    .bind(etab)
    .bind(lot)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let iban = champs.ouvrir(T_MANDAT, "iban", r.mandat_id, &r.iban)?;
        let avenant = if r.avenant {
            avenant_du_mandat(conn, champs, etab, r.mandat_id, Some(r.mandat_version))
                .await?
                .0
        } else {
            None
        };
        out.push(LigneFichier {
            end_to_end_id: r.end_to_end_id,
            montant_centimes: r.montant_centimes,
            date_execution: r.date_execution,
            sequence: if r.sequence == "FRST" {
                SequenceFichier::Frst
            } else {
                SequenceFichier::Rcur
            },
            rum: r.rum,
            date_signature: r.signe_at.date_naive(),
            debiteur_nom: champs.ouvrir(T_MANDAT, "titulaire", r.mandat_id, &r.titulaire)?,
            debiteur_iban: iban,
            debiteur_bic: champs.ouvrir_opt(T_MANDAT, "bic", r.mandat_id, r.bic)?,
            avenant,
            libelle: format!("Scolarite {}", r.facture_numero),
        });
    }
    Ok(out)
}
