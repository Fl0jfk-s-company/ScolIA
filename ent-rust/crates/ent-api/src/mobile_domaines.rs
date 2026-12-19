//! Socle 11, lot MB3a : associations de domaine des applis mobiles (`assetlinks.json` pour Android,
//! `apple-app-site-association` pour iOS). Elles rendent vérifiables, côté système, deux choses :
//!
//! - les **App Links / Universal Links** (`/rejoindre`, `/invitation-personnel`) : un lien d'invitation ouvre l'appli
//!   officielle et jamais une autre appli qui aurait déclaré le même schéma (MEN-09, R-MO41) ;
//! - les **passkeys natives** (`get_login_creds` / `webcredentials`) : la passkey liée à `scolia.fr` n'est utilisable
//!   que par l'appli dont l'empreinte de signature figure ici.
//!
//! Aucune donnée d'établissement, aucune base : les identités d'applis viennent de la configuration de la
//! plateforme (variables d'environnement), jamais d'un littéral dans le code. Tant qu'aucune appli valide n'est
//! configurée, les deux fichiers répondent `404` comme s'ils n'existaient pas (pas de fichier vide qui laisserait
//! croire à une association).
//!
//! - `ENT_MOBILE_ANDROID_APPS` : liste séparée par des virgules de `paquet:EMPREINTE` (SHA-256 du certificat de
//!   signature, 32 octets en hexadécimal séparés par `:`). Un même paquet peut figurer plusieurs fois (clé d'envoi et
//!   clé de distribution ; build Debug `fr.scolia.mobile.debug` en labo).
//! - `ENT_MOBILE_IOS_APPS` : liste séparée par des virgules d'identifiants d'appli `ÉQUIPE.bundle`.
//!
//! Une entrée mal formée est **ignorée** (et comptée dans le journal au démarrage de la requête) : un fichier
//! d'association ne doit jamais être servi avec une valeur approximative.

use crate::AppState;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value};

/// Chemins ouverts par un lien d'invitation (App Links et Universal Links).
pub const CHEMINS_LIENS: &[&str] = &["/rejoindre", "/invitation-personnel"];

/// Chemins servis sans résolution d'établissement (le domaine nu `scolia.fr` n'est celui d'aucun établissement).
pub const CHEMINS_ASSOCIATION: &[&str] = &[
    "/.well-known/assetlinks.json",
    "/.well-known/apple-app-site-association",
    "/apple-app-site-association",
];

/// Identités d'applis déclarées par la plateforme.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppliMobiles {
    /// `(paquet, empreinte SHA-256 en majuscules séparée par « : »)`, dans l'ordre de la configuration, sans doublon.
    pub android: Vec<(String, String)>,
    /// Identifiants `ÉQUIPE.bundle`, dans l'ordre de la configuration, sans doublon.
    pub ios: Vec<String>,
    /// Nombre d'entrées refusées (forme invalide).
    pub ignorees: usize,
}

impl AppliMobiles {
    pub fn depuis_env() -> Self {
        Self::lire(
            std::env::var("ENT_MOBILE_ANDROID_APPS").ok().as_deref(),
            std::env::var("ENT_MOBILE_IOS_APPS").ok().as_deref(),
        )
    }

    pub fn lire(android: Option<&str>, ios: Option<&str>) -> Self {
        let mut r = Self::default();
        for e in liste(android) {
            match android_valide(e) {
                Some(p) if !r.android.contains(&p) => r.android.push(p),
                Some(_) => {}
                None => r.ignorees += 1,
            }
        }
        for e in liste(ios) {
            if ios_valide(e) {
                if !r.ios.iter().any(|x| x == e) {
                    r.ios.push(e.to_string());
                }
            } else {
                r.ignorees += 1;
            }
        }
        r
    }

    /// `assetlinks.json` : une déclaration par paquet, toutes les empreintes du paquet réunies.
    pub fn assetlinks(&self) -> Option<Value> {
        if self.android.is_empty() {
            return None;
        }
        let mut paquets: Vec<&str> = Vec::new();
        for (p, _) in &self.android {
            if !paquets.contains(&p.as_str()) {
                paquets.push(p);
            }
        }
        let v: Vec<Value> = paquets
            .into_iter()
            .map(|p| {
                let empreintes: Vec<&str> = self
                    .android
                    .iter()
                    .filter(|(q, _)| q == p)
                    .map(|(_, e)| e.as_str())
                    .collect();
                json!({
                    "relation": [
                        "delegate_permission/common.handle_all_urls",
                        "delegate_permission/common.get_login_creds"
                    ],
                    "target": {
                        "namespace": "android_app",
                        "package_name": p,
                        "sha256_cert_fingerprints": empreintes,
                    }
                })
            })
            .collect();
        Some(Value::Array(v))
    }

    /// `apple-app-site-association` : liens universels limités aux chemins d'invitation, et passkeys.
    pub fn apple_app_site_association(&self) -> Option<Value> {
        if self.ios.is_empty() {
            return None;
        }
        let composants: Vec<Value> = CHEMINS_LIENS.iter().map(|c| json!({ "/": c })).collect();
        Some(json!({
            "applinks": {
                "details": [ { "appIDs": self.ios, "components": composants } ]
            },
            "webcredentials": { "apps": self.ios },
        }))
    }
}

fn liste(v: Option<&str>) -> impl Iterator<Item = &str> {
    v.unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// `paquet:AA:BB:…` (32 octets). L'empreinte est normalisée en majuscules.
fn android_valide(e: &str) -> Option<(String, String)> {
    let (paquet, empreinte) = e.split_once(':')?;
    if !paquet_valide(paquet) {
        return None;
    }
    let octets: Vec<&str> = empreinte.split(':').collect();
    if octets.len() != 32
        || !octets
            .iter()
            .all(|o| o.len() == 2 && o.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    Some((paquet.to_string(), empreinte.to_ascii_uppercase()))
}

/// Nom de paquet Android : au moins deux segments, chacun commençant par une lettre.
fn paquet_valide(p: &str) -> bool {
    if p.len() > 255 {
        return false;
    }
    let segs: Vec<&str> = p.split('.').collect();
    segs.len() >= 2
        && segs.iter().all(|s| {
            let mut c = s.chars();
            c.next().is_some_and(|x| x.is_ascii_alphabetic())
                && s.chars().all(|x| x.is_ascii_alphanumeric() || x == '_')
        })
}

/// `ÉQUIPE.bundle` : identifiant d'équipe Apple (10 caractères majuscules ou chiffres) puis identifiant de bundle.
fn ios_valide(e: &str) -> bool {
    match e.split_once('.') {
        Some((equipe, bundle)) => {
            equipe.len() == 10
                && equipe
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                && paquet_valide_ios(bundle)
        }
        None => false,
    }
}

fn paquet_valide_ios(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 155
        && b.split('.').count() >= 2
        && b.split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
}

fn json_public(v: Option<Value>) -> Response {
    match v {
        None => StatusCode::NOT_FOUND.into_response(),
        Some(v) => {
            let mut r = (StatusCode::OK, axum::Json(v)).into_response();
            // Pas de redirection, type JSON, cache court : un changement de clé de signature se propage en une heure.
            r.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=3600"),
            );
            r
        }
    }
}

async fn assetlinks() -> Response {
    json_public(AppliMobiles::depuis_env().assetlinks())
}

async fn apple_app_site_association() -> Response {
    json_public(AppliMobiles::depuis_env().apple_app_site_association())
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/.well-known/assetlinks.json", get(assetlinks))
        .route(
            "/.well-known/apple-app-site-association",
            get(apple_app_site_association),
        )
        // Ancien emplacement lu par d'anciennes versions d'iOS.
        .route(
            "/apple-app-site-association",
            get(apple_app_site_association),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empreinte(c: char) -> String {
        vec![format!("{c}{c}"); 32].join(":")
    }

    #[test]
    fn rien_de_configure_rien_de_servi() {
        let a = AppliMobiles::lire(None, Some(""));
        assert!(a.assetlinks().is_none());
        assert!(a.apple_app_site_association().is_none());
        assert_eq!(a.ignorees, 0);
    }

    #[test]
    fn assetlinks_regroupe_les_empreintes_par_paquet() {
        let e1 = empreinte('a');
        let e2 = empreinte('B');
        let cfg =
            format!("fr.exemple.appli:{e1}, fr.exemple.appli:{e2}, fr.exemple.appli.debug:{e2}");
        let a = AppliMobiles::lire(Some(&cfg), None);
        let v = a.assetlinks().unwrap();
        let v = v.as_array().unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0]["target"]["package_name"], "fr.exemple.appli");
        assert_eq!(v[0]["target"]["namespace"], "android_app");
        let emp = v[0]["target"]["sha256_cert_fingerprints"]
            .as_array()
            .unwrap();
        assert_eq!(emp.len(), 2);
        // Normalisée en majuscules.
        assert_eq!(emp[0], empreinte('A'));
        assert_eq!(emp[1], empreinte('B'));
        assert_eq!(v[1]["target"]["package_name"], "fr.exemple.appli.debug");
        let rel = v[0]["relation"].as_array().unwrap();
        assert!(rel
            .iter()
            .any(|r| r == "delegate_permission/common.handle_all_urls"));
        assert!(rel
            .iter()
            .any(|r| r == "delegate_permission/common.get_login_creds"));
    }

    #[test]
    fn doublons_ignores() {
        let e = empreinte('1');
        let cfg = format!("fr.exemple.appli:{e},fr.exemple.appli:{}", e.to_lowercase());
        let a = AppliMobiles::lire(Some(&cfg), None);
        assert_eq!(a.android.len(), 1);
        assert_eq!(a.ignorees, 0);
    }

    #[test]
    fn entrees_approximatives_refusees() {
        let bon = empreinte('C');
        let court = vec!["AA"; 31].join(":");
        let non_hex = vec!["ZZ"; 32].join(":");
        let sans_deux_points = "AA".repeat(32);
        let cfg = [
            format!("fr.exemple.appli:{bon}"),
            format!("fr.exemple.appli:{court}"),
            format!("fr.exemple.appli:{non_hex}"),
            format!("fr.exemple.appli:{sans_deux_points}"),
            format!("appli:{bon}"),
            format!("1fr.exemple:{bon}"),
            format!("fr.exemple.appli;{bon}"),
            "fr.exemple.appli".to_string(),
        ]
        .join(",");
        let a = AppliMobiles::lire(Some(&cfg), None);
        assert_eq!(a.android.len(), 1);
        assert_eq!(a.ignorees, 7);
    }

    #[test]
    fn apple_limite_les_liens_aux_chemins_d_invitation() {
        let a = AppliMobiles::lire(
            None,
            Some("ABCDE12345.fr.exemple.appli, abcde12345.fr.exemple.appli, ABCDE12345"),
        );
        assert_eq!(a.ios, vec!["ABCDE12345.fr.exemple.appli".to_string()]);
        assert_eq!(a.ignorees, 2);
        let v = a.apple_app_site_association().unwrap();
        let d = &v["applinks"]["details"][0];
        assert_eq!(d["appIDs"][0], "ABCDE12345.fr.exemple.appli");
        let chemins: Vec<&str> = d["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["/"].as_str().unwrap())
            .collect();
        assert_eq!(chemins, CHEMINS_LIENS);
        assert_eq!(
            v["webcredentials"]["apps"][0],
            "ABCDE12345.fr.exemple.appli"
        );
        // Aucun joker : un lien hors des chemins d'invitation ne s'ouvre pas dans l'appli.
        assert!(!v.to_string().contains('*'));
    }
}
