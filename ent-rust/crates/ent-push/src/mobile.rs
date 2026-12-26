//! Connecteurs FCM (Android, HTTP v1) et APNs (iOS, jeton ES256). Inactifs tant que les comptes ne sont pas
//! créés et les secrets posés :
//! * FCM : `ENT_FCM_PROJECT`, `ENT_FCM_CLIENT_EMAIL`, `ENT_FCM_PRIVATE_KEY` (clé PEM du compte de service) ;
//! * APNs : `ENT_APNS_KEY_ID`, `ENT_APNS_TEAM_ID`, `ENT_APNS_KEY` (clé `.p8` PEM), `ENT_APNS_TOPIC` (identifiant
//!   de l'application), `ENT_APNS_SANDBOX=1` pour les essais.

use openssl::ec::EcKey;
use openssl::hash::MessageDigest;
use openssl::pkey::{PKey, Private};
use openssl::sign::Signer;

use crate::web::{b64, jeton_es256};
use crate::{json_texte, PushError};

/// Canal de notification Android créé par l'appli (même identifiant que `ScolIAApplication`).
const CANAL_ANDROID: &str = "scolia_general";

fn err(m: impl std::fmt::Display) -> PushError {
    PushError::Provider(m.to_string())
}

fn var(n: &str) -> Option<String> {
    std::env::var(n)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Les secrets PEM sont souvent posés sur une ligne avec des `\n` littéraux.
fn pem(n: &str) -> Option<Vec<u8>> {
    var(n).map(|v| v.replace("\\n", "\n").into_bytes())
}

#[derive(Clone)]
pub struct Fcm {
    projet: String,
    compte: String,
    cle: PKey<Private>,
}

impl Fcm {
    pub fn from_env() -> Option<Self> {
        Some(Self {
            projet: var("ENT_FCM_PROJECT")?,
            compte: var("ENT_FCM_CLIENT_EMAIL")?,
            cle: PKey::private_key_from_pem(&pem("ENT_FCM_PRIVATE_KEY")?).ok()?,
        })
    }

    /// Assertion RS256 échangée contre un jeton d'accès Google.
    fn assertion(&self, maintenant: u64) -> Result<String, PushError> {
        let charge = format!(
            "{{\"iss\":{},\"scope\":\"https://www.googleapis.com/auth/firebase.messaging\",\"aud\":\"https://oauth2.googleapis.com/token\",\"iat\":{},\"exp\":{}}}",
            json_texte(&self.compte),
            maintenant,
            maintenant + 3000
        );
        let a_signer = format!(
            "{}.{}",
            b64(br#"{"alg":"RS256","typ":"JWT"}"#),
            b64(charge.as_bytes())
        );
        let mut s = Signer::new(MessageDigest::sha256(), &self.cle).map_err(err)?;
        s.update(a_signer.as_bytes()).map_err(err)?;
        Ok(format!(
            "{a_signer}.{}",
            b64(&s.sign_to_vec().map_err(err)?)
        ))
    }

    pub(crate) async fn envoyer(
        &self,
        http: &reqwest::Client,
        jeton: &str,
        titre: &str,
        corps: &str,
        donnees: Option<&str>,
        maintenant: u64,
    ) -> Result<u16, PushError> {
        let r = http
            .post("https://oauth2.googleapis.com/token")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(format!(
                "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={}",
                self.assertion(maintenant)?
            ))
            .send()
            .await
            .map_err(|_| err("FCM : authentification injoignable"))?;
        let texte = r.text().await.map_err(|_| err("FCM : réponse illisible"))?;
        let acces = texte
            .split("\"access_token\"")
            .nth(1)
            .and_then(|s| s.split('"').nth(1))
            .ok_or_else(|| err("FCM : jeton d'accès refusé"))?;
        let donnees = donnees.map(|d| format!(",\"data\":{d}")).unwrap_or_default();
        let message = format!(
            "{{\"message\":{{\"token\":{},\"notification\":{{\"title\":{},\"body\":{}}},\"android\":{{\"priority\":\"HIGH\",\"notification\":{{\"channel_id\":\"{CANAL_ANDROID}\"}}}}{donnees}}}}}",
            json_texte(jeton),
            json_texte(titre),
            json_texte(corps)
        );
        let r = http
            .post(format!(
                "https://fcm.googleapis.com/v1/projects/{}/messages:send",
                self.projet
            ))
            .bearer_auth(acces)
            .header("content-type", "application/json")
            .body(message)
            .send()
            .await
            .map_err(|_| err("FCM injoignable"))?;
        Ok(r.status().as_u16())
    }
}

#[derive(Clone)]
pub struct Apns {
    identifiant_cle: String,
    equipe: String,
    sujet: String,
    cle: EcKey<Private>,
    essai: bool,
}

impl Apns {
    pub fn from_env() -> Option<Self> {
        Some(Self {
            identifiant_cle: var("ENT_APNS_KEY_ID")?,
            equipe: var("ENT_APNS_TEAM_ID")?,
            sujet: var("ENT_APNS_TOPIC")?,
            cle: PKey::private_key_from_pem(&pem("ENT_APNS_KEY")?)
                .ok()?
                .ec_key()
                .ok()?,
            essai: var("ENT_APNS_SANDBOX").is_some_and(|v| v == "1"),
        })
    }

    pub(crate) async fn envoyer(
        &self,
        http: &reqwest::Client,
        jeton: &str,
        titre: &str,
        corps: &str,
        donnees: Option<&str>,
        maintenant: u64,
    ) -> Result<u16, PushError> {
        if jeton.is_empty() || !jeton.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(err("APNs : jeton d'appareil invalide"));
        }
        let auth = jeton_es256(
            &self.cle,
            &format!(
                "{{\"alg\":\"ES256\",\"kid\":{}}}",
                json_texte(&self.identifiant_cle)
            ),
            &format!(
                "{{\"iss\":{},\"iat\":{maintenant}}}",
                json_texte(&self.equipe)
            ),
        )?;
        let hote = if self.essai {
            "api.sandbox.push.apple.com"
        } else {
            "api.push.apple.com"
        };
        let r = http
            .post(format!("https://{hote}/3/device/{jeton}"))
            .header("authorization", format!("bearer {auth}"))
            .header("apns-topic", &self.sujet)
            .header("apns-push-type", "alert")
            .header("content-type", "application/json")
            .body(format!(
                "{{\"aps\":{{\"alert\":{{\"title\":{},\"body\":{}}},\"sound\":\"default\"}}{}}}",
                json_texte(titre),
                json_texte(corps),
                donnees.map(|d| format!(",\"scolia\":{d}")).unwrap_or_default()
            ))
            .send()
            .await
            .map_err(|_| err("APNs injoignable"))?;
        Ok(r.status().as_u16())
    }
}
