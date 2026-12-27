//! **Comptes inactifs** (RGP-175, catégorie de conservation `cpt.compte`).
//!
//! Un compte est inactif quand il n'a plus **aucun** rattachement non fermé, dans aucun établissement, et qu'il n'a
//! donné aucun signe de vie depuis [`MOIS_INACTIVITE`] mois. Il est prévenu par e-mail au moins [`PREAVIS_JOURS`]
//! jours avant d'être **anonymisé** : adresse neutre, plus de nom, de téléphone, de mot de passe, de passkey, de
//! code, de SSO, de session ni d'appareil. Les lignes métier qui le désignent restent. Chaque anonymisation est au journal gardé
//! hors de la base (`journal_effacements`) : une restauration ne ramène pas le compte.
//!
//! Appels système, **jamais automatiques** : aucune route web, seul l'outil d'exploitation les lance.

use crate::journal_effacements::{noter_applique, NatureEffacement};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_mail::OutgoingMail;
use ent_types::conservation::ComptesInactifsDto;
use sqlx::PgConnection;
use uuid::Uuid;

pub const MOIS_INACTIVITE: i32 = 36;
pub const PREAVIS_JOURS: i32 = 30;
const LOT: i64 = 500;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Condition « compte inactif » sur `ent_user u` ; `$1` = instant présent.
fn inactif() -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM ent_membership m WHERE m.user_id = u.id AND m.etat <> 'ferme'
                       AND (m.date_fin IS NULL OR m.date_fin >= ent_aujourdhui_etab(m.etablissement_id)))
         AND NOT EXISTS (SELECT 1 FROM plt_operateur o WHERE o.user_id = u.id AND o.actif)
         AND NOT EXISTS (SELECT 1 FROM ent_compte_inactivite a WHERE a.user_id = u.id AND a.anonymise_le IS NOT NULL)
         AND GREATEST(u.created_at, u.updated_at,
               (SELECT max(v.vu_le) FROM ent_appareil_connu v WHERE v.user_id = u.id),
               (SELECT max(s.last_seen_at) FROM ent_session s WHERE s.user_id = u.id),
               (SELECT max(p.last_used_at) FROM ent_passkey_credential p WHERE p.user_id = u.id))
             < $1::timestamptz - make_interval(months => {MOIS_INACTIVITE})"
    )
}

/// Retire tout ce qui identifie le compte et tout moyen de s'y connecter. Rend les établissements où des appareils peuvent rester.
async fn effacer_compte(c: &mut PgConnection, user: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    // Établissements où des appareils peuvent rester (tables sous RLS, vidées une à une ensuite).
    let etabs: Vec<Uuid> = sqlx::query_scalar(
        "SELECT etablissement_id FROM ent_membership WHERE user_id = $1
         UNION SELECT etablissement_id FROM ent_session WHERE user_id = $1
         UNION SELECT etablissement_id FROM ent_passkey_credential WHERE user_id = $1",
    )
    .bind(user)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for ordre in [
        "DELETE FROM ent_session WHERE user_id = $1",
        "DELETE FROM ent_passkey_credential WHERE user_id = $1",
        "DELETE FROM ent_passkey_challenge WHERE user_id = $1",
        "DELETE FROM ent_code_secours WHERE user_id = $1",
        "DELETE FROM ent_password_reset WHERE user_id = $1",
        "DELETE FROM ent_oidc_identity WHERE user_id = $1",
        "DELETE FROM ent_appareil_connu WHERE user_id = $1",
        "DELETE FROM ent_email_change WHERE user_id = $1",
        "DELETE FROM ent_recuperation_passkey WHERE user_id = $1",
        "DELETE FROM ent_profil_personnel WHERE user_id = $1",
    ] {
        sqlx::query(ordre)
            .bind(user)
            .execute(&mut *c)
            .await
            .map_err(db)?;
    }
    // Adresse neutre et unique (domaine réservé `.invalid`) ; l'empreinte n'est celle d'aucun mot de passe.
    sqlx::query(
        "UPDATE ent_user SET email = $2, password_hash = '!anonymise', display_name = NULL, telephone = NULL,
                updated_at = now()
          WHERE id = $1",
    )
    .bind(user)
    .bind(format!("anonyme-{}@anonyme.invalid", user.simple()))
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(etabs)
}

impl PgEnt {
    /// Un compte prévenu qui s'est reconnecté ou a retrouvé un rattachement sort de la liste.
    async fn comptes_inactifs_oublier(&self, maintenant: DateTime<Utc>) -> Result<(), EntDbError> {
        sqlx::query(&format!(
            "DELETE FROM ent_compte_inactivite c WHERE c.anonymise_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_user u WHERE u.id = c.user_id AND {})",
            inactif()
        ))
        .bind(maintenant)
        .execute(self.pool())
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Des nombres seulement.
    pub async fn comptes_inactifs_etat(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<ComptesInactifsDto, EntDbError> {
        self.comptes_inactifs_oublier(maintenant).await?;
        let a_prevenir: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM ent_user u WHERE {}
                AND NOT EXISTS (SELECT 1 FROM ent_compte_inactivite c WHERE c.user_id = u.id)",
            inactif()
        ))
        .bind(maintenant)
        .fetch_one(self.pool())
        .await
        .map_err(db)?;
        let (prevenus, a_anonymiser, anonymises): (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE anonymise_le IS NULL),
                    count(*) FILTER (WHERE anonymise_le IS NULL AND prevenu_le <= $1::timestamptz - make_interval(days => $2)),
                    count(*) FILTER (WHERE anonymise_le IS NOT NULL)
               FROM ent_compte_inactivite",
        )
        .bind(maintenant)
        .bind(PREAVIS_JOURS)
        .fetch_one(self.pool())
        .await
        .map_err(db)?;
        Ok(ComptesInactifsDto {
            mois: MOIS_INACTIVITE,
            prevenus,
            a_prevenir,
            a_anonymiser,
            anonymises,
        })
    }

    /// Prévient (500 au plus par passage). Seul un envoi confirmé fait courir le préavis.
    pub async fn comptes_inactifs_prevenir(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<ComptesInactifsDto, EntDbError> {
        if !self.mailer.is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        self.comptes_inactifs_oublier(maintenant).await?;
        let cibles: Vec<(Uuid, String)> = sqlx::query_as(&format!(
            "SELECT u.id, u.email FROM ent_user u WHERE {}
                AND NOT EXISTS (SELECT 1 FROM ent_compte_inactivite c WHERE c.user_id = u.id)
              ORDER BY u.id LIMIT $2",
            inactif()
        ))
        .bind(maintenant)
        .bind(LOT)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        for (user, email) in cibles {
            let mail = OutgoingMail {
                to: email,
                subject: "Votre compte va être supprimé (ScolIA)".to_string(),
                body_text: format!(
                    "Bonjour,\n\nVotre compte ScolIA n'est plus rattaché à aucun établissement et n'a pas été utilisé \
depuis {MOIS_INACTIVITE} mois. Dans {PREAVIS_JOURS} jours au plus tôt, il sera anonymisé : vous ne pourrez plus vous \
connecter.\n\nPour le garder, connectez-vous à l'ENT comme d'habitude avant cette date.\n"
                ),
                attachments: vec![],
            };
            let envoye = matches!(
                tokio::time::timeout(std::time::Duration::from_secs(10), self.mailer.send(mail)).await,
                Ok(Ok(ref r)) if self.envoi_reussi(r)
            );
            if !envoye {
                tracing::warn!(user_id = %user, "avis de compte inactif non envoyé");
                continue;
            }
            sqlx::query("INSERT INTO ent_compte_inactivite (user_id, prevenu_le) VALUES ($1, $2) ON CONFLICT DO NOTHING")
                .bind(user)
                .bind(maintenant)
                .execute(self.pool())
                .await
                .map_err(db)?;
        }
        self.comptes_inactifs_etat(maintenant).await
    }

    /// Anonymise les comptes prévenus depuis le préavis et **toujours** inactifs (500 au plus par passage).
    pub async fn comptes_inactifs_anonymiser(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<ComptesInactifsDto, EntDbError> {
        self.comptes_inactifs_oublier(maintenant).await?;
        let cibles: Vec<Uuid> = sqlx::query_scalar(
            "SELECT user_id FROM ent_compte_inactivite
              WHERE anonymise_le IS NULL AND prevenu_le <= $1::timestamptz - make_interval(days => $2)
              ORDER BY user_id LIMIT $3",
        )
        .bind(maintenant)
        .bind(PREAVIS_JOURS)
        .bind(LOT)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        for user in cibles {
            self.compte_anonymiser(user, maintenant).await?;
        }
        self.comptes_inactifs_etat(maintenant).await
    }

    async fn compte_anonymiser(
        &self,
        user: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = self.pool().begin().await.map_err(db)?;
        // Relu sous verrou : un retour entre la liste et le geste l'emporte.
        let toujours: Option<Uuid> = sqlx::query_scalar(&format!(
            "SELECT u.id FROM ent_user u WHERE u.id = $2 AND {} FOR UPDATE OF u",
            inactif()
        ))
        .bind(maintenant)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if toujours.is_none() {
            return Ok(());
        }
        let etabs = effacer_compte(&mut tx, user).await?;
        sqlx::query("UPDATE ent_compte_inactivite SET anonymise_le = $2 WHERE user_id = $1")
            .bind(user)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        self.journaliser_effacement(&mut tx, NatureEffacement::Compte, user)
            .await?;
        tx.commit().await.map_err(db)?;
        self.journal_confirmer().await;
        self.compte_retirer_appareils(user, etabs).await
    }

    /// Après une restauration : refait l'anonymisation `numero` du journal, sans condition. Un compte que la base restaurée ne
    /// connaît pas n'a rien à effacer.
    pub(crate) async fn compte_rejouer(&self, numero: i64, user: Uuid) -> Result<(), EntDbError> {
        let mut tx = self.pool().begin().await.map_err(db)?;
        let etabs = effacer_compte(&mut tx, user).await?;
        sqlx::query(
            "INSERT INTO ent_compte_inactivite (user_id, prevenu_le, anonymise_le)
             SELECT id, now(), now() FROM ent_user WHERE id = $1
             ON CONFLICT (user_id) DO UPDATE SET anonymise_le = COALESCE(ent_compte_inactivite.anonymise_le, now())",
        )
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        noter_applique(&mut tx, numero, NatureEffacement::Compte, user).await?;
        // Avant de valider : un échec sur les appareils laisse l'événement à refaire.
        self.compte_retirer_appareils(user, etabs).await?;
        tx.commit().await.map_err(db)
    }

    async fn compte_retirer_appareils(
        &self,
        user: Uuid,
        etabs: Vec<Uuid>,
    ) -> Result<(), EntDbError> {
        for etab in etabs {
            let mut t = TenantTx::begin(self.pool(), etab).await?;
            for ordre in [
                "DELETE FROM ent_mob_appareil WHERE etablissement_id = $1 AND user_id = $2",
                "DELETE FROM ent_push_device WHERE etablissement_id = $1 AND user_id = $2",
            ] {
                sqlx::query(ordre)
                    .bind(etab)
                    .bind(user)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
            }
            t.commit().await?;
        }
        Ok(())
    }
}
