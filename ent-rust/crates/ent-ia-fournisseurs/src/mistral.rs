//! Adaptateur Mistral (API « chat completions », format compatible OpenAI).

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use serde_json::{json, Value};

use crate::{DemandeIa, ErreurFournisseur, FournisseurIa, ReponseIa};

/// Seule adresse appelée (liste fermée, pas d'URL configurable).
pub const URL_COMPLETIONS: &str = "https://api.mistral.ai/v1/chat/completions";
pub const MODELE_PAR_DEFAUT: &str = "mistral-small-latest";
pub const MAX_JETONS_SORTIE: u32 = 4096;
pub const MAX_MESSAGES: usize = 64;
/// Taille totale maximale d'une demande, en caractères (borne la facture et la fuite).
pub const MAX_CARACTERES: usize = 60_000;
const DELAI_DEFAUT: Duration = Duration::from_secs(30);

/// Réponse brute du transport : code HTTP et corps.
pub struct ReponseHttp {
    pub statut: u16,
    pub corps: String,
}

/// Transport HTTP : interface, pour qu'aucun test n'appelle le réseau réel.
pub trait Transport: Send + Sync {
    fn poster<'a>(
        &'a self,
        url: &'static str,
        cle: &'a str,
        corps: String,
    ) -> Pin<Box<dyn Future<Output = Result<ReponseHttp, ()>> + Send + 'a>>;
}

/// Transport réel : TLS (rustls), aucune redirection suivie, délai borné.
pub struct TransportReqwest {
    client: reqwest::Client,
}

impl TransportReqwest {
    pub fn nouveau(delai: Duration) -> Result<Self, ErreurFournisseur> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .timeout(delai)
            .build()
            .map_err(|_| ErreurFournisseur::Indisponible("client HTTP"))?;
        Ok(Self { client })
    }
}

impl Transport for TransportReqwest {
    fn poster<'a>(
        &'a self,
        url: &'static str,
        cle: &'a str,
        corps: String,
    ) -> Pin<Box<dyn Future<Output = Result<ReponseHttp, ()>> + Send + 'a>> {
        Box::pin(async move {
            let r = self
                .client
                .post(url)
                .bearer_auth(cle)
                .header("content-type", "application/json")
                .body(corps)
                .send()
                .await
                .map_err(|_| ())?;
            let statut = r.status().as_u16();
            let corps = r.text().await.map_err(|_| ())?;
            Ok(ReponseHttp { statut, corps })
        })
    }
}

/// Configuration lue dans l'environnement d'exploitation.
#[derive(Clone)]
pub struct ConfigMistral {
    cle_api: String,
    pub modele: String,
    pub delai: Duration,
}

impl std::fmt::Debug for ConfigMistral {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigMistral")
            .field("cle_api", &"[masquée]")
            .field("modele", &self.modele)
            .field("delai", &self.delai)
            .finish()
    }
}

pub const VARIABLES: [&str; 3] = [
    "ENT_IA_MISTRAL_API_KEY",
    "ENT_IA_MISTRAL_MODELE",
    "ENT_IA_MISTRAL_DELAI_SECONDES",
];

fn var(nom: &str) -> Option<String> {
    std::env::var(nom)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl ConfigMistral {
    pub fn nouvelle(
        cle_api: String,
        modele: Option<String>,
        delai: Option<Duration>,
    ) -> Result<Self, ErreurFournisseur> {
        let cle_api = cle_api.trim().to_string();
        if cle_api.is_empty() || cle_api.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(ErreurFournisseur::NonConfigure);
        }
        let modele = modele
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| MODELE_PAR_DEFAUT.to_string());
        if !modele
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        {
            return Err(ErreurFournisseur::NonConfigure);
        }
        Ok(Self {
            cle_api,
            modele,
            delai: delai
                .unwrap_or(DELAI_DEFAUT)
                .clamp(Duration::from_secs(1), Duration::from_secs(120)),
        })
    }

    /// `Ok(None)` : aucune clé posée (le cœur reste « sans modèle »). Une clé invalide est une erreur.
    pub fn depuis_env() -> Result<Option<Self>, ErreurFournisseur> {
        let Some(cle) = var(VARIABLES[0]) else {
            return Ok(None);
        };
        let delai = var(VARIABLES[2])
            .and_then(|v| v.parse::<u64>().ok())
            .map(Duration::from_secs);
        Self::nouvelle(cle, var(VARIABLES[1]), delai).map(Some)
    }
}

pub struct Mistral {
    config: ConfigMistral,
    transport: Box<dyn Transport>,
}

impl Mistral {
    pub fn nouveau(config: ConfigMistral) -> Result<Self, ErreurFournisseur> {
        let transport = TransportReqwest::nouveau(config.delai)?;
        Ok(Self {
            config,
            transport: Box::new(transport),
        })
    }

    /// Transport fourni (tests, ou instrumentation).
    pub fn avec_transport(config: ConfigMistral, transport: Box<dyn Transport>) -> Self {
        Self { config, transport }
    }

    fn valider(d: &DemandeIa) -> Result<(), ErreurFournisseur> {
        if d.messages.is_empty() || d.messages.len() > MAX_MESSAGES {
            return Err(ErreurFournisseur::DemandeInvalide("nombre de messages"));
        }
        if d.messages.iter().any(|m| m.contenu.trim().is_empty()) {
            return Err(ErreurFournisseur::DemandeInvalide("message vide"));
        }
        let total: usize = d.messages.iter().map(|m| m.contenu.chars().count()).sum();
        if total > MAX_CARACTERES {
            return Err(ErreurFournisseur::DemandeInvalide("demande trop longue"));
        }
        if d.max_jetons_sortie == 0 || d.max_jetons_sortie > MAX_JETONS_SORTIE {
            return Err(ErreurFournisseur::DemandeInvalide("plafond de jetons"));
        }
        if d.temperature.is_some_and(|t| !(0.0..=1.0).contains(&t)) {
            return Err(ErreurFournisseur::DemandeInvalide("température"));
        }
        Ok(())
    }

    fn corps(&self, d: &DemandeIa) -> String {
        let messages: Vec<Value> = d
            .messages
            .iter()
            .map(|m| json!({ "role": m.role.code(), "content": m.contenu }))
            .collect();
        let mut v = json!({
            "model": self.config.modele,
            "messages": messages,
            "max_tokens": d.max_jetons_sortie,
            "stream": false,
            "safe_prompt": false,
        });
        if let Some(t) = d.temperature {
            v["temperature"] = json!(t);
        }
        v.to_string()
    }

    fn lire(&self, r: ReponseHttp) -> Result<ReponseIa, ErreurFournisseur> {
        match r.statut {
            200 => {}
            401 | 403 => return Err(ErreurFournisseur::Indisponible("authentification refusée")),
            429 => return Err(ErreurFournisseur::Indisponible("quota du fournisseur")),
            400 | 422 => {
                return Err(ErreurFournisseur::Indisponible(
                    "demande refusée par le fournisseur",
                ))
            }
            s if s >= 500 => return Err(ErreurFournisseur::Indisponible("panne du fournisseur")),
            _ => return Err(ErreurFournisseur::Indisponible("réponse inattendue")),
        }
        let illisible = ErreurFournisseur::Indisponible("réponse illisible");
        let v: Value = serde_json::from_str(&r.corps).map_err(|_| illisible)?;
        let choix = v["choices"]
            .get(0)
            .ok_or(ErreurFournisseur::Indisponible("réponse illisible"))?;
        let texte = choix["message"]["content"]
            .as_str()
            .ok_or(ErreurFournisseur::Indisponible("réponse illisible"))?
            .to_string();
        let jeton = |k: &str| v["usage"][k].as_u64().and_then(|n| u32::try_from(n).ok());
        Ok(ReponseIa {
            texte,
            modele: v["model"]
                .as_str()
                .unwrap_or(&self.config.modele)
                .to_string(),
            jetons_entree: jeton("prompt_tokens")
                .ok_or(ErreurFournisseur::Indisponible("mesure absente"))?,
            jetons_sortie: jeton("completion_tokens")
                .ok_or(ErreurFournisseur::Indisponible("mesure absente"))?,
            motif_arret: choix["finish_reason"].as_str().unwrap_or("").to_string(),
        })
    }
}

impl FournisseurIa for Mistral {
    fn code(&self) -> &'static str {
        "mistral"
    }

    fn completer<'a>(
        &'a self,
        demande: &'a DemandeIa,
    ) -> Pin<Box<dyn Future<Output = Result<ReponseIa, ErreurFournisseur>> + Send + 'a>> {
        Box::pin(async move {
            Self::valider(demande)?;
            let r = self
                .transport
                .poster(URL_COMPLETIONS, &self.config.cle_api, self.corps(demande))
                .await
                .map_err(|()| ErreurFournisseur::Indisponible("réseau ou délai dépassé"))?;
            self.lire(r)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MessageIa, Role, FOURNISSEURS_AUTORISES};
    use std::sync::Mutex;

    struct Faux {
        reponse: Result<(u16, String), ()>,
        vu: Mutex<Vec<(String, String, String)>>,
    }
    impl Faux {
        fn ok(corps: &str) -> Self {
            Self {
                reponse: Ok((200, corps.to_string())),
                vu: Mutex::new(vec![]),
            }
        }
        fn statut(s: u16) -> Self {
            Self {
                reponse: Ok((s, "{\"secret\":\"SURTOUT-PAS\"}".into())),
                vu: Mutex::new(vec![]),
            }
        }
    }
    impl Transport for std::sync::Arc<Faux> {
        fn poster<'a>(
            &'a self,
            url: &'static str,
            cle: &'a str,
            corps: String,
        ) -> Pin<Box<dyn Future<Output = Result<ReponseHttp, ()>> + Send + 'a>> {
            self.vu
                .lock()
                .unwrap()
                .push((url.into(), cle.into(), corps));
            let r = self
                .reponse
                .clone()
                .map(|(statut, corps)| ReponseHttp { statut, corps });
            Box::pin(async move { r })
        }
    }

    const BON: &str = r#"{"model":"mistral-small-2506","choices":[{"message":{"role":"assistant","content":"Bonjour"},"finish_reason":"stop"}],"usage":{"prompt_tokens":12,"completion_tokens":3,"total_tokens":15}}"#;

    fn cfg() -> ConfigMistral {
        ConfigMistral::nouvelle("cle-secrete-123".into(), None, None).unwrap()
    }
    fn demande() -> DemandeIa {
        DemandeIa {
            messages: vec![
                MessageIa {
                    role: Role::Systeme,
                    contenu: "Tu aides.".into(),
                },
                MessageIa {
                    role: Role::Utilisateur,
                    contenu: "Salut".into(),
                },
            ],
            temperature: Some(0.2),
            max_jetons_sortie: 256,
        }
    }
    fn four(f: &std::sync::Arc<Faux>) -> Mistral {
        Mistral::avec_transport(cfg(), Box::new(f.clone()))
    }

    #[tokio::test]
    async fn reponse_mesuree_et_adresse_fermee() {
        let f = std::sync::Arc::new(Faux::ok(BON));
        let r = four(&f).completer(&demande()).await.unwrap();
        assert_eq!(
            (
                r.texte.as_str(),
                r.jetons_entree,
                r.jetons_sortie,
                r.motif_arret.as_str()
            ),
            ("Bonjour", 12, 3, "stop")
        );
        let vu = f.vu.lock().unwrap();
        assert_eq!(vu.len(), 1, "un seul appel, jamais de nouvel essai");
        assert_eq!(vu[0].0, "https://api.mistral.ai/v1/chat/completions");
        assert_eq!(vu[0].1, "cle-secrete-123");
        let corps: Value = serde_json::from_str(&vu[0].2).unwrap();
        assert_eq!(corps["model"], "mistral-small-latest");
        assert_eq!(corps["stream"], false);
        assert_eq!(corps["messages"][0]["role"], "system");
        assert!(
            !vu[0].2.contains("cle-secrete-123"),
            "la clé n'est jamais dans le corps"
        );
    }

    #[tokio::test]
    async fn pannes_sans_repli_et_sans_fuite() {
        for s in [401u16, 403, 429, 500, 503, 302, 418] {
            let f = std::sync::Arc::new(Faux::statut(s));
            let e = four(&f).completer(&demande()).await.unwrap_err();
            assert!(matches!(e, ErreurFournisseur::Indisponible(_)), "{s}");
            assert!(
                !e.to_string().contains("SURTOUT-PAS"),
                "{s} : le corps ne fuit pas"
            );
            assert_eq!(f.vu.lock().unwrap().len(), 1, "{s} : aucun nouvel essai");
        }
        let f = std::sync::Arc::new(Faux {
            reponse: Err(()),
            vu: Mutex::new(vec![]),
        });
        assert_eq!(
            four(&f).completer(&demande()).await.unwrap_err(),
            ErreurFournisseur::Indisponible("réseau ou délai dépassé")
        );
    }

    #[tokio::test]
    async fn reponses_illisibles_ou_sans_mesure() {
        for corps in [
            "pas du json",
            "{}",
            r#"{"choices":[]}"#,
            r#"{"choices":[{"message":{"content":"x"}}]}"#,
        ] {
            let f = std::sync::Arc::new(Faux::ok(corps));
            assert!(
                matches!(
                    four(&f).completer(&demande()).await,
                    Err(ErreurFournisseur::Indisponible(_))
                ),
                "{corps}"
            );
        }
    }

    #[tokio::test]
    async fn demandes_refusees_avant_tout_envoi() {
        let f = std::sync::Arc::new(Faux::ok(BON));
        let m = four(&f);
        let mut d = demande();
        d.messages.clear();
        assert!(matches!(
            m.completer(&d).await,
            Err(ErreurFournisseur::DemandeInvalide(_))
        ));
        let mut d = demande();
        d.messages[1].contenu = "  ".into();
        assert!(matches!(
            m.completer(&d).await,
            Err(ErreurFournisseur::DemandeInvalide(_))
        ));
        let mut d = demande();
        d.messages[1].contenu = "a".repeat(MAX_CARACTERES + 1);
        assert!(matches!(
            m.completer(&d).await,
            Err(ErreurFournisseur::DemandeInvalide(_))
        ));
        let mut d = demande();
        d.max_jetons_sortie = MAX_JETONS_SORTIE + 1;
        assert!(matches!(
            m.completer(&d).await,
            Err(ErreurFournisseur::DemandeInvalide(_))
        ));
        let mut d = demande();
        d.temperature = Some(1.5);
        assert!(matches!(
            m.completer(&d).await,
            Err(ErreurFournisseur::DemandeInvalide(_))
        ));
        assert!(f.vu.lock().unwrap().is_empty(), "rien n'est parti");
    }

    #[test]
    fn configuration_et_masquage() {
        assert_eq!(
            ConfigMistral::nouvelle("".into(), None, None).unwrap_err(),
            ErreurFournisseur::NonConfigure
        );
        assert!(ConfigMistral::nouvelle("a b".into(), None, None).is_err());
        assert!(ConfigMistral::nouvelle("k".into(), Some("m; DROP".into()), None).is_err());
        let c = cfg();
        assert!(!format!("{c:?}").contains("cle-secrete-123"));
        let m = MessageIa {
            role: Role::Utilisateur,
            contenu: "Léo JUSTIF est absent".into(),
        };
        assert!(!format!("{m:?}").contains("JUSTIF"));
        let d = ConfigMistral::nouvelle("k".into(), None, Some(Duration::from_secs(9999))).unwrap();
        assert_eq!(d.delai, Duration::from_secs(120));
    }

    #[test]
    fn liste_blanche() {
        assert_eq!(FOURNISSEURS_AUTORISES, ["mistral"]);
        let f = std::sync::Arc::new(Faux::ok(BON));
        assert!(FOURNISSEURS_AUTORISES.contains(&four(&f).code()));
        assert!(URL_COMPLETIONS.starts_with("https://api.mistral.ai/"));
    }
}
