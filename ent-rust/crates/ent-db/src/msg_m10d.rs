//! Messagerie, lot M10d (`docs/socles/16_MESSAGERIE.md` §14.2, MSG-223, MSG-226, MSG-335, R-M40) : retrait par modération,
//! restriction d'une personne et réexamen.
//!
//! * **Retrait** : direction seulement, motif en code. Masquage tracé : le contenu reste conservé (preuve), il n'est plus
//!   servi aux participants. Refusé sur un fil gelé (MSG-224) et sur un fil C3 (responsabilité professionnelle).
//! * **Restriction** : direction seulement, sur un compte parent ou élève. `boite_seulement` (écrire aux boîtes de service)
//!   ou `lecture_seule`. La personne lit et reçoit toujours l'information due ; elle voit le seul message neutre de la
//!   direction, jamais le motif. Réexamen rappelé à 30 jours ; la personne peut le demander une fois par 30 jours.

use chrono::{DateTime, Utc};
use ent_auth::Role;
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::DomainError;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Motifs d'un retrait par modération.
pub const MOTIFS_RETRAIT_MODERATION: &[&str] = &[
    "injure",
    "menace",
    "harcelement",
    "inapproprie",
    "donnee_personnelle",
    "erreur_envoi",
    "autre",
];
/// Motifs d'une restriction ou d'un signalement de comportement.
pub const MOTIFS_RESTRICTION: &[&str] = &[
    "harcelement",
    "injures",
    "volume_excessif",
    "menaces",
    "autre",
];
pub const MODES_RESTRICTION: &[&str] = &["boite_seulement", "lecture_seule"];
/// Délai du réexamen (R-M40) et intervalle minimal entre deux demandes (MSG-335).
pub const REEXAMEN_JOURS: i32 = 30;
/// Message neutre proposé par défaut à la direction.
pub const INFORMATION_PAR_DEFAUT: &str =
    "L'établissement a limité l'envoi de messages depuis votre compte. Vous continuez à \
     recevoir les informations qui vous concernent. Vous pouvez demander un réexamen.";
const REFUS_RESTREINT: &str =
    "l'établissement a limité l'envoi de messages depuis ce compte ; vous pouvez demander un réexamen depuis la messagerie";

#[derive(Debug, Clone, Serialize)]
pub struct DemandeReexamen {
    pub id: Uuid,
    pub message: String,
    pub demande_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RestrictionActive {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: String,
    pub mode: String,
    pub motif: String,
    pub information: String,
    pub pose_le: DateTime<Utc>,
    pub reexamen_le: DateTime<Utc>,
    pub a_reexaminer: bool,
    pub demande: Option<DemandeReexamen>,
}

/// Ce que voit la personne restreinte : jamais le motif, ni l'auteur.
#[derive(Debug, Clone, Serialize)]
pub struct MaRestriction {
    pub mode: String,
    pub information: String,
    pub pose_le: DateTime<Utc>,
    pub demande_en_attente: bool,
    pub peut_demander: bool,
    /// Motif écrit de la dernière décision de réexamen, s'il y en a une.
    pub derniere_reponse: Option<String>,
}

#[derive(FromRow)]
struct LigneRestriction {
    id: Uuid,
    user_id: Uuid,
    nom: String,
    mode: String,
    motif: String,
    information: String,
    pose_le: DateTime<Utc>,
    reexamen_le: DateTime<Utc>,
    a_reexaminer: bool,
    demande_id: Option<Uuid>,
    demande_message: Option<String>,
    demande_le: Option<DateTime<Utc>>,
}

impl PgEnt {
    /// Refuse l'envoi d'un compte restreint, avec un texte lisible. `fil` : le fil visé (`None` pour une ouverture) ;
    /// `boite` : vrai si l'ouverture vise une boîte de service.
    pub(crate) async fn refuser_si_restreint(
        &self,
        etab: Uuid,
        user: Uuid,
        fil: Option<Uuid>,
        boite: bool,
    ) -> Result<(), EntDbError> {
        let ligne: Option<(String, bool)> = sqlx::query_as(
            "SELECT r.mode,
                    $4 OR EXISTS (SELECT 1 FROM ent_msg_fil f WHERE f.etablissement_id = r.etablissement_id
                                    AND f.id = $3 AND f.nature = 'boite')
               FROM ent_msg_restriction r
              WHERE r.etablissement_id = $1 AND r.user_id = $2 AND r.leve_le IS NULL",
        )
        .bind(etab)
        .bind(user)
        .bind(fil)
        .bind(boite)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        match ligne {
            None => Ok(()),
            Some((mode, true)) if mode == "boite_seulement" => Ok(()),
            Some(_) => Err(EntDbError::ConflitDossier(REFUS_RESTREINT)),
        }
    }

    /// MSG-223 : retire un message par modération (direction).
    pub async fn retirer_par_moderation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        message: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_msg(role).await?;
        if !MOTIFS_RETRAIT_MODERATION.contains(&motif) {
            return Err(EntDbError::SaisieInvalide("motif de retrait invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(Uuid, String, bool, bool, String)> = sqlx::query_as(
            "SELECT f.id, f.etat,
                    f.sensibilite = 'C3' OR EXISTS (SELECT 1 FROM ent_msg_participant p JOIN ent_msg_boite b
                        ON b.etablissement_id = p.etablissement_id AND b.id = p.boite_id
                      WHERE p.etablissement_id = f.etablissement_id AND p.fil_id = f.id AND b.sensibilite = 'C3'),
                    m.retire_le IS NOT NULL, m.type
               FROM ent_msg m JOIN ent_msg_fil f ON f.etablissement_id = m.etablissement_id AND f.id = m.fil_id
              WHERE m.etablissement_id = $1 AND m.id = $2 FOR SHARE OF f",
        )
        .bind(etab)
        .bind(message)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((fil_id, etat, c3, retire, type_)) = ligne else {
            return Err(introuvable());
        };
        if c3 || type_ == "systeme" {
            return Err(EntDbError::Forbidden);
        }
        if etat == "gele" {
            return Err(EntDbError::ConflitDossier(
                "la conversation est gelée : levez le gel avant de retirer un message",
            ));
        }
        if retire {
            return Err(EntDbError::ConflitDossier("ce message est déjà retiré"));
        }
        let n = sqlx::query(
            "UPDATE ent_msg SET retire_le = now(), retire_par = $3, retrait_par = 'etablissement', retrait_motif_code = $4
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(message)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::ConflitDossier("ce message est déjà retiré"));
        }
        tx.commit().await.map_err(db)?;
        self.publier_protection(
            etab,
            types::MESSAGERIE_MESSAGE_RETIRE,
            fil_id,
            actor,
            json!({ "message_id": message, "par": "etablissement", "motif": motif }),
        )
        .await
    }

    pub(crate) async fn publier_protection(
        &self,
        etab: Uuid,
        type_name: &str,
        aggregate_id: Uuid,
        actor: Uuid,
        payload: serde_json::Value,
    ) -> Result<(), EntDbError> {
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: type_name.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id,
                eleve_id: None,
                payload,
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(())
    }

    /// MSG-226 : restreint un compte parent ou élève (direction).
    pub async fn restreindre_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
        mode: &str,
        motif: &str,
        information: Option<&str>,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_direction_msg(role).await?;
        if !MODES_RESTRICTION.contains(&mode) || !MOTIFS_RESTRICTION.contains(&motif) {
            return Err(EntDbError::SaisieInvalide("mode ou motif invalide"));
        }
        let information = information
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(INFORMATION_PAR_DEFAUT);
        if !(10..=1000).contains(&information.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "le message à la personne fait entre 10 et 1000 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let famille: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                              AND role IN ('parent', 'eleve'))",
        )
        .bind(etab)
        .bind(cible)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !famille {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_msg_restriction (id, etablissement_id, user_id, mode, motif, information, pose_par_user_id, reexamen_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, now() + make_interval(days => $8))
             ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(cible)
        .bind(mode)
        .bind(motif)
        .bind(information)
        .bind(actor)
        .bind(REEXAMEN_JOURS)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::ConflitDossier("cette personne est déjà restreinte : levez la restriction avant d'en poser une autre"));
        }
        tx.commit().await.map_err(db)?;
        self.publier_protection(
            etab,
            types::MESSAGERIE_RESTRICTION_POSEE,
            id,
            actor,
            json!({ "restriction": id, "mode": mode }),
        )
        .await?;
        Ok(id)
    }

    /// Lève une restriction (direction).
    pub async fn lever_restriction_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        restriction: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_msg(role).await?;
        if !matches!(motif, "reexamen" | "apaisement" | "erreur") {
            return Err(EntDbError::SaisieInvalide("motif de levée invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_msg_restriction SET leve_le = now(), leve_par_user_id = $3, motif_levee = $4
              WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL",
        )
        .bind(etab)
        .bind(restriction)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        self.publier_protection(
            etab,
            types::MESSAGERIE_RESTRICTION_LEVEE,
            restriction,
            actor,
            json!({ "restriction": restriction, "motif": motif }),
        )
        .await
    }

    /// Restrictions en cours (direction), celles à réexaminer et les demandes en attente en tête.
    pub async fn restrictions_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<RestrictionActive>, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let lignes: Vec<LigneRestriction> = sqlx::query_as(
            "SELECT r.id, r.user_id, u.display_name AS nom, r.mode, r.motif, r.information, r.pose_le, r.reexamen_le,
                    r.reexamen_le <= now() AS a_reexaminer, x.id AS demande_id, x.message AS demande_message,
                    x.demande_le
               FROM ent_msg_restriction r
               JOIN ent_user u ON u.id = r.user_id
               LEFT JOIN ent_msg_reexamen x ON x.etablissement_id = r.etablissement_id AND x.restriction_id = r.id
                                           AND x.decision IS NULL
              WHERE r.etablissement_id = $1 AND r.leve_le IS NULL
              ORDER BY (x.id IS NULL), r.reexamen_le, r.id",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| RestrictionActive {
                id: l.id,
                user_id: l.user_id,
                nom: l.nom,
                mode: l.mode,
                motif: l.motif,
                information: l.information,
                pose_le: l.pose_le,
                reexamen_le: l.reexamen_le,
                a_reexaminer: l.a_reexaminer,
                demande: match (l.demande_id, l.demande_message, l.demande_le) {
                    (Some(id), Some(message), Some(demande_le)) => Some(DemandeReexamen {
                        id,
                        message,
                        demande_le,
                    }),
                    _ => None,
                },
            })
            .collect())
    }

    /// La restriction qui pèse sur **mon** compte, s'il y en a une.
    pub async fn ma_restriction_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Option<MaRestriction>, EntDbError> {
        let ligne: Option<(String, String, DateTime<Utc>, bool, bool, Option<String>)> = sqlx::query_as(
            "SELECT r.mode, r.information, r.pose_le,
                    EXISTS (SELECT 1 FROM ent_msg_reexamen x WHERE x.etablissement_id = r.etablissement_id
                              AND x.restriction_id = r.id AND x.decision IS NULL),
                    NOT EXISTS (SELECT 1 FROM ent_msg_reexamen x WHERE x.etablissement_id = r.etablissement_id
                              AND x.restriction_id = r.id
                              AND (x.decision IS NULL OR x.demande_le > now() - make_interval(days => $3))),
                    (SELECT x.motif_decision FROM ent_msg_reexamen x WHERE x.etablissement_id = r.etablissement_id
                        AND x.restriction_id = r.id AND x.decision IS NOT NULL ORDER BY x.decide_le DESC LIMIT 1)
               FROM ent_msg_restriction r
              WHERE r.etablissement_id = $1 AND r.user_id = $2 AND r.leve_le IS NULL",
        )
        .bind(etab)
        .bind(user)
        .bind(REEXAMEN_JOURS)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(ligne.map(
            |(mode, information, pose_le, demande_en_attente, peut_demander, derniere_reponse)| {
                MaRestriction {
                    mode,
                    information,
                    pose_le,
                    demande_en_attente,
                    peut_demander,
                    derniere_reponse,
                }
            },
        ))
    }

    /// MSG-335 : la personne restreinte demande un réexamen (une fois par 30 jours).
    pub async fn demander_reexamen_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        message: &str,
    ) -> Result<(), EntDbError> {
        let message = message.trim();
        if !(1..=2000).contains(&message.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "la demande fait entre 1 et 2000 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let restriction: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_msg_restriction WHERE etablissement_id = $1 AND user_id = $2 AND leve_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((restriction,)) = restriction else {
            return Err(introuvable());
        };
        let recente: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_msg_reexamen WHERE etablissement_id = $1 AND restriction_id = $2
                              AND (decision IS NULL OR demande_le > now() - make_interval(days => $3)))",
        )
        .bind(etab)
        .bind(restriction)
        .bind(REEXAMEN_JOURS)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recente {
            return Err(EntDbError::ConflitDossier(
                "un réexamen a déjà été demandé il y a moins de 30 jours",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_msg_reexamen (id, etablissement_id, restriction_id, message) VALUES ($1, $2, $3, $4)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(restriction)
        .bind(message)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.publier_protection(
            etab,
            types::MESSAGERIE_REEXAMEN_DEMANDE,
            restriction,
            user,
            json!({ "restriction": restriction }),
        )
        .await
    }

    /// Décide un réexamen (direction), décision motivée. `maintenue` repousse le prochain réexamen de 30 jours ;
    /// `levee` lève la restriction.
    pub async fn decider_reexamen_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        reexamen: Uuid,
        decision: &str,
        motif_decision: &str,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let motif_decision = motif_decision.trim();
        if !matches!(decision, "maintenue" | "levee")
            || !(1..=1000).contains(&motif_decision.chars().count())
        {
            return Err(EntDbError::SaisieInvalide(
                "une décision motivée est attendue",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let restriction: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_msg_reexamen SET decision = $3, motif_decision = $4, decide_par_user_id = $5, decide_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND decision IS NULL RETURNING restriction_id",
        )
        .bind(etab)
        .bind(reexamen)
        .bind(decision)
        .bind(motif_decision)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((restriction,)) = restriction else {
            return Err(introuvable());
        };
        if decision == "levee" {
            sqlx::query(
                "UPDATE ent_msg_restriction SET leve_le = now(), leve_par_user_id = $3, motif_levee = 'reexamen'
                  WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL",
            )
        } else {
            sqlx::query(
                "UPDATE ent_msg_restriction SET reexamen_le = now() + interval '30 days'
                  WHERE etablissement_id = $1 AND id = $2 AND $3::uuid IS NOT NULL AND leve_le IS NULL",
            )
        }
        .bind(etab)
        .bind(restriction)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if decision == "levee" {
            self.publier_protection(
                etab,
                types::MESSAGERIE_RESTRICTION_LEVEE,
                restriction,
                actor,
                json!({ "restriction": restriction, "motif": "reexamen" }),
            )
            .await?;
        }
        Ok(())
    }
}
