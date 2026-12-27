//! Socle commun des formulaires publics « rendez-vous d'inscription » et « portes ouvertes » : liens secrets,
//! file d'envoi (jamais d'envoi dans la transaction métier), invitation iCal.

use chrono::{DateTime, Duration, Utc};
use ent_auth::{generate_reset_token, hash_token};
use ent_mail::{MailAttachment, OutgoingMail};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inscriptions::{commit, db};
use crate::inscriptions_reactions::base_publique;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// Lecture de l'établissement d'un lien secret, avant tout contexte.
const CONTEXTE_LIEN: ContexteSysteme = ContexteSysteme::JobPlanifie("lien_accueil_public");

/// Essais avant d'abandonner un message (le corps, qui porte le lien, est alors effacé).
const ESSAIS_MAX: i16 = 5;

/// Un message à mettre en file.
pub(crate) struct Message<'a> {
    pub destinataire: &'a str,
    pub sujet: &'a str,
    pub corps: String,
    pub ics: Option<String>,
}

pub(crate) async fn mettre_en_file(
    conn: &mut PgConnection,
    etab: Uuid,
    m: Message<'_>,
) -> Result<(), EntDbError> {
    if m.destinataire.trim().is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO ent_accueil_public_envoi (id, etablissement_id, destinataire, sujet, corps, ics)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(m.destinataire.trim())
    .bind(m.sujet)
    .bind(m.corps)
    .bind(m.ics)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Nouveau lien de gestion pour un rendez-vous (`rdv`) ou une visite (`visite`). Les liens précédents restent
/// valables jusqu'à leur échéance : une famille garde le courriel qu'elle a sous la main.
pub(crate) async fn nouveau_lien(
    conn: &mut PgConnection,
    etab: Uuid,
    objet: &str,
    objet_id: Uuid,
    jusqu_a: DateTime<Utc>,
) -> Result<String, EntDbError> {
    let (brut, empreinte) = generate_reset_token();
    let expire = jusqu_a.max(Utc::now() + Duration::days(1));
    sqlx::query(
        "INSERT INTO ent_accueil_public_jeton (jeton_hash, etablissement_id, objet, objet_id, expire_le)
         VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(empreinte)
    .bind(etab)
    .bind(objet)
    .bind(objet_id)
    .bind(expire)
    .execute(conn)
    .await
    .map_err(db)?;
    let page = if objet == "rdv" {
        "rendez-vous-inscription"
    } else {
        "portes-ouvertes"
    };
    // Fragment (`#`) : le secret ne part ni dans les journaux du serveur ni dans l'en-tête Referer.
    Ok(format!(
        "{}/web/{page}#lien={brut}",
        base_publique().trim_end_matches('/')
    ))
}

fn ics_texte(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\r', "")
        .replace('\n', "\\n")
}

/// Invitation iCal d'un événement (instants en UTC).
pub(crate) fn invitation_ics(
    uid: Uuid,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    titre: &str,
    lieu: &str,
) -> String {
    let d = |t: DateTime<Utc>| t.format("%Y%m%dT%H%M%SZ").to_string();
    [
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        "PRODID:-//ScolIA//Accueil//FR".into(),
        "METHOD:PUBLISH".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}@scolia"),
        format!("DTSTAMP:{}", d(Utc::now())),
        format!("DTSTART:{}", d(debut)),
        format!("DTEND:{}", d(fin)),
        format!("SUMMARY:{}", ics_texte(titre)),
        format!("LOCATION:{}", ics_texte(lieu)),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
    ]
    .join("\r\n")
        + "\r\n"
}

impl PgEnt {
    /// Établissement d'un lien (adresse sans établissement connu, mode souple) ; `None` si inconnu.
    pub async fn etablissement_du_lien_public(
        &self,
        jeton: &str,
    ) -> Result<Option<Uuid>, EntDbError> {
        if jeton.trim().is_empty() || jeton.len() > 256 {
            return Ok(None);
        }
        let empreinte = hash_token(jeton.trim());
        for etab in etablissements_systeme(self.pool(), CONTEXTE_LIEN)
            .await
            .map_err(db)?
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let trouve: Option<(Uuid,)> = sqlx::query_as(
                "SELECT objet_id FROM ent_accueil_public_jeton
                  WHERE jeton_hash = $1 AND etablissement_id = $2",
            )
            .bind(&empreinte)
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if trouve.is_some() {
                return Ok(Some(etab));
            }
        }
        Ok(None)
    }

    /// Objet désigné par un lien valable de cet établissement. Inconnu et périmé : même réponse.
    pub(crate) async fn objet_du_lien(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        objet: &str,
        jeton: &str,
    ) -> Result<Uuid, EntDbError> {
        let r: Option<(Uuid,)> = if jeton.len() > 256 {
            None
        } else {
            sqlx::query_as(
                "SELECT objet_id FROM ent_accueil_public_jeton
                  WHERE jeton_hash = $1 AND etablissement_id = $2 AND objet = $3 AND expire_le > now()",
            )
            .bind(hash_token(jeton.trim()))
            .bind(etab)
            .bind(objet)
            .fetch_optional(conn)
            .await
            .map_err(db)?
        };
        r.map(|r| r.0)
            .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    }

    /// Expédie les messages en file. Un échec repousse l'essai ; après cinq essais le message est abandonné.
    pub async fn expedier_envois_accueil_public(&self, limite: i64) -> Result<usize, EntDbError> {
        let mut lignes: Vec<(Uuid, Uuid, String, String, String, Option<String>)> = Vec::new();
        for etab in etablissements_systeme(self.pool(), ContexteSysteme::WorkerEnvoi)
            .await
            .map_err(db)?
        {
            let reste = limite - lignes.len() as i64;
            if reste <= 0 {
                break;
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            // Relu au moment de l'envoi : une interdiction posée depuis la mise en file retient le courriel.
            crate::partenariats::retirer_envois_interdits(&mut tx, etab).await?;
            let lot: Vec<(Uuid, Uuid, String, String, String, Option<String>)> = sqlx::query_as(
                "UPDATE ent_accueil_public_envoi
                    SET tentatives = tentatives + 1,
                        prochain_essai = now() + make_interval(mins => 5 * (tentatives + 1))
                  WHERE etablissement_id = $2
                    AND id IN (SELECT id FROM ent_accueil_public_envoi
                                WHERE etablissement_id = $2 AND statut = 'a_envoyer' AND prochain_essai <= now()
                                ORDER BY prochain_essai LIMIT $1 FOR UPDATE SKIP LOCKED)
              RETURNING id, etablissement_id, destinataire, sujet, corps, ics",
            )
            .bind(reste)
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            commit(tx).await?;
            lignes.extend(lot);
        }
        let mut envoyes = 0;
        for (id, etab, to, subject, body_text, ics) in lignes {
            let attachments = ics
                .map(|i| {
                    vec![MailAttachment {
                        filename: "rendez-vous.ics".into(),
                        mime: "text/calendar; charset=utf-8".into(),
                        bytes: i.into_bytes(),
                    }]
                })
                .unwrap_or_default();
            let r = self
                .mailer()
                .send(OutgoingMail {
                    to,
                    subject,
                    body_text,
                    attachments,
                })
                .await;
            let ok = matches!(r, Ok(ref recu) if self.envoi_reussi(recu));
            if ok {
                envoyes += 1;
            } else {
                tracing::warn!("accueil public : message non envoyé");
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "UPDATE ent_accueil_public_envoi
                    SET statut = CASE WHEN $3 THEN 'envoye' WHEN tentatives >= $4 THEN 'echec' ELSE statut END,
                        destinataire = CASE WHEN $3 OR tentatives >= $4 THEN '' ELSE destinataire END,
                        sujet = CASE WHEN $3 OR tentatives >= $4 THEN '' ELSE sujet END,
                        ics = CASE WHEN $3 OR tentatives >= $4 THEN NULL ELSE ics END,
                        envoye_le = CASE WHEN $3 THEN now() END,
                        corps = CASE WHEN $3 OR tentatives >= $4 THEN '' ELSE corps END
                  WHERE id = $1 AND etablissement_id = $2",
            )
            .bind(id)
            .bind(etab)
            .bind(ok)
            .bind(ESSAIS_MAX)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            commit(tx).await?;
        }
        Ok(envoyes)
    }

    /// Efface ce qui a dépassé sa durée de conservation (réglée par direction et par édition), les liens périmés et
    /// les messages traités depuis plus de 30 jours. Le dossier d'inscription n'est pas touché.
    pub async fn purger_accueil_public(&self) -> Result<u64, EntDbError> {
        const PURGES: [&str; 7] = [
            "DELETE FROM ent_rdv_insc r USING ent_rdv_insc_direction d
              WHERE r.etablissement_id = $1 AND d.etablissement_id = r.etablissement_id AND d.id = r.direction_id
                AND r.fin < now() - make_interval(months => d.conservation_mois)",
            "DELETE FROM ent_po_visite v USING ent_po_edition e
              WHERE v.etablissement_id = $1 AND e.etablissement_id = v.etablissement_id AND e.id = v.edition_id
                AND e.jour < (now() - make_interval(months => e.conservation_mois))::date",
            "DELETE FROM ent_po_affectation a USING ent_po_creneau c, ent_po_edition e
              WHERE a.etablissement_id = $1 AND c.etablissement_id = a.etablissement_id AND c.id = a.creneau_id
                AND e.etablissement_id = c.etablissement_id AND e.id = c.edition_id
                AND e.jour < (now() - make_interval(months => e.conservation_mois))::date",
            "DELETE FROM ent_accueil_public_jeton j
              WHERE j.etablissement_id = $1 AND (j.expire_le < now()
                 OR (j.objet = 'rdv' AND NOT EXISTS (SELECT 1 FROM ent_rdv_insc r
                        WHERE r.etablissement_id = j.etablissement_id AND r.id = j.objet_id))
                 OR (j.objet = 'visite' AND NOT EXISTS (SELECT 1 FROM ent_po_visite v
                        WHERE v.etablissement_id = j.etablissement_id AND v.id = j.objet_id)))",
            "DELETE FROM ent_evt_invite i USING ent_agenda_evenement v
              WHERE i.etablissement_id = $1 AND i.personne_id IS NULL AND v.etablissement_id = i.etablissement_id
                AND v.id = i.evenement_id AND v.fin < now() - interval '60 days'",
            "DELETE FROM ent_inv_evenement
              WHERE etablissement_id = $1 AND fin < now() - make_interval(months => conservation_mois)",
            "DELETE FROM ent_accueil_public_envoi
              WHERE etablissement_id = $1 AND statut <> 'a_envoyer' AND cree_le < now() - interval '30 days'",
        ];
        let mut total = 0;
        let contexte = ContexteSysteme::JobPlanifie("purge_accueil_public");
        for etab in etablissements_systeme(self.pool(), contexte)
            .await
            .map_err(db)?
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            for requete in PURGES {
                total += sqlx::query(requete)
                    .bind(etab)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?
                    .rows_affected();
            }
            commit(tx).await?;
        }
        Ok(total)
    }
}

/// Trace au journal d'audit, dans la transaction du geste. Libellé sans donnée personnelle.
pub(crate) async fn tracer(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    action: &str,
    libelle: &str,
) -> Result<(), EntDbError> {
    crate::eleve_confidentialite::journaliser_tx(
        conn,
        etab,
        None,
        acteur,
        "inscriptions",
        action,
        libelle,
        role,
        chrono::Utc::now(),
    )
    .await
    .map(|_| ())
}
