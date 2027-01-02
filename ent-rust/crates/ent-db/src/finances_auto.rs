//! Automatismes de facturation (points d'équilibre EQ001, 004, 009, 013, 014, 032, 033, 042, 045).
//!
//! * tout ce qui est calculé reste un **brouillon** ou une **proposition** : une personne émet et envoie ;
//! * la **passe** quotidienne (`finances_passe_tous`) met à jour les brouillons, déduit les aides et les gestes accordés, annule
//!   les relances devenues sans objet et propose celles qui sont dues ;
//! * les lignes de cette brique portent les clés `exc:{id}:…` (geste) et `aide:{id}:…` (fonds social).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::finances_auto::*;
use serde_json::json;
use sqlx::{Connection, PgConnection, Row};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    annee_de, annee_valide, aujourd_hui, conflit, db, depuis_pour_facturer, introuvable, invalide,
    params_tx, publier_finance, texte, verrou_foyer, AvoirAFaire, LigneAFacturer, LigneExistante,
    Params,
};
use crate::finances_calcul as calcul;
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

const CATEGORIES_EXCEPTION: [&str; 6] = [
    "toutes",
    "scolarite",
    "restauration",
    "internat",
    "activite",
    "frais",
];

/// Ligne posée par la brique ou par la génération et qui peut être **déduite** d'une facture déjà émise.
fn est_deduction(cle: &str) -> bool {
    cle.starts_with("exc:") || cle.starts_with("aide:") || cle.contains(":bourse:")
}

// ---------------------------------------------------------------------------
// Relances (EQ004, EQ014)
// ---------------------------------------------------------------------------

/// Après un règlement ou un avoir : la relance proposée suit le montant réellement en retard, ou disparaît avec sa raison.
pub(crate) async fn actualiser_relances_facture(
    conn: &mut PgConnection,
    etab: Uuid,
    facture: Uuid,
) -> Result<(), EntDbError> {
    let ouvertes: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_fin_relance WHERE etablissement_id = $1 AND facture_id = $2 AND statut = 'proposee' FOR UPDATE",
    )
    .bind(etab)
    .bind(facture)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if ouvertes.is_empty() {
        return Ok(());
    }
    let piece = crate::finances::facture_row(conn, etab, facture).await?;
    let du = if piece.reste() == 0 {
        0
    } else {
        crate::finances_sepa::retard_de(conn, etab, &piece).await?.0
    };
    let motif = format!(
        "réglé, prélèvement en cours ou attendu d'un organisme au {}",
        aujourd_hui().format("%d/%m/%Y")
    );
    for (id,) in ouvertes {
        if du > 0 {
            sqlx::query("UPDATE ent_fin_relance SET montant_du_centimes = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(du)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        } else {
            sqlx::query(
                "UPDATE ent_fin_relance SET statut = 'annulee', decide_le = now(), annulation_motif = $3
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
    }
    Ok(())
}

async fn actualiser_toutes_les_relances(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(), EntDbError> {
    let factures: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT facture_id FROM ent_fin_relance WHERE etablissement_id = $1 AND statut = 'proposee'",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (f,) in factures {
        actualiser_relances_facture(conn, etab, f).await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Départs (EQ001)
// ---------------------------------------------------------------------------

/// Une nouvelle date de départ (ou un départ annulé) remplace l'avoir de sortie encore en brouillon.
pub(crate) async fn retirer_avoirs_sortie_brouillon(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    retirer_lignes_brouillon(conn, etab, "sortie:%", Some(eleve), None).await
}

/// Supprime des lignes **de brouillons** (jamais d'une pièce émise), recalcule les totaux et retire les pièces vidées.
pub(crate) async fn retirer_lignes_brouillon(
    conn: &mut PgConnection,
    etab: Uuid,
    motif_cle: &str,
    eleve: Option<Uuid>,
    foyer: Option<Uuid>,
) -> Result<(), EntDbError> {
    let pieces = effacer_lignes_brouillon(conn, etab, motif_cle, eleve, foyer).await?;
    solder_brouillons(conn, etab, &pieces).await
}

/// Supprime les lignes et rend les brouillons touchés, sans les solder : l'appelant le fait une fois les
/// nouvelles lignes posées, pour garder le même brouillon (et sa mise de côté).
async fn effacer_lignes_brouillon(
    conn: &mut PgConnection,
    etab: Uuid,
    motif_cle: &str,
    eleve: Option<Uuid>,
    foyer: Option<Uuid>,
) -> Result<Vec<Uuid>, EntDbError> {
    let mut pieces: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM ent_fac_ligne l USING ent_fac_facture f
          WHERE f.id = l.facture_id AND f.etablissement_id = l.etablissement_id AND f.statut = 'brouillon'
            AND l.etablissement_id = $1 AND l.source_cle LIKE $2
            AND ($3::uuid IS NULL OR l.eleve_id = $3) AND ($4::uuid IS NULL OR f.foyer_id = $4)
         RETURNING l.facture_id",
    )
    .bind(etab)
    .bind(motif_cle)
    .bind(eleve)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    pieces.sort_unstable();
    pieces.dedup();
    Ok(pieces)
}

/// Retire les lignes d'avoirs d'**un lot** sur des pièces **en brouillon** et rend le montant de chacune.
/// L'appelant a vérifié le droit et verrouillé les foyers ; la base refuse de toucher une pièce émise.
pub(crate) async fn retirer_lignes_avoirs_brouillons(
    conn: &mut PgConnection,
    etab: Uuid,
    pieces: &[Uuid],
    lot: Uuid,
) -> Result<Vec<(Uuid, i64)>, EntDbError> {
    sqlx::query_as(
        "DELETE FROM ent_fac_ligne WHERE etablissement_id = $1 AND facture_id = ANY($2) AND source_cle LIKE $3
         RETURNING facture_id, -(quantite::BIGINT * montant_unitaire_centimes)::BIGINT",
    )
    .bind(etab)
    .bind(pieces)
    .bind(format!("avoir:{lot}:%"))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Recalcule le total de brouillons et supprime ceux qui n'ont plus de ligne.
pub(crate) async fn solder_brouillons(
    conn: &mut PgConnection,
    etab: Uuid,
    pieces: &[Uuid],
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_fac_facture f SET total_centimes = COALESCE(
             (SELECT sum(l.quantite::bigint * l.montant_unitaire_centimes) FROM ent_fac_ligne l
               WHERE l.etablissement_id = f.etablissement_id AND l.facture_id = f.id), 0)
          WHERE f.etablissement_id = $1 AND f.id = ANY($2) AND f.statut = 'brouillon'",
    )
    .bind(etab)
    .bind(pieces)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "DELETE FROM ent_fac_facture f WHERE f.etablissement_id = $1 AND f.id = ANY($2) AND f.statut = 'brouillon'
            AND NOT EXISTS (SELECT 1 FROM ent_fac_ligne l WHERE l.etablissement_id = f.etablissement_id AND l.facture_id = f.id)",
    )
    .bind(etab)
    .bind(pieces)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Gestes et aides (EQ009, EQ042)
// ---------------------------------------------------------------------------

struct Source {
    cle: String,
    eleve: Option<Uuid>,
    foyer: Option<Uuid>,
    categorie: String,
    montant: Option<i64>,
    taux: Option<i32>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    libelle: String,
    /// Refusée, arrêtée ou annulée : ce qui a été déduit est repris.
    retiree: bool,
}

async fn sources(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    aides: bool,
) -> Result<Vec<Source>, EntDbError> {
    let rows = sqlx::query(
        "SELECT id, eleve_id, foyer_id, categorie, montant_centimes, taux_bps, du, au, statut FROM ent_fin_exception
          WHERE etablissement_id = $1 AND annee_scolaire = $2 AND statut <> 'a_valider' ORDER BY cree_le",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out: Vec<Source> = rows
        .iter()
        .map(|r| Source {
            cle: format!("exc:{}", r.get::<Uuid, _>("id")),
            eleve: r.get("eleve_id"),
            foyer: r.get("foyer_id"),
            categorie: r.get("categorie"),
            montant: r.get("montant_centimes"),
            taux: r.get("taux_bps"),
            du: r.get("du"),
            au: r.get("au"),
            // Le motif reste interne : la famille lit « Geste de l'établissement ».
            libelle: "Geste de l'établissement".into(),
            retiree: matches!(r.get::<String, _>("statut").as_str(), "refusee" | "arretee"),
        })
        .collect();
    if aides {
        let rows = sqlx::query(
            "SELECT d.id, d.eleve_id, d.cible, d.montant_accorde_centimes, d.statut
               FROM brs_fonds_demande d JOIN brs_fonds f ON f.etablissement_id = d.etablissement_id AND f.id = d.fonds_id
              WHERE d.etablissement_id = $1 AND f.annee_scolaire = $2 AND d.cible IN ('restauration', 'internat', 'scolarite')
                AND d.statut IN ('accordee', 'annulee') ORDER BY d.cree_le",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        out.extend(rows.iter().map(|r| Source {
            cle: format!("aide:{}", r.get::<Uuid, _>("id")),
            eleve: Some(r.get("eleve_id")),
            foyer: None,
            categorie: r.get("cible"),
            montant: r.get::<Option<i64>, _>("montant_accorde_centimes"),
            taux: None,
            du: None,
            au: None,
            // Ni la nature sociale ni le motif ne paraissent sur la facture.
            libelle: "Aide accordée".into(),
            retiree: r.get::<String, _>("statut") == "annulee",
        }));
    }
    Ok(out)
}

/// Montant facturé par foyer (hors gestes, aides et bourses) sur le périmètre d'une source. Le geste fait à un élève revient à
/// sa famille : la part d'un organisme payeur n'y entre pas.
async fn base_par_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    s: &Source,
) -> Result<Vec<(Uuid, i64)>, EntDbError> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT f.foyer_id, sum(l.quantite::bigint * l.montant_unitaire_centimes)::bigint
           FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
           LEFT JOIN ent_fin_article ar ON ar.etablissement_id = l.etablissement_id AND ar.id = l.article_id
          WHERE l.etablissement_id = $1 AND f.annee_scolaire = $2
            AND ($3::uuid IS NULL OR l.eleve_id = $3) AND ($4::uuid IS NULL OR f.foyer_id = $4)
            AND COALESCE(ar.categorie, l.categorie, '') <> 'bourse'
            AND COALESCE(l.source_cle, '') NOT LIKE 'exc:%' AND COALESCE(l.source_cle, '') NOT LIKE 'aide:%'
            AND COALESCE(l.source_cle, '') NOT LIKE '%:bourse:%'
            AND ($4::uuid IS NOT NULL OR NOT EXISTS (SELECT 1 FROM ent_fin_compte k
                  WHERE k.etablissement_id = f.etablissement_id AND k.foyer_id = f.foyer_id AND k.type_debiteur = 'organisme'))
            AND ($5 = 'toutes' OR COALESCE(ar.categorie, l.categorie) = $5)
          GROUP BY f.foyer_id ORDER BY f.foyer_id",
    )
    .bind(etab)
    .bind(annee)
    .bind(s.eleve)
    .bind(s.foyer)
    .bind(&s.categorie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().filter(|(_, m)| *m > 0).collect())
}

/// Nombre de mois de l'année touchés par la période d'un geste (sans période : tous).
fn mois_couverts(
    p: &Params,
    annee: &str,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
) -> (u32, u32) {
    let Some(cal) = p.calendrier(annee) else {
        return (1, 1);
    };
    let n = (0..cal.nb_mois)
        .filter(|i| {
            let (a, m) = cal.mois(*i);
            let debut = NaiveDate::from_ymd_opt(a, m, 1).expect("date valide");
            du.is_none_or(|d| calcul::fin_de_mois(a, m) >= d) && au.is_none_or(|f| debut <= f)
        })
        .count() as u32;
    (n, cal.nb_mois.max(1))
}

/// Montant à déduire par foyer pour une source, au vu de ce qui est facturé.
async fn cible_par_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    p: &Params,
    annee: &str,
    s: &Source,
) -> Result<BTreeMap<Uuid, i64>, EntDbError> {
    if s.retiree {
        return Ok(BTreeMap::new());
    }
    let base = base_par_foyer(conn, etab, annee, s).await?;
    let total: i64 = base.iter().map(|b| b.1).sum();
    let (mois, nb) = mois_couverts(p, annee, s.du, s.au);
    let base_periode = (i128::from(total) * i128::from(mois) / i128::from(nb)) as i64;
    let montant = match (s.montant, s.taux) {
        (Some(m), _) => m.min(base_periode),
        (None, Some(t)) => ((i128::from(base_periode) * i128::from(t) + 9_999) / 10_000) as i64,
        _ => 0,
    };
    if montant <= 0 {
        return Ok(BTreeMap::new());
    }
    Ok(calcul::repartir(montant, &base)
        .into_iter()
        .filter(|(_, m)| *m > 0)
        .collect())
}

/// Poids d'un taux face au seuil de direction. Tant que la facture de l'année n'est pas posée sur ce poste, ce qui est
/// déjà facturé (un frais, quelques repas) ne dit rien de ce que le taux retirera : poids maximal, donc à valider.
async fn poids_du_taux(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    s: &Source,
) -> Result<i64, EntDbError> {
    let (connue,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fac_ligne l
                          JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                          LEFT JOIN ent_fin_article ar ON ar.etablissement_id = l.etablissement_id AND ar.id = l.article_id
                         WHERE l.etablissement_id = $1 AND f.annee_scolaire = $2 AND f.statut <> 'annulee'
                           AND ($3::uuid IS NULL OR l.eleve_id = $3) AND ($4::uuid IS NULL OR f.foyer_id = $4)
                           AND l.source_cle LIKE 'annuel:%'
                           AND ($5 = 'toutes' OR COALESCE(ar.categorie, l.categorie) = $5))",
    )
    .bind(etab)
    .bind(annee)
    .bind(s.eleve)
    .bind(s.foyer)
    .bind(&s.categorie)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !connue {
        return Ok(i64::MAX);
    }
    let p = params_tx(conn, etab).await?;
    Ok(match cible_par_foyer(conn, etab, &p, annee, s).await?.values().sum::<i64>() {
        0 => i64::MAX,
        n => n,
    })
}

/// Ce que chaque foyer doit pour l'année, bourses et avoirs déduits, avant gestes et aides.
async fn nets_par_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
) -> Result<HashMap<Uuid, i64>, EntDbError> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT f.foyer_id, sum(l.quantite::bigint * l.montant_unitaire_centimes)::bigint
           FROM ent_fac_ligne l JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
          WHERE l.etablissement_id = $1 AND f.annee_scolaire = $2
            AND COALESCE(l.source_cle, '') NOT LIKE 'exc:%' AND COALESCE(l.source_cle, '') NOT LIKE 'aide:%'
          GROUP BY f.foyer_id",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().collect())
}

/// Aligne les lignes d'une année sur les gestes et les aides en vigueur. Ne touche jamais une pièce émise : l'écart est posé en
/// brouillon (ligne en moins, ou complément quand un geste déjà émis est retiré).
pub(crate) async fn synchroniser_ajustements(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    actor: Option<Uuid>,
) -> Result<i64, EntDbError> {
    let (aides,): (bool,) = sqlx::query_as(
        "SELECT COALESCE((SELECT aides_deduites FROM ent_fin_parametres WHERE etablissement_id = $1), true)",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let p = params_tx(conn, etab).await?;
    let mut changes = 0;
    let mut nets = nets_par_foyer(conn, etab, annee).await?;
    for s in sources(conn, etab, annee, aides).await? {
        let mut cible = cible_par_foyer(conn, etab, &p, annee, &s).await?;
        // Gestes, aides et bourses cumulés ne dépassent jamais ce que le foyer doit : le premier accordé passe d'abord.
        for (foyer, montant) in &mut cible {
            let net = nets.entry(*foyer).or_insert(0);
            *montant = (*montant).min((*net).max(0));
            *net -= *montant;
        }
        cible.retain(|_, m| *m > 0);
        let poses: Vec<(Uuid, i64, i64, i64)> = sqlx::query_as(
            "SELECT f.foyer_id,
                    COALESCE(-sum(l.quantite::bigint * l.montant_unitaire_centimes) FILTER (WHERE f.statut <> 'brouillon'), 0)::bigint,
                    COALESCE(-sum(l.quantite::bigint * l.montant_unitaire_centimes) FILTER (WHERE f.statut = 'brouillon'), 0)::bigint,
                    count(*) FILTER (WHERE f.statut <> 'brouillon')::bigint
               FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
              WHERE l.etablissement_id = $1 AND l.source_cle LIKE $2 || ':%'
              GROUP BY f.foyer_id",
        )
        .bind(etab)
        .bind(&s.cle)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let poses: HashMap<Uuid, (i64, i64, i64)> =
            poses.into_iter().map(|r| (r.0, (r.1, r.2, r.3))).collect();
        let foyers: BTreeSet<Uuid> = cible.keys().chain(poses.keys()).copied().collect();
        for foyer in foyers {
            let (emis, brouillon, n) = poses.get(&foyer).copied().unwrap_or_default();
            let voulu = cible.get(&foyer).copied().unwrap_or(0) - emis;
            if voulu == brouillon {
                continue;
            }
            verrou_foyer(conn, etab, foyer).await?;
            retirer_lignes_brouillon(conn, etab, &format!("{}:%", s.cle), None, Some(foyer))
                .await?;
            changes += 1;
            if voulu == 0 {
                continue;
            }
            let libelle = if voulu > 0 {
                s.libelle.clone()
            } else {
                format!("Reprise : {}", s.libelle.to_lowercase())
            };
            let ligne = LigneAFacturer {
                foyer_id: foyer,
                eleve_id: s.eleve,
                article_id: None,
                categorie: "reduction".into(),
                libelle,
                quantite: 1,
                unitaire: -voulu,
                source_cle: format!("{}:{foyer}:{n}", s.cle),
                periode: None,
            };
            crate::finances::inserer_lignes(
                conn,
                etab,
                Some(annee),
                "annuelle",
                &format!("Scolarité et services {annee}"),
                vec![ligne],
                actor,
                Causalite::default(),
            )
            .await?;
        }
    }
    if changes > 0 {
        convertir_brouillons_negatifs(conn, etab, annee, actor).await?;
    }
    Ok(changes)
}

/// Une bourse, une aide ou un geste arrivé **après** l'émission donne un brouillon de facture négatif, qui ne s'émettrait jamais :
/// il devient un avoir sur la facture émise du même foyer (mêmes clés, donc rien n'est refait à la passe suivante).
pub(crate) async fn convertir_brouillons_negatifs(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    actor: Option<Uuid>,
) -> Result<(), EntDbError> {
    let brouillons: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, foyer_id FROM ent_fac_facture
          WHERE etablissement_id = $1 AND annee_scolaire = $2 AND statut = 'brouillon' AND type_piece = 'facture'
            AND total_centimes < 0",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (brouillon, foyer) in brouillons {
        let lignes: Vec<(Uuid, Option<Uuid>, String, i64, Option<String>)> = sqlx::query_as(
            "SELECT id, eleve_id, libelle, (quantite::bigint * montant_unitaire_centimes)::bigint, source_cle
               FROM ent_fac_ligne WHERE etablissement_id = $1 AND facture_id = $2 AND montant_unitaire_centimes < 0",
        )
        .bind(etab)
        .bind(brouillon)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (ligne, eleve, libelle, total, cle) in lignes {
            let Some(cle) = cle.filter(|c| est_deduction(c)) else {
                continue;
            };
            // Restauration et internat d'abord (ce que couvrent bourses et aides), puis le reste.
            let origines: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT l.id FROM ent_fac_ligne l
                   JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                  WHERE l.etablissement_id = $1 AND f.foyer_id = $2 AND f.annee_scolaire = $3 AND f.statut <> 'brouillon'
                    AND f.type_piece = 'facture' AND l.montant_unitaire_centimes > 0 AND ($4::uuid IS NULL OR l.eleve_id = $4)
                  ORDER BY (l.categorie IN ('restauration', 'internat')) DESC, l.periode_debut, l.id",
            )
            .bind(etab)
            .bind(foyer)
            .bind(annee)
            .bind(eleve)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let ids: Vec<Uuid> = origines.into_iter().map(|o| o.0).collect();
            if ids.is_empty() {
                continue;
            }
            let existantes: HashMap<Uuid, LigneExistante> =
                crate::finances::lignes_existantes(conn, etab, &ids)
                    .await?
                    .into_iter()
                    .map(|l| (l.id, l))
                    .collect();
            let mut reste = -total;
            let mut avoirs = Vec::new();
            for id in ids {
                let Some(o) = existantes.get(&id) else {
                    continue;
                };
                let part = reste.min(o.total - o.deja_credite);
                if part <= 0 {
                    continue;
                }
                reste -= part;
                let n = avoirs.len();
                avoirs.push(AvoirAFaire {
                    origine: o.clone(),
                    eleve_id: eleve,
                    credit: part,
                    libelle: libelle.clone(),
                    source_cle: if n == 0 {
                        cle.clone()
                    } else {
                        format!("{cle}:{}", n + 1)
                    },
                    periode: None,
                });
                if reste == 0 {
                    break;
                }
            }
            if avoirs.is_empty() {
                continue;
            }
            // La ligne négative est retirée avant l'avoir : la clé de source est unique.
            sqlx::query("DELETE FROM ent_fac_ligne WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(ligne)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            solder_brouillons(conn, etab, &[brouillon]).await?;
            crate::finances::inserer_avoirs(
                conn,
                etab,
                Some(annee),
                &libelle,
                avoirs,
                actor,
                Causalite::default(),
            )
            .await?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Brouillons à jour (EQ033)
// ---------------------------------------------------------------------------

/// Recalcule les brouillons annuels qui ne correspondent plus aux tarifs, quotients, réductions, classes et fratries.
/// Un élève dont une partie est déjà émise ne reçoit que les bourses qui manquent (pas de recalcul sur de l'émis).
pub(crate) async fn rafraichir_brouillons(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
    actor: Option<Uuid>,
) -> Result<i64, EntDbError> {
    let eleves: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT l.eleve_id FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
          WHERE l.etablissement_id = $1 AND f.annee_scolaire = $2 AND l.eleve_id IS NOT NULL
            AND l.source_cle LIKE 'annuel:' || $2 || ':%'",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let prefixe = format!("annuel:{annee}");
    let mut recalcules = 0;
    for (eleve,) in eleves {
        let depuis = depuis_pour_facturer(conn, etab, annee, eleve).await?;
        let Ok(attendues) =
            crate::finances::lignes_annuelles(conn, etab, annee, eleve, depuis, None, &prefixe)
                .await?
        else {
            continue;
        };
        let poses: Vec<(String, Uuid, i64, bool)> = sqlx::query_as(
            "SELECT l.source_cle, f.foyer_id, (l.quantite::bigint * l.montant_unitaire_centimes)::bigint,
                    f.statut = 'brouillon'
               FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.source_cle LIKE $3 || ':%'",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&prefixe)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let emises: BTreeSet<&str> = poses
            .iter()
            .filter(|p| !p.3)
            .map(|p| p.0.as_str())
            .collect();
        let a_de_l_emis = emises.iter().any(|c| !c.contains(":bourse:"));
        let filtre = |cle: &str| !a_de_l_emis || cle.contains(":bourse:");
        let voulu: BTreeMap<&str, (Uuid, i64)> = attendues
            .iter()
            .filter(|l| filtre(&l.source_cle) && !emises.contains(l.source_cle.as_str()))
            .map(|l| {
                (
                    l.source_cle.as_str(),
                    (l.foyer_id, l.unitaire * i64::from(l.quantite)),
                )
            })
            .collect();
        let present: BTreeMap<&str, (Uuid, i64)> = poses
            .iter()
            .filter(|p| p.3 && filtre(&p.0))
            .map(|p| (p.0.as_str(), (p.1, p.2)))
            .collect();
        if voulu == present {
            continue;
        }
        // Un avoir (départ, régime, absence) s'appuie déjà sur une de ces lignes : les remplacer le ferait mentir, et la base
        // l'interdit. L'avoir porte la correction ; le brouillon reste tel quel.
        let (portees,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fac_ligne a
                JOIN ent_fac_ligne l ON l.etablissement_id = a.etablissement_id AND l.id = a.ligne_origine_id
                JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
               WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.source_cle LIKE $3 || ':%' AND f.statut = 'brouillon')",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&prefixe)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if portees {
            continue;
        }
        let mut sp = conn.begin().await.map_err(db)?;
        let motif = if a_de_l_emis {
            format!("{prefixe}:{eleve}:bourse:%")
        } else {
            format!("{prefixe}:{eleve}:%")
        };
        let pieces = effacer_lignes_brouillon(&mut sp, etab, &motif, Some(eleve), None).await?;
        let refaites = if a_de_l_emis {
            let lignes = attendues
                .iter()
                .filter(|l| l.source_cle.contains(":bourse:"))
                .cloned()
                .collect();
            crate::finances::inserer_lignes(
                &mut sp,
                etab,
                Some(annee),
                "annuelle",
                &format!("Scolarité et services {annee}"),
                lignes,
                actor,
                Causalite::default(),
            )
            .await?;
            true
        } else {
            crate::finances::facturer_annee_eleve(
                &mut sp,
                etab,
                annee,
                eleve,
                depuis,
                actor,
                Causalite::default(),
            )
            .await?
            .is_ok()
        };
        if refaites {
            solder_brouillons(&mut sp, etab, &pieces).await?;
            sp.commit().await.map_err(db)?;
            recalcules += 1;
        } else {
            sp.rollback().await.map_err(db)?;
        }
    }
    if recalcules > 0 {
        convertir_brouillons_negatifs(conn, etab, annee, actor).await?;
    }
    Ok(recalcules)
}

/// Années dont les brouillons et les aides sont suivis : l'année en cours et la suivante.
async fn annees_suivies(
    conn: &mut PgConnection,
    etab: Uuid,
    p: &Params,
) -> Result<Vec<String>, EntDbError> {
    let courante = annee_de(p, aujourd_hui());
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT annee_scolaire FROM ent_fac_facture
          WHERE etablissement_id = $1 AND annee_scolaire >= $2 ORDER BY annee_scolaire",
    )
    .bind(etab)
    .bind(&courante)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

// ---------------------------------------------------------------------------
// Contrôles (EQ032)
// ---------------------------------------------------------------------------

async fn controles_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: &str,
) -> Result<Vec<ControleDto>, EntDbError> {
    let p = params_tx(conn, etab).await?;
    let Some(cal) = p.calendrier(annee) else {
        return Err(invalide("année scolaire invalide"));
    };
    let rows: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "WITH factures AS (
            SELECT l.eleve_id, COALESCE(ar.categorie, l.categorie, '') AS categorie, l.periode_fin,
                   (l.quantite::bigint * l.montant_unitaire_centimes) AS total, l.periode_debut
              FROM ent_fac_ligne l
              JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
              LEFT JOIN ent_fin_article ar ON ar.etablissement_id = l.etablissement_id AND ar.id = l.article_id
             WHERE l.etablissement_id = $1 AND f.annee_scolaire = $2 AND l.eleve_id IS NOT NULL
         ), presents AS (
            SELECT e.id, e.prenom || ' ' || e.nom AS nom, e.regime FROM ent_eleve e
             WHERE e.etablissement_id = $1 AND e.status = 'actif'
         ), partis AS (
            SELECT s.eleve_id, max(s.date_sortie) AS sortie FROM ent_eleve_scolarisation s
             WHERE s.etablissement_id = $1
             GROUP BY s.eleve_id HAVING bool_and(s.date_sortie IS NOT NULL)
         )
         SELECT p.id, p.nom, 'sans_facture', 'Présent mais sans aucune facture' FROM presents p
          WHERE NOT EXISTS (SELECT 1 FROM factures x WHERE x.eleve_id = p.id)
         UNION ALL
         SELECT p.id, p.nom, 'sans_cantine', 'Demi-pensionnaire sans cantine facturée' FROM presents p
          WHERE p.regime IN ('demi_pension', 'dp') AND EXISTS (SELECT 1 FROM factures x WHERE x.eleve_id = p.id)
            AND NOT EXISTS (SELECT 1 FROM factures x WHERE x.eleve_id = p.id AND x.categorie = 'restauration')
         UNION ALL
         SELECT p.id, p.nom, 'sans_internat', 'Interne sans internat facturé' FROM presents p
          WHERE p.regime IN ('interne', 'int') AND EXISTS (SELECT 1 FROM factures x WHERE x.eleve_id = p.id)
            AND NOT EXISTS (SELECT 1 FROM factures x WHERE x.eleve_id = p.id AND x.categorie = 'internat')
         UNION ALL
         SELECT e.id, e.prenom || ' ' || e.nom, 'parti_facture', 'Parti mais encore facturé après son départ'
           FROM partis d JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = d.eleve_id
          WHERE d.sortie < $4 AND EXISTS (
                SELECT 1 FROM factures x WHERE x.eleve_id = d.eleve_id AND x.periode_fin > d.sortie + 31
                 GROUP BY x.categorie, x.periode_debut HAVING sum(x.total) > 0)
         UNION ALL
         SELECT p.id, p.nom, 'payeur_manquant', 'Aucun payeur désigné' FROM presents p
          WHERE NOT EXISTS (SELECT 1 FROM ent_eleve_lien l
                             WHERE l.etablissement_id = $1 AND l.eleve_id = p.id AND l.est_payeur AND l.suspendu_le IS NULL)
            AND NOT EXISTS (SELECT 1 FROM ent_fin_designation g
                             WHERE g.etablissement_id = $1 AND g.eleve_id = p.id)
         ORDER BY 2, 3",
    )
    .bind(etab)
    .bind(annee)
    .bind(cal.premier_jour())
    .bind(cal.dernier_jour())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let normaux: BTreeSet<(Uuid, String)> = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT eleve_id, code FROM ent_fin_controle_normal WHERE etablissement_id = $1 AND annee_scolaire = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    Ok(rows
        .into_iter()
        .filter(|r| !normaux.contains(&(r.0, r.2.clone())))
        .map(|r| ControleDto {
            eleve_id: r.0,
            eleve: r.1,
            code: r.2,
            libelle: r.3,
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Crédits d'avance (EQ045)
// ---------------------------------------------------------------------------

/// Crédits disponibles (trop-perçus et avoirs non imputés, hors « à rembourser ») rapprochés des factures ouvertes du même
/// foyer, du plus ancien au plus récent. Jamais d'un foyer à l'autre.
///
/// Une pièce reprise au registre des crédits (`ent_pay_credit`, lot P7) n'est plus déductible ici, même consommée : le registre
/// l'impute ou la rembourse sans toucher au règlement ni lettrer l'avoir, la proposer la ferait sortir deux fois.
async fn credits_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<CreditDeductibleDto>, EntDbError> {
    let credits: Vec<(Uuid, String, Uuid, String, i64, DateTime<Utc>)> = sqlx::query_as(
        "SELECT c.foyer_id, c.piece, c.piece_id, c.libelle, c.disponible, c.depuis FROM (
            SELECT r.foyer_id, 'reglement' AS piece, r.id AS piece_id,
                   'Trop-perçu du ' || to_char(r.recu_le, 'DD/MM/YYYY') AS libelle,
                   r.non_impute_centimes AS disponible, r.recu_le::timestamptz AS depuis
              FROM ent_fin_reglement r WHERE r.etablissement_id = $1 AND r.non_impute_centimes > 0
               -- un règlement annulé n'a plus d'argent à déduire
               AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a
                    WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)
            UNION ALL
            SELECT f.foyer_id, 'avoir', f.id, 'Avoir ' || f.numero,
                   (-f.total_centimes - COALESCE((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x
                      WHERE x.etablissement_id = f.etablissement_id AND x.piece = 'avoir' AND x.piece_id = f.id), 0))::bigint,
                   f.emise_at
              FROM ent_fac_facture f
             WHERE f.etablissement_id = $1 AND f.type_piece = 'avoir' AND f.statut = 'emise'
         ) c
         WHERE c.disponible > 0 AND NOT EXISTS (SELECT 1 FROM ent_fin_credit_reserve z
               WHERE z.etablissement_id = $1 AND z.piece = c.piece AND z.piece_id = c.piece_id)
           AND NOT EXISTS (SELECT 1 FROM ent_pay_credit k
               WHERE k.etablissement_id = $1 AND (k.source_reglement_id = c.piece_id OR k.source_avoir_id = c.piece_id))
         ORDER BY c.foyer_id, c.depuis, c.piece_id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut restes: HashMap<Uuid, Vec<(Uuid, String, String, i64)>> = HashMap::new();
    let mut out = Vec::new();
    for (foyer, piece, piece_id, libelle, mut disponible, _) in credits {
        if let std::collections::hash_map::Entry::Vacant(case) = restes.entry(foyer) {
            let factures: Vec<crate::finances::FactureRow> = sqlx::query_as(&format!(
                "{} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise' AND f.type_piece = 'facture'
                  ORDER BY f.emise_at, f.id",
                crate::finances::SELECT_FACTURE
            ))
            .bind(etab)
            .bind(foyer)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            let mut ouvertes = Vec::new();
            for f in factures {
                // Une somme en cours de prélèvement n'est pas déduite une seconde fois.
                let (en_cours,): (i64,) = sqlx::query_as(
                    "SELECT COALESCE(sum(p.montant_centimes), 0)::bigint FROM ent_fac_sepa_prelevement p
                       JOIN ent_fac_echeance e ON e.etablissement_id = p.etablissement_id AND e.id = p.echeance_id
                      WHERE p.etablissement_id = $1 AND e.facture_id = $2 AND p.statut IN ('prevu', 'exporte')",
                )
                .bind(etab)
                .bind(f.id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                let reste = f.reste() - en_cours;
                if reste > 0 {
                    let nom = f.libelle_foyer();
                    ouvertes.push((f.id, f.numero, nom, reste));
                }
            }
            case.insert(ouvertes);
        }
        for (facture, numero, nom, reste) in restes.get_mut(&foyer).into_iter().flatten() {
            let part = disponible.min(*reste);
            if part <= 0 {
                continue;
            }
            out.push(CreditDeductibleDto {
                accord: true,
                foyer_id: foyer,
                foyer: nom.clone(),
                piece: piece.clone(),
                piece_id,
                libelle: libelle.clone(),
                disponible_centimes: disponible,
                facture_id: *facture,
                facture_numero: numero.clone(),
                deduction_centimes: part,
            });
            disponible -= part;
            *reste -= part;
        }
    }
    let foyers: Vec<Uuid> = out.iter().map(|c| c.foyer_id).collect();
    let sans = crate::finances_ajustements::foyers_sans_accord(conn, etab, &foyers).await?;
    for c in &mut out {
        c.accord = !sans.contains(&c.foyer_id);
    }
    Ok(out)
}

/// Une pièce d'un autre établissement est introuvable, pas « indisponible ».
async fn exiger_piece_connue(
    conn: &mut PgConnection,
    etab: Uuid,
    piece: &str,
    id: Uuid,
) -> Result<(), EntDbError> {
    let sql = if piece == "reglement" {
        "SELECT 1 FROM ent_fin_reglement WHERE etablissement_id = $1 AND id = $2"
    } else {
        "SELECT 1 FROM ent_fac_facture WHERE etablissement_id = $1 AND id = $2"
    };
    let trouve: Option<(i32,)> = sqlx::query_as(sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
    trouve.map(|_| ()).ok_or_else(introuvable)
}

impl PgEnt {
    // -- Réglages --------------------------------------------------------------

    pub async fn reglages_facturation_auto_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglagesFacturationAutoDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<(bool, i32, i64, bool, bool, Option<i16>, bool, bool)> = sqlx::query_as(
            "SELECT relances_nocturnes, ecart_a_verifier_bps, exception_seuil_direction_centimes, aides_deduites,
                    accord_payeur_credit, lot_prelevement_jour, arret_prelevements_depart_auto, info_avant_echeance
               FROM ent_fin_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (
            relances_nocturnes,
            ecart_a_verifier_bps,
            exception_seuil_direction_centimes,
            aides_deduites,
            accord_payeur_credit,
            lot_prelevement_jour,
            arret_prelevements_depart_auto,
            info_avant_echeance,
        ) = r.unwrap_or((true, 2000, 15_000, true, false, None, false, true));
        Ok(ReglagesFacturationAutoDto {
            relances_nocturnes,
            ecart_a_verifier_bps,
            exception_seuil_direction_centimes,
            aides_deduites,
            accord_payeur_credit,
            lot_prelevement_jour,
            arret_prelevements_depart_auto,
            info_avant_echeance,
        })
    }

    pub async fn modifier_reglages_facturation_auto_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        r: &ReglagesFacturationAutoDto,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
            .await?;
        if !(100..=100_000).contains(&r.ecart_a_verifier_bps)
            || !(0..=10_000_000).contains(&r.exception_seuil_direction_centimes)
        {
            return Err(invalide(
                "écart entre 1 % et 1000 %, seuil entre 0 et 100 000 €",
            ));
        }
        if r.lot_prelevement_jour.is_some_and(|j| !(1..=28).contains(&j)) {
            return Err(invalide("jour de préparation du lot entre 1 et 28"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (seuil_avant,): (i64,) = sqlx::query_as(
            "SELECT COALESCE((SELECT exception_seuil_direction_centimes FROM ent_fin_parametres WHERE etablissement_id = $1), 15000)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Qui saisit les gestes ne relève pas lui-même le seuil qui les fait valider.
        if r.exception_seuil_direction_centimes != seuil_avant {
            self.fin_exiger(etab, actor, role, Action::FacturationVoter)
                .await?;
        }
        sqlx::query(
            "INSERT INTO ent_fin_parametres (etablissement_id, relances_nocturnes, ecart_a_verifier_bps,
                    exception_seuil_direction_centimes, aides_deduites, updated_by, accord_payeur_credit, lot_prelevement_jour, arret_prelevements_depart_auto, info_avant_echeance)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
             ON CONFLICT (etablissement_id) DO UPDATE SET accord_payeur_credit = $7, relances_nocturnes = $2, ecart_a_verifier_bps = $3,
                    exception_seuil_direction_centimes = $4, aides_deduites = $5, updated_by = $6, lot_prelevement_jour = $8, arret_prelevements_depart_auto = $9, info_avant_echeance = $10, updated_at = now()",
        )
        .bind(etab)
        .bind(r.relances_nocturnes)
        .bind(r.ecart_a_verifier_bps)
        .bind(r.exception_seuil_direction_centimes)
        .bind(r.aides_deduites)
        .bind(actor)
        .bind(r.accord_payeur_credit)
        .bind(r.lot_prelevement_jour)
        .bind(r.arret_prelevements_depart_auto)
        .bind(r.info_avant_echeance)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "reglages_auto.modifier",
                "parametres",
            )
            .detail(&format!(
                "seuil de validation des gestes : {seuil_avant} -> {} centimes",
                r.exception_seuil_direction_centimes
            )),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // -- Passe quotidienne -------------------------------------------------------

    /// Une passe par établissement et par jour (rejouable) : brouillons, gestes et aides, départs, relances.
    pub async fn finances_passe(
        &self,
        etab: Uuid,
        forcer: bool,
    ) -> Result<ActualisationDto, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('fin-passe:' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let jour = aujourd_hui();
        let (deja, nocturnes, informer): (bool, bool, bool) = sqlx::query_as(
            "SELECT COALESCE(bool_or(passe_facturation_le = $2), false), COALESCE(bool_and(relances_nocturnes), true),
                    COALESCE(bool_and(info_avant_echeance), true)
               FROM ent_fin_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut bilan = ActualisationDto::default();
        if deja && !forcer {
            tx.commit().await.map_err(db)?;
            return Ok(bilan);
        }
        // Départs annulés depuis : l'avoir en brouillon n'a plus d'objet.
        let revenus: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT l.eleve_id FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
              WHERE l.etablissement_id = $1 AND f.statut = 'brouillon' AND l.source_cle LIKE 'sortie:%'
                AND EXISTS (SELECT 1 FROM ent_eleve_scolarisation s
                             WHERE s.etablissement_id = $1 AND s.eleve_id = l.eleve_id AND s.date_sortie IS NULL)",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (eleve,) in revenus {
            retirer_avoirs_sortie_brouillon(&mut tx, etab, eleve).await?;
        }
        let p = params_tx(&mut tx, etab).await?;
        for annee in annees_suivies(&mut tx, etab, &p).await? {
            bilan.eleves_recalcules += rafraichir_brouillons(&mut tx, etab, &annee, None).await?;
            bilan.ajustements += synchroniser_ajustements(&mut tx, etab, &annee, None).await?;
        }
        actualiser_toutes_les_relances(&mut tx, etab).await?;
        if nocturnes {
            crate::finances_sepa::proposer_relances_tx(&mut tx, etab, None).await?;
        }
        if informer {
            crate::finances_sepa::informer_echeances_proches_tx(&mut tx, etab, jour).await?;
        }
        sqlx::query(
            "INSERT INTO ent_fin_parametres (etablissement_id, passe_facturation_le) VALUES ($1, $2)
             ON CONFLICT (etablissement_id) DO UPDATE SET passe_facturation_le = $2",
        )
        .bind(etab)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if let Err(e) = self.figer_documents_manquants(etab).await {
            tracing::warn!(%etab, "documents des pièces émises : {e}");
        }
        if let Err(e) = self.alerter_integrite_comptable(etab, jour).await {
            tracing::warn!(%etab, "contrôle d'intégrité comptable : {e}");
        }
        // Hors de la passe : l'aperçu verrouille les foyers et s'annule lui-même.
        // La passe est déjà enregistrée : une annonce en échec se note sans la faire échouer.
        if let Err(e) = self.annoncer_lot_prelevement(etab, jour).await {
            tracing::warn!(%etab, "annonce du lot de prélèvements : {e}");
        }
        Ok(bilan)
    }

    /// Tâche de fond : la passe de chaque établissement, une fois par jour.
    pub async fn finances_passe_tous(&self) -> Result<i64, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("facturation_quotidienne"),
        )
        .await
        .map_err(db)?
        {
            match self.finances_passe(etab, false).await {
                Ok(b) => total += b.eleves_recalcules + b.ajustements,
                // Un établissement en erreur n'arrête pas les autres.
                Err(e) => tracing::warn!(%etab, "passe de facturation : {e}"),
            }
        }
        Ok(total)
    }

    /// Bouton « mettre à jour les brouillons ».
    pub async fn actualiser_brouillons_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ActualisationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        self.finances_passe(etab, true).await
    }

    // -- Gestes (EQ009) ----------------------------------------------------------

    pub async fn exceptions_facturation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Option<String>,
    ) -> Result<Vec<ExceptionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let vote = self
            .a_action_etablissement(etab, actor, role, Action::FacturationVoter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let mut r = exceptions_tx(&mut tx, etab, annee.as_deref(), None).await?;
        tx.commit().await.map_err(db)?;
        for x in &mut r {
            x.decidable = vote && x.statut == "a_valider";
        }
        Ok(r)
    }

    pub async fn creer_exception_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ExceptionBody,
    ) -> Result<ExceptionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReductions)
            .await?;
        let annee = annee_valide(&b.annee_scolaire)?;
        let motif = texte(&b.motif, 300, "motif obligatoire (3 à 300 caractères)")?;
        if motif.chars().count() < 3 {
            return Err(invalide("motif obligatoire (3 à 300 caractères)"));
        }
        if b.eleve_id.is_some() == b.foyer_id.is_some() {
            return Err(invalide("choisir un élève ou un foyer"));
        }
        if b.montant_centimes.is_some() == b.taux_bps.is_some()
            || b.montant_centimes
                .is_some_and(|m| !(1..=10_000_000).contains(&m))
            || b.taux_bps.is_some_and(|t| !(1..=10_000).contains(&t))
        {
            return Err(invalide(
                "un montant (jusqu'à 100 000 €) ou un taux (jusqu'à 100 %)",
            ));
        }
        if !CATEGORIES_EXCEPTION.contains(&b.categorie.as_str()) {
            return Err(invalide(
                "poste : toutes, scolarite, restauration, internat, activite, frais",
            ));
        }
        if matches!((b.du, b.au), (Some(a), Some(z)) if z < a) {
            return Err(invalide("période : fin avant début"));
        }
        let direction = self
            .a_action_etablissement(etab, actor, role, Action::FacturationVoter)
            .await?;
        if let Some(e) = b.eleve_id {
            self.exiger_pas_de_conflit(etab, actor, role, e).await?;
        }
        let mut tx = self.fin_tx(etab).await?;
        if let Some(f) = b.foyer_id {
            crate::facturation_service::exiger_pas_son_foyer(&mut tx, etab, actor, role, f).await?;
        }
        if let Some(e) = b.eleve_id {
            crate::finances::eleve_facturable(&mut tx, etab, e)
                .await?
                .ok_or_else(introuvable)?;
        }
        if let Some(f) = b.foyer_id {
            crate::finances::foyer_existe(&mut tx, etab, f).await?;
        }
        let (seuil,): (i64,) = sqlx::query_as(
            "SELECT COALESCE((SELECT exception_seuil_direction_centimes FROM ent_fin_parametres WHERE etablissement_id = $1), 15000)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Poids du geste : le montant, ou ce que le taux représente sur l'année facturée (inconnue : à valider).
        let poids = match b.montant_centimes {
            Some(m) => m,
            None => {
                let s = Source {
                    cle: String::new(),
                    eleve: b.eleve_id,
                    foyer: b.foyer_id,
                    categorie: b.categorie.clone(),
                    montant: None,
                    taux: b.taux_bps,
                    du: b.du,
                    au: b.au,
                    libelle: String::new(),
                    retiree: false,
                };
                poids_du_taux(&mut tx, etab, &annee, &s).await?
            }
        };
        // Plusieurs petits gestes au même élève ou au même foyer comptent ensemble : le seuil ne se contourne pas en les découpant.
        let anterieurs: Vec<(Option<i64>, Option<i32>, String, Option<NaiveDate>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT montant_centimes, taux_bps, categorie, du, au FROM ent_fin_exception
              WHERE etablissement_id = $1 AND annee_scolaire = $2 AND statut = 'active' AND decide_par IS NULL
                AND eleve_id IS NOT DISTINCT FROM $3 AND foyer_id IS NOT DISTINCT FROM $4",
        )
        .bind(etab)
        .bind(&annee)
        .bind(b.eleve_id)
        .bind(b.foyer_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Un geste antérieur en pourcentage compte pour ce qu'il représente : sinon de petits taux passent sous le seuil.
        let mut deja = 0_i64;
        for (montant, taux, categorie, du, au) in anterieurs {
            deja = deja.saturating_add(match montant {
                Some(m) => m,
                None => {
                    let s = Source {
                        cle: String::new(),
                        eleve: b.eleve_id,
                        foyer: b.foyer_id,
                        categorie,
                        montant: None,
                        taux,
                        du,
                        au,
                        libelle: String::new(),
                        retiree: false,
                    };
                    poids_du_taux(&mut tx, etab, &annee, &s).await?
                }
            });
        }
        let statut = if direction || poids.saturating_add(deja) <= seuil {
            "active"
        } else {
            "a_valider"
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_exception (id, etablissement_id, annee_scolaire, eleve_id, foyer_id, categorie,
                    montant_centimes, taux_bps, du, au, motif, statut, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(&annee)
        .bind(b.eleve_id)
        .bind(b.foyer_id)
        .bind(&b.categorie)
        .bind(b.montant_centimes)
        .bind(b.taux_bps)
        .bind(b.du)
        .bind(b.au)
        .bind(&motif)
        .bind(statut)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "exception.creer",
                "exception",
            )
            .objet(id)
            .motif(&motif)
            .detail(statut),
        )
        .await?;
        if statut == "active" {
            synchroniser_ajustements(&mut tx, etab, &annee, Some(actor)).await?;
        }
        let dto = exceptions_tx(&mut tx, etab, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// `valider` / `refuser` (direction) ou `arreter` (la personne qui accorde les réductions).
    pub async fn decider_exception_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        decision: &str,
    ) -> Result<ExceptionDto, EntDbError> {
        let (droit, depuis, vers) = match decision {
            "valider" => (Action::FacturationVoter, "a_valider", "active"),
            "refuser" => (Action::FacturationVoter, "a_valider", "refusee"),
            "arreter" => (Action::FacturationReductions, "active", "arretee"),
            _ => return Err(invalide("décision inconnue")),
        };
        self.fin_exiger(etab, actor, role, droit).await?;
        let mut tx = self.fin_tx(etab).await?;
        let cible: Option<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT eleve_id, foyer_id FROM ent_fin_exception WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let (Some((eleve, foyer)), "valider") = (cible, decision) {
            if let Some(e) = eleve {
                self.exiger_pas_de_conflit(etab, actor, role, e).await?;
            }
            if let Some(f) = foyer {
                crate::facturation_service::exiger_pas_son_foyer(&mut tx, etab, actor, role, f).await?;
            }
        }
        // Un geste d'un autre établissement est introuvable, pas « dans un autre état ».
        let _: (i32,) = sqlx::query_as(
            "SELECT 1 FROM ent_fin_exception WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let r: Option<(String,)> = sqlx::query_as(
            "UPDATE ent_fin_exception SET statut = $4, decide_par = $5, decide_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = $3 RETURNING annee_scolaire",
        )
        .bind(etab)
        .bind(id)
        .bind(depuis)
        .bind(vers)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (annee,) = r.ok_or_else(|| conflit("ce geste n'est plus dans l'état attendu"))?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "exception.decider",
                "exception",
            )
            .objet(id)
            .detail(vers),
        )
        .await?;
        synchroniser_ajustements(&mut tx, etab, &annee, Some(actor)).await?;
        let dto = exceptions_tx(&mut tx, etab, None, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    // -- Tri des brouillons (EQ013) ----------------------------------------------

    pub async fn tri_brouillons_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<BrouillonTriDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows = sqlx::query(
            "WITH payeurs AS MATERIALIZED (
                SELECT DISTINCT ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AS foyer_id FROM ent_eleve_lien l
                 WHERE l.etablissement_id = $1 AND l.est_payeur AND l.suspendu_le IS NULL)
             SELECT f.id, f.type_piece, f.foyer_id, COALESCE(NULLIF(btrim(fo.libelle), ''), 'Foyer ' || left(f.foyer_id::text, 8)) AS foyer,
                    f.libelle, f.annee_scolaire, f.total_centimes, f.mise_de_cote_le IS NOT NULL AS cote, f.origine,
                    (SELECT sum(a.total_centimes)::bigint FROM ent_fac_facture a
                      WHERE a.etablissement_id = f.etablissement_id AND a.foyer_id = f.foyer_id AND a.type_piece = 'facture'
                        AND a.origine = 'annuelle' AND a.statut <> 'brouillon' AND a.annee_scolaire =
                            (split_part(f.annee_scolaire, '-', 1)::int - 1)::text || '-' || split_part(f.annee_scolaire, '-', 1)
                    ) AS avant,
                    EXISTS (SELECT 1 FROM payeurs y WHERE y.foyer_id = f.foyer_id) AS payeur,
                    EXISTS (SELECT 1 FROM ent_fin_compte c WHERE c.etablissement_id = f.etablissement_id
                              AND c.foyer_id = f.foyer_id AND c.type_debiteur = 'organisme') AS organisme
               FROM ent_fac_facture f
               LEFT JOIN ent_foyer fo ON fo.id = f.foyer_id AND fo.etablissement_id = f.etablissement_id
              WHERE f.etablissement_id = $1 AND f.statut = 'brouillon'
              ORDER BY foyer, f.created_at LIMIT 5000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (seuil,): (i32,) = sqlx::query_as(
            "SELECT COALESCE((SELECT ecart_a_verifier_bps FROM ent_fin_parametres WHERE etablissement_id = $1), 2000)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| {
                let type_piece: String = r.get("type_piece");
                let total: i64 = r.get("total_centimes");
                let avant: Option<i64> = r.get("avant");
                let annuelle = r.get::<Option<String>, _>("origine").as_deref() == Some("annuelle");
                let mut remarques = Vec::new();
                if type_piece == "facture" {
                    if total <= 0 {
                        remarques.push("Montant nul ou négatif".to_string());
                    }
                    if let Some(a) = avant.filter(|a| annuelle && *a > 0) {
                        let ecart = i128::from((total - a).abs()) * 10_000 / i128::from(a);
                        if ecart > i128::from(seuil) {
                            remarques.push(format!(
                                "Écart de {} % avec l'an dernier",
                                (i128::from(total - a) * 100) / i128::from(a)
                            ));
                        }
                    }
                } else {
                    remarques.push("Avoir : à relire".to_string());
                }
                if !r.get::<bool, _>("payeur") && !r.get::<bool, _>("organisme") {
                    remarques.push("Aucun payeur désigné".to_string());
                }
                BrouillonTriDto {
                    id: r.get("id"),
                    type_piece,
                    foyer_id: r.get("foyer_id"),
                    foyer: r.get("foyer"),
                    libelle: r.get("libelle"),
                    annee_scolaire: r.get("annee_scolaire"),
                    total_centimes: total,
                    an_dernier_centimes: avant,
                    remarques,
                    mise_de_cote: r.get("cote"),
                }
            })
            .collect())
    }

    pub async fn mettre_de_cote_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        facture: Uuid,
        cote: bool,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEmettre)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = sqlx::query(
            "UPDATE ent_fac_facture SET mise_de_cote_le = CASE WHEN $3 THEN now() END
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'brouillon'",
        )
        .bind(etab)
        .bind(facture)
        .bind(cote)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        let geste = if cote { "brouillon.mettre_de_cote" } else { "brouillon.reprendre" };
        journaliser_tx(&mut tx, &Acte::new(etab, Some(actor), role, Chemin::Finances, geste, "facture").objet(facture))
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // -- Contrôles (EQ032) ---------------------------------------------------------

    pub async fn controles_facturation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: Option<String>,
    ) -> Result<Vec<ControleDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let annee = match annee {
            Some(a) => annee_valide(&a)?,
            None => annee_de(&params_tx(&mut tx, etab).await?, aujourd_hui()),
        };
        let r = controles_tx(&mut tx, etab, &annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn declarer_controle_normal_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ControleNormalBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let annee = annee_valide(&b.annee_scolaire)?;
        let motif = texte(&b.motif, 300, "motif obligatoire (3 à 300 caractères)")?;
        if motif.chars().count() < 3
            || ![
                "sans_facture",
                "sans_cantine",
                "sans_internat",
                "parti_facture",
                "payeur_manquant",
            ]
            .contains(&b.code.as_str())
        {
            return Err(invalide("contrôle inconnu ou motif trop court"));
        }
        let mut tx = self.fin_tx(etab).await?;
        crate::finances::eleve_facturable(&mut tx, etab, b.eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_fin_controle_normal (etablissement_id, annee_scolaire, eleve_id, code, motif, decide_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, annee_scolaire, eleve_id, code) DO UPDATE SET motif = $5, decide_par = $6, decide_le = now()",
        )
        .bind(etab)
        .bind(&annee)
        .bind(b.eleve_id)
        .bind(&b.code)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "controle.normal",
                "controle",
            )
            .eleve(b.eleve_id)
            .motif(&motif)
            .detail(&b.code),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // -- Crédits (EQ045) -------------------------------------------------------------

    pub async fn credits_deductibles_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CreditDeductibleDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = credits_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Validation en une fois des déductions choisies (le montant est recalculé à cet instant).
    pub async fn deduire_credits_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DeductionsBody,
    ) -> Result<i64, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if b.deductions.is_empty() || b.deductions.len() > 500 {
            return Err(invalide("entre 1 et 500 déductions"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let mut vues = BTreeSet::new();
        for c in &b.deductions {
            exiger_piece_connue(&mut tx, etab, "facture", c.facture_id).await?;
            if !vues.insert((&c.piece, c.piece_id, c.facture_id)) {
                return Err(invalide("une déduction est présente deux fois"));
            }
        }
        // Comptes verrouillés avant de lire les crédits : deux validations simultanées ne déduisent pas deux fois la même somme.
        let ids: Vec<Uuid> = b.deductions.iter().map(|c| c.facture_id).collect();
        let foyers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT foyer_id FROM ent_fac_facture WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY foyer_id",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for foyer in foyers {
            verrou_foyer(&mut tx, etab, foyer).await?;
            crate::facturation_service::exiger_pas_son_foyer(&mut tx, etab, actor, role, foyer).await?;
        }
        let proposees = credits_tx(&mut tx, etab).await?;
        let mut total = 0;
        for c in &b.deductions {
            let Some(d) = proposees.iter().find(|p| {
                p.piece == c.piece && p.piece_id == c.piece_id && p.facture_id == c.facture_id
            }) else {
                return Err(conflit("la liste a changé : rechargez-la avant de valider"));
            };
            if !d.accord {
                return Err(conflit("ce foyer n'a pas donné son accord pour déduire son avance"));
            }
            crate::finances_sepa::imputer_credit_tx(
                &mut tx,
                etab,
                d.facture_id,
                &d.piece,
                d.piece_id,
                d.deduction_centimes,
                actor,
            )
            .await?;
            total += d.deduction_centimes;
        }
        publier_finance(
            &mut tx,
            etab,
            types::FAC_REGLEMENT,
            AggregateKind::Facture,
            etab,
            None,
            json!({ "deductions": b.deductions.len(), "montant_centimes": total }),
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
                "credits.deduire",
                "reglement",
            )
            .montant(total)
            .detail(&format!("{} déductions", b.deductions.len())),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(total)
    }

    /// Crédit « à rembourser » : il ne sera jamais déduit.
    pub async fn reserver_credit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReserverCreditBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = texte(&b.motif, 300, "motif obligatoire (3 à 300 caractères)")?;
        let mut tx = self.fin_tx(etab).await?;
        exiger_piece_connue(&mut tx, etab, &b.piece, b.piece_id).await?;
        let connu = credits_tx(&mut tx, etab)
            .await?
            .iter()
            .any(|c| c.piece == b.piece && c.piece_id == b.piece_id);
        if !connu || motif.chars().count() < 3 {
            return Err(invalide("crédit introuvable ou motif trop court"));
        }
        sqlx::query(
            "INSERT INTO ent_fin_credit_reserve (etablissement_id, piece, piece_id, motif, decide_par)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(&b.piece)
        .bind(b.piece_id)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "credits.reserver",
                "reglement",
            )
            .objet(b.piece_id)
            .motif(&motif),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // -- Pauses et relances en lot (EQ014) ---------------------------------------------

    pub async fn pauses_relances_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PauseRelanceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(Uuid, Uuid, String, NaiveDate, String)> = sqlx::query_as(
            "SELECT p.id, p.foyer_id, COALESCE(NULLIF(btrim(f.libelle), ''), 'Foyer ' || left(p.foyer_id::text, 8)),
                    p.jusqu_au, p.motif
               FROM ent_fin_relance_pause p
               LEFT JOIN ent_foyer f ON f.etablissement_id = p.etablissement_id AND f.id = p.foyer_id
              WHERE p.etablissement_id = $1 AND p.levee_le IS NULL AND p.jusqu_au >= $2 ORDER BY p.jusqu_au",
        )
        .bind(etab)
        .bind(aujourd_hui())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| PauseRelanceDto {
                id: r.0,
                foyer_id: r.1,
                foyer: r.2,
                jusqu_au: r.3,
                motif: r.4,
            })
            .collect())
    }

    /// Met un foyer en pause : ses relances proposées sont retirées et il n'est plus proposé jusqu'à la date.
    pub async fn mettre_en_pause_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PauseRelanceBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = texte(&b.motif, 300, "motif obligatoire (3 à 300 caractères)")?;
        if motif.chars().count() < 3 || b.jusqu_au < aujourd_hui() {
            return Err(invalide("motif obligatoire et date à venir"));
        }
        let mut tx = self.fin_tx(etab).await?;
        crate::finances::foyer_existe(&mut tx, etab, b.foyer_id).await?;
        sqlx::query(
            "INSERT INTO ent_fin_relance_pause (id, etablissement_id, foyer_id, jusqu_au, motif, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(b.foyer_id)
        .bind(b.jusqu_au)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Le palier retiré redevient proposable après la pause : la relance est rouverte par la passe.
        sqlx::query(
            "UPDATE ent_fin_relance SET statut = 'annulee', decide_par = $3, decide_le = now(), annulation_motif = $4
              WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'proposee'",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(actor)
        .bind(format!("pause jusqu'au {}", b.jusqu_au.format("%d/%m/%Y")))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "relances.pause",
                "relance",
            )
            .foyer(b.foyer_id)
            .motif(&motif),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn lever_pause_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = sqlx::query(
            "UPDATE ent_fin_relance_pause SET levee_le = now() WHERE etablissement_id = $1 AND id = $2 AND levee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        journaliser_tx(&mut tx, &Acte::new(etab, Some(actor), role, Chemin::Finances, "relance.pause.lever", "pause").objet(id))
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// « Tout valider sauf les cochées » : chaque relance est revérifiée à l'envoi.
    pub async fn confirmer_relances_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RelancesLotBody,
    ) -> Result<RelancesLotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if b.relances.is_empty() || b.relances.len() > 500 {
            return Err(invalide("entre 1 et 500 relances"));
        }
        let (mut envoyees, mut annulees) = (0, 0);
        for id in &b.relances {
            match self
                .decider_relance_for_actor(etab, actor, role, *id, true)
                .await
            {
                Ok(r) if r.statut == "envoyee" => envoyees += 1,
                Ok(_) => annulees += 1,
                // Déjà traitée entre-temps (autre personne, règlement) : on continue.
                Err(EntDbError::Refus(_, _)) => annulees += 1,
                Err(e) => return Err(e),
            }
        }
        Ok(RelancesLotDto { envoyees, annulees })
    }
}

impl PgEnt {
    /// Listes proposées à la saisie d'un tarif (EQ012).
    pub async fn choix_tarifs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ChoixTarifsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let niveaux: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT niveau FROM ent_classe WHERE etablissement_id = $1 AND niveau IS NOT NULL
                AND btrim(niveau) <> '' AND archivee_le IS NULL ORDER BY niveau",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut listes = Vec::new();
        for sql in [
            "SELECT id, libelle FROM ent_classe WHERE etablissement_id = $1 AND archivee_le IS NULL ORDER BY libelle",
            "SELECT m.id, COALESCE(NULLIF(btrim(m.libelle_edition), ''), m.libelle_long) AS libelle FROM ent_mef m WHERE m.id IN (SELECT mef_id FROM ent_classe
                WHERE etablissement_id = $1 AND archivee_le IS NULL) ORDER BY libelle",
            "SELECT id, libelle FROM ent_site WHERE etablissement_id = $1 ORDER BY libelle",
        ] {
            let l: Vec<(Uuid, String)> = sqlx::query_as(sql).bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
            listes.push(l.into_iter().map(|(id, libelle)| ChoixDto { id, libelle }).collect::<Vec<_>>());
        }
        tx.commit().await.map_err(db)?;
        let sites = listes.pop().unwrap_or_default();
        let formations = listes.pop().unwrap_or_default();
        let classes = listes.pop().unwrap_or_default();
        Ok(ChoixTarifsDto {
            niveaux: niveaux.into_iter().map(|n| n.0).collect(),
            classes,
            formations,
            sites,
        })
    }

    /// « 0 élève » se voit avant de publier la grille (EQ012).
    pub async fn effectifs_tarifs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        version: Uuid,
    ) -> Result<Vec<EffectifTarifDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT t.id, (
                SELECT count(*) FROM ent_eleve e
                  LEFT JOIN ent_classe c ON c.id = e.classe_id AND c.etablissement_id = e.etablissement_id
                 WHERE e.etablissement_id = t.etablissement_id AND e.status IN ('actif', 'preinscrit')
                   AND (t.niveau IS NULL OR lower(t.niveau) = lower(c.niveau))
                   AND (t.regime IS NULL OR t.regime = CASE lower(COALESCE(e.regime, ''))
                        WHEN 'dp' THEN 'demi_pension' WHEN 'demi_pension' THEN 'demi_pension' WHEN 'demi-pension' THEN 'demi_pension'
                        WHEN 'demi-pensionnaire' THEN 'demi_pension' WHEN 'int' THEN 'interne' WHEN 'interne' THEN 'interne'
                        WHEN 'internat' THEN 'interne' ELSE 'externe' END)
                   AND (t.classe_id IS NULL OR t.classe_id = e.classe_id)
                   AND (t.mef_id IS NULL OR t.mef_id = c.mef_id)
                   AND (t.site_id IS NULL OR t.site_id = c.site_id)
                   AND (t.statut_apprenant IS NULL OR t.statut_apprenant = CASE WHEN EXISTS (
                          SELECT 1 FROM ent_apprentissage_contrat k WHERE k.etablissement_id = e.etablissement_id
                             AND k.eleve_id = e.id AND k.fin >= ent_aujourdhui_etab(t.etablissement_id)
                             AND k.etat IN ('signe', 'transmis_opco', 'depose', 'en_cours')) THEN 'apprenti' ELSE 'scolaire' END)
                   AND ((t.qf_min_centimes IS NULL AND t.qf_max_centimes IS NULL) OR EXISTS (
                          SELECT 1 FROM ent_eleve_lien l
                            LEFT JOIN ent_foyer_quotient q ON q.etablissement_id = l.etablissement_id
                                 AND q.foyer_id = ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id)
                                 AND q.annee_scolaire = t.annee_scolaire
                           WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id AND l.est_payeur
                             AND CASE WHEN q.quotient_centimes IS NULL THEN t.qf_max_centimes IS NULL
                                      ELSE q.quotient_centimes >= COALESCE(t.qf_min_centimes, 0)
                                       AND (t.qf_max_centimes IS NULL OR q.quotient_centimes < t.qf_max_centimes) END))
             )::bigint
               FROM ent_fin_tarif t
              WHERE t.etablissement_id = $1 AND t.grille_version_id = $2 AND t.actif",
        )
        .bind(etab)
        .bind(version)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| EffectifTarifDto {
                tarif_id: r.0,
                eleves: r.1,
            })
            .collect())
    }
}

async fn exceptions_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<&str>,
    id: Option<Uuid>,
) -> Result<Vec<ExceptionDto>, EntDbError> {
    let rows = sqlx::query(
        "SELECT x.id, x.annee_scolaire, x.eleve_id, x.foyer_id, x.categorie, x.montant_centimes, x.taux_bps, x.du, x.au,
                x.motif, x.statut, x.cree_le,
                COALESCE(e.prenom || ' ' || e.nom, NULLIF(btrim(f.libelle), ''), 'Foyer') AS cible
           FROM ent_fin_exception x
           LEFT JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
           LEFT JOIN ent_foyer f ON f.etablissement_id = x.etablissement_id AND f.id = x.foyer_id
          WHERE x.etablissement_id = $1 AND ($2::text IS NULL OR x.annee_scolaire = $2) AND ($3::uuid IS NULL OR x.id = $3)
          ORDER BY (x.statut = 'a_valider') DESC, x.cree_le DESC LIMIT 1000",
    )
    .bind(etab)
    .bind(annee)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| ExceptionDto {
            id: r.get("id"),
            annee_scolaire: r.get("annee_scolaire"),
            eleve_id: r.get("eleve_id"),
            foyer_id: r.get("foyer_id"),
            cible: r.get("cible"),
            categorie: r.get("categorie"),
            montant_centimes: r.get("montant_centimes"),
            taux_bps: r.get("taux_bps"),
            du: r.get("du"),
            au: r.get("au"),
            motif: r.get("motif"),
            statut: r.get("statut"),
            decidable: false,
            cree_le: r.get("cree_le"),
        })
        .collect())
}
