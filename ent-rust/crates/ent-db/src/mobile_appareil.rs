//! Appareils mobiles liés à un compte (socle 11, lot MB4b, `docs/socles/11_MB4B_LIVRAISON.md`).
//!
//! Un appareil = une clé publique P-256 enrôlée par une personne depuis une session (preuve de possession : la
//! requête d'enrôlement est signée par la clé, voir `ent-api::mobile_signature`). Révoquer un appareil révoque aussi
//! la session qui l'a enrôlé, dans la même transaction (§8.4). La ligne n'est jamais effacée : motif et date restent.
//! L'horloge est un **paramètre** (`maintenant`).

use crate::tenant_tx::TenantTx;
use crate::PgEnt;
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Appareils actifs au plus par personne et par établissement.
pub const APPAREILS_ACTIFS_MAX: i64 = 10;

/// Audit 2026-12-22, PA-01 : un premier enrôlement n'est accepté que dans ce délai après l'ouverture d'une session par passkey.
pub const ENROLEMENT_APRES_PASSKEY_MIN: i64 = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppareilMobile {
    pub id: Uuid,
    pub nom: String,
    pub plateforme: String,
    pub cree_le: DateTime<Utc>,
    pub derniere_vue_le: DateTime<Utc>,
    pub revoque_le: Option<DateTime<Utc>>,
    pub revoque_motif: Option<String>,
    /// Appareil enrôlé par la session de l'appelant.
    pub courant: bool,
}

#[derive(Debug)]
pub enum ErreurAppareil {
    /// Clé déjà active (pour quelqu'un d'autre, ou pour cette personne sur un autre appareil).
    CleDejaUtilisee,
    /// Trop d'appareils actifs pour cette personne.
    TropDAppareils,
    /// PA-01 : remplacement de la clé liée à la session, ou nouvelle clé sans passkey récente.
    PreuveInsuffisante,
    Db(sqlx::Error),
}

impl From<sqlx::Error> for ErreurAppareil {
    fn from(e: sqlx::Error) -> Self {
        ErreurAppareil::Db(e)
    }
}

type Ligne = (
    Uuid,
    String,
    String,
    DateTime<Utc>,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<Uuid>,
);

fn depuis_ligne(l: Ligne, session: Uuid) -> AppareilMobile {
    AppareilMobile {
        id: l.0,
        nom: l.1,
        plateforme: l.2,
        cree_le: l.3,
        derniere_vue_le: l.4,
        revoque_le: l.5,
        revoque_motif: l.6,
        courant: l.7 == Some(session),
    }
}

impl PgEnt {
    /// Enrôle un appareil pour la session (une session = un appareil). La preuve de possession de `cle_publique` est
    /// vérifiée par l'appelant.
    ///
    /// `strict` (production, audit PA-01) : un jeton volé ne doit pas suffire à lier la clé du voleur. La clé déjà liée à
    /// la session ne se remplace pas, et une clé **nouvelle** n'est acceptée que dans les
    /// [`ENROLEMENT_APRES_PASSKEY_MIN`] minutes suivant l'ouverture d'une session `passkey`. Hors `strict` (labo, démo),
    /// l'appareil de la session est remplacé (motif « remplace »).
    #[allow(clippy::too_many_arguments)]
    pub async fn mob_appareil_enroler(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        session_id: Uuid,
        nom: &str,
        plateforme: &str,
        cle_publique: &str,
        maintenant: DateTime<Utc>,
        strict: bool,
    ) -> Result<AppareilMobile, ErreurAppareil> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        if strict {
            // Verrou de la session : deux enrôlements concurrents ne passent pas tous deux le contrôle.
            let session: Option<(String, DateTime<Utc>)> = sqlx::query_as(
                "SELECT assurance, created_at FROM ent_session
                  WHERE id = $1 AND user_id = $2 AND etablissement_id = $3 AND revoked_at IS NULL
                    FOR UPDATE",
            )
            .bind(session_id)
            .bind(user_id)
            .bind(etablissement_id)
            .fetch_optional(&mut *tx)
            .await?;
            let liee: Option<(String,)> = sqlx::query_as(
                "SELECT cle_publique FROM ent_mob_appareil
                  WHERE etablissement_id = $1 AND session_id = $2 AND revoque_le IS NULL",
            )
            .bind(etablissement_id)
            .bind(session_id)
            .fetch_optional(&mut *tx)
            .await?;
            // Clé déjà connue de la personne : la signature prouve qu'elle détient l'appareil.
            let (connue,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_mob_appareil
                  WHERE etablissement_id = $1 AND user_id = $2 AND cle_publique = $3 AND revoque_le IS NULL)",
            )
            .bind(etablissement_id)
            .bind(user_id)
            .bind(cle_publique)
            .fetch_one(&mut *tx)
            .await?;
            let remplacement = liee.as_ref().is_some_and(|(c,)| c != cle_publique);
            let passkey_recente = session.as_ref().is_some_and(|(assurance, ouverte)| {
                assurance == "passkey"
                    && maintenant - *ouverte
                        <= chrono::Duration::minutes(ENROLEMENT_APRES_PASSKEY_MIN)
            });
            if remplacement || !(connue || passkey_recente) {
                tx.rollback().await?;
                return Err(ErreurAppareil::PreuveInsuffisante);
            }
        }
        // La même clé n'est pas « remplacée » : elle est rattachée plus bas.
        sqlx::query(
            "UPDATE ent_mob_appareil SET revoque_le = $4, revoque_motif = 'remplace'
              WHERE etablissement_id = $1 AND user_id = $2 AND session_id = $3 AND revoque_le IS NULL
                AND cle_publique <> $5",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .bind(session_id)
        .bind(maintenant)
        .bind(cle_publique)
        .execute(&mut *tx)
        .await?;
        // MB4c : le même appareil (même clé) de la **même personne** se reconnecte avec une nouvelle session : la clé est
        // rattachée à la nouvelle session (une clé = un appareil ; l'ancienne session perd son lien). Une clé active d'une
        // autre personne reste refusée.
        let rattache: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
            "UPDATE ent_mob_appareil SET session_id = $3, nom = $5, derniere_vue_le = $6
              WHERE etablissement_id = $1 AND user_id = $2 AND cle_publique = $4 AND revoque_le IS NULL
          RETURNING id, cree_le",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .bind(session_id)
        .bind(cle_publique)
        .bind(nom)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((id, cree_le)) = rattache {
            tx.commit().await?;
            return Ok(AppareilMobile {
                id,
                nom: nom.to_string(),
                plateforme: plateforme.to_string(),
                cree_le,
                derniere_vue_le: maintenant,
                revoque_le: None,
                revoque_motif: None,
                courant: true,
            });
        }
        let (actifs,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_mob_appareil
              WHERE etablissement_id = $1 AND user_id = $2 AND revoque_le IS NULL",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
        if actifs >= APPAREILS_ACTIFS_MAX {
            tx.rollback().await?;
            return Err(ErreurAppareil::TropDAppareils);
        }
        let id = Uuid::new_v4();
        let inseree = sqlx::query(
            "INSERT INTO ent_mob_appareil
                 (id, etablissement_id, user_id, session_id, nom, plateforme, cle_publique, cree_le, derniere_vue_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)
             ON CONFLICT (etablissement_id, cle_publique) WHERE revoque_le IS NULL DO NOTHING",
        )
        .bind(id)
        .bind(etablissement_id)
        .bind(user_id)
        .bind(session_id)
        .bind(nom)
        .bind(plateforme)
        .bind(cle_publique)
        .bind(maintenant)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if inseree == 0 {
            tx.rollback().await?;
            return Err(ErreurAppareil::CleDejaUtilisee);
        }
        tx.commit().await?;
        Ok(AppareilMobile {
            id,
            nom: nom.to_string(),
            plateforme: plateforme.to_string(),
            cree_le: maintenant,
            derniere_vue_le: maintenant,
            revoque_le: None,
            revoque_motif: None,
            courant: true,
        })
    }

    /// Appareils de la personne (actifs d'abord, puis révoqués les plus récents ; 50 au plus).
    pub async fn mob_appareils_de(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        session_id: Uuid,
    ) -> Result<Vec<AppareilMobile>, sqlx::Error> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT id, nom, plateforme, cree_le, derniere_vue_le, revoque_le, revoque_motif, session_id
               FROM ent_mob_appareil
              WHERE etablissement_id = $1 AND user_id = $2
              ORDER BY (revoque_le IS NOT NULL), cree_le DESC
              LIMIT 50",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(lignes
            .into_iter()
            .map(|l| depuis_ligne(l, session_id))
            .collect())
    }

    /// Clé publique de l'appareil actif enrôlé par cette session (pour vérifier une signature), s'il y en a un.
    pub async fn mob_cle_de_session(
        &self,
        etablissement_id: Uuid,
        session_id: Uuid,
    ) -> Result<Option<String>, sqlx::Error> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let cle: Option<(String,)> = sqlx::query_as(
            "SELECT cle_publique FROM ent_mob_appareil
              WHERE etablissement_id = $1 AND session_id = $2 AND revoque_le IS NULL",
        )
        .bind(etablissement_id)
        .bind(session_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(cle.map(|c| c.0))
    }

    /// Révoque un appareil **de la personne** (motif « personne » ou « perdu ») et la session qui l'a enrôlé, en une
    /// transaction. `false` : appareil inconnu, d'une autre personne ou déjà révoqué (aucune différence visible).
    pub async fn mob_appareil_revoquer(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        appareil_id: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, sqlx::Error> {
        debug_assert!(matches!(motif, "personne" | "perdu"));
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let revoque: Option<(Option<Uuid>,)> = sqlx::query_as(
            "UPDATE ent_mob_appareil SET revoque_le = $4, revoque_motif = $5
              WHERE id = $1 AND etablissement_id = $2 AND user_id = $3 AND revoque_le IS NULL
              RETURNING session_id",
        )
        .bind(appareil_id)
        .bind(etablissement_id)
        .bind(user_id)
        .bind(maintenant)
        .bind(motif)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((session,)) = revoque else {
            tx.rollback().await?;
            return Ok(false);
        };
        if let Some(s) = session {
            sqlx::query(
                "UPDATE ent_session SET revoked_at = $2 WHERE id = $1 AND user_id = $3 AND revoked_at IS NULL",
            )
            .bind(s)
            .bind(maintenant)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(true)
    }
}
