//! **Astreinte de l'internat** (socle 41, R-IT43, INT-251/252) : une alerte de nuit va au premier niveau de la chaîne ; sans
//! accusé dans les dix minutes, au niveau suivant ; au dernier, les responsables de l'internat sont prévenus que personne
//! n'a répondu. Une nuit sans chaîne d'au moins deux niveaux est signalée à l'ouverture.

use crate::finances::publier;
use crate::internat_nuit::{db, nuit_a_tx, refus};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::internat_pilotage::AstreinteAlerteDto;
use sqlx::PgConnection;
use uuid::Uuid;

/// Délai sans accusé avant de passer au niveau suivant.
const DELAI_ESCALADE_MINUTES: i64 = 10;
/// Une alerte plus ancienne n'est plus relancée.
const FENETRE_HEURES: i64 = 12;

async fn membre_de_la_chaine_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    nuit: NaiveDate,
    niveau: i16,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT a.user_id FROM ent_internat_astreinte a \
           JOIN ent_membership m ON m.etablissement_id = a.etablissement_id AND m.user_id = a.user_id \
          WHERE a.etablissement_id = $1 AND a.retire_le IS NULL AND a.du <= $2 AND a.au >= $2 AND a.niveau = $3 LIMIT 1",
    )
    .bind(etab)
    .bind(nuit)
    .bind(niveau)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

async fn avertir_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    source: Uuid,
    nature: &'static str,
    titre: &'static str,
    corps: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    notifier_personne(
        &mut *conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: nature,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "evenement",
            source_id: source,
            cle_dedup: format!("astreinte:{source}:{nature}:{user}"),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["push", "email"],
        },
        source,
        maintenant,
    )
    .await?;
    Ok(())
}

/// Envoie l'alerte au niveau donné (une seule ligne par source et par niveau). `false` : niveau sans personne.
async fn envoyer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    source: Uuid,
    genre: &str,
    nuit: NaiveDate,
    niveau: i16,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let Some(user) = membre_de_la_chaine_tx(conn, etab, nuit, niveau).await? else {
        return Ok(false);
    };
    let n = sqlx::query(
        "INSERT INTO ent_internat_astreinte_alerte (id, etablissement_id, source_id, genre, nuit, niveau, user_id, envoyee_le) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) ON CONFLICT (etablissement_id, source_id, niveau) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(source)
    .bind(genre)
    .bind(nuit)
    .bind(niveau)
    .bind(user)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected();
    if n > 0 {
        let nature = match niveau {
            1 => "internat_astreinte_1",
            2 => "internat_astreinte_2",
            _ => "internat_astreinte_3",
        };
        avertir_tx(
            conn,
            etab,
            user,
            source,
            nature,
            "Astreinte internat : accusez réception",
            "Une alerte de l'internat vous est adressée en astreinte. Ouvrez-la et accusez réception : sans accusé sous 10 minutes, la personne suivante est prévenue.",
            maintenant,
        )
        .await?;
    }
    Ok(true)
}

/// Première alerte d'une source (appelée par le consommateur des suites). Sans chaîne, rien : les responsables sont déjà
/// prévenus, et la nuit sans astreinte est signalée par [`PgEnt::astreinte_manquante_a`].
pub(crate) async fn declencher_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    source: Uuid,
    genre: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let nuit = nuit_a_tx(conn, etab, maintenant).await?;
    envoyer_tx(conn, etab, source, genre, nuit, 1, maintenant).await?;
    Ok(())
}

impl PgEnt {
    /// Tâche (chaque minute) : fait suivre les alertes restées sans accusé. Renvoie le nombre d'envois.
    pub async fn astreinte_relancer_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Dernier niveau envoyé par source, sans aucun accusé.
        let l: Vec<(Uuid, String, NaiveDate, i16, DateTime<Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (source_id) source_id, genre, nuit, niveau, envoyee_le FROM ent_internat_astreinte_alerte x \
              WHERE etablissement_id = $1 AND envoyee_le > $2 \
                AND NOT EXISTS (SELECT 1 FROM ent_internat_astreinte_alerte y WHERE y.etablissement_id = x.etablissement_id \
                                 AND y.source_id = x.source_id AND y.accusee_le IS NOT NULL) \
              ORDER BY source_id, niveau DESC",
        )
        .bind(etab)
        .bind(maintenant - Duration::hours(FENETRE_HEURES))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut envois = 0;
        for (source, genre, nuit, niveau, envoyee) in l {
            if maintenant - envoyee < Duration::minutes(DELAI_ESCALADE_MINUTES) {
                continue;
            }
            let suivant = if niveau < 3 {
                envoyer_tx(&mut tx, etab, source, &genre, nuit, niveau + 1, maintenant).await?
            } else {
                false
            };
            if suivant {
                envois += 1;
                continue;
            }
            // Fin de chaîne : les responsables, une fois.
            let roles: Vec<String> =
                crate::voyages_reactions::roles_avec_action(Action::InternatGerer)
                    .into_iter()
                    .map(String::from)
                    .collect();
            let responsables: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = ANY($2) AND etat = 'ouvert'",
            )
            .bind(etab)
            .bind(&roles)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for u in responsables {
                avertir_tx(
                    &mut tx,
                    etab,
                    u,
                    source,
                    "internat_astreinte_sans_reponse",
                    "Astreinte internat sans réponse",
                    "Aucune personne de la chaîne d'astreinte n'a accusé réception d'une alerte de l'internat : intervenez.",
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(envois)
    }

    /// INT-252 (tâche) : à l'ouverture de la nuit (heure de l'appel d'arrivée, à défaut 17 h), des internes sont attendus
    /// et la chaîne n'a pas deux niveaux : signalé une fois par nuit.
    pub async fn astreinte_manquante_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nuit = nuit_a_tx(&mut tx, etab, maintenant).await?;
        let ouverture: DateTime<Utc> = sqlx::query_scalar(
            "SELECT ($2::date + COALESCE((SELECT heure_prevue FROM ent_internat_type_appel_actif \
                       WHERE etablissement_id = $1 AND type = 'arrivee' AND actif), TIME '17:00')) AT TIME ZONE ent_internat_fuseau($1)",
        )
        .bind(etab)
        .bind(nuit)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if maintenant < ouverture {
            return Ok(false);
        }
        let attendus: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_internat_attendu_calcule($1, $2) WHERE statut <> 'retire' AND statut <> 'non_attendu')",
        )
        .bind(etab)
        .bind(nuit)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !attendus {
            return Ok(false);
        }
        let niveaux: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT niveau) FROM ent_internat_astreinte WHERE etablissement_id = $1 AND retire_le IS NULL AND du <= $2 AND au >= $2",
        )
        .bind(etab)
        .bind(nuit)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if niveaux >= 2 {
            return Ok(false);
        }
        let id: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO ent_internat_astreinte_manquante (id, etablissement_id, nuit, emis_le) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id, nuit) DO NOTHING RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(nuit)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(id) = id else { return Ok(false) };
        publier(
            &mut tx,
            etab,
            types::INTERNAT_ASTREINTE_MANQUANTE,
            AggregateKind::Internat,
            id,
            None,
            serde_json::json!({ "nuit": nuit.to_string() }),
            None,
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(true)
    }

    /// INT-251 : accusé de réception par un membre de la chaîne destinataire ou un responsable de l'internat ; il arrête la
    /// bascule. Sans effet si déjà accusée.
    pub async fn astreinte_accuser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let responsable = self
            .fin_exiger(etab, actor, role, Action::InternatGerer)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (existe, destinataire): (bool, bool) = sqlx::query_as(
            "SELECT count(*) > 0, COALESCE(bool_or(user_id = $3), false) FROM ent_internat_astreinte_alerte \
              WHERE etablissement_id = $1 AND source_id = $2",
        )
        .bind(etab)
        .bind(source)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(DomainError::NotFound.into());
        }
        if !destinataire && !responsable {
            return Err(refus(
                "seule une personne d'astreinte destinataire, ou un responsable, accuse réception",
            ));
        }
        sqlx::query(
            "UPDATE ent_internat_astreinte_alerte SET accusee_le = $3, accusee_par_user_id = $4 \
              WHERE etablissement_id = $1 AND source_id = $2 AND accusee_le IS NULL",
        )
        .bind(etab)
        .bind(source)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les alertes d'astreinte des 24 dernières heures : les miennes, ou toutes pour un responsable de l'internat.
    pub async fn astreinte_alertes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AstreinteAlerteDto>, EntDbError> {
        let responsable = self
            .fin_exiger(etab, actor, role, Action::InternatLire)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, i16, Uuid, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT source_id, genre, nuit, niveau, user_id, envoyee_le, accusee_le FROM ent_internat_astreinte_alerte x \
              WHERE etablissement_id = $1 AND envoyee_le > $2 \
                AND ($3 OR EXISTS (SELECT 1 FROM ent_internat_astreinte_alerte y WHERE y.etablissement_id = x.etablissement_id \
                                    AND y.source_id = x.source_id AND y.user_id = $4)) \
              ORDER BY envoyee_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(maintenant - Duration::hours(24))
        .bind(responsable)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(source_id, genre, nuit, niveau, user_id, envoyee_le, accusee_le)| {
                    AstreinteAlerteDto {
                        source_id,
                        genre,
                        nuit,
                        niveau,
                        user_id,
                        envoyee_le,
                        accusee_le,
                        moi: user_id == actor,
                    }
                },
            )
            .collect())
    }
}
