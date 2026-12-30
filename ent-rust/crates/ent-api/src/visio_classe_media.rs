//! Socle 33, lot VI0 : quel service média sert l'ENT. LiveKit par défaut ; le service **simulé** seulement avec
//! `ENT_VISIO_SERVICE=simule`, la feature `labo` compilée **et** un `ENT_ENV` non productif. Le garde-fou est dans
//! `ent_visio::service` ; il est appliqué au démarrage (refus) et à chaque usage (503).

use std::sync::Arc;

use axum::http::StatusCode;
use ent_visio::livekit::{adresses_serveur_media, ConfigLiveKit, LiveKit};
use ent_visio::service::{choisir, RefusService, Service};
use ent_visio::ServeurMedia;

use crate::visio_transport::TransportUreq;

pub(crate) type MediaPartage = Arc<dyn ServeurMedia + Send + Sync>;

fn choix(demande: Option<&str>, env: Option<&str>) -> Result<Service, RefusService> {
    choisir(
        demande,
        ent_auth::env_non_prod_from(env),
        cfg!(feature = "labo"),
    )
}

/// À appeler au démarrage : une configuration interdite arrête le serveur.
pub fn controle_demarrage_visio() -> Result<(), &'static str> {
    choix(
        std::env::var("ENT_VISIO_SERVICE").ok().as_deref(),
        std::env::var("ENT_ENV").ok().as_deref(),
    )
    .map(|_| ())
    .map_err(RefusService::message)
}

#[cfg(feature = "labo")]
fn simule() -> Option<(String, MediaPartage)> {
    use std::sync::OnceLock;
    static SERVICE: OnceLock<Arc<ent_visio::simule::ServeurSimule>> = OnceLock::new();
    let s = SERVICE.get_or_init(|| Arc::new(ent_visio::simule::ServeurSimule::new()));
    Some((ent_visio::simule::URL_SIMULEE.to_string(), s.clone()))
}

#[cfg(not(feature = "labo"))]
fn simule() -> Option<(String, MediaPartage)> {
    None
}

/// (adresse rendue aux appareils, adaptateur). 503 sans configuration.
pub(crate) fn serveur_media() -> Result<(String, MediaPartage), (StatusCode, String)> {
    let indisponible = || {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "visioconférence non configurée".to_string(),
        )
    };
    match choix(
        std::env::var("ENT_VISIO_SERVICE").ok().as_deref(),
        std::env::var("ENT_ENV").ok().as_deref(),
    ) {
        Ok(Service::Simule) => simule().ok_or_else(indisponible),
        Ok(Service::LiveKit) => {
            let url = std::env::var("ENT_LIVEKIT_URL").map_err(|_| indisponible())?;
            let cle = std::env::var("ENT_LIVEKIT_CLE_API").map_err(|_| indisponible())?;
            let secret = std::env::var("ENT_LIVEKIT_SECRET_API").map_err(|_| indisponible())?;
            // L'API se joint en http(s), les appareils se connectent en ws(s) : on dérive les deux de l'adresse configurée.
            let (url_api, url_publique) = adresses_serveur_media(&url).ok_or_else(indisponible)?;
            let config =
                ConfigLiveKit::nouvelle(&url_api, &cle, &secret).map_err(|_| indisponible())?;
            Ok((
                url_publique,
                Arc::new(LiveKit::new(config, TransportUreq::new())),
            ))
        }
        Err(_) => Err(indisponible()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// En production (`ENT_ENV` absent, vide, `prod` ou inconnu), le service simulé est refusé, feature ou non.
    #[test]
    fn simule_impossible_en_production() {
        for env in [
            None,
            Some(""),
            Some("prod"),
            Some("production"),
            Some("staging"),
        ] {
            assert_eq!(
                choix(Some("simule"), env),
                Err(RefusService::SimuleEnProduction),
                "{env:?}"
            );
        }
        let attendu = if cfg!(feature = "labo") {
            Ok(Service::Simule)
        } else {
            Err(RefusService::SimuleNonCompile)
        };
        assert_eq!(choix(Some("simule"), Some("lab")), attendu);
    }

    /// Garde-fou de construction : ni l'image de production ni les features par défaut n'activent le simulateur.
    #[test]
    fn simulateur_absent_des_features_par_defaut() {
        let manifeste = include_str!("../Cargo.toml");
        let features = manifeste
            .split("[features]")
            .nth(1)
            .unwrap()
            .split("\n[")
            .next()
            .unwrap();
        assert!(!features
            .lines()
            .any(|l| l.trim_start().starts_with("default") && l.contains("labo")));
        let visio = include_str!("../../ent-visio/Cargo.toml");
        assert!(!visio.lines().any(|l| l.trim_start().starts_with("default")));
    }

    /// L'image de production déclare `ENT_ENV=prod` et ne compile aucune feature : les deux verrous y sont fermés.
    #[test]
    fn image_de_production_sans_simulateur() {
        let image = include_str!("../../../Dockerfile");
        let instructions: Vec<&str> = image
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect();
        assert!(instructions.iter().any(|l| l.contains("ENT_ENV=prod")));
        assert!(!instructions
            .iter()
            .any(|l| l.contains("--features") || l.contains("--all-features")));
        assert!(!instructions.iter().any(|l| l.contains("ENT_VISIO_SERVICE")));
    }
}
