//! Messagerie, lot M8 (`docs/socles/16_MESSAGERIE.md` §10, MSG-128, MSG-129) : charte courte avec acceptation tracée,
//! et écriture **discrète** d'un élève à un service (« je veux parler à quelqu'un »).
//!
//! * La charte ne bloque pas l'écriture : elle s'affiche tant qu'elle n'est pas acceptée ; une nouvelle version la
//!   redemande. Sans version publiée, le texte fourni ci-dessous vaut version 0.
//! * Le message discret est un fil ordinaire vers une boîte (mêmes droits, même matrice), privé à l'élève et aux membres
//!   de la boîte : aucun responsable ne le lit ni n'en est prévenu, l'événement ne porte ni sujet ni élève.

use domain_eleve::DomainError;
use ent_auth::Role;
use serde::Serialize;
use uuid::Uuid;

use crate::msg_m3::{BoiteAccueil, OuvertureBoite};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Texte fourni (lisible par un élève), tant que l'établissement n'a pas publié le sien.
pub const CHARTE_PAR_DEFAUT: &str = "La messagerie sert aux échanges de l'établissement. Écris poliment et seulement ce qui \
est utile. Les messages restent conservés. En cas de besoin, la direction peut consulter un échange entre un adulte et un \
élève mineur ; l'infirmerie, le psychologue et l'assistant social gardent leur secret professionnel. La messagerie n'est pas \
un service d'urgence : en cas de danger, appelle le 17, le 112 ou le 119.";

/// Services auxquels un élève peut se confier.
pub const BOITES_DISCRETES: &[&str] = &[
    "vie_scolaire",
    "infirmerie",
    "psychologue",
    "assistante_sociale",
];
pub const SUJET_DISCRET: &str = "Je voudrais parler à quelqu'un";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Charte {
    pub version: i32,
    pub texte: String,
    pub acceptee: bool,
}

fn refus() -> EntDbError {
    EntDbError::Forbidden
}

impl PgEnt {
    /// La charte en vigueur et l'état d'acceptation du compte.
    pub async fn charte_messagerie_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Charte, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let publiee: Option<(i32, String)> = sqlx::query_as(
            "SELECT version, texte FROM ent_msg_charte WHERE etablissement_id = $1 ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await?;
        let (version, texte) = publiee.unwrap_or((0, CHARTE_PAR_DEFAUT.to_string()));
        let (acceptee,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_msg_charte_acceptation
                             WHERE etablissement_id = $1 AND user_id = $2 AND version = $3)",
        )
        .bind(etab)
        .bind(user)
        .bind(version)
        .fetch_one(&mut *tx)
        .await?;
        Ok(Charte {
            version,
            texte,
            acceptee,
        })
    }

    /// Accepte la version **en vigueur** (une version dépassée est refusée : on a lu autre chose). Rejouable.
    pub async fn accepter_charte_messagerie_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        version: i32,
    ) -> Result<(), EntDbError> {
        if self.charte_messagerie_for_actor(etab, user).await?.version != version {
            return Err(refus());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_msg_charte_acceptation (etablissement_id, user_id, version) VALUES ($1,$2,$3)
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(user)
        .bind(version)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// La direction publie une nouvelle version : chacun devra l'accepter de nouveau.
    pub async fn publier_charte_messagerie_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        texte: &str,
    ) -> Result<i32, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 6000 {
            return Err(DomainError::MessageTropLong.into());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (version,): (i32,) = sqlx::query_as(
            "INSERT INTO ent_msg_charte (etablissement_id, version, texte, publiee_par_user_id)
             SELECT $1, coalesce(max(version), 0) + 1, $2, $3 FROM ent_msg_charte WHERE etablissement_id = $1
             RETURNING version",
        )
        .bind(etab)
        .bind(texte)
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(version)
    }

    async fn eleve_du_compte_discret(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Uuid, EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(refus());
        }
        let r: Option<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        r.map(|r| r.0).ok_or_else(refus)
    }

    /// Les services auxquels cet élève peut se confier (ceux que la matrice lui ouvre).
    pub async fn boites_discretes_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<BoiteAccueil>, EntDbError> {
        let eleve = self.eleve_du_compte_discret(etab, user, role).await?;
        let mut codes: Vec<Uuid> = Vec::new();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rangs: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_msg_boite WHERE etablissement_id = $1 AND actif AND code = ANY($2)",
        )
        .bind(etab)
        .bind(
            BOITES_DISCRETES
                .iter()
                .map(|c| c.to_string())
                .collect::<Vec<_>>(),
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        codes.extend(rangs.into_iter().map(|r| r.0));
        let mut ouvertes = self
            .boites_ecrivables_for_actor(etab, user, role, eleve)
            .await?;
        ouvertes.retain(|b| codes.contains(&b.boite_id));
        Ok(ouvertes)
    }

    /// MSG-128 : l'élève écrit discrètement à l'un de ces services.
    pub async fn ecrire_discretement_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        boite: Uuid,
        corps: &str,
    ) -> Result<OuvertureBoite, EntDbError> {
        let eleve = self.eleve_du_compte_discret(etab, user, role).await?;
        if !self
            .boites_discretes_for_actor(etab, user, role)
            .await?
            .iter()
            .any(|b| b.boite_id == boite)
        {
            return Err(refus());
        }
        self.ouvrir_fil_boite_b(
            etab,
            user,
            role,
            boite,
            eleve,
            SUJET_DISCRET,
            corps,
            chrono::Utc::now(),
            true,
        )
        .await
    }
}
