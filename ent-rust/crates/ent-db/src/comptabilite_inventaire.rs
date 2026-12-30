//! Socle 48 (comptabilité), lot **CG13a** : **écritures d'inventaire**, **arrêté des comptes** et **livre d'inventaire**
//! (migration 8140).
//!
//! Les livraisons reçues et non facturées au dernier jour de l'exercice sont calculées (factures non parvenues) ; les constatés
//! d'avance se calculent au prorata d'une période de service. Chaque ligne est une écriture en brouillard du journal `INV`, validée
//! par la voie normale (un second regard par défaut). À la clôture, les rattachements sont extournés au premier jour de l'exercice
//! suivant. Après l'arrêté, une saisie manuelle sur l'exercice exige un motif ; les dotations (CG10) et la provision des congés
//! payés (socle 49) gardent leurs propres gestes.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::introuvable;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use uuid::Uuid;

pub(crate) const JOURNAL: &str = "INV";
/// Natures extournées au début de l'exercice suivant (une provision reste jusqu'à sa reprise).
const EXTOURNEES: [&str; 6] = [
    "fnp",
    "avoir_a_recevoir",
    "cca",
    "pca",
    "charge_a_payer",
    "produit_a_recevoir",
];

pub(crate) async fn reglages_cloture(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglagesCloture, EntDbError> {
    let r: Option<(bool, bool, bool)> = sqlx::query_as(
        "SELECT inventaire_double_validation, extourne_automatique, cloture_exige_inventaire FROM ent_cg_entite WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (d, e, c) = r.ok_or_else(|| refus("entité comptable absente"))?;
    Ok(ReglagesCloture {
        inventaire_double_validation: d,
        extourne_automatique: e,
        cloture_exige_inventaire: c,
    })
}

/// Livraisons conformes reçues jusqu'au `au` moins les quantités facturées à cette date, par commande et compte, sans les
/// commandes déjà rattachées. Montant toutes taxes (l'établissement ne récupère pas la TVA).
pub(crate) async fn propositions_fnp(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
    au: NaiveDate,
) -> Result<Vec<PropositionFnpDto>, EntDbError> {
    let r: Vec<(Uuid, String, String, String, i64)> = sqlx::query_as(
        "WITH recu AS (SELECT rl.commande_ligne_id AS id, sum(rl.quantite_conforme)::BIGINT AS q FROM ent_cg_reception_ligne rl \
              JOIN ent_cg_reception r ON r.etablissement_id = rl.etablissement_id AND r.id = rl.reception_id \
             WHERE rl.etablissement_id = $1 AND r.date_reception <= $3 GROUP BY 1), \
         facture AS (SELECT fl.commande_ligne_id AS id, sum(fl.quantite)::BIGINT AS q FROM ent_cg_facture_fournisseur_ligne fl \
              JOIN ent_cg_facture_fournisseur f ON f.etablissement_id = fl.etablissement_id AND f.id = fl.facture_id \
             WHERE fl.etablissement_id = $1 AND fl.commande_ligne_id IS NOT NULL AND f.nature = 'facture' AND f.etat <> 'annulee' \
               AND f.date_facture <= $3 GROUP BY 1) \
         SELECT c.id, c.numero, fo.raison_sociale, k.numero, \
                sum(round(LEAST(GREATEST(recu.q - COALESCE(facture.q, 0), 0), l.quantite)::NUMERIC * (l.total_ht_centimes + l.total_tva_centimes) / l.quantite))::BIGINT \
           FROM recu \
           JOIN ent_cg_commande_ligne l ON l.etablissement_id = $1 AND l.id = recu.id \
           JOIN ent_cg_commande c ON c.etablissement_id = $1 AND c.id = l.commande_id AND c.etat <> 'annulee' \
           JOIN ent_cg_fournisseur fo ON fo.etablissement_id = $1 AND fo.id = c.fournisseur_id \
           JOIN ent_cg_compte k ON k.etablissement_id = $1 AND k.id = l.compte_id \
           LEFT JOIN facture ON facture.id = l.id \
          WHERE NOT EXISTS (SELECT 1 FROM ent_cg_inventaire i WHERE i.etablissement_id = $1 AND i.exercice_id = $2 AND i.commande_id = c.id \
                  AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = $1 AND x.contrepasse_ecriture_id = i.ecriture_id)) \
          GROUP BY c.id, c.numero, fo.raison_sociale, k.numero \
         HAVING sum(GREATEST(recu.q - COALESCE(facture.q, 0), 0)) > 0 \
          ORDER BY c.numero, k.numero LIMIT 1000",
    )
    .bind(etab)
    .bind(exercice)
    .bind(au)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(r.into_iter()
        .filter(|x| x.4 > 0)
        .map(
            |(commande_id, commande_numero, fournisseur, compte_numero, montant_centimes)| {
                PropositionFnpDto {
                    commande_id,
                    commande_numero,
                    fournisseur,
                    compte_numero,
                    montant_centimes,
                }
            },
        )
        .collect())
}

async fn exercice_de(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<(NaiveDate, NaiveDate, String), EntDbError> {
    sqlx::query_as("SELECT du, au, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3")
        .bind(etab)
        .bind(entite)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Vrai si les comptes de l'exercice sont arrêtés.
pub(crate) async fn arrete_actif(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_arrete WHERE etablissement_id = $1 AND exercice_id = $2 AND leve_le IS NULL)")
        .bind(etab)
        .bind(exercice)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Part d'un montant couvrant `du`..=`au` qui tombe après `cloture`.
fn part_apres(montant: i64, du: NaiveDate, au: NaiveDate, cloture: NaiveDate) -> i64 {
    let total = (au - du).num_days() + 1;
    let apres = (au - du.max(cloture.succ_opt().unwrap_or(cloture))).num_days() + 1;
    if total <= 0 || apres <= 0 {
        return 0;
    }
    ((i128::from(montant) * i128::from(apres.min(total)) + i128::from(total / 2))
        / i128::from(total)) as i64
}

/// (compte de rattachement par défaut, le rattachement est au débit).
fn sens(nature: &str) -> Result<(Option<&'static str>, bool), EntDbError> {
    Ok(match nature {
        "fnp" => (Some("408100"), false),
        "avoir_a_recevoir" => (Some("409000"), true),
        "cca" => (Some("486000"), true),
        "pca" => (Some("487000"), false),
        "charge_a_payer" | "provision" => (None, false),
        "produit_a_recevoir" => (None, true),
        _ => return Err(refus("nature d'inventaire inconnue")),
    })
}

/// Libellés des soldes de bilan d'un exercice, à partir de ses écritures validées.
async fn soldes_de_bilan(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
) -> Result<(Vec<LigneLivreInventaireDto>, String), EntDbError> {
    let r: Vec<(String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT c.numero, c.libelle, t.numero, (sum(l.debit_centimes) - sum(l.credit_centimes))::BIGINT \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
           LEFT JOIN ent_cg_tiers t ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND c.classe BETWEEN 1 AND 5 \
          GROUP BY c.numero, c.libelle, t.numero \
         HAVING sum(l.debit_centimes) <> sum(l.credit_centimes) ORDER BY c.numero, t.numero NULLS FIRST",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let texte: String = r
        .iter()
        .map(|(n, _, t, s)| format!("{n};{};{s}\n", t.as_deref().unwrap_or("")))
        .collect();
    let soldes = r
        .into_iter()
        .map(
            |(compte_numero, compte_libelle, tiers_numero, solde_centimes)| {
                LigneLivreInventaireDto {
                    compte_numero,
                    compte_libelle,
                    tiers_numero,
                    solde_centimes,
                }
            },
        )
        .collect();
    Ok((soldes, ent_object::sha256_hex(texte.as_bytes())))
}

/// À la clôture : scelle le livre d'inventaire puis extourne les rattachements au jour `date_suivante` (si réglé).
pub(crate) async fn a_la_cloture(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    exercice: Uuid,
    date_suivante: NaiveDate,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let (_, empreinte) = soldes_de_bilan(conn, etab, exercice).await?;
    sqlx::query("INSERT INTO ent_cg_livre_inventaire (exercice_id, etablissement_id, empreinte, scelle_par_user_id, scelle_le) VALUES ($1,$2,$3,$4,$5)")
        .bind(exercice)
        .bind(etab)
        .bind(empreinte)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    if !reglages_cloture(conn, etab).await?.extourne_automatique {
        return Ok(());
    }
    let a_extourner: Vec<Uuid> = sqlx::query_scalar(
        "SELECT i.ecriture_id FROM ent_cg_inventaire i \
           JOIN ent_cg_ecriture e ON e.etablissement_id = i.etablissement_id AND e.id = i.ecriture_id AND e.etat = 'validee' \
          WHERE i.etablissement_id = $1 AND i.exercice_id = $2 AND i.nature = ANY($3) \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = $1 AND x.contrepasse_ecriture_id = i.ecriture_id) \
          ORDER BY i.cree_le, i.id",
    )
    .bind(etab)
    .bind(exercice)
    .bind(&EXTOURNEES[..])
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for ecriture in a_extourner {
        crate::comptabilite::contrepasser_une(
            conn,
            etab,
            actor,
            ecriture,
            Some(date_suivante),
            "extourne",
            maintenant,
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    async fn inventaire_dto(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        exercice: Uuid,
    ) -> Result<InventaireDto, EntDbError> {
        let entite = entite_id(conn, etab).await?;
        let (_, au, etat) = exercice_de(conn, etab, entite, exercice).await?;
        let propositions = if etat == "clos" {
            vec![]
        } else {
            propositions_fnp(conn, etab, exercice, au).await?
        };
        let lignes: Vec<(Uuid, String, String, i64, Uuid, String, bool)> = sqlx::query_as(
            "SELECT i.id, i.nature, i.libelle, \
                    COALESCE((SELECT sum(l.debit_centimes) FROM ent_cg_ecriture_ligne l WHERE l.etablissement_id = $1 AND l.ecriture_id = i.ecriture_id), 0)::BIGINT, \
                    i.ecriture_id, e.etat, \
                    EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = $1 AND x.contrepasse_ecriture_id = i.ecriture_id) \
               FROM ent_cg_inventaire i JOIN ent_cg_ecriture e ON e.etablissement_id = i.etablissement_id AND e.id = i.ecriture_id \
              WHERE i.etablissement_id = $1 AND i.exercice_id = $2 ORDER BY i.cree_le, i.id LIMIT 2000",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let arrete: Option<(String, NaiveDate, i64)> = sqlx::query_as(
            "SELECT a.organe, a.date_arrete, (SELECT count(*) FROM ent_cg_ecriture e WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND e.cree_le > a.arrete_le) \
               FROM ent_cg_arrete a WHERE a.etablissement_id = $1 AND a.exercice_id = $2 AND a.leve_le IS NULL",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(InventaireDto {
            exercice_id: exercice,
            propositions_fnp: propositions,
            lignes: lignes
                .into_iter()
                .map(
                    |(id, nature, libelle, montant_centimes, ecriture_id, etat, extournee)| {
                        LigneInventaireDto {
                            id,
                            nature,
                            libelle,
                            montant_centimes,
                            ecriture_id,
                            etat,
                            extournee,
                        }
                    },
                )
                .collect(),
            arrete: arrete.map(|(organe, date_arrete, ecritures_apres)| ArreteDto {
                organe,
                date_arrete,
                ecritures_apres,
            }),
            reglages: reglages_cloture(conn, etab).await?,
        })
    }

    pub async fn cg_inventaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<InventaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.inventaire_dto(&mut tx, etab, exercice).await
    }

    pub async fn cg_passer_inventaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &PasserInventaireBody,
        maintenant: DateTime<Utc>,
    ) -> Result<InventaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let (defaut, rattachement_au_debit) = sens(&b.nature)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('cg_inventaire:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (du, au, etat) = exercice_de(&mut tx, etab, entite, exercice).await?;
        if etat == "clos" {
            return Err(conflit("exercice clos : aucune écriture"));
        }
        if arrete_actif(&mut tx, etab, exercice).await? {
            return Err(conflit(
                "comptes arrêtés : lever l'arrêté ou passer une écriture post-arrêté",
            ));
        }
        let contrepartie = b
            .contrepartie_numero
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(defaut)
            .ok_or_else(|| refus("compte de rattachement à indiquer"))?;
        if !matches!(contrepartie.as_bytes().first(), Some(b'1' | b'4')) {
            return Err(refus(
                "le compte de rattachement est un compte de tiers ou de provision (classe 1 ou 4)",
            ));
        }
        // (compte de gestion, montant) : la proposition calculée, ou la saisie.
        let (parts, libelle, piece): (Vec<(String, i64)>, String, String) =
            if let Some(commande) = b.commande_id {
                if b.nature != "fnp" {
                    return Err(refus("une commande se rattache en facture non parvenue"));
                }
                let p: Vec<PropositionFnpDto> = propositions_fnp(&mut tx, etab, exercice, au)
                    .await?
                    .into_iter()
                    .filter(|p| p.commande_id == commande)
                    .collect();
                let premier = p
                    .first()
                    .ok_or_else(|| conflit("rien à rattacher sur cette commande"))?;
                let libelle = format!(
                    "Facture non parvenue {} — {}",
                    premier.commande_numero, premier.fournisseur
                );
                let piece = b
                    .piece_ref
                    .clone()
                    .unwrap_or_else(|| premier.commande_numero.clone());
                (
                    p.iter()
                        .map(|p| (p.compte_numero.clone(), p.montant_centimes))
                        .collect(),
                    libelle,
                    piece,
                )
            } else {
                let compte = b
                    .compte_numero
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| refus("compte de charge ou de produit à indiquer"))?;
                let montant = b
                    .montant_centimes
                    .filter(|m| *m > 0 && *m <= 100_000_000_000)
                    .ok_or_else(|| refus("montant positif à indiquer"))?;
                let montant = match (b.service_du, b.service_au) {
                    (Some(d), Some(f)) => {
                        if !matches!(b.nature.as_str(), "cca" | "pca") {
                            return Err(refus(
                                "la période de service ne vaut que pour les constatés d'avance",
                            ));
                        }
                        if f < d || d < du - chrono::Days::new(366) {
                            return Err(refus("période de service invalide"));
                        }
                        let part = part_apres(montant, d, f, au);
                        if part == 0 {
                            return Err(refus(
                            "la période de service ne dépasse pas l'exercice : rien à constater",
                        ));
                        }
                        part
                    }
                    (None, None) => montant,
                    _ => return Err(refus("période de service incomplète")),
                };
                let libelle = b
                    .libelle
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| refus("libellé à indiquer"))?;
                let piece = b
                    .piece_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| refus("pièce justificative obligatoire (R-CG13)"))?;
                (
                    vec![(compte.to_string(), montant)],
                    libelle.to_string(),
                    piece.to_string(),
                )
            };
        let libelle: String = libelle.chars().take(160).collect();
        let total: i64 = parts.iter().map(|p| p.1).sum();
        for (compte, _) in &parts {
            if !matches!(compte.as_bytes().first(), Some(b'6' | b'7')) {
                return Err(refus(
                    "le compte de la ligne est un compte de charge ou de produit",
                ));
            }
        }
        let ligne = |compte: &str, montant: i64, au_debit: bool| LigneOdBody {
            compte_numero: compte.to_string(),
            section_activite_id: None,
            tiers_id: None,
            libelle: None,
            debit_centimes: if au_debit { montant } else { 0 },
            credit_centimes: if au_debit { 0 } else { montant },
            echeance: None,
        };
        let mut lignes: Vec<LigneOdBody> = parts
            .iter()
            .map(|(c, m)| ligne(c, *m, !rattachement_au_debit))
            .collect();
        lignes.push(ligne(contrepartie, total, rattachement_au_debit));
        sqlx::query(
            "INSERT INTO ent_cg_journal (id, etablissement_id, entite_id, code, libelle, type, cree_le) VALUES ($1,$2,$3,$4,'Inventaire','od',$5) \
             ON CONFLICT (etablissement_id, entite_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entite)
        .bind(JOURNAL)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ecriture = self
            .cg_saisir_od_tx(
                &mut tx,
                etab,
                actor,
                &SaisirOdBody {
                    journal_code: Some(JOURNAL.into()),
                    date_ecriture: au,
                    date_piece: None,
                    piece_ref: Some(piece),
                    libelle: libelle.clone(),
                    lignes,
                },
                maintenant,
            )
            .await?;
        sqlx::query(
            "INSERT INTO ent_cg_inventaire (id, etablissement_id, exercice_id, nature, commande_id, libelle, montant_centimes, ecriture_id, cree_par_user_id, cree_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(exercice)
        .bind(&b.nature)
        .bind(b.commande_id)
        .bind(&libelle)
        .bind(total)
        .bind(ecriture.id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "inventaire_passe",
            Some(ecriture.id),
            None,
            maintenant,
        )
        .await?;
        let dto = self.inventaire_dto(&mut tx, etab, exercice).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn cg_regler_cloture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        r: &ReglagesCloture,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglagesCloture, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_cg_entite SET inventaire_double_validation = $2, extourne_automatique = $3, cloture_exige_inventaire = $4 WHERE etablissement_id = $1")
            .bind(etab)
            .bind(r.inventaire_double_validation)
            .bind(r.extourne_automatique)
            .bind(r.cloture_exige_inventaire)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "reglages_cloture",
            None,
            None,
            maintenant,
        )
        .await?;
        let r = reglages_cloture(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Arrêté (`comptabilite.parametrer`) : aucune écriture en brouillard ne reste sur l'exercice.
    pub async fn cg_arreter_comptes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &ArreterComptesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<InventaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let organe = b.organe.trim();
        if organe.is_empty() || organe.chars().count() > 120 {
            return Err(refus(
                "organe qui arrête les comptes : de 1 à 120 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (du, _, etat) = exercice_de(&mut tx, etab, entite, exercice).await?;
        if etat == "clos" {
            return Err(conflit("exercice déjà clos"));
        }
        if b.date_arrete < du {
            return Err(refus("la date de l'arrêté précède l'exercice"));
        }
        let brouillards: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'brouillard')")
            .bind(etab)
            .bind(exercice)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if brouillards {
            return Err(conflit(
                "des écritures sont encore en brouillard : les valider avant l'arrêté",
            ));
        }
        if arrete_actif(&mut tx, etab, exercice).await? {
            return Err(conflit("comptes déjà arrêtés"));
        }
        sqlx::query("INSERT INTO ent_cg_arrete (id, etablissement_id, exercice_id, organe, date_arrete, arrete_par_user_id, arrete_le) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(exercice)
            .bind(organe)
            .bind(b.date_arrete)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "comptes_arretes",
            Some(exercice),
            None,
            maintenant,
        )
        .await?;
        let dto = self.inventaire_dto(&mut tx, etab, exercice).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn cg_lever_arrete_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &LeverArreteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<InventaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let motif = b.motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 300 {
            return Err(refus("motif de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if exercice_de(&mut tx, etab, entite, exercice).await?.2 == "clos" {
            return Err(conflit("exercice clos : l'arrêté ne se lève plus"));
        }
        let n = sqlx::query("UPDATE ent_cg_arrete SET leve_par_user_id = $3, leve_le = $4, leve_motif = $5 WHERE etablissement_id = $1 AND exercice_id = $2 AND leve_le IS NULL")
            .bind(etab)
            .bind(exercice)
            .bind(actor)
            .bind(maintenant)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(conflit("les comptes ne sont pas arrêtés"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "arrete_leve",
            Some(exercice),
            None,
            maintenant,
        )
        .await?;
        let dto = self.inventaire_dto(&mut tx, etab, exercice).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Saisie après l'arrêté (`comptabilite.saisir`), motivée et tracée ; elle reste à valider.
    pub async fn cg_saisir_post_arrete_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PostArreteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EcritureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let motif = b.motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 300 {
            return Err(refus("motif de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dto = self
            .cg_saisir_od_tx(&mut tx, etab, actor, &b.ecriture, maintenant)
            .await?;
        let exercice: Uuid = sqlx::query_scalar(
            "SELECT exercice_id FROM ent_cg_ecriture WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dto.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !arrete_actif(&mut tx, etab, exercice).await? {
            return Err(conflit(
                "les comptes de cet exercice ne sont pas arrêtés : saisie ordinaire",
            ));
        }
        sqlx::query("INSERT INTO ent_cg_post_arrete (ecriture_id, etablissement_id, exercice_id, motif, saisie_par_user_id, saisie_le) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(dto.id)
            .bind(etab)
            .bind(exercice)
            .bind(motif)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "ecriture_post_arrete",
            Some(dto.id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn cg_livre_inventaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<LivreInventaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (_, au, _) = exercice_de(&mut tx, etab, entite, exercice).await?;
        let (soldes, empreinte) = soldes_de_bilan(&mut tx, etab, exercice).await?;
        let sceau: Option<String> = sqlx::query_scalar("SELECT empreinte FROM ent_cg_livre_inventaire WHERE etablissement_id = $1 AND exercice_id = $2")
            .bind(etab)
            .bind(exercice)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        Ok(LivreInventaireDto {
            exercice_id: exercice,
            au,
            conforme_au_sceau: sceau.map(|s| s == empreinte),
            soldes,
            empreinte,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prorata_des_constates_d_avance() {
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
        // Assurance d'un an payée le 1er janvier, clôture au 31 août : 122 jours sur 365 après la clôture.
        assert_eq!(
            part_apres(36_500, d(2027, 1, 1), d(2027, 12, 31), d(2027, 8, 31)),
            12_200
        );
        assert_eq!(
            part_apres(1_000, d(2027, 9, 1), d(2027, 9, 30), d(2027, 8, 31)),
            1_000
        );
        assert_eq!(
            part_apres(1_000, d(2027, 1, 1), d(2027, 6, 30), d(2027, 8, 31)),
            0
        );
    }
}
