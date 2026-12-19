//! Paiements (socle 25) : signature par passkey **générique** d'un texte lié à un objet (`iban` de remboursement
//! sur IBAN saisi). Même mécanique que la signature du mandat (lot P2) : défi tiré par le serveur, lié au texte, à
//! l'intention, au signataire et à un nonce ; **à usage unique** (brûlé avant toute vérification), cinq minutes ; vérification
//! utilisateur exigée ; compteur appliqué ; preuve **ajoutée une fois** (déclencheur d'ajout seul) et recalculable.
//! Tables : `ent_pay_signature_defi`, `ent_pay_signature_preuve` (migration 5516).

use chrono::{DateTime, Duration, Utc};
use ent_auth::PublicKeyCredential;
use ent_types::paiements_virements::DefiSignatureDto;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents_signature::{lien_defi, nonce_aleatoire, sha256_hex};
use crate::finances::{conflit, db, introuvable, invalide};
use crate::passkey_repo::{CounterOutcome, PgPasskeyRepo};
use crate::service::{EntDbError, PgEnt};

const DEFI_MINUTES: i64 = 5;

/// Défi consommé et assertion vérifiée : de quoi écrire la preuve, une fois le texte recomparé.
pub(crate) struct SignatureVerifiee {
    pub texte_version: String,
    pub texte_sha256: String,
    pub intention_sha256: String,
    pub nonce: String,
    pub defi_webauthn: String,
    pub lien_sha256: String,
    pub credential_id: String,
    pub client_data: String,
    pub authenticator_data: String,
    pub assertion_signature: String,
}

fn credential_en_texte(
    c: &PublicKeyCredential,
) -> Result<(String, String, String, String), EntDbError> {
    let v = serde_json::to_value(c).map_err(|_| invalide("assertion illisible"))?;
    let s = |p: &str| v.pointer(p).and_then(|x| x.as_str()).map(str::to_string);
    match (
        s("/id"),
        s("/response/clientDataJSON"),
        s("/response/authenticatorData"),
        s("/response/signature"),
    ) {
        (Some(i), Some(c), Some(d), Some(g)) => Ok((i, c, d, g)),
        _ => Err(invalide("assertion illisible")),
    }
}

/// Haché du texte signé : texte lu + éventuelle empreinte (HMAC d'un IBAN) qui ne s'affiche jamais.
pub(crate) fn haché(texte: &str, empreinte: Option<&str>) -> String {
    match empreinte {
        Some(e) => sha256_hex(format!("{texte}\nempreinte:{e}").as_bytes()),
        None => sha256_hex(texte.as_bytes()),
    }
}

impl PgEnt {
    /// Ouvre un défi de signature pour `actor` sur `texte` (déjà construit côté serveur, jamais fourni par le client).
    pub(crate) async fn signature_demarrer(
        &self,
        etab: Uuid,
        actor: Uuid,
        objet_type: &str,
        objet_id: Uuid,
        texte_version: &str,
        texte: &str,
        texte_sha: &str,
        intention: &str,
    ) -> Result<DefiSignatureDto, EntDbError> {
        let passkeys = PgPasskeyRepo::new(self.pool().clone())
            .list_passkeys(actor)
            .await
            .map_err(|_| EntDbError::Domain(domain_eleve::DomainError::Infrastructure))?;
        if passkeys.is_empty() {
            return Err(conflit(
                "aucune passkey enregistrée : enregistrez-en une dans votre espace sécurité",
            ));
        }
        let (rcr, etat) = self.passkey_engine()?.start_authentication(&passkeys)?;
        let options = serde_json::to_value(&rcr).map_err(|_| invalide("défi illisible"))?;
        let defi_webauthn = options
            .pointer("/publicKey/challenge")
            .and_then(|c| c.as_str())
            .ok_or_else(|| invalide("défi illisible"))?
            .to_string();
        let etat_txt = serde_json::to_string(&etat).map_err(|_| invalide("défi illisible"))?;
        let isha = sha256_hex(intention.as_bytes());
        let nonce = nonce_aleatoire();
        let lien = lien_defi(&defi_webauthn, texte_sha, actor, &isha, &nonce);
        let defi_id = Uuid::new_v4();
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "INSERT INTO ent_pay_signature_defi (id, etablissement_id, objet_type, objet_id, signataire_user_id, texte_version,
                                                 texte_sha256, intention_texte, intention_sha256, nonce, defi_webauthn,
                                                 etat_webauthn, lien_sha256, expire_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(defi_id)
        .bind(etab)
        .bind(objet_type)
        .bind(objet_id)
        .bind(actor)
        .bind(texte_version)
        .bind(texte_sha)
        .bind(intention)
        .bind(&isha)
        .bind(&nonce)
        .bind(&defi_webauthn)
        .bind(&etat_txt)
        .bind(&lien)
        .bind(Utc::now() + Duration::minutes(DEFI_MINUTES))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(DefiSignatureDto {
            defi_id,
            options,
            texte: texte.to_string(),
            texte_sha256: texte_sha.to_string(),
            intention: intention.to_string(),
        })
    }

    /// Brûle le défi (transaction propre, validée quoi qu'il arrive ensuite), vérifie l'assertion hors transaction et applique
    /// le compteur. Le **texte** doit encore être recomparé par l'appelant avant d'écrire la preuve.
    pub(crate) async fn signature_verifier(
        &self,
        etab: Uuid,
        actor: Uuid,
        objet_type: &str,
        objet_id: Uuid,
        defi_id: Uuid,
        credential: &PublicKeyCredential,
    ) -> Result<SignatureVerifiee, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let d = sqlx::query(
            "SELECT signataire_user_id, texte_version, texte_sha256, intention_sha256, nonce, defi_webauthn, etat_webauthn,
                    lien_sha256, consomme_le, (expire_le > now()) AS vivant
               FROM ent_pay_signature_defi WHERE etablissement_id = $1 AND id = $2 AND objet_type = $3 AND objet_id = $4 FOR UPDATE",
        )
        .bind(etab)
        .bind(defi_id)
        .bind(objet_type)
        .bind(objet_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let signataire: Uuid = d.get("signataire_user_id");
        let consomme: Option<DateTime<Utc>> = d.get("consomme_le");
        let vivant: bool = d.get("vivant");
        if signataire != actor {
            return Err(EntDbError::Forbidden);
        }
        if consomme.is_some() || !vivant {
            return Err(conflit("défi expiré ou déjà utilisé : recommencez"));
        }
        sqlx::query("UPDATE ent_pay_signature_defi SET consomme_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(defi_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let etat_txt: String = d.get("etat_webauthn");
        let out = (
            d.get::<String, _>("texte_version"),
            d.get::<String, _>("texte_sha256"),
            d.get::<String, _>("intention_sha256"),
            d.get::<String, _>("nonce"),
            d.get::<String, _>("defi_webauthn"),
            d.get::<String, _>("lien_sha256"),
        );
        tx.commit().await.map_err(db)?;
        let etat: ent_auth::PasskeyAuthentication = serde_json::from_str(&etat_txt)
            .map_err(|_| EntDbError::Passkey(ent_auth::PasskeyError::BadState))?;
        let resultat = self
            .passkey_engine()?
            .finish_authentication(credential, &etat)?;
        match PgPasskeyRepo::new(self.pool().clone())
            .apply_authentication(&resultat)
            .await
            .map_err(|_| EntDbError::Domain(domain_eleve::DomainError::Infrastructure))?
        {
            CounterOutcome::Regressed { .. } => {
                return Err(EntDbError::Passkey(
                    ent_auth::PasskeyError::PossibleCompromise,
                ))
            }
            CounterOutcome::Unknown => {
                return Err(EntDbError::Passkey(ent_auth::PasskeyError::AuthFinish))
            }
            CounterOutcome::Updated | CounterOutcome::Unchanged => {}
        }
        let (cid, client, auth, sig) = credential_en_texte(credential)?;
        Ok(SignatureVerifiee {
            texte_version: out.0,
            texte_sha256: out.1,
            intention_sha256: out.2,
            nonce: out.3,
            defi_webauthn: out.4,
            lien_sha256: out.5,
            credential_id: cid,
            client_data: client,
            authenticator_data: auth,
            assertion_signature: sig,
        })
    }
}

/// Écrit la preuve (ajout seul). L'appelant a recomparé `texte_signe` au haché du défi.
pub(crate) async fn ecrire_preuve(
    conn: &mut PgConnection,
    etab: Uuid,
    objet_type: &str,
    objet_id: Uuid,
    signataire: Uuid,
    texte_signe: &str,
    v: &SignatureVerifiee,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_pay_signature_preuve (id, etablissement_id, objet_type, objet_id, signataire_user_id, texte_version,
                texte_signe, texte_sha256, intention_sha256, lien_sha256, nonce, defi_webauthn, credential_id, client_data,
                authenticator_data, assertion_signature)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)",
    )
    .bind(id)
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .bind(signataire)
    .bind(&v.texte_version)
    .bind(texte_signe)
    .bind(&v.texte_sha256)
    .bind(&v.intention_sha256)
    .bind(&v.lien_sha256)
    .bind(&v.nonce)
    .bind(&v.defi_webauthn)
    .bind(&v.credential_id)
    .bind(&v.client_data)
    .bind(&v.authenticator_data)
    .bind(&v.assertion_signature)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(id)
}
