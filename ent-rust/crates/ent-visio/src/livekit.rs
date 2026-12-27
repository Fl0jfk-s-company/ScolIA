//! Adaptateur LiveKit du port `ServeurMedia` (Q-VI1 tranchée par Florian le 2026-12-06 : LiveKit auto-hébergé,
//! d'abord sur la machine de l'ENT, dans un processus séparé).
//!
//! * Les **jetons d'accès** sont des JWT HS256 signés avec le secret de l'API (spécification LiveKit : `iss` = clé
//!   d'API, `sub` = identité opaque, `video` = droits de la salle). Aucun appel réseau, aucun SDK : la signature se
//!   teste ici.
//! * Les **gestes d'administration** (retirer une personne, fermer une salle) passent par l'API Twirp du serveur
//!   (`/twirp/livekit.RoomService/...`) avec un jeton d'administration de 60 s ; le transport HTTP est **injecté**
//!   ([`TransportHttp`]) : la brique reste sans réseau, l'adaptateur réel vit dans `ent-api`.
//! * Aucun LiveKit Cloud, aucun STUN ni TURN tiers (R-VI30) : l'URL du serveur est celle de l'établissement.
//!
//! Le secret n'est jamais journalisé : `Debug` de [`ConfigLiveKit`] le masque.

use crate::port::{DemandeJeton, DroitsMedia, ErreurMedia, JetonMedia, ServeurMedia};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde_json::json;
use sha2::Sha256;
use std::fmt;
use uuid::Uuid;

/// Durée de validité du jeton d'administration, en secondes.
pub const VALIDITE_ADMIN_SECONDES: i64 = 60;

#[derive(Clone)]
pub struct ConfigLiveKit {
    /// URL interne de l'API (ex. `http://127.0.0.1:7880`), sans barre finale.
    pub url_api: String,
    pub cle_api: String,
    secret: String,
}

impl ConfigLiveKit {
    /// Refuse une configuration où la clé ou le secret manque, ou trop court (HS256 : 32 octets au moins).
    pub fn nouvelle(url_api: &str, cle_api: &str, secret: &str) -> Result<Self, ErreurMedia> {
        if url_api.trim().is_empty() || cle_api.trim().is_empty() || secret.len() < 32 {
            return Err(ErreurMedia::Indisponible);
        }
        Ok(Self {
            url_api: url_api.trim_end_matches('/').to_string(),
            cle_api: cle_api.to_string(),
            secret: secret.to_string(),
        })
    }
}

/// Une seule adresse est configurée (`ENT_LIVEKIT_URL`), mais deux protocoles s'en servent : l'API HTTP (Twirp, `http(s)://`)
/// et la connexion des appareils (WebSocket, `ws(s)://`). Retourne `(adresse de l'API, adresse rendue aux appareils)`, quel que
/// soit le schéma saisi (`https://`, `wss://`, `http://`, `ws://`) ; `None` si le schéma n'est pas reconnu.
pub fn adresses_serveur_media(url: &str) -> Option<(String, String)> {
    let url = url.trim().trim_end_matches('/');
    let (schema, reste) = url.split_once("://")?;
    let (api, public) = match schema.to_ascii_lowercase().as_str() {
        "https" | "wss" => ("https", "wss"),
        "http" | "ws" => ("http", "ws"),
        _ => return None,
    };
    if reste.is_empty() {
        return None;
    }
    Some((format!("{api}://{reste}"), format!("{public}://{reste}")))
}

impl fmt::Debug for ConfigLiveKit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigLiveKit")
            .field("url_api", &self.url_api)
            .field("cle_api", &self.cle_api)
            .field("secret", &"***")
            .finish()
    }
}

/// Transport HTTP minimal : un POST JSON avec jeton porteur. Le succès est un statut 2xx.
pub trait TransportHttp {
    fn post_json(&self, url: &str, jeton: &str, corps: &str) -> Result<(), ErreurMedia>;
}

pub struct LiveKit<T: TransportHttp> {
    config: ConfigLiveKit,
    transport: T,
    /// Horloge injectée (secondes Unix) : aucun test ne dépend de l'heure réelle.
    maintenant: fn() -> i64,
}

impl<T: TransportHttp> LiveKit<T> {
    pub fn new(config: ConfigLiveKit, transport: T) -> Self {
        Self {
            config,
            transport,
            maintenant: maintenant_reelle,
        }
    }
    pub fn avec_horloge(config: ConfigLiveKit, transport: T, maintenant: fn() -> i64) -> Self {
        Self {
            config,
            transport,
            maintenant,
        }
    }

    fn signer(&self, claims: &serde_json::Value) -> String {
        let entete = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let corps = URL_SAFE_NO_PAD.encode(claims.to_string().as_bytes());
        let a_signer = format!("{entete}.{corps}");
        let mut mac = Hmac::<Sha256>::new_from_slice(self.config.secret.as_bytes())
            .expect("clé HMAC de toute taille");
        mac.update(a_signer.as_bytes());
        format!(
            "{a_signer}.{}",
            URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
        )
    }

    fn jeton_admin(&self, salle: &str) -> String {
        let now = (self.maintenant)();
        self.signer(&json!({
            "iss": self.config.cle_api, "sub": "ent", "nbf": now, "exp": now + VALIDITE_ADMIN_SECONDES,
            "video": { "room": salle, "roomAdmin": true, "roomCreate": true },
        }))
    }

    fn appel(
        &self,
        methode: &str,
        salle: &str,
        corps: serde_json::Value,
    ) -> Result<(), ErreurMedia> {
        let url = format!(
            "{}/twirp/livekit.RoomService/{methode}",
            self.config.url_api
        );
        self.transport
            .post_json(&url, &self.jeton_admin(salle), &corps.to_string())
    }
}

/// Sources que la personne peut publier.
fn sources(micro: bool, camera: bool, ecran: bool) -> Vec<&'static str> {
    let mut s = Vec::new();
    if micro {
        s.push("microphone");
    }
    if camera {
        s.push("camera");
    }
    if ecran {
        s.extend(["screen_share", "screen_share_audio"]);
    }
    s
}

fn maintenant_reelle() -> i64 {
    chrono::Utc::now().timestamp()
}

impl<T: TransportHttp> ServeurMedia for LiveKit<T> {
    /// Jeton de connexion : valable jusqu'à `valide_jusqu_a` (2 min, R-VI2), pour une salle et une identité,
    /// avec les droits minimaux du rôle. Jamais d'administration pour un participant.
    fn emettre_jeton(&self, d: &DemandeJeton) -> Result<JetonMedia, ErreurMedia> {
        let now = (self.maintenant)();
        let exp = d.valide_jusqu_a.timestamp();
        if exp <= now {
            return Err(ErreurMedia::Refuse);
        }
        let sources = sources(d.micro, d.camera, d.peut_partager_ecran);
        // LiveKit lit une liste vide comme « toutes les sources » : sans source permise, on interdit de publier.
        let publier = d.peut_publier && !sources.is_empty();
        let mut video = json!({
            "room": d.salle,
            "roomJoin": true,
            "canSubscribe": true,
            "canPublish": publier,
            "canPublishData": d.donnees && d.peut_publier,
            "roomAdmin": d.peut_moderer,
        });
        if publier {
            video["canPublishSources"] = json!(sources);
        }
        let jeton = self.signer(&json!({
            "iss": self.config.cle_api,
            "sub": d.identite.to_string(),
            "name": d.nom_affiche,
            "nbf": now,
            "exp": exp,
            "video": video,
        }));
        Ok(JetonMedia {
            jeton,
            expire_le: d.valide_jusqu_a,
        })
    }

    /// R-VI3 : couper la personne côté serveur média.
    fn retirer(&self, salle: &str, identite: Uuid) -> Result<(), ErreurMedia> {
        self.appel(
            "RemoveParticipant",
            salle,
            json!({ "room": salle, "identity": identite.to_string() }),
        )
    }

    fn appliquer_droits(
        &self,
        salle: &str,
        identite: Uuid,
        droits: DroitsMedia,
    ) -> Result<(), ErreurMedia> {
        let liste: Vec<String> = sources(droits.micro, droits.camera, droits.ecran)
            .iter()
            .map(|s| s.to_ascii_uppercase())
            .collect();
        self.appel(
            "UpdateParticipant",
            salle,
            json!({
                "room": salle,
                "identity": identite.to_string(),
                "permission": {
                    "canSubscribe": true,
                    "canPublish": !liste.is_empty(),
                    "canPublishData": droits.donnees,
                    "canPublishSources": liste,
                },
            }),
        )
    }

    fn fermer(&self, salle: &str) -> Result<(), ErreurMedia> {
        self.appel("DeleteRoom", salle, json!({ "room": salle }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vocab::RoleSalle;
    use chrono::{TimeZone, Utc};
    use std::cell::RefCell;

    #[test]
    fn une_adresse_donne_l_api_http_et_l_adresse_websocket() {
        for saisie in [
            "https://media.exemple.fr",
            "wss://media.exemple.fr/",
            "HTTPS://media.exemple.fr",
        ] {
            assert_eq!(
                adresses_serveur_media(saisie),
                Some((
                    "https://media.exemple.fr".to_string(),
                    "wss://media.exemple.fr".to_string()
                )),
                "{saisie}"
            );
        }
        assert_eq!(
            adresses_serveur_media("http://127.0.0.1:7880"),
            Some((
                "http://127.0.0.1:7880".to_string(),
                "ws://127.0.0.1:7880".to_string()
            ))
        );
        assert_eq!(adresses_serveur_media("media.exemple.fr"), None);
        assert_eq!(adresses_serveur_media("ftp://media.exemple.fr"), None);
        assert_eq!(adresses_serveur_media("https://"), None);
    }

    const SECRET: &str = "0123456789abcdef0123456789abcdef";
    fn t0() -> i64 {
        1_800_000_000
    }

    #[derive(Default)]
    struct Faux {
        appels: RefCell<Vec<(String, String, String)>>,
        echec: bool,
    }
    impl TransportHttp for &Faux {
        fn post_json(&self, url: &str, jeton: &str, corps: &str) -> Result<(), ErreurMedia> {
            self.appels
                .borrow_mut()
                .push((url.into(), jeton.into(), corps.into()));
            if self.echec {
                Err(ErreurMedia::Indisponible)
            } else {
                Ok(())
            }
        }
    }

    fn lk(f: &Faux) -> LiveKit<&Faux> {
        LiveKit::avec_horloge(
            ConfigLiveKit::nouvelle("http://127.0.0.1:7880/", "APIkey", SECRET).unwrap(),
            f,
            t0,
        )
    }

    fn demande(publier: bool, moderer: bool, dans: i64) -> DemandeJeton {
        DemandeJeton {
            salle: "s-abc".into(),
            identite: Uuid::nil(),
            nom_affiche: "Prof".into(),
            role: RoleSalle::Participant,
            peut_publier: publier,
            peut_partager_ecran: false,
            peut_moderer: moderer,
            micro: publier,
            camera: publier,
            donnees: publier,
            valide_jusqu_a: Utc.timestamp_opt(t0() + dans, 0).unwrap(),
        }
    }

    fn decoder(jeton: &str) -> (serde_json::Value, serde_json::Value, Vec<u8>) {
        let p: Vec<&str> = jeton.split('.').collect();
        assert_eq!(p.len(), 3);
        let d = |s: &str| URL_SAFE_NO_PAD.decode(s).unwrap();
        (
            serde_json::from_slice(&d(p[0])).unwrap(),
            serde_json::from_slice(&d(p[1])).unwrap(),
            d(p[2]),
        )
    }

    #[test]
    fn jeton_de_connexion_signe_et_minimal() {
        let f = Faux::default();
        let j = lk(&f).emettre_jeton(&demande(false, false, 120)).unwrap();
        let (h, c, sig) = decoder(&j.jeton);
        assert_eq!(h["alg"], "HS256");
        assert_eq!(c["iss"], "APIkey");
        assert_eq!(c["sub"], Uuid::nil().to_string());
        assert_eq!(c["exp"], t0() + 120);
        assert_eq!(c["video"]["room"], "s-abc");
        assert_eq!(c["video"]["roomJoin"], true);
        assert_eq!(c["video"]["canPublish"], false);
        assert_eq!(c["video"]["roomAdmin"], false);
        // La signature se recalcule avec le secret.
        let (a, _) = j.jeton.rsplit_once('.').unwrap();
        let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        mac.update(a.as_bytes());
        assert_eq!(mac.finalize().into_bytes().as_slice(), sig.as_slice());
        // Le secret n'est jamais dans le jeton.
        assert!(!j.jeton.contains(SECRET));
    }

    #[test]
    fn droits_du_role_et_jeton_expire() {
        let f = Faux::default();
        let (_, c, _) = decoder(
            &lk(&f)
                .emettre_jeton(&demande(true, true, 60))
                .unwrap()
                .jeton,
        );
        assert_eq!(c["video"]["canPublish"], true);
        assert_eq!(c["video"]["roomAdmin"], true);
        assert_eq!(
            lk(&f).emettre_jeton(&demande(true, false, 0)),
            Err(ErreurMedia::Refuse)
        );
        assert_eq!(
            lk(&f).emettre_jeton(&demande(true, false, -5)),
            Err(ErreurMedia::Refuse)
        );
    }

    #[test]
    fn retrait_et_fermeture_par_l_api_interne() {
        let f = Faux::default();
        let m = lk(&f);
        m.retirer("s-abc", Uuid::nil()).unwrap();
        m.fermer("s-abc").unwrap();
        let a = f.appels.borrow();
        assert_eq!(
            a[0].0,
            "http://127.0.0.1:7880/twirp/livekit.RoomService/RemoveParticipant"
        );
        assert!(a[0].2.contains("\"identity\"") && a[0].2.contains("s-abc"));
        assert_eq!(
            a[1].0,
            "http://127.0.0.1:7880/twirp/livekit.RoomService/DeleteRoom"
        );
        let (_, c, _) = decoder(&a[0].1);
        assert_eq!(
            c["exp"].as_i64().unwrap() - c["nbf"].as_i64().unwrap(),
            VALIDITE_ADMIN_SECONDES
        );
        assert_eq!(c["video"]["roomAdmin"], true);
    }

    #[test]
    fn echec_du_transport_remonte() {
        let f = Faux {
            echec: true,
            ..Default::default()
        };
        assert_eq!(lk(&f).fermer("s-abc"), Err(ErreurMedia::Indisponible));
    }

    #[test]
    fn configuration_refusee_et_secret_masque() {
        assert!(ConfigLiveKit::nouvelle("", "k", SECRET).is_err());
        assert!(ConfigLiveKit::nouvelle("http://x", "", SECRET).is_err());
        assert!(ConfigLiveKit::nouvelle("http://x", "k", "court").is_err());
        let c = ConfigLiveKit::nouvelle("http://x", "k", SECRET).unwrap();
        assert!(!format!("{c:?}").contains(SECRET));
    }
}
