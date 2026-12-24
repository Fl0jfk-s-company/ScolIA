//! Les pièces d'une fiche de dialogue : le PDF est rangé au dossier de l'élève et joint au courriel des responsables.
//!
//! Le PDF est établi d'une vue **neutre** (aucun commentaire ni motif propre à un responsable), car il part à plusieurs
//! personnes. Il est rangé au tiroir administratif. Un envoi impossible se signale et ne défait jamais le geste.

use chrono::{DateTime, Utc};
use ent_mail::{MailAttachment, OutgoingMail};
use uuid::Uuid;

use crate::inscriptions_accords::nom_etablissement_tx;
use crate::internat_nuit::db;
use crate::orientation_fiches::{charger_fiche, pdf_de_la_vue, Qui};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

impl PgEnt {
    /// `sorte` : `fiche`, `decision` ou `appel`. `seul` : ce responsable uniquement, par son compte ou, sans compte, par sa fiche (la procédure d'appel va à l'appelant).
    pub(crate) async fn orn_courrier(
        &self,
        etab: Uuid,
        fiche: Uuid,
        sorte: &str,
        acteur: Uuid,
        seul: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) {
        if let Err(e) = self
            .orn_courrier_essayer(etab, fiche, sorte, acteur, seul, maintenant)
            .await
        {
            tracing::warn!(error = %e, sorte, "orientation : pièce non rangée ou non envoyée");
        }
    }

    async fn orn_courrier_essayer(
        &self,
        etab: Uuid,
        fiche: Uuid,
        sorte: &str,
        acteur: Uuid,
        seul: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, fiche, false).await?;
        tx.commit().await.map_err(db)?;
        let (eleve, majeur, envoyer, prenom) =
            (f.eleve_id, f.majeur, f.pdf_courriel, f.eleve_prenom.clone());
        // Aucun compte « nul » n'est l'auteur de quoi que ce soit : la vue ne rend rien de personnel.
        let vue = self
            .orn_vue(etab, f, Qui::Parent, false, Uuid::nil(), maintenant)
            .await?;
        let (titre, nom_fichier, octets) = pdf_de_la_vue(&vue, sorte)?;

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.orn_ranger_piece(&mut tx, etab, eleve, titre, &octets, acteur)
            .await?;
        if !envoyer || !self.mailer().is_ready() {
            return tx.commit().await.map_err(db);
        }
        let nom_etab = nom_etablissement_tx(&mut tx, etab).await?;
        let adresses: Vec<String> = if majeur {
            sqlx::query_scalar(
                "SELECT DISTINCT lower(btrim(u.email)) FROM ent_eleve_compte c JOIN ent_user u ON u.id = c.user_id
                  WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND ($3::uuid IS NULL OR c.user_id = $3)
                    AND coalesce(btrim(u.email), '') <> ''",
            )
        } else {
            sqlx::query_scalar(
                "SELECT DISTINCT lower(btrim(coalesce(nullif(btrim(p.email), ''), u.email)))
                   FROM ent_eleve_lien_famille_sollicitable l
                   JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                   LEFT JOIN ent_user u ON u.id = l.user_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale
                    AND ($3::uuid IS NULL OR coalesce(l.user_id, l.personne_id) = $3)
                    AND coalesce(nullif(btrim(p.email), ''), u.email, '') <> ''",
            )
        }
        .bind(etab)
        .bind(eleve)
        .bind(seul)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        for to in adresses {
            let mail = OutgoingMail {
                to,
                subject: format!("{nom_etab} : {titre}"),
                body_text: format!(
                    "Bonjour,\n\nVous trouverez ci-joint un document de la fiche de dialogue d'orientation de {prenom} : {titre}.\n\
                     Pour répondre, ouvrez la fiche dans l'ENT ou adressez-vous au secrétariat. Ce message ne vaut pas notification."
                ),
                attachments: vec![MailAttachment {
                    filename: nom_fichier.clone(),
                    mime: "application/pdf".into(),
                    bytes: octets.clone(),
                }],
            };
            if !matches!(self.mailer().send(mail).await, Ok(r) if self.envoi_reussi(&r)) {
                tracing::warn!(sorte, "orientation : courriel avec pièce jointe non parti");
            }
        }
        Ok(())
    }
}
