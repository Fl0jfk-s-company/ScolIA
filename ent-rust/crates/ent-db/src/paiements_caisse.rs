//! Paiements, lot P1a : caisses (`25_PAIEMENTS.md` §8, §15.5 ; PAY-158, PAY-159, PAY-161, PAY-166 ; CF-61, CF-62 ;
//! R-P18 ; migration 5500).
//!
//! | Commande / lecture                          | Effet                                                                       |
//! |---------------------------------------------|-----------------------------------------------------------------------------|
//! | `creer_caisse_for_actor`, `caisses_for_actor` | une caisse par lieu ; liste avec solde théorique de la session ouverte    |
//! | `archiver_caisse_for_actor`                 | une caisse sans session ouverte s'archive (jamais supprimée)                |
//! | `ouvrir_caisse_for_actor` (PAY-159)         | session ouverte ; le fond est le comptage de la clôture précédente          |
//! | `mouvement_caisse_for_actor`                | encaissement d'un règlement en espèces, apport, retrait, remise en banque (PAY-161) |
//! | `contre_passer_mouvement_for_actor`         | correction motivée ; jamais de modification ni de suppression              |
//! | `cloturer_session_for_actor` (PAY-159)      | comptage par coupures, écart motivé, second comptage au-delà de 500 € (S-170) |
//! | `journal_caisse_for_actor` (PAY-166)        | mouvements d'une session                                                    |
//!
//! Droits : `facturation.gerer` pour écrire, `facturation.lire` pour lire (les droits `paiements.*` du catalogue D-017
//! viendront avec le lot de droits ; ce module n'invente pas d'action).
//!
//! Garanties : **espèces ≤ 1 000 € par paiement et par foyer et par jour** (R-P18, D. 112-3, fractionnement
//! artificiel interdit : le cumul du jour compte) ; un règlement n'entre en caisse qu'**une fois**, et seulement s'il
//! est en espèces, de même montant ; une caisse ne sort jamais plus qu'elle ne contient ; la clôture fige le
//! théorique, le compté et l'écart ; aucun montant dans les événements.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::paiements_caisse::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{conflit, db, introuvable, invalide, publier_finance};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

/// Plafond d'un paiement en espèces (R-P18) : 1 000 €.
pub const PLAFOND_ESPECES_CENTIMES: i64 = 100_000;
/// Au-delà, la clôture exige un second comptage (S-170, défaut 500 €).
pub const SEUIL_DOUBLE_COMPTAGE_CENTIMES: i64 = 50_000;
const COUPURES: [i32; 15] = [
    1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000, 50000,
];

/// Vrai si un paiement en espèces de ce montant, ajouté à ce que le foyer a déjà versé en espèces le même jour, reste
/// dans le plafond (R-P18).
pub fn especes_dans_le_plafond(deja_verse_centimes: i64, montant_centimes: i64) -> bool {
    montant_centimes > 0
        && deja_verse_centimes >= 0
        && deja_verse_centimes + montant_centimes <= PLAFOND_ESPECES_CENTIMES
}

pub(crate) const HORS_PLAFOND_ESPECES: &str =
    "Espèces : 1 000 € au plus par foyer et par jour (D. 112-3) ; autre moyen de paiement.";

/// Ce que le foyer a déjà versé en espèces ce jour-là : règlements **et** recharges de porte-monnaie, sans ce qui a été annulé.
/// Seul cumul du plafond (R-P18) ; à appeler sous le verrou du foyer.
pub(crate) async fn especes_du_jour(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    jour: chrono::NaiveDate,
) -> Result<i64, EntDbError> {
    let (deja,): (i64,) = sqlx::query_as(
        "SELECT (COALESCE((SELECT sum(r.montant_centimes) FROM ent_fin_reglement r
                WHERE r.etablissement_id = $1 AND r.foyer_id = $2 AND r.moyen = 'especes' AND r.recu_le = $3
                  AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)), 0)
              + COALESCE((SELECT sum(m.montant_centimes) FROM ent_fin_porte_monnaie_mouvement m
                  JOIN ent_fin_porte_monnaie p ON p.etablissement_id = m.etablissement_id AND p.id = m.porte_monnaie_id
                WHERE m.etablissement_id = $1 AND p.foyer_id = $2 AND m.nature = 'recharge' AND m.moyen = 'especes' AND m.jour = $3
                  AND NOT EXISTS (SELECT 1 FROM ent_fin_porte_monnaie_mouvement c WHERE c.etablissement_id = m.etablissement_id AND c.contre_passe_id = m.id)), 0))::bigint",
    )
    .bind(etab)
    .bind(foyer)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(deja)
}

/// Espèces **saisies aujourd'hui** pour le foyer, quelle que soit la date de réception déclarée : règlements et recharges de
/// porte-monnaie, sans ce qui a été annulé. Le plafond du jour (R-P18) porte aussi sur ce total : sans lui, un gros versement se
/// répartirait sur plusieurs dates passées déclarées. À appeler sous le verrou du foyer.
pub(crate) async fn especes_saisies_aujourd_hui(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<i64, EntDbError> {
    let (deja,): (i64,) = sqlx::query_as(
        "SELECT (COALESCE((SELECT sum(r.montant_centimes) FROM ent_fin_reglement r
                WHERE r.etablissement_id = $1 AND r.foyer_id = $2 AND r.moyen = 'especes'
                  AND (r.created_at AT TIME ZONE 'Europe/Paris')::date = $3
                  AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)), 0)
              + COALESCE((SELECT sum(m.montant_centimes) FROM ent_fin_porte_monnaie_mouvement m
                  JOIN ent_fin_porte_monnaie p ON p.etablissement_id = m.etablissement_id AND p.id = m.porte_monnaie_id
                WHERE m.etablissement_id = $1 AND p.foyer_id = $2 AND m.nature = 'recharge' AND m.moyen = 'especes'
                  AND (m.cree_le AT TIME ZONE 'Europe/Paris')::date = $3
                  AND NOT EXISTS (SELECT 1 FROM ent_fin_porte_monnaie_mouvement c WHERE c.etablissement_id = m.etablissement_id AND c.contre_passe_id = m.id)), 0))::bigint",
    )
    .bind(etab)
    .bind(foyer)
    .bind(crate::finances::aujourd_hui())
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(deja)
}

/// Total d'un comptage ; `None` si une coupure est inconnue, doublonnée ou une quantité négative.
fn total_comptage(l: &[LigneComptage]) -> Option<i64> {
    let mut vues = std::collections::BTreeSet::new();
    let mut total: i64 = 0;
    for x in l {
        if !COUPURES.contains(&x.coupure_centimes)
            || x.quantite < 0
            || !vues.insert(x.coupure_centimes)
        {
            return None;
        }
        total =
            total.checked_add(i64::from(x.coupure_centimes).checked_mul(i64::from(x.quantite))?)?;
    }
    Some(total)
}

fn texte(
    v: &Option<String>,
    min: usize,
    max: usize,
    err: &'static str,
) -> Result<Option<String>, EntDbError> {
    match v.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) if (min..=max).contains(&t.chars().count()) => Ok(Some(t.to_string())),
        Some(_) => Err(invalide(err)),
    }
}

#[derive(sqlx::FromRow)]
struct LigneSession {
    id: Uuid,
    caisse_id: Uuid,
    statut: String,
    fond_ouverture_centimes: i64,
    ouverte_le: DateTime<Utc>,
    close_le: Option<DateTime<Utc>>,
    theorique_centimes: Option<i64>,
    compte_centimes: Option<i64>,
    ecart_centimes: Option<i64>,
    motif_ecart: Option<String>,
    double_comptage: Option<bool>,
}

async fn solde_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
    fond: i64,
) -> Result<i64, EntDbError> {
    let (s,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fin_caisse_mouvement
          WHERE etablissement_id = $1 AND session_id = $2",
    )
    .bind(etab)
    .bind(session)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(fond + s)
}

async fn session_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<LigneSession, EntDbError> {
    let sql = format!(
        "SELECT id, caisse_id, statut, fond_ouverture_centimes, ouverte_le, close_le, theorique_centimes,
                compte_centimes, ecart_centimes, motif_ecart, double_comptage
           FROM ent_fin_caisse_session WHERE etablissement_id = $1 AND id = $2 {}",
        if verrou { "FOR UPDATE" } else { "" }
    );
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn session_dto_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneSession,
) -> Result<SessionDto, EntDbError> {
    let solde = match l.theorique_centimes {
        Some(t) => t,
        None => solde_tx(&mut *conn, etab, l.id, l.fond_ouverture_centimes).await?,
    };
    Ok(SessionDto {
        id: l.id,
        caisse_id: l.caisse_id,
        statut: l.statut,
        fond_ouverture_centimes: l.fond_ouverture_centimes,
        ouverte_le: l.ouverte_le,
        close_le: l.close_le,
        solde_theorique_centimes: solde,
        compte_centimes: l.compte_centimes,
        ecart_centimes: l.ecart_centimes,
        motif_ecart: l.motif_ecart,
        double_comptage: l.double_comptage,
    })
}

#[derive(sqlx::FromRow)]
struct LigneMouvement {
    id: Uuid,
    session_id: Uuid,
    nature: String,
    montant_centimes: i64,
    reglement_id: Option<Uuid>,
    contre_passe_id: Option<Uuid>,
    reference: Option<String>,
    motif: Option<String>,
    cree_le: DateTime<Utc>,
}

impl From<LigneMouvement> for MouvementDto {
    fn from(l: LigneMouvement) -> Self {
        Self {
            id: l.id,
            session_id: l.session_id,
            nature: l.nature,
            montant_centimes: l.montant_centimes,
            reglement_id: l.reglement_id,
            contre_passe_id: l.contre_passe_id,
            reference: l.reference,
            motif: l.motif,
            cree_le: l.cree_le,
        }
    }
}

const SELECT_MOUVEMENT: &str =
    "SELECT id, session_id, nature, montant_centimes, reglement_id, contre_passe_id,
        reference, motif, cree_le FROM ent_fin_caisse_mouvement";

async fn caisse_verrou_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(String,), EntDbError> {
    sqlx::query_as(
        "SELECT etat FROM ent_fin_caisse WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    pub async fn creer_caisse_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerCaisseBody,
    ) -> Result<CaisseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let libelle = texte(
            &Some(b.libelle.clone()),
            1,
            80,
            "Libellé de 1 à 80 caractères.",
        )?
        .ok_or_else(|| invalide("Libellé de 1 à 80 caractères."))?;
        let lieu = texte(&b.lieu, 1, 80, "Lieu de 1 à 80 caractères.")?;
        let nature = b.nature.clone().unwrap_or_else(|| "permanente".into());
        if !["permanente", "temporaire"].contains(&nature.as_str()) {
            return Err(invalide("Nature : permanente ou temporaire."));
        }
        let mut tx = self.fin_tx(etab).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_caisse (id, etablissement_id, libelle, lieu, nature, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(&libelle)
        .bind(&lieu)
        .bind(&nature)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("Une caisse active porte déjà ce libellé.")
            } else {
                db(e)
            }
        })?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "caisse.creer",
                "caisse",
            )
            .objet(id),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(CaisseDto {
            id,
            libelle,
            lieu,
            nature,
            etat: "active".into(),
            session_ouverte_id: None,
            solde_theorique_centimes: None,
        })
    }

    pub async fn caisses_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CaisseDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<(Uuid, String, Option<String>, String, String, Option<Uuid>, Option<i64>)> = sqlx::query_as(
            "SELECT c.id, c.libelle, c.lieu, c.nature, c.etat, s.id, s.fond_ouverture_centimes
               FROM ent_fin_caisse c
               LEFT JOIN ent_fin_caisse_session s
                 ON s.etablissement_id = c.etablissement_id AND s.caisse_id = c.id AND s.statut = 'ouverte'
              WHERE c.etablissement_id = $1 ORDER BY c.etat, lower(c.libelle), c.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id, libelle, lieu, nature, etat, session, fond) in lignes {
            let solde = match (session, fond) {
                (Some(s), Some(f)) => Some(solde_tx(&mut tx, etab, s, f).await?),
                _ => None,
            };
            out.push(CaisseDto {
                id,
                libelle,
                lieu,
                nature,
                etat,
                session_ouverte_id: session,
                solde_theorique_centimes: solde,
            });
        }
        Ok(out)
    }

    /// Une caisse sans session ouverte s'archive (le garde SQL refuse sinon).
    pub async fn archiver_caisse_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (etat,) = caisse_verrou_tx(&mut tx, etab, id).await?;
        if etat != "active" {
            return Err(conflit("Cette caisse est déjà archivée."));
        }
        let (ouverte,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_caisse_session WHERE etablissement_id = $1 AND caisse_id = $2 AND statut = 'ouverte')",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte {
            return Err(conflit(
                "Une session est ouverte : la clôturer avant d'archiver la caisse.",
            ));
        }
        sqlx::query("UPDATE ent_fin_caisse SET etat = 'archivee', archivee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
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
                "caisse.archiver",
                "caisse",
            )
            .objet(id),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PAY-159 — ouvre une session ; le fond est le comptage de la clôture précédente (0 la première fois).
    pub async fn ouvrir_caisse_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        caisse: Uuid,
    ) -> Result<SessionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (etat,) = caisse_verrou_tx(&mut tx, etab, caisse).await?;
        if etat != "active" {
            return Err(conflit("Cette caisse est archivée."));
        }
        let fond: Option<(i64,)> = sqlx::query_as(
            "SELECT compte_centimes FROM ent_fin_caisse_session
              WHERE etablissement_id = $1 AND caisse_id = $2 AND statut = 'close' ORDER BY close_le DESC, id LIMIT 1",
        )
        .bind(etab)
        .bind(caisse)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let fond = fond.map_or(0, |(f,)| f);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_caisse_session (id, etablissement_id, caisse_id, fond_ouverture_centimes, ouverte_par)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(etab)
        .bind(caisse)
        .bind(fond)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("Une session est déjà ouverte sur cette caisse.")
            } else {
                db(e)
            }
        })?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_CAISSE_OUVERTE,
            AggregateKind::Bank,
            caisse,
            None,
            json!({ "caisse_id": caisse, "session_id": id }),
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
                "caisse.ouvrir",
                "caisse_session",
            )
            .objet(id)
            .montant(fond),
        )
        .await?;
        let l = session_tx(&mut tx, etab, id, false).await?;
        let dto = session_dto_tx(&mut tx, etab, l).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn session_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SessionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l = session_tx(&mut tx, etab, id, false).await?;
        session_dto_tx(&mut tx, etab, l).await
    }

    /// PAY-166 — journal d'une session de caisse, dans l'ordre.
    pub async fn journal_caisse_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<MouvementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        session_tx(&mut tx, etab, session, false).await?;
        let l: Vec<LigneMouvement> = sqlx::query_as(&format!(
            "{SELECT_MOUVEMENT} WHERE etablissement_id = $1 AND session_id = $2 ORDER BY cree_le, id"
        ))
        .bind(etab)
        .bind(session)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// Mouvement de caisse dans la session ouverte de la caisse.
    pub async fn mouvement_caisse_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        caisse: Uuid,
        b: &MouvementBody,
    ) -> Result<MouvementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = texte(&b.motif, 3, 300, "Motif de 3 à 300 caractères.")?;
        let reference = texte(&b.reference, 1, 40, "Référence de 1 à 40 caractères.")?;
        let mut tx = self.fin_tx(etab).await?;
        caisse_verrou_tx(&mut tx, etab, caisse).await?;
        let session: Option<(Uuid, i64)> = sqlx::query_as(
            "SELECT id, fond_ouverture_centimes FROM ent_fin_caisse_session
              WHERE etablissement_id = $1 AND caisse_id = $2 AND statut = 'ouverte' FOR UPDATE",
        )
        .bind(etab)
        .bind(caisse)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((session, fond)) = session else {
            return Err(conflit("Aucune session ouverte sur cette caisse."));
        };
        if b.recharge_id.is_some() && (b.nature != "encaissement" || b.reglement_id.is_some()) {
            return Err(invalide("Une recharge s'encaisse seule."));
        }
        let (signe, montant, reglement) = match b.nature.as_str() {
            "encaissement" if b.recharge_id.is_some() => {
                let r: Option<(String, Option<String>, i64, bool)> = sqlx::query_as(
                    "SELECT m.nature, m.moyen, m.montant_centimes,
                            EXISTS (SELECT 1 FROM ent_fin_porte_monnaie_mouvement c WHERE c.etablissement_id = m.etablissement_id AND c.contre_passe_id = m.id)
                       FROM ent_fin_porte_monnaie_mouvement m WHERE m.etablissement_id = $1 AND m.id = $2",
                )
                .bind(etab)
                .bind(b.recharge_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (nature, moyen, montant, annulee) = r.ok_or_else(introuvable)?;
                if nature != "recharge" || moyen.as_deref() != Some("especes") {
                    return Err(invalide("Seule une recharge en espèces entre en caisse."));
                }
                if annulee {
                    return Err(conflit(
                        "Cette recharge est annulée : elle n'entre pas en caisse.",
                    ));
                }
                if b.montant_centimes.is_some_and(|m| m != montant) {
                    return Err(invalide(
                        "Le montant d'un encaissement est celui de la recharge.",
                    ));
                }
                (1, montant, None)
            }
            "encaissement" => {
                let rid = b
                    .reglement_id
                    .ok_or_else(|| invalide("Un encaissement porte sur un règlement."))?;
                let r: Option<(String, i64, chrono::NaiveDate, Uuid)> = sqlx::query_as(
                    "SELECT moyen, montant_centimes, recu_le, foyer_id FROM ent_fin_reglement
                      WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
                )
                .bind(etab)
                .bind(rid)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (moyen, montant, _recu, _foyer) = r.ok_or_else(introuvable)?;
                // Un règlement contre-passé en caisse n'y revient pas : corriger = nouveau règlement (P1 suite).
                if moyen != "especes" {
                    return Err(invalide("Seul un règlement en espèces entre en caisse."));
                }
                let (annule,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_fin_reglement_annulation WHERE etablissement_id = $1 AND reglement_id = $2",
                )
                .bind(etab)
                .bind(rid)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if annule > 0 {
                    return Err(conflit(
                        "Ce règlement est annulé : il n'entre pas en caisse.",
                    ));
                }
                if b.montant_centimes.is_some_and(|m| m != montant) {
                    return Err(invalide(
                        "Le montant d'un encaissement est celui du règlement.",
                    ));
                }
                if montant > PLAFOND_ESPECES_CENTIMES {
                    return Err(invalide(
                        "Espèces : 1 000 € au plus par paiement (D. 112-3).",
                    ));
                }
                (1, montant, Some(rid))
            }
            "apport" | "retrait" | "remise_banque" => {
                let m = b
                    .montant_centimes
                    .ok_or_else(|| invalide("Montant requis."))?;
                if !(1..=100_000_000).contains(&m) {
                    return Err(invalide("Montant entre 0,01 € et 1 000 000 €."));
                }
                if b.reglement_id.is_some() {
                    return Err(invalide("Seul un encaissement porte sur un règlement."));
                }
                if b.nature == "apport" {
                    (1, m, None)
                } else {
                    (-1, m, None)
                }
            }
            _ => {
                return Err(invalide(
                    "Nature : encaissement, apport, retrait ou remise_banque.",
                ))
            }
        };
        match b.nature.as_str() {
            "apport" | "retrait" if motif.is_none() => {
                return Err(invalide("Un motif est requis."))
            }
            "remise_banque" if reference.is_none() => {
                return Err(invalide("Le numéro du bordereau est requis."))
            }
            _ => {}
        }
        if signe < 0 && solde_tx(&mut tx, etab, session, fond).await? < montant {
            return Err(conflit("La caisse ne contient pas cette somme."));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_caisse_mouvement (id, etablissement_id, session_id, nature, montant_centimes,
                    reglement_id, reference, motif, cree_par, recharge_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(session)
        .bind(&b.nature)
        .bind(signe * montant)
        .bind(reglement)
        .bind(&reference)
        .bind(&motif)
        .bind(actor)
        .bind(b.recharge_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("Cet encaissement est déjà entré en caisse.")
            } else {
                db(e)
            }
        })?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_MOUVEMENT_CAISSE,
            AggregateKind::Bank,
            caisse,
            None,
            json!({ "caisse_id": caisse, "session_id": session, "mouvement_id": id, "nature": b.nature }),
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
                "caisse.mouvement",
                "caisse_mouvement",
            )
            .objet(id)
            .montant(signe * montant)
            .detail(&b.nature),
        )
        .await?;
        let l: LigneMouvement = sqlx::query_as(&format!(
            "{SELECT_MOUVEMENT} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Recharges de porte-monnaie en espèces pas encore entrées en caisse (les annulées exclues).
    pub async fn recharges_a_entrer_en_caisse_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RechargeAEntrerDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<(Uuid, String, i64, chrono::NaiveDate)> = sqlx::query_as(
            "SELECT m.id, e.prenom || ' ' || e.nom, m.montant_centimes, m.jour FROM ent_fin_porte_monnaie_mouvement m
               JOIN ent_fin_porte_monnaie p ON p.etablissement_id = m.etablissement_id AND p.id = m.porte_monnaie_id
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE m.etablissement_id = $1 AND m.nature = 'recharge' AND m.moyen = 'especes'
                AND NOT EXISTS (SELECT 1 FROM ent_fin_porte_monnaie_mouvement c WHERE c.etablissement_id = m.etablissement_id AND c.contre_passe_id = m.id)
                AND NOT EXISTS (SELECT 1 FROM ent_fin_caisse_mouvement c WHERE c.etablissement_id = m.etablissement_id
                                 AND c.recharge_id = m.id AND c.nature = 'encaissement')
              ORDER BY m.jour DESC, m.id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, eleve, montant_centimes, jour)| RechargeAEntrerDto {
                id,
                eleve,
                montant_centimes,
                jour,
            })
            .collect())
    }

    /// Corrige un mouvement par un mouvement opposé motivé, dans la session ouverte qui le porte.
    pub async fn contre_passer_mouvement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mouvement: Uuid,
        b: &ContrePasserBody,
    ) -> Result<MouvementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = texte(
            &Some(b.motif.clone()),
            3,
            300,
            "Motif de 3 à 300 caractères.",
        )?
        .ok_or_else(|| invalide("Un motif est requis."))?;
        let mut tx = self.fin_tx(etab).await?;
        let o: LigneMouvement = sqlx::query_as(&format!(
            "{SELECT_MOUVEMENT} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(mouvement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if o.nature == "contre_passation" {
            return Err(invalide("Une contre-passation ne se contre-passe pas."));
        }
        let s = session_tx(&mut tx, etab, o.session_id, true).await?;
        if s.statut != "ouverte" {
            return Err(conflit(
                "La session est close : le mouvement ne se corrige plus ici.",
            ));
        }
        // Le solde ne doit jamais devenir négatif : annuler un apport ou un encaissement retire de l'argent.
        if -o.montant_centimes < 0
            && solde_tx(&mut tx, etab, s.id, s.fond_ouverture_centimes).await?
                + (-o.montant_centimes)
                < 0
        {
            return Err(conflit("La caisse ne contient plus cette somme."));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_caisse_mouvement (id, etablissement_id, session_id, nature, montant_centimes,
                    contre_passe_id, motif, cree_par)
             VALUES ($1, $2, $3, 'contre_passation', $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.id)
        .bind(-o.montant_centimes)
        .bind(mouvement)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("Ce mouvement est déjà contre-passé.")
            } else {
                db(e)
            }
        })?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_MOUVEMENT_CAISSE,
            AggregateKind::Bank,
            s.caisse_id,
            None,
            json!({ "caisse_id": s.caisse_id, "session_id": s.id, "mouvement_id": id, "nature": "contre_passation" }),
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
                "caisse.contre_passer",
                "caisse_mouvement",
            )
            .objet(id)
            .montant(-o.montant_centimes)
            .motif(&motif),
        )
        .await?;
        let l: LigneMouvement = sqlx::query_as(&format!(
            "{SELECT_MOUVEMENT} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// PAY-159 — clôture : comptage par coupures, écart motivé, second comptage au-delà du seuil (S-170).
    pub async fn cloturer_session_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        session: Uuid,
        b: &CloturerBody,
    ) -> Result<SessionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let compte = total_comptage(&b.comptage).ok_or_else(|| {
            invalide("Comptage invalide : coupure inconnue, doublon ou quantité négative.")
        })?;
        let second = match &b.second_comptage {
            Some(l) => {
                Some(total_comptage(l).ok_or_else(|| invalide("Second comptage invalide."))?)
            }
            None => None,
        };
        let motif = texte(
            &b.motif_ecart,
            3,
            300,
            "Motif de l'écart de 3 à 300 caractères.",
        )?;
        let mut tx = self.fin_tx(etab).await?;
        let s = session_tx(&mut tx, etab, session, true).await?;
        if s.statut != "ouverte" {
            return Err(conflit("Cette session est déjà close."));
        }
        let theorique = solde_tx(&mut tx, etab, s.id, s.fond_ouverture_centimes).await?;
        let double =
            theorique > SEUIL_DOUBLE_COMPTAGE_CENTIMES || compte > SEUIL_DOUBLE_COMPTAGE_CENTIMES;
        if double {
            match second {
                None => return Err(invalide("Au-delà de 500 €, un second comptage est exigé.")),
                Some(t) if t != compte => {
                    return Err(conflit("Les deux comptages diffèrent : recompter."))
                }
                Some(_) => {}
            }
        }
        let ecart = compte - theorique;
        if ecart != 0 && motif.is_none() {
            return Err(invalide(
                "Le comptage diffère du solde théorique : un motif est exigé.",
            ));
        }
        let comptages = [
            (1_i16, Some(&b.comptage)),
            (
                2_i16,
                if double {
                    b.second_comptage.as_ref()
                } else {
                    None
                },
            ),
        ];
        for (rang, lignes) in comptages {
            for l in lignes.into_iter().flatten().filter(|l| l.quantite > 0) {
                sqlx::query(
                    "INSERT INTO ent_fin_caisse_comptage (id, etablissement_id, session_id, comptage, coupure_centimes, quantite)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(s.id)
                .bind(rang)
                .bind(l.coupure_centimes)
                .bind(l.quantite)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        sqlx::query(
            "UPDATE ent_fin_caisse_session SET statut = 'close', close_par = $3, close_le = now(), theorique_centimes = $4,
                    compte_centimes = $5, ecart_centimes = $6, motif_ecart = $7, double_comptage = $8
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.id)
        .bind(actor)
        .bind(theorique)
        .bind(compte)
        .bind(ecart)
        .bind(&motif)
        .bind(double)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_CAISSE_CLOSE,
            AggregateKind::Bank,
            s.caisse_id,
            None,
            json!({ "caisse_id": s.caisse_id, "session_id": s.id, "ecart_non_nul": ecart != 0, "double_comptage": double }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let mut acte = Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Finances,
            "caisse.cloturer",
            "caisse_session",
        )
        .objet(s.id)
        .montant(ecart);
        if let Some(m) = &motif {
            acte = acte.motif(m);
        }
        journaliser_tx(&mut tx, &acte).await?;
        let l = session_tx(&mut tx, etab, s.id, false).await?;
        let dto = session_dto_tx(&mut tx, etab, l).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plafond_especes_compte_le_cumul_du_jour() {
        assert!(especes_dans_le_plafond(0, 100_000));
        assert!(!especes_dans_le_plafond(0, 100_001));
        assert!(
            !especes_dans_le_plafond(60_000, 40_001),
            "fractionnement artificiel"
        );
        assert!(especes_dans_le_plafond(60_000, 40_000));
        assert!(!especes_dans_le_plafond(0, 0));
    }

    #[test]
    fn comptage_refuse_coupure_inconnue_doublon_et_negatif() {
        let l = |c, q| LigneComptage {
            coupure_centimes: c,
            quantite: q,
        };
        assert_eq!(
            total_comptage(&[l(500, 3), l(100, 2), l(2, 5)]),
            Some(1500 + 200 + 10)
        );
        assert_eq!(total_comptage(&[]), Some(0));
        assert_eq!(total_comptage(&[l(300, 1)]), None);
        assert_eq!(total_comptage(&[l(500, 1), l(500, 1)]), None);
        assert_eq!(total_comptage(&[l(500, -1)]), None);
    }
}
