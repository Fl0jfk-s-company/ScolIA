//! Socle 49 (paie), lot RH2a (`docs/socles/49_PAIE.md` §20.2, §22, §25 ; RHP-118 à RHP-125, RHP-132, RR-11) : contrats,
//! avenants, rémunération de référence.
//!
//! * **contrat** : préparé (`rh.contrat.preparer`), puis signé (`rh.contrat.signer`, deux dates de signature attestées) ; un
//!   contrat signé est **immuable** (déclencheur) : toute évolution passe par un avenant ;
//! * **CDD** (RR-11) : motif obligatoire, terme précis (ou imprécis pour les seuls motifs « remplacement » et « objet défini »),
//!   remplaçant obligatoire pour un remplacement ; un CDI n'a pas de fin ; un seul contrat vivant à la fois par salarié ;
//! * **avenant** : préparé puis signé ; la quotité effective à une date tient compte des avenants signés ;
//! * **rémunération de référence** (`paie.remunerations.gerer`, lecture `paie.lire_remunerations`) : en centimes, périodes sans
//!   chevauchement, seulement sur un contrat signé ; la lecture est journalisée ;
//! * le salarié lit SON contrat sans identifiant en paramètre (§22.2), sans la rémunération.
//!
//! Hors de ce lot : modèles et génération des documents (juriste, Q-RH5), signature électronique du socle 7, DPAE, engagement
//! du socle 6, période d'essai et alertes (RH6), ruptures (RH2b).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::{journaliser, journaliser_detail};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sqlx::PgConnection;
use uuid::Uuid;

pub const MOTIFS_CDD: [&str; 5] = [
    "remplacement",
    "accroissement_temporaire",
    "saisonnier",
    "usage",
    "objet_defini",
];
pub const OBJETS_AVENANT: [&str; 6] = [
    "quotite",
    "poste",
    "classification",
    "remuneration",
    "duree",
    "autre",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn exclusion(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01"))
}

#[derive(sqlx::FromRow)]
struct LigneContrat {
    id: Uuid,
    salarie_id: Uuid,
    type_contrat: String,
    motif_cdd: Option<String>,
    remplace_salarie_id: Option<Uuid>,
    du: NaiveDate,
    au: Option<NaiveDate>,
    terme_imprecis: bool,
    quotite_bps: i32,
    duree_hebdo_minutes: Option<i32>,
    anciennete_du: NaiveDate,
    essai_fin: Option<NaiveDate>,
    essai_renouvele_fin: Option<NaiveDate>,
    document_id: Option<Uuid>,
    etat: String,
    signe_salarie_le: Option<NaiveDate>,
    signe_employeur_le: Option<NaiveDate>,
    fin_le: Option<NaiveDate>,
    fin_motif: Option<String>,
}

const COLONNES_CONTRAT: &str = "id, salarie_id, type_contrat, motif_cdd, remplace_salarie_id, du, au, terme_imprecis, \
        quotite_bps, duree_hebdo_minutes, anciennete_du, essai_fin, essai_renouvele_fin, document_id, etat, \
        signe_salarie_le, signe_employeur_le, fin_le, fin_motif";

async fn avenants(
    conn: &mut PgConnection,
    etab: Uuid,
    contrat: Uuid,
) -> Result<Vec<AvenantDto>, EntDbError> {
    let l: Vec<(Uuid, NaiveDate, String, Option<i32>, Option<NaiveDate>, Option<NaiveDate>)> =
        sqlx::query_as(
            "SELECT id, effet_le, objet, nouvelle_quotite_bps, nouveau_terme, signe_le FROM ent_rh_avenant \
              WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY effet_le, cree_le, id",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, effet_le, objet, nouvelle_quotite_bps, nouveau_terme, signe_le)| AvenantDto {
                id,
                effet_le,
                objet,
                nouvelle_quotite_bps,
                nouveau_terme,
                signe_le,
            },
        )
        .collect())
}

async fn contrat_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneContrat,
    jour: NaiveDate,
) -> Result<ContratDto, EntDbError> {
    let av = avenants(conn, etab, l.id).await?;
    // Quotité effective : le dernier avenant SIGNÉ de quotité déjà en vigueur au jour demandé.
    let quotite = av
        .iter()
        .filter(|a| a.signe_le.is_some() && a.effet_le <= jour)
        .filter_map(|a| a.nouvelle_quotite_bps)
        .next_back()
        .unwrap_or(l.quotite_bps);
    Ok(ContratDto {
        id: l.id,
        salarie_id: l.salarie_id,
        type_contrat: l.type_contrat,
        motif_cdd: l.motif_cdd,
        remplace_salarie_id: l.remplace_salarie_id,
        du: l.du,
        au: l.au,
        terme_imprecis: l.terme_imprecis,
        quotite_bps: l.quotite_bps,
        duree_hebdo_minutes: l.duree_hebdo_minutes,
        anciennete_du: l.anciennete_du,
        essai_fin: l.essai_fin,
        essai_renouvele_fin: l.essai_renouvele_fin,
        document_id: l.document_id,
        etat: l.etat,
        signe_salarie_le: l.signe_salarie_le,
        signe_employeur_le: l.signe_employeur_le,
        fin_le: l.fin_le,
        fin_motif: l.fin_motif,
        quotite_effective_bps: quotite,
        avenants: av,
    })
}

async fn document_rh_de_l_agent(
    conn: &mut PgConnection,
    etab: Uuid,
    salarie: Uuid,
    document: Uuid,
) -> Result<(), EntDbError> {
    let ok: Option<bool> = sqlx::query_scalar(
        "SELECT true FROM ent_doc_document d JOIN ent_rh_salarie s ON s.etablissement_id = d.etablissement_id \
            AND s.agent_id = d.agent_id WHERE d.etablissement_id = $1 AND d.id = $2 AND s.id = $3 \
            AND d.sujet_type = 'agent' AND d.domaine = 'rh' AND d.etat IN ('emis', 'depose', 'accepte', 'verse')",
    )
    .bind(etab)
    .bind(document)
    .bind(salarie)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    ok.map(|_| ()).ok_or_else(|| {
        refus("le document doit être un document RH de cet agent, déposé et non annulé")
    })
}

/// Applique le nouveau terme d'un avenant de durée signé (le déclencheur n'accepte que ce chemin).
#[allow(clippy::too_many_arguments)]
async fn appliquer_terme(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    salarie: Uuid,
    contrat: Uuid,
    avenant: Uuid,
    terme: NaiveDate,
    jour: NaiveDate,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_rh_contrat SET au = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(contrat)
        .bind(terme)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            if exclusion(&e) {
                conflit("le nouveau terme chevauche un autre contrat du salarié")
            } else {
                db(e)
            }
        })?;
    sqlx::query(
        "UPDATE ent_rh_avenant SET applique_le = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(avenant)
    .bind(jour)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    journaliser(
        conn,
        etab,
        actor,
        "terme_modifie",
        Some(salarie),
        Some(contrat),
        maintenant,
    )
    .await
}

impl PgEnt {
    /// Prépare un contrat (`rh.contrat.preparer`).
    pub async fn rh_preparer_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &PreparerContratBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ContratDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhContratPreparer)
            .await?;
        if !crate::paie_rh1b::TYPES_CONTRAT.contains(&s.type_contrat.as_str()) {
            return Err(refus("type de contrat inconnu"));
        }
        if let Some(m) = &s.motif_cdd {
            if !MOTIFS_CDD.contains(&m.as_str()) {
                return Err(refus("motif de CDD inconnu"));
            }
        }
        let cdd = s.type_contrat == "cdd";
        if cdd && s.motif_cdd.is_none() {
            return Err(refus("un CDD exige un motif"));
        }
        if !cdd && (s.motif_cdd.is_some() || s.terme_imprecis) {
            return Err(refus("seul un CDD porte un motif et un terme imprécis"));
        }
        if cdd && s.au.is_none() && !s.terme_imprecis {
            return Err(refus("un CDD exige un terme (ou un terme imprécis pour un remplacement ou un objet défini)"));
        }
        if s.terme_imprecis
            && !matches!(
                s.motif_cdd.as_deref(),
                Some("remplacement" | "objet_defini")
            )
        {
            return Err(refus(
                "le terme imprécis n'est admis que pour un remplacement ou un objet défini",
            ));
        }
        if (s.motif_cdd.as_deref() == Some("remplacement")) != s.remplace_salarie_id.is_some() {
            return Err(refus(
                "le salarié remplacé est exigé pour un remplacement, et pour lui seul",
            ));
        }
        if s.type_contrat == "cdi" && s.au.is_some() {
            return Err(refus("un CDI n'a pas de date de fin"));
        }
        if s.au.is_some_and(|au| au < s.du) {
            return Err(refus("la fin précède le début du contrat"));
        }
        if !(1..=10_000).contains(&s.quotite_bps) {
            return Err(refus("quotité de 1 à 10 000 points de base"));
        }
        if s.duree_hebdo_minutes
            .is_some_and(|m| !(1..=3_000).contains(&m))
        {
            return Err(refus("durée hebdomadaire hors limites"));
        }
        if s.essai_fin.is_some_and(|e| e < s.du) {
            return Err(refus("la fin de l'essai précède le début du contrat"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(introuvable());
        }
        if let Some(r) = s.remplace_salarie_id {
            let ok: Option<bool> = sqlx::query_scalar(
                "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 AND id <> $3",
            )
            .bind(etab)
            .bind(r)
            .bind(salarie)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if ok.is_none() {
                return Err(refus(
                    "le salarié remplacé doit être un autre salarié de l'établissement",
                ));
            }
        }
        if let Some(d) = s.document_id {
            document_rh_de_l_agent(&mut tx, etab, salarie, d).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_contrat (id, etablissement_id, salarie_id, type_contrat, motif_cdd, remplace_salarie_id, \
                    du, au, terme_imprecis, quotite_bps, duree_hebdo_minutes, anciennete_du, essai_fin, document_id, \
                    cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(&s.type_contrat)
        .bind(s.motif_cdd.as_deref())
        .bind(s.remplace_salarie_id)
        .bind(s.du)
        .bind(s.au)
        .bind(s.terme_imprecis)
        .bind(s.quotite_bps)
        .bind(s.duree_hebdo_minutes)
        .bind(s.anciennete_du.unwrap_or(s.du))
        .bind(s.essai_fin)
        .bind(s.document_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if exclusion(&e) {
                conflit("ce salarié a déjà un contrat vivant sur cette période")
            } else {
                db(e)
            }
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "contrat_prepare",
            Some(salarie),
            Some(id),
            Some(&s.type_contrat),
            maintenant,
        )
        .await?;
        let l: LigneContrat = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONTRAT} FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let dto = contrat_dto(&mut tx, etab, l, s.du).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Atteste la signature (`rh.contrat.signer`) : le contrat devient immuable.
    pub async fn rh_signer_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &SignerBody,
        maintenant: DateTime<Utc>,
        jour: NaiveDate,
    ) -> Result<ContratDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhContratSigner)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Séparation des tâches : le préparateur ne signe pas son propre contrat ; dates de signature plausibles.
        let (cree_par, debut, interesse): (Uuid, NaiveDate, Uuid) = sqlx::query_as(
            "SELECT cree_par_user_id, du, salarie_id FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 AND etat = 'prepare'",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("seul un contrat préparé peut être signé"))?;
        // On ne signe pas son propre contrat (R-RH41).
        if crate::individu::meme_individu(&mut tx, etab, cree_par, actor).await?
            || crate::paie_rh3b::est_soi_meme(&mut tx, etab, interesse, actor).await?
        {
            return Err(EntDbError::Forbidden);
        }
        for d in [s.signe_salarie_le, s.signe_employeur_le] {
            if d > jour || d < debut - chrono::Duration::days(366) {
                return Err(refus(
                    "date de signature impossible (future, ou antérieure de plus d'un an au début du contrat)",
                ));
            }
        }
        // R-RH49 et R-RH44.
        crate::paie_rh_garanties::exiger_delegation(&mut tx, etab, Some(actor), "contrats", jour)
            .await?;
        crate::paie_rh_garanties::exiger_cumul(&mut tx, etab, interesse, debut).await?;
        let (salarie, du): (Uuid, NaiveDate) = sqlx::query_as(
            "UPDATE ent_rh_contrat SET etat = 'signe', signe_salarie_le = $3, signe_employeur_le = $4, signe_par_user_id = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'prepare' RETURNING salarie_id, du",
        )
        .bind(etab)
        .bind(contrat)
        .bind(s.signe_salarie_le)
        .bind(s.signe_employeur_le)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("seul un contrat préparé peut être signé"))?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "contrat_signe",
            Some(salarie),
            Some(contrat),
            maintenant,
        )
        .await?;
        let l: LigneContrat = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONTRAT} FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let dto = contrat_dto(&mut tx, etab, l, du).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Annule un contrat **préparé** (`rh.contrat.preparer`) ; un contrat signé ne s'annule pas ici (rupture, RH2b).
    pub async fn rh_annuler_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhContratPreparer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salarie: Uuid = sqlx::query_scalar(
            "UPDATE ent_rh_contrat SET etat = 'annule' WHERE etablissement_id = $1 AND id = $2 AND etat = 'prepare' \
              RETURNING salarie_id",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("seul un contrat préparé peut être annulé"))?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "contrat_annule",
            Some(salarie),
            Some(contrat),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Contrats d'un salarié et leurs avenants (`rh.dossier.lire`), jamais la rémunération.
    pub async fn rh_contrats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<ContratDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ls: Vec<LigneContrat> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONTRAT} FROM ent_rh_contrat WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY du, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut r = Vec::new();
        for l in ls {
            r.push(contrat_dto(&mut tx, etab, l, jour).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// « Mon contrat » : le salarié lit les siens, **sans identifiant en paramètre** (§22.2) et sans rémunération.
    pub async fn rh_mes_contrats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<ContratDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ls: Vec<LigneContrat> = sqlx::query_as(
            "SELECT c.id, c.salarie_id, c.type_contrat, c.motif_cdd, c.remplace_salarie_id, c.du, c.au, c.terme_imprecis, \
                    c.quotite_bps, c.duree_hebdo_minutes, c.anciennete_du, c.essai_fin, c.essai_renouvele_fin, \
                    c.document_id, c.etat, c.signe_salarie_le, c.signe_employeur_le, c.fin_le, c.fin_motif \
               FROM ent_rh_contrat c \
               JOIN ent_rh_salarie s ON s.etablissement_id = c.etablissement_id AND s.id = c.salarie_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE c.etablissement_id = $1 AND p.user_id = $2 AND c.etat NOT IN ('prepare', 'annule') \
              ORDER BY c.du, c.id",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if ls.is_empty() {
            return Err(introuvable());
        }
        let mut r = Vec::new();
        for l in ls {
            r.push(contrat_dto(&mut tx, etab, l, jour).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Prépare un avenant à un contrat **signé** (`rh.contrat.preparer`).
    pub async fn rh_preparer_avenant_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &PreparerAvenantBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AvenantDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhContratPreparer)
            .await?;
        if !OBJETS_AVENANT.contains(&s.objet.as_str()) {
            return Err(refus("objet d'avenant inconnu"));
        }
        if s.objet == "quotite"
            && !s
                .nouvelle_quotite_bps
                .is_some_and(|q| (1..=10_000).contains(&q))
        {
            return Err(refus(
                "un avenant de quotité porte la nouvelle quotité (1 à 10 000 points de base)",
            ));
        }
        if s.objet != "quotite" && s.nouvelle_quotite_bps.is_some() {
            return Err(refus(
                "la nouvelle quotité n'accompagne qu'un avenant de quotité",
            ));
        }
        if s.objet == "duree" && s.nouveau_terme.is_none() {
            return Err(refus("un avenant de durée porte le nouveau terme"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, du): (Uuid, NaiveDate) = sqlx::query_as(
            "SELECT salarie_id, du FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 \
                AND etat IN ('signe', 'en_cours')",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("un avenant ne se prépare que sur un contrat signé"))?;
        if s.objet == "duree" {
            let (type_c, imprecis, fin): (String, bool, Option<NaiveDate>) = sqlx::query_as(
                "SELECT type_contrat, terme_imprecis, au FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(contrat)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let t = s.nouveau_terme.unwrap_or(du);
            if type_c == "cdi" || imprecis || fin.is_none() || t < du || t < s.effet_le {
                return Err(refus(
                    "un avenant de durée vise un contrat à terme précis et fixe un terme postérieur à son effet",
                ));
            }
        }
        if s.effet_le < du {
            return Err(refus(
                "l'avenant ne peut pas prendre effet avant le début du contrat",
            ));
        }
        if let Some(d) = s.document_id {
            document_rh_de_l_agent(&mut tx, etab, salarie, d).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_avenant (id, etablissement_id, contrat_id, effet_le, objet, nouvelle_quotite_bps, \
                    nouveau_terme, document_id, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(s.effet_le)
        .bind(&s.objet)
        .bind(s.nouvelle_quotite_bps)
        .bind(s.nouveau_terme)
        .bind(s.document_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "avenant_prepare",
            Some(salarie),
            Some(id),
            Some(&s.objet),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AvenantDto {
            id,
            effet_le: s.effet_le,
            objet: s.objet.clone(),
            nouvelle_quotite_bps: s.nouvelle_quotite_bps,
            nouveau_terme: s.nouveau_terme,
            signe_le: None,
        })
    }

    /// Atteste la signature d'un avenant (`rh.contrat.signer`).
    pub async fn rh_signer_avenant_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        avenant: Uuid,
        signe_le: NaiveDate,
        maintenant: DateTime<Utc>,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhContratSigner)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cree_par, contrat_id, objet, terme, debut, effet, interesse): (
            Uuid,
            Uuid,
            String,
            Option<NaiveDate>,
            NaiveDate,
            NaiveDate,
            Uuid,
        ) =
            sqlx::query_as(
                "SELECT a.cree_par_user_id, a.contrat_id, a.objet, a.nouveau_terme, c.du, a.effet_le, c.salarie_id FROM ent_rh_avenant a \
                   JOIN ent_rh_contrat c ON c.etablissement_id = a.etablissement_id AND c.id = a.contrat_id \
                  WHERE a.etablissement_id = $1 AND a.id = $2 AND a.signe_le IS NULL",
            )
            .bind(etab)
            .bind(avenant)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| conflit("avenant introuvable ou déjà signé"))?;
        // Ni son propre avenant.
        if crate::individu::meme_individu(&mut tx, etab, cree_par, actor).await?
            || crate::paie_rh3b::est_soi_meme(&mut tx, etab, interesse, actor).await?
        {
            return Err(EntDbError::Forbidden);
        }
        if signe_le > jour || signe_le < debut - chrono::Duration::days(366) {
            return Err(refus("date de signature impossible (future, ou antérieure de plus d'un an au début du contrat)"));
        }
        let (contrat,): (Uuid,) = sqlx::query_as(
            "UPDATE ent_rh_avenant SET signe_le = $3, signe_par_user_id = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND signe_le IS NULL RETURNING contrat_id",
        )
        .bind(etab)
        .bind(avenant)
        .bind(signe_le)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("avenant introuvable ou déjà signé"))?;
        debug_assert_eq!(contrat, contrat_id);
        let salarie: Uuid = sqlx::query_scalar(
            "SELECT salarie_id FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Avenant de durée : le terme change à la date d'effet (tout de suite si elle est échue, sinon à l'actualisation).
        if let (true, Some(t)) = (objet == "duree", terme) {
            if effet <= jour {
                appliquer_terme(
                    &mut tx, etab, actor, salarie, contrat, avenant, t, jour, maintenant,
                )
                .await?;
            }
        }
        journaliser(
            &mut tx,
            etab,
            actor,
            "avenant_signe",
            Some(salarie),
            Some(avenant),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fixe la rémunération de référence d'un contrat **signé** (`paie.remunerations.gerer`) : clôt la période ouverte la veille.
    pub async fn rh_fixer_remuneration_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &FixerRemunerationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RemunerationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieRemunerationsGerer)
            .await?;
        if s.salaire_base_mensuel_centimes <= 0 || s.taux_horaire_centimes.is_some_and(|t| t <= 0) {
            return Err(refus("les montants sont des centimes strictement positifs"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, du, fin): (Uuid, NaiveDate, Option<NaiveDate>) = sqlx::query_as(
            "SELECT salarie_id, du, COALESCE(fin_le, au) FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 \
                AND etat IN ('signe', 'en_cours')",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("la rémunération se fixe sur un contrat signé"))?;
        // R-RH41 : jamais par l'intéressé.
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if fin.is_some_and(|f| s.du > f) {
            return Err(refus(
                "la rémunération ne peut pas commencer après la fin du contrat",
            ));
        }
        if s.du < du {
            return Err(refus(
                "la rémunération ne peut pas précéder le début du contrat",
            ));
        }
        // Clôt la période ouverte (qui commence avant) la veille de la nouvelle.
        sqlx::query(
            "UPDATE ent_rh_remuneration SET au = $3 - 1 WHERE etablissement_id = $1 AND contrat_id = $2 \
                AND au IS NULL AND du < $3",
        )
        .bind(etab)
        .bind(contrat)
        .bind(s.du)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_remuneration (id, etablissement_id, contrat_id, du, salaire_base_mensuel_centimes, \
                    taux_horaire_centimes, decide_par_user_id, decide_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(s.du)
        .bind(s.salaire_base_mensuel_centimes)
        .bind(s.taux_horaire_centimes)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if exclusion(&e) {
                conflit("une rémunération couvre déjà cette période")
            } else if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") && d.message().contains("R-RH81")) {
                // Garde de schéma du lot RH23 : aucun montant pour un engagement dont le régime n'est pas la paie.
                refus("aucune rémunération pour un engagement dont le régime n'est pas la paie (R-RH81)")
            } else {
                db(e)
            }
        })?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "remuneration_fixee",
            Some(salarie),
            Some(id),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RemunerationDto {
            id,
            du: s.du,
            au: None,
            salaire_base_mensuel_centimes: s.salaire_base_mensuel_centimes,
            taux_horaire_centimes: s.taux_horaire_centimes,
        })
    }

    /// Rémunérations d'un contrat (`paie.lire_remunerations`) ; la lecture est journalisée.
    pub async fn rh_remunerations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RemunerationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieLireRemunerations)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salarie: Uuid = sqlx::query_scalar(
            "SELECT salarie_id FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let l: Vec<(Uuid, NaiveDate, Option<NaiveDate>, i64, Option<i64>)> = sqlx::query_as(
            "SELECT id, du, au, salaire_base_mensuel_centimes, taux_horaire_centimes FROM ent_rh_remuneration \
              WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY du",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "remuneration_lue",
            Some(salarie),
            Some(contrat),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, du, au, s, t)| RemunerationDto {
                id,
                du,
                au,
                salaire_base_mensuel_centimes: s,
                taux_horaire_centimes: t,
            })
            .collect())
    }

    /// Renouvelle la période d'essai (`rh.dossier.gerer`) : une seule fois, après la fin initiale, sans dépasser le terme.
    pub async fn rh_renouveler_essai_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &RenouvelerEssaiBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, essai, deja, fin): (
            Uuid,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<NaiveDate>,
        ) = sqlx::query_as(
            "SELECT salarie_id, essai_fin, essai_renouvele_fin, au FROM ent_rh_contrat \
                  WHERE etablissement_id = $1 AND id = $2 AND etat IN ('signe', 'en_cours')",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("l'essai se renouvelle sur un contrat signé en cours"))?;
        // On ne fixe pas sa propre période d'essai.
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        let essai = essai.ok_or_else(|| refus("ce contrat n'a pas de période d'essai"))?;
        if deja.is_some() {
            return Err(conflit("la période d'essai a déjà été renouvelée"));
        }
        if s.nouvelle_fin <= essai || fin.is_some_and(|f| s.nouvelle_fin > f) {
            return Err(refus(
                "le renouvellement prolonge l'essai sans dépasser le terme du contrat",
            ));
        }
        sqlx::query("UPDATE ent_rh_contrat SET essai_renouvele_fin = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(contrat)
            .bind(s.nouvelle_fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            actor,
            "essai_renouvele",
            Some(salarie),
            Some(contrat),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Met fin à un contrat (`rh.dossier.gerer`) : arrivée du terme d'un CDD (`termine`) ou rupture (`rompu`). La
    /// rémunération ouverte est close à la date de fin. Le contrat n'est jamais supprimé.
    pub async fn rh_terminer_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &TerminerContratBody,
        maintenant: DateTime<Utc>,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        const MOTIFS: [&str; 8] = [
            "echeance_terme",
            "demission",
            "licenciement",
            "rupture_conventionnelle",
            "rupture_periode_essai",
            "rupture_anticipee_cdd",
            "depart_retraite",
            "autre",
        ];
        if !MOTIFS.contains(&s.motif.as_str()) {
            return Err(refus("motif de fin de contrat inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, du, au, type_c, deja): (Uuid, NaiveDate, Option<NaiveDate>, String, Option<NaiveDate>) = sqlx::query_as(
            "SELECT salarie_id, du, au, type_contrat, fin_le FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 \
                AND etat IN ('signe', 'en_cours')",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("seul un contrat signé en cours peut prendre fin"))?;
        // On ne fixe pas la fin de son propre contrat.
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if s.fin_le < du {
            return Err(refus("la fin précède le début du contrat"));
        }
        if deja.is_some() {
            return Err(conflit("une fin est déjà annoncée pour ce contrat"));
        }
        // Une fin antidatée de plus d'un mois n'est pas une saisie courante : elle se régularise autrement.
        if s.fin_le < jour - chrono::Duration::days(31) {
            return Err(refus(
                "fin antidatée de plus d'un mois : à régulariser avec la direction",
            ));
        }
        // R-RH43 et R-RH49 : protection et délégation.
        crate::paie_rh_garanties::exiger_hors_protection(
            &mut tx, etab, salarie, &s.motif, jour, s.fin_le,
        )
        .await?;
        if matches!(s.motif.as_str(), "licenciement" | "rupture_conventionnelle") {
            crate::paie_rh_garanties::exiger_delegation(&mut tx, etab, None, "ruptures", jour)
                .await?;
        }
        let echeance = s.motif == "echeance_terme";
        // Préavis : une fin à venir est ANNONCÉE, le contrat reste en cours jusqu'à la date de fin.
        let annonce = s.fin_le > jour;
        if echeance && annonce {
            return Err(refus(
                "l'arrivée du terme se constate à la date du terme ou après",
            ));
        }
        if echeance && (type_c != "cdd" || au != Some(s.fin_le)) {
            return Err(refus(
                "l'arrivée du terme concerne un CDD, à la date exacte de son terme",
            ));
        }
        if !echeance && au.is_some_and(|a| s.fin_le > a) {
            return Err(refus("la rupture ne peut pas suivre le terme du contrat"));
        }
        let etat = if annonce {
            "signe"
        } else if echeance {
            "termine"
        } else {
            "rompu"
        };
        sqlx::query(
            "UPDATE ent_rh_contrat SET etat = CASE WHEN $3 = 'signe' THEN etat ELSE $3 END, fin_le = $4, fin_motif = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .bind(etat)
        .bind(s.fin_le)
        .bind(&s.motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Les périodes de rémunération ne dépassent pas la fin du contrat.
        sqlx::query(
            "UPDATE ent_rh_remuneration SET au = $3 WHERE etablissement_id = $1 AND contrat_id = $2 \
                AND du <= $3 AND (au IS NULL OR au > $3)",
        )
        .bind(etab)
        .bind(contrat)
        .bind(s.fin_le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Les rémunérations qui commenceraient après la fin ne s'appliqueront jamais : retirées.
        sqlx::query(
            "DELETE FROM ent_rh_remuneration WHERE etablissement_id = $1 AND contrat_id = $2 AND du > $3",
        )
        .bind(etab)
        .bind(contrat)
        .bind(s.fin_le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            if annonce {
                "fin_annoncee"
            } else if echeance {
                "contrat_termine"
            } else {
                "contrat_rompu"
            },
            Some(salarie),
            Some(contrat),
            Some(&s.motif),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Échéances à surveiller (`rh.echeances.lire`) : fin d'essai à 15 jours, terme d'un CDD à 30 jours (RHP-126, RHP-127).
    pub async fn rh_echeances_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<EcheanceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEcheancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, salarie_id, 'fin_essai', COALESCE(essai_renouvele_fin, essai_fin) FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours') AND essai_fin IS NOT NULL \
                AND COALESCE(essai_renouvele_fin, essai_fin) BETWEEN $2 AND $2 + 15 \
             UNION ALL \
             SELECT id, salarie_id, 'terme_cdd', au FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours') AND type_contrat = 'cdd' AND au IS NOT NULL \
                AND au BETWEEN $2 AND $2 + 30 \
              ORDER BY 4, 1",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(contrat_id, salarie_id, nature, le)| EcheanceDto {
                contrat_id,
                salarie_id,
                nature,
                le,
                jours_restants: i32::try_from((le - jour).num_days()).unwrap_or(0),
            })
            .collect())
    }

    /// Actualise les contrats au `jour` (`rh.dossier.gerer`) : applique les avenants de durée signés dont l'effet est échu
    /// et constate les fins annoncées échues (`rompu` ou `termine`). Rend (termes appliqués, fins constatées).
    pub async fn rh_actualiser_contrats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(i32, i32), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        self.rh_actualiser_contrats_interne(etab, actor, jour, maintenant)
            .await
    }

    pub(crate) async fn rh_actualiser_contrats_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(i32, i32), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avs: Vec<(Uuid, Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT a.id, a.contrat_id, c.salarie_id, a.nouveau_terme FROM ent_rh_avenant a \
               JOIN ent_rh_contrat c ON c.etablissement_id = a.etablissement_id AND c.id = a.contrat_id \
              WHERE a.etablissement_id = $1 AND a.objet = 'duree' AND a.signe_le IS NOT NULL AND a.applique_le IS NULL \
                AND a.effet_le <= $2 AND c.etat IN ('signe', 'en_cours') ORDER BY a.effet_le, a.id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let termes = i32::try_from(avs.len()).unwrap_or(i32::MAX);
        for (avenant, contrat, salarie, terme) in avs {
            appliquer_terme(
                &mut tx, etab, actor, salarie, contrat, avenant, terme, jour, maintenant,
            )
            .await?;
        }
        let fins: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "UPDATE ent_rh_contrat SET etat = CASE WHEN fin_motif = 'echeance_terme' THEN 'termine' ELSE 'rompu' END \
              WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours') AND fin_le IS NOT NULL AND fin_le < $2 \
              RETURNING id, salarie_id, fin_motif",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let n = i32::try_from(fins.len()).unwrap_or(i32::MAX);
        for (contrat, salarie, motif) in fins {
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                if motif == "echeance_terme" {
                    "contrat_termine"
                } else {
                    "contrat_rompu"
                },
                Some(salarie),
                Some(contrat),
                Some(&motif),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok((termes, n))
    }
}
