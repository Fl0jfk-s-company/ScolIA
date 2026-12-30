//! Personnels, lot P10 : revue des accès du personnel (PRS-103) et tableau de qualité (PRS-100)
//! (`06_PERSONNELS.md` §8.12, §10.9 ; migration 6432).
//!
//! | Commande / lecture                    | Effet                                                                        |
//! |---------------------------------------|------------------------------------------------------------------------------|
//! | `ouvrir_revue_acces_for_actor`        | une ligne par accès de personnel, constats calculés et figés ; une seule revue ouverte |
//! | `revues_acces_for_actor`, `revue_acces_for_actor` | liste et détail                                                  |
//! | `decider_ligne_revue_for_actor`       | `conserve`, `ferme` (ferme l'accès, mêmes règles que `acces_fermer`), `corrige` (constat disparu) |
//! | `clore_revue_acces_for_actor`         | refusée tant qu'une ligne n'est pas décidée ; une seule clôture               |
//! | `qualite_personnels_for_actor`        | décomptes sans nom (PRS-100)                                                  |
//!
//! Droit : `acces.revue` (administrateur, direction). Garanties : les constats sont **figés à l'ouverture** (une revue
//! est un instantané daté, jamais recalculé) ; une décision s'écrit une fois ; fermer un accès passe par la commande
//! du lot P0 (hiérarchie, jamais soi-même, jamais le dernier administrateur, sessions révoquées) ; `corrige` n'est
//! accepté que si le constat a **réellement disparu** au jour de la décision ; journal et événements sans nom ni adresse.

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_auth::Action;
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_types::personnels_revue::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::outbox::Publier;
use crate::personnels::{conflit, db, ecriture, introuvable, invalide, journal_tx};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Natures d'engagement limitées dans le temps : leur fin doit être connue.
const NATURES_LIMITEES: [&str; 12] = [
    "contractuel",
    "vacataire",
    "stagiaire",
    "delegue_auxiliaire",
    "aed",
    "aesh",
    "assistant_langue",
    "intervenant",
    "benevole",
    "service_civique",
    "apprenti",
    "stagiaire_ecole",
];

#[derive(Debug, sqlx::FromRow)]
struct LigneCalculee {
    user_id: Uuid,
    role: String,
    n_eng: i64,
    n_courants: i64,
    a_passkey: bool,
    actif: bool,
    deleg: bool,
}

impl LigneCalculee {
    fn constats(&self) -> Vec<&'static str> {
        let mut c = Vec::new();
        if self.n_eng == 0 {
            c.push("sans_engagement");
        } else if self.n_courants == 0 {
            c.push("engagement_termine");
        }
        if !self.a_passkey {
            c.push("sans_passkey");
        }
        if self.role == "admin" {
            c.push("profil_admin");
        }
        if !self.actif {
            c.push("inactif_90_jours");
        }
        if self.deleg {
            c.push("delegation_ouverte");
        }
        c
    }
}

/// Accès de personnel (ni parent ni élève) non fermés, avec leurs constats d'aujourd'hui.
async fn calculer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    user: Option<Uuid>,
) -> Result<Vec<LigneCalculee>, EntDbError> {
    sqlx::query_as(
        "SELECT m.user_id, m.role,
                (SELECT count(*) FROM ent_agent_engagement e
                   JOIN ent_agent a ON a.etablissement_id = e.etablissement_id AND a.id = e.agent_id
                   JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                  WHERE p.etablissement_id = m.etablissement_id AND p.user_id = m.user_id
                    AND a.fusionne_dans_agent_id IS NULL) AS n_eng,
                (SELECT count(*) FROM ent_agent_engagement e
                   JOIN ent_agent a ON a.etablissement_id = e.etablissement_id AND a.id = e.agent_id
                   JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                  WHERE p.etablissement_id = m.etablissement_id AND p.user_id = m.user_id
                    AND a.fusionne_dans_agent_id IS NULL AND (e.au IS NULL OR e.au >= $2)) AS n_courants,
                EXISTS (SELECT 1 FROM ent_passkey_credential k
                         WHERE k.etablissement_id = m.etablissement_id AND k.user_id = m.user_id) AS a_passkey,
                EXISTS (SELECT 1 FROM ent_session s
                         WHERE s.etablissement_id = m.etablissement_id AND s.user_id = m.user_id
                           AND s.created_at >= now() - interval '90 days') AS actif,
                EXISTS (SELECT 1 FROM ent_delegation d
                         WHERE d.etablissement_id = m.etablissement_id AND d.statut = 'accordee' AND d.fin >= $2
                           AND (d.delegue_user_id = m.user_id OR d.delegant_user_id = m.user_id)) AS deleg
           FROM ent_membership m
          WHERE m.etablissement_id = $1 AND m.etat <> 'ferme' AND m.role NOT IN ('parent', 'eleve')
            AND ($3::uuid IS NULL OR m.user_id = $3)
          ORDER BY m.user_id",
    )
    .bind(etab)
    .bind(jour)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn publier_revue_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    revue: Uuid,
    payload: serde_json::Value,
    actor: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Personne,
        aggregate_id: revue,
        eleve_id: None,
        payload,
        actor_user_id: Some(actor.to_string()),
    })
    .await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
struct LigneRevue {
    id: Uuid,
    user_id: Uuid,
    role: String,
    nom: Option<String>,
    decision: Option<String>,
    decide_le: Option<NaiveDate>,
}

async fn revue_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    revue: Uuid,
) -> Result<(NaiveDate, Option<NaiveDate>), EntDbError> {
    sqlx::query_as(
        "SELECT ouverte_le, close_le FROM ent_revue_acces WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(revue)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn detail_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    revue: Uuid,
) -> Result<RevueAccesDto, EntDbError> {
    let (ouverte_le, close_le) = revue_tx(&mut *conn, etab, revue).await?;
    let lignes: Vec<LigneRevue> = sqlx::query_as(
        "SELECT l.id, l.user_id, l.role, l.decision, l.decide_le,
                (SELECT btrim(coalesce(p.prenom || ' ', '') || p.nom) FROM ent_personne p
                  WHERE p.etablissement_id = l.etablissement_id AND p.user_id = l.user_id) AS nom
           FROM ent_revue_acces_ligne l
          WHERE l.etablissement_id = $1 AND l.revue_id = $2",
    )
    .bind(etab)
    .bind(revue)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let constats: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT c.ligne_id, c.code FROM ent_revue_acces_constat c
           JOIN ent_revue_acces_ligne l ON l.etablissement_id = c.etablissement_id AND l.id = c.ligne_id
          WHERE l.etablissement_id = $1 AND l.revue_id = $2 ORDER BY c.code",
    )
    .bind(etab)
    .bind(revue)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut par_ligne: HashMap<Uuid, Vec<String>> = HashMap::new();
    for (l, c) in constats {
        par_ligne.entry(l).or_default().push(c);
    }
    let total = lignes.len() as i64;
    let decidees = lignes.iter().filter(|l| l.decision.is_some()).count() as i64;
    let mut dtos: Vec<LigneRevueDto> = lignes
        .into_iter()
        .map(|l| LigneRevueDto {
            constats: par_ligne.remove(&l.id).unwrap_or_default(),
            id: l.id,
            user_id: l.user_id,
            nom: l.nom,
            role: l.role,
            decision: l.decision,
            decide_le: l.decide_le,
        })
        .collect();
    // À traiter d'abord : constats non décidés ; puis par nom (ordre stable).
    dtos.sort_by(|a, b| {
        let ta = a.decision.is_none() && !a.constats.is_empty();
        let tb = b.decision.is_none() && !b.constats.is_empty();
        tb.cmp(&ta)
            .then_with(|| a.nom.cmp(&b.nom))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(RevueAccesDto {
        id: revue,
        ouverte_le,
        close_le,
        total,
        decidees,
        lignes: dtos,
    })
}

impl PgEnt {
    /// PRS-103 — ouvre une revue : une ligne par accès de personnel non fermé, constats figés. Une seule revue
    /// ouverte à la fois (409).
    pub async fn ouvrir_revue_acces_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<RevueAccesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesRevue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let revue = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_revue_acces (id, etablissement_id, ouverte_le, ouverte_par) VALUES ($1, $2, $3, $4)",
        )
        .bind(revue)
        .bind(etab)
        .bind(jour)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("Une revue des accès est déjà ouverte : la clore avant d'en ouvrir une autre.")
            } else {
                ecriture(e)
            }
        })?;
        let lignes = calculer_tx(&mut tx, etab, jour, None).await?;
        let mut a_traiter = 0_i64;
        for l in &lignes {
            let ligne_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_revue_acces_ligne (id, etablissement_id, revue_id, user_id, role)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(ligne_id)
            .bind(etab)
            .bind(revue)
            .bind(l.user_id)
            .bind(&l.role)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            let constats = l.constats();
            if !constats.is_empty() {
                a_traiter += 1;
            }
            for c in constats {
                sqlx::query(
                    "INSERT INTO ent_revue_acces_constat (id, etablissement_id, ligne_id, code) VALUES ($1, $2, $3, $4)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(ligne_id)
                .bind(c)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
            }
        }
        let payload = json!({ "lignes": lignes.len(), "a_traiter": a_traiter });
        journal_tx(
            &mut tx,
            etab,
            "revue_acces_ouverte",
            "Revue des accès ouverte",
            payload.clone(),
            actor,
        )
        .await?;
        publier_revue_tx(
            &mut tx,
            etab,
            types::REVUE_ACCES_OUVERTE,
            revue,
            payload,
            actor,
        )
        .await?;
        let dto = detail_tx(&mut tx, etab, revue).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Revues de l'établissement, la plus récente d'abord.
    pub async fn revues_acces_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RevueAccesResumeDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesRevue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, NaiveDate, Option<NaiveDate>, i64, i64)> = sqlx::query_as(
            "SELECT r.id, r.ouverte_le, r.close_le,
                    (SELECT count(*) FROM ent_revue_acces_ligne l WHERE l.etablissement_id = r.etablissement_id AND l.revue_id = r.id),
                    (SELECT count(*) FROM ent_revue_acces_ligne l WHERE l.etablissement_id = r.etablissement_id AND l.revue_id = r.id
                        AND l.decision IS NOT NULL)
               FROM ent_revue_acces r WHERE r.etablissement_id = $1 ORDER BY r.ouverte_le DESC, r.cree_le DESC LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, ouverte_le, close_le, total, decidees)| RevueAccesResumeDto {
                    id,
                    ouverte_le,
                    close_le,
                    total,
                    decidees,
                },
            )
            .collect())
    }

    pub async fn revue_acces_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        revue: Uuid,
    ) -> Result<RevueAccesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesRevue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        detail_tx(&mut tx, etab, revue).await
    }

    /// PRS-103 — décide une ligne. `ferme` ferme l'accès (commande du lot P0 : hiérarchie, jamais soi-même, jamais le
    /// dernier administrateur) ; `corrige` exige que le constat ait disparu ; `conserve` garde l'accès en l'état.
    pub async fn decider_ligne_revue_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        revue: Uuid,
        ligne: Uuid,
        b: &DeciderLigneBody,
    ) -> Result<RevueAccesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesRevue)
            .await?;
        if !DECISIONS_REVUE.contains(&b.decision.as_str()) {
            return Err(invalide("Décision inconnue (conserve, ferme ou corrige)."));
        }
        // 1. La ligne existe, la revue est ouverte, la ligne n'est pas décidée.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let (_, close) = revue_tx(&mut tx, etab, revue).await?;
        if close.is_some() {
            return Err(conflit("La revue est close."));
        }
        let cible: Option<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT user_id, decision FROM ent_revue_acces_ligne
              WHERE etablissement_id = $1 AND revue_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(revue)
        .bind(ligne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((cible_user, deja)) = cible else {
            return Err(introuvable());
        };
        if deja.is_some() {
            return Err(conflit("Cette ligne est déjà décidée."));
        }
        if b.decision == "corrige" {
            let restant = calculer_tx(&mut tx, etab, jour, Some(cible_user)).await?;
            if restant.first().is_some_and(|l| !l.constats().is_empty()) {
                return Err(conflit(
                    "Un constat est toujours présent : le corriger avant de le déclarer corrigé.",
                ));
            }
        }
        drop(tx);
        // 2. Fermer l'accès (idempotent) : refus de hiérarchie ou de dernier administrateur remontés tels quels.
        if b.decision == "ferme" {
            self.acces_fermer_for_actor(etab, actor, role, cible_user, "autre")
                .await?;
        }
        // 3. Écrire la décision (une fois : le garde SQL est le filet d'une décision concurrente).
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_revue_acces_ligne SET decision = $4, decide_le = $5, decide_par = $6
              WHERE etablissement_id = $1 AND revue_id = $2 AND id = $3 AND decision IS NULL",
        )
        .bind(etab)
        .bind(revue)
        .bind(ligne)
        .bind(&b.decision)
        .bind(jour)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n != 1 {
            return Err(conflit("Cette ligne est déjà décidée."));
        }
        journal_tx(
            &mut tx,
            etab,
            "revue_acces_decision",
            "Décision sur une ligne de la revue des accès",
            json!({ "decision": b.decision }),
            actor,
        )
        .await?;
        let dto = detail_tx(&mut tx, etab, revue).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// PRS-103 — clôt la revue : toutes les lignes doivent être décidées. Une seule clôture.
    pub async fn clore_revue_acces_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        revue: Uuid,
    ) -> Result<RevueAccesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesRevue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let (_, close) = revue_tx(&mut tx, etab, revue).await?;
        if close.is_some() {
            return Err(conflit("La revue est déjà close."));
        }
        let (restantes,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_revue_acces_ligne WHERE etablissement_id = $1 AND revue_id = $2 AND decision IS NULL",
        )
        .bind(etab)
        .bind(revue)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if restantes > 0 {
            return Err(conflit(
                "Des lignes ne sont pas décidées : les décider avant de clore la revue.",
            ));
        }
        sqlx::query("UPDATE ent_revue_acces SET close_le = $3, close_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(revue)
            .bind(jour)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        let dto = detail_tx(&mut tx, etab, revue).await?;
        let ferme = dto
            .lignes
            .iter()
            .filter(|l| l.decision.as_deref() == Some("ferme"))
            .count();
        let payload = json!({ "lignes": dto.total, "fermes": ferme });
        journal_tx(
            &mut tx,
            etab,
            "revue_acces_close",
            "Revue des accès close",
            payload.clone(),
            actor,
        )
        .await?;
        publier_revue_tx(
            &mut tx,
            etab,
            types::REVUE_ACCES_CLOSE,
            revue,
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// PRS-100 — tableau de qualité : décomptes sans nom.
    pub async fn qualite_personnels_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<QualitePersonnelsDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesRevue)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let lignes = calculer_tx(&mut tx, etab, jour, None).await?;
        let partis = lignes
            .iter()
            .filter(|l| l.n_eng > 0 && l.n_courants == 0)
            .count() as i64;
        let sans_eng = lignes.iter().filter(|l| l.n_eng == 0).count() as i64;
        let sans_passkey = lignes.iter().filter(|l| !l.a_passkey).count() as i64;
        let (limites,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_agent_engagement e
              WHERE e.etablissement_id = $1 AND e.au IS NULL AND e.nature = ANY($2)",
        )
        .bind(etab)
        .bind(
            NATURES_LIMITEES
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (deleg,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_delegation
              WHERE etablissement_id = $1 AND statut = 'accordee' AND fin >= $2 AND debut <= $2 - 60",
        )
        .bind(etab)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (invitations, vacants, sans_pp, creneaux, expirees, sans_referent): (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM ent_agent_invitation i
                 WHERE i.etablissement_id = $1 AND i.utilisee_le IS NULL AND i.annulee_le IS NULL),
               (SELECT count(*) FROM ent_service_enseignement s
                  JOIN ent_annee_scolaire y ON y.etablissement_id = s.etablissement_id AND y.id = s.annee_id AND y.statut = 'courante'
                 WHERE s.etablissement_id = $1 AND s.etat = 'ouvert'
                   AND NOT EXISTS (SELECT 1 FROM ent_service_intervenant i
                                    WHERE i.etablissement_id = s.etablissement_id AND i.service_id = s.id AND i.annule_le IS NULL
                                      AND i.nature IN ('titulaire', 'suppleant') AND i.du <= $2 AND (i.au IS NULL OR i.au >= $2))),
               (SELECT count(*) FROM ent_classe c
                  JOIN ent_annee_scolaire y ON y.etablissement_id = c.etablissement_id AND y.id = c.annee_id AND y.statut = 'courante'
                 WHERE c.etablissement_id = $1 AND c.archivee_le IS NULL
                   AND NOT EXISTS (SELECT 1 FROM ent_mission m
                                     JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                                     JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                                          AND p.nature = 'classe'
                                    WHERE m.etablissement_id = c.etablissement_id AND p.cible_id = c.id AND m.annule_le IS NULL
                                      AND m.du <= $2 AND (m.au IS NULL OR m.au >= $2))),
               (SELECT count(*) FROM ent_edt_creneau c
                 WHERE c.etablissement_id = $1 AND c.service_id IS NULL AND NOT c.projete),
               (SELECT count(*) FROM ent_agent_qualification q
                 WHERE q.etablissement_id = $1 AND q.annule_le IS NULL AND q.valable_jusqu_au < $2
                   AND EXISTS (SELECT 1 FROM ent_agent_engagement e
                                WHERE e.etablissement_id = q.etablissement_id AND e.agent_id = q.agent_id
                                  AND e.du <= $2 AND (e.au IS NULL OR e.au >= $2))
                   AND NOT EXISTS (SELECT 1 FROM ent_agent_qualification r
                                    WHERE r.etablissement_id = q.etablissement_id AND r.agent_id = q.agent_id AND r.code = q.code
                                      AND r.precision IS NOT DISTINCT FROM q.precision AND r.annule_le IS NULL AND r.id <> q.id
                                      AND (r.valable_jusqu_au IS NULL OR r.valable_jusqu_au > q.valable_jusqu_au))),
               (SELECT count(*) FROM ent_agent_engagement e
                 WHERE e.etablissement_id = $1 AND e.du <= $2 AND (e.au IS NULL OR e.au >= $2) AND e.referent_agent_id IS NULL
                   AND e.nature IN ('intervenant', 'vacataire', 'benevole', 'stagiaire_ecole', 'service_civique'))",
        )
        .bind(etab)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(QualitePersonnelsDto {
            jour,
            partis_avec_acces_ouvert: partis,
            sans_engagement: sans_eng,
            sans_passkey,
            engagements_limites_sans_fin: limites,
            delegations_ouvertes_60_jours: deleg,
            invitations_en_attente: invitations,
            services_vacants: vacants,
            classes_sans_pp: sans_pp,
            creneaux_sans_service: creneaux,
            qualifications_expirees: expirees,
            intervenants_sans_referent: sans_referent,
        })
    }
}
