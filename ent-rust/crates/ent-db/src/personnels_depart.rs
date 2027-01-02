//! Personnels, lot P7 : départ guidé d'un agent (`06_PERSONNELS.md` §10.3 ; PRS-30, PRS-31, PRS-35 ; migration 6433).
//!
//! | Commande / lecture                      | Effet                                                                          |
//! |-----------------------------------------|--------------------------------------------------------------------------------|
//! | `planifier_depart_for_actor` (PRS-30)   | un départ daté, motif codé, sur un engagement ; un seul planifié par agent     |
//! | `depart_for_actor`, `departs_agent_for_actor` | lecture avec le récapitulatif de ce que le départ touche (PRS-31)        |
//! | `executer_depart_for_actor` (PRS-31)    | fin de l'engagement, des interventions, missions, responsabilités, équipes, délégations ; fin de l'accès |
//! | `annuler_depart_for_actor`              | le départ n'a plus lieu ; rien n'est touché                                    |
//!
//! Droit : `personnels.gerer` ; chaque étape reprend les contrôles de sa propre commande (services, missions,
//! délégations, équipes, accès : hiérarchie, jamais soi-même, jamais le dernier administrateur).
//!
//! Garanties : l'exécution **réutilise** les commandes existantes (aucune logique dupliquée) et reste **reprenable** :
//! si une étape est refusée, le départ reste planifié, ce qui est déjà fait reste fait, et un nouvel appel reprend ce
//! qui reste ; un élément qui **commence après** le départ bloque l'exécution (à corriger d'abord) ; les services dont
//! l'agent était le seul à saisir deviennent vacants par le calcul existant (rien à décider ici) ; **aucune
//! communication n'est émise par ce module** (un décès ne déclenche ni message ni relance : le motif `deces` n'entre
//! pas non plus dans la charge de l'événement) ; l'identité de l'agent est conservée.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_events::types;
use ent_types::personnels::TerminerEngagementBody;
use ent_types::personnels_depart::*;
use ent_types::personnels_equipes::{TerminerMembreBody, TerminerResponsableBody};
use ent_types::personnels_missions::TerminerMissionBody;
use ent_types::personnels_services::TerminerInterventionBody;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::{
    agent_tx, conflit, db, ecriture, introuvable, invalide, journal_tx, publier_tx, MOTIFS_FIN,
};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, sqlx::FromRow)]
struct LigneDepart {
    id: Uuid,
    agent_id: Uuid,
    engagement_id: Uuid,
    date_depart: NaiveDate,
    motif_fin: String,
    statut: String,
}

/// Compte de l'agent, s'il en a un.
async fn compte_tx(conn: &mut PgConnection, etab: Uuid, agent: Uuid) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT p.user_id FROM ent_agent a
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(agent)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.and_then(|(u,)| u))
}

/// Ce qui reste ouvert après la date de départ, par catégorie (identifiants).
#[derive(Debug, Default)]
struct Restants {
    interventions: Vec<Uuid>,
    missions: Vec<Uuid>,
    responsabilites: Vec<Uuid>,
    equipes: Vec<(Uuid, Uuid)>,
    delegations: Vec<Uuid>,
    commencent_apres: i64,
}

async fn restants_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    user: Option<Uuid>,
    date: NaiveDate,
    jour: NaiveDate,
) -> Result<Restants, EntDbError> {
    let ids = |r: Vec<(Uuid,)>| r.into_iter().map(|(i,)| i).collect::<Vec<_>>();
    let interventions = ids(sqlx::query_as(
        "SELECT id FROM ent_service_intervenant WHERE etablissement_id = $1 AND agent_id = $2 AND annule_le IS NULL
            AND du <= $3 AND (au IS NULL OR au > $3) ORDER BY du, id",
    )
    .bind(etab).bind(agent).bind(date).fetch_all(&mut *conn).await.map_err(db)?);
    let missions = ids(sqlx::query_as(
        "SELECT id FROM ent_mission WHERE etablissement_id = $1 AND agent_id = $2 AND annule_le IS NULL
            AND du <= $3 AND (au IS NULL OR au > $3) ORDER BY du, id",
    )
    .bind(etab).bind(agent).bind(date).fetch_all(&mut *conn).await.map_err(db)?);
    let responsabilites = ids(sqlx::query_as(
        "SELECT id FROM ent_groupe_responsable WHERE etablissement_id = $1 AND agent_id = $2 AND id IS NOT NULL
            AND du <= $3 AND (au IS NULL OR au > $3) ORDER BY du, id",
    )
    .bind(etab).bind(agent).bind(date).fetch_all(&mut *conn).await.map_err(db)?);
    let equipes: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT equipe_id, id FROM ent_equipe_membre WHERE etablissement_id = $1 AND agent_id = $2
            AND du <= $3 AND (au IS NULL OR au > $3) ORDER BY du, id",
    )
    .bind(etab).bind(agent).bind(date).fetch_all(&mut *conn).await.map_err(db)?;
    let delegations = match user {
        Some(u) => ids(sqlx::query_as(
            "SELECT id FROM ent_delegation WHERE etablissement_id = $1 AND statut = 'accordee' AND fin >= $3
                AND (delegant_user_id = $2 OR delegue_user_id = $2) ORDER BY debut, id",
        )
        .bind(etab).bind(u).bind(jour).fetch_all(&mut *conn).await.map_err(db)?),
        None => Vec::new(),
    };
    let (a,): (i64,) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM ent_service_intervenant WHERE etablissement_id = $1 AND agent_id = $2 AND annule_le IS NULL AND du > $3)
              + (SELECT count(*) FROM ent_mission WHERE etablissement_id = $1 AND agent_id = $2 AND annule_le IS NULL AND du > $3)
              + (SELECT count(*) FROM ent_groupe_responsable WHERE etablissement_id = $1 AND agent_id = $2 AND du > $3 AND (au IS NULL OR au >= du))
              + (SELECT count(*) FROM ent_equipe_membre WHERE etablissement_id = $1 AND agent_id = $2 AND du > $3)",
    )
    .bind(etab).bind(agent).bind(date).fetch_one(&mut *conn).await.map_err(db)?;
    Ok(Restants { interventions, missions, responsabilites, equipes, delegations, commencent_apres: a })
}

async fn recap_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    date: NaiveDate,
    jour: NaiveDate,
) -> Result<RecapDepartDto, EntDbError> {
    let user = compte_tx(&mut *conn, etab, agent).await?;
    let r = restants_tx(&mut *conn, etab, agent, user, date, jour).await?;
    let (sans_successeur,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT i.service_id) FROM ent_service_intervenant i
          WHERE i.etablissement_id = $1 AND i.agent_id = $2 AND i.annule_le IS NULL AND i.saisie
            AND i.du <= $3 AND (i.au IS NULL OR i.au > $3)
            AND NOT EXISTS (SELECT 1 FROM ent_service_intervenant o
                             WHERE o.etablissement_id = i.etablissement_id AND o.service_id = i.service_id
                               AND o.agent_id <> i.agent_id AND o.annule_le IS NULL AND o.saisie
                               AND o.du <= $3 + 1 AND (o.au IS NULL OR o.au >= $3 + 1))",
    )
    .bind(etab).bind(agent).bind(date).fetch_one(&mut *conn).await.map_err(db)?;
    let (contrats_paie, prets_a_rendre): (i64, i64) = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM ent_rh_contrat c
              JOIN ent_rh_salarie s ON s.etablissement_id = c.etablissement_id AND s.id = c.salarie_id
             WHERE c.etablissement_id = $1 AND s.agent_id = $2 AND c.etat IN ('signe', 'en_cours')
               AND COALESCE(c.fin_le, c.au, 'infinity'::date) > $3),
           (SELECT count(*) FROM ent_materiel_pret m
             WHERE m.etablissement_id = $1 AND m.user_id = $4 AND m.retour_le IS NULL)
         + (SELECT count(*) FROM ent_pret p
              JOIN ent_agent a ON a.etablissement_id = p.etablissement_id AND a.id = $2
             WHERE p.etablissement_id = $1 AND p.emprunteur_personne_id = a.personne_id AND p.rendu_le IS NULL)",
    )
    .bind(etab).bind(agent).bind(date).bind(user).fetch_one(&mut *conn).await.map_err(db)?;
    // Le dernier prêt du badge désigne son détenteur ; rendu depuis plus d'un mois avant le départ, il n'est plus
    // rattaché à l'agent.
    let (badges_a_desactiver,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_materiel_bien b
           CROSS JOIN LATERAL (SELECT m.user_id, m.retour_le FROM ent_materiel_pret m
                                WHERE m.etablissement_id = b.etablissement_id AND m.bien_id = b.id
                                ORDER BY m.retour_le IS NULL DESC, m.debut DESC, m.cree_le DESC LIMIT 1) d
          WHERE b.etablissement_id = $1 AND b.badge AND b.desactivation_faite_le IS NULL
            AND d.user_id = $2 AND (d.retour_le IS NULL OR d.retour_le >= $3 - 30)",
    )
    .bind(etab).bind(user).bind(date).fetch_one(&mut *conn).await.map_err(db)?;
    let conversations: i64 = match user {
        None => 0,
        Some(u) => sqlx::query_scalar(&format!("SELECT count(*) FROM ({}) f", crate::msg_m9::SQL_FILS))
            .bind(etab).bind(u).fetch_one(&mut *conn).await.map_err(db)?,
    };
    let conversations_familles: i64 = match user {
        None => 0,
        Some(u) => sqlx::query_scalar(&format!(
            "SELECT count(*) FROM ({}) f WHERE f.action <> 'clore'",
            crate::msg_m9::SQL_FILS
        ))
        .bind(etab).bind(u).fetch_one(&mut *conn).await.map_err(db)?,
    };
    let (reengage,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_agent_engagement e
                         WHERE e.etablissement_id = $1 AND e.agent_id = $2 AND e.du > $3
                           AND e.du <= $4 AND (e.au IS NULL OR e.au >= $4))",
    )
    .bind(etab).bind(agent).bind(date).bind(jour).fetch_one(&mut *conn).await.map_err(db)?;
    let acces = match user {
        None => "sans_compte".to_string(),
        Some(u) => sqlx::query_as::<_, (String,)>(
            "SELECT etat FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab).bind(u).fetch_optional(&mut *conn).await.map_err(db)?
        .map(|(e,)| e).unwrap_or_else(|| "sans_compte".to_string()),
    };
    Ok(RecapDepartDto {
        interventions: r.interventions.len() as i64,
        missions: r.missions.len() as i64,
        responsabilites_groupes: r.responsabilites.len() as i64,
        equipes: r.equipes.len() as i64,
        delegations: r.delegations.len() as i64,
        services_sans_successeur: sans_successeur,
        commencent_apres_depart: r.commencent_apres,
        contrats_paie,
        prets_a_rendre,
        badges_a_desactiver,
        conversations,
        conversations_familles,
        reengage,
        compte_user_id: user,
        acces,
    })
}

async fn depart_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid, verrou: bool) -> Result<LigneDepart, EntDbError> {
    let sql = format!(
        "SELECT id, agent_id, engagement_id, date_depart, motif_fin, statut FROM ent_agent_depart
          WHERE etablissement_id = $1 AND id = $2 {}",
        if verrou { "FOR UPDATE" } else { "" }
    );
    sqlx::query_as(&sql).bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

async fn dto_tx(conn: &mut PgConnection, etab: Uuid, l: LigneDepart, jour: NaiveDate) -> Result<DepartDto, EntDbError> {
    let recap = recap_tx(&mut *conn, etab, l.agent_id, l.date_depart, jour).await?;
    Ok(DepartDto {
        id: l.id,
        agent_id: l.agent_id,
        engagement_id: l.engagement_id,
        date_depart: l.date_depart,
        motif_fin: l.motif_fin,
        statut: l.statut,
        recap,
    })
}

/// Charge d'événement : sans le motif pour un décès (aucun contenu sensible n'en sort).
fn charge(depart: Uuid, agent: Uuid, date: NaiveDate, motif: &str) -> serde_json::Value {
    if motif == "deces" {
        json!({ "depart_id": depart, "agent_id": agent, "date": date })
    } else {
        json!({ "depart_id": depart, "agent_id": agent, "date": date, "motif_fin": motif })
    }
}

impl PgEnt {
    /// PRS-30 — planifie le départ d'un agent.
    pub async fn planifier_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent_id: Uuid,
        b: &PlanifierDepartBody,
    ) -> Result<DepartDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer).await?;
        if !MOTIFS_FIN.contains(&b.motif_fin.as_str()) {
            return Err(invalide("Motif de fin inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if b.date_depart < jour - chrono::Duration::days(366) || b.date_depart > jour + chrono::Duration::days(366 * 5) {
            return Err(invalide("Date de départ invraisemblable."));
        }
        agent_tx(&mut tx, etab, agent_id, true).await?;
        // L'engagement qui prend fin : celui qui est donné, sinon l'unique engagement en cours à la date de départ.
        let candidats: Vec<(Uuid, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, au FROM ent_agent_engagement
              WHERE etablissement_id = $1 AND agent_id = $2 AND annule_le IS NULL AND du <= $3
                AND (au IS NULL OR au >= $3) AND ($4::uuid IS NULL OR id = $4) ORDER BY du, id",
        )
        .bind(etab).bind(agent_id).bind(b.date_depart).bind(b.engagement_id)
        .fetch_all(&mut *tx).await.map_err(db)?;
        let (engagement, fin) = match candidats.as_slice() {
            [] => return Err(invalide("Aucun engagement en cours à cette date pour cet agent.")),
            [un] => *un,
            _ => return Err(invalide("Plusieurs engagements en cours : préciser celui qui prend fin.")),
        };
        if fin.is_some_and(|f| f != b.date_depart) {
            return Err(conflit("Cet engagement a déjà une autre date de fin."));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_agent_depart (id, etablissement_id, agent_id, engagement_id, date_depart, motif_fin, planifie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id).bind(etab).bind(agent_id).bind(engagement).bind(b.date_depart).bind(&b.motif_fin).bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("Un départ est déjà planifié pour cet agent : l'exécuter ou l'annuler d'abord.")
            } else {
                ecriture(e)
            }
        })?;
        let payload = charge(id, agent_id, b.date_depart, &b.motif_fin);
        journal_tx(&mut tx, etab, "depart_planifie", "Départ planifié", payload.clone(), actor).await?;
        publier_tx(&mut tx, etab, types::PERSONNEL_DEPART_PLANIFIE, agent_id, payload, actor).await?;
        let l = depart_tx(&mut tx, etab, id, false).await?;
        let dto = dto_tx(&mut tx, etab, l, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn depart_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid) -> Result<DepartDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let l = depart_tx(&mut tx, etab, id, false).await?;
        dto_tx(&mut tx, etab, l, jour).await
    }

    pub async fn departs_agent_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent_id: Uuid,
    ) -> Result<Vec<DepartDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        agent_tx(&mut tx, etab, agent_id, false).await?;
        let lignes: Vec<LigneDepart> = sqlx::query_as(
            "SELECT id, agent_id, engagement_id, date_depart, motif_fin, statut FROM ent_agent_depart
              WHERE etablissement_id = $1 AND agent_id = $2 ORDER BY planifie_le DESC, id",
        )
        .bind(etab).bind(agent_id).fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = Vec::new();
        for l in lignes {
            out.push(dto_tx(&mut tx, etab, l, jour).await?);
        }
        Ok(out)
    }

    /// Le départ n'a plus lieu ; rien n'est touché.
    pub async fn annuler_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DepartDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let l = depart_tx(&mut tx, etab, id, true).await?;
        if l.statut != "planifie" {
            return Err(conflit("Ce départ n'est plus planifié."));
        }
        sqlx::query(
            "UPDATE ent_agent_depart SET statut = 'annule', annule_le = now(), annule_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab).bind(id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        let payload = json!({ "depart_id": id, "agent_id": l.agent_id });
        journal_tx(&mut tx, etab, "depart_annule", "Départ annulé", payload.clone(), actor).await?;
        publier_tx(&mut tx, etab, types::PERSONNEL_DEPART_ANNULE, l.agent_id, payload, actor).await?;
        let l = depart_tx(&mut tx, etab, id, false).await?;
        let dto = dto_tx(&mut tx, etab, l, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// EQ074 : les départs planifiés dont la date est passée s'appliquent seuls (réglable), au nom de la personne qui les
    /// a planifiés si elle en a toujours le droit. Un départ bloqué reste planifié et sera repris au passage suivant.
    pub async fn appliquer_departs_echus(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !crate::structure_etab::structure::booleen(&mut tx, etab, "personnels.depart_auto").await? {
            return Ok(0);
        }
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let echus: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT d.id, d.planifie_par, m.role FROM ent_agent_depart d
               JOIN ent_membership m ON m.etablissement_id = d.etablissement_id AND m.user_id = d.planifie_par
              WHERE d.etablissement_id = $1 AND d.statut = 'planifie' AND d.date_depart < $2
              ORDER BY d.date_depart, d.id, m.role",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut faits = std::collections::BTreeSet::new();
        for (id, auteur, role) in echus {
            if faits.contains(&id)
                || !self.a_action_etablissement(etab, auteur, &role, Action::PersonnelsGerer).await?
            {
                continue;
            }
            match self.executer_depart_for_actor(etab, auteur, &role, id).await {
                Ok(_) => {
                    faits.insert(id);
                }
                Err(e) => tracing::warn!(%etab, depart = %id, "départ à appliquer à la main : {e}"),
            }
        }
        Ok(faits.len())
    }

    /// PRS-31 / PRS-32 — exécute le départ. Reprenable : voir l'en-tête du module.
    pub async fn executer_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DepartDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer).await?;
        // État de départ, sans verrou : chaque étape ouvre sa propre transaction (commandes existantes).
        let (l, user, jour, restants, au_engagement) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let jour = aujourdhui_tx(&mut tx, etab).await?;
            let l = depart_tx(&mut tx, etab, id, false).await?;
            if l.statut != "planifie" {
                return Err(conflit("Ce départ n'est plus planifié."));
            }
            let user = compte_tx(&mut tx, etab, l.agent_id).await?;
            let r = restants_tx(&mut tx, etab, l.agent_id, user, l.date_depart, jour).await?;
            let (au,): (Option<NaiveDate>,) = sqlx::query_as(
                "SELECT au FROM ent_agent_engagement WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab).bind(l.engagement_id).fetch_one(&mut *tx).await.map_err(db)?;
            (l, user, jour, r, au)
        };
        if restants.commencent_apres > 0 {
            return Err(conflit(
                "Des éléments commencent après la date de départ : les corriger ou les annuler avant d'exécuter.",
            ));
        }
        let date = l.date_depart;
        let acteur = Acteur { etablissement_id: etab, user_id: actor, role };
        for i in &restants.interventions {
            self.terminer_intervention_for_actor(etab, actor, role, *i, &TerminerInterventionBody { au: Some(date) }).await?;
        }
        for m in &restants.missions {
            self.terminer_mission_for_actor(etab, actor, role, *m, &TerminerMissionBody { au: date }).await?;
        }
        for r in &restants.responsabilites {
            self.terminer_responsable_groupe_for_actor(etab, actor, role, *r, &TerminerResponsableBody { au: Some(date) }).await?;
        }
        for (equipe, membre) in &restants.equipes {
            self.terminer_membre_equipe_for_actor(etab, actor, role, *equipe, *membre, &TerminerMembreBody { au: Some(date) }).await?;
        }
        for d in &restants.delegations {
            self.delegation_revoquer(&acteur, *d).await?;
        }
        if au_engagement.is_none() {
            self.terminer_engagement_for_actor(
                etab, actor, role, l.engagement_id,
                &TerminerEngagementBody { au: date, motif_fin: l.motif_fin.clone() },
            )
            .await?;
        }
        if let Some(u) = user {
            let etat = self.acces_etat(etab, u).await?;
            if etat.as_ref().is_some_and(|e| e.etat.as_str() != "ferme") {
                if date <= jour {
                    let motif = match l.motif_fin.as_str() {
                        "fin_contrat" => "fin_contrat",
                        "mutation" => "mutation",
                        "deces" | "autre" => "autre",
                        _ => "depart",
                    };
                    self.acces_fermer_for_actor(etab, actor, role, u, motif).await?;
                } else {
                    self.acces_programmer_fin_for_actor(etab, actor, role, u, Some(date)).await?;
                }
            }
        }
        // Dernière étape : le départ est exécuté (une fois ; le garde SQL est le filet d'un appel concurrent).
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_agent_depart SET statut = 'execute', execute_le = now(), execute_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'planifie'",
        )
        .bind(etab).bind(id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?.rows_affected();
        if n != 1 {
            return Err(conflit("Ce départ n'est plus planifié."));
        }
        let payload = charge(id, l.agent_id, date, &l.motif_fin);
        journal_tx(&mut tx, etab, "depart_execute", "Départ exécuté", payload.clone(), actor).await?;
        publier_tx(&mut tx, etab, types::PERSONNEL_PARTI, l.agent_id, payload, actor).await?;
        let l = depart_tx(&mut tx, etab, id, false).await?;
        let dto = dto_tx(&mut tx, etab, l, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}
