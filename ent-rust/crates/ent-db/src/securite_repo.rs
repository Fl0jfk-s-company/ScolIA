//! Politique de sécurité par établissement (socle 1, A2) : passkey obligatoire
//! par rôle (D-009). Tant qu'un compte soumis à l'obligation n'a pas de passkey,
//! la connexion n'ouvre qu'une session « enrôlement » (voir `auth_repo`).
//!
//! Défaut (audit 2026-12-19, S3 ; D-009) : tant que l'établissement n'a **jamais** fixé sa politique, la passkey est
//! obligatoire pour `admin` et `direction` — **en production seulement** (`ENT_ENV` non explicitement labo/dev/test/démo)
//! et **si le moteur WebAuthn est configuré** (sinon les comptes seraient verrouillés, revue E5). Dès qu'une direction
//! enregistre sa politique (même vide), ce choix explicite prime. Déploiement par vagues ensuite : personnels, puis
//! familles et élèves.

use ent_auth::Role;
use uuid::Uuid;

use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};

fn db(err: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("securite_repo", err))
}

/// Pure : défaut sûr de la politique passkey (production avec moteur WebAuthn : admin et direction).
pub(crate) fn roles_passkey_defaut(env_non_prod: bool, moteur_configure: bool) -> Vec<String> {
    if env_non_prod || !moteur_configure {
        return Vec::new();
    }
    vec![Role::Admin.as_str().to_string(), Role::Direction.as_str().to_string()]
}

/// Politique lisible par la direction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PolitiqueSecurite {
    pub passkey_obligatoire_roles: Vec<String>,
    /// Délai avant l'effet d'une réinitialisation de passkeys par la direction (0, 4 ou 24 heures ; 0 par défaut).
    pub passkey_reset_delai_heures: i32,
    /// L'obligation ne vaut qu'à partir de ce jour (date de l'établissement) ; `None` : tout de suite.
    pub passkey_obligatoire_le: Option<chrono::NaiveDate>,
}

impl PgEnt {
    /// Politique de l'établissement (défaut sûr : voir [`Self::roles_passkey_par_defaut`]).
    pub async fn politique_securite(
        &self,
        etablissement_id: Uuid,
    ) -> Result<PolitiqueSecurite, EntDbError> {
        let row: Option<(Vec<String>, i32, Option<chrono::NaiveDate>)> = sqlx::query_as(
            "SELECT passkey_obligatoire_roles, passkey_reset_delai_heures, passkey_obligatoire_le FROM ent_politique_securite
              WHERE etablissement_id = $1",
        )
        .bind(etablissement_id)
        .fetch_optional(&mut *crate::tenant_tx::TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?)
        .await
        .map_err(db)?;
        let (passkey_obligatoire_roles, passkey_reset_delai_heures, passkey_obligatoire_le) =
            row.unwrap_or_else(|| (self.roles_passkey_par_defaut(), 0, None));
        Ok(PolitiqueSecurite { passkey_obligatoire_roles, passkey_reset_delai_heures, passkey_obligatoire_le })
    }

    /// Rôles soumis à la passkey tant que la politique n'a jamais été fixée (audit S3).
    fn roles_passkey_par_defaut(&self) -> Vec<String> {
        roles_passkey_defaut(ent_auth::env_non_prod(), self.passkey_engine().is_ok())
    }

    /// La passkey est-elle obligatoire pour ce rôle dans cet établissement ?
    pub async fn passkey_obligatoire(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        let p = self.politique_securite(etablissement_id).await?;
        if !p.passkey_obligatoire_roles.iter().any(|r| Role::parse(r) == Some(parsed)) {
            return Ok(false);
        }
        match p.passkey_obligatoire_le {
            Some(le) => Ok(self.aujourdhui_etablissement(etablissement_id).await? >= le),
            None => Ok(true),
        }
    }

    /// Fixe le jour à partir duquel la passkey est obligatoire (`None` : tout de suite). À appeler avant
    /// d'enregistrer les rôles, qui ferme les sessions des comptes soumis dès maintenant.
    pub async fn definir_date_passkey_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_role: &str,
        le: Option<chrono::NaiveDate>,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(actor_role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let defaut = self.roles_passkey_par_defaut();
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_politique_securite (etablissement_id, passkey_obligatoire_roles, passkey_obligatoire_le)
             VALUES ($1, $2, $3)
             ON CONFLICT (etablissement_id) DO UPDATE SET passkey_obligatoire_le = EXCLUDED.passkey_obligatoire_le, modifie_at = now()",
        )
        .bind(etablissement_id)
        .bind(defaut)
        .bind(le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Passkey obligatoire pour **ce compte** dans cet établissement : la politique de
    /// l'établissement pour le rôle, OU l'invitation qui a ouvert sa casquette personnel (socle 6,
    /// P2 : D-009, « passkey obligatoire en première vague pour tous les comptes du personnel
    /// invités »). Une session de casquette parent n'est pas concernée.
    pub async fn passkey_obligatoire_compte(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        if self.passkey_obligatoire(etablissement_id, role).await? {
            return Ok(true);
        }
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(false);
        }
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let (requise,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_membership_casquette
              WHERE user_id = $1 AND etablissement_id = $2 AND casquette = 'personnel'
                AND passkey_requise AND etat = 'ouvert')",
        )
        .bind(user_id)
        .bind(etablissement_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(requise)
    }

    /// Fixe la politique : Admin ou Direction seulement ; rôles inconnus refusés.
    /// Journalisé (acteur réel).
    pub async fn definir_politique_securite_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        roles: &[String],
        reset_delai_heures: Option<i32>,
    ) -> Result<PolitiqueSecurite, EntDbError> {
        if !matches!(Role::parse(actor_role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        if reset_delai_heures.is_some_and(|h| ![0, 4, 24].contains(&h)) {
            return Err(EntDbError::SaisieInvalide("Délai : immédiat, 4 heures ou 24 heures."));
        }
        let mut canon: Vec<String> = Vec::new();
        for r in roles {
            let parsed = Role::parse(r).ok_or(EntDbError::Domain(
                domain_eleve::DomainError::ValeurInvalide,
            ))?;
            let s = parsed.as_str().to_string();
            if !canon.contains(&s) {
                canon.push(s);
            }
        }
        canon.sort();
        // Revue E5 : imposer la passkey sans moteur WebAuthn configuré
        // verrouillerait tous les comptes concernés (direction comprise).
        if !canon.is_empty() {
            self.passkey_engine()?;
        }
        let mut txw = crate::tenant_tx::TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let (delai,): (i32,) = sqlx::query_as(
            "INSERT INTO ent_politique_securite
                 (etablissement_id, passkey_obligatoire_roles, modifie_par_user_id, modifie_at, passkey_reset_delai_heures)
             VALUES ($1, $2, $3, now(), COALESCE($4, 0))
             ON CONFLICT (etablissement_id) DO UPDATE
                SET passkey_obligatoire_roles = EXCLUDED.passkey_obligatoire_roles,
                    modifie_par_user_id = EXCLUDED.modifie_par_user_id,
                    passkey_reset_delai_heures = COALESCE($4, ent_politique_securite.passkey_reset_delai_heures),
                    modifie_at = now()
             RETURNING passkey_reset_delai_heures",
        )
        .bind(etablissement_id)
        .bind(&canon)
        .bind(actor_user_id)
        .bind(reset_delai_heures)
        .fetch_one(&mut *txw)
        .await
        .map_err(db)?;
        txw.commit().await.map_err(db)?;
        // Revue E5 : les sessions complètes déjà ouvertes par des comptes
        // désormais soumis et sans passkey sont fermées (la prochaine connexion
        // passe par l'enrôlement). La session de l'acteur est conservée.
        let le = self.politique_securite(etablissement_id).await?.passkey_obligatoire_le;
        let en_vigueur = match le {
            Some(le) => self.aujourdhui_etablissement(etablissement_id).await? >= le,
            None => true,
        };
        let soumis: &[String] = if en_vigueur { &canon } else { &[] };
        sqlx::query(
            "UPDATE ent_session s SET revoked_at = now()
               FROM ent_membership m
              WHERE s.etablissement_id = $1
                AND s.revoked_at IS NULL
                AND s.portee = 'complete'
                AND s.user_id <> $3
                AND m.user_id = s.user_id AND m.etablissement_id = s.etablissement_id
                AND m.role = ANY($2)
                AND NOT EXISTS (SELECT 1 FROM ent_passkey_credential p
                                 WHERE p.user_id = s.user_id)",
        )
        .bind(etablissement_id)
        .bind(soumis)
        .bind(actor_user_id)
        .execute(self.pool())
        .await
        .map_err(db)?;
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            "politique_securite",
            "Politique de sécurité : passkey obligatoire",
            serde_json::json!({ "passkey_obligatoire_roles": canon, "passkey_reset_delai_heures": delai }),
        )
        .await;
        Ok(PolitiqueSecurite {
            passkey_obligatoire_roles: canon,
            passkey_reset_delai_heures: delai,
            passkey_obligatoire_le: le,
        })
    }

    /// Appareils connectés de la personne (toutes ses sessions actives).
    pub async fn sessions_actives_for_actor(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<crate::SessionAppareil>, EntDbError> {
        Ok(self.auth_repo().list_sessions_actives(user_id).await?)
    }

    /// « Déconnecter cet appareil » : seulement une session de la personne.
    pub async fn revoquer_session_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        session_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let ok = self
            .auth_repo()
            .revoke_session_of_user(user_id, session_id)
            .await?;
        if ok {
            self.audit_compte(
                etablissement_id,
                user_id,
                "",
                "session_revoquee",
                "Déconnexion d'un appareil",
                serde_json::json!({ "session_id": session_id.to_string() }),
            )
            .await;
        }
        Ok(ok)
    }
}

#[cfg(test)]
mod tests_defaut {
    use super::*;

    #[test]
    fn defaut_passkey_admin_direction_en_prod_avec_moteur() {
        assert_eq!(roles_passkey_defaut(false, true), ["admin", "direction"]);
    }

    #[test]
    fn defaut_vide_en_labo_ou_sans_moteur() {
        assert!(roles_passkey_defaut(true, true).is_empty());
        assert!(roles_passkey_defaut(false, false).is_empty());
    }
}
