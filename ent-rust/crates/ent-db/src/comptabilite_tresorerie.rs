//! Socle 48 (comptabilité), lot CG7b : la **trésorerie** (§11, migration 2973).
//!
//! Comptes bancaires (IBAN masqué + empreinte), relevés importés par fichier (CAMT.053, OFX, CSV ; jamais d'identifiant bancaire
//! d'utilisateur, R-CG30) idempotents par empreinte, rapprochement bancaire (automatique à partir de 85 sur 100 sans ambiguïté, sinon à la
//! main ; un mouvement rapproché deux fois est refusé), état de rapprochement mensuel signé par une autre personne que son préparateur
//! (R-CG23), caisse (opérations, comptages vérifiés par un tiers) et prévisionnel de trésorerie (échéances clients et fournisseurs non
//! lettrées + prévisions saisies).
//!
//! Hors de ce lot : lots de paiement et fichier SEPA (CG7a), écritures produites par une opération de caisse ou un mouvement non
//! rapproché (opération diverse saisie par le comptable), côté fournisseur du rapprochement par IBAN (CG5), paie agrégée et subventions
//! dans le prévisionnel (saisies à la main en attendant).

use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::tresorerie_formats::*;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

type Bancaire = (Uuid, Uuid, String, NaiveDate, i64, bool); // id, compte_id, libellé, départ, solde de départ, actif

async fn bancaire(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Bancaire, EntDbError> {
    let sql = format!(
        "SELECT id, compte_id, libelle, date_depart, solde_depart_centimes, actif FROM ent_cg_compte_bancaire \
          WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(c)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("compte bancaire inconnu"))
}

fn dernier_jour(mois: NaiveDate) -> NaiveDate {
    let (y, m) = if mois.month() == 12 {
        (mois.year() + 1, 1)
    } else {
        (mois.year(), mois.month() + 1)
    };
    NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(mois) - Duration::days(1)
}

fn texte_borne(s: &str, max: usize, nom: &'static str) -> Result<String, EntDbError> {
    let t = s.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(match nom {
            "libellé" => refus("libellé : 1 à 200 caractères"),
            "motif" => refus("motif : 1 à 200 caractères"),
            _ => refus("texte : longueur invalide"),
        });
    }
    Ok(t.to_string())
}

/// Les à-nouveaux reportent un solde déjà compté : la trésorerie, qui suit le compte depuis son point de départ, les ignore.
const LIGNES_LIBRES: &str = "SELECT l.id, e.id, e.date_ecriture, e.piece_ref, COALESCE(l.libelle, e.libelle), \
            (l.debit_centimes - l.credit_centimes)::BIGINT \
       FROM ent_cg_ecriture_ligne l \
       JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' \
      WHERE l.etablissement_id = $1 AND l.compte_id = $2 AND e.date_ecriture >= $3 AND e.journal_id NOT IN (SELECT j.id FROM ent_cg_journal j WHERE j.etablissement_id = e.etablissement_id AND j.type = 'a_nouveaux') \
        AND NOT EXISTS (SELECT 1 FROM ent_cg_rapprochement_bancaire r WHERE r.etablissement_id = l.etablissement_id AND r.ligne_id = l.id \
                           AND r.defait_le IS NULL)";

type LigneBrute = (Uuid, Uuid, NaiveDate, Option<String>, String, i64);

fn ligne_dto(l: LigneBrute, score: i16) -> LigneBanqueDto {
    LigneBanqueDto {
        ligne_id: l.0,
        ecriture_id: l.1,
        date_ecriture: l.2,
        piece_ref: l.3,
        libelle: l.4,
        montant_centimes: l.5,
        score,
    }
}

type MvtBrut = (
    Uuid,
    NaiveDate,
    Option<NaiveDate>,
    i64,
    String,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);
const MVT_COLS: &str = "id, date_operation, date_valeur, montant_centimes, libelle, reference, contrepartie, etat, motif_ignore";

fn mvt_dto(m: MvtBrut) -> MouvementBancaireDto {
    MouvementBancaireDto {
        id: m.0,
        date_operation: m.1,
        date_valeur: m.2,
        montant_centimes: m.3,
        libelle: m.4,
        reference: m.5,
        contrepartie: m.6,
        etat: m.7,
        motif_ignore: m.8,
    }
}

/// Soldes d'un mois pour l'état de rapprochement.
struct Calcul {
    solde_releve: i64,
    solde_comptable: i64,
    mvts_attente: (i64, i64),
    ecritures_attente: (i64, i64),
    ecart: i64,
}

async fn calculer(
    c: &mut PgConnection,
    etab: Uuid,
    b: &Bancaire,
    fin: NaiveDate,
) -> Result<Calcul, EntDbError> {
    let (id, compte, _, depart, solde_depart, _) = (b.0, b.1, &b.2, b.3, b.4, b.5);
    let sb: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(montant_centimes), 0)::BIGINT FROM ent_cg_mouvement_bancaire \
          WHERE etablissement_id = $1 AND compte_bancaire_id = $2 AND date_operation <= $3",
    )
    .bind(etab)
    .bind(id)
    .bind(fin)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let sc: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(l.debit_centimes - l.credit_centimes), 0)::BIGINT FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' \
          WHERE l.etablissement_id = $1 AND l.compte_id = $2 AND e.date_ecriture BETWEEN $3 AND $4 AND e.journal_id NOT IN (SELECT j.id FROM ent_cg_journal j WHERE j.etablissement_id = e.etablissement_id AND j.type = 'a_nouveaux')",
    )
    .bind(etab)
    .bind(compte)
    .bind(depart)
    .bind(fin)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let m: (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(m.montant_centimes), 0)::BIGINT, count(*) FROM ent_cg_mouvement_bancaire m \
          WHERE m.etablissement_id = $1 AND m.compte_bancaire_id = $2 AND m.date_operation <= $3 \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_rapprochement_bancaire r \
                              JOIN ent_cg_ecriture_ligne l ON l.id = r.ligne_id \
                              JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                             WHERE r.etablissement_id = m.etablissement_id AND r.mouvement_id = m.id AND r.defait_le IS NULL \
                               AND e.date_ecriture <= $3)",
    )
    .bind(etab)
    .bind(id)
    .bind(fin)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let e: (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(l.debit_centimes - l.credit_centimes), 0)::BIGINT, count(*) FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' \
          WHERE l.etablissement_id = $1 AND l.compte_id = $2 AND e.date_ecriture BETWEEN $3 AND $4 AND e.journal_id NOT IN (SELECT j.id FROM ent_cg_journal j WHERE j.etablissement_id = e.etablissement_id AND j.type = 'a_nouveaux') \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_rapprochement_bancaire r \
                              JOIN ent_cg_mouvement_bancaire mv ON mv.etablissement_id = r.etablissement_id AND mv.id = r.mouvement_id \
                             WHERE r.etablissement_id = l.etablissement_id AND r.ligne_id = l.id AND r.defait_le IS NULL \
                               AND mv.date_operation <= $4)",
    )
    .bind(etab)
    .bind(compte)
    .bind(depart)
    .bind(fin)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    let (solde_releve, solde_comptable) = (solde_depart + sb, solde_depart + sc);
    Ok(Calcul {
        solde_releve,
        solde_comptable,
        mvts_attente: m,
        ecritures_attente: e,
        ecart: (solde_releve - solde_comptable) - (m.0 - e.0),
    })
}

fn empreinte_etat(compte: Uuid, mois: NaiveDate, k: &Calcul) -> String {
    sha256_hex(&format!(
        "etat|{compte}|{mois}|{}|{}|{}|{}|{}|{}|{}",
        k.solde_releve,
        k.solde_comptable,
        k.mvts_attente.0,
        k.mvts_attente.1,
        k.ecritures_attente.0,
        k.ecritures_attente.1,
        k.ecart
    ))
}

type EtatBrut = (
    Uuid,
    Uuid,
    NaiveDate,
    i64,
    i64,
    i64,
    i32,
    i64,
    i32,
    i64,
    String,
    Uuid,
    Option<Uuid>,
    String,
);
const ETAT_COLS: &str = "id, compte_bancaire_id, mois, solde_releve_centimes, solde_comptable_centimes, mouvements_en_attente_centimes, \
     nb_mouvements_en_attente, ecritures_en_attente_centimes, nb_ecritures_en_attente, ecart_inexplique_centimes, etat, \
     prepare_par_user_id, signe_par_user_id, empreinte";

fn etat_dto(e: EtatBrut) -> EtatRapprochementDto {
    EtatRapprochementDto {
        id: e.0,
        compte_bancaire_id: e.1,
        mois: e.2,
        solde_releve_centimes: e.3,
        solde_comptable_centimes: e.4,
        mouvements_en_attente_centimes: e.5,
        nb_mouvements_en_attente: e.6,
        ecritures_en_attente_centimes: e.7,
        nb_ecritures_en_attente: e.8,
        ecart_inexplique_centimes: e.9,
        etat: e.10,
        prepare_par: e.11,
        signe_par: e.12,
        empreinte: e.13,
    }
}

type CaisseBrute = (Uuid, String, String, i64, bool, i64);

/// Opération de caisse posée par la vérification d'un écart, et sa pièce (partagée avec l'écriture comptable).
const LIBELLE_REGULARISATION: &str = "Régularisation de l'écart de comptage";
const PIECE_ECART: &str = "ECART-CAISSE-";

async fn solde_caisse(c: &mut PgConnection, etab: Uuid, caisse: Uuid) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(CASE sens WHEN 'entree' THEN montant_centimes ELSE -montant_centimes END), 0)::BIGINT \
           FROM ent_cg_caisse_operation WHERE etablissement_id = $1 AND caisse_id = $2 AND annule_le IS NULL",
    )
    .bind(etab)
    .bind(caisse)
    .fetch_one(c)
    .await
    .map_err(db)
}

fn caisse_dto(c: CaisseBrute) -> CaisseDto {
    CaisseDto {
        id: c.0,
        libelle: c.1,
        compte_numero: c.2,
        plafond_centimes: c.3,
        solde_theorique_centimes: c.5,
        au_dessus_du_plafond: c.5 > c.3,
        actif: c.4,
    }
}

impl PgEnt {
    // ───────────────────────── Comptes bancaires ─────────────────────────

    /// Crée un compte bancaire lié à un compte 512 (`tresorerie.gerer`).
    pub async fn cg_creer_compte_bancaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerCompteBancaireBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteBancaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 80 {
            return Err(refus("libellé : 1 à 80 caractères"));
        }
        let iban = iban_normalise(&b.iban).ok_or_else(|| refus("IBAN invalide"))?;
        let bic = match b
            .bic
            .as_deref()
            .map(|v| v.trim().to_uppercase())
            .filter(|v| !v.is_empty())
        {
            Some(v)
                if (v.len() == 8 || v.len() == 11)
                    && v.chars().all(|c| c.is_ascii_alphanumeric()) =>
            {
                Some(v)
            }
            Some(_) => return Err(refus("BIC invalide")),
            None => None,
        };
        if b.solde_depart_centimes.abs() > 1_000_000_000_000 {
            return Err(refus("solde de départ hors limites"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let compte: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, numero FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.compte_numero.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (compte_id, numero) = compte.ok_or_else(|| refus("compte inconnu ou inactif"))?;
        if !numero.starts_with("512") {
            return Err(refus("un compte bancaire se rattache à un compte 512"));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_cg_compte_bancaire (id, etablissement_id, entite_id, libelle, compte_id, iban_masque, iban_empreinte, bic, \
                                                 date_depart, solde_depart_centimes, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(libelle)
        .bind(compte_id)
        .bind(iban_masque(&iban))
        .bind(iban_empreinte(etab, &iban))
        .bind(bic)
        .bind(b.date_depart)
        .bind(b.solde_depart_centimes)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.code().as_deref() == Some("23505") {
                return Err(conflit(
                    "ce compte comptable ou cet IBAN est déjà rattaché à un compte bancaire",
                ));
            }
        }
        r.map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "compte_bancaire_cree",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = comptes(&mut tx, etab, Some(id)).await?.remove(0);
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Les comptes bancaires (`tresorerie.lire`).
    pub async fn cg_comptes_bancaires_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CompteBancaireDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = comptes(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Désactive un compte bancaire (jamais supprimé : ses relevés restent).
    pub async fn cg_desactiver_compte_bancaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteBancaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        bancaire(&mut tx, etab, id, true).await?;
        sqlx::query("UPDATE ent_cg_compte_bancaire SET actif = false WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "compte_bancaire_desactive",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = comptes(&mut tx, etab, Some(id)).await?.remove(0);
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    // ───────────────────────── Relevés ─────────────────────────

    /// Importe un relevé par fichier (`tresorerie.gerer`). Idempotent : le même fichier renvoie le relevé déjà importé ; deux relevés qui se
    /// recouvrent n'ajoutent que les mouvements nouveaux. Les mouvements antérieurs au point de départ sont comptés et écartés.
    pub async fn cg_importer_releve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte: Uuid,
        b: &ImporterReleveBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ReleveDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let brut = lire(&b.format, &b.contenu).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let banque = bancaire(&mut tx, etab, compte, true).await?;
        if !banque.5 {
            return Err(conflit("compte bancaire désactivé"));
        }
        let fichier = sha256_hex(&format!("fichier|{}|{}", b.format, b.contenu));
        type Rel = (Uuid, NaiveDate, NaiveDate, i64, i64, i32, i32);
        let deja: Option<Rel> = sqlx::query_as(
            "SELECT id, date_debut, date_fin, solde_initial_centimes, solde_final_centimes, nb_mouvements, nb_avant_depart \
               FROM ent_cg_releve WHERE etablissement_id = $1 AND compte_bancaire_id = $2 AND empreinte_fichier = $3",
        )
        .bind(etab)
        .bind(compte)
        .bind(&fichier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(r) = deja {
            return Ok(ReleveDto {
                id: r.0,
                format: b.format.clone(),
                date_debut: r.1,
                date_fin: r.2,
                solde_initial_centimes: r.3,
                solde_final_centimes: r.4,
                nb_mouvements: r.5,
                nb_nouveaux: 0,
                nb_avant_depart: r.6,
                deja_importe: true,
            });
        }
        let depart = banque.3;
        let somme: i64 = brut.mouvements.iter().map(|m| m.montant).sum();
        let date_debut = brut
            .date_debut
            .or_else(|| brut.mouvements.iter().map(|m| m.date_operation).min())
            .ok_or_else(|| refus("relevé sans mouvement ni période"))?;
        let date_fin = brut
            .date_fin
            .or_else(|| brut.mouvements.iter().map(|m| m.date_operation).max())
            .unwrap_or(date_debut);
        if date_fin < date_debut {
            return Err(refus("période du relevé incohérente"));
        }
        if brut
            .mouvements
            .iter()
            .any(|m| m.date_operation < date_debut || m.date_operation > date_fin)
        {
            return Err(refus("mouvement hors de la période du relevé"));
        }
        let solde_initial = match brut.solde_initial {
            Some(s) => s,
            None => {
                let avant: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(sum(montant_centimes), 0)::BIGINT FROM ent_cg_mouvement_bancaire \
                      WHERE etablissement_id = $1 AND compte_bancaire_id = $2 AND date_operation < $3",
                )
                .bind(etab)
                .bind(compte)
                .bind(date_debut)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                banque.4 + avant
            }
        };
        let solde_final = brut.solde_final.unwrap_or(solde_initial + somme);
        if solde_final - solde_initial != somme {
            return Err(refus(
                "le solde final ne correspond pas au solde initial et aux mouvements du fichier",
            ));
        }
        let empreintes = empreintes_mouvements(compte, &brut.mouvements);
        let releve = Uuid::new_v4();
        let avant_depart = brut
            .mouvements
            .iter()
            .filter(|m| m.date_operation < depart)
            .count() as i32;
        sqlx::query(
            "INSERT INTO ent_cg_releve (id, etablissement_id, compte_bancaire_id, format, date_debut, date_fin, solde_initial_centimes, \
                                        solde_final_centimes, nb_mouvements, nb_avant_depart, empreinte_fichier, importe_par_user_id, importe_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(releve)
        .bind(etab)
        .bind(compte)
        .bind(&b.format)
        .bind(date_debut)
        .bind(date_fin)
        .bind(solde_initial)
        .bind(solde_final)
        .bind(brut.mouvements.len() as i32)
        .bind(avant_depart)
        .bind(&fichier)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut nouveaux = 0;
        for (m, emp) in brut.mouvements.iter().zip(&empreintes) {
            if m.date_operation < depart {
                continue;
            }
            let iban_emp = m
                .iban_contrepartie
                .as_deref()
                .and_then(iban_normalise)
                .map(|i| iban_empreinte(etab, &i));
            let n = sqlx::query(
                "INSERT INTO ent_cg_mouvement_bancaire (id, etablissement_id, compte_bancaire_id, releve_id, date_operation, date_valeur, \
                        montant_centimes, libelle, reference, contrepartie, contrepartie_iban_empreinte, empreinte, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) ON CONFLICT (etablissement_id, compte_bancaire_id, empreinte) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(compte)
            .bind(releve)
            .bind(m.date_operation)
            .bind(m.date_valeur)
            .bind(m.montant)
            .bind(&m.libelle)
            .bind(&m.reference)
            .bind(&m.contrepartie)
            .bind(iban_emp)
            .bind(emp)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            nouveaux += n as i32;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "releve_importe",
            Some(releve),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ReleveDto {
            id: releve,
            format: b.format.clone(),
            date_debut,
            date_fin,
            solde_initial_centimes: solde_initial,
            solde_final_centimes: solde_final,
            nb_mouvements: brut.mouvements.len() as i32,
            nb_nouveaux: nouveaux,
            nb_avant_depart: avant_depart,
            deja_importe: false,
        })
    }

    /// Les mouvements d'un compte, du plus récent au plus ancien, éventuellement filtrés par état (`tresorerie.lire`).
    pub async fn cg_mouvements_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte: Uuid,
        etat: Option<&str>,
    ) -> Result<Vec<MouvementBancaireDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        if etat.is_some_and(|e| !["a_rapprocher", "rapproche", "ignore"].contains(&e)) {
            return Err(refus("état : a_rapprocher, rapproche ou ignore"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        bancaire(&mut tx, etab, compte, false).await?;
        let v: Vec<MvtBrut> = sqlx::query_as(&format!(
            "SELECT {MVT_COLS} FROM ent_cg_mouvement_bancaire WHERE etablissement_id = $1 AND compte_bancaire_id = $2 \
                AND ($3::TEXT IS NULL OR etat = $3) ORDER BY date_operation DESC, id LIMIT 2000"
        ))
        .bind(etab)
        .bind(compte)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().map(mvt_dto).collect())
    }

    /// Les lignes d'écriture du compte 512 pas encore rapprochées (côté comptabilité de l'état de rapprochement).
    pub async fn cg_lignes_a_pointer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte: Uuid,
    ) -> Result<Vec<LigneBanqueDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let b = bancaire(&mut tx, etab, compte, false).await?;
        let v: Vec<LigneBrute> = sqlx::query_as(&format!(
            "{LIGNES_LIBRES} ORDER BY e.date_ecriture DESC, l.id LIMIT 2000"
        ))
        .bind(etab)
        .bind(b.1)
        .bind(b.3)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().map(|l| ligne_dto(l, 0)).collect())
    }

    /// Les lignes candidates d'un mouvement : même montant, dans les 30 jours, meilleur score d'abord.
    pub async fn cg_candidats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mouvement: Uuid,
    ) -> Result<Vec<LigneBanqueDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let m = mouvement_a_rapprocher(&mut tx, etab, mouvement, false).await?;
        let b = bancaire(&mut tx, etab, m.1, false).await?;
        let v = candidats(&mut tx, etab, &b, &m).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Rapproche un mouvement à la main avec une ou plusieurs lignes dont la somme est exactement son montant (`tresorerie.gerer`).
    pub async fn cg_rapprocher_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mouvement: Uuid,
        b: &RapprocherBody,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementBancaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let mut ids = b.ligne_ids.clone();
        ids.sort();
        ids.dedup();
        if ids.is_empty() || ids.len() != b.ligne_ids.len() || ids.len() > 20 {
            return Err(refus("1 à 20 lignes distinctes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let m = mouvement_a_rapprocher(&mut tx, etab, mouvement, true).await?;
        let banque = bancaire(&mut tx, etab, m.1, false).await?;
        let lignes: Vec<LigneBrute> =
            sqlx::query_as(&format!("{LIGNES_LIBRES} AND l.id = ANY($4)"))
                .bind(etab)
                .bind(banque.1)
                .bind(banque.3)
                .bind(&ids)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        if lignes.len() != ids.len() {
            return Err(refus(
                "ligne inconnue, déjà rapprochée ou d'un autre compte",
            ));
        }
        if lignes.iter().map(|l| l.5).sum::<i64>() != m.2 {
            return Err(refus(
                "la somme des lignes ne correspond pas au montant du mouvement",
            ));
        }
        let score = if lignes.len() == 1 {
            score_paire(
                m.3,
                &m.4,
                m.5.as_deref(),
                lignes[0].2,
                lignes[0].3.as_deref(),
                &lignes[0].4,
            )
            .unwrap_or(0)
        } else {
            0
        };
        for l in &lignes {
            ecrire_rapprochement(
                &mut tx, etab, m.1, mouvement, l.0, "manuel", score, actor, maintenant,
            )
            .await?;
        }
        sqlx::query(
            "UPDATE ent_cg_mouvement_bancaire SET etat = 'rapproche', traite_par_user_id = $3, traite_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(mouvement)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "rapprochement_manuel",
            Some(mouvement),
            None,
            maintenant,
        )
        .await?;
        let dto = mouvement_dto(&mut tx, etab, mouvement).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Passe de rapprochement automatique sur les mouvements à rapprocher d'un compte (`tresorerie.gerer`).
    pub async fn cg_rapprocher_auto_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RapprochementAutoDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let banque = bancaire(&mut tx, etab, compte, true).await?;
        let mvts: Vec<MvtBrut> = sqlx::query_as(&format!(
            "SELECT {MVT_COLS} FROM ent_cg_mouvement_bancaire WHERE etablissement_id = $1 AND compte_bancaire_id = $2 AND etat = 'a_rapprocher' \
              ORDER BY date_operation, id LIMIT 5000"
        ))
        .bind(etab)
        .bind(compte)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<LigneBrute> = sqlx::query_as(LIGNES_LIBRES)
            .bind(etab)
            .bind(banque.1)
            .bind(banque.3)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut par_montant: BTreeMap<i64, Vec<&LigneBrute>> = BTreeMap::new();
        for l in &lignes {
            par_montant.entry(l.5).or_default().push(l);
        }
        let entrees: Vec<CandidatsMouvement> = mvts
            .iter()
            .map(|m| CandidatsMouvement {
                mouvement: m.0,
                candidats: par_montant
                    .get(&m.3)
                    .map(|v| {
                        v.iter()
                            .filter_map(|l| {
                                score_paire(m.1, &m.4, m.5.as_deref(), l.2, l.3.as_deref(), &l.4)
                                    .map(|s| (l.0, s))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect();
        let (paires, ambigus, sans) = apparier(&entrees);
        for (mv, lg, score) in &paires {
            ecrire_rapprochement(
                &mut tx, etab, compte, *mv, *lg, "auto", *score, actor, maintenant,
            )
            .await?;
            sqlx::query(
                "UPDATE ent_cg_mouvement_bancaire SET etat = 'rapproche', traite_par_user_id = $3, traite_le = $4 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(mv)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if !paires.is_empty() {
            geste(
                &mut tx,
                etab,
                actor,
                "rapprochement_auto",
                Some(compte),
                None,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        let total = mvts.len() as i32;
        Ok(RapprochementAutoDto {
            rapproches: paires.len() as i32,
            ambigus,
            sans_candidat: sans,
            taux_pour_cent: if total == 0 {
                100
            } else {
                paires.len() as i32 * 100 / total
            },
        })
    }

    /// Défait le rapprochement d'un mouvement, avec motif (refusé dans un mois dont l'état est signé).
    pub async fn cg_defaire_rapprochement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mouvement: Uuid,
        b: &MotifTresorerieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementBancaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let motif = texte_borne(&b.motif, 200, "motif")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar("SELECT etat FROM ent_cg_mouvement_bancaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(mouvement)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        match etat.as_deref() {
            None => return Err(refus("mouvement inconnu")),
            Some("rapproche") => {}
            Some(_) => return Err(conflit("ce mouvement n'est pas rapproché")),
        }
        let signe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_rapprochement_bancaire r \
                              JOIN ent_cg_mouvement_bancaire m ON m.etablissement_id = r.etablissement_id AND m.id = r.mouvement_id \
                              JOIN ent_cg_ecriture_ligne l ON l.id = r.ligne_id \
                              JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                              JOIN ent_cg_etat_rapprochement s ON s.etablissement_id = r.etablissement_id \
                                   AND s.compte_bancaire_id = r.compte_bancaire_id AND s.etat = 'signe' \
                                   AND s.mois IN (date_trunc('month', m.date_operation)::date, date_trunc('month', e.date_ecriture)::date) \
                             WHERE r.etablissement_id = $1 AND r.mouvement_id = $2 AND r.defait_le IS NULL)",
        )
        .bind(etab)
        .bind(mouvement)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if signe {
            return Err(conflit(
                "un état de rapprochement signé couvre ce mouvement : rapprochement figé",
            ));
        }
        sqlx::query(
            "UPDATE ent_cg_rapprochement_bancaire SET defait_le = $3, defait_par_user_id = $4, motif_defait = $5 \
              WHERE etablissement_id = $1 AND mouvement_id = $2 AND defait_le IS NULL",
        )
        .bind(etab)
        .bind(mouvement)
        .bind(maintenant)
        .bind(actor)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_cg_mouvement_bancaire SET etat = 'a_rapprocher', traite_par_user_id = $3, traite_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(mouvement)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "rapprochement_defait",
            Some(mouvement),
            None,
            maintenant,
        )
        .await?;
        let dto = mouvement_dto(&mut tx, etab, mouvement).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Écarte un mouvement du rapprochement avec motif (frais déjà comptés autrement, doublon de fichier…).
    pub async fn cg_ignorer_mouvement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mouvement: Uuid,
        b: &MotifTresorerieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementBancaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let motif = texte_borne(&b.motif, 200, "motif")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        mouvement_a_rapprocher(&mut tx, etab, mouvement, true).await?;
        sqlx::query(
            "UPDATE ent_cg_mouvement_bancaire SET etat = 'ignore', motif_ignore = $3, traite_par_user_id = $4, traite_le = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(mouvement)
        .bind(&motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "mouvement_ignore",
            Some(mouvement),
            None,
            maintenant,
        )
        .await?;
        let dto = mouvement_dto(&mut tx, etab, mouvement).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Remet un mouvement écarté dans la file à rapprocher.
    pub async fn cg_rouvrir_mouvement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mouvement: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<MouvementBancaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar("SELECT etat FROM ent_cg_mouvement_bancaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(mouvement)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        match etat.as_deref() {
            None => return Err(refus("mouvement inconnu")),
            Some("ignore") => {}
            Some(_) => return Err(conflit("seul un mouvement écarté se rouvre")),
        }
        sqlx::query(
            "UPDATE ent_cg_mouvement_bancaire SET etat = 'a_rapprocher', motif_ignore = NULL, traite_par_user_id = $3, traite_le = $4 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(mouvement)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "mouvement_rouvert",
            Some(mouvement),
            None,
            maintenant,
        )
        .await?;
        let dto = mouvement_dto(&mut tx, etab, mouvement).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    // ───────────────────────── État de rapprochement mensuel ─────────────────────────

    /// Prépare (ou refait) l'état d'un mois terminé : soldes, éléments en attente, écart inexpliqué (`tresorerie.gerer`).
    pub async fn cg_preparer_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte: Uuid,
        b: &PreparerEtatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatRapprochementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        if b.mois.day() != 1 {
            return Err(refus("mois : le premier jour du mois (AAAA-MM-01)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let banque = bancaire(&mut tx, etab, compte, true).await?;
        let fin = dernier_jour(b.mois);
        if fin > maintenant.date_naive() {
            return Err(conflit("le mois n'est pas terminé"));
        }
        if fin < banque.3 {
            return Err(refus("mois antérieur au point de départ du compte"));
        }
        couverture(&mut tx, etab, &banque, fin).await?;
        let k = calculer(&mut tx, etab, &banque, fin).await?;
        let emp = empreinte_etat(compte, b.mois, &k);
        let existant: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etat FROM ent_cg_etat_rapprochement WHERE etablissement_id = $1 AND compte_bancaire_id = $2 AND mois = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(compte)
        .bind(b.mois)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existant {
            Some((_, e)) if e == "signe" => {
                return Err(conflit("état déjà signé : pièce de clôture immuable"))
            }
            Some((id, _)) => {
                sqlx::query(
                    "UPDATE ent_cg_etat_rapprochement SET solde_releve_centimes = $3, solde_comptable_centimes = $4, \
                            mouvements_en_attente_centimes = $5, nb_mouvements_en_attente = $6, ecritures_en_attente_centimes = $7, \
                            nb_ecritures_en_attente = $8, ecart_inexplique_centimes = $9, prepare_par_user_id = $10, prepare_le = $11, empreinte = $12 \
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(k.solde_releve)
                .bind(k.solde_comptable)
                .bind(k.mvts_attente.0)
                .bind(k.mvts_attente.1 as i32)
                .bind(k.ecritures_attente.0)
                .bind(k.ecritures_attente.1 as i32)
                .bind(k.ecart)
                .bind(actor)
                .bind(maintenant)
                .bind(&emp)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_cg_etat_rapprochement (id, etablissement_id, compte_bancaire_id, mois, solde_releve_centimes, \
                            solde_comptable_centimes, mouvements_en_attente_centimes, nb_mouvements_en_attente, ecritures_en_attente_centimes, \
                            nb_ecritures_en_attente, ecart_inexplique_centimes, prepare_par_user_id, prepare_le, empreinte) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
                )
                .bind(id)
                .bind(etab)
                .bind(compte)
                .bind(b.mois)
                .bind(k.solde_releve)
                .bind(k.solde_comptable)
                .bind(k.mvts_attente.0)
                .bind(k.mvts_attente.1 as i32)
                .bind(k.ecritures_attente.0)
                .bind(k.ecritures_attente.1 as i32)
                .bind(k.ecart)
                .bind(actor)
                .bind(maintenant)
                .bind(&emp)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        geste(
            &mut tx,
            etab,
            actor,
            "etat_rapprochement_prepare",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = etat_par_id(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Les états d'un compte, du plus récent au plus ancien.
    pub async fn cg_etats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte: Uuid,
    ) -> Result<Vec<EtatRapprochementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        bancaire(&mut tx, etab, compte, false).await?;
        let v: Vec<EtatBrut> = sqlx::query_as(&format!(
            "SELECT {ETAT_COLS} FROM ent_cg_etat_rapprochement WHERE etablissement_id = $1 AND compte_bancaire_id = $2 ORDER BY mois DESC"
        ))
        .bind(etab)
        .bind(compte)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().map(etat_dto).collect())
    }

    /// Signe l'état d'un mois (`tresorerie.signer`) : une autre personne que le préparateur, écart nul, et les chiffres sont recalculés
    /// au moment de signer (l'état signé est celui que le signataire a sous les yeux).
    pub async fn cg_signer_etat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatRapprochementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieSigner)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = etat_par_id_verrou(&mut tx, etab, etat).await?;
        if e.etat == "signe" {
            return Err(conflit("état déjà signé"));
        }
        if crate::individu::meme_individu(&mut tx, etab, e.prepare_par, actor).await? {
            return Err(refus("qui prépare l'état ne le signe pas"));
        }
        if e.ecart_inexplique_centimes != 0 {
            return Err(conflit("écart inexpliqué : l'état ne se signe pas"));
        }
        let banque = bancaire(&mut tx, etab, e.compte_bancaire_id, false).await?;
        let k = calculer(&mut tx, etab, &banque, dernier_jour(e.mois)).await?;
        if empreinte_etat(e.compte_bancaire_id, e.mois, &k) != e.empreinte {
            return Err(conflit(
                "la situation a changé depuis la préparation : refaire l'état",
            ));
        }
        sqlx::query("UPDATE ent_cg_etat_rapprochement SET etat = 'signe', signe_par_user_id = $3, signe_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(etat)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "etat_rapprochement_signe",
            Some(etat),
            None,
            maintenant,
        )
        .await?;
        let dto = etat_par_id(&mut tx, etab, etat).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    // ───────────────────────── Caisse ─────────────────────────

    /// Crée une caisse rattachée à un compte 53… (`tresorerie.gerer`).
    pub async fn cg_creer_caisse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerCaisseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CaisseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 80 {
            return Err(refus("libellé : 1 à 80 caractères"));
        }
        if !(0..=100_000_000).contains(&b.plafond_centimes) {
            return Err(refus("plafond : de 0 à 1 000 000 €"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let compte: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, numero FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.compte_numero.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (compte_id, numero) = compte.ok_or_else(|| refus("compte inconnu ou inactif"))?;
        if !numero.starts_with("53") {
            return Err(refus("une caisse se rattache à un compte 53"));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_cg_caisse (id, etablissement_id, entite_id, libelle, compte_id, plafond_centimes, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(libelle)
        .bind(compte_id)
        .bind(b.plafond_centimes)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &r {
            if d.code().as_deref() == Some("23505") {
                return Err(conflit("ce compte a déjà une caisse"));
            }
        }
        r.map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "caisse_creee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = caisses(&mut tx, etab, Some(id)).await?.remove(0);
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn cg_caisses_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CaisseDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = caisses(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre une entrée ou une sortie de caisse ; une sortie ne dépasse pas le solde théorique.
    pub async fn cg_operation_caisse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        caisse: Uuid,
        b: &OperationCaisseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<OperationCaisseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        if b.sens != "entree" && b.sens != "sortie" {
            return Err(refus("sens : entree ou sortie"));
        }
        if b.montant_centimes <= 0 || b.montant_centimes > 100_000_000 {
            return Err(refus("montant : de 0,01 € à 1 000 000 €"));
        }
        let libelle = texte_borne(&b.libelle, 200, "libellé")?;
        let piece = b
            .piece_ref
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if piece.is_some_and(|p| p.chars().count() > 120) {
            return Err(refus("pièce : 120 caractères au plus"));
        }
        if b.date_operation > maintenant.date_naive() {
            return Err(refus("opération datée dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: Option<bool> = sqlx::query_scalar(
            "SELECT actif FROM ent_cg_caisse WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(caisse)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if !actif.ok_or_else(|| refus("caisse inconnue"))? {
            return Err(conflit("caisse désactivée"));
        }
        if b.sens == "sortie" && solde_caisse(&mut tx, etab, caisse).await? < b.montant_centimes {
            return Err(conflit("sortie supérieure au solde de la caisse"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_caisse_operation (id, etablissement_id, caisse_id, date_operation, sens, montant_centimes, libelle, piece_ref, \
                                                  cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(caisse)
        .bind(b.date_operation)
        .bind(&b.sens)
        .bind(b.montant_centimes)
        .bind(&libelle)
        .bind(piece)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "caisse_operation",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(OperationCaisseDto {
            id,
            date_operation: b.date_operation,
            sens: b.sens.clone(),
            montant_centimes: b.montant_centimes,
            libelle,
            piece_ref: piece.map(str::to_string),
            annulee: false,
            motif_annulation: None,
        })
    }

    pub async fn cg_operations_caisse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        caisse: Uuid,
    ) -> Result<Vec<OperationCaisseDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Vec<(Uuid, NaiveDate, String, i64, String, Option<String>, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT id, date_operation, sens, montant_centimes, libelle, piece_ref, annule_le, motif_annulation FROM ent_cg_caisse_operation \
              WHERE etablissement_id = $1 AND caisse_id = $2 ORDER BY date_operation DESC, cree_le DESC LIMIT 1000",
        )
        .bind(etab)
        .bind(caisse)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter()
            .map(|o| OperationCaisseDto {
                id: o.0,
                date_operation: o.1,
                sens: o.2,
                montant_centimes: o.3,
                libelle: o.4,
                piece_ref: o.5,
                annulee: o.6.is_some(),
                motif_annulation: o.7,
            })
            .collect())
    }

    /// Annule une opération de caisse (jamais supprimée) ; refusée si elle rendrait le solde négatif.
    pub async fn cg_annuler_operation_caisse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        operation: Uuid,
        b: &MotifTresorerieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let motif = texte_borne(&b.motif, 200, "motif")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o: Option<(Uuid, String, i64, bool, bool)> = sqlx::query_as(
            "SELECT caisse_id, sens, montant_centimes, annule_le IS NOT NULL, libelle = $3 AND COALESCE(piece_ref LIKE $4, false) \
               FROM ent_cg_caisse_operation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(operation)
        .bind(LIBELLE_REGULARISATION)
        .bind(format!("{PIECE_ECART}%"))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (caisse, sens, montant, annulee, regularisation) =
            o.ok_or_else(|| refus("opération inconnue"))?;
        // Elle a son écriture en comptabilité : l'annuler seule ferait diverger le livre de caisse et le compte 53.
        if regularisation {
            return Err(conflit(
                "la régularisation d'un écart ne s'annule pas : recomptez la caisse",
            ));
        }
        sqlx::query(
            "SELECT 1 FROM ent_cg_caisse WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(caisse)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if annulee {
            return Err(conflit("opération déjà annulée"));
        }
        if sens == "entree" && solde_caisse(&mut tx, etab, caisse).await? < montant {
            return Err(conflit(
                "l'annulation rendrait le solde de la caisse négatif",
            ));
        }
        sqlx::query("UPDATE ent_cg_caisse_operation SET annule_le = $3, annule_par_user_id = $4, motif_annulation = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(operation)
            .bind(maintenant)
            .bind(actor)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "caisse_operation_annulee",
            Some(operation),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Consigne un comptage de la caisse : le théorique est calculé par le serveur, un écart exige un motif.
    pub async fn cg_comptage_caisse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        caisse: Uuid,
        b: &ComptageCaisseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ComptageCaisseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        if b.solde_compte_centimes < 0 || b.solde_compte_centimes > 100_000_000 {
            return Err(refus("montant compté hors limites"));
        }
        if b.date_comptage > maintenant.date_naive() {
            return Err(refus("comptage daté dans le futur"));
        }
        let motif = b
            .motif_ecart
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 200) {
            return Err(refus("motif : 200 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM ent_cg_caisse WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(caisse)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("caisse inconnue"))?;
        let theorique = solde_caisse(&mut tx, etab, caisse).await?;
        let ecart = b.solde_compte_centimes - theorique;
        if ecart != 0 && motif.is_none() {
            return Err(refus("un écart de caisse exige un motif"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_caisse_comptage (id, etablissement_id, caisse_id, date_comptage, solde_theorique_centimes, solde_compte_centimes, \
                    ecart_centimes, motif_ecart, fait_par_user_id, fait_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(caisse)
        .bind(b.date_comptage)
        .bind(theorique)
        .bind(b.solde_compte_centimes)
        .bind(ecart)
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
            "caisse_comptage",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ComptageCaisseDto {
            id,
            date_comptage: b.date_comptage,
            solde_theorique_centimes: theorique,
            solde_compte_centimes: b.solde_compte_centimes,
            ecart_centimes: ecart,
            motif_ecart: motif.map(str::to_string),
            fait_par: actor,
            verifie_par: None,
        })
    }

    pub async fn cg_comptages_caisse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        caisse: Uuid,
    ) -> Result<Vec<ComptageCaisseDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = comptages(&mut tx, etab, Some(caisse), None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Vérifie un comptage (`tresorerie.signer`) : une autre personne que celle qui a compté.
    pub async fn cg_verifier_comptage_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        comptage: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ComptageCaisseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieSigner)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou de la caisse : deux vérifications simultanées ne régularisent pas deux fois.
        sqlx::query(
            "SELECT 1 FROM ent_cg_caisse ca WHERE ca.etablissement_id = $1 AND ca.id = (SELECT cm.caisse_id FROM ent_cg_caisse_comptage cm \
              WHERE cm.etablissement_id = $1 AND cm.id = $2) FOR UPDATE",
        )
        .bind(etab)
        .bind(comptage)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let c = comptages(&mut tx, etab, None, Some(comptage))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| refus("comptage inconnu"))?;
        if c.verifie_par.is_some() {
            return Err(conflit("comptage déjà vérifié"));
        }
        if crate::individu::meme_individu(&mut tx, etab, c.fait_par, actor).await? {
            return Err(refus("qui compte ne vérifie pas"));
        }
        sqlx::query("UPDATE ent_cg_caisse_comptage SET verifie_par_user_id = $3, verifie_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(comptage)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // Un écart vérifié est constaté en comptabilité, jamais corrigé en silence (R-CG29) : opération diverse en brouillard
        // (manque : 658 au débit, 53 au crédit ; excédent : 53 au débit, 758 au crédit), à valider par la comptabilité, et
        // régularisation du livre de caisse pour que le théorique rejoigne le compté.
        if c.ecart_centimes != 0 {
            let (caisse, numero, active, depasse): (Uuid, String, bool, bool) = sqlx::query_as(
                "SELECT cm.caisse_id, k.numero, ca.actif, \
                        EXISTS (SELECT 1 FROM ent_cg_caisse_operation o \
                                 WHERE o.etablissement_id = cm.etablissement_id AND o.caisse_id = cm.caisse_id \
                                   AND (o.cree_le > cm.fait_le OR o.annule_le > cm.fait_le) \
                                   AND (o.date_operation <= cm.date_comptage OR (o.libelle = $3 AND o.piece_ref LIKE $4))) \
                   FROM ent_cg_caisse_comptage cm \
                   JOIN ent_cg_caisse ca ON ca.etablissement_id = cm.etablissement_id AND ca.id = cm.caisse_id \
                   JOIN ent_cg_compte k ON k.etablissement_id = ca.etablissement_id AND k.id = ca.compte_id \
                  WHERE cm.etablissement_id = $1 AND cm.id = $2",
            )
            .bind(etab)
            .bind(comptage)
            .bind(LIBELLE_REGULARISATION)
            .bind(format!("{PIECE_ECART}%"))
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !active {
                return Err(conflit("caisse désactivée"));
            }
            // L'écart consigné n'est plus sûr si le livre a changé depuis (opération oubliée saisie après coup, écart d'un autre
            // comptage déjà régularisé) : le constater le compterait deux fois.
            if depasse {
                return Err(conflit(
                    "la caisse a été corrigée depuis ce comptage : recomptez-la",
                ));
            }
            let montant = c.ecart_centimes.abs();
            let manque = c.ecart_centimes < 0;
            let piece = format!("{PIECE_ECART}{}", c.date_comptage.format("%Y%m%d"));
            let motif = c.motif_ecart.clone().unwrap_or_default();
            let libelle = format!(
                "Écart de caisse {} ({})",
                if manque { "en moins" } else { "en plus" },
                motif.chars().take(120).collect::<String>()
            );
            let ligne = |compte: &str, debit: i64, credit: i64| LigneOdBody {
                compte_numero: compte.to_string(),
                section_activite_id: None,
                tiers_id: None,
                libelle: None,
                debit_centimes: debit,
                credit_centimes: credit,
                echeance: None,
            };
            let lignes = if manque {
                vec![ligne("658000", montant, 0), ligne(&numero, 0, montant)]
            } else {
                vec![ligne(&numero, montant, 0), ligne("758000", 0, montant)]
            };
            self.cg_saisir_od_tx(
                &mut tx,
                etab,
                actor,
                &SaisirOdBody {
                    journal_code: None,
                    date_ecriture: c.date_comptage,
                    date_piece: Some(c.date_comptage),
                    piece_ref: Some(piece.clone()),
                    libelle,
                    lignes,
                },
                maintenant,
            )
            .await?;
            sqlx::query(
                "INSERT INTO ent_cg_caisse_operation (id, etablissement_id, caisse_id, date_operation, sens, montant_centimes, libelle, piece_ref, \
                                                      cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(caisse)
            .bind(c.date_comptage)
            .bind(if manque { "sortie" } else { "entree" })
            .bind(montant)
            .bind(LIBELLE_REGULARISATION)
            .bind(&piece)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "caisse_comptage_verifie",
            Some(comptage),
            None,
            maintenant,
        )
        .await?;
        let c = comptages(&mut tx, etab, None, Some(comptage))
            .await?
            .remove(0);
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Clôture une caisse (`tresorerie.gerer`) : solde théorique nul (le solde a été versé en banque par une sortie) et dernier
    /// comptage vérifié par une autre personne. Une caisse close n'accepte plus d'opération ; son historique reste lisible.
    pub async fn cg_cloturer_caisse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        caisse: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actif: bool = sqlx::query_scalar(
            "SELECT actif FROM ent_cg_caisse WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(caisse)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("caisse inconnue"))?;
        if !actif {
            return Err(conflit("caisse déjà close"));
        }
        let solde = solde_caisse(&mut tx, etab, caisse).await?;
        if solde != 0 {
            return Err(conflit("le solde de la caisse n'est pas nul : versez-le en banque (sortie) avant de la clôturer"));
        }
        let dernier = comptages(&mut tx, etab, Some(caisse), None)
            .await?
            .into_iter()
            .next();
        match dernier {
            None => return Err(conflit("aucun comptage : comptez la caisse (et faites vérifier le comptage) avant de la clôturer")),
            Some(c) if c.verifie_par.is_none() => {
                return Err(conflit("le dernier comptage n'est pas vérifié par une autre personne"));
            }
            Some(_) => {}
        }
        sqlx::query(
            "UPDATE ent_cg_caisse SET actif = false WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(caisse)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Action déjà admise par la contrainte du journal des gestes (migration 2973) ; le détail dit la clôture.
        geste(
            &mut tx,
            etab,
            actor,
            "caisse_operation",
            Some(caisse),
            Some("cloture"),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────────────────── Prévisionnel ─────────────────────────

    /// Saisit une prévision (paie agrégée, subvention attendue, impôt, emprunt…).
    pub async fn cg_saisir_prevision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PrevisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PrevisionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        if !["paie", "subvention", "impot", "emprunt", "autre"].contains(&b.nature.as_str()) {
            return Err(refus("nature : paie, subvention, impot, emprunt ou autre"));
        }
        if b.montant_centimes == 0 || b.montant_centimes.abs() > 1_000_000_000_000 {
            return Err(refus("montant : non nul, au plus 10 milliards d'euros"));
        }
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 160 {
            return Err(refus("libellé : 1 à 160 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_prevision WHERE etablissement_id = $1 AND retiree_le IS NULL")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if nb >= 2000 {
            return Err(conflit("2 000 prévisions actives au plus"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_prevision (id, etablissement_id, entite_id, date_prevue, montant_centimes, nature, libelle, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(b.date_prevue)
        .bind(b.montant_centimes)
        .bind(&b.nature)
        .bind(libelle)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "prevision_saisie",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PrevisionDto {
            id,
            date_prevue: b.date_prevue,
            montant_centimes: b.montant_centimes,
            nature: b.nature.clone(),
            libelle: libelle.to_string(),
        })
    }

    pub async fn cg_previsions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PrevisionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Vec<(Uuid, NaiveDate, i64, String, String)> = sqlx::query_as(
            "SELECT id, date_prevue, montant_centimes, nature, libelle FROM ent_cg_prevision \
              WHERE etablissement_id = $1 AND retiree_le IS NULL ORDER BY date_prevue, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter()
            .map(|p| PrevisionDto {
                id: p.0,
                date_prevue: p.1,
                montant_centimes: p.2,
                nature: p.3,
                libelle: p.4,
            })
            .collect())
    }

    pub async fn cg_retirer_prevision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_prevision SET retiree_le = $3, retiree_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("prévision inconnue ou déjà retirée"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "prevision_retiree",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Prévisionnel sur `semaines` semaines (1 à 52) : solde comptable des banques actives à ce jour, échéances clients (411) et
    /// fournisseurs (401) non lettrées (le retard tombe dans la première semaine), prévisions saisies. Une facture de famille suit son
    /// échéancier ; un règlement pas encore lettré, déjà dans le solde de la banque, éteint les plus anciennes échéances de son tiers.
    pub async fn cg_previsionnel_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        semaines: u32,
        maintenant: DateTime<Utc>,
    ) -> Result<PrevisionnelDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::TresorerieLire)
            .await?;
        if !(1..=52).contains(&semaines) {
            return Err(refus("semaines : de 1 à 52"));
        }
        let aujourdhui = maintenant.date_naive();
        let debut = aujourdhui - Duration::days(aujourdhui.weekday().num_days_from_monday() as i64);
        let fin = debut + Duration::days(7 * semaines as i64);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let depart: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(b.solde_depart_centimes), 0)::BIGINT + COALESCE((SELECT sum(l.debit_centimes - l.credit_centimes) \
                 FROM ent_cg_ecriture_ligne l \
                 JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' \
                 JOIN ent_cg_compte_bancaire bb ON bb.etablissement_id = l.etablissement_id AND bb.compte_id = l.compte_id AND bb.actif \
                WHERE l.etablissement_id = $1 AND e.date_ecriture >= bb.date_depart AND e.date_ecriture <= $2 AND e.journal_id NOT IN (SELECT j.id FROM ent_cg_journal j WHERE j.etablissement_id = e.etablissement_id AND j.type = 'a_nouveaux')), 0)::BIGINT \
               FROM ent_cg_compte_bancaire b WHERE b.etablissement_id = $1 AND b.actif",
        )
        .bind(etab)
        .bind(aujourdhui)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<LigneOuverte> = sqlx::query_as(
            "SELECT c.numero, l.tiers_id, l.echeance, (l.debit_centimes - l.credit_centimes)::BIGINT AS montant, \
                    CASE WHEN e.origine_type = 'facture_famille' AND l.debit_centimes > 0 THEN e.origine_id END AS facture_id \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
                    AND (c.numero LIKE '411%' OR c.numero LIKE '401%') \
              WHERE l.etablissement_id = $1 AND l.lettrage_code IS NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_exercice x WHERE x.etablissement_id = e.etablissement_id \
                                   AND x.id = e.exercice_id AND x.etat = 'clos')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let factures: Vec<Uuid> = lignes.iter().filter_map(|l| l.facture_id).collect();
        let tranches: Vec<(Uuid, NaiveDate, i64)> = sqlx::query_as(
            "SELECT facture_id, date_echeance, montant_centimes FROM ent_fac_echeance \
              WHERE etablissement_id = $1 AND facture_id = ANY($2) ORDER BY facture_id, date_echeance, rang",
        )
        .bind(etab)
        .bind(&factures)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut echeanciers: BTreeMap<Uuid, Vec<(NaiveDate, i64)>> = BTreeMap::new();
        for (f, date, montant) in tranches {
            echeanciers.entry(f).or_default().push((date, montant));
        }
        let manuelles: Vec<(NaiveDate, i64)> = sqlx::query_as(
            "SELECT date_prevue, montant_centimes FROM ent_cg_prevision \
              WHERE etablissement_id = $1 AND retiree_le IS NULL AND date_prevue >= $2 AND date_prevue < $3",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut sem: Vec<SemainePrevisionDto> = (0..semaines as i64)
            .map(|i| SemainePrevisionDto {
                debut: debut + Duration::days(7 * i),
                encaissements_clients_centimes: 0,
                decaissements_fournisseurs_centimes: 0,
                manuel_centimes: 0,
                solde_fin_centimes: 0,
            })
            .collect();
        let rang = |d: NaiveDate| (((d - debut).num_days()).max(0) / 7) as usize;
        for (d, client, m) in echeances_attendues(&lignes, &echeanciers) {
            if d >= fin {
                continue;
            }
            let s = &mut sem[rang(d)];
            if client {
                s.encaissements_clients_centimes += m;
            } else {
                s.decaissements_fournisseurs_centimes += m;
            }
        }
        for (d, m) in manuelles {
            sem[rang(d)].manuel_centimes += m;
        }
        let mut solde = depart;
        let mut negative = None;
        for s in &mut sem {
            solde += s.encaissements_clients_centimes
                + s.decaissements_fournisseurs_centimes
                + s.manuel_centimes;
            s.solde_fin_centimes = solde;
            if solde < 0 && negative.is_none() {
                negative = Some(s.debut);
            }
        }
        Ok(PrevisionnelDto {
            solde_depart_centimes: depart,
            semaines: sem,
            premiere_semaine_negative: negative,
        })
    }
}

// ───────────────────────── Aides ─────────────────────────

/// Ligne 411 ou 401 validée et non lettrée ; `montant` = débit − crédit.
#[derive(sqlx::FromRow)]
struct LigneOuverte {
    numero: String,
    tiers_id: Option<Uuid>,
    echeance: Option<NaiveDate>,
    montant: i64,
    facture_id: Option<Uuid>,
}

/// Échéances encore attendues : (date, client ?, montant signé). Par compte et par tiers, les lignes de sens contraire (règlements,
/// avoirs) éteignent les échéances les plus anciennes, celles sans date d'abord ; un avoir daté qui dépasse la dette garde sa date.
fn echeances_attendues(
    lignes: &[LigneOuverte],
    echeanciers: &BTreeMap<Uuid, Vec<(NaiveDate, i64)>>,
) -> Vec<(NaiveDate, bool, i64)> {
    let mut groupes: BTreeMap<(&str, Option<Uuid>), Vec<&LigneOuverte>> = BTreeMap::new();
    for l in lignes {
        groupes
            .entry((l.numero.as_str(), l.tiers_id))
            .or_default()
            .push(l);
    }
    let mut attendues = Vec::new();
    for ((numero, _), lignes) in groupes {
        let client = numero.starts_with("411");
        let signe = if client { 1 } else { -1 };
        let mut dues: Vec<(NaiveDate, i64)> = Vec::new();
        let mut contraires: Vec<(NaiveDate, i64)> = Vec::new();
        let mut sans_date = 0;
        for l in lignes {
            let montant = l.montant * signe;
            let Some(echeance) = l.echeance else {
                sans_date += montant;
                continue;
            };
            if montant < 0 {
                contraires.push((echeance, -montant));
                continue;
            }
            match l.facture_id.and_then(|f| echeanciers.get(&f)) {
                Some(t) if t.iter().map(|x| x.1).sum::<i64>() == montant => dues.extend(t),
                _ => dues.push((echeance, montant)),
            }
        }
        dues.sort_unstable();
        contraires.sort_unstable();
        let mut regle = (-sans_date).max(0);
        let mut contraires = contraires.into_iter().peekable();
        for (date, mut du) in dues {
            let pris = regle.min(du);
            regle -= pris;
            du -= pris;
            while du > 0 {
                let Some((_, reste)) = contraires.peek_mut() else {
                    break;
                };
                let pris = du.min(*reste);
                du -= pris;
                *reste -= pris;
                if *reste == 0 {
                    contraires.next();
                }
            }
            if du > 0 {
                attendues.push((date, client, du * signe));
            }
        }
        attendues.extend(contraires.map(|(date, reste)| (date, client, -reste * signe)));
    }
    attendues
}

async fn comptes(
    c: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<CompteBancaireDto>, EntDbError> {
    type R = (
        Uuid,
        String,
        String,
        String,
        Option<String>,
        NaiveDate,
        i64,
        bool,
        i64,
        i64,
    );
    let v: Vec<R> = sqlx::query_as(
        "SELECT b.id, b.libelle, c.numero, b.iban_masque, b.bic, b.date_depart, b.solde_depart_centimes, b.actif, \
                b.solde_depart_centimes + COALESCE((SELECT sum(l.debit_centimes - l.credit_centimes) FROM ent_cg_ecriture_ligne l \
                    JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' \
                   WHERE l.etablissement_id = b.etablissement_id AND l.compte_id = b.compte_id AND e.date_ecriture >= b.date_depart AND e.journal_id NOT IN (SELECT j.id FROM ent_cg_journal j WHERE j.etablissement_id = e.etablissement_id AND j.type = 'a_nouveaux')), 0)::BIGINT, \
                (SELECT count(*) FROM ent_cg_mouvement_bancaire m WHERE m.etablissement_id = b.etablissement_id \
                    AND m.compte_bancaire_id = b.id AND m.etat = 'a_rapprocher') \
           FROM ent_cg_compte_bancaire b JOIN ent_cg_compte c ON c.etablissement_id = b.etablissement_id AND c.id = b.compte_id \
          WHERE b.etablissement_id = $1 AND ($2::UUID IS NULL OR b.id = $2) ORDER BY b.libelle, b.id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(v.into_iter()
        .map(|r| CompteBancaireDto {
            id: r.0,
            libelle: r.1,
            compte_numero: r.2,
            iban_masque: r.3,
            bic: r.4,
            date_depart: r.5,
            solde_depart_centimes: r.6,
            actif: r.7,
            solde_comptable_centimes: r.8,
            nb_a_rapprocher: r.9,
        })
        .collect())
}

/// Mouvement à rapprocher : (id, compte bancaire, montant, date, libellé, référence).
type MvtARapprocher = (Uuid, Uuid, i64, NaiveDate, String, Option<String>);

async fn mouvement_a_rapprocher(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<MvtARapprocher, EntDbError> {
    let sql = format!(
        "SELECT id, compte_bancaire_id, montant_centimes, date_operation, libelle, reference, etat FROM ent_cg_mouvement_bancaire \
          WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    let m: Option<(Uuid, Uuid, i64, NaiveDate, String, Option<String>, String)> =
        sqlx::query_as(&sql)
            .bind(etab)
            .bind(id)
            .fetch_optional(c)
            .await
            .map_err(db)?;
    let m = m.ok_or_else(|| refus("mouvement inconnu"))?;
    if m.6 != "a_rapprocher" {
        return Err(conflit(
            "ce mouvement est déjà traité (rapproché ou écarté)",
        ));
    }
    Ok((m.0, m.1, m.2, m.3, m.4, m.5))
}

async fn candidats(
    c: &mut PgConnection,
    etab: Uuid,
    b: &Bancaire,
    m: &MvtARapprocher,
) -> Result<Vec<LigneBanqueDto>, EntDbError> {
    let v: Vec<LigneBrute> = sqlx::query_as(&format!(
        "{LIGNES_LIBRES} AND (l.debit_centimes - l.credit_centimes) = $4"
    ))
    .bind(etab)
    .bind(b.1)
    .bind(b.3)
    .bind(m.2)
    .fetch_all(c)
    .await
    .map_err(db)?;
    let mut out: Vec<LigneBanqueDto> = v
        .into_iter()
        .filter_map(|l| {
            score_paire(m.3, &m.4, m.5.as_deref(), l.2, l.3.as_deref(), &l.4)
                .map(|s| ligne_dto(l, s))
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(a.date_ecriture.cmp(&b.date_ecriture))
    });
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
async fn ecrire_rapprochement(
    c: &mut PgConnection,
    etab: Uuid,
    compte: Uuid,
    mouvement: Uuid,
    ligne: Uuid,
    mode: &str,
    score: i16,
    actor: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_rapprochement_bancaire (id, etablissement_id, compte_bancaire_id, mouvement_id, ligne_id, mode, score, rapproche_par_user_id, rapproche_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(compte)
    .bind(mouvement)
    .bind(ligne)
    .bind(mode)
    .bind(score)
    .bind(actor)
    .bind(le)
    .execute(c)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ligne déjà rapprochée"),
        _ => db(e),
    })?;
    Ok(())
}

async fn mouvement_dto(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<MouvementBancaireDto, EntDbError> {
    let m: Option<MvtBrut> = sqlx::query_as(&format!(
        "SELECT {MVT_COLS} FROM ent_cg_mouvement_bancaire WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    m.map(mvt_dto).ok_or_else(|| refus("mouvement inconnu"))
}

/// Les relevés couvrent sans trou la période du point de départ à `fin`.
async fn couverture(
    c: &mut PgConnection,
    etab: Uuid,
    b: &Bancaire,
    fin: NaiveDate,
) -> Result<(), EntDbError> {
    let v: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT date_debut, date_fin FROM ent_cg_releve WHERE etablissement_id = $1 AND compte_bancaire_id = $2 ORDER BY date_debut, date_fin",
    )
    .bind(etab)
    .bind(b.0)
    .fetch_all(c)
    .await
    .map_err(db)?;
    // Premier jour non couvert : les relevés se suivent ou se recouvrent, à partir du point de départ.
    let mut prochain = b.3;
    for (d, f) in v {
        if d > prochain {
            break;
        }
        prochain = prochain.max(f + Duration::days(1));
    }
    if prochain <= fin {
        return Err(conflit(
            "relevés manquants : le mois n'est pas couvert sans trou depuis le point de départ",
        ));
    }
    Ok(())
}

async fn etat_par_id(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<EtatRapprochementDto, EntDbError> {
    etat_lire(c, etab, id, false).await
}

async fn etat_par_id_verrou(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<EtatRapprochementDto, EntDbError> {
    etat_lire(c, etab, id, true).await
}

async fn etat_lire(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<EtatRapprochementDto, EntDbError> {
    let e: Option<EtatBrut> = sqlx::query_as(&format!(
        "SELECT {ETAT_COLS} FROM ent_cg_etat_rapprochement WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    e.map(etat_dto)
        .ok_or_else(|| refus("état de rapprochement inconnu"))
}

async fn caisses(
    c: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<CaisseDto>, EntDbError> {
    let v: Vec<CaisseBrute> = sqlx::query_as(
        "SELECT k.id, k.libelle, c.numero, k.plafond_centimes, k.actif, \
                COALESCE((SELECT sum(CASE o.sens WHEN 'entree' THEN o.montant_centimes ELSE -o.montant_centimes END) \
                            FROM ent_cg_caisse_operation o WHERE o.etablissement_id = k.etablissement_id AND o.caisse_id = k.id \
                             AND o.annule_le IS NULL), 0)::BIGINT \
           FROM ent_cg_caisse k JOIN ent_cg_compte c ON c.etablissement_id = k.etablissement_id AND c.id = k.compte_id \
          WHERE k.etablissement_id = $1 AND ($2::UUID IS NULL OR k.id = $2) ORDER BY k.libelle, k.id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(v.into_iter().map(caisse_dto).collect())
}

async fn comptages(
    c: &mut PgConnection,
    etab: Uuid,
    caisse: Option<Uuid>,
    id: Option<Uuid>,
) -> Result<Vec<ComptageCaisseDto>, EntDbError> {
    type R = (
        Uuid,
        NaiveDate,
        i64,
        i64,
        i64,
        Option<String>,
        Uuid,
        Option<Uuid>,
    );
    let v: Vec<R> = sqlx::query_as(
        "SELECT id, date_comptage, solde_theorique_centimes, solde_compte_centimes, ecart_centimes, motif_ecart, fait_par_user_id, verifie_par_user_id \
           FROM ent_cg_caisse_comptage WHERE etablissement_id = $1 AND ($2::UUID IS NULL OR caisse_id = $2) AND ($3::UUID IS NULL OR id = $3) \
          ORDER BY date_comptage DESC, fait_le DESC LIMIT 500",
    )
    .bind(etab)
    .bind(caisse)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(v.into_iter()
        .map(|r| ComptageCaisseDto {
            id: r.0,
            date_comptage: r.1,
            solde_theorique_centimes: r.2,
            solde_compte_centimes: r.3,
            ecart_centimes: r.4,
            motif_ecart: r.5,
            fait_par: r.6,
            verifie_par: r.7,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(mois: u32, jour: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, mois, jour).unwrap()
    }

    fn ligne(numero: &str, tiers: Uuid, echeance: Option<NaiveDate>, montant: i64) -> LigneOuverte {
        LigneOuverte {
            numero: numero.into(),
            tiers_id: Some(tiers),
            echeance,
            montant,
            facture_id: None,
        }
    }

    #[test]
    fn facture_suit_son_echeancier_et_le_reglement_eteint_les_premieres() {
        let (famille, autre, facture) =
            (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let mut f = ligne("411000", famille, Some(j(1, 5)), 300);
        f.facture_id = Some(facture);
        let echeanciers = BTreeMap::from([(
            facture,
            vec![(j(1, 5), 100), (j(2, 5), 100), (j(3, 5), 100)],
        )]);
        // 150 réglés, pas encore lettrés ; l'autre famille n'en profite pas.
        let lignes = [
            f,
            ligne("411000", famille, None, -150),
            ligne("411000", autre, Some(j(1, 9)), 40),
        ];
        let mut a = echeances_attendues(&lignes, &echeanciers);
        a.sort_unstable();
        assert_eq!(
            a,
            vec![
                (j(1, 9), true, 40),
                (j(2, 5), true, 50),
                (j(3, 5), true, 100)
            ]
        );
    }

    #[test]
    fn reglement_annule_et_avoir_plus_grand_que_la_dette() {
        let t = Uuid::from_u128(1);
        let vide = BTreeMap::new();
        // Règlement puis son annulation : la facture reste due en entier.
        let lignes = [
            ligne("411000", t, Some(j(1, 5)), 100),
            ligne("411000", t, None, -100),
            ligne("411000", t, None, 100),
        ];
        assert_eq!(
            echeances_attendues(&lignes, &vide),
            vec![(j(1, 5), true, 100)]
        );
        // Fournisseur : l'avoir de 70 éteint la facture de 50 ; il reste 20 à recevoir, à la date de l'avoir.
        let lignes = [
            ligne("401000", t, Some(j(1, 5)), -50),
            ligne("401000", t, Some(j(2, 5)), 70),
        ];
        assert_eq!(
            echeances_attendues(&lignes, &vide),
            vec![(j(2, 5), false, 20)]
        );
        // Payée d'avance : plus rien d'attendu.
        let lignes = [
            ligne("401000", t, Some(j(1, 5)), -50),
            ligne("401000", t, None, 80),
        ];
        assert!(echeances_attendues(&lignes, &vide).is_empty());
    }
}
