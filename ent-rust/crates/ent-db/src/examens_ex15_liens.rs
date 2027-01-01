//! Socle 38, EX15 : réponse à une cérémonie **sans compte**, par lien nominatif (R-EX30, EXA-444). Pour l'ancien élève majeur ou
//! émancipé, à sa propre adresse ; pour un mineur, à un titulaire de l'autorité parentale sans compte.
//!
//! Le lien ne montre que l'établissement et l'échéance. Le titre de la cérémonie et le prénom n'apparaissent qu'après le code à
//! six chiffres envoyé à l'adresse de la fiche personne (jamais à une adresse fournie par l'appelant). Jeton et code sont
//! dérivés sous le secret serveur ; les droits sont relus à chaque appel.

use chrono::{DateTime, Duration, Utc};
use ent_mail::OutgoingMail;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::eleve_photo::majeur_ou_emancipe_tx;
use crate::examens_ex12::aujourdhui;
use crate::inscriptions_accords::nom_etablissement_tx;
use crate::orientation_liens::{base_publique, deriver, egaux};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const LIEN_VALIDITE_JOURS: i64 = 30;
const CODE_VALIDITE_MIN: i64 = 30;
const CODE_ESSAIS_MAX: i16 = 5;
const CODES_PAR_LIEN_MAX: i16 = 10;

#[derive(Debug, Clone, Deserialize)]
pub struct JetonCeremonie {
    pub jeton: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CodeCeremonie {
    pub jeton: String,
    pub code: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReponseCeremonieLien {
    pub jeton: String,
    pub code: String,
    /// `confirmee` ou `declinee`.
    pub presence: String,
    /// Accord du responsable d'un mineur pour figurer sur une liste publiée.
    pub accord: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LienCeremoniePublic {
    pub etablissement: String,
    pub expire_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InvitationParLien {
    pub prenom: String,
    pub titre: String,
    pub a_lieu_le: DateTime<Utc>,
    pub lieu: Option<String>,
    pub presence: String,
    /// Vrai quand la réponse est celle d'un responsable d'un mineur (l'accord lui est demandé).
    pub pour_responsable: bool,
    pub accord: bool,
}

struct Lien {
    ceremonie: Uuid,
    eleve: Uuid,
    personne: Uuid,
    expire_le: DateTime<Utc>,
    email: String,
    majeur: bool,
    code_compteur: i16,
    code_expire_le: Option<DateTime<Utc>>,
    code_essais: i16,
}

fn invalide() -> EntDbError {
    refus(RefusMetier::Invalide, "lien invalide ou expiré")
}

fn jeton_de(id: Uuid) -> Result<String, EntDbError> {
    deriver("exa-cer-lien-v1", id.as_bytes())
}

fn code_de(id: Uuid, compteur: i16) -> Result<String, EntDbError> {
    let mut m = id.as_bytes().to_vec();
    m.extend_from_slice(&compteur.to_be_bytes());
    let h = deriver("exa-cer-code-v1", &m)?;
    let n = u32::from_str_radix(&h[..8], 16).map_err(|_| invalide())?;
    Ok(format!("{:06}", n % 1_000_000))
}

/// Qui peut répondre pour cet élève sans compte : (personne, courriel). Majeur : lui-même, sans compte ; mineur : les titulaires
/// sans compte.
async fn destinataires(conn: &mut PgConnection, etab: Uuid, eleve: Uuid, majeur: bool) -> Result<Vec<(Uuid, String)>, EntDbError> {
    let sql = if majeur {
        "SELECT p.id, btrim(p.email) FROM ent_personne p
          WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.user_id IS NULL AND coalesce(btrim(p.email), '') <> ''
            AND NOT EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = p.etablissement_id AND c.eleve_id = p.eleve_id AND c.user_id IS NOT NULL)
          ORDER BY p.id LIMIT 1"
    } else {
        "SELECT p.id, btrim(p.email) FROM ent_eleve_lien_famille_sollicitable l
           JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale AND l.user_id IS NULL AND p.user_id IS NULL
            AND coalesce(btrim(p.email), '') <> '' ORDER BY p.id"
    };
    sqlx::query_as(sql).bind(etab).bind(eleve).fetch_all(conn).await.map_err(db)
}

impl PgEnt {
    /// Envoie les liens aux invités sans compte d'une cérémonie convoquée ; rend le nombre de courriels partis. Un lien encore
    /// valable déjà envoyé n'est pas renvoyé.
    pub async fn examens_ceremonie_liens_envoyer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, ceremonie: Uuid) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !self.mailer().is_ready() {
            return Err(refus(RefusMetier::Conflit, "La messagerie n'est pas configurée."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, a_lieu_le): (String, DateTime<Utc>) = sqlx::query_as("SELECT etat, a_lieu_le FROM ent_exa_ceremonie WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(ceremonie).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let maintenant = Utc::now();
        if etat != "convoquee" || a_lieu_le <= maintenant {
            return Err(refus(RefusMetier::Conflit, "Les liens partent pour une cérémonie convoquée et à venir."));
        }
        let expire = a_lieu_le.min(maintenant + Duration::days(LIEN_VALIDITE_JOURS));
        let nom = nom_etablissement_tx(&mut tx, etab).await?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let invites: Vec<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_exa_ceremonie_invite WHERE etablissement_id = $1 AND ceremonie_id = $2 ORDER BY ajoute_le, id LIMIT 2000")
            .bind(etab).bind(ceremonie).fetch_all(&mut *tx).await.map_err(db)?;
        let mut envois = Vec::new();
        for eleve in invites {
            let majeur = majeur_ou_emancipe_tx(&mut tx, etab, eleve, jour).await?;
            for (personne, email) in destinataires(&mut tx, etab, eleve, majeur).await? {
                let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_ceremonie_lien WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3 AND personne_id = $4
                                                     AND envoye_le IS NOT NULL AND annule_le IS NULL AND expire_le > now())")
                    .bind(etab).bind(ceremonie).bind(eleve).bind(personne).fetch_one(&mut *tx).await.map_err(db)?;
                if deja {
                    continue;
                }
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_exa_ceremonie_lien (id, etablissement_id, ceremonie_id, eleve_id, personne_id, expire_le, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
                    .bind(id).bind(etab).bind(ceremonie).bind(eleve).bind(personne).bind(expire).bind(acteur).execute(&mut *tx).await.map_err(db)?;
                // Le jeton est dans le fragment : il n'atteint ni les journaux du serveur ni un en-tête « Referer ».
                let url = format!("{}/web/ceremonie-lien#l={id}&j={}", base_publique().trim_end_matches('/'), jeton_de(id)?);
                envois.push((id, OutgoingMail {
                    to: email,
                    subject: format!("{nom} : votre invitation"),
                    body_text: format!("Bonjour,\n\nL'établissement vous invite à une cérémonie. Répondez par ce lien personnel, valable jusqu'au {} : {url}\n\n\
                                        Un code vous sera envoyé à cette adresse. Ne transférez pas ce message. Si vous n'êtes pas concerné(e), ignorez-le.",
                                       domain_eleve::horloge::date_paris(expire).format("%d/%m/%Y")),
                    attachments: Vec::new(),
                }));
            }
        }
        tx.commit().await.map_err(db)?;
        let mut partis = 0;
        for (id, mail) in envois {
            let parti = matches!(self.mailer().send(mail).await, Ok(r) if self.envoi_reussi(&r));
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let sql = if parti {
                "UPDATE ent_exa_ceremonie_lien SET envoye_le = now() WHERE etablissement_id = $1 AND id = $2"
            } else {
                "UPDATE ent_exa_ceremonie_lien SET annule_le = now() WHERE etablissement_id = $1 AND id = $2"
            };
            sqlx::query(sql).bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
            tx.commit().await.map_err(db)?;
            partis += usize::from(parti);
        }
        Ok(partis)
    }

    /// Établissement d'un lien (mode souple, quand l'adresse ne le désigne pas).
    pub async fn etablissement_du_lien_ceremonie(&self, id: Uuid) -> Result<Option<Uuid>, EntDbError> {
        sqlx::query_scalar("SELECT etablissement_id FROM ent_exa_ceremonie_lien WHERE id = $1").bind(id).fetch_optional(self.pool()).await.map_err(db)
    }

    /// Contrôle unique des appels sans session : jeton faux, lien expiré ou annulé, cérémonie close, droits perdus donnent la
    /// même réponse.
    async fn exa_lien_actif(&self, conn: &mut PgConnection, etab: Uuid, id: Uuid, jeton: &str) -> Result<Lien, EntDbError> {
        if jeton.len() > 256 || !egaux(&jeton_de(id)?, jeton.trim()) {
            return Err(invalide());
        }
        type L = (Uuid, Uuid, Uuid, DateTime<Utc>, Option<DateTime<Utc>>, i16, Option<DateTime<Utc>>, i16, String);
        let l: Option<L> = sqlx::query_as(
            "SELECT l.ceremonie_id, l.eleve_id, l.personne_id, l.expire_le, l.annule_le, l.code_compteur, l.code_expire_le, l.code_essais, c.etat
               FROM ent_exa_ceremonie_lien l JOIN ent_exa_ceremonie c ON c.etablissement_id = l.etablissement_id AND c.id = l.ceremonie_id
              WHERE l.etablissement_id = $1 AND l.id = $2 FOR UPDATE OF l")
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?;
        let Some((ceremonie, eleve, personne, expire_le, annule, compteur, code_expire, essais, etat)) = l else {
            return Err(invalide());
        };
        if annule.is_some() || expire_le <= Utc::now() || etat != "convoquee" {
            return Err(invalide());
        }
        let jour = aujourdhui(conn, etab).await?;
        let majeur = majeur_ou_emancipe_tx(conn, etab, eleve, jour).await?;
        // Les droits de la personne, relus maintenant (majorité, compte activé, autorité retirée).
        let email = destinataires(conn, etab, eleve, majeur).await?.into_iter().find(|(p, _)| *p == personne).map(|(_, e)| e).ok_or_else(invalide)?;
        let invite: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_ceremonie_invite WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3)")
            .bind(etab).bind(ceremonie).bind(eleve).fetch_one(conn).await.map_err(db)?;
        if !invite {
            return Err(invalide());
        }
        Ok(Lien { ceremonie, eleve, personne, expire_le, email, majeur, code_compteur: compteur, code_expire_le: code_expire, code_essais: essais })
    }

    /// Avant le code : l'établissement et l'échéance, rien d'autre.
    pub async fn examens_lien_ceremonie_consulter(&self, etab: Uuid, id: Uuid, jeton: &str) -> Result<LienCeremoniePublic, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.exa_lien_actif(&mut tx, etab, id, jeton).await?;
        Ok(LienCeremoniePublic { etablissement: nom_etablissement_tx(&mut tx, etab).await?, expire_le: l.expire_le })
    }

    pub async fn examens_lien_ceremonie_code(&self, etab: Uuid, id: Uuid, jeton: &str) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.exa_lien_actif(&mut tx, etab, id, jeton).await?;
        if l.code_compteur >= CODES_PAR_LIEN_MAX {
            return Err(refus(RefusMetier::Conflit, "trop de codes demandés : contactez l'établissement"));
        }
        let compteur = l.code_compteur + 1;
        sqlx::query("UPDATE ent_exa_ceremonie_lien SET code_compteur = $3, code_essais = 0, code_expire_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(compteur).bind(Utc::now() + Duration::minutes(CODE_VALIDITE_MIN)).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mail = OutgoingMail {
            to: l.email,
            subject: "Votre code de vérification".into(),
            body_text: format!("Votre code de vérification : {}\n\nIl est valable {CODE_VALIDITE_MIN} minutes. Ne le communiquez à personne.", code_de(id, compteur)?),
            attachments: Vec::new(),
        };
        match self.mailer().send(mail).await {
            Ok(r) if self.envoi_reussi(&r) => Ok(()),
            _ => Err(refus(RefusMetier::Conflit, "le code n'a pas pu être envoyé : réessayez plus tard")),
        }
    }

    /// Vérifie le code dans la transaction de l'appelant ; un essai raté est compté et conservé.
    async fn exa_lien_ouvrir(&self, etab: Uuid, id: Uuid, jeton: &str, code: &str) -> Result<(TenantTx<'_>, Lien), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.exa_lien_actif(&mut tx, etab, id, jeton).await?;
        let utilisable = l.code_compteur > 0 && l.code_essais < CODE_ESSAIS_MAX && l.code_expire_le.is_some_and(|e| e > Utc::now());
        if utilisable && egaux(&code_de(id, l.code_compteur)?, code.trim()) {
            return Ok((tx, l));
        }
        if utilisable {
            sqlx::query("UPDATE ent_exa_ceremonie_lien SET code_essais = code_essais + 1 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        Err(refus(RefusMetier::Invalide, "code incorrect ou expiré"))
    }

    pub async fn examens_lien_ceremonie_invitation(&self, etab: Uuid, id: Uuid, jeton: &str, code: &str) -> Result<InvitationParLien, EntDbError> {
        let (mut tx, l) = self.exa_lien_ouvrir(etab, id, jeton, code).await?;
        let (prenom, titre, a_lieu_le, lieu, presence, accord): (String, String, DateTime<Utc>, Option<String>, String, bool) = sqlx::query_as(
            "SELECT e.prenom, c.titre, c.a_lieu_le, c.lieu, i.presence, i.accord_responsable
               FROM ent_exa_ceremonie_invite i
               JOIN ent_exa_ceremonie c ON c.etablissement_id = i.etablissement_id AND c.id = i.ceremonie_id
               JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
              WHERE i.etablissement_id = $1 AND i.ceremonie_id = $2 AND i.eleve_id = $3")
            .bind(etab).bind(l.ceremonie).bind(l.eleve).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(InvitationParLien { prenom, titre, a_lieu_le, lieu, presence, pour_responsable: !l.majeur, accord })
    }

    pub async fn examens_lien_ceremonie_repondre(&self, etab: Uuid, id: Uuid, r: ReponseCeremonieLien) -> Result<(), EntDbError> {
        if !["confirmee", "declinee"].contains(&r.presence.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Réponse : confirmée ou déclinée."));
        }
        let (mut tx, l) = self.exa_lien_ouvrir(etab, id, &r.jeton, &r.code).await?;
        sqlx::query("UPDATE ent_exa_ceremonie_invite SET presence = $4 WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3")
            .bind(etab).bind(l.ceremonie).bind(l.eleve).bind(&r.presence).execute(&mut *tx).await.map_err(db)?;
        // L'accord n'est demandé qu'au responsable d'un mineur ; il est daté au nom de sa fiche personne.
        if let (false, Some(accord)) = (l.majeur, r.accord) {
            sqlx::query("UPDATE ent_exa_ceremonie_invite SET accord_responsable = $4, accord_par = CASE WHEN $4 THEN $5 END, accord_le = CASE WHEN $4 THEN now() END
                          WHERE etablissement_id = $1 AND ceremonie_id = $2 AND eleve_id = $3")
                .bind(etab).bind(l.ceremonie).bind(l.eleve).bind(accord).bind(l.personne).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
