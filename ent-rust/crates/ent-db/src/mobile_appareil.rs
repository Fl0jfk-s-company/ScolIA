//! Appareils mobiles liés à un compte (socle 11, lot MB4b, `docs/socles/11_MB4B_LIVRAISON.md`).
//!
//! Un appareil = une clé publique P-256 enrôlée par une personne depuis une session (preuve de possession : la
//! requête d'enrôlement est signée par la clé, voir `ent-api::mobile_signature`). Révoquer un appareil révoque aussi
//! la session qui l'a enrôlé, dans la même transaction (§8.4). La ligne n'est jamais effacée : motif et date restent.
//! L'horloge est un **paramètre** (`maintenant`).

use crate::tenant_tx::TenantTx;
use crate::PgEnt;
use chrono::{DateTime, Utc};
use sqlx::Row;
use uuid::Uuid;

/// Appareils actifs au plus par personne et par établissement.
pub const APPAREILS_ACTIFS_MAX: i64 = 10;
/// La clé ne s'inscrit avec la durée longue que dans les 15 minutes qui suivent la passkey (preuve récente).
pub const FRAICHEUR_PASSKEY_S: i64 = 900;
/// Une session liée sans requête signée lit encore pendant 15 minutes après la dernière signée (R-MO5).
pub const LECTURE_SANS_SIGNATURE_S: i64 = 900;
/// Écriture de la dernière signature amortie : au plus une par minute et par session.
const AMORTISSEMENT_SIGNATURE_S: i64 = 60;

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

/// Session à lier à l'appareil qui vient d'être inscrit ou rattaché.
struct Lien {
    etablissement_id: Uuid,
    user_id: Uuid,
    session_id: Uuid,
    verrou_configure: bool,
    maintenant: DateTime<Utc>,
}

/// MB4c : une session **mobile** est liée à l'appareil (dès lors, ses requêtes sont signées). La durée longue (R-MO3,
/// R-MO9) n'est accordée qu'à une session ouverte par passkey depuis moins de [`FRAICHEUR_PASSKEY_S`], sur un téléphone
/// verrouillé ; sinon la session garde la durée du web.
async fn lier_session(
    tx: &mut TenantTx<'_>,
    l: &Lien,
    appareil_id: Uuid,
) -> Result<(), sqlx::Error> {
    let duree_longue: bool = l.verrou_configure
        && sqlx::query_scalar::<_, bool>(
            "SELECT assurance = 'passkey' AND created_at >= $4 - make_interval(secs => $5)
               FROM ent_session
              WHERE id = $1 AND etablissement_id = $2 AND user_id = $3 AND client = 'mobile' AND revoked_at IS NULL",
        )
        .bind(l.session_id)
        .bind(l.etablissement_id)
        .bind(l.user_id)
        .bind(l.maintenant)
        .bind(FRAICHEUR_PASSKEY_S as f64)
        .fetch_optional(&mut **tx)
        .await?
        .unwrap_or(false);
    sqlx::query(
        "UPDATE ent_session
            SET appareil_id = $4,
                derniere_signature_le = $5,
                derniere_signature_t = NULL,
                expires_at = CASE WHEN $6 THEN LEAST(created_at + make_interval(days => $7), $5 + make_interval(days => $8))
                                  ELSE expires_at END,
                inactivite_max_secs = CASE WHEN $6 THEN NULL ELSE inactivite_max_secs END
          WHERE id = $1 AND etablissement_id = $2 AND user_id = $3 AND client = 'mobile' AND revoked_at IS NULL",
    )
    .bind(l.session_id)
    .bind(l.etablissement_id)
    .bind(l.user_id)
    .bind(appareil_id)
    .bind(l.maintenant)
    .bind(duree_longue)
    .bind(crate::auth_repo::session_mobile_max_jours() as i32)
    .bind(crate::auth_repo::session_mobile_jours() as i32)
    .execute(&mut **tx)
    .await?;
    Ok(())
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
    /// MB4c : la session liée à l'appareil est-elle active (`ENT_MOBILE_SESSION_LIEE=1`) ?
    pub fn mob_session_liee(&self) -> bool {
        self.auth.session_liee()
    }

    /// Fixe ce réglage sans passer par l'environnement (tests).
    pub fn mob_avec_session_liee(mut self, actif: bool) -> Self {
        self.auth.exiger_session_liee(actif);
        self
    }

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
        verrou_configure: bool,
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
        let lien = Lien {
            etablissement_id,
            user_id,
            session_id,
            verrou_configure,
            maintenant,
        };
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
            if self.auth.session_liee() {
                lier_session(&mut tx, &lien, id).await?;
            }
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
        if self.auth.session_liee() {
            lier_session(&mut tx, &lien, id).await?;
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

/// Appareil actif vu par la couche de signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppareilActif {
    pub user_id: Uuid,
    pub cle_publique: String,
    /// Clé des requêtes courantes (sans présence), absente tant que l'appli n'en a pas déposé.
    pub cle_courante: Option<String>,
}

impl PgEnt {
    /// MB4 : dépose la clé courante d'un appareil qui vient d'être enrôlé par son titulaire.
    pub async fn mob_definir_cle_courante(
        &self,
        etablissement_id: Uuid,
        appareil_id: Uuid,
        cle_courante: &str,
    ) -> Result<(), sqlx::Error> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        sqlx::query(
            "UPDATE ent_mob_appareil SET cle_courante = $3
              WHERE id = $1 AND etablissement_id = $2 AND revoque_le IS NULL",
        )
        .bind(appareil_id)
        .bind(etablissement_id)
        .bind(cle_courante)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// Clé et titulaire d'un appareil **non révoqué** (`None` : inconnu ou révoqué).
    pub async fn mob_appareil_actif(
        &self,
        etablissement_id: Uuid,
        appareil_id: Uuid,
    ) -> Result<Option<AppareilActif>, sqlx::Error> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let r: Option<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT user_id, cle_publique, cle_courante FROM ent_mob_appareil
              WHERE id = $1 AND etablissement_id = $2 AND revoque_le IS NULL",
        )
        .bind(appareil_id)
        .bind(etablissement_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(
            r.map(|(user_id, cle_publique, cle_courante)| AppareilActif {
                user_id,
                cle_publique,
                cle_courante,
            }),
        )
    }

    /// Note une requête signée valide : fenêtre de lecture de la session et dernière vue de l'appareil. Écriture
    /// amortie et **strictement croissante** sur l'instant signé : une signature rejouée (même instant ou plus
    /// ancien) n'ouvre pas de nouvelle fenêtre de lecture.
    pub async fn mob_noter_signature(
        &self,
        etablissement_id: Uuid,
        session_id: Uuid,
        appareil_id: Uuid,
        instant_signe: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<(), sqlx::Error> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let res = sqlx::query(
            "UPDATE ent_session SET derniere_signature_le = $4, derniere_signature_t = $5
              WHERE id = $1 AND appareil_id = $2 AND etablissement_id = $3 AND revoked_at IS NULL
                AND (derniere_signature_le IS NULL
                     OR derniere_signature_le < $4 - make_interval(secs => $6))
                AND (derniere_signature_t IS NULL OR derniere_signature_t < $5)",
        )
        .bind(session_id)
        .bind(appareil_id)
        .bind(etablissement_id)
        .bind(maintenant)
        .bind(instant_signe)
        .bind(AMORTISSEMENT_SIGNATURE_S as f64)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() > 0 {
            sqlx::query(
                "UPDATE ent_mob_appareil SET derniere_vue_le = $3
                  WHERE id = $1 AND etablissement_id = $2 AND revoque_le IS NULL",
            )
            .bind(appareil_id)
            .bind(etablissement_id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Politique mobile de l'établissement (valeurs par défaut sans ligne).
    pub async fn mob_politique(
        &self,
        etablissement_id: Uuid,
    ) -> Result<PolitiqueMobile, sqlx::Error> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let r = sqlx::query(
            r#"SELECT verrouillage_min, apercus_defaut, postes_partages, refuser_appareil_modifie_c2,
                      pause_eleves, presence_grace_familles_s, presence_grace_personnels_s
                 FROM ent_mob_politique WHERE etablissement_id = $1"#,
        )
        .bind(etablissement_id)
        .fetch_optional(&mut *tx)
        .await
        ?;
        tx.commit().await?;
        Ok(match r {
            None => PolitiqueMobile::default(),
            Some(r) => PolitiqueMobile {
                verrouillage_min: r.get::<i16, _>("verrouillage_min"),
                apercus_defaut: r.get("apercus_defaut"),
                postes_partages: r.get("postes_partages"),
                refuser_appareil_modifie_c2: r.get("refuser_appareil_modifie_c2"),
                pause_eleves: r.get("pause_eleves"),
                presence_grace_familles_s: r.get::<i16, _>("presence_grace_familles_s"),
                presence_grace_personnels_s: r.get::<i16, _>("presence_grace_personnels_s"),
            },
        })
    }

    /// Remplace la politique de l'établissement (bornes contrôlées par la base).
    pub async fn mob_definir_politique(
        &self,
        etablissement_id: Uuid,
        par: Uuid,
        p: &PolitiqueMobile,
    ) -> Result<(), sqlx::Error> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        sqlx::query(
            r#"INSERT INTO ent_mob_politique (
                   etablissement_id, verrouillage_min, apercus_defaut, postes_partages,
                   refuser_appareil_modifie_c2, pause_eleves, presence_grace_familles_s,
                   presence_grace_personnels_s, modifie_par, modifie_le)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, now())
               ON CONFLICT (etablissement_id) DO UPDATE SET
                   verrouillage_min = EXCLUDED.verrouillage_min, apercus_defaut = EXCLUDED.apercus_defaut,
                   postes_partages = EXCLUDED.postes_partages,
                   refuser_appareil_modifie_c2 = EXCLUDED.refuser_appareil_modifie_c2,
                   pause_eleves = EXCLUDED.pause_eleves,
                   presence_grace_familles_s = EXCLUDED.presence_grace_familles_s,
                   presence_grace_personnels_s = EXCLUDED.presence_grace_personnels_s,
                   modifie_par = EXCLUDED.modifie_par, modifie_le = now()"#,
        )
        .bind(etablissement_id)
        .bind(p.verrouillage_min)
        .bind(&p.apercus_defaut)
        .bind(p.postes_partages)
        .bind(p.refuser_appareil_modifie_c2)
        .bind(&p.pause_eleves)
        .bind(p.presence_grace_familles_s)
        .bind(p.presence_grace_personnels_s)
        .bind(par)
        .execute(&mut *tx)
        .await
        ?;
        tx.commit().await?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolitiqueMobile {
    pub verrouillage_min: i16,
    pub apercus_defaut: String,
    pub postes_partages: bool,
    pub refuser_appareil_modifie_c2: bool,
    pub pause_eleves: String,
    pub presence_grace_familles_s: i16,
    pub presence_grace_personnels_s: i16,
}

impl Default for PolitiqueMobile {
    fn default() -> Self {
        Self {
            verrouillage_min: 5,
            apercus_defaut: "deverrouille".into(),
            postes_partages: true,
            refuser_appareil_modifie_c2: true,
            pause_eleves: "fin_des_cours".into(),
            presence_grace_familles_s: 0,
            presence_grace_personnels_s: 60,
        }
    }
}

impl crate::service::PgEnt {
    /// MB12 : la session courante sert sur un appareil partagé. Elle ne peut que **raccourcir** : fermeture après
    /// inactivité (15 minutes, réglage de la politique mobile) et au plus tard au bout de 12 heures.
    pub async fn limiter_session_partagee(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        session_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etablissement_id).await?;
        sqlx::query(
            r#"UPDATE ent_session s
                  SET inactivite_max_secs = LEAST(COALESCE(s.inactivite_max_secs, p.secs), p.secs),
                      expires_at = LEAST(s.expires_at, now() + interval '12 hours')
                 FROM (SELECT COALESCE((SELECT poste_partage_min FROM ent_mob_politique
                                         WHERE etablissement_id = $3), 15)::int * 60 AS secs) p
                WHERE s.id = $1 AND s.user_id = $2 AND s.etablissement_id = $3 AND s.revoked_at IS NULL"#,
        )
        .bind(session_id)
        .bind(user_id)
        .bind(etablissement_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }
}
