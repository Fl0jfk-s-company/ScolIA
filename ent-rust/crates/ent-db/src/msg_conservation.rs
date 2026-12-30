//! Messagerie, lot M11 (suite de `msg_m11`) : ce que la conception §15 demande encore.
//!
//! * **Départ d'un élève** (MSG-288) : ses fils sont clos automatiquement (événement `eleve.sortie`, et balayage avant
//!   la préparation d'un lot, pour une sortie datée plus tard que sa saisie).
//! * **Droit d'accès d'un tiers** (MSG-250) : la direction exporte, avec un motif tracé, les échanges d'une personne,
//!   sous les droits de lecture **de cette personne** (rien qu'elle ne verrait).
//! * **Rectification** (MSG-253) : on n'écrit jamais par-dessus un message, on ajoute une mention.
//! * **Effacement** (MSG-254) : refusé sur un fil gelé, signalé ou un mot signé ; sinon retrait et destruction du texte.
//! * **Destruction** (§15.3, MSG-251) d'un lot **visé** : textes, versions, notes, brouillons et pièces détruits ; les
//!   lignes (dates, identifiants) restent comme trace sans contenu. Un fil gelé, rouvert ou signalé est laissé intact.

use std::sync::Arc;

use chrono::Utc;
use domain_eleve::DomainError;
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::msg_m11::ExportMessagerie;
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const CONTENU_DETRUIT: &str = "[contenu détruit]";

/// Clôt les fils ouverts des élèves **sortis** (à la date du jour) ; `$2` NULL : tous les élèves de l'établissement.
const SQL_CLORE_SORTIS: &str = "UPDATE ent_msg_fil f SET etat = 'clos', clos_le = now()
   FROM ent_eleve e
  WHERE f.etablissement_id = $1 AND e.etablissement_id = f.etablissement_id AND e.id = f.eleve_id
    AND ($2::uuid IS NULL OR f.eleve_id = $2) AND f.etat = 'ouvert' AND f.nature IN ('famille', 'eleve', 'carnet')
    AND e.date_sortie IS NOT NULL AND e.date_sortie <= ent_aujourdhui_etab($1)";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BilanDestruction {
    pub detruits: i64,
    /// Fils du lot laissés intacts (gelés, rouverts ou signalés depuis le visa).
    pub preserves: i64,
    /// Pièces dont le fichier n'a pas pu être détruit : relancer l'exécution.
    pub echecs_pieces: i64,
}

pub const CONSOMMATEUR_CLOTURE_SORTIE: &str = "msg.cloture_sortie";

pub struct ConsommateurClotureSortie;

impl Consommateur for ConsommateurClotureSortie {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_CLOTURE_SORTIE
    }

    fn types(&self) -> &'static [&'static str] {
        &[types::ELEVE_SORTIE]
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move {
            let e = evt.event();
            let Some(eleve) = e.eleve_id else {
                return Ok(());
            };
            sqlx::query(SQL_CLORE_SORTIS)
                .bind(e.etablissement_id)
                .bind(Some(eleve))
                .execute(&mut *tx)
                .await
                .map(|_| ())
                .map_err(|err| err.to_string())
        })
    }
}

pub fn consommateur_cloture_sortie() -> Arc<dyn Consommateur> {
    Arc::new(ConsommateurClotureSortie)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::MsgFilIntrouvable)
}

impl PgEnt {
    /// Balayage de l'établissement : clôt les fils de tous les élèves sortis (direction). Rejouable.
    pub async fn clore_fils_eleves_sortis_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<u64, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(SQL_CLORE_SORTIS)
            .bind(etab)
            .bind(None::<Uuid>)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        tx.commit().await?;
        if n > 0 {
            self.publier_conservation(
                etab,
                types::MESSAGERIE_FILS_CLOS_SORTIE,
                Uuid::new_v4(),
                actor,
                json!({ "clos": n }),
            )
            .await?;
        }
        Ok(n)
    }

    async fn publier_conservation(
        &self,
        etab: Uuid,
        type_name: &str,
        agregat: Uuid,
        actor: Uuid,
        payload: serde_json::Value,
    ) -> Result<(), EntDbError> {
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: type_name.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: agregat,
                eleve_id: None,
                payload,
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(())
    }

    /// MSG-250 : les échanges d'une personne, tels qu'elle les voit. Le motif est tracé **avant** de rendre la copie.
    pub async fn exporter_echanges_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_user: Uuid,
        motif: &str,
    ) -> Result<ExportMessagerie, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let motif = motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(DomainError::MessageVide.into());
        }
        let cible: Option<(String,)> = sqlx::query_as(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(personne_user)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        let Some((role_cible,)) = cible else {
            return Err(introuvable());
        };
        self.tracer_acces_sensible(
            etab,
            actor,
            role,
            None,
            "messagerie",
            "export_droit_acces",
            &format!("Export des échanges d'un compte ({personne_user}) : {motif}"),
        )
        .await?;
        self.exporter_mes_echanges_for_actor(etab, personne_user, &role_cible)
            .await
    }

    /// Le compte de l'établissement qui porte cette adresse (direction), pour la demande d'accès reçue par écrit.
    pub async fn compte_par_courriel_messagerie_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        courriel: &str,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let r: Option<(Uuid,)> = sqlx::query_as(
            "SELECT u.id FROM ent_user u JOIN ent_membership m ON m.user_id = u.id
              WHERE m.etablissement_id = $1 AND lower(u.email) = lower(btrim($2)) LIMIT 1",
        )
        .bind(etab)
        .bind(courriel)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        r.map(|r| r.0).ok_or_else(introuvable)
    }

    /// MSG-253 : ajoute une mention de rectification sous un message, sans le réécrire.
    pub async fn mentionner_rectification_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        message_id: Uuid,
        texte: &str,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 2000 {
            return Err(DomainError::MessageVide.into());
        }
        let origine = self
            .messages
            .get_message(etab, message_id)
            .await?
            .ok_or_else(introuvable)?;
        let fil = self
            .messages
            .get_fil(etab, origine.fil_id)
            .await?
            .ok_or_else(introuvable)?;
        let (etat,): (String,) =
            sqlx::query_as("SELECT etat FROM ent_msg_fil WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(fil.id)
                .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await?)
                .await?;
        if etat == "gele" {
            return Err(EntDbError::Forbidden);
        }
        let msg = domain_eleve::Message {
            id: Uuid::new_v4(),
            etablissement_id: etab,
            fil_id: fil.id,
            auteur_user_id: actor,
            corps: format!(
                "Mention de rectification (message du {}) : {texte}",
                origine.created_at.format("%d/%m/%Y")
            ),
            created_at: Utc::now(),
        };
        self.messages
            .insert_message_remise(&msg, None, None)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_msg SET type = 'systeme' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(msg.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.messages
            .touch_fil_last(etab, fil.id, msg.created_at)
            .await?;
        self.tracer_acces_sensible(
            etab,
            actor,
            role,
            None,
            "messagerie",
            "rectification",
            "Mention de rectification ajoutée",
        )
        .await?;
        Ok(msg.id)
    }

    /// MSG-254 : efface un message à la demande d'une personne, quand rien n'oblige à le conserver.
    pub async fn effacer_message_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        message_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_msg(role).await?;
        let motif = motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(DomainError::MessageVide.into());
        }
        let msg = self
            .messages
            .get_message(etab, message_id)
            .await?
            .ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (bloque,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_msg_fil f WHERE f.etablissement_id = $1 AND f.id = $2 AND f.etat = 'gele')
                 OR EXISTS (SELECT 1 FROM ent_msg_signalement s WHERE s.etablissement_id = $1 AND s.fil_id = $2)
                 OR EXISTS (SELECT 1 FROM ent_msg_mot_signature g WHERE g.etablissement_id = $1 AND g.message_id = $3)",
        )
        .bind(etab)
        .bind(msg.fil_id)
        .bind(message_id)
        .fetch_one(&mut *tx)
        .await?;
        if bloque {
            // Conservation justifiée (preuve, mission d'intérêt public) : RGPD art. 17 §3.
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("SELECT ent_msg_purge_ouvrir($1, $2)")
            .bind(etab)
            .bind(msg.fil_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE ent_msg SET retire_le = coalesce(retire_le, now()), retire_par = coalesce(retire_par, $3),
                    retrait_par = coalesce(retrait_par, 'etablissement'),
                    retrait_motif_code = coalesce(retrait_motif_code, 'effacement'), corps = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(message_id)
        .bind(actor)
        .bind(CONTENU_DETRUIT)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM ent_msg_version WHERE etablissement_id = $1 AND message_id = $2")
            .bind(etab)
            .bind(message_id)
            .execute(&mut *tx)
            .await?;
        let cles = detruire_noms_de_pieces(&mut tx, etab, msg.fil_id, Some(message_id)).await?;
        tx.commit().await?;
        self.detruire_objets(etab, cles).await?;
        self.tracer_acces_sensible(
            etab,
            actor,
            role,
            None,
            "messagerie",
            "effacement",
            &format!("Message effacé : {motif}"),
        )
        .await?;
        self.publier_conservation(
            etab,
            types::MESSAGERIE_MESSAGE_RETIRE,
            msg.fil_id,
            actor,
            json!({ "message_id": message_id, "par": "effacement" }),
        )
        .await
    }

    /// Détruit le contenu des fils d'un lot **visé**. Rejouable tant qu'un fichier résiste.
    pub async fn executer_lot_elimination_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<BilanDestruction, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lot: Option<(String, bool)> = sqlx::query_as(
            "SELECT etat, execute_le IS NOT NULL FROM ent_msg_purge_lot WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await?;
        if !matches!(&lot, Some((e, false)) if e == "vise") {
            return Err(EntDbError::Forbidden);
        }
        let fils: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT f.id, (f.etat = 'clos' AND f.sensibilite <> 'C3' AND NOT EXISTS (
                        SELECT 1 FROM ent_msg_signalement s WHERE s.etablissement_id = f.etablissement_id AND s.fil_id = f.id))
               FROM ent_msg_purge_lot_fil lf
               JOIN ent_msg_fil f ON f.etablissement_id = lf.etablissement_id AND f.id = lf.fil_id
              WHERE lf.etablissement_id = $1 AND lf.lot_id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let mut bilan = BilanDestruction {
            detruits: 0,
            preserves: 0,
            echecs_pieces: 0,
        };
        for (fil, eligible) in fils {
            if !eligible {
                bilan.preserves += 1;
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query("SELECT ent_msg_purge_ouvrir($1, $2)")
                .bind(etab)
                .bind(fil)
                .execute(&mut *tx)
                .await?;
            for requete in [
                "DELETE FROM ent_msg_version v USING ent_msg m
                  WHERE v.etablissement_id = $1 AND m.etablissement_id = $1 AND m.id = v.message_id AND m.fil_id = $2",
                "DELETE FROM ent_msg_note_interne WHERE etablissement_id = $1 AND fil_id = $2",
                "DELETE FROM ent_msg_brouillon WHERE etablissement_id = $1 AND fil_id = $2",
            ] {
                sqlx::query(requete).bind(etab).bind(fil).execute(&mut *tx).await?;
            }
            sqlx::query("UPDATE ent_msg SET corps = $3 WHERE etablissement_id = $1 AND fil_id = $2 AND corps <> $3")
                .bind(etab)
                .bind(fil)
                .bind(CONTENU_DETRUIT)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "UPDATE ent_msg_fil SET sujet = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(fil)
            .bind(CONTENU_DETRUIT)
            .execute(&mut *tx)
            .await?;
            let cles = detruire_noms_de_pieces(&mut tx, etab, fil, None).await?;
            tx.commit().await?;
            bilan.echecs_pieces += self.detruire_objets(etab, cles).await?;
            bilan.detruits += 1;
        }
        if bilan.echecs_pieces == 0 {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query(
                "UPDATE ent_msg_purge_lot SET execute_le = now(), execute_par_user_id = $3
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(lot_id)
            .bind(actor)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
        }
        self.publier_conservation(
            etab,
            types::MESSAGERIE_LOT_ELIMINATION_VISE,
            lot_id,
            actor,
            json!({ "destruction": true, "detruits": bilan.detruits, "preserves": bilan.preserves }),
        )
        .await?;
        Ok(bilan)
    }

    /// Détruit les fichiers au magasin puis les marque supprimés au registre. Rend le nombre d'échecs.
    async fn detruire_objets(&self, etab: Uuid, cles: Vec<String>) -> Result<i64, EntDbError> {
        let mut echecs = 0;
        for cle in cles {
            if let Err(e) = self.objet_supprimer(&cle).await {
                tracing::warn!(erreur = %e, "destruction d'un fichier de messagerie impossible");
                echecs += 1;
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query("UPDATE ent_objet SET supprime_le = now() WHERE etablissement_id = $1 AND cle_objet = $2 AND supprime_le IS NULL")
                .bind(etab)
                .bind(&cle)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
        }
        Ok(echecs)
    }
}

/// Efface nom et copie en base des pièces (d'un fil ou d'un message) et rend les clés des fichiers à détruire : jamais
/// un fichier encore porté par la pièce d'un **autre** fil (jumeaux d'un fil dédoublé).
async fn detruire_noms_de_pieces(
    conn: &mut PgConnection,
    etab: Uuid,
    fil: Uuid,
    message: Option<Uuid>,
) -> Result<Vec<String>, EntDbError> {
    let cles: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT k.cle FROM ent_msg_piece p
           CROSS JOIN LATERAL (VALUES (p.storage_key), (p.cle_objet_servi)) AS k(cle)
          WHERE p.etablissement_id = $1 AND p.fil_id = $2 AND ($3::uuid IS NULL OR p.message_id = $3) AND k.cle IS NOT NULL
            AND NOT EXISTS (SELECT 1 FROM ent_msg_piece q WHERE q.etablissement_id = p.etablissement_id AND q.fil_id <> p.fil_id
                              AND (q.storage_key = k.cle OR q.cle_objet_servi = k.cle))",
    )
    .bind(etab)
    .bind(fil)
    .bind(message)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE ent_msg_piece SET nom = 'détruit', contenu = NULL
          WHERE etablissement_id = $1 AND fil_id = $2 AND ($3::uuid IS NULL OR message_id = $3)",
    )
    .bind(etab)
    .bind(fil)
    .bind(message)
    .execute(&mut *conn)
    .await?;
    Ok(cles.into_iter().map(|c| c.0).collect())
}
