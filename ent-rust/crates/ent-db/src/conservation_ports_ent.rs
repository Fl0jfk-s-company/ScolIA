//! **Implémentation réelle des ports de sortie d'élève** (socle 27, palier G11 ; RGP-171 à RGP-174).
//!
//! * Compte (socle 2) : le lien `ent_eleve_compte` est **mis de côté** dans `eleve_compte_suspendu`, pas détruit, et
//!   l'adhésion du compte à l'établissement se ferme avec ses sessions et ses appareils : sans cela, l'élève sorti garderait un
//!   accès ouvert. Le retour rétablit le lien et ne rouvre que l'adhésion fermée ici. Les deux sens sont idempotents.
//! * Famille (socle 4) : `eleve_acces_famille_ferme`, lu par les vues des droits des parents. Les liens, l'adhésion du parent,
//!   ses factures et ses autres enfants ne bougent pas.
//! * Diffusions (socles 8, 16, 17) : un drapeau daté `eleve_diffusion_coupee`, lu par `ent_diffusion_coupee` et par la garde
//!   de la base sur les notifications ; rien n'est supprimé, la réintégration retire le drapeau.
//! * Avis (socle 8) : un avis dans l'ENT, par e-mail et par notification, à la famille et à l'élève.

use crate::conservation_sortie::{DatesFermeture, PortFuture, PortsSortie};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::service::EntDbError;
use crate::tenant_tx::TenantTx;
use chrono::{NaiveDate, Utc};
use ent_events::{types, AggregateKind, MetierEventDraft};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Nature des avis de sortie : jamais arrêtée par la coupure des diffusions (`ent_diffusion_coupee`).
pub const KIND_SORTIE: &str = "sortie_acces";

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

pub struct PortsSortieEnt {
    pool: PgPool,
}

impl PortsSortieEnt {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// Vrai si les diffusions futures vers cet élève sont coupées.
pub async fn diffusions_coupees(
    pool: &PgPool,
    etab: Uuid,
    eleve: Uuid,
) -> Result<bool, sqlx::Error> {
    let mut tx = TenantTx::begin(pool, etab).await?;
    let r: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM eleve_diffusion_coupee WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(r.is_some())
}

/// Un avis de cette nature à ce destinataire est-il arrêté par la sortie de l'élève ? `compte` à `None` : adresse d'un proche.
pub(crate) async fn diffusion_coupee(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    kind: &str,
    compte: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT ent_diffusion_coupee($1, $2, $3, $4)")
        .bind(etab)
        .bind(eleve)
        .bind(kind)
        .bind(compte)
        .fetch_one(&mut *c)
        .await
}

async fn couper_diffusions_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO eleve_diffusion_coupee (etablissement_id, eleve_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(eleve)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    // Les envois déjà planifiés (résumé du matin, heures calmes) ne partent pas non plus.
    sqlx::query(
        "UPDATE ent_notification_envoi SET statut = 'ignore', motif = 'sortie_eleve', traite_le = now()
          WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'en_attente'
            AND ent_diffusion_coupee(etablissement_id, eleve_id, kind, destinataire_user_id)",
    )
    .bind(etab)
    .bind(eleve)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

async fn fermer_compte_tx(c: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<(), EntDbError> {
    let user: Option<Uuid> = sqlx::query_scalar(
        "DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 RETURNING user_id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some(user) = user else { return Ok(()) };
    // Seulement une adhésion d'élève : un compte qui a un autre rôle ici (ancien élève devenu surveillant) reste ouvert.
    let fermee = sqlx::query(
        "UPDATE ent_membership SET etat = 'ferme', etat_depuis = now(), etat_motif = 'depart', etat_par_user_id = NULL
          WHERE etablissement_id = $1 AND user_id = $2 AND role = 'eleve' AND etat = 'ouvert'",
    )
    .bind(etab)
    .bind(user)
    .execute(&mut *c)
    .await
    .map_err(db)?
    .rows_affected()
        > 0;
    sqlx::query(
        "INSERT INTO eleve_compte_suspendu (etablissement_id, eleve_id, user_id, adhesion_fermee) VALUES ($1, $2, $3, $4)
         ON CONFLICT (etablissement_id, eleve_id) DO UPDATE
            SET user_id = EXCLUDED.user_id, adhesion_fermee = EXCLUDED.adhesion_fermee, suspendu_le = now()",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .bind(fermee)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    // Sessions et appareils de CET établissement : une session gardait en mémoire l'élève auquel elle donnait accès.
    let sessions = sqlx::query(
        "UPDATE ent_session SET revoked_at = now() WHERE etablissement_id = $1 AND user_id = $2 AND revoked_at IS NULL",
    )
    .bind(etab)
    .bind(user)
    .execute(&mut *c)
    .await
    .map_err(db)?
    .rows_affected();
    if fermee {
        sqlx::query(
            "UPDATE ent_push_device SET revoked_at = now(), revoque_motif = 'acces_ferme'
              WHERE etablissement_id = $1 AND user_id = $2 AND revoked_at IS NULL",
        )
        .bind(etab)
        .bind(user)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    c.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: types::ELEVE_COMPTE_REVOQUE.to_string(),
        aggregate: AggregateKind::Eleve,
        aggregate_id: eleve,
        eleve_id: Some(eleve),
        payload: serde_json::json!({ "user_id": user.to_string(), "sessions_revoquees": sessions }),
        actor_user_id: None,
    })
    .await?;
    Ok(())
}

pub(crate) async fn rouvrir_compte_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let suspendu: Option<(Uuid, bool)> = sqlx::query_as(
        "DELETE FROM eleve_compte_suspendu WHERE etablissement_id = $1 AND eleve_id = $2 RETURNING user_id, adhesion_fermee",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    let Some((user, adhesion_fermee)) = suspendu else {
        return Ok(());
    };
    // Un compte créé entre-temps pour cet élève l'emporte.
    let relie = sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(&mut *c)
    .await
    .map_err(db)?
    .rows_affected()
        > 0;
    if adhesion_fermee && relie {
        sqlx::query(
            "UPDATE ent_membership SET etat = 'ouvert', etat_depuis = now(), etat_motif = NULL, etat_par_user_id = NULL
              WHERE etablissement_id = $1 AND user_id = $2 AND role = 'eleve' AND etat = 'ferme' AND etat_motif = 'depart'",
        )
        .bind(etab)
        .bind(user)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) async fn fermer_famille_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO eleve_acces_famille_ferme (etablissement_id, eleve_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(eleve)
        .execute(&mut *c)
        .await
        .map_err(db)?;
    Ok(())
}

pub(crate) async fn rouvrir_famille_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "DELETE FROM eleve_acces_famille_ferme WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

/// Un même texte à la famille et un autre à l'élève. Les personnes « ne pas solliciter » ou visées par une interdiction
/// n'en reçoivent pas.
async fn aviser_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    source: Uuid,
    cle: &str,
    texte: impl Fn(bool, &str) -> Option<(String, String)>,
) -> Result<(), EntDbError> {
    let prenom: Option<String> =
        sqlx::query_scalar("SELECT prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *c)
            .await
            .map_err(db)?;
    let Some(prenom) = prenom else { return Ok(()) };
    let comptes: Vec<(Uuid, bool)> = sqlx::query_as(
        "SELECT user_id, true FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2
         UNION
         SELECT l.user_id, false FROM ent_eleve_lien_famille_sollicitable l
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM ent_eleve_compte ec
                             WHERE ec.etablissement_id = $1 AND ec.eleve_id = $2 AND ec.user_id = l.user_id)",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    // Une même sortie peut être annoncée de nouveau (dates changées) : l'origine de l'avis suit la clé.
    let origine: Uuid = sqlx::query_scalar("SELECT md5($1 || $2)::uuid")
        .bind(source.to_string())
        .bind(cle)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    let maintenant = Utc::now();
    for (user_id, est_eleve) in comptes {
        let Some((titre, corps)) = texte(est_eleve, &prenom) else {
            continue;
        };
        notifier_personne(
            c,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id,
                kind: KIND_SORTIE,
                titre: &titre,
                corps: &corps,
                eleve_id: Some(eleve),
                notification_id: None,
                source_type: "systeme",
                source_id: source,
                cle_dedup: format!("sortie:{source}:{cle}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            origine,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

fn fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn texte_fermeture(
    dates: DatesFermeture,
    est_eleve: bool,
    prenom: &str,
) -> Option<(String, String)> {
    if est_eleve {
        return Some((
            "Ton accès après ton départ".into(),
            format!(
                "Ton compte reste ouvert jusqu'au {}. Pense à télécharger avant cette date tes bulletins et tes documents.",
                fr(dates.eleve)
            ),
        ));
    }
    let famille = dates.famille?;
    Some((
        format!("Départ de {prenom} : votre accès"),
        format!(
            "Votre espace pour {prenom} reste ouvert jusqu'au {}. Pensez à télécharger avant cette date les bulletins et les \
             documents utiles. Vos factures et vos paiements restent accessibles après cette date, et l'établissement peut \
             toujours vous remettre un document sur demande.",
            fr(famille)
        ),
    ))
}

/// Le départ annoncé est annulé, ou l'élève revient : les accès sont rétablis.
pub(crate) async fn aviser_maintien(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    sortie: Uuid,
) -> Result<(), EntDbError> {
    aviser_tx(c, etab, eleve, sortie, "maintien", |est_eleve, prenom| {
        Some(if est_eleve {
            ("Ton accès est maintenu".into(), "Ton compte reste ouvert : la date de fermeture annoncée ne s'applique plus.".into())
        } else {
            (
                format!("{prenom} : votre accès est maintenu"),
                format!("Votre espace pour {prenom} reste ouvert : la date de fermeture annoncée ne s'applique plus."),
            )
        })
    })
    .await
}

/// Exécute une étape dans une transaction d'établissement. L'erreur est journalisée ici : le port ne rend qu'un code court.
macro_rules! etape {
    ($self:ident, $etab:ident, $tx:ident, $action:expr) => {
        Box::pin(async move {
            let r: Result<(), EntDbError> = async {
                let mut $tx = TenantTx::begin(&$self.pool, $etab).await?;
                $action;
                $tx.commit().await?;
                Ok(())
            }
            .await;
            r.map_err(|e| {
                tracing::warn!(error = %e, "port de sortie d'élève en échec");
                "requete".to_string()
            })
        })
    };
}

impl PortsSortie for PortsSortieEnt {
    fn prevenir_famille(&self, etab: Uuid, eleve: Uuid, dates: DatesFermeture) -> PortFuture<'_> {
        etape!(self, etab, tx, {
            let sortie: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM cons_sortie WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'reintegre'",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let cle = format!(
                "{}:{}",
                dates.eleve,
                dates.famille.map_or_else(String::new, |f| f.to_string())
            );
            aviser_tx(
                &mut tx,
                etab,
                eleve,
                sortie.unwrap_or(eleve),
                &cle,
                |e, p| texte_fermeture(dates, e, p),
            )
            .await?
        })
    }

    fn couper_diffusions(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_> {
        etape!(
            self,
            etab,
            tx,
            couper_diffusions_tx(&mut tx, etab, eleve).await?
        )
    }

    fn desactiver_compte(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_> {
        etape!(
            self,
            etab,
            tx,
            fermer_compte_tx(&mut tx, etab, eleve).await?
        )
    }

    fn fermer_famille(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_> {
        etape!(
            self,
            etab,
            tx,
            fermer_famille_tx(&mut tx, etab, eleve).await?
        )
    }

    fn reactiver_compte(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_> {
        etape!(self, etab, tx, {
            rouvrir_compte_tx(&mut tx, etab, eleve).await?;
            rouvrir_famille_tx(&mut tx, etab, eleve).await?;
            sqlx::query(
                "DELETE FROM eleve_diffusion_coupee WHERE etablissement_id = $1 AND eleve_id = $2",
            )
            .bind(etab)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        })
    }
}
