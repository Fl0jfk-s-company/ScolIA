//! Messagerie, lot M10e (`docs/socles/16_MESSAGERIE.md` §10.2, §14, MSG-227, MSG-231, MSG-232, R-M24, R-M46, R-M53) :
//! supervision motivée, export pour plainte ou réquisition, journal des accès sensibles.
//!
//! * **Supervision** : direction ou référent désigné, motif écrit, 24 heures, journalisée à l'ouverture et à chaque
//!   lecture. Refusée tant que l'établissement n'a pas attesté que sa charte contient la clause (R-M53), sur un fil C3, et
//!   sur un fil interne marqué « personnel » (R-M46). Elle ne pose **jamais** d'accusé de lecture ni de participation.
//! * **Export** : direction, fil **gelé** au préalable, motif et référence ; PDF horodaté avec l'empreinte de chaque
//!   message ; l'empreinte du document est au journal.

use chrono::{DateTime, Utc};
use ent_auth::Role;
use ent_events::types;
use ent_pdf::{rendre_lignes, DateHeure, Meta};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::DomainError;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::MsgFilIntrouvable)
}

/// Durée d'une supervision (R-M24).
pub const SUPERVISION_HEURES: i32 = 24;

#[derive(Debug, Clone, Serialize)]
pub struct CharteSupervision {
    pub reference: String,
    pub attestee_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SupervisionOuverte {
    pub id: Uuid,
    pub expire_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MessageSupervise {
    pub id: Uuid,
    pub auteur: String,
    pub corps: String,
    pub envoye_le: DateTime<Utc>,
    /// `auteur` ou `etablissement` si le message est retiré (son contenu reste lisible ici).
    pub retire_par: Option<String>,
    pub pieces: i64,
    pub empreinte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilSupervise {
    pub fil_id: Uuid,
    pub sujet: String,
    pub expire_le: DateTime<Utc>,
    pub messages: Vec<MessageSupervise>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct EntreeJournalSensible {
    pub id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub acteur: String,
    pub fil_id: Uuid,
    pub nature: String,
    pub motif: Option<String>,
    pub reference: Option<String>,
    pub expire_le: Option<DateTime<Utc>>,
    pub empreinte: Option<String>,
}

/// Ce que la supervision et l'export doivent savoir d'un fil.
struct FilSensible {
    sujet: String,
    etat: String,
    c3: bool,
    personnel: bool,
}

async fn fil_sensible(
    conn: &mut PgConnection,
    etab: Uuid,
    fil: Uuid,
) -> Result<FilSensible, EntDbError> {
    let ligne: Option<(String, String, bool, bool)> = sqlx::query_as(
        "SELECT f.sujet, f.etat,
                f.sensibilite = 'C3' OR EXISTS (SELECT 1 FROM ent_msg_participant p JOIN ent_msg_boite b
                    ON b.etablissement_id = p.etablissement_id AND b.id = p.boite_id
                  WHERE p.etablissement_id = f.etablissement_id AND p.fil_id = f.id AND b.sensibilite = 'C3'),
                f.personnel_marque_le IS NOT NULL
           FROM ent_msg_fil f WHERE f.etablissement_id = $1 AND f.id = $2",
    )
    .bind(etab)
    .bind(fil)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (sujet, etat, c3, personnel) = ligne.ok_or_else(introuvable)?;
    Ok(FilSensible {
        sujet,
        etat,
        c3,
        personnel,
    })
}

/// Messages d'un fil, retirés compris (preuve) ; les messages différés non remis restent hors champ.
async fn messages_complets(
    conn: &mut PgConnection,
    etab: Uuid,
    fil: Uuid,
) -> Result<Vec<MessageSupervise>, EntDbError> {
    sqlx::query_as(
        "SELECT m.id, coalesce(u.display_name, 'Compte supprimé') AS auteur, m.corps, m.created_at AS envoye_le,
                m.retrait_par AS retire_par,
                (SELECT count(*) FROM ent_msg_piece p WHERE p.etablissement_id = m.etablissement_id AND p.message_id = m.id) AS pieces,
                m.empreinte
           FROM ent_msg m LEFT JOIN ent_user u ON u.id = m.auteur_user_id
          WHERE m.etablissement_id = $1 AND m.fil_id = $2
            AND (m.remise_prevue_le IS NULL OR m.remise_prevue_le <= now())
          ORDER BY m.created_at, m.id",
    )
    .bind(etab)
    .bind(fil)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn charte_en_vigueur(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Option<CharteSupervision>, EntDbError> {
    let ligne: Option<(String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT reference, attestee_le FROM ent_msg_charte_supervision
          WHERE etablissement_id = $1 AND retiree_le IS NULL",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(ligne.map(|(reference, attestee_le)| CharteSupervision {
        reference,
        attestee_le,
    }))
}

#[allow(clippy::too_many_arguments)]
async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    fil: Uuid,
    acteur: Uuid,
    nature: &str,
    motif: Option<&str>,
    reference: Option<&str>,
    ouverture: Option<Uuid>,
    empreinte: Option<&str>,
) -> Result<(Uuid, Option<DateTime<Utc>>), EntDbError> {
    let id = Uuid::new_v4();
    let (expire,): (Option<DateTime<Utc>>,) = sqlx::query_as(
        "INSERT INTO ent_msg_journal_sensible
            (id, etablissement_id, fil_id, acteur_user_id, nature, motif, reference, ouverture_id, expire_le, empreinte)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                 CASE WHEN $5 = 'supervision_ouverte' THEN clock_timestamp() + make_interval(hours => $9) END, $10)
         RETURNING expire_le",
    )
    .bind(id)
    .bind(etab)
    .bind(fil)
    .bind(acteur)
    .bind(nature)
    .bind(motif)
    .bind(reference)
    .bind(ouverture)
    .bind(SUPERVISION_HEURES)
    .bind(empreinte)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok((id, expire))
}

impl PgEnt {
    /// Peut superviser : direction, ou personnel désigné référent de la supervision.
    async fn exiger_superviseur(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if matches!(parsed, Role::Admin | Role::Direction) {
            return Ok(());
        }
        if parsed.is_staff() && self.est_referent_nature(etab, user, "supervision").await? {
            return Ok(());
        }
        Err(EntDbError::Forbidden)
    }

    pub async fn charte_supervision_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Option<CharteSupervision>, EntDbError> {
        if !Role::parse(role).is_some_and(Role::is_staff) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        charte_en_vigueur(&mut tx, etab).await
    }

    /// R-M53 : la direction atteste (référence de la version) ou retire l'attestation (`None`).
    pub async fn attester_charte_supervision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        reference: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_msg(role).await?;
        let reference = reference.map(str::trim);
        if reference.is_some_and(|r| !(3..=200).contains(&r.chars().count())) {
            return Err(EntDbError::SaisieInvalide(
                "la référence de la charte fait entre 3 et 200 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_msg_charte_supervision SET retiree_le = now(), retiree_par_user_id = $2
              WHERE etablissement_id = $1 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(r) = reference {
            sqlx::query(
                "INSERT INTO ent_msg_charte_supervision (id, etablissement_id, reference, attestee_par_user_id)
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(r)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// MSG-227 : ouvre une supervision motivée de 24 heures sur un fil.
    pub async fn ouvrir_supervision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<SupervisionOuverte, EntDbError> {
        self.exiger_superviseur(etab, actor, role).await?;
        let motif = motif.trim();
        if !(10..=1000).contains(&motif.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "le motif écrit fait entre 10 et 1000 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if charte_en_vigueur(&mut tx, etab).await?.is_none() {
            return Err(EntDbError::ConflitDossier(
                "la supervision attend que la direction atteste la clause dans la charte de l'établissement",
            ));
        }
        let fil = fil_sensible(&mut tx, etab, fil_id).await?;
        // C3 et « personnel » : même refus, sans dire lequel.
        if fil.c3 || fil.personnel {
            return Err(EntDbError::Forbidden);
        }
        let (id, expire) = journaliser(
            &mut tx,
            etab,
            fil_id,
            actor,
            "supervision_ouverte",
            Some(motif),
            None,
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.publier_protection(
            etab,
            types::MESSAGERIE_SUPERVISION_OUVERTE,
            fil_id,
            actor,
            json!({ "supervision": id }),
        )
        .await?;
        Ok(SupervisionOuverte {
            id,
            expire_le: expire.unwrap_or_else(Utc::now),
        })
    }

    /// Lit le fil d'une supervision en cours, par la personne qui l'a ouverte ; chaque lecture est journalisée. Ni accusé
    /// de lecture ni participation.
    pub async fn lire_supervision_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        supervision: Uuid,
    ) -> Result<FilSupervise, EntDbError> {
        self.exiger_superviseur(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouverture: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT fil_id, expire_le FROM ent_msg_journal_sensible
              WHERE etablissement_id = $1 AND id = $2 AND acteur_user_id = $3 AND nature = 'supervision_ouverte'
                AND expire_le > clock_timestamp()",
        )
        .bind(etab)
        .bind(supervision)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((fil_id, expire_le)) = ouverture else {
            return Err(introuvable());
        };
        let fil = fil_sensible(&mut tx, etab, fil_id).await?;
        if fil.c3 || fil.personnel || charte_en_vigueur(&mut tx, etab).await?.is_none() {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            fil_id,
            actor,
            "supervision_lue",
            None,
            None,
            Some(supervision),
            None,
        )
        .await?;
        let messages = messages_complets(&mut tx, etab, fil_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(FilSupervise {
            fil_id,
            sujet: fil.sujet,
            expire_le,
            messages,
        })
    }

    /// MSG-232 : journal des supervisions et des exports (direction).
    pub async fn journal_sensible_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<EntreeJournalSensible>, EntDbError> {
        self.exiger_direction_msg(role).await?;
        sqlx::query_as(
            "SELECT j.id, j.cree_le, coalesce(u.display_name, 'Compte supprimé') AS acteur, j.fil_id, j.nature, j.motif,
                    j.reference, j.expire_le, j.empreinte
               FROM ent_msg_journal_sensible j LEFT JOIN ent_user u ON u.id = j.acteur_user_id
              WHERE j.etablissement_id = $1 ORDER BY j.cree_le DESC, j.id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)
    }

    /// MSG-231 : PDF d'un fil gelé pour une plainte ou une réquisition (direction).
    pub async fn exporter_fil_plainte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fil_id: Uuid,
        motif: &str,
        reference: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let (motif, reference) = (motif.trim(), reference.trim());
        if !(10..=1000).contains(&motif.chars().count())
            || !(3..=200).contains(&reference.chars().count())
        {
            return Err(EntDbError::SaisieInvalide(
                "un motif (10 à 1000 caractères) et une référence (3 à 200) sont attendus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fil = fil_sensible(&mut tx, etab, fil_id).await?;
        if fil.c3 {
            return Err(EntDbError::Forbidden);
        }
        if fil.etat != "gele" {
            return Err(EntDbError::ConflitDossier(
                "gelez la conversation avant de l'exporter",
            ));
        }
        let messages = messages_complets(&mut tx, etab, fil_id).await?;
        let maintenant: DateTime<Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let mut pdf = rendre_export(&fil.sujet, fil_id, maintenant, motif, reference, &messages);
        // Avec des pièces jointes : une archive (le PDF et les fichiers) ; sans pièce, le PDF seul. Les octets vivent au
        // stockage objet (l'ancienne colonne `contenu` reste vide) ; on joint l'original, seulement s'il est analysé sain.
        let pieces: Vec<(String, String, Option<String>, Option<String>, Option<Vec<u8>>)> = sqlx::query_as(
            "SELECT p.nom, p.etat, p.storage_key, p.sha256, p.contenu FROM ent_msg_piece p
               JOIN ent_msg m ON m.etablissement_id = p.etablissement_id AND m.id = p.message_id
              WHERE p.etablissement_id = $1 AND p.fil_id = $2
                AND (m.remise_prevue_le IS NULL OR m.remise_prevue_le <= now())
              ORDER BY m.created_at, p.created_at, p.id",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if !pieces.is_empty() {
            let mut entrees = vec![("conversation.pdf".to_string(), pdf)];
            let mut absentes = Vec::new();
            for (i, (nom, etat, cle, sha, contenu)) in pieces.into_iter().enumerate() {
                let nom: String = nom.chars().map(|c| if c.is_control() || c == '/' || c == '\\' { '_' } else { c }).collect();
                let nom = format!("{:03}_{nom}", i + 1);
                // `contenu` NULL : pièce détruite par la conservation.
                let octets = match (etat.as_str(), contenu, cle) {
                    ("saine", Some(_), Some(cle)) if cle.starts_with(&format!("{etab}/messages/")) && !cle.contains("..") => {
                        Some(self.lire_objet_empreinte(etab, &cle, sha.as_deref()).await?)
                    }
                    ("saine", Some(c), None) if !c.is_empty() => Some(c),
                    _ => None,
                };
                match octets {
                    Some(o) => entrees.push((format!("pieces/{nom}"), o)),
                    None => absentes.push(format!("{nom} : {}", match etat.as_str() {
                        "saine" => "détruite ou introuvable",
                        "en_quarantaine" => "en cours d'analyse",
                        _ => "refusée à l'analyse",
                    })),
                }
            }
            if !absentes.is_empty() {
                entrees.push(("pieces_non_jointes.txt".to_string(), absentes.join("\n").into_bytes()));
            }
            pdf = ent_object::zip::ecrire(&entrees)
                .ok_or(EntDbError::SaisieInvalide("la conversation est trop volumineuse pour être exportée"))?;
        }
        let empreinte = format!("{:x}", Sha256::digest(&pdf));
        journaliser(
            &mut tx,
            etab,
            fil_id,
            actor,
            "export_plainte",
            Some(motif),
            Some(reference),
            None,
            Some(&empreinte),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.publier_protection(
            etab,
            types::MESSAGERIE_EXPORT_REALISE,
            fil_id,
            actor,
            json!({ "empreinte": empreinte }),
        )
        .await?;
        Ok(pdf)
    }
}

fn rendre_export(
    sujet: &str,
    fil_id: Uuid,
    le: DateTime<Utc>,
    motif: &str,
    reference: &str,
    messages: &[MessageSupervise],
) -> Vec<u8> {
    use chrono::{Datelike, Timelike};
    let horodatage = |d: DateTime<Utc>| d.format("%d/%m/%Y %H:%M:%S UTC").to_string();
    let mut l = vec![
        "Export d'une conversation".to_string(),
        format!("Sujet : {sujet}"),
        format!("Identifiant : {fil_id}"),
        format!("Produit le {}", horodatage(le)),
        format!("Référence : {reference}"),
        format!("Motif : {motif}"),
        format!("Messages : {}", messages.len()),
        "---".to_string(),
    ];
    for m in messages {
        l.push(String::new());
        l.push(format!("{} — {}", horodatage(m.envoye_le), m.auteur));
        if let Some(r) = &m.retire_par {
            l.push(format!(
                "(retiré par {})",
                if r == "auteur" {
                    "son auteur"
                } else {
                    "l'établissement"
                }
            ));
        }
        l.extend(m.corps.lines().map(str::to_string));
        if m.pieces > 0 {
            l.push(format!("Pièces jointes conservées : {}", m.pieces));
        }
        l.push(format!("Empreinte SHA-256 : {}", m.empreinte));
    }
    let meta = Meta {
        titre: "Export d'une conversation".to_string(),
        auteur: "ScolIA".to_string(),
        creation: Some(DateHeure {
            an: le.year().clamp(1, 9999) as u16,
            mois: le.month() as u8,
            jour: le.day() as u8,
            heure: le.hour() as u8,
            minute: le.minute() as u8,
            seconde: le.second() as u8,
        }),
    };
    rendre_lignes(
        meta,
        "ScolIA — correspondance privée, diffusion réservée à la procédure",
        &l,
    )
}
