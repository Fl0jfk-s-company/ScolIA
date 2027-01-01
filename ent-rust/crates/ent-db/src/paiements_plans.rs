//! Paiements, lots P6b et P6c (`docs/socles/25_PAIEMENTS.md` §9) : plans d'apurement signés et dossiers de recouvrement.
//!
//! * **Plan** : proposé par la comptabilité ou demandé par le payeur ; **accepté par le payeur** sur l'empreinte du texte exact
//!   (reconnaissance de dette [NV juriste]) ; la signature ouvre la situation « plan » du foyer, donc **suspend les relances**.
//!   Deux échéances manquées → **proposition** de révocation ; la révocation (ou le maintien) est une décision N3, jamais automatique.
//! * **Dossier** (mise en demeure, médiation, injonction) : préparé, **décidé par une autre personne en N3**, envoi ou dépôt
//!   **constaté par un geste humain** avec référence. Jamais pour une famille en deuil, ni pour un foyer qui a un plan en cours.
//!   Aucune société de recouvrement n'est branchée. Après régularisation, les textes libres sont effacés.
//! * **Tableau des impayés** : agrégé par ancienneté, tranche masquée sous le seuil de diffusion.
//!
//! Aucun IBAN ici. Les événements `paiements.*` ne portent que des identifiants.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paiements_plans::*;
use ent_types::paiements_surendettement::EcheancierCommissionBody;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents_signature::sha256_hex;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, echeances_couvertes, introuvable, invalide, prochain_numero,
    verrou_foyer, FactureRow, SELECT_FACTURE,
};
use crate::paiements_creancier::{evt, motif_valide, nom_foyer};
use crate::paiements_rtransactions::ajouter_mois;
use crate::paiements_surendettement::{du_gele, refuser_si_surendettement};
use crate::service::{EntDbError, PgEnt};

pub const EVT_PLAN: &str = "paiements.plan";
pub const EVT_DOSSIER: &str = "paiements.dossier";

/// Tolérance avant de constater une échéance manquée (virement tardif, week-end).
pub const GRACE_JOURS: i64 = 5;
/// Deux échéances manquées font proposer la révocation.
pub const MANQUEES_AVANT_REVOCATION: usize = 2;
/// Une tranche du tableau des impayés de moins de 5 foyers n'est pas diffusée (seuil du socle 47).
pub const SEUIL_DIFFUSION: i64 = 5;
/// Délai avant d'effacer les textes d'un dossier régularisé (à valider par le DPO).
pub const DELAI_PURGE_JOURS: i64 = 90;

pub const NATURES_DOSSIER: [&str; 3] = ["mise_en_demeure", "mediation", "injonction"];
pub const ISSUES: [&str; 4] = ["regularise", "plan", "abandonne", "judiciaire"];

/// Mensualités : le reste de la division va aux premières, la somme est exacte.
pub fn repartir_echeances(total: i64, n: i32, premiere: NaiveDate) -> Vec<(i32, NaiveDate, i64)> {
    let n64 = i64::from(n.max(1));
    let base = total / n64;
    let reste = total % n64;
    (0..n)
        .map(|i| {
            (
                i + 1,
                ajouter_mois(premiere, i as u32),
                base + i64::from(i64::from(i) < reste),
            )
        })
        .collect()
}

fn euros(c: i64) -> String {
    format!("{},{:02} €", c / 100, c % 100)
}

/// Texte exact que le payeur lit et accepte ; son empreinte est conservée.
pub fn texte_plan(foyer: &str, total: i64, echeances: &[(i32, NaiveDate, i64)]) -> String {
    let mut t = format!(
        "Je reconnais devoir à l'établissement la somme de {} au titre des frais de scolarité du foyer « {foyer} » et m'engage à la régler en {} mensualités :\n",
        euros(total),
        echeances.len()
    );
    for (rang, date, montant) in echeances {
        t.push_str(&format!(
            "{rang}. {} : {}\n",
            date.format("%d/%m/%Y"),
            euros(*montant)
        ));
    }
    t.push_str("Aucun frais n'est ajouté. Pendant que ce plan est respecté, aucune relance ne m'est adressée. Si deux échéances ne sont pas réglées, l'établissement peut proposer de mettre fin au plan ; cette décision est prise par une personne, après examen de ma situation.");
    t
}

/// Rangs à constater manqués : date + tolérance dépassée et cumul exigible supérieur à ce qui a été payé depuis la signature.
pub fn rangs_manques(
    echeances: &[(i32, NaiveDate, i64, bool)],
    paye: i64,
    jour: NaiveDate,
) -> Vec<i32> {
    let mut cumul = 0;
    let mut out = Vec::new();
    for (rang, date, montant, deja) in echeances {
        cumul += montant;
        if !deja && *date + Duration::days(GRACE_JOURS) < jour && paye < cumul {
            out.push(*rang);
        }
    }
    out
}

/// Tranche d'ancienneté d'un impayé, selon ses jours de retard.
pub fn tranche_anciennete(jours: i64) -> usize {
    match jours {
        ..=30 => 0,
        31..=90 => 1,
        91..=180 => 2,
        _ => 3,
    }
}

pub const LIBELLES_TRANCHES: [&str; 4] = [
    "Jusqu'à 30 jours de retard",
    "31 à 90 jours",
    "91 à 180 jours",
    "Plus de 180 jours",
];

pub fn nature_valide(n: &str) -> Result<&'static str, EntDbError> {
    NATURES_DOSSIER
        .iter()
        .copied()
        .find(|x| *x == n.trim())
        .ok_or_else(|| invalide("nature inconnue : mise en demeure, médiation ou injonction"))
}

#[derive(sqlx::FromRow)]
struct LignePlan {
    id: Uuid,
    numero: i64,
    foyer_id: Uuid,
    foyer: Option<String>,
    origine: String,
    statut: String,
    total_centimes: i64,
    nb_echeances: i32,
    texte: String,
    texte_sha256: String,
    cree_le: DateTime<Utc>,
    signe_le: Option<DateTime<Utc>>,
    motif_cloture: Option<String>,
}

const SELECT_PLAN: &str = "SELECT p.id, p.numero, p.foyer_id, fo.libelle AS foyer, p.origine, p.statut, p.total_centimes, p.nb_echeances, p.texte,
        p.texte_sha256, p.cree_le, p.signe_le, p.motif_cloture
   FROM ent_pay_plan p LEFT JOIN ent_foyer fo ON fo.id = p.foyer_id AND fo.etablissement_id = p.etablissement_id";

async fn dto_plan(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LignePlan,
) -> Result<PlanDto, EntDbError> {
    let es: Vec<(i32, NaiveDate, i64, Option<NaiveDate>)> =
        sqlx::query_as("SELECT rang, date_echeance, montant_centimes, manquee_le FROM ent_pay_plan_echeance WHERE etablissement_id = $1 AND plan_id = $2 ORDER BY rang")
            .bind(etab)
            .bind(l.id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
    Ok(PlanDto {
        id: l.id,
        numero: l.numero,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        foyer_id: l.foyer_id,
        origine: l.origine,
        statut: l.statut,
        total_centimes: l.total_centimes,
        nb_echeances: l.nb_echeances,
        texte: l.texte,
        texte_sha256: l.texte_sha256,
        cree_le: l.cree_le,
        signe_le: l.signe_le,
        motif_cloture: l.motif_cloture,
        echeances: es
            .into_iter()
            .map(
                |(rang, date_echeance, montant_centimes, manquee_le)| EcheancePlanDto {
                    rang,
                    date_echeance,
                    montant_centimes,
                    manquee_le,
                },
            )
            .collect(),
    })
}

async fn charger_plan(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<PlanDto, EntDbError> {
    let l: LignePlan = sqlx::query_as(&format!(
        "{SELECT_PLAN} WHERE p.etablissement_id = $1 AND p.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    dto_plan(conn, etab, l).await
}

/// Dû actuel d'un foyer : restes des factures émises.
async fn du_du_foyer(conn: &mut PgConnection, etab: Uuid, foyer: Uuid) -> Result<i64, EntDbError> {
    let fs: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise' AND f.type_piece = 'facture'"
    ))
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(fs.iter().map(FactureRow::reste).sum())
}

/// Dû d'un foyer que l'établissement a encore le droit de réclamer : sans les échéances gelées par un surendettement.
async fn du_exigible(conn: &mut PgConnection, etab: Uuid, foyer: Uuid) -> Result<i64, EntDbError> {
    Ok((du_du_foyer(conn, etab, foyer).await? - du_gele(conn, etab, foyer).await?).max(0))
}

async fn situation_ouverte(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    code: &str,
) -> Result<bool, EntDbError> {
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_situation WHERE etablissement_id = $1 AND foyer_id = $2 AND code = $3 AND fin IS NULL")
        .bind(etab)
        .bind(foyer)
        .bind(code)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    Ok(n > 0)
}

async fn creer_plan_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
    origine: &str,
    nb: i32,
    premiere: NaiveDate,
) -> Result<Uuid, EntDbError> {
    if !(2..=36).contains(&nb) {
        return Err(invalide("un plan compte de 2 à 36 mensualités"));
    }
    if premiere <= aujourd_hui() {
        return Err(invalide("la première mensualité est un jour à venir"));
    }
    verrou_foyer(conn, etab, foyer).await?;
    refuser_si_surendettement(conn, etab, foyer, None).await?;
    let total = du_exigible(conn, etab, foyer).await?;
    if total <= 0 {
        return Err(conflit("ce foyer ne doit rien : pas de plan à faire"));
    }
    if total < 100 * i64::from(nb) {
        return Err(invalide(
            "mensualités trop petites : au moins 1 € par mensualité",
        ));
    }
    let (existe,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_plan WHERE etablissement_id = $1 AND foyer_id = $2 AND statut IN ('demande', 'propose', 'actif', 'revocation_proposee')")
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if existe > 0 {
        return Err(conflit("ce foyer a déjà un plan en cours"));
    }
    let (libelle,): (Option<String>,) =
        sqlx::query_as("SELECT libelle FROM ent_foyer WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(foyer)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
    let ech = repartir_echeances(total, nb, premiere);
    let texte = texte_plan(&nom_foyer(&libelle, foyer), total, &ech);
    let sha = sha256_hex(texte.as_bytes());
    let id = Uuid::new_v4();
    let numero = prochain_numero(conn, etab, "pay_plan").await?;
    let (statut, propose_par, demande_par) = if origine == "famille" {
        ("demande", None, Some(actor))
    } else {
        ("propose", Some(actor), None)
    };
    sqlx::query(
        "INSERT INTO ent_pay_plan (id, etablissement_id, numero, foyer_id, origine, statut, total_centimes, nb_echeances, premiere_echeance,
                texte, texte_sha256, propose_par, demande_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
    )
    .bind(id)
    .bind(etab)
    .bind(numero)
    .bind(foyer)
    .bind(origine)
    .bind(statut)
    .bind(total)
    .bind(nb)
    .bind(premiere)
    .bind(&texte)
    .bind(&sha)
    .bind(propose_par)
    .bind(demande_par)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (rang, date, montant) in ech {
        sqlx::query("INSERT INTO ent_pay_plan_echeance (id, etablissement_id, plan_id, rang, date_echeance, montant_centimes) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(rang)
            .bind(date)
            .bind(montant)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    evt(
        conn,
        etab,
        &format!("{EVT_PLAN}_{statut}"),
        id,
        Some(actor),
        &[],
    )
    .await?;
    Ok(id)
}

/// La décision de la commission met fin au plan en cours du foyer.
pub(crate) async fn remplacer_par_la_commission(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
) -> Result<(), EntDbError> {
    let vivants: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, statut FROM ent_pay_plan WHERE etablissement_id = $1 AND foyer_id = $2
            AND statut IN ('demande', 'propose', 'actif', 'revocation_proposee') FOR UPDATE",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, statut) in vivants {
        let fin = if matches!(statut.as_str(), "actif" | "revocation_proposee") { "revoque" } else { "refuse" };
        clore_plan_tx(conn, etab, actor, id, fin, "Remplacé par la décision de la commission de surendettement").await?;
    }
    Ok(())
}

/// Échéancier fixé par la commission : plan actif d'emblée, sans signature de la famille, sur ce qui reste gelé.
pub(crate) async fn creer_plan_commission_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
    surendettement: Uuid,
    commission: &str,
    e: &EcheancierCommissionBody,
) -> Result<(), EntDbError> {
    let nb = e.nb_echeances;
    if !(1..=84).contains(&nb) {
        return Err(invalide("l'échéancier de la commission compte de 1 à 84 mensualités"));
    }
    if e.premiere_echeance < aujourd_hui() {
        return Err(invalide("la première mensualité est aujourd'hui ou un jour à venir"));
    }
    let du = du_gele(conn, etab, foyer).await?;
    if du <= 0 {
        return Err(conflit("il ne reste rien à rembourser sur la créance déclarée : pas d'échéancier à poser"));
    }
    let total = e.montant_centimes.unwrap_or(du);
    if total > du {
        return Err(invalide("le total de l'échéancier dépasse ce qui reste dû à la recevabilité"));
    }
    if total < 100 * i64::from(nb) {
        return Err(invalide("mensualités trop petites : au moins 1 € par mensualité"));
    }
    let (libelle,): (Option<String>,) =
        sqlx::query_as("SELECT libelle FROM ent_foyer WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(foyer)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
    let ech = repartir_echeances(total, nb, e.premiere_echeance);
    let mut texte = format!(
        "Échéancier fixé par la commission de surendettement ({commission}).\n{}",
        texte_plan(&nom_foyer(&libelle, foyer), total, &ech)
    );
    // La base borne le texte à 4 000 caractères.
    texte = texte.chars().take(4000).collect();
    let sha = sha256_hex(texte.as_bytes());
    let id = Uuid::new_v4();
    let numero = prochain_numero(conn, etab, "pay_plan").await?;
    let situation = if situation_ouverte(conn, etab, foyer, "plan").await? {
        None
    } else {
        let sit = Uuid::new_v4();
        let n = prochain_numero(conn, etab, "pay_situation").await?;
        sqlx::query(
            "INSERT INTO ent_pay_situation (id, etablissement_id, numero, foyer_id, code, suspend_relances, motif, debut, ouverte_par)
             VALUES ($1, $2, $3, $4, 'plan', true, 'Échéancier de la commission de surendettement', $5, $6)",
        )
        .bind(sit)
        .bind(etab)
        .bind(n)
        .bind(foyer)
        .bind(aujourd_hui())
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Some(sit)
    };
    sqlx::query(
        "INSERT INTO ent_pay_plan (id, etablissement_id, numero, foyer_id, origine, statut, total_centimes, nb_echeances,
                premiere_echeance, texte, texte_sha256, propose_par, situation_id, surendettement_id)
         VALUES ($1, $2, $3, $4, 'comptabilite', 'actif', $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(etab)
    .bind(numero)
    .bind(foyer)
    .bind(total)
    .bind(nb)
    .bind(e.premiere_echeance)
    .bind(&texte)
    .bind(sha)
    .bind(actor)
    .bind(situation)
    .bind(surendettement)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (rang, date, montant) in ech {
        sqlx::query("INSERT INTO ent_pay_plan_echeance (id, etablissement_id, plan_id, rang, date_echeance, montant_centimes) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(rang)
            .bind(date)
            .bind(montant)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    evt(conn, etab, &format!("{EVT_PLAN}_actif"), id, Some(actor), &[]).await?;
    Ok(())
}

async fn clore_plan_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    id: Uuid,
    statut: &str,
    motif: &str,
) -> Result<(), EntDbError> {
    let sit: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT situation_id FROM ent_pay_plan WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query("UPDATE ent_pay_plan SET statut = $3, clos_par = $4, clos_le = now(), motif_cloture = $5 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .bind(statut)
        .bind(actor)
        .bind(motif)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    if let Some((Some(s),)) = sit {
        sqlx::query("UPDATE ent_pay_situation SET fin = GREATEST(debut, $3), close_par = $4, close_le = now(), motif_cloture = $5 WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL")
            .bind(etab)
            .bind(s)
            .bind(aujourd_hui())
            .bind(actor)
            .bind(motif)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    evt(
        conn,
        etab,
        &format!("{EVT_PLAN}_{statut}"),
        id,
        Some(actor),
        &[],
    )
    .await?;
    Ok(())
}

fn est_famille(role: &str) -> bool {
    matches!(
        ent_auth::Role::parse(role),
        Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
    )
}

impl PgEnt {
    // ── P6b : plans d'apurement ─────────────────────────────────────────────────────────────────────────────────

    pub async fn proposer_plan_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProposerPlanBody,
    ) -> Result<PlanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let id = creer_plan_tx(
            &mut tx,
            etab,
            actor,
            b.foyer_id,
            "comptabilite",
            b.nb_echeances,
            b.premiere_echeance,
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "plan.proposer",
                "plan",
            )
            .objet(id)
            .foyer(b.foyer_id),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le payeur demande un plan ; la comptabilité le reprend (`accepter_demande_plan`) ou le refuse.
    pub async fn demander_plan_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DemanderPlanBody,
    ) -> Result<PlanDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        if !self
            .foyer_ids_payeur(etab, actor)
            .await?
            .contains(&b.foyer_id)
        {
            return Err(introuvable());
        }
        let mut tx = self.fin_tx(etab).await?;
        let id = creer_plan_tx(
            &mut tx,
            etab,
            actor,
            b.foyer_id,
            "famille",
            b.nb_echeances,
            b.premiere_echeance,
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "plan.demander",
                "plan",
            )
            .objet(id)
            .foyer(b.foyer_id),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// La comptabilité retient la demande du payeur : le plan devient une proposition, à signer.
    pub async fn accepter_demande_plan_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PlanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer): (String, Uuid) = sqlx::query_as("SELECT statut, foyer_id FROM ent_pay_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "demande" {
            return Err(conflit("seule une demande de la famille se retient"));
        }
        sqlx::query("UPDATE ent_pay_plan SET statut = 'propose', propose_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_PLAN}_propose"),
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
                "plan.retenir",
                "plan",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Refus d'une demande ou d'une proposition par la comptabilité (motif écrit).
    pub async fn refuser_plan_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
    ) -> Result<PlanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer): (String, Uuid) = sqlx::query_as("SELECT statut, foyer_id FROM ent_pay_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if !matches!(statut.as_str(), "demande" | "propose") {
            return Err(conflit("seul un plan non signé se refuse"));
        }
        clore_plan_tx(&mut tx, etab, actor, id, "refuse", &motif).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "plan.refuser",
                "plan",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le payeur refuse la proposition de la comptabilité.
    pub async fn refuser_plan_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PlanDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer): (String, Uuid) = sqlx::query_as("SELECT statut, foyer_id FROM ent_pay_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if !foyers.contains(&foyer) {
            return Err(introuvable());
        }
        if !matches!(statut.as_str(), "propose" | "demande") {
            return Err(conflit("ce plan n'attend plus votre réponse"));
        }
        clore_plan_tx(&mut tx, etab, actor, id, "refuse", "Refusé par le payeur").await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "plan.refuser_payeur",
                "plan",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Signature par le **payeur** : il envoie l'empreinte du texte qu'il a lu ; elle doit être celle du texte conservé.
    pub async fn signer_plan_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &SignerPlanBody,
    ) -> Result<PlanDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer, sha, propose_le, total): (String, Uuid, String, DateTime<Utc>, i64) =
            sqlx::query_as("SELECT statut, foyer_id, texte_sha256, cree_le, total_centimes FROM ent_pay_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if !foyers.contains(&foyer) {
            return Err(introuvable());
        }
        if statut != "propose" {
            return Err(conflit("ce plan n'est pas proposé à la signature"));
        }
        if b.texte_sha256.trim().to_ascii_lowercase() != sha {
            return Err(conflit(
                "le texte signé n'est pas celui du plan : relisez-le",
            ));
        }
        verrou_foyer(&mut tx, etab, foyer).await?;
        refuser_si_surendettement(&mut tx, etab, foyer, Some(propose_le)).await?;
        // La dette est recalculée à la signature : une famille qui a payé depuis la proposition ne signe pas une reconnaissance
        // de dette trop élevée.
        if du_exigible(&mut tx, etab, foyer).await? < total {
            return Err(conflit(
                "la dette a baissé depuis la proposition (paiement reçu) : demander un nouveau plan sur le montant actuel",
            ));
        }
        // Le plan ouvre la situation « plan » du foyer : les relances sont suspendues tant qu'il vit.
        let sit = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_situation").await?;
        if situation_ouverte(&mut tx, etab, foyer, "plan").await? {
            return Err(conflit(
                "une situation « plan » est déjà ouverte sur ce foyer",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_pay_situation (id, etablissement_id, numero, foyer_id, code, suspend_relances, motif, debut, ouverte_par)
             VALUES ($1, $2, $3, $4, 'plan', true, 'Plan d''apurement signé', $5, $6)",
        )
        .bind(sit)
        .bind(etab)
        .bind(numero)
        .bind(foyer)
        .bind(aujourd_hui())
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_pay_plan SET statut = 'actif', signe_par = $3, signe_le = now(), situation_id = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(sit)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_PLAN}_signe"),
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
                "plan.signer",
                "plan",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn plans_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
    ) -> Result<Vec<PlanDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let ls: Vec<LignePlan> = sqlx::query_as(&format!(
            "{SELECT_PLAN} WHERE p.etablissement_id = $1 AND ($2::uuid IS NULL OR p.foyer_id = $2) ORDER BY p.cree_le DESC LIMIT 300"
        ))
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for l in ls {
            out.push(dto_plan(&mut tx, etab, l).await?);
        }
        Ok(out)
    }

    pub async fn plans_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PlanDto>, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        if foyers.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = self.fin_tx(etab).await?;
        let ls: Vec<LignePlan> = sqlx::query_as(&format!("{SELECT_PLAN} WHERE p.etablissement_id = $1 AND p.foyer_id = ANY($2) ORDER BY p.cree_le DESC LIMIT 50"))
            .bind(etab)
            .bind(&foyers)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for l in ls {
            out.push(dto_plan(&mut tx, etab, l).await?);
        }
        Ok(out)
    }

    /// Évalue les plans actifs à un jour donné : constate les échéances manquées, **propose** la révocation après deux, clôt un
    /// plan soldé. Ne révoque jamais seul.
    pub async fn evaluer_plans_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<RapportEvaluationPlansDto, EntDbError> {
        self.evaluer_plans(etab, actor, role, aujourd_hui()).await
    }

    pub async fn evaluer_plans(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<RapportEvaluationPlansDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let plans: Vec<(Uuid, Uuid, DateTime<Utc>, i64, Option<DateTime<Utc>>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, foyer_id, coalesce(signe_le, cree_le), total_centimes, maintenu_le, cree_le FROM ent_pay_plan WHERE etablissement_id = $1 AND statut = 'actif' ORDER BY numero FOR UPDATE",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut rap = RapportEvaluationPlansDto {
            echeances_manquees: Vec::new(),
            revocations_proposees: Vec::new(),
            termines: Vec::new(),
        };
        for (id, foyer, signe_le, total, maintenu, propose_le) in plans {
            // Seuls comptent les paiements de factures émises avant la proposition : ce sont elles que le plan couvre. Régler une
            // facture postérieure n'apure pas la dette du plan.
            let (paye,): (i64,) = sqlx::query_as(
                "SELECT coalesce(sum(e.montant_centimes), 0)::BIGINT FROM ent_fac_encaissement e JOIN ent_fac_facture f ON f.id = e.facture_id
                  WHERE e.etablissement_id = $1 AND f.foyer_id = $2 AND (e.encaisse_at AT TIME ZONE 'Europe/Paris')::date >= ($3::timestamptz AT TIME ZONE 'Europe/Paris')::date
                    AND f.emise_at <= $4",
            )
            .bind(etab)
            .bind(foyer)
            .bind(signe_le)
            .bind(propose_le)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if paye >= total {
                clore_plan_tx(&mut tx, etab, actor, id, "termine", "Plan soldé").await?;
                rap.termines.push(id);
                continue;
            }
            let es: Vec<(Uuid, i32, NaiveDate, i64, Option<NaiveDate>)> =
                sqlx::query_as("SELECT id, rang, date_echeance, montant_centimes, manquee_le FROM ent_pay_plan_echeance WHERE etablissement_id = $1 AND plan_id = $2 ORDER BY rang")
                    .bind(etab)
                    .bind(id)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
            let vue: Vec<(i32, NaiveDate, i64, bool)> =
                es.iter().map(|e| (e.1, e.2, e.3, e.4.is_some())).collect();
            for rang in rangs_manques(&vue, paye, jour) {
                let eid = es
                    .iter()
                    .find(|e| e.1 == rang)
                    .map(|e| e.0)
                    .expect("échéance connue");
                sqlx::query("UPDATE ent_pay_plan_echeance SET manquee_le = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(eid)
                    .bind(jour)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                rap.echeances_manquees.push(eid);
            }
            let (manquees,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_pay_plan_echeance WHERE etablissement_id = $1 AND plan_id = $2 AND manquee_le IS NOT NULL
                    AND ($3::timestamptz IS NULL OR manquee_le > ($3::timestamptz AT TIME ZONE 'Europe/Paris')::date)",
            )
            .bind(etab)
            .bind(id)
            .bind(maintenu)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if manquees as usize >= MANQUEES_AVANT_REVOCATION {
                sqlx::query("UPDATE ent_pay_plan SET statut = 'revocation_proposee', revocation_proposee_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                evt(
                    &mut tx,
                    etab,
                    &format!("{EVT_PLAN}_revocation_proposee"),
                    id,
                    Some(actor),
                    &[],
                )
                .await?;
                rap.revocations_proposees.push(id);
            }
        }
        if !rap.echeances_manquees.is_empty() || !rap.termines.is_empty() {
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    "plans.evaluer",
                    "plan",
                ),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(rap)
    }

    /// N3 : met fin à un plan dont la révocation est proposée.
    pub async fn revoquer_plan_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
    ) -> Result<PlanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer): (String, Uuid) = sqlx::query_as("SELECT statut, foyer_id FROM ent_pay_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "revocation_proposee" {
            return Err(conflit(
                "la révocation n'a pas été proposée : deux échéances doivent être manquées",
            ));
        }
        clore_plan_tx(&mut tx, etab, actor, id, "revoque", &motif).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "plan.revoquer",
                "plan",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// N3 : maintient le plan malgré les manquements (le compte des échéances manquées repart de zéro).
    pub async fn maintenir_plan_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
    ) -> Result<PlanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer): (String, Uuid) = sqlx::query_as("SELECT statut, foyer_id FROM ent_pay_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "revocation_proposee" {
            return Err(conflit("aucune révocation n'est proposée sur ce plan"));
        }
        sqlx::query("UPDATE ent_pay_plan SET statut = 'actif', maintenu_le = now(), revocation_proposee_le = NULL WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_PLAN}_maintenu"),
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
                "plan.maintenir",
                "plan",
            )
            .objet(id)
            .foyer(foyer)
            .detail(&motif),
        )
        .await?;
        let d = charger_plan(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── P6c : dossiers ──────────────────────────────────────────────────────────────────────────────────────────

    pub async fn preparer_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparerDossierBody,
    ) -> Result<DossierDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let nature = nature_valide(&b.nature)?;
        let pieces = b
            .pieces
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let note = b
            .note
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if pieces.as_ref().is_some_and(|s| s.len() > 2000)
            || note.as_ref().is_some_and(|s| s.len() > 1000)
        {
            return Err(invalide(
                "pièces (2 000 caractères) ou note (1 000 caractères) trop longues",
            ));
        }
        let mut tx = self.fin_tx(etab).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        refuser_si_surendettement(&mut tx, etab, b.foyer_id, None).await?;
        // R-F20 : jamais pour une famille en deuil ; jamais pendant un plan vivant ou une procédure déjà ouverte à part.
        if situation_ouverte(&mut tx, etab, b.foyer_id, "deuil").await? {
            return Err(conflit(
                "ce foyer est en deuil : aucune procédure de recouvrement",
            ));
        }
        let (plans,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_plan WHERE etablissement_id = $1 AND foyer_id = $2 AND statut IN ('actif', 'revocation_proposee')")
            .bind(etab)
            .bind(b.foyer_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if plans > 0 {
            return Err(conflit(
                "ce foyer a un plan d'apurement en cours : pas de procédure tant qu'il vit",
            ));
        }
        let (ouverts,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_dossier WHERE etablissement_id = $1 AND foyer_id = $2 AND nature = $3 AND statut <> 'clos'")
            .bind(etab)
            .bind(b.foyer_id)
            .bind(nature)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if ouverts > 0 {
            return Err(conflit(
                "un dossier de cette nature est déjà ouvert pour ce foyer",
            ));
        }
        let du = du_exigible(&mut tx, etab, b.foyer_id).await?;
        if du <= 0 {
            return Err(conflit("ce foyer ne doit rien"));
        }
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_dossier").await?;
        sqlx::query(
            "INSERT INTO ent_pay_dossier (id, etablissement_id, numero, foyer_id, nature, montant_du_centimes, pieces, note, prepare_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(b.foyer_id)
        .bind(nature)
        .bind(du)
        .bind(&pieces)
        .bind(&note)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_DOSSIER}_prepare"),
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
                "dossier.preparer",
                "dossier",
            )
            .objet(id)
            .foyer(b.foyer_id),
        )
        .await?;
        let d = charger_dossier(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn dossiers_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
    ) -> Result<Vec<DossierDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let ls: Vec<LigneDossier> = sqlx::query_as(&format!(
            "{SELECT_DOSSIER} WHERE d.etablissement_id = $1 AND ($2::uuid IS NULL OR d.foyer_id = $2) ORDER BY d.prepare_le DESC LIMIT 300"
        ))
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ls.into_iter().map(dto_dossier).collect())
    }

    /// Décision de la direction (N3), par une autre personne que celle qui a préparé le dossier.
    pub async fn decider_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
    ) -> Result<DossierDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, prepare_par, foyer, prepare_le): (String, Uuid, Uuid, DateTime<Utc>) =
            sqlx::query_as("SELECT statut, prepare_par, foyer_id, prepare_le FROM ent_pay_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if statut != "prepare" {
            return Err(conflit("ce dossier est déjà décidé"));
        }
        if crate::individu::meme_individu(&mut tx, etab, prepare_par, actor).await? {
            return Err(conflit(
                "la décision vient d'une autre personne que celle qui a préparé le dossier",
            ));
        }
        refuser_si_surendettement(&mut tx, etab, foyer, Some(prepare_le)).await?;
        if situation_ouverte(&mut tx, etab, foyer, "deuil").await? {
            return Err(conflit(
                "ce foyer est en deuil : aucune procédure de recouvrement",
            ));
        }
        sqlx::query("UPDATE ent_pay_dossier SET statut = 'decide', decide_par = $3, decide_le = now(), motif_decision = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_DOSSIER}_decide"),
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
                "dossier.decider",
                "dossier",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_dossier(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Constat de l'envoi du courrier ou du dépôt au greffe, fait par une personne (aucun envoi automatique).
    pub async fn envoyer_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &EnvoyerDossierBody,
    ) -> Result<DossierDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let reference = motif_valide(&b.reference)?;
        if reference.len() > 120 {
            return Err(invalide("référence trop longue"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (statut, nature, foyer, prepare_le): (String, String, Uuid, DateTime<Utc>) =
            sqlx::query_as("SELECT statut, nature, foyer_id, prepare_le FROM ent_pay_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if statut != "decide" {
            return Err(conflit("seul un dossier décidé s'envoie"));
        }
        // La situation du foyer a pu changer depuis la décision.
        refuser_si_surendettement(&mut tx, etab, foyer, Some(prepare_le)).await?;
        if situation_ouverte(&mut tx, etab, foyer, "deuil").await? {
            return Err(conflit(
                "ce foyer est en deuil : aucune procédure de recouvrement",
            ));
        }
        let mode = b.mode.trim();
        let (mode_ok, suite) = if nature == "injonction" {
            (mode == "greffe", "depose")
        } else {
            (matches!(mode, "lrar" | "simple"), "envoye")
        };
        if !mode_ok {
            return Err(invalide(
                "mode : lrar ou simple pour un courrier, greffe pour une injonction de payer",
            ));
        }
        sqlx::query("UPDATE ent_pay_dossier SET statut = $3, mode_envoi = $4, reference_envoi = $5, envoye_par = $6, envoye_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(suite)
            .bind(mode)
            .bind(&reference)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_DOSSIER}_{suite}"),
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
                "dossier.envoyer",
                "dossier",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_dossier(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn clore_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &CloreDossierBody,
    ) -> Result<DossierDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let issue = ISSUES
            .iter()
            .copied()
            .find(|x| *x == b.issue.trim())
            .ok_or_else(|| invalide("issue : regularise, plan, abandonne ou judiciaire"))?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer): (String, Uuid) = sqlx::query_as("SELECT statut, foyer_id FROM ent_pay_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut == "clos" {
            return Err(conflit("dossier déjà clos"));
        }
        sqlx::query("UPDATE ent_pay_dossier SET statut = 'clos', issue = $3, clos_par = $4, clos_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(issue)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_DOSSIER}_clos"),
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
                "dossier.clore",
                "dossier",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let d = charger_dossier(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Efface les textes libres des dossiers clos pour régularisation depuis plus de `DELAI_PURGE_JOURS` dont le foyer ne doit plus rien.
    pub async fn purger_dossiers_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<RapportPurgeDto, EntDbError> {
        self.purger_dossiers(etab, actor, role, aujourd_hui()).await
    }

    pub async fn purger_dossiers(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<RapportPurgeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let candidats: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, foyer_id FROM ent_pay_dossier WHERE etablissement_id = $1 AND statut = 'clos' AND issue IN ('regularise', 'plan') AND purge_le IS NULL
                AND (clos_le AT TIME ZONE 'Europe/Paris')::date <= $2 ORDER BY numero FOR UPDATE",
        )
        .bind(etab)
        .bind(jour - Duration::days(DELAI_PURGE_JOURS))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut purges = Vec::new();
        for (id, foyer) in candidats {
            if du_du_foyer(&mut tx, etab, foyer).await? > 0 {
                continue;
            }
            sqlx::query("UPDATE ent_pay_dossier SET pieces = NULL, note = NULL, purge_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            purges.push(id);
        }
        if !purges.is_empty() {
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    "dossiers.purger",
                    "dossier",
                )
                .detail(&format!("{} dossiers purgés", purges.len())),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RapportPurgeDto { purges })
    }

    /// Tableau des impayés : agrégé par ancienneté, jamais nominatif ; tranche masquée sous le seuil de diffusion.
    pub async fn tableau_impayes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<TableauImpayesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let jour = aujourd_hui();
        let fs: Vec<FactureRow> = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture' LIMIT 5000"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut foyers: [std::collections::BTreeSet<Uuid>; 4] = Default::default();
        let mut totaux = [0_i64; 4];
        for f in fs {
            for (e, couvert) in echeances_couvertes(&mut tx, etab, &f).await? {
                if e.date_echeance < jour && couvert < e.montant_centimes && !e.perdue {
                    let t = tranche_anciennete((jour - e.date_echeance).num_days());
                    foyers[t].insert(f.foyer_id);
                    totaux[t] += e.montant_centimes - couvert;
                }
            }
        }
        let tranches = (0..4)
            .map(|i| {
                let n = foyers[i].len() as i64;
                let masquee = n > 0 && n < SEUIL_DIFFUSION;
                TrancheImpayesDto {
                    libelle: LIBELLES_TRANCHES[i].to_string(),
                    masquee,
                    nb_foyers: (!masquee).then_some(n),
                    total_centimes: (!masquee).then_some(totaux[i]),
                }
            })
            .collect();
        Ok(TableauImpayesDto {
            seuil_diffusion: SEUIL_DIFFUSION,
            tranches,
        })
    }
}

#[derive(sqlx::FromRow)]
struct LigneDossier {
    id: Uuid,
    numero: i64,
    foyer_id: Uuid,
    foyer: Option<String>,
    nature: String,
    statut: String,
    montant_du_centimes: i64,
    pieces: Option<String>,
    note: Option<String>,
    prepare_le: DateTime<Utc>,
    decide_le: Option<DateTime<Utc>>,
    motif_decision: Option<String>,
    mode_envoi: Option<String>,
    reference_envoi: Option<String>,
    envoye_le: Option<DateTime<Utc>>,
    issue: Option<String>,
    purge_le: Option<DateTime<Utc>>,
}

const SELECT_DOSSIER: &str = "SELECT d.id, d.numero, d.foyer_id, fo.libelle AS foyer, d.nature, d.statut, d.montant_du_centimes, d.pieces, d.note, d.prepare_le,
        d.decide_le, d.motif_decision, d.mode_envoi, d.reference_envoi, d.envoye_le, d.issue, d.purge_le
   FROM ent_pay_dossier d LEFT JOIN ent_foyer fo ON fo.id = d.foyer_id AND fo.etablissement_id = d.etablissement_id";

fn dto_dossier(l: LigneDossier) -> DossierDto {
    DossierDto {
        id: l.id,
        numero: l.numero,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        foyer_id: l.foyer_id,
        nature: l.nature,
        statut: l.statut,
        montant_du_centimes: l.montant_du_centimes,
        pieces: l.pieces,
        note: l.note,
        prepare_le: l.prepare_le,
        decide_le: l.decide_le,
        motif_decision: l.motif_decision,
        mode_envoi: l.mode_envoi,
        reference_envoi: l.reference_envoi,
        envoye_le: l.envoye_le,
        issue: l.issue,
        purge: l.purge_le.is_some(),
    }
}

async fn charger_dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DossierDto, EntDbError> {
    let l: LigneDossier = sqlx::query_as(&format!(
        "{SELECT_DOSSIER} WHERE d.etablissement_id = $1 AND d.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(dto_dossier(l))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn mensualites_exactes_et_mensuelles() {
        let e = repartir_echeances(10_000, 3, d(2027, 1, 31));
        assert_eq!(e.iter().map(|x| x.2).sum::<i64>(), 10_000);
        assert_eq!(
            e.iter().map(|x| x.2).collect::<Vec<_>>(),
            vec![3334, 3333, 3333]
        );
        assert_eq!(e[0].1, d(2027, 1, 31));
        assert_eq!(e[1].1.month(), 2);
        assert_eq!(e[2].1.month(), 3);
    }

    #[test]
    fn le_texte_dit_tout_et_son_empreinte_change_avec_lui() {
        let e = repartir_echeances(12_000, 4, d(2027, 2, 5));
        let t = texte_plan("Famille Dupont", 12_000, &e);
        assert!(t.contains("120,00 €") && t.contains("4 mensualités") && t.contains("Aucun frais"));
        assert!(t.contains("une personne"));
        let e2 = repartir_echeances(12_000, 5, d(2027, 2, 5));
        assert_ne!(
            sha256_hex(t.as_bytes()),
            sha256_hex(texte_plan("Famille Dupont", 12_000, &e2).as_bytes())
        );
    }

    #[test]
    fn echeances_manquees_selon_le_cumul_et_la_tolerance() {
        let es = vec![
            (1, d(2027, 1, 5), 100, false),
            (2, d(2027, 2, 5), 100, false),
            (3, d(2027, 3, 5), 100, false),
        ];
        // Rien payé, au 8 janvier : la tolérance protège encore l'échéance 1.
        assert!(rangs_manques(&es, 0, d(2027, 1, 8)).is_empty());
        assert_eq!(rangs_manques(&es, 0, d(2027, 1, 11)), vec![1]);
        // Une mensualité payée : l'échéance 1 est tenue, la 2 manque en février.
        assert_eq!(rangs_manques(&es, 100, d(2027, 2, 11)), vec![2]);
        // Tout payé : rien ne manque.
        assert!(rangs_manques(&es, 300, d(2027, 6, 1)).is_empty());
        // Déjà constatée : pas deux fois.
        let deja = vec![(1, d(2027, 1, 5), 100, true)];
        assert!(rangs_manques(&deja, 0, d(2027, 6, 1)).is_empty());
    }

    #[test]
    fn tranches_d_anciennete() {
        assert_eq!(tranche_anciennete(1), 0);
        assert_eq!(tranche_anciennete(30), 0);
        assert_eq!(tranche_anciennete(31), 1);
        assert_eq!(tranche_anciennete(90), 1);
        assert_eq!(tranche_anciennete(91), 2);
        assert_eq!(tranche_anciennete(181), 3);
    }

    #[test]
    fn natures_connues() {
        assert!(nature_valide("injonction").is_ok());
        assert!(nature_valide("saisie").is_err());
        assert_eq!(
            crate::paiements_recouvrement::mois_ecoules(d(2027, 1, 1), d(2027, 7, 1)),
            6
        );
    }
}
