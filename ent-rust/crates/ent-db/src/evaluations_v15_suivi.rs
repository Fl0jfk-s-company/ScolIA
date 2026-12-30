//! Socle 23, lot B6 : suivi de la distribution d'un bulletin publié. Qui ne l'a pas ouvert (BUL-208), la remise en
//! main propre (BUL-207) et l'ajout d'un destinataire apparu après la publication (BUL-209). Droits : ceux du
//! secrétariat des bulletins. Les droits d'un destinataire sont relus au moment de toute relance (R-V39).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Role;
use ent_types::evaluations_v15::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::evaluations::{conflit, db, introuvable, refus};
use crate::evaluations_v15::{famille_peut_lire_bulletins, figer_destinataires};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Délai avant qu'un bulletin non ouvert se relance (BUL-208), et intervalle entre deux relances.
pub const DELAI_RELANCE_JOURS: i64 = 7;

/// Version publiée la plus récente de chaque élève de la classe pour la période, avec ses destinataires en ligne qui
/// n'ont ni ouvert ni reçu le bulletin en main propre.
const NON_OUVERTS: &str = "
    WITH courants AS (
        SELECT DISTINCT ON (b.eleve_id) b.id, b.eleve_id, b.publie_le
          FROM ent_bulletin b
          JOIN ent_eleve e ON e.etablissement_id = b.etablissement_id AND e.id = b.eleve_id
         WHERE b.etablissement_id = $1 AND b.periode_id = $3 AND b.statut = 'publie' AND b.eleve_id = ANY($2)
         ORDER BY b.eleve_id, b.version DESC)
    SELECT c.id, c.eleve_id, e.nom, e.prenom, c.publie_le, d.qualite, d.user_id,
           COALESCE(NULLIF(btrim(u.display_name), ''), u.email)
      FROM courants c
      JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = c.eleve_id
      JOIN eva_v15_destinataire d ON d.etablissement_id = $1 AND d.bulletin_id = c.id AND d.canal = 'ent'
      LEFT JOIN ent_user u ON u.id = d.user_id
     WHERE NOT EXISTS (SELECT 1 FROM eva_v15_ouverture o WHERE o.bulletin_id = c.id AND o.user_id = d.user_id)
       AND NOT EXISTS (SELECT 1 FROM eva_v15_remise r
                        WHERE r.etablissement_id = $1 AND r.bulletin_id = c.id AND r.qualite = d.qualite
                          AND (r.user_id IS NULL OR r.user_id = d.user_id))
     ORDER BY e.nom, e.prenom, d.qualite";

type Ligne = (
    Uuid,
    Uuid,
    String,
    String,
    Option<DateTime<Utc>>,
    String,
    Uuid,
    Option<String>,
);

async fn bulletin_publie(
    conn: &mut PgConnection,
    etab: Uuid,
    bulletin: Uuid,
) -> Result<Uuid, EntDbError> {
    let b: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT eleve_id, statut FROM ent_bulletin WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(bulletin)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (eleve, statut) = b.ok_or_else(introuvable)?;
    if statut != "publie" {
        return Err(conflit("seul un bulletin publié se distribue"));
    }
    Ok(eleve)
}

impl PgEnt {
    async fn v15_eleves_de(
        &self,
        etab: Uuid,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let p = self.eva_periode(etab, periode).await?;
        Ok(self
            .eva_effectif(etab, Some(classe), None, p.date_debut, p.date_fin)
            .await?
            .into_iter()
            .map(|e| e.0)
            .collect())
    }

    /// Première ouverture par un destinataire figé ; sans effet pour toute autre personne.
    pub(crate) async fn v15_noter_ouverture(
        &self,
        etab: Uuid,
        user: Uuid,
        bulletin: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO eva_v15_ouverture (etablissement_id, bulletin_id, user_id)
             SELECT $1, $2, $3 WHERE EXISTS (SELECT 1 FROM eva_v15_destinataire
                 WHERE etablissement_id = $1 AND bulletin_id = $2 AND user_id = $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(bulletin)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Même trace quand le bulletin est lu depuis le dossier de l'élève (même fichier).
    pub(crate) async fn v15_noter_ouverture_document(
        &self,
        etab: Uuid,
        user: Uuid,
        document: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO eva_v15_ouverture (etablissement_id, bulletin_id, user_id)
             SELECT $1, b.id, $3 FROM ent_bulletin b
               JOIN ent_eleve_document doc ON doc.etablissement_id = b.etablissement_id AND doc.storage_key = b.storage_key
              WHERE b.etablissement_id = $1 AND doc.id = $2
                AND EXISTS (SELECT 1 FROM eva_v15_destinataire d
                             WHERE d.etablissement_id = $1 AND d.bulletin_id = b.id AND d.user_id = $3)
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(document)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// BUL-208 : les destinataires en ligne qui n'ont pas ouvert le bulletin. Un élève à confidentialité renforcée est
    /// compté sans être nommé.
    pub async fn eva_v15_non_ouverts_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<NonOuvertsBulletinsDto, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let ids = self.v15_eleves_de(etab, classe, periode).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<Ligne> = sqlx::query_as(NON_OUVERTS)
            .bind(etab)
            .bind(&ids)
            .bind(periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut lignes = Vec::new();
        let mut masques = 0u32;
        for (
            bulletin_id,
            eleve_id,
            nom,
            prenom,
            publie_le,
            qualite,
            destinataire_user_id,
            destinataire,
        ) in rows
        {
            if self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id)
                .await?
            {
                masques += 1;
                continue;
            }
            lignes.push(NonOuvertBulletinDto {
                bulletin_id,
                eleve_id,
                eleve_nom: nom,
                eleve_prenom: prenom,
                qualite,
                destinataire: destinataire.unwrap_or_default(),
                destinataire_user_id,
                jours: publie_le.map_or(0, |p| (maintenant - p).num_days().max(0)),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(NonOuvertsBulletinsDto { lignes, masques })
    }

    /// BUL-208 : relance les destinataires dont le bulletin attend depuis sept jours, une fois par semaine au plus.
    /// Le message ne porte ni note ni appréciation.
    pub async fn eva_v15_relancer_non_ouverts_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RelanceBulletinsDto, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let ids = self.v15_eleves_de(etab, classe, periode).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux clics (ou deux secrétaires) à la fois : la seconde relance attend et ne trouve plus rien à envoyer.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('eva_v15_relance:' || $1::TEXT || $2::TEXT, 0))")
            .bind(classe)
            .bind(periode)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let rows: Vec<Ligne> = sqlx::query_as(NON_OUVERTS)
            .bind(etab)
            .bind(&ids)
            .bind(periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut relances = 0u32;
        for (bulletin_id, eleve, _, _, publie_le, qualite, user, _) in rows {
            if publie_le.is_none_or(|p| maintenant - p < Duration::days(DELAI_RELANCE_JOURS)) {
                continue;
            }
            let role_dest = if qualite == "eleve" {
                Role::Eleve
            } else {
                Role::Parent
            };
            if !famille_peut_lire_bulletins(&mut tx, etab, user, role_dest, eleve, maintenant)
                .await?
            {
                continue;
            }
            let recente: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM eva_v15_relance WHERE etablissement_id = $1 AND bulletin_id = $2
                   AND user_id = $3 AND relance_le > $4)",
            )
            .bind(etab)
            .bind(bulletin_id)
            .bind(user)
            .bind(maintenant - Duration::days(DELAI_RELANCE_JOURS))
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if recente {
                continue;
            }
            let evenement = Uuid::new_v4();
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: user,
                    kind: "bulletin_non_ouvert",
                    titre: "Un bulletin vous attend",
                    corps: "Un bulletin publié n'a pas encore été ouvert. Vous le trouverez dans votre espace.",
                    eleve_id: Some(eleve),
                    notification_id: None,
                    source_type: "systeme",
                    source_id: bulletin_id,
                    cle_dedup: format!("bul:{bulletin_id}:{user}:{evenement}"),
                    droit_requis: Some("lien"),
                    regroupable: true,
                    canaux_voulus: &["push", "email"],
                },
                evenement,
                maintenant,
            )
            .await?;
            sqlx::query("INSERT INTO eva_v15_relance (etablissement_id, bulletin_id, user_id, relance_le) VALUES ($1, $2, $3, $4)")
                .bind(etab)
                .bind(bulletin_id)
                .bind(user)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            relances += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(RelanceBulletinsDto { relances })
    }

    /// BUL-207 : le bulletin a été remis en main propre aux responsables ou à l'élève.
    pub async fn eva_v15_noter_remise_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin: Uuid,
        b: &RemiseBulletinBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let (qualite, remis_le) = (b.qualite.as_str(), b.remis_le);
        if !matches!(qualite, "responsable" | "eleve") {
            return Err(refus("remis aux responsables ou à l'élève"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = bulletin_publie(&mut tx, etab, bulletin).await?;
        if self
            .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve)
            .await?
        {
            return Err(introuvable());
        }
        let (jour, publie, destinataire): (NaiveDate, Option<NaiveDate>, bool) = sqlx::query_as(
            "SELECT ent_aujourdhui_etab($1, $2),
                    (SELECT ent_aujourdhui_etab($1, publie_le) FROM ent_bulletin WHERE etablissement_id = $1 AND id = $3 AND publie_le IS NOT NULL),
                    $4::UUID IS NULL OR EXISTS (SELECT 1 FROM eva_v15_destinataire
                        WHERE etablissement_id = $1 AND bulletin_id = $3 AND qualite = $5 AND user_id = $4)",
        )
            .bind(etab)
            .bind(maintenant)
            .bind(bulletin)
            .bind(b.user_id)
            .bind(qualite)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if remis_le > jour {
            return Err(refus("la date de remise ne peut pas être à venir"));
        }
        if publie.is_some_and(|p| remis_le < p) {
            return Err(refus(
                "la date de remise ne peut pas précéder la publication",
            ));
        }
        if !destinataire {
            return Err(refus("cette personne n'est pas destinataire du bulletin"));
        }
        sqlx::query(
            "INSERT INTO eva_v15_remise (id, etablissement_id, bulletin_id, qualite, remis_le, saisi_par, saisi_le, user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(bulletin)
        .bind(qualite)
        .bind(remis_le)
        .bind(acteur)
        .bind(maintenant)
        .bind(b.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// BUL-209 : ajoute les destinataires apparus depuis la publication (droits relus à l'instant).
    pub async fn eva_v15_ajouter_destinataires_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<AjoutDestinatairesDto, EntDbError> {
        self.v15_exiger_secretariat(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = bulletin_publie(&mut tx, etab, bulletin).await?;
        if self
            .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve)
            .await?
        {
            return Err(introuvable());
        }
        let ajoutes = figer_destinataires(&mut tx, etab, bulletin, eleve, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(AjoutDestinatairesDto { ajoutes })
    }
}
