//! Paiements, lot P13 : procédures de surendettement (`25_PAIEMENTS.md` PAY-213 à PAY-215, R-P25 ; C. consom. L. 722-2 et
//! L. 722-5 ; migration 5514).
//!
//! | Commande / lecture                      | Qui          | Effet                                                                                   |
//! |-----------------------------------------|--------------|-----------------------------------------------------------------------------------------|
//! | `declarer_surendettement_for_actor`     | comptabilité | procédure à la date de recevabilité ; **état de créance figé** ; relances gelées        |
//! | `poser_bodacc_for_actor`                | comptabilité | date de publication au BODACC (une fois) : délai de deux mois                           |
//! | `decider_surendettement_for_actor`      | direction    | plan, mesures imposées, effacement (perte sans reprise), rétablissement                 |
//! | `surendettements_for_actor`             | lecture      | procédures, avec les dates limites (30 jours après la recevabilité, 2 mois après le BODACC) |
//!
//! Garanties : **aucun prélèvement** d'une échéance antérieure ou égale à la recevabilité (le lot l'écarte, voir
//! `paiements_lots.rs`), les échéances postérieures restent prélevables ; aucune relance (fonction SQL
//! `ent_pay_relances_suspendues`) ; l'effacement n'est qu'enregistré (la perte passe par le socle 48), jamais une reprise ; une
//! seule procédure en cours par foyer ; rien ne se supprime. Rien n'est envoyé : les dates limites sont des **rappels** pour la
//! personne qui déclare la créance. La pièce de la commission reste au socle 7 (accès restreint), jamais ici.

use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paiements_surendettement::*;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, echeances_couvertes, introuvable, invalide, prochain_numero,
    verrou_foyer, FactureRow, SELECT_FACTURE,
};
use crate::paiements_creancier::{evt, motif_valide, nom_foyer};
use crate::service::{EntDbError, PgEnt};

pub const EVT_SURENDETTEMENT: &str = "paiements.surendettement";
const PLAFOND_PERTE: i64 = 10_000_000_000;

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    numero: i64,
    foyer_id: Uuid,
    foyer: Option<String>,
    commission: String,
    date_recevabilite: NaiveDate,
    date_bodacc: Option<NaiveDate>,
    statut: String,
    creance_centimes: i64,
    nb_pieces: i32,
    perte_centimes: Option<i64>,
    decision_motif: Option<String>,
    ouvert_le: DateTime<Utc>,
    decision_le: Option<DateTime<Utc>>,
}

const SELECT: &str = "SELECT u.id, u.numero, u.foyer_id, fo.libelle AS foyer, u.commission, u.date_recevabilite, u.date_bodacc, u.statut,
        u.creance_centimes, u.nb_pieces, u.perte_centimes, u.decision_motif, u.ouvert_le, u.decision_le
   FROM ent_pay_surendettement u LEFT JOIN ent_foyer fo ON fo.id = u.foyer_id AND fo.etablissement_id = u.etablissement_id";

/// Dates limites tant que la procédure est en cours (`ouvert`, `plan` ou `mesures`).
pub(crate) fn limites(
    statut: &str,
    recevabilite: NaiveDate,
    bodacc: Option<NaiveDate>,
) -> (Option<NaiveDate>, Option<NaiveDate>) {
    if !matches!(statut, "ouvert" | "plan" | "mesures") {
        return (None, None);
    }
    (
        recevabilite.checked_add_days(chrono::Days::new(30)),
        bodacc.and_then(|b| b.checked_add_months(Months::new(2))),
    )
}

fn dto(l: Ligne) -> SurendettementDto {
    let (limite_declaration_creance, limite_bodacc) =
        limites(&l.statut, l.date_recevabilite, l.date_bodacc);
    SurendettementDto {
        id: l.id,
        numero: l.numero,
        foyer_id: l.foyer_id,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        commission: l.commission,
        date_recevabilite: l.date_recevabilite,
        date_bodacc: l.date_bodacc,
        statut: l.statut,
        creance_centimes: l.creance_centimes,
        nb_pieces: l.nb_pieces,
        perte_centimes: l.perte_centimes,
        decision_motif: l.decision_motif,
        ouvert_le: l.ouvert_le,
        decision_le: l.decision_le,
        limite_declaration_creance,
        limite_bodacc,
    }
}

/// Ce qui reste dû, à la date de recevabilité, sur les échéances du foyer antérieures ou égales à cette date.
pub(crate) async fn etat_de_creance(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    foyer: Uuid,
    recevabilite: NaiveDate,
) -> Result<(i64, i32), EntDbError> {
    let factures: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise' AND f.type_piece = 'facture'"
    ))
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let (mut total, mut pieces) = (0i64, 0i32);
    for f in factures.iter().filter(|f| f.reste() > 0) {
        let es = echeances_couvertes(&mut *conn, etab, f).await?;
        let du: i64 = if es.is_empty() {
            // Sans échéancier : exigible à l'émission.
            match f.emise_at {
                Some(e) if e.date_naive() <= recevabilite => f.reste(),
                _ => 0,
            }
        } else {
            es.iter()
                .filter(|(e, _)| e.date_echeance <= recevabilite)
                .map(|(e, couvert)| e.montant_centimes - couvert)
                .sum()
        };
        if du > 0 {
            total += du;
            pieces += 1;
        }
    }
    Ok((total, pieces))
}

/// Ce qui reste dû sur des échéances **gelées** (antérieures ou égales à la dernière recevabilité, procédure close ou non) : ni plan
/// amiable, ni mise en demeure, ni injonction ne porte dessus.
pub(crate) async fn du_gele(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<i64, EntDbError> {
    let (recevabilite,): (Option<NaiveDate>,) =
        sqlx::query_as("SELECT max(date_recevabilite) FROM ent_pay_surendettement WHERE etablissement_id = $1 AND foyer_id = $2")
            .bind(etab)
            .bind(foyer)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    match recevabilite {
        Some(d) => Ok(etat_de_creance(conn, etab, foyer, d).await?.0),
        None => Ok(0),
    }
}

/// Refuse tout recouvrement amiable ou forcé pendant une procédure (R-P25) ; `depuis` : ni sur un acte préparé avant sa déclaration.
pub(crate) async fn refuser_si_surendettement(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    foyer: Uuid,
    depuis: Option<DateTime<Utc>>,
) -> Result<(), EntDbError> {
    let (en_cours, posterieure): (bool, bool) = sqlx::query_as(
        "SELECT coalesce(bool_or(statut IN ('ouvert', 'plan', 'mesures')), false), coalesce(bool_or(ouvert_le > $3), false)
           FROM ent_pay_surendettement WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(foyer)
    .bind(depuis)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if en_cours {
        return Err(conflit("ce foyer est en procédure de surendettement : relances, plans et poursuites sont gelés"));
    }
    if posterieure {
        return Err(conflit("une procédure de surendettement a été déclarée depuis : la dette a changé, clore cet acte et le refaire"));
    }
    Ok(())
}

impl PgEnt {
    /// PAY-213 et PAY-214 : déclarer la procédure et figer l'état de créance.
    pub async fn declarer_surendettement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DeclarerSurendettementBody,
    ) -> Result<SurendettementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let commission = b.commission.trim();
        if commission.is_empty() || commission.chars().count() > 120 {
            return Err(invalide("commission : de 1 à 120 caractères"));
        }
        let jour = aujourd_hui();
        if b.date_recevabilite > jour {
            return Err(invalide("la date de recevabilité n'est pas dans le futur"));
        }
        if b.date_bodacc
            .is_some_and(|d| d < b.date_recevabilite || d > jour)
        {
            return Err(invalide(
                "la date de BODACC suit la recevabilité et n'est pas dans le futur",
            ));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_foyer WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let (en_cours,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pay_surendettement WHERE etablissement_id = $1 AND foyer_id = $2 AND statut IN ('ouvert', 'plan', 'mesures'))",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_cours {
            return Err(conflit(
                "une procédure de surendettement est déjà en cours pour ce foyer",
            ));
        }
        let (creance, pieces) =
            etat_de_creance(&mut tx, etab, b.foyer_id, b.date_recevabilite).await?;
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_surendettement").await?;
        sqlx::query(
            "INSERT INTO ent_pay_surendettement (id, etablissement_id, numero, foyer_id, commission, date_recevabilite, date_bodacc, creance_centimes, nb_pieces, ouvert_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(b.foyer_id)
        .bind(commission)
        .bind(b.date_recevabilite)
        .bind(b.date_bodacc)
        .bind(creance)
        .bind(pieces)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_SURENDETTEMENT}_declare"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "surendettement.declarer",
                "surendettement",
            )
            .objet(id)
            .foyer(b.foyer_id),
        )
        .await?;
        let l = Self::une(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    async fn une(conn: &mut sqlx::PgConnection, etab: Uuid, id: Uuid) -> Result<Ligne, EntDbError> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE u.etablissement_id = $1 AND u.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    /// Date de publication au BODACC, posée une fois.
    pub async fn poser_bodacc_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &PoserBodaccBody,
    ) -> Result<SurendettementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l = Self::une(&mut tx, etab, id).await?;
        verrou_foyer(&mut tx, etab, l.foyer_id).await?;
        let l = Self::une(&mut tx, etab, id).await?;
        if !matches!(l.statut.as_str(), "ouvert" | "plan" | "mesures") {
            return Err(conflit("la procédure est terminée"));
        }
        if l.date_bodacc.is_some() {
            return Err(conflit("la date de BODACC est déjà posée"));
        }
        if b.date_bodacc < l.date_recevabilite || b.date_bodacc > aujourd_hui() {
            return Err(invalide(
                "la date de BODACC suit la recevabilité et n'est pas dans le futur",
            ));
        }
        sqlx::query("UPDATE ent_pay_surendettement SET date_bodacc = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(b.date_bodacc)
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
                "surendettement.bodacc",
                "surendettement",
            )
            .objet(id)
            .foyer(l.foyer_id),
        )
        .await?;
        let l = Self::une(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    /// PAY-215 : décision de la commission, prise par une personne habilitée (direction ★).
    pub async fn decider_surendettement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionSurendettementBody,
    ) -> Result<SurendettementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let decision = b.decision.trim();
        if !matches!(decision, "plan" | "mesures" | "efface" | "retabli") {
            return Err(invalide("décision : plan, mesures, efface ou retabli"));
        }
        let motif = motif_valide(&b.motif)?;
        let perte = match (decision, b.perte_centimes) {
            ("efface", Some(p)) if (0..=PLAFOND_PERTE).contains(&p) => Some(p),
            ("efface", _) => {
                return Err(invalide(
                    "un effacement porte le montant perdu (en centimes)",
                ))
            }
            (_, Some(_)) => return Err(invalide("seul un effacement porte un montant perdu")),
            _ => None,
        };
        let mut tx = self.fin_tx(etab).await?;
        let l = Self::une(&mut tx, etab, id).await?;
        verrou_foyer(&mut tx, etab, l.foyer_id).await?;
        // Relue après le verrou : une autre décision a pu passer entre-temps.
        let l = Self::une(&mut tx, etab, id).await?;
        let permis = match l.statut.as_str() {
            "ouvert" => true,
            "plan" | "mesures" => matches!(decision, "efface" | "retabli"),
            _ => false,
        };
        if !permis {
            return Err(conflit(
                "cette décision n'est pas possible dans l'état actuel de la procédure",
            ));
        }
        if decision == "efface" {
            let ouvert_par: Uuid = sqlx::query_scalar(
                "SELECT ouvert_par FROM ent_pay_surendettement WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if crate::individu::meme_individu(&mut tx, etab, ouvert_par, actor).await? {
                return Err(conflit("l'effacement d'une dette se décide par une autre personne que celle qui a ouvert la procédure"));
            }
        }
        sqlx::query(
            "UPDATE ent_pay_surendettement SET statut = $3, decision_par = $4, decision_le = now(), decision_motif = $5, perte_centimes = $6
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(decision)
        .bind(actor)
        .bind(&motif)
        .bind(perte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_SURENDETTEMENT}_decision"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "surendettement.decider",
                "surendettement",
            )
            .objet(id)
            .foyer(l.foyer_id),
        )
        .await?;
        let l = Self::une(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto(l))
    }

    pub async fn surendettements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        en_cours: bool,
    ) -> Result<Vec<SurendettementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let ls: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECT} WHERE u.etablissement_id = $1 AND (NOT $2 OR u.statut IN ('ouvert', 'plan', 'mesures'))
              ORDER BY u.date_recevabilite DESC, u.numero DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(en_cours)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ls.into_iter().map(dto).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    #[test]
    fn limites_tant_que_la_procedure_court() {
        assert_eq!(limites("ouvert", d(10, 1), None), (Some(d(10, 31)), None));
        assert_eq!(
            limites("plan", d(10, 1), Some(d(11, 15))),
            (
                Some(d(10, 31)),
                Some(NaiveDate::from_ymd_opt(2027, 1, 15).unwrap())
            )
        );
        assert_eq!(limites("efface", d(10, 1), Some(d(11, 15))), (None, None));
        assert_eq!(limites("retabli", d(10, 1), None), (None, None));
    }
}
