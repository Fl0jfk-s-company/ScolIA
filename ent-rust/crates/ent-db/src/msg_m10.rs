//! Messagerie, lot M10a (`docs/socles/16_MESSAGERIE.md` §10.2 point 3, R-M23, MSG-228, CM-27, Q-M7) : indicateur de
//! vigilance des fils encadrés.
//!
//! * **Déterministe, sans contenu, sans IA** : seuls des comptes et des dates sont lus, jamais le texte d'un message.
//! * **Jamais un score** : on rend la liste des **signaux** constatés (codes), pas un nombre ; un couple adulte–élève
//!   n'est rendu qu'à partir de [`SIGNAUX_MINIMUM`] signaux.
//! * **Visible du seul référent désigné** (par la direction) : ni l'adulte, ni l'élève, ni la direction du seul fait de
//!   son rôle. Les fils des boîtes de service et les fils C3 sont hors du calcul.
//! * Ce n'est ni une sanction ni un blocage : aucune écriture dans un fil, aucun avis à l'adulte.

use chrono::{DateTime, Utc};
use ent_auth::{Action, Role};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Au moins ce nombre de signaux pour qu'un couple soit rendu.
pub const SIGNAUX_MINIMUM: usize = 2;
/// Fréquence élevée : messages de l'adulte vers l'élève sur 30 jours.
pub const MESSAGES_30J_SEUIL: i64 = 10;
/// Messages de l'adulte hors plage (avant 7 h, à partir de 20 h, samedi et dimanche) sur 30 jours.
pub const HORS_PLAGE_30J_SEUIL: i64 = 3;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SignalVigilance {
    pub adulte_user_id: Uuid,
    pub eleve_id: Uuid,
    /// Codes parmi `frequence_elevee`, `hors_plage`, `aucun_lien_avec_l_eleve`, `fil_ouvert_par_l_adulte`.
    pub signaux: Vec<&'static str>,
    /// Fils concernés : sert à ouvrir une supervision motivée (jamais à lire).
    pub fil_ids: Vec<Uuid>,
}

#[derive(FromRow)]
struct Couple {
    adulte: Uuid,
    eleve_id: Uuid,
    ouverts: i64,
    messages: i64,
    hors_plage: i64,
    role_base: String,
    fil_ids: Vec<Uuid>,
}

/// Les signaux d'un couple, purs (testés sans base).
pub fn signaux_du_couple(
    ouverts: i64,
    messages: i64,
    hors_plage: i64,
    a_un_lien: bool,
) -> Vec<&'static str> {
    let mut v = Vec::new();
    if messages >= MESSAGES_30J_SEUIL {
        v.push("frequence_elevee");
    }
    if hors_plage >= HORS_PLAGE_30J_SEUIL {
        v.push("hors_plage");
    }
    if !a_un_lien {
        v.push("aucun_lien_avec_l_eleve");
    }
    if ouverts > 0 {
        v.push("fil_ouvert_par_l_adulte");
    }
    v
}

impl PgEnt {
    /// La direction désigne un référent de la vigilance (un personnel de l'établissement).
    pub async fn designer_referent_vigilance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
    ) -> Result<(), EntDbError> {
        self.designer_referent(etab, actor, role, cible, "vigilance").await
    }

    pub async fn designer_referent_supervision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
    ) -> Result<(), EntDbError> {
        self.designer_referent(etab, actor, role, cible, "supervision").await
    }

    async fn designer_referent(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
        nature: &str,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (personnel,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                              AND role NOT IN ('parent', 'eleve'))",
        )
        .bind(etab)
        .bind(cible)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !personnel {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "INSERT INTO ent_msg_referent (id, etablissement_id, user_id, nature, designe_par_user_id)
             VALUES ($1, $2, $3, $5, $4) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(cible)
        .bind(actor)
        .bind(nature)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn retirer_referent_vigilance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
    ) -> Result<(), EntDbError> {
        self.retirer_referent(etab, actor, role, cible, "vigilance").await
    }

    pub async fn retirer_referent_supervision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
    ) -> Result<(), EntDbError> {
        self.retirer_referent(etab, actor, role, cible, "supervision").await
    }

    async fn retirer_referent(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
        nature: &str,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let retires = sqlx::query(
            "UPDATE ent_msg_referent SET au = now(), retire_par_user_id = $3
              WHERE etablissement_id = $1 AND user_id = $2 AND nature = $4 AND au IS NULL",
        )
        .bind(etab)
        .bind(cible)
        .bind(actor)
        .bind(nature)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        // Rien à retirer dans cet établissement (cible inconnue ou d'un autre) : « introuvable », jamais un succès.
        if retires == 0 {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub(crate) async fn est_referent_nature(&self, etab: Uuid, user: Uuid, nature: &str) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_msg_referent WHERE etablissement_id = $1 AND user_id = $2
                              AND nature = $3 AND au IS NULL)",
        )
        .bind(etab)
        .bind(user)
        .bind(nature)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ok)
    }

    /// MSG-228 : l'indicateur, pour le seul référent désigné. Aucun contenu n'est lu.
    pub async fn vigilance_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<SignalVigilance>, EntDbError> {
        self.vigilance_a(etab, user, role, Utc::now()).await
    }

    /// Le lien « Vigilance » n'est montré qu'à un référent : répondre « non » évite de sonder par un refus.
    pub async fn vigilance_ouverte_for_actor(&self, etab: Uuid, user: Uuid, role: &str) -> Result<bool, EntDbError> {
        Ok(Role::parse(role).is_some_and(|r| r.is_staff())
            && self.est_referent_nature(etab, user, "vigilance").await?)
    }

    pub(crate) async fn vigilance_a(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<SignalVigilance>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !self.est_referent_nature(etab, user, "vigilance").await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Couples adulte–élève mineur dans un fil individuel (hors boîte, hors C3) ; comptes et dates seulement.
        let couples: Vec<Couple> = sqlx::query_as(
            "WITH tz AS (SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p
                                           WHERE p.etablissement_id = $1), 'Europe/Paris') AS z),
             paires AS (
                SELECT DISTINCT f.id AS fil_id, pe.user_id AS adulte, pa.eleve_id
                  FROM ent_msg_fil f
                  JOIN ent_msg_participant pa ON pa.etablissement_id = f.etablissement_id AND pa.fil_id = f.id
                                             AND pa.cote = 'eleve' AND pa.au IS NULL
                  JOIN ent_msg_participant pb ON pb.etablissement_id = f.etablissement_id AND pb.fil_id = f.id
                                             AND pb.cote = 'etablissement' AND pb.au IS NULL
                                             AND pb.personne_id IS NOT NULL AND pb.boite_id IS NULL
                  JOIN ent_personne pe ON pe.etablissement_id = f.etablissement_id AND pe.id = pb.personne_id
                  JOIN ent_eleve e ON e.etablissement_id = f.etablissement_id AND e.id = pa.eleve_id
                 WHERE f.etablissement_id = $1 AND f.sensibilite <> 'C3' AND pe.user_id IS NOT NULL
                   AND NOT ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1, $2))
                   AND NOT EXISTS (SELECT 1 FROM ent_msg_participant px WHERE px.etablissement_id = f.etablissement_id
                                      AND px.fil_id = f.id AND px.boite_id IS NOT NULL))
             SELECT p.adulte, p.eleve_id, array_agg(p.fil_id) AS fil_ids,
                    (SELECT count(*) FROM ent_msg_fil f2 WHERE f2.etablissement_id = $1 AND f2.id = ANY(array_agg(p.fil_id))
                        AND f2.created_by_user_id = p.adulte) AS ouverts,
                    (SELECT count(*) FROM ent_msg m WHERE m.etablissement_id = $1 AND m.fil_id = ANY(array_agg(p.fil_id))
                        AND m.auteur_user_id = p.adulte AND m.retire_le IS NULL AND m.created_at >= $2 - INTERVAL '30 days'
                        AND m.created_at <= $2) AS messages,
                    (SELECT count(*) FROM ent_msg m, tz WHERE m.etablissement_id = $1 AND m.fil_id = ANY(array_agg(p.fil_id))
                        AND m.auteur_user_id = p.adulte AND m.retire_le IS NULL AND m.created_at >= $2 - INTERVAL '30 days'
                        AND m.created_at <= $2
                        AND (extract(hour FROM m.created_at AT TIME ZONE tz.z) < 7
                             OR extract(hour FROM m.created_at AT TIME ZONE tz.z) >= 20
                             OR extract(isodow FROM m.created_at AT TIME ZONE tz.z) >= 6)) AS hors_plage,
                    COALESCE((SELECT mb.role FROM ent_membership mb WHERE mb.etablissement_id = $1
                                 AND mb.user_id = p.adulte LIMIT 1), 'administratif') AS role_base
               FROM paires p GROUP BY p.adulte, p.eleve_id",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut rendus = Vec::new();
        for c in couples {
            let lien = self
                .autoriser_eleve(etab, c.adulte, &c.role_base, Action::SuiviEleve, c.eleve_id)
                .await?;
            let signaux = signaux_du_couple(c.ouverts, c.messages, c.hors_plage, lien);
            if signaux.len() >= SIGNAUX_MINIMUM {
                rendus.push(SignalVigilance {
                    adulte_user_id: c.adulte,
                    eleve_id: c.eleve_id,
                    signaux,
                    fil_ids: c.fil_ids,
                });
            }
        }
        rendus.sort_by_key(|s| (s.adulte_user_id, s.eleve_id));
        Ok(rendus)
    }
}
