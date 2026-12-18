//! Transport HTTP réel vers l'API d'administration du serveur média (LiveKit, Twirp), socle 33 lot VI1d.
//!
//! La brique `ent-visio` reste sans réseau : elle reçoit ce transport par injection. Délais courts (le serveur média
//! est sur le même réseau), aucun suivi de redirection, et l'erreur rendue ne contient jamais l'adresse ni le jeton.

use std::time::Duration;

use ent_visio::livekit::TransportHttp;
use ent_visio::port::ErreurMedia;

pub struct TransportUreq {
    agent: ureq::Agent,
}

impl TransportUreq {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            // Les statuts 4xx/5xx sont traduits ci-dessous, jamais une erreur opaque.
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(3)))
            .timeout_global(Some(Duration::from_secs(8)))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Default for TransportUreq {
    fn default() -> Self {
        Self::new()
    }
}

/// Statut HTTP du serveur média → erreur du port.
fn erreur_du_statut(statut: u16) -> Option<ErreurMedia> {
    match statut {
        200..=299 => None,
        404 => Some(ErreurMedia::SalleInconnue),
        401 | 403 => Some(ErreurMedia::Refuse),
        _ => Some(ErreurMedia::Indisponible),
    }
}

impl TransportHttp for TransportUreq {
    fn post_json(&self, url: &str, jeton: &str, corps: &str) -> Result<(), ErreurMedia> {
        let reponse = self
            .agent
            .post(url)
            .header("Authorization", &format!("Bearer {jeton}"))
            .content_type("application/json")
            .send(corps)
            .map_err(|_| ErreurMedia::Indisponible)?;
        match erreur_du_statut(reponse.status().as_u16()) {
            None => Ok(()),
            Some(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serveur HTTP minimal sur le port local : répond `statut`, renvoie la requête reçue.
    fn serveur(statut: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/twirp/livekit.RoomService/DeleteRoom",
            ecoute.local_addr().unwrap()
        );
        let fil = std::thread::spawn(move || {
            let (mut flux, _) = ecoute.accept().unwrap();
            // En-têtes et corps peuvent arriver en deux morceaux : lire jusqu'au `}` final du corps JSON.
            let mut recu = Vec::new();
            let mut tampon = [0u8; 4096];
            while !recu.ends_with(b"}") {
                let n = flux.read(&mut tampon).unwrap();
                if n == 0 {
                    break;
                }
                recu.extend_from_slice(&tampon[..n]);
            }
            let _ = write!(
                flux,
                "HTTP/1.1 {statut}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
            );
            String::from_utf8_lossy(&recu).to_string()
        });
        (url, fil)
    }

    #[test]
    fn succes_2xx_envoie_le_jeton_et_le_corps() {
        let (url, fil) = serveur("200 OK");
        TransportUreq::new()
            .post_json(&url, "abc.def", r#"{"room":"r"}"#)
            .unwrap();
        let requete = fil.join().unwrap();
        assert!(requete.starts_with("POST /twirp/livekit.RoomService/DeleteRoom"));
        assert!(requete
            .to_lowercase()
            .contains("authorization: bearer abc.def"));
        assert!(requete
            .to_lowercase()
            .contains("content-type: application/json"));
        assert!(requete.contains(r#"{"room":"r"}"#));
    }

    #[test]
    fn statuts_traduits() {
        for (statut, attendu) in [
            ("404 Not Found", ErreurMedia::SalleInconnue),
            ("403 Forbidden", ErreurMedia::Refuse),
            ("500 Internal Server Error", ErreurMedia::Indisponible),
        ] {
            let (url, fil) = serveur(statut);
            let r = TransportUreq::new().post_json(&url, "j", "{}");
            fil.join().unwrap();
            assert_eq!(r, Err(attendu), "{statut}");
        }
    }

    #[test]
    fn serveur_injoignable_est_indisponible() {
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x", ecoute.local_addr().unwrap());
        drop(ecoute);
        assert_eq!(
            TransportUreq::new().post_json(&url, "j", "{}"),
            Err(ErreurMedia::Indisponible)
        );
    }

    #[test]
    fn statuts_hors_2xx() {
        assert_eq!(erreur_du_statut(204), None);
        assert_eq!(erreur_du_statut(302), Some(ErreurMedia::Indisponible));
    }
}
