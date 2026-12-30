//! Suivi des inscriptions : invitations de responsables restées sans suite (EQ055) et places
//! proposées dont le délai de réponse approche (EQ060). Rien ne part sans qu'une personne clique.

use chrono::{Duration, NaiveDate, Utc};
use domain_eleve::EnregistrerJournal;
use ent_auth::Action;
use ent_mail::OutgoingMail;
use ent_types::inscriptions::{InvitationARenvoyerDto, RenvoiInvitationBody};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Jours avant la fin à partir desquels une invitation ou une place est à relancer.
pub(crate) const PREAVIS_JOURS: i64 = 3;

/// Invitations non utilisées qui finissent bientôt ou ont expiré, jamais vers une personne « ne pas
/// solliciter » ni visée par une interdiction de communiquer sur cet élève.
const SQL_A_RENVOYER: &str = "SELECT i.id, i.dossier_id, d.eleve_id, btrim(d.eleve_prenom || ' ' || d.eleve_nom) AS eleve,
        btrim(coalesce(p.prenom, '') || ' ' || p.nom) AS responsable, i.email, i.expire_le
   FROM ent_inscription_invitation i
   JOIN ent_inscription_dossier d ON d.id = i.dossier_id AND d.etablissement_id = i.etablissement_id
   JOIN ent_personne p ON p.id = i.personne_id AND p.etablissement_id = i.etablissement_id
   JOIN ent_inscription_responsable r ON r.id = i.responsable_id AND r.etablissement_id = i.etablissement_id
  WHERE i.etablissement_id = $1 AND d.statut = 'validee'
    AND i.statut IN ('a_envoyer', 'envoyee', 'non_envoyee')
    AND (i.expire_le <= now() + make_interval(days => $2) OR i.statut = 'non_envoyee')
    AND NOT r.ne_pas_solliciter
    AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve n WHERE n.etablissement_id = i.etablissement_id
                       AND n.personne_id = i.personne_id AND n.ne_pas_solliciter)
    AND NOT EXISTS (SELECT 1 FROM ent_eleve_interdiction x WHERE x.etablissement_id = i.etablissement_id
                       AND x.eleve_id = d.eleve_id AND x.personne_id = i.personne_id AND x.levee_le IS NULL
                       AND (x.au IS NULL OR x.au >= ent_aujourdhui_etab(i.etablissement_id))
                       AND ('communication' = ANY (x.objet) OR x.fondement = 'ordonnance_protection'))
    AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien l WHERE l.etablissement_id = i.etablissement_id
                       AND l.eleve_id = d.eleve_id AND l.personne_id = i.personne_id
                       AND (l.suspendu_le IS NOT NULL OR EXISTS (SELECT 1 FROM ent_lien_interdictions(
                                l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at) k
                             WHERE 'communication' = ANY (k.objet) OR k.fondement = 'ordonnance_protection')))
  ORDER BY i.expire_le, eleve";

impl PgEnt {
    pub async fn invitations_a_renvoyer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<InvitationARenvoyerDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(SQL_A_RENVOYER)
            .bind(etab)
            .bind(PREAVIS_JOURS as i32)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        drop(tx);
        // Un élève protégé n'est pas nommé à un membre du personnel tiers.
        let eleves: Vec<Uuid> = lignes
            .iter()
            .filter_map(|l| l.get::<Option<Uuid>, _>("eleve_id"))
            .collect();
        let caches = self
            .eleves_caches_au_tiers(etab, actor, role, &eleves)
            .await?;
        let mut out = Vec::new();
        for l in lignes {
            if l.get::<Option<Uuid>, _>("eleve_id")
                .is_some_and(|e| caches.contains(&e))
            {
                continue;
            }
            let dossier: Uuid = l.get("dossier_id");
            // Un membre du personnel écarté d'un dossier (proche) ne le voit pas ici non plus.
            if self
                .refuser_si_ecarte(etab, actor, role, dossier)
                .await
                .is_err()
            {
                continue;
            }
            let expire: chrono::DateTime<Utc> = l.get("expire_le");
            out.push(InvitationARenvoyerDto {
                id: l.get("id"),
                eleve: l.get("eleve"),
                responsable: l.get("responsable"),
                email: l.get("email"),
                expire_le: expire,
                expiree: expire <= Utc::now(),
            });
        }
        Ok(out)
    }

    /// Renvoie une invitation de la liste. À la même adresse, le même lien est prolongé ; à une
    /// adresse corrigée, un nouveau lien est créé et l'ancien ne vaut plus rien.
    pub async fn renvoyer_invitation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RenvoiInvitationBody,
    ) -> Result<(), EntDbError> {
        let visibles = self
            .invitations_a_renvoyer_for_actor(etab, actor, role)
            .await?;
        let Some(v) = visibles.into_iter().find(|v| v.id == id) else {
            return Err(introuvable());
        };
        let email = match b.email.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(e) if e.len() > 254 || !e.contains('@') => return Err(invalide()),
            Some(e) => e.to_lowercase(),
            None => v.email.clone(),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Même durée de validité qu'au premier envoi : celle réglée par l'établissement.
        let validite = crate::structure_etab::structure::entier(
            &mut tx,
            etab,
            "inscriptions.invitation_jours",
        )
        .await?;
        let expire = Utc::now() + Duration::days(validite);
        let ancien: Option<(String, String)> = sqlx::query_as(
            "SELECT sujet, corps FROM ent_inscription_envoi
              WHERE etablissement_id = $1 AND invitation_id = $2 AND kind = 'invitation'
              ORDER BY created_at DESC LIMIT 1",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((sujet, corps)) = ancien else {
            return Err(conflit());
        };
        let cible = if email.eq_ignore_ascii_case(&v.email) {
            sqlx::query(
                "UPDATE ent_inscription_invitation SET expire_le = $3, statut = 'a_envoyer'
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(expire)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            id
        } else {
            let neuf = Uuid::new_v4();
            let jeton =
                crate::inscriptions_reactions::jeton_invitation(neuf).map_err(|_| conflit())?;
            sqlx::query(
                "WITH retiree AS (
                     DELETE FROM ent_inscription_invitation WHERE etablissement_id = $1 AND id = $2
                     RETURNING dossier_id, responsable_id, personne_id, source_event_id)
                 INSERT INTO ent_inscription_invitation
                        (id, etablissement_id, dossier_id, responsable_id, personne_id, email, jeton_hash,
                         statut, expire_le, source_event_id)
                 SELECT $3, $1, dossier_id, responsable_id, personne_id, $4, $5, 'a_envoyer', $6, source_event_id
                   FROM retiree",
            )
            .bind(etab)
            .bind(id)
            .bind(neuf)
            .bind(&email)
            .bind(ent_auth::hash_token(&jeton))
            .bind(expire)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            neuf
        };
        let envoi = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_inscription_envoi
                (id, etablissement_id, dossier_id, invitation_id, cle, kind, destinataire, sujet, corps)
             SELECT $1, $2, dossier_id, id, $3, 'invitation', $4, $5, $6
               FROM ent_inscription_invitation WHERE etablissement_id = $2 AND id = $7",
        )
        .bind(envoi)
        .bind(etab)
        .bind(format!("invitation:{cible}:{envoi}"))
        .bind(&email)
        .bind(sujet)
        .bind(corps)
        .bind(cible)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT d.eleve_id FROM ent_inscription_invitation i
               JOIN ent_inscription_dossier d ON d.id = i.dossier_id AND d.etablissement_id = i.etablissement_id
              WHERE i.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(cible)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Le lien ouvre un compte parent : qui l'a renvoyé, et si l'adresse a changé (sans la recopier).
        self.journal_suivi(
            etab,
            actor,
            eleve,
            "invitation_renvoyee",
            "Invitation d'un responsable renvoyée",
            serde_json::json!({ "invitation_id": cible, "remplace": id, "adresse_changee": cible != id }),
        )
        .await;
        Ok(())
    }

    /// Trace un geste de suivi avec son auteur.
    pub(crate) async fn journal_suivi(
        &self,
        etab: Uuid,
        actor: Uuid,
        eleve: Option<Uuid>,
        action: &str,
        libelle: &str,
        payload: serde_json::Value,
    ) {
        let trace = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id: etab,
                eleve_id: eleve,
                domaine: "administratif".into(),
                action: action.into(),
                libelle: libelle.into(),
                payload,
                visible_famille: false,
                actor_user_id: Some(actor),
            })
            .await;
        if let Err(e) = trace {
            tracing::warn!("suivi des inscriptions : geste non journalisé : {e}");
        }
    }

    /// Rappelle à la famille la date limite d'une place proposée sans réponse.
    pub(crate) async fn envoyer_rappel_place(
        &self,
        etab: Uuid,
        dossier: Uuid,
        limite: NaiveDate,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dest: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT d.deposant_email FROM ent_inscription_dossier d
              WHERE d.etablissement_id = $1 AND d.id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_inscription_responsable r
                     WHERE r.etablissement_id = d.etablissement_id AND r.dossier_id = d.id
                       AND r.ne_pas_solliciter AND lower(r.email) = lower(d.deposant_email))
                AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve n
                      JOIN ent_personne pe ON pe.id = n.personne_id AND pe.etablissement_id = n.etablissement_id
                     WHERE n.etablissement_id = d.etablissement_id AND n.ne_pas_solliciter
                       AND lower(pe.email) = lower(d.deposant_email))
                -- Ni interdiction de communiquer, ordonnance de protection ou lien suspendu sur cet élève.
                AND NOT EXISTS (SELECT 1 FROM ent_personne pe
                      LEFT JOIN ent_user u ON u.id = pe.user_id
                     WHERE pe.etablissement_id = d.etablissement_id
                       AND lower(d.deposant_email) IN (lower(pe.email), lower(u.email))
                       AND (EXISTS (SELECT 1 FROM ent_eleve_interdiction x
                                     WHERE x.etablissement_id = d.etablissement_id AND x.eleve_id = d.eleve_id
                                       AND x.personne_id = pe.id AND x.levee_le IS NULL
                                       AND (x.au IS NULL OR x.au >= ent_aujourdhui_etab(d.etablissement_id))
                                       AND ('communication' = ANY (x.objet) OR x.fondement = 'ordonnance_protection'))
                            OR EXISTS (SELECT 1 FROM ent_eleve_lien l
                                        WHERE l.etablissement_id = d.etablissement_id AND l.eleve_id = d.eleve_id
                                          AND l.personne_id = pe.id
                                          AND (l.suspendu_le IS NOT NULL OR EXISTS (SELECT 1 FROM ent_lien_interdictions(
                                                   l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at) k
                                                WHERE 'communication' = ANY (k.objet)
                                                   OR k.fondement = 'ordonnance_protection')))))",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let Some(to) = dest.and_then(|d| d.0).filter(|e| !e.is_empty()) else {
            return Err(EntDbError::ConflitDossier(
                "aucune adresse à qui écrire pour ce dossier : contactez la famille",
            ));
        };
        // La réponse a une échéance : la personne qui a coupé l'e-mail est tout de même prévenue dans l'ENT.
        let corps_ent = format!(
            "Une place vous est proposée : réponse attendue avant le {}.",
            limite.format("%d/%m/%Y")
        );
        if !self
            .courriel_voulu(
                etab,
                &to,
                "inscriptions.place",
                None,
                "Place proposée : votre réponse est attendue",
                &corps_ent,
                Uuid::new_v4(),
            )
            .await?
        {
            return Ok(());
        }
        self.mailer()
            .send(OutgoingMail {
                to,
                subject: "Place proposée : votre réponse est attendue".into(),
                body_text: format!(
                    "Bonjour,\n\nUne place vous a été proposée. Merci de répondre avant le {}, \
depuis votre espace d'inscription. Sans réponse, elle pourra être proposée à une autre famille.\n",
                    limite.format("%d/%m/%Y")
                ),
                attachments: vec![],
            })
            .await
            .map_err(|_| EntDbError::ConflitDossier("le message n'est pas parti"))?;
        Ok(())
    }
}
