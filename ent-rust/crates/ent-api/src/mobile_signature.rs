//! Socle 11, lot MB4a : **signature d'appareil** des requêtes mobiles (`X-ScolIA-Signature`, conception §5.2, R-MO48).
//! Format fixé ici (proche de DPoP, RFC 9449, sans jeton JWT) ; ce module ne touche ni la base ni les routes : il fournit
//! la vérification, testée par des vecteurs, que les lots suivants (enrôlement, application sur les écritures) appellent.
//!
//! ## Format
//! En-tête : `X-ScolIA-Signature: v1; t=<secondes Unix>; p=<0|1>; s=<signature>`
//! - `t` : instant de signature de l'appareil ; refusé s'il s'écarte de l'horloge serveur de plus de `TOLERANCE_S`.
//! - `p` : `1` si la clé a été utilisée avec présence du titulaire (biométrie ou code au moment du geste), sinon `0`.
//!   Un geste ★ exige `p=1` (`presence.requise`) ; le drapeau est **signé**, donc non modifiable en route.
//! - `s` : ECDSA P-256 / SHA-256, signature ASN.1 DER (celle que produisent Android Keystore et Secure Enclave), en
//!   base64url sans remplissage.
//!
//! Message signé (octets UTF-8, séparés par `\n`, sans `\n` final) :
//! ```text
//! SCOLIA-SIG-1
//! <MÉTHODE en majuscules>
//! <chemin et chaîne de requête tels qu'envoyés>
//! <SHA-256 du corps en hexadécimal minuscule (corps vide : empreinte de la chaîne vide)>
//! <Idempotency-Key, ou « - » s'il n'y en a pas>
//! <t>
//! <p>
//! ```
//! Clé publique d'appareil : point non compressé P-256 (65 octets, `0x04 ‖ X ‖ Y`), base64url sans remplissage.
//!
//! Aucune cause d'échec n'est rendue à l'appelant au-delà du code de l'enveloppe (`appareil.non_lie`,
//! `presence.requise`) : un jeton copié sans la clé ne reçoit jamais d'indice sur ce qui manque.

use base64::Engine;
use ring::digest;
use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1};

/// Écart toléré entre l'horloge de l'appareil et celle du serveur (MEN-14 : un écart plus grand est signalé).
pub const TOLERANCE_S: i64 = 120;
const VERSION: &str = "v1";
const PREFIXE_MESSAGE: &str = "SCOLIA-SIG-1";
/// Taille maximale d'un en-tête accepté (une signature DER P-256 fait au plus 72 octets).
const EN_TETE_MAX: usize = 256;

/// Pourquoi une requête n'est pas acceptée. Interne : seul le code d'enveloppe sort du serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErreurSignature {
    /// En-tête absent, mal formé ou d'une version inconnue.
    EnTeteInvalide,
    /// Instant hors de la tolérance (rejeu d'une vieille requête, horloge truquée).
    Perimee,
    /// Clé publique d'appareil illisible.
    CleInvalide,
    /// La signature ne correspond pas à la requête.
    SignatureInvalide,
    /// Signature correcte mais sans présence du titulaire, alors que le geste l'exige.
    PresenceRequise,
}

impl ErreurSignature {
    /// Code de l'enveloppe d'erreur (§5.3).
    pub fn code(self) -> ent_types::erreurs::CodeErreur {
        match self {
            ErreurSignature::PresenceRequise => ent_types::erreurs::CodeErreur::PresenceRequise,
            _ => ent_types::erreurs::CodeErreur::AppareilNonLie,
        }
    }
}

/// Contenu analysé de l'en-tête.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnTeteSignature {
    pub instant: i64,
    pub presence: bool,
    pub signature: Vec<u8>,
}

/// Issue d'un contrôle réussi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Controle {
    /// La signature atteste la présence du titulaire.
    pub presence: bool,
}

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
}

/// Lit `v1; t=…; p=…; s=…` (ordre libre après la version, une seule occurrence de chaque champ).
pub fn analyser_en_tete(valeur: &str) -> Result<EnTeteSignature, ErreurSignature> {
    use ErreurSignature::EnTeteInvalide as E;
    if valeur.is_empty() || valeur.len() > EN_TETE_MAX {
        return Err(E);
    }
    let mut parties = valeur.split(';').map(str::trim);
    if parties.next() != Some(VERSION) {
        return Err(E);
    }
    let (mut t, mut p, mut s) = (None, None, None);
    for champ in parties {
        let (k, v) = champ.split_once('=').ok_or(E)?;
        let deja = match k {
            "t" => t.replace(v).is_some(),
            "p" => p.replace(v).is_some(),
            "s" => s.replace(v).is_some(),
            _ => return Err(E),
        };
        if deja {
            return Err(E);
        }
    }
    let instant: i64 = t.ok_or(E)?.parse().map_err(|_| E)?;
    let presence = match p.ok_or(E)? {
        "1" => true,
        "0" => false,
        _ => return Err(E),
    };
    let signature = b64().decode(s.ok_or(E)?).map_err(|_| E)?;
    if signature.is_empty() {
        return Err(E);
    }
    Ok(EnTeteSignature {
        instant,
        presence,
        signature,
    })
}

/// Octets signés par l'appareil (voir l'en-tête du module).
pub fn message_signe(
    methode: &str,
    chemin_et_requete: &str,
    corps: &[u8],
    cle_idempotence: Option<&str>,
    instant: i64,
    presence: bool,
) -> Vec<u8> {
    let empreinte = digest::digest(&digest::SHA256, corps);
    let hex: String = empreinte
        .as_ref()
        .iter()
        .map(|o| format!("{o:02x}"))
        .collect();
    format!(
        "{PREFIXE_MESSAGE}\n{}\n{chemin_et_requete}\n{hex}\n{}\n{instant}\n{}",
        methode.to_ascii_uppercase(),
        cle_idempotence.filter(|c| !c.is_empty()).unwrap_or("-"),
        if presence { "1" } else { "0" },
    )
    .into_bytes()
}

/// Contrôle complet d'une requête : en-tête, fraîcheur, signature, présence éventuellement exigée.
/// `maintenant` : secondes Unix de l'horloge serveur (injectable, règle 33).
#[allow(clippy::too_many_arguments)]
pub fn controler(
    cle_publique_b64: &str,
    methode: &str,
    chemin_et_requete: &str,
    corps: &[u8],
    cle_idempotence: Option<&str>,
    en_tete: &str,
    maintenant: i64,
    presence_exigee: bool,
) -> Result<Controle, ErreurSignature> {
    let e = analyser_en_tete(en_tete)?;
    if (maintenant - e.instant).abs() > TOLERANCE_S {
        return Err(ErreurSignature::Perimee);
    }
    let cle = b64()
        .decode(cle_publique_b64)
        .map_err(|_| ErreurSignature::CleInvalide)?;
    // Point non compressé P-256 : 0x04 ‖ X(32) ‖ Y(32).
    if cle.len() != 65 || cle[0] != 0x04 {
        return Err(ErreurSignature::CleInvalide);
    }
    let message = message_signe(
        methode,
        chemin_et_requete,
        corps,
        cle_idempotence,
        e.instant,
        e.presence,
    );
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, &cle)
        .verify(&message, &e.signature)
        .map_err(|_| ErreurSignature::SignatureInvalide)?;
    if presence_exigee && !e.presence {
        return Err(ErreurSignature::PresenceRequise);
    }
    Ok(Controle {
        presence: e.presence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};

    const T0: i64 = 1_800_000_000;

    struct Appareil {
        paire: EcdsaKeyPair,
        rng: SystemRandom,
    }

    fn appareil() -> Appareil {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let paire = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
            .unwrap();
        Appareil { paire, rng }
    }

    impl Appareil {
        fn cle(&self) -> String {
            b64().encode(self.paire.public_key().as_ref())
        }
        #[allow(clippy::too_many_arguments)]
        fn en_tete(
            &self,
            methode: &str,
            chemin: &str,
            corps: &[u8],
            idem: Option<&str>,
            t: i64,
            p: bool,
        ) -> String {
            let m = message_signe(methode, chemin, corps, idem, t, p);
            let s = self.paire.sign(&self.rng, &m).unwrap();
            format!(
                "v1; t={t}; p={}; s={}",
                u8::from(p),
                b64().encode(s.as_ref())
            )
        }
    }

    #[test]
    fn requete_signee_acceptee_avec_ou_sans_presence() {
        let a = appareil();
        let h = a.en_tete(
            "post",
            "/appels/1/clore?x=1",
            b"{\"a\":1}",
            Some("k-1"),
            T0,
            true,
        );
        let c = controler(
            &a.cle(),
            "POST",
            "/appels/1/clore?x=1",
            b"{\"a\":1}",
            Some("k-1"),
            &h,
            T0 + 5,
            true,
        )
        .unwrap();
        assert!(c.presence);
        let h0 = a.en_tete("POST", "/x", b"", None, T0, false);
        let c0 = controler(&a.cle(), "POST", "/x", b"", None, &h0, T0, false).unwrap();
        assert!(!c0.presence);
    }

    #[test]
    fn geste_etoile_sans_presence_refuse() {
        let a = appareil();
        let h = a.en_tete("POST", "/x", b"", None, T0, false);
        let e = controler(&a.cle(), "POST", "/x", b"", None, &h, T0, true).unwrap_err();
        assert_eq!(e, ErreurSignature::PresenceRequise);
        assert_eq!(e.code().as_str(), "presence.requise");
    }

    #[test]
    fn le_drapeau_de_presence_est_signe() {
        let a = appareil();
        let h = a.en_tete("POST", "/x", b"", None, T0, false);
        // Un intermédiaire qui passe p=0 à p=1 casse la signature : refus, pas de présence acquise.
        let falsifie = h.replace("p=0", "p=1");
        let e = controler(&a.cle(), "POST", "/x", b"", None, &falsifie, T0, true).unwrap_err();
        assert_eq!(e, ErreurSignature::SignatureInvalide);
        assert_eq!(e.code().as_str(), "appareil.non_lie");
    }

    #[test]
    fn toute_modification_de_la_requete_est_refusee() {
        let a = appareil();
        let h = a.en_tete(
            "POST",
            "/appels/1/clore",
            b"{\"a\":1}",
            Some("k-1"),
            T0,
            true,
        );
        let cle = a.cle();
        let base = |m: &str, c: &str, corps: &[u8], i: Option<&str>| {
            controler(&cle, m, c, corps, i, &h, T0, false)
        };
        assert!(base("POST", "/appels/1/clore", b"{\"a\":1}", Some("k-1")).is_ok());
        assert_eq!(
            base("PUT", "/appels/1/clore", b"{\"a\":1}", Some("k-1")),
            Err(ErreurSignature::SignatureInvalide)
        );
        assert_eq!(
            base("POST", "/appels/2/clore", b"{\"a\":1}", Some("k-1")),
            Err(ErreurSignature::SignatureInvalide)
        );
        assert_eq!(
            base("POST", "/appels/1/clore", b"{\"a\":2}", Some("k-1")),
            Err(ErreurSignature::SignatureInvalide)
        );
        assert_eq!(
            base("POST", "/appels/1/clore", b"{\"a\":1}", Some("k-2")),
            Err(ErreurSignature::SignatureInvalide)
        );
        assert_eq!(
            base("POST", "/appels/1/clore", b"{\"a\":1}", None),
            Err(ErreurSignature::SignatureInvalide)
        );
    }

    #[test]
    fn autre_appareil_refuse() {
        let a = appareil();
        let b = appareil();
        let h = a.en_tete("POST", "/x", b"", None, T0, true);
        assert_eq!(
            controler(&b.cle(), "POST", "/x", b"", None, &h, T0, false),
            Err(ErreurSignature::SignatureInvalide)
        );
    }

    #[test]
    fn fraicheur_bornee_des_deux_cotes() {
        let a = appareil();
        let h = a.en_tete("POST", "/x", b"", None, T0, true);
        let cle = a.cle();
        assert!(controler(&cle, "POST", "/x", b"", None, &h, T0 + TOLERANCE_S, false).is_ok());
        assert!(controler(&cle, "POST", "/x", b"", None, &h, T0 - TOLERANCE_S, false).is_ok());
        assert_eq!(
            controler(
                &cle,
                "POST",
                "/x",
                b"",
                None,
                &h,
                T0 + TOLERANCE_S + 1,
                false
            ),
            Err(ErreurSignature::Perimee)
        );
        assert_eq!(
            controler(
                &cle,
                "POST",
                "/x",
                b"",
                None,
                &h,
                T0 - TOLERANCE_S - 1,
                false
            ),
            Err(ErreurSignature::Perimee)
        );
    }

    #[test]
    fn cle_publique_invalide() {
        let a = appareil();
        let h = a.en_tete("POST", "/x", b"", None, T0, true);
        for cle in ["", "AAAA", "!!!", &b64().encode([0x04u8; 64])] {
            assert_eq!(
                controler(cle, "POST", "/x", b"", None, &h, T0, false),
                Err(ErreurSignature::CleInvalide),
                "{cle}"
            );
        }
        // Mauvais préfixe (point compressé) refusé.
        let mut c = a.paire.public_key().as_ref().to_vec();
        c[0] = 0x02;
        assert_eq!(
            controler(&b64().encode(c), "POST", "/x", b"", None, &h, T0, false),
            Err(ErreurSignature::CleInvalide)
        );
    }

    #[test]
    fn en_tetes_mal_formes_refuses() {
        let a = appareil();
        let bon = a.en_tete("POST", "/x", b"", None, T0, true);
        assert!(analyser_en_tete(&bon).is_ok());
        let sig = bon.split("s=").nth(1).unwrap();
        for mauvais in [
            String::new(),
            "v2; t=1; p=1; s=AAAA".to_string(),
            format!("v1; t=abc; p=1; s={sig}"),
            format!("v1; t={T0}; p=2; s={sig}"),
            format!("v1; t={T0}; p=1"),
            format!("v1; p=1; s={sig}"),
            format!("v1; t={T0}; t={T0}; p=1; s={sig}"),
            format!("v1; t={T0}; p=1; s={sig}; extra=1"),
            format!("v1; t={T0}; p=1; s=@@@"),
            format!("v1; t={T0}; p=1; s="),
            format!("v1; t={T0}; p=1; s={}", "A".repeat(400)),
            format!("v1 t={T0} p=1 s={sig}"),
        ] {
            assert_eq!(
                analyser_en_tete(&mauvais),
                Err(ErreurSignature::EnTeteInvalide),
                "{mauvais}"
            );
        }
        // L'ordre des champs est libre.
        let permute = format!("v1; s={sig}; p=1; t={T0}");
        assert_eq!(analyser_en_tete(&permute).unwrap().instant, T0);
    }

    #[test]
    fn vecteur_fige_du_message_signe() {
        // Le format est un contrat avec les deux applis : ce vecteur ne change que par une nouvelle version.
        let m = message_signe(
            "post",
            "/appels/1/clore?x=1",
            b"{}",
            Some("11111111-1111-4111-8111-111111111111"),
            1_800_000_000,
            true,
        );
        let attendu = "SCOLIA-SIG-1\nPOST\n/appels/1/clore?x=1\n44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a\n11111111-1111-4111-8111-111111111111\n1800000000\n1";
        assert_eq!(String::from_utf8(m).unwrap(), attendu);
        // Corps vide, sans clé d'idempotence.
        let v = message_signe("GET", "/x", b"", None, 5, false);
        assert_eq!(
            String::from_utf8(v).unwrap(),
            "SCOLIA-SIG-1\nGET\n/x\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n-\n5\n0"
        );
    }
}
