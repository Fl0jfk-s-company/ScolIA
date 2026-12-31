//! Messagerie, lot M10f (`docs/socles/16_MESSAGERIE.md` §14, MSG-221, MSG-229, MSG-252, MSG-333, R-M46, R-M60) :
//! signalement d'un comportement, information préoccupante depuis un fil, liste et revue des gels, fil « personnel ».

use chrono::{DateTime, Utc};
use ent_auth::Role;
use ent_events::types;
use serde::Serialize;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::msg_m10d::MOTIFS_RESTRICTION;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::DomainError;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::MsgFilIntrouvable)
}

/// Un gel sans revue depuis ce délai remonte à la direction (R-M60).
pub const REVUE_GEL_MOIS: i32 = 12;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PersonneDuFil {
    pub user_id: Uuid,
    pub nom: String,
    /// `famille` ou `eleve`.
    pub cote: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ComportementOuvert {
    pub id: Uuid,
    pub signale_par: String,
    pub vise_user_id: Uuid,
    pub vise: String,
    pub fil_id: Option<Uuid>,
    pub motif: String,
    pub description: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct GelActif {
    pub fil_id: Uuid,
    pub motif: String,
    pub pose_le: DateTime<Utc>,
    pub pose_par: String,
    pub derniere_revue: Option<DateTime<Utc>>,
    pub a_revoir: bool,
}

impl PgEnt {
    /// Les comptes famille et élève d'un fil (personnel qui y a accès) : sert à signaler un comportement.
    pub async fn personnes_du_fil_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<Vec<PersonneDuFil>, EntDbError> {
        if !Role::parse(role).is_some_and(Role::is_staff) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, actor, role, &fil).await? {
            return Err(introuvable());
        }
        sqlx::query_as(
            "SELECT DISTINCT u.id AS user_id, u.display_name AS nom, p.cote
               FROM ent_msg_participant p
               LEFT JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
               LEFT JOIN ent_eleve_compte c ON c.etablissement_id = p.etablissement_id AND c.eleve_id = p.eleve_id
               JOIN ent_user u ON u.id = coalesce(pe.user_id, c.user_id)
              WHERE p.etablissement_id = $1 AND p.fil_id = $2 AND p.au IS NULL AND p.cote IN ('famille', 'eleve')
              ORDER BY u.display_name, u.id",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)
    }

    /// MSG-221 : un personnel signale le comportement d'un parent ou d'un élève. Un harcèlement gèle le fil désigné.
    #[allow(clippy::too_many_arguments)]
    pub async fn signaler_comportement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        vise: Uuid,
        fil_id: Option<Uuid>,
        motif: &str,
        description: &str,
    ) -> Result<Uuid, EntDbError> {
        if !Role::parse(role).is_some_and(Role::is_staff) {
            return Err(EntDbError::Forbidden);
        }
        let description = description.trim();
        if !MOTIFS_RESTRICTION.contains(&motif)
            || !(10..=2000).contains(&description.chars().count())
        {
            return Err(EntDbError::SaisieInvalide(
                "un motif et un récit de 10 à 2000 caractères sont attendus",
            ));
        }
        if let Some(f) = fil_id {
            let personnes = self
                .personnes_du_fil_for_actor(etab, actor, role, f)
                .await?;
            if !personnes.iter().any(|p| p.user_id == vise) {
                return Err(introuvable());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let famille: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                              AND role IN ('parent', 'eleve'))",
        )
        .bind(etab)
        .bind(vise)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !famille {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_msg_comportement (id, etablissement_id, signale_par_user_id, vise_user_id, fil_id, motif, description)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(actor)
        .bind(vise)
        .bind(fil_id)
        .bind(motif)
        .bind(description)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if let (Some(f), "harcelement") = (fil_id, motif) {
            self.poser_gel(etab, actor, f, "harcelement").await?;
        }
        self.publier_protection(
            etab,
            types::MESSAGERIE_SIGNALEMENT_CREE,
            fil_id.unwrap_or(id),
            actor,
            json!({ "comportement": id, "motif": motif }),
        )
        .await?;
        Ok(id)
    }

    /// Signalements de comportement ouverts (direction).
    pub async fn comportements_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<ComportementOuvert>, EntDbError> {
        self.exiger_direction_msg(role).await?;
        sqlx::query_as(
            "SELECT c.id, coalesce(a.display_name, 'Compte supprimé') AS signale_par, c.vise_user_id,
                    coalesce(v.display_name, 'Compte supprimé') AS vise, c.fil_id, c.motif, c.description, c.cree_le
               FROM ent_msg_comportement c
               LEFT JOIN ent_user a ON a.id = c.signale_par_user_id
               LEFT JOIN ent_user v ON v.id = c.vise_user_id
              WHERE c.etablissement_id = $1 AND c.etat = 'ouvert' ORDER BY c.cree_le, c.id",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)
    }

    /// Traite un signalement de comportement (direction) : `classe`, `restriction` (posée à part) ou `transmis`.
    pub async fn traiter_comportement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        decision: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_msg(role).await?;
        if !matches!(decision, "classe" | "restriction" | "transmis") {
            return Err(EntDbError::SaisieInvalide("décision invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fil: Option<(Option<Uuid>,)> = sqlx::query_as(
            "UPDATE ent_msg_comportement SET etat = 'traite', decision = $3, traite_par_user_id = $4, traite_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouvert' RETURNING fil_id",
        )
        .bind(etab)
        .bind(id)
        .bind(decision)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((fil,)) = fil else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        tx.commit().await.map_err(db)?;
        self.publier_protection(
            etab,
            types::MESSAGERIE_SIGNALEMENT_TRAITE,
            fil.unwrap_or(id),
            actor,
            json!({ "comportement": id, "decision": decision }),
        )
        .await
    }

    /// MSG-229 : depuis un fil, ouvre le parcours « information préoccupante » : le fil est gelé (preuve), aucun avis
    /// n'est envoyé à la famille ; la fiche se rédige ensuite au socle 36. Rend l'élève du fil.
    pub async fn information_preoccupante_depuis_fil_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let direction = matches!(parsed, Role::Admin | Role::Direction);
        if !direction && !matches!(parsed, Role::Cpe | Role::Infirmerie | Role::Psy) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !direction && !self.actor_can_access_fil(etab, actor, role, &fil).await? {
            return Err(introuvable());
        }
        self.poser_gel(etab, actor, fil_id, "maltraitance").await?;
        Ok(fil.eleve_id)
    }

    /// MSG-252 : fils gelés et leurs motifs (direction). Aucun sujet, aucun contenu.
    pub async fn gels_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<GelActif>, EntDbError> {
        self.exiger_direction_msg(role).await?;
        sqlx::query_as(
            "SELECT g.fil_id, g.motif, g.pose_le, coalesce(u.display_name, 'Compte supprimé') AS pose_par,
                    r.derniere AS derniere_revue,
                    greatest(g.pose_le, coalesce(r.derniere, g.pose_le)) <= now() - make_interval(months => $2) AS a_revoir
               FROM ent_msg_gel g
               LEFT JOIN ent_user u ON u.id = g.pose_par_user_id
               LEFT JOIN LATERAL (SELECT max(x.decide_le) AS derniere FROM ent_msg_gel_revue x
                                   WHERE x.etablissement_id = g.etablissement_id AND x.fil_id = g.fil_id
                                     AND x.decide_le >= g.pose_le) r ON true
              WHERE g.etablissement_id = $1 AND g.leve_le IS NULL
              ORDER BY a_revoir DESC, g.pose_le, g.fil_id",
        )
        .bind(etab)
        .bind(REVUE_GEL_MOIS)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)
    }

    /// MSG-333 : maintien motivé d'un gel à la revue (la levée passe par le geste de levée).
    pub async fn maintenir_gel_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_msg(role).await?;
        let motif = motif.trim();
        if !(10..=1000).contains(&motif.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "le motif du maintien fait entre 10 et 1000 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gele: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_msg_gel WHERE etablissement_id = $1 AND fil_id = $2 AND leve_le IS NULL)",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !gele {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_msg_gel_revue (id, etablissement_id, fil_id, motif, decide_par_user_id) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(fil_id)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// R-M46 : un participant personnel marque un fil interne « personnel » (il n'est alors plus supervisable) ; seul
    /// l'auteur de la marque la retire.
    pub async fn marquer_fil_personnel_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
        personnel: bool,
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(Role::is_staff) {
            return Err(EntDbError::Forbidden);
        }
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or_else(introuvable)?;
        if !self.actor_can_access_fil(etab, actor, role, &fil).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_msg_fil SET
                    personnel_marque_par = CASE WHEN $4 THEN coalesce(personnel_marque_par, $3) END,
                    personnel_marque_le = CASE WHEN $4 THEN coalesce(personnel_marque_le, now()) END
              WHERE etablissement_id = $1 AND id = $2 AND nature IN ('interne', 'equipe')
                AND ($4 OR personnel_marque_par IS NULL OR personnel_marque_par = $3)",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(actor)
        .bind(personnel)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::ConflitDossier(
                "seul un fil interne se marque « personnel », et seul l'auteur de la marque la retire",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
