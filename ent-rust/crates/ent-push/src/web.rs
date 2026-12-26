//! Notifications navigateur (Web Push) : chiffrement `aes128gcm` (RFC 8291) et identification VAPID (RFC 8292).
//! Aucun compte externe : une paire de clés créée par l'établissement suffit (`ENT_VAPID_PRIVATE_KEY`,
//! 32 octets en base64url ; `ENT_VAPID_SUBJECT`, une adresse `mailto:`).
//!
//! L'adresse d'abonnement vient du navigateur : seuls les services des navigateurs connus sont appelés
//! (jamais une adresse choisie par un client, qui ferait interroger le réseau interne).

use base64::Engine as _;
use openssl::bn::{BigNum, BigNumContext};
use openssl::derive::Deriver;
use openssl::ec::{EcGroup, EcKey, EcPoint, PointConversionForm};
use openssl::ecdsa::EcdsaSig;
use openssl::hash::MessageDigest;
use openssl::nid::Nid;
use openssl::pkey::{PKey, Private};
use openssl::sign::Signer;
use openssl::symm::{encrypt_aead, Cipher};

use crate::PushError;

const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::URL_SAFE_NO_PAD;

fn err(m: impl std::fmt::Display) -> PushError {
    PushError::Provider(m.to_string())
}

pub(crate) fn b64(d: &[u8]) -> String {
    B64.encode(d)
}

fn b64d(s: &str) -> Result<Vec<u8>, PushError> {
    B64.decode(s.trim().trim_end_matches('='))
        .map_err(|_| err("base64url invalide"))
}

fn groupe() -> Result<EcGroup, PushError> {
    EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).map_err(err)
}

fn point_public(k: &EcKey<Private>) -> Result<Vec<u8>, PushError> {
    let g = groupe()?;
    let mut ctx = BigNumContext::new().map_err(err)?;
    k.public_key()
        .to_bytes(&g, PointConversionForm::UNCOMPRESSED, &mut ctx)
        .map_err(err)
}

fn cle_privee(scalaire: &[u8]) -> Result<EcKey<Private>, PushError> {
    let g = groupe()?;
    let mut ctx = BigNumContext::new().map_err(err)?;
    let d = BigNum::from_slice(scalaire).map_err(err)?;
    let mut p = EcPoint::new(&g).map_err(err)?;
    p.mul_generator2(&g, &d, &mut ctx).map_err(err)?;
    let k = EcKey::from_private_components(&g, &d, &p).map_err(err)?;
    k.check_key().map_err(err)?;
    Ok(k)
}

pub(crate) fn hmac(cle: &[u8], data: &[u8]) -> Result<Vec<u8>, PushError> {
    let k = PKey::hmac(cle).map_err(err)?;
    let mut s = Signer::new(MessageDigest::sha256(), &k).map_err(err)?;
    s.update(data).map_err(err)?;
    s.sign_to_vec().map_err(err)
}

/// HKDF-SHA256 pour une longueur d'au plus 32 octets (un seul bloc).
fn hkdf(sel: &[u8], ikm: &[u8], info: &[u8], n: usize) -> Result<Vec<u8>, PushError> {
    let prk = hmac(sel, ikm)?;
    let mut t = info.to_vec();
    t.push(1);
    let mut okm = hmac(&prk, &t)?;
    okm.truncate(n);
    Ok(okm)
}

/// Adresse d'abonnement acceptée : HTTPS, sans port ni identifiant, chez un service de navigateur connu.
pub fn adresse_admise(adresse: &str) -> bool {
    let Some(reste) = adresse.strip_prefix("https://") else {
        return false;
    };
    if adresse.len() > 2048
        || adresse
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return false;
    }
    let hote = reste.split(['/', '?', '#']).next().unwrap_or("");
    if hote.contains(['@', ':']) {
        return false;
    }
    let hote = hote.to_ascii_lowercase();
    hote == "fcm.googleapis.com"
        || [
            ".push.services.mozilla.com",
            ".push.apple.com",
            ".notify.windows.com",
        ]
        .iter()
        .any(|s| hote.ends_with(s))
}

/// Clés d'un abonnement valides : point P-256 (65 octets) et secret de 16 octets.
pub fn cles_admises(p256dh: &str, auth: &str) -> bool {
    let (Ok(p), Ok(a)) = (b64d(p256dh), b64d(auth)) else {
        return false;
    };
    let point_valide = || -> Option<()> {
        let g = groupe().ok()?;
        let mut ctx = BigNumContext::new().ok()?;
        let pt = EcPoint::from_bytes(&g, &p, &mut ctx).ok()?;
        pt.is_on_curve(&g, &mut ctx).ok().filter(|b| *b)?;
        Some(())
    };
    p.len() == 65 && a.len() == 16 && point_valide().is_some()
}

/// Corps chiffré `aes128gcm` avec un sel et une clé d'émetteur donnés (séparé pour les vecteurs de la norme).
fn chiffrer_avec(
    destinataire: &[u8],
    secret: &[u8],
    emetteur: &EcKey<Private>,
    sel: &[u8],
    clair: &[u8],
) -> Result<Vec<u8>, PushError> {
    let g = groupe()?;
    let mut ctx = BigNumContext::new().map_err(err)?;
    let pt = EcPoint::from_bytes(&g, destinataire, &mut ctx).map_err(err)?;
    let pair = PKey::from_ec_key(EcKey::from_public_key(&g, &pt).map_err(err)?).map_err(err)?;
    let moi = PKey::from_ec_key(emetteur.clone()).map_err(err)?;
    let mut d = Deriver::new(&moi).map_err(err)?;
    d.set_peer(&pair).map_err(err)?;
    let partage = d.derive_to_vec().map_err(err)?;
    let public = point_public(emetteur)?;

    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(destinataire);
    info.extend_from_slice(&public);
    let ikm = hkdf(secret, &partage, &info, 32)?;
    let cek = hkdf(sel, &ikm, b"Content-Encoding: aes128gcm\0", 16)?;
    let nonce = hkdf(sel, &ikm, b"Content-Encoding: nonce\0", 12)?;

    let mut bloc = clair.to_vec();
    bloc.push(2); // délimiteur du dernier enregistrement
    let mut tag = [0u8; 16];
    let chiffre = encrypt_aead(
        Cipher::aes_128_gcm(),
        &cek,
        Some(&nonce),
        &[],
        &bloc,
        &mut tag,
    )
    .map_err(err)?;

    let mut corps = sel.to_vec();
    corps.extend_from_slice(&4096u32.to_be_bytes());
    corps.push(public.len() as u8);
    corps.extend_from_slice(&public);
    corps.extend_from_slice(&chiffre);
    corps.extend_from_slice(&tag);
    Ok(corps)
}

/// Chiffre `clair` pour l'abonnement (`p256dh`, `auth` en base64url).
pub fn chiffrer(p256dh: &str, auth: &str, clair: &[u8]) -> Result<Vec<u8>, PushError> {
    if !cles_admises(p256dh, auth) {
        return Err(err("clés d'abonnement invalides"));
    }
    let g = groupe()?;
    let emetteur = EcKey::generate(&g).map_err(err)?;
    let mut sel = [0u8; 16];
    openssl::rand::rand_bytes(&mut sel).map_err(err)?;
    chiffrer_avec(&b64d(p256dh)?, &b64d(auth)?, &emetteur, &sel, clair)
}

/// Signature ES256 d'un jeton (`entete.charge`), au format `r||s`.
pub(crate) fn jeton_es256(
    cle: &EcKey<Private>,
    entete: &str,
    charge: &str,
) -> Result<String, PushError> {
    let a_signer = format!("{}.{}", b64(entete.as_bytes()), b64(charge.as_bytes()));
    let h = openssl::sha::sha256(a_signer.as_bytes());
    let sig = EcdsaSig::sign(&h, cle).map_err(err)?;
    let mut rs = sig.r().to_vec_padded(32).map_err(err)?;
    rs.extend(sig.s().to_vec_padded(32).map_err(err)?);
    Ok(format!("{a_signer}.{}", b64(&rs)))
}

/// Identité VAPID de l'établissement hébergeur.
#[derive(Clone)]
pub struct Vapid {
    cle: EcKey<Private>,
    sujet: String,
    publique: String,
}

impl Vapid {
    pub fn nouvelle(privee_b64: &str, sujet: &str) -> Result<Self, PushError> {
        let cle = cle_privee(&b64d(privee_b64)?)?;
        let publique = b64(&point_public(&cle)?);
        Ok(Self {
            cle,
            sujet: sujet.trim().to_string(),
            publique,
        })
    }

    pub fn from_env() -> Option<Self> {
        let cle = std::env::var("ENT_VAPID_PRIVATE_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty())?;
        let sujet = std::env::var("ENT_VAPID_SUBJECT")
            .ok()
            .filter(|v| v.starts_with("mailto:") || v.starts_with("https:"))?;
        Self::nouvelle(&cle, &sujet).ok()
    }

    /// Clé publique à donner au navigateur (`applicationServerKey`).
    pub fn publique(&self) -> &str {
        &self.publique
    }

    /// En-tête `Authorization` pour l'adresse visée, valable 12 heures.
    pub(crate) fn autorisation(
        &self,
        adresse: &str,
        maintenant_epoch: u64,
    ) -> Result<String, PushError> {
        let origine: String = adresse.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
        let charge = format!(
            "{{\"aud\":{},\"exp\":{},\"sub\":{}}}",
            crate::json_texte(&origine),
            maintenant_epoch + 12 * 3600,
            crate::json_texte(&self.sujet)
        );
        let jeton = jeton_es256(&self.cle, r#"{"typ":"JWT","alg":"ES256"}"#, &charge)?;
        Ok(format!("vapid t={jeton}, k={}", self.publique))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vecteur de l'annexe A de la RFC 8291.
    #[test]
    fn rfc8291_annexe_a() {
        let clair = b64d("V2hlbiBJIGdyb3cgdXAsIEkgd2FudCB0byBiZSBhIHdhdGVybWVsb24").unwrap();
        let destinataire = b64d("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4").unwrap();
        let secret = b64d("BTBZMqHH6r4Tts7J_aSIgg").unwrap();
        let sel = b64d("DGv6ra1nlYgDCS1FRnbzlw").unwrap();
        let emetteur =
            cle_privee(&b64d("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").unwrap()).unwrap();
        let attendu = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";
        let obtenu = chiffrer_avec(&destinataire, &secret, &emetteur, &sel, &clair).unwrap();
        assert_eq!(b64(&obtenu), attendu);
    }

    #[test]
    fn seules_les_adresses_des_navigateurs_sont_appelees() {
        for ok in [
            "https://fcm.googleapis.com/fcm/send/abc",
            "https://updates.push.services.mozilla.com/wpush/v2/x",
            "https://web.push.apple.com/QGx",
            "https://wns2-par02p.notify.windows.com/w/?token=x",
        ] {
            assert!(adresse_admise(ok), "{ok}");
        }
        for non in [
            "http://fcm.googleapis.com/x",
            "https://localhost/x",
            "https://169.254.169.254/latest",
            "https://fcm.googleapis.com.evil.test/x",
            "https://fcm.googleapis.com:8443/x",
            "https://a@fcm.googleapis.com/x",
            "https://evilpush.apple.com/x",
        ] {
            assert!(!adresse_admise(non), "{non}");
        }
    }

    #[test]
    fn vapid_signe_et_expose_la_cle_publique() {
        let v = Vapid::nouvelle(
            "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw",
            "mailto:labo@ent.lab",
        )
        .unwrap();
        assert_eq!(b64d(v.publique()).unwrap().len(), 65);
        let a = v
            .autorisation("https://fcm.googleapis.com/fcm/send/abc", 1_000)
            .unwrap();
        assert!(a.starts_with("vapid t=") && a.contains(", k="));
    }
}
