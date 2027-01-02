//! Socle 48 (comptabilité), lot CG13a : **clôture définitive d'un exercice** et **à-nouveaux** (`§12`, CCG-83, migration 2976).
//!
//! Pré-clôture (`comptabilite.lire`) : contrôles verts ou rouges sans rien écrire (périodes closes, aucun brouillard, balance
//! équilibrée, exercice suivant ouvert et contigu, à-nouveaux pas encore générés) et résultat provisoire. Clôture (`comptabilite.parametrer`,
//! geste ★) : mêmes contrôles refusants, puis **une écriture d'à-nouveaux** validée, datée du premier jour de la première période ouverte de l'exercice suivant,
//! dans le journal des à-nouveaux : le solde de chaque compte de bilan (classes 1 à 5, par tiers pour les comptes collectifs)
//! et le résultat (120 en excédent, 129 en déficit). L'exercice passe alors à `clos` : il est immuable (déclencheur de 2961),
//! aucune écriture ne s'y date plus (période close, R-CG8). Tout se fait dans une transaction : rien ne se clôt à moitié.
//!
//! Hors de ce lot : écritures d'inventaire proposées (charges à payer, produits constatés d'avance, provisions de congés payés,
//! dotations CG10), arrêté intermédiaire, livre d'inventaire, affectation du résultat (CG13b).

use crate::comptabilite::{compte_par_numero, entite_id, geste, valider_une};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Plafond de lignes d'une écriture d'à-nouveaux (le rang d'une ligne tient sur 16 bits).
const MAX_LIGNES: usize = 30_000;

/// Date sous laquelle les états lisent une écriture : les à-nouveaux valent au premier jour de leur exercice, même s'ils sont
/// datés plus tard parce que la première période était déjà close (la balance de début d'exercice montre l'ouverture).
pub(crate) const DATE_COMPTABLE: &str = "(CASE WHEN e.origine_type = 'cg_a_nouveaux' THEN \
    (SELECT x.du FROM ent_cg_exercice x WHERE x.etablissement_id = e.etablissement_id AND x.id = e.exercice_id) \
    ELSE e.date_ecriture END)";

/// Ligne d'à-nouveaux à écrire.
struct LigneAn {
    compte: Uuid,
    tiers: Option<Uuid>,
    debit: i64,
    credit: i64,
    libelle: Option<String>,
    echeance: Option<NaiveDate>,
    /// Lot de lettrage à cheval sur l'exercice suivant : la ligne reportée le rejoint (identifiant, code, date).
    lot: Option<(Uuid, String, DateTime<Utc>)>,
}

impl LigneAn {
    /// Montant signé (débiteur positif), sans détail.
    fn solde(compte: Uuid, tiers: Option<Uuid>, solde: i64) -> Self {
        Self {
            compte,
            tiers,
            debit: solde.max(0),
            credit: (-solde).max(0),
            libelle: None,
            echeance: None,
            lot: None,
        }
    }
}

/// Lignes de tiers à reporter une à une : les non lettrées, et celles lettrées avec une ligne d'un exercice postérieur.
/// S'y ajoutent les lignes de classe 4 **sans tiers** lettrées avec un exercice postérieur (sinon non-lettré fantôme).
/// Clé : (compte, tiers). La pièce passe dans le libellé, l'échéance est conservée (à défaut, la date du document).
async fn lignes_ouvertes(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
    du: NaiveDate,
) -> Result<BTreeMap<(Uuid, Option<Uuid>), Vec<LigneAn>>, EntDbError> {
    #[derive(sqlx::FromRow)]
    struct L {
        compte_id: Uuid,
        tiers_id: Option<Uuid>,
        debit_centimes: i64,
        credit_centimes: i64,
        libelle: String,
        piece_ref: Option<String>,
        echeance: NaiveDate,
        lot_id: Option<Uuid>,
        lettrage_code: Option<String>,
        lettre_le: Option<DateTime<Utc>>,
    }
    let lignes: Vec<L> = sqlx::query_as(
        "SELECT l.compte_id, l.tiers_id, l.debit_centimes, l.credit_centimes, COALESCE(l.libelle, e.libelle) AS libelle, e.piece_ref, \
                COALESCE(l.echeance, e.date_piece, e.date_ecriture) AS echeance, g.id AS lot_id, l.lettrage_code, l.lettre_le \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
           LEFT JOIN LATERAL (SELECT g.id FROM ent_cg_lettrage_ligne m \
                  JOIN ent_cg_lettrage g ON g.etablissement_id = m.etablissement_id AND g.id = m.lettrage_id AND g.delettre_le IS NULL \
                 WHERE m.etablissement_id = l.etablissement_id AND m.ligne_id = l.id LIMIT 1) g ON true \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' \
            AND c.classe BETWEEN 1 AND 5 AND (c.nature = 'tiers_collectif' OR c.classe = 4) \
            AND ((l.tiers_id IS NOT NULL AND l.lettrage_code IS NULL) OR EXISTS (SELECT 1 FROM ent_cg_lettrage_ligne m \
                  JOIN ent_cg_ecriture_ligne ml ON ml.etablissement_id = m.etablissement_id AND ml.id = m.ligne_id \
                  JOIN ent_cg_ecriture me ON me.etablissement_id = ml.etablissement_id AND me.id = ml.ecriture_id \
                  JOIN ent_cg_exercice mx ON mx.etablissement_id = me.etablissement_id AND mx.id = me.exercice_id AND mx.du > $3 \
                 WHERE m.etablissement_id = l.etablissement_id AND m.lettrage_id = g.id)) \
          ORDER BY l.compte_id, l.tiers_id, echeance, e.numero, l.ordre",
    )
    .bind(etab)
    .bind(exercice)
    .bind(du)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut par_tiers: BTreeMap<(Uuid, Option<Uuid>), Vec<LigneAn>> = BTreeMap::new();
    for l in lignes {
        let libelle = match l.piece_ref.as_deref().map(str::trim) {
            Some(p) if !p.is_empty() && !l.libelle.contains(p) => format!("{p} · {}", l.libelle),
            _ => l.libelle,
        };
        let libelle: String = libelle.chars().take(200).collect();
        par_tiers
            .entry((l.compte_id, l.tiers_id))
            .or_default()
            .push(LigneAn {
                compte: l.compte_id,
                tiers: l.tiers_id,
                debit: l.debit_centimes,
                credit: l.credit_centimes,
                libelle: Some(libelle.trim().to_string()),
                echeance: Some(l.echeance),
                lot: match (l.lot_id, l.lettrage_code, l.lettre_le) {
                    (Some(g), Some(c), Some(le)) => Some((g, c, le)),
                    _ => None,
                },
            });
    }
    Ok(par_tiers)
}

fn controle(code: &str, libelle: &str, ok: bool, detail: Option<String>) -> ControleClotureDto {
    ControleClotureDto {
        code: code.into(),
        libelle: libelle.into(),
        ok,
        detail,
    }
}

struct Etat {
    controles: Vec<ControleClotureDto>,
    resultat: i64,
    prochain: Option<(Uuid, NaiveDate)>,
    du: NaiveDate,
}

async fn evaluer(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    exercice: Uuid,
) -> Result<Etat, EntDbError> {
    let ex: Option<(NaiveDate, NaiveDate, String)> = sqlx::query_as(
        "SELECT du, au, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(exercice)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (du, au, etat) = ex.ok_or_else(|| refus("exercice inconnu"))?;
    let mut controles = Vec::new();
    let anterieurs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND du < $3 AND etat <> 'clos'",
    )
    .bind(etab)
    .bind(entite)
    .bind(du)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "exercice_precedent",
        "Exercices précédents clos",
        anterieurs == 0,
        (anterieurs > 0).then(|| "clore d'abord l'exercice précédent".to_string()),
    ));
    controles.push(controle(
        "ouvert",
        "Exercice non encore clos",
        etat != "clos",
        (etat == "clos").then(|| "exercice déjà clos".to_string()),
    ));
    let non_closes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 AND etat <> 'close'",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "periodes_closes",
        "Toutes les périodes sont closes",
        non_closes == 0,
        (non_closes > 0).then(|| format!("{non_closes} période(s) ouverte(s)")),
    ));
    let brouillards: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'brouillard'",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "aucun_brouillard",
        "Aucune écriture en brouillard",
        brouillards == 0,
        (brouillards > 0).then(|| format!("{brouillards} écriture(s) en brouillard")),
    ));
    let (debit, credit, resultat): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(l.debit_centimes), 0)::BIGINT, COALESCE(sum(l.credit_centimes), 0)::BIGINT, \
                COALESCE(sum(CASE WHEN c.classe IN (6, 7) THEN l.credit_centimes - l.debit_centimes ELSE 0 END), 0)::BIGINT \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee'",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "balance_equilibree",
        "Débits et crédits égaux",
        debit == credit,
        (debit != credit).then(|| format!("écart de {} centimes", debit - credit)),
    ));
    let prochain: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND du = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(au + chrono::Days::new(1))
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "exercice_suivant",
        "Exercice suivant ouvert et contigu",
        prochain.as_ref().is_some_and(|(_, e)| e == "ouvert"),
        match &prochain {
            None => Some(
                "aucun exercice ne commence le lendemain de la fin de celui-ci : l'ouvrir d'abord"
                    .to_string(),
            ),
            Some((_, e)) if e != "ouvert" => {
                Some("l'exercice suivant n'est pas ouvert".to_string())
            }
            _ => None,
        },
    ));
    let deja: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture WHERE etablissement_id = $1 AND origine_type = 'cg_a_nouveaux' AND origine_id = $2)",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    controles.push(controle(
        "a_nouveaux_absents",
        "À-nouveaux pas encore générés",
        !deja,
        deja.then(|| "déjà générés".to_string()),
    ));
    // Une balance d'ouverture reprise dans l'exercice suivant porte déjà les soldes : la clôture l'ajouterait une seconde fois.
    if let Some((id, _)) = &prochain {
        let reprise: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture e WHERE e.etablissement_id = $1 AND e.exercice_id = $2 \
                  AND e.origine_type = 'cg_reprise' AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture c \
                      WHERE c.etablissement_id = e.etablissement_id AND c.contrepasse_ecriture_id = e.id \
                        AND c.exercice_id = e.exercice_id AND c.etat = 'validee'))",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        controles.push(controle(
            "reprise_absente",
            "Pas de balance d'ouverture reprise dans l'exercice suivant",
            !reprise,
            reprise.then(|| {
                "contrepasser la reprise de balance de l'exercice suivant (à une date de cet exercice) avant de clore".to_string()
            }),
        ));
    }
    // Exhaustivité (CGA-227) : aucune pièce ni règlement de l'exercice ne reste sans écriture.
    let manquantes = crate::comptabilite_faits::pieces_sans_ecriture(&mut *conn, etab, du, au).await?;
    controles.push(controle(
        "pieces_comptabilisees",
        "Factures, règlements et rejets tous comptabilisés",
        manquantes.is_empty(),
        (!manquantes.is_empty()).then(|| {
            let debut: Vec<&str> = manquantes.iter().take(10).map(String::as_str).collect();
            format!("{} pièce(s) sans écriture : {}{}", manquantes.len(), debut.join(", "), if manquantes.len() > 10 { "…" } else { "" })
        }),
    ));
    if crate::comptabilite_inventaire::reglages_cloture(&mut *conn, etab).await?.cloture_exige_inventaire {
        let restantes = crate::comptabilite_inventaire::propositions_fnp(&mut *conn, etab, exercice, au).await?;
        controles.push(controle(
            "factures_non_parvenues",
            "Livraisons sans facture rattachées",
            restantes.is_empty(),
            (!restantes.is_empty()).then(|| format!("{} commande(s) à rattacher en facture non parvenue", restantes.len())),
        ));
    }
    // Les à-nouveaux se datent du premier jour de la première période ouverte de l'exercice suivant (une période close ne se rouvre pas).
    let date_an: Option<NaiveDate> = match &prochain {
        Some((id, _)) => sqlx::query_scalar(
            "SELECT min(debut) FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?,
        None => None,
    };
    if prochain.is_some() {
        controles.push(controle(
            "periode_suivante_ouverte",
            "Une période de l'exercice suivant est ouverte",
            date_an.is_some(),
            date_an
                .is_none()
                .then(|| "toutes les périodes de l'exercice suivant sont closes".to_string()),
        ));
    }
    Ok(Etat {
        controles,
        resultat,
        prochain: prochain.zip(date_an).map(|((id, _), date)| (id, date)),
        du,
    })
}

impl PgEnt {
    /// Pré-clôture (`comptabilite.lire`) : contrôles et résultat provisoire, sans rien écrire.
    pub async fn cg_preparer_cloture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<PreclotureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let e = evaluer(&mut tx, etab, entite, exercice).await?;
        tx.commit().await.map_err(db)?;
        let pret = e.controles.iter().all(|c| c.ok);
        Ok(PreclotureDto {
            exercice_id: exercice,
            controles: e.controles,
            resultat_centimes: e.resultat,
            pret,
        })
    }

    /// Clôture définitive (`comptabilite.parametrer`) : à-nouveaux de l'exercice suivant puis passage à `clos`, en une transaction.
    pub async fn cg_cloturer_exercice_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ClotureExerciceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        // Verrou : deux clôtures simultanées se succèdent, la seconde voit l'exercice clos.
        let verrou: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        verrou.ok_or_else(|| refus("exercice inconnu"))?;
        let e = evaluer(&mut tx, etab, entite, exercice).await?;
        if let Some(rouge) = e.controles.iter().find(|c| !c.ok) {
            return Err(conflit(match rouge.code.as_str() {
                "ouvert" => "exercice déjà clos",
                "exercice_precedent" => "clôture refusée : clore d'abord l'exercice précédent",
                "periodes_closes" => "clôture refusée : toutes les périodes doivent être closes",
                "aucun_brouillard" => "clôture refusée : des écritures sont encore en brouillard",
                "balance_equilibree" => "clôture refusée : débits et crédits diffèrent",
                "reprise_absente" => "clôture refusée : une balance d'ouverture est déjà reprise dans l'exercice suivant",
                "factures_non_parvenues" => "clôture refusée : des livraisons sans facture ne sont pas rattachées",
                "pieces_comptabilisees" => "clôture refusée : des pièces de l'exercice n'ont pas d'écriture",
                "exercice_suivant" => "clôture refusée : l'exercice suivant doit être ouvert et contigu",
                "periode_suivante_ouverte" => "clôture refusée : aucune période ouverte dans l'exercice suivant pour les à-nouveaux",
                _ => "clôture refusée : à-nouveaux déjà générés",
            }));
        }
        let (prochain, date_an) = e
            .prochain
            .ok_or_else(|| conflit("exercice suivant introuvable"))?;
        let soldes: Vec<(Uuid, Option<Uuid>, i64)> = sqlx::query_as(
            "SELECT l.compte_id, l.tiers_id, (sum(l.debit_centimes) - sum(l.credit_centimes))::BIGINT AS solde \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
              WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND c.classe BETWEEN 1 AND 5 \
              GROUP BY l.compte_id, l.tiers_id \
              ORDER BY l.compte_id, l.tiers_id NULLS FIRST",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut ouvertes = lignes_ouvertes(&mut tx, etab, exercice, e.du).await?;
        let mut lignes: Vec<LigneAn> = Vec::new();
        for (compte, tiers, solde) in soldes {
            let detail = ouvertes.remove(&(compte, tiers));
            let reporte: i64 = detail
                .iter()
                .flatten()
                .map(|l| l.debit - l.credit)
                .sum();
            lignes.extend(detail.into_iter().flatten());
            if solde != reporte {
                lignes.push(LigneAn::solde(compte, tiers, solde - reporte));
            }
        }
        // Livre d'inventaire scellé puis extournes, tant que l'exercice est ouvert.
        crate::comptabilite_inventaire::a_la_cloture(&mut tx, etab, actor, exercice, date_an, maintenant).await?;
        let mut ecriture_id = None;
        let mut nb_lignes = 0_i64;
        if !lignes.is_empty() || e.resultat != 0 {
            if e.resultat != 0 {
                let (numero, debit, credit) = if e.resultat > 0 {
                    ("120000", 0, e.resultat)
                } else {
                    ("129000", -e.resultat, 0)
                };
                let (compte, actif, _) = compte_par_numero(&mut tx, etab, entite, numero).await?;
                if !actif {
                    return Err(refus(
                        "compte de résultat inactif : l'activer avant la clôture",
                    ));
                }
                lignes.push(LigneAn::solde(compte, None, debit - credit));
            }
            if lignes.len() > MAX_LIGNES {
                return Err(refus(
                    "trop de soldes à reporter pour une écriture d'à-nouveaux",
                ));
            }
            let journal: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_cg_journal WHERE etablissement_id = $1 AND entite_id = $2 AND type = 'a_nouveaux' ORDER BY code LIMIT 1",
            )
            .bind(etab)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let journal = journal.ok_or_else(|| refus("journal des à-nouveaux absent"))?;
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_cg_ecriture (id, etablissement_id, entite_id, exercice_id, journal_id, date_ecriture, libelle, \
                        saisie_manuelle, origine_type, origine_id, origine_version, cree_par_user_id, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, false, 'cg_a_nouveaux', $8, 1, $9, $10)",
            )
            .bind(id)
            .bind(etab)
            .bind(entite)
            .bind(prochain)
            .bind(journal)
            .bind(date_an)
            .bind(format!("À-nouveaux de l'exercice du {}", e.du.format("%d/%m/%Y")))
            .bind(exercice)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let mut a_lettrer = Vec::new();
            for (i, l) in lignes.iter().enumerate() {
                let ligne_id = Uuid::new_v4();
                if let Some(lot) = &l.lot {
                    a_lettrer.push((ligne_id, lot.clone()));
                }
                sqlx::query(
                    "INSERT INTO ent_cg_ecriture_ligne (id, etablissement_id, ecriture_id, ordre, compte_id, tiers_id, \
                            debit_centimes, credit_centimes, libelle, echeance) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind(ligne_id)
                .bind(etab)
                .bind(id)
                .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
                .bind(l.compte)
                .bind(l.tiers)
                .bind(l.debit)
                .bind(l.credit)
                .bind(&l.libelle)
                .bind(l.echeance)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            valider_une(&mut tx, etab, actor, id, maintenant).await?;
            for (ligne_id, (lot, code, le)) in a_lettrer {
                sqlx::query("INSERT INTO ent_cg_lettrage_ligne (etablissement_id, lettrage_id, ligne_id) VALUES ($1, $2, $3)")
                    .bind(etab)
                    .bind(lot)
                    .bind(ligne_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                sqlx::query("UPDATE ent_cg_ecriture_ligne SET lettrage_code = $3, lettre_le = $4 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(ligne_id)
                    .bind(code)
                    .bind(le)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            geste(
                &mut tx,
                etab,
                actor,
                "a_nouveaux_generes",
                Some(id),
                None,
                maintenant,
            )
            .await?;
            nb_lignes = lignes.len() as i64;
            ecriture_id = Some(id);
        }
        sqlx::query(
            "UPDATE ent_cg_exercice SET etat = 'clos', clos_le = $3, clos_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "exercice_cloture",
            Some(exercice),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // CGA-351 : la clôture scelle l'exercice. Un échec ne défait pas la clôture ; le bouton reste disponible.
        if let Err(err) = self.cg_sceller_si_change_a(etab, actor, role, exercice, maintenant).await {
            tracing::warn!(%etab, %exercice, "sceau de clôture : {err}");
        }
        Ok(ClotureExerciceDto {
            exercice_id: exercice,
            prochain_exercice_id: prochain,
            ecriture_a_nouveaux_id: ecriture_id,
            nb_lignes,
            resultat_centimes: e.resultat,
        })
    }
}
