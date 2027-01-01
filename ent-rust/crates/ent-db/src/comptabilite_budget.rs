//! Socle 48 (comptabilité), lot CG2 : le **budget en versions** (`§10`, migration 2966).
//!
//! Une version naît en brouillon, se propose, puis se vote (date, instance, référence de la délibération) : la version votée est figée
//! et sert de **budget courant**. Une décision modificative est une nouvelle version (rectificative) copiée de la dernière version
//! votée. Une seule version est en cours (brouillon ou proposée) par exercice. Une ligne budgète un compte de charge ou de produit ;
//! le suivi compare le voté au **réalisé** des écritures validées (voté, réalisé, disponible, taux, alerte à 80 % puis 100 %).
//!
//! Les enveloppes et crédits par discipline sont dans `comptabilite_enveloppes`. Un brouillon se pré-remplit, après vérification, depuis une
//! simulation de tarifs (24) et la masse salariale agrégée (49). Les scénarios se font par variation d'un brouillon ; le document de présentation au conseil est rendu en PDF.

use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

type LigneBrute = (Uuid, Uuid, i32, String, String, String, Option<NaiveDate>, Option<String>, Option<String>, i64, i64);

const COLONNES: &str = "b.id, b.exercice_id, b.version, b.nature, b.etat, b.libelle, b.date_vote, b.instance, b.deliberation_ref, \
     COALESCE((SELECT sum(l.montant_centimes) FROM ent_cg_budget_ligne l \
                 JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
                WHERE l.etablissement_id = b.etablissement_id AND l.budget_id = b.id AND c.classe = 6), 0)::BIGINT, \
     COALESCE((SELECT sum(l.montant_centimes) FROM ent_cg_budget_ligne l \
                 JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
                WHERE l.etablissement_id = b.etablissement_id AND l.budget_id = b.id AND c.classe = 7), 0)::BIGINT";

fn vers_dto(r: LigneBrute) -> BudgetDto {
    BudgetDto {
        id: r.0,
        exercice_id: r.1,
        version: r.2,
        nature: r.3,
        etat: r.4,
        libelle: r.5,
        date_vote: r.6,
        instance: r.7,
        deliberation_ref: r.8,
        total_charges_centimes: r.9,
        total_produits_centimes: r.10,
    }
}

async fn budget_dto(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<BudgetDto, EntDbError> {
    let r: Option<LigneBrute> = sqlx::query_as(&format!(
        "SELECT {COLONNES} FROM ent_cg_budget b WHERE b.etablissement_id = $1 AND b.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(vers_dto).ok_or_else(|| refus("budget inconnu"))
}

/// Réalisé des écritures validées d'un exercice par compte de charge (débit − crédit) ou de produit (crédit − débit) : (numéro, libellé, classe, montant).
async fn realise_par_compte(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
) -> Result<Vec<(String, String, i16, i64)>, EntDbError> {
    sqlx::query_as(
        "SELECT c.numero, c.libelle, c.classe, \
                sum(CASE WHEN c.classe = 6 THEN l.debit_centimes - l.credit_centimes ELSE l.credit_centimes - l.debit_centimes END)::BIGINT \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                AND e.etat = 'validee' AND e.exercice_id = $2 \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id AND c.classe IN (6, 7) \
          WHERE l.etablissement_id = $1 \
          GROUP BY c.numero, c.libelle, c.classe ORDER BY c.numero",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn conflit_unique(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
            conflit("une version de ce budget est déjà en cours pour cet exercice")
        }
        _ => db(e),
    }
}

fn euros(c: i64) -> String {
    let signe = if c < 0 { "-" } else { "" };
    let c = c.unsigned_abs();
    format!("{signe}{},{:02} EUR", c / 100, c % 100)
}

/// Niveau d'alerte d'une ligne : 80 % puis 100 % du voté ; un réalisé sans ligne votée est « hors budget ».
pub(crate) fn niveau_suivi(vote: i64, realise: i64) -> (&'static str, Option<i64>) {
    if vote <= 0 {
        return (if realise > 0 { "hors_budget" } else { "ok" }, None);
    }
    let taux = realise.saturating_mul(100) / vote;
    let niveau = if realise >= vote {
        "depasse"
    } else if realise.saturating_mul(100) >= vote.saturating_mul(80) {
        "alerte_80"
    } else {
        "ok"
    };
    (niveau, Some(taux))
}

impl PgEnt {
    /// Crée une version de budget (`budget.preparer`). Sans budget voté : version 1 (`initial`), éventuellement pré-remplie du réalisé de
    /// l'exercice précédent. Avec un budget voté : décision modificative, copie de la dernière version votée.
    pub async fn cg_creer_budget_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerBudgetBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BudgetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(refus("libellé : 1 à 120 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        // Les créations simultanées pour un même exercice se succèdent.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_cg_budget:' || $1::TEXT, 0))")
            .bind(b.exercice_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let ex: Option<(String, NaiveDate)> = sqlx::query_as(
            "SELECT etat, du FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3",
        )
        .bind(etab)
        .bind(b.exercice_id)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat_ex, debut) = ex.ok_or_else(|| refus("exercice inconnu"))?;
        if etat_ex != "ouvert" {
            return Err(refus("exercice non ouvert : pas de nouveau budget"));
        }
        let versions: Vec<(Uuid, i32, String)> = sqlx::query_as(
            "SELECT id, version, etat FROM ent_cg_budget WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY version",
        )
        .bind(etab)
        .bind(b.exercice_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if versions.iter().any(|v| v.2 != "vote") {
            return Err(conflit("une version de ce budget est déjà en cours pour cet exercice"));
        }
        let base = versions.last().map(|v| v.0);
        let version = versions.last().map_or(1, |v| v.1 + 1);
        if version > 50 {
            return Err(conflit("50 versions au plus par exercice"));
        }
        let nature = if base.is_none() { "initial" } else { "rectificatif" };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_budget (id, etablissement_id, entite_id, exercice_id, version, nature, etat, libelle, base_budget_id, \
                                        cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, 'brouillon', $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(b.exercice_id)
        .bind(version)
        .bind(nature)
        .bind(libelle)
        .bind(base)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(conflit_unique)?;
        if let Some(base) = base {
            sqlx::query(
                "INSERT INTO ent_cg_budget_ligne (id, etablissement_id, budget_id, compte_id, montant_centimes, commentaire, cree_le, maj_le) \
                 SELECT gen_random_uuid(), l.etablissement_id, $3, l.compte_id, l.montant_centimes, l.commentaire, $4, $4 \
                   FROM ent_cg_budget_ligne l \
                   JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id AND c.actif \
                  WHERE l.etablissement_id = $1 AND l.budget_id = $2",
            )
            .bind(etab)
            .bind(base)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else if b.partir_du_realise_precedent {
            let precedent: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND du < $3 ORDER BY du DESC LIMIT 1",
            )
            .bind(etab)
            .bind(entite)
            .bind(debut)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(prec) = precedent {
                for (numero, _, _, montant) in realise_par_compte(&mut tx, etab, prec).await? {
                    if montant > 0 {
                        sqlx::query(
                            "INSERT INTO ent_cg_budget_ligne (id, etablissement_id, budget_id, compte_id, montant_centimes, cree_le, maj_le) \
                             SELECT gen_random_uuid(), $1, $2, c.id, $4, $5, $5 FROM ent_cg_compte c \
                              WHERE c.etablissement_id = $1 AND c.entite_id = $6 AND c.numero = $3 AND c.actif",
                        )
                        .bind(etab)
                        .bind(id)
                        .bind(&numero)
                        .bind(montant)
                        .bind(maintenant)
                        .bind(entite)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    }
                }
            }
        }
        geste(&mut tx, etab, actor, "budget_cree", Some(id), None, maintenant).await?;
        let dto = budget_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Fixe le montant d'un compte dans un brouillon ; 0 retire la ligne (`budget.preparer`).
    pub async fn cg_budget_ligne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        b: &LigneBudgetBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BudgetDetailDto, EntDbError> {
        self.cg_budget_lignes_lot_a(etab, actor, role, budget, std::slice::from_ref(b), maintenant).await
    }

    /// Écrit plusieurs lignes vérifiées dans un brouillon : toutes, ou aucune (`budget.preparer`).
    pub async fn cg_budget_lignes_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        lignes: &[LigneBudgetBody],
        maintenant: DateTime<Utc>,
    ) -> Result<BudgetDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        if lignes.is_empty() || lignes.len() > 200 {
            return Err(refus("1 à 200 lignes à la fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        brouillon_verrouille(&mut tx, etab, entite, budget).await?;
        for l in lignes {
            ecrire_ligne(&mut tx, etab, entite, budget, l, actor, maintenant).await?;
        }
        let detail = detail(&mut tx, etab, budget).await?;
        tx.commit().await.map_err(db)?;
        Ok(detail)
    }

    /// Montants **proposés** pour un brouillon depuis une simulation de tarifs et la masse salariale. N'écrit rien.
    pub async fn cg_budget_proposition_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        b: &PropositionBudgetBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PropositionBudgetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        if b.simulation_id.is_none() && b.masse_mois.is_none() {
            return Err(refus("choisir une simulation de tarifs, un mois de paie, ou les deux"));
        }
        let mensualites = b.mensualites.unwrap_or(12);
        let charges = b.charges_patronales_pour_cent.unwrap_or(42);
        if !(1..=15).contains(&mensualites) || !(0..=100).contains(&charges) {
            return Err(refus("mensualités de 1 à 15, charges patronales de 0 à 100 %"));
        }
        // Chaque source garde son propre droit : simulation des tarifs, masse salariale agrégée.
        let simulation = match b.simulation_id {
            Some(id) => Some(self.calculer_simulation_for_actor(etab, actor, role, id).await?),
            None => None,
        };
        let masse = match b.masse_mois {
            Some(mois) => Some(self.rh_masse_salariale_a(etab, actor, role, mois).await?),
            None => None,
        };
        let mut avertissements = Vec::new();
        let mut montants: BTreeMap<String, (i64, String)> = BTreeMap::new();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        brouillon_verrouille(&mut tx, etab, entite, budget).await?;
        if let Some(sim) = simulation {
            let comptes: Vec<(String, String)> =
                sqlx::query_as("SELECT code, compte_produit FROM ent_fin_article WHERE etablissement_id = $1")
                    .bind(etab)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?;
            let comptes: BTreeMap<String, String> = comptes.into_iter().collect();
            for a in &sim.par_article {
                let compte = comptes.get(&a.article_code).cloned().unwrap_or_else(|| "706000".into());
                let e = montants.entry(compte).or_insert((0, format!("Tarifs simulés « {} » ({})", sim.libelle, sim.annee_scolaire)));
                e.0 = e.0.saturating_add(a.produit_simule_centimes);
            }
        }
        if let Some(m) = masse {
            match m.total_base_centimes {
                Some(total) => {
                    let annuel = total.saturating_mul(i64::from(mensualites));
                    let origine = format!("Salaires de base de {} × {mensualites}", m.mois.format("%m/%Y"));
                    montants.insert("641000".into(), (annuel, origine));
                    montants.insert(
                        "645000".into(),
                        (annuel.saturating_mul(i64::from(charges)) / 100, format!("Charges patronales estimées à {charges} %")),
                    );
                    avertissements.push("Salaires de base seulement : primes, remplacements et revalorisations à ajouter à la main.".into());
                }
                None => avertissements.push("Effectif trop petit : la masse salariale reste masquée, à saisir à la main.".into()),
            }
        }
        let mut lignes = Vec::new();
        for (numero, (montant, origine)) in montants {
            if montant <= 0 {
                continue;
            }
            let compte: Option<(String, i64)> = sqlx::query_as(
                "SELECT c.libelle, COALESCE((SELECT l.montant_centimes FROM ent_cg_budget_ligne l \
                          WHERE l.etablissement_id = c.etablissement_id AND l.budget_id = $4 AND l.compte_id = c.id), 0)::BIGINT \
                   FROM ent_cg_compte c WHERE c.etablissement_id = $1 AND c.entite_id = $2 AND c.numero = $3 AND c.actif \
                    AND c.classe IN (6, 7)",
            )
            .bind(etab)
            .bind(entite)
            .bind(&numero)
            .bind(budget)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match compte {
                Some((compte_libelle, actuel_centimes)) => lignes.push(LigneProposeeDto {
                    compte_numero: numero,
                    compte_libelle,
                    actuel_centimes,
                    propose_centimes: montant,
                    origine,
                }),
                None => avertissements.push(format!("Compte {numero} absent ou inactif au plan comptable : {} non proposés.", euros(montant))),
            }
        }
        geste(&mut tx, etab, actor, "budget_proposition", Some(budget), None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(PropositionBudgetDto { lignes, avertissements })
    }

    /// Propose la version à l'instance (`budget.preparer`) : au moins une ligne ; brouillon → proposé.
    pub async fn cg_budget_proposer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<BudgetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat = verrouiller(&mut tx, etab, budget).await?;
        if etat != "brouillon" {
            return Err(conflit("seul un brouillon se propose"));
        }
        let nb: i64 =
            sqlx::query_scalar("SELECT count(*) FROM ent_cg_budget_ligne WHERE etablissement_id = $1 AND budget_id = $2")
                .bind(etab)
                .bind(budget)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if nb == 0 {
            return Err(refus("un budget sans ligne ne se propose pas"));
        }
        sqlx::query(
            "UPDATE ent_cg_budget SET etat = 'propose', propose_par_user_id = $3, propose_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(budget)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(&mut tx, etab, actor, "budget_propose", Some(budget), None, maintenant).await?;
        let dto = budget_dto(&mut tx, etab, budget).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Renvoie une version proposée en brouillon (l'instance demande des changements ; `budget.preparer`).
    pub async fn cg_budget_renvoyer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<BudgetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat = verrouiller(&mut tx, etab, budget).await?;
        if etat != "propose" {
            return Err(conflit("seule une version proposée se renvoie en brouillon"));
        }
        sqlx::query(
            "UPDATE ent_cg_budget SET etat = 'brouillon', propose_par_user_id = NULL, propose_le = NULL \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(budget)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(&mut tx, etab, actor, "budget_renvoye", Some(budget), None, maintenant).await?;
        let dto = budget_dto(&mut tx, etab, budget).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Scénario : applique une variation aux montants d'un brouillon (`budget.preparer`), en points de base.
    pub async fn cg_budget_variation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        b: &VariationBudgetBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BudgetDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        for bp in [b.charges_bp, b.produits_bp] {
            if !(-5_000..=10_000).contains(&bp) {
                return Err(refus("variation : de -50 % à +100 %"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if verrouiller(&mut tx, etab, budget).await? != "brouillon" {
            return Err(conflit("seul un brouillon se modifie"));
        }
        // Arrondi au centime le plus proche : dans la plage permise, aucune ligne ne tombe à zéro.
        for (classe, bp) in [(6_i16, b.charges_bp), (7_i16, b.produits_bp)] {
            sqlx::query(
                "UPDATE ent_cg_budget_ligne l SET montant_centimes = (l.montant_centimes * (10000 + $3) + 5000) / 10000, maj_le = $5 \
                   FROM ent_cg_compte c WHERE l.etablissement_id = $1 AND l.budget_id = $2 AND c.etablissement_id = l.etablissement_id \
                    AND c.id = l.compte_id AND c.classe = $4 AND (l.montant_centimes * (10000 + $3) + 5000) / 10000 > 0",
            )
            .bind(etab)
            .bind(budget)
            .bind(i64::from(bp))
            .bind(classe)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(&mut tx, etab, actor, "budget_variation", Some(budget), None, maintenant).await?;
        let out = detail(&mut tx, etab, budget).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Document de présentation au conseil : la version choisie, la version votée de l'exercice précédent et son réalisé.
    pub async fn cg_budget_presentation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FichierBudgetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = detail(&mut tx, etab, budget).await?;
        let entite = entite_id(&mut tx, etab).await?;
        let precedent: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT p.id, (SELECT b.id FROM ent_cg_budget b WHERE b.etablissement_id = p.etablissement_id AND b.exercice_id = p.id \
                              AND b.etat = 'vote' ORDER BY b.version DESC LIMIT 1) \
               FROM ent_cg_exercice x JOIN ent_cg_exercice p ON p.etablissement_id = x.etablissement_id AND p.entite_id = x.entite_id AND p.du < x.du \
              WHERE x.etablissement_id = $1 AND x.id = $2 AND x.entite_id = $3 ORDER BY p.du DESC LIMIT 1",
        )
        .bind(etab)
        .bind(d.budget.exercice_id)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let mut comptes: BTreeMap<String, (String, i16, i64, i64, i64)> = BTreeMap::new();
        for l in &d.lignes {
            comptes.insert(l.compte_numero.clone(), (l.compte_libelle.clone(), l.classe, l.montant_centimes, 0, 0));
        }
        if let Some((exercice, vote)) = precedent {
            if let Some(vote) = vote {
                for l in detail(&mut tx, etab, vote).await?.lignes {
                    comptes.entry(l.compte_numero).or_insert((l.compte_libelle, l.classe, 0, 0, 0)).3 = l.montant_centimes;
                }
            }
            for (numero, libelle, classe, realise) in realise_par_compte(&mut tx, etab, exercice).await? {
                comptes.entry(numero).or_insert((libelle, classe, 0, 0, 0)).4 = realise;
            }
        }
        let jour = crate::comptabilite_fournisseurs::jour_paris_db(&mut tx, maintenant).await?;
        tx.commit().await.map_err(db)?;

        let mut lignes = vec![
            format!("{} (version {}, {})", d.budget.libelle, d.budget.version, if d.budget.etat == "vote" { "votée" } else { "projet" }),
            format!("Édité le {}", jour.format("%d/%m/%Y")),
            "Colonnes : budget présenté / voté à l'exercice précédent / réalisé à l'exercice précédent".to_string(),
        ];
        for (classe, titre) in [(6_i16, "CHARGES"), (7_i16, "PRODUITS")] {
            lignes.push(String::new());
            lignes.push(titre.to_string());
            let mut totaux = (0_i64, 0_i64, 0_i64);
            for (numero, (libelle, _, a, b, c)) in comptes.iter().filter(|(_, v)| v.1 == classe) {
                lignes.push(format!("{numero} {libelle} : {} / {} / {}", euros(*a), euros(*b), euros(*c)));
                totaux = (totaux.0 + a, totaux.1 + b, totaux.2 + c);
            }
            lignes.push(format!("Total {titre} : {} / {} / {}", euros(totaux.0), euros(totaux.1), euros(totaux.2)));
        }
        let resultat = d.budget.total_produits_centimes - d.budget.total_charges_centimes;
        lignes.push(String::new());
        lignes.push(format!("Résultat prévisionnel : {}", euros(resultat)));
        let pdf = ent_pdf::rendre_lignes(
            ent_pdf::Meta { titre: "Budget présenté au conseil".into(), auteur: "ScolIA".into(), creation: None },
            "Budget",
            &lignes,
        );
        Ok(FichierBudgetDto {
            nom: format!("budget-version-{}.pdf", d.budget.version),
            contenu_base64: crate::droits_remise::base64_encoder(&pdf),
        })
    }

    /// Enregistre le vote d'une version proposée (`budget.voter`) : elle est figée et devient le budget courant.
    pub async fn cg_budget_voter_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        b: &VoterBudgetBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BudgetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetVoter).await?;
        let instance = b.instance.trim();
        if instance.is_empty() || instance.chars().count() > 80 {
            return Err(refus("instance : 1 à 80 caractères"));
        }
        let deliberation = b.deliberation_ref.as_deref().map(str::trim).filter(|d| !d.is_empty());
        if deliberation.is_some_and(|d| d.chars().count() > 80) {
            return Err(refus("référence de la délibération : 80 caractères au plus"));
        }
        if b.date_vote > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus("la date du vote ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat = verrouiller(&mut tx, etab, budget).await?;
        if etat != "propose" {
            return Err(conflit("seule une version proposée se vote"));
        }
        sqlx::query(
            "UPDATE ent_cg_budget SET etat = 'vote', date_vote = $3, instance = $4, deliberation_ref = $5, \
                    vote_par_user_id = $6, vote_le = $7 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(budget)
        .bind(b.date_vote)
        .bind(instance)
        .bind(deliberation)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(&mut tx, etab, actor, "budget_vote", Some(budget), None, maintenant).await?;
        let dto = budget_dto(&mut tx, etab, budget).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Supprime un brouillon et ses lignes (`budget.preparer`) ; une version proposée ou votée ne se supprime pas.
    pub async fn cg_budget_supprimer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetPreparer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat = verrouiller(&mut tx, etab, budget).await?;
        if etat != "brouillon" {
            return Err(conflit("seul un brouillon se supprime"));
        }
        sqlx::query("DELETE FROM ent_cg_budget_ligne WHERE etablissement_id = $1 AND budget_id = $2")
            .bind(etab)
            .bind(budget)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("DELETE FROM ent_cg_budget WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(budget)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(&mut tx, etab, actor, "budget_supprime", Some(budget), None, maintenant).await?;
        tx.commit().await.map_err(db)
    }

    /// Les versions d'un exercice, de la plus récente à la plus ancienne (`budget.lire`).
    pub async fn cg_budgets_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<Vec<BudgetDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<LigneBrute> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_cg_budget b WHERE b.etablissement_id = $1 AND b.exercice_id = $2 ORDER BY b.version DESC"
        ))
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(vers_dto).collect())
    }

    /// Une version et ses lignes (`budget.lire`).
    pub async fn cg_budget_detail_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        budget: Uuid,
    ) -> Result<BudgetDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = detail(&mut tx, etab, budget).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Suivi voté / réalisé / disponible / taux d'un exercice sur son budget courant, la dernière version votée (`budget.lire`).
    pub async fn cg_budget_suivi_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<SuiviBudgetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: Option<bool> =
            sqlx::query_scalar("SELECT true FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(exercice)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if ok.is_none() {
            return Err(refus("exercice inconnu"));
        }
        let courant: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_budget WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'vote' ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (budget, votes) = match courant {
            Some(id) => {
                let d = detail(&mut tx, etab, id).await?;
                (Some(d.budget), d.lignes)
            }
            None => (None, Vec::new()),
        };
        let realise = realise_par_compte(&mut tx, etab, exercice).await?;
        tx.commit().await.map_err(db)?;
        // numéro → (libellé, classe, voté, réalisé)
        let mut par_compte: BTreeMap<String, (String, i16, i64, i64)> = BTreeMap::new();
        for l in votes {
            par_compte.insert(l.compte_numero, (l.compte_libelle, l.classe, l.montant_centimes, 0));
        }
        for (numero, libelle, classe, montant) in realise {
            let e = par_compte.entry(numero).or_insert((libelle, classe, 0, 0));
            e.3 = montant;
        }
        let mut out = SuiviBudgetDto {
            budget,
            lignes: Vec::new(),
            vote_charges_centimes: 0,
            realise_charges_centimes: 0,
            vote_produits_centimes: 0,
            realise_produits_centimes: 0,
        };
        for (numero, (libelle, classe, vote, realise)) in par_compte {
            let (niveau, taux) = niveau_suivi(vote, realise);
            if classe == 6 {
                out.vote_charges_centimes += vote;
                out.realise_charges_centimes += realise;
            } else {
                out.vote_produits_centimes += vote;
                out.realise_produits_centimes += realise;
            }
            out.lignes.push(SuiviBudgetLigneDto {
                compte_numero: numero,
                compte_libelle: libelle,
                classe,
                vote_centimes: vote,
                realise_centimes: realise,
                disponible_centimes: vote - realise,
                taux_pour_cent: taux,
                niveau: niveau.into(),
            });
        }
        Ok(out)
    }
}

/// Verrouille le budget et rend son état ; un budget d'une autre entité ou inconnu est refusé.
/// Verrouille le budget : seul un brouillon reçoit des lignes.
async fn brouillon_verrouille(conn: &mut PgConnection, etab: Uuid, entite: Uuid, budget: Uuid) -> Result<(), EntDbError> {
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_budget WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(budget)
        .bind(entite)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(refus("budget inconnu")),
            Some("brouillon") => {}
            Some(_) => return Err(conflit("version proposée ou votée : lignes figées (créer une décision modificative)")),
        }
    Ok(())
}

async fn ecrire_ligne(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    budget: Uuid,
    b: &LigneBudgetBody,
    actor: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
        if b.montant_centimes < 0 || b.montant_centimes > 100_000_000_000 {
            return Err(refus("montant : de 0 à 1 milliard d'euros"));
        }
        let commentaire = b.commentaire.as_deref().map(str::trim).filter(|c| !c.is_empty());
        if commentaire.is_some_and(|c| c.chars().count() > 300) {
            return Err(refus("commentaire : 300 caractères au plus"));
        }
        let compte: Option<(Uuid, i16)> = sqlx::query_as(
            "SELECT id, classe FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.compte_numero.trim())
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (compte, classe) = compte.ok_or_else(|| refus("compte inconnu ou inactif"))?;
        if !(6..=7).contains(&classe) {
            return Err(refus("seuls les comptes de charge (6) et de produit (7) se budgètent"));
        }
        if b.montant_centimes == 0 {
            sqlx::query("DELETE FROM ent_cg_budget_ligne WHERE etablissement_id = $1 AND budget_id = $2 AND compte_id = $3")
                .bind(etab)
                .bind(budget)
                .bind(compte)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            geste(conn, etab, actor, "budget_ligne_retiree", Some(budget), None, maintenant).await?;
        } else {
            let nb: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_cg_budget_ligne WHERE etablissement_id = $1 AND budget_id = $2 AND compte_id <> $3",
            )
            .bind(etab)
            .bind(budget)
            .bind(compte)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if nb >= 1000 {
                return Err(conflit("1 000 lignes au plus par budget"));
            }
            sqlx::query(
                "INSERT INTO ent_cg_budget_ligne (id, etablissement_id, budget_id, compte_id, montant_centimes, commentaire, cree_le, maj_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $7) \
                 ON CONFLICT (etablissement_id, budget_id, compte_id) \
                 DO UPDATE SET montant_centimes = EXCLUDED.montant_centimes, commentaire = EXCLUDED.commentaire, maj_le = EXCLUDED.maj_le",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(budget)
            .bind(compte)
            .bind(b.montant_centimes)
            .bind(commentaire)
            .bind(maintenant)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            geste(conn, etab, actor, "budget_ligne_saisie", Some(budget), None, maintenant).await?;
        }
    Ok(())
}

async fn verrouiller(conn: &mut PgConnection, etab: Uuid, budget: Uuid) -> Result<String, EntDbError> {
    let entite = entite_id(conn, etab).await?;
    let etat: Option<String> = sqlx::query_scalar(
        "SELECT etat FROM ent_cg_budget WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
    )
    .bind(etab)
    .bind(budget)
    .bind(entite)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    etat.ok_or_else(|| refus("budget inconnu"))
}

async fn detail(conn: &mut PgConnection, etab: Uuid, budget: Uuid) -> Result<BudgetDetailDto, EntDbError> {
    let dto = budget_dto(conn, etab, budget).await?;
    let rows: Vec<(String, String, i16, i64, Option<String>)> = sqlx::query_as(
        "SELECT c.numero, c.libelle, c.classe, l.montant_centimes, l.commentaire \
           FROM ent_cg_budget_ligne l \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND l.budget_id = $2 ORDER BY c.numero",
    )
    .bind(etab)
    .bind(budget)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(BudgetDetailDto {
        budget: dto,
        lignes: rows
            .into_iter()
            .map(|(numero, libelle, classe, montant, commentaire)| LigneBudgetDto {
                compte_numero: numero,
                compte_libelle: libelle,
                classe,
                montant_centimes: montant,
                commentaire,
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::niveau_suivi;

    #[test]
    fn alertes_a_80_puis_100_pour_cent() {
        assert_eq!(niveau_suivi(10_000, 0), ("ok", Some(0)));
        assert_eq!(niveau_suivi(10_000, 7_999), ("ok", Some(79)));
        assert_eq!(niveau_suivi(10_000, 8_000), ("alerte_80", Some(80)));
        assert_eq!(niveau_suivi(10_000, 9_999), ("alerte_80", Some(99)));
        assert_eq!(niveau_suivi(10_000, 10_000), ("depasse", Some(100)));
        assert_eq!(niveau_suivi(10_000, 25_000), ("depasse", Some(250)));
    }

    #[test]
    fn realise_sans_ligne_votee_est_hors_budget() {
        assert_eq!(niveau_suivi(0, 1), ("hors_budget", None));
        assert_eq!(niveau_suivi(0, 0), ("ok", None));
    }
}
