//! Envoi HTTP selon la plateforme. Renvoie `(statut, corps texte)`.

use crate::{ApiError, Methode};

/// Façon de prouver la session à ent-api.
#[derive(Clone, Copy)]
#[cfg_attr(not(any(target_arch = "wasm32", feature = "natif")), allow(dead_code))]
pub(crate) enum Auth<'a> {
    /// Aucune session (connexion, routes publiques).
    Aucun,
    /// Jeton Bearer (applis mobiles, tests contre le backend).
    Bearer(&'a str),
    /// Cookie `HttpOnly` de session web, joint par le navigateur lui-même (même origine) :
    /// le code n'a jamais le jeton. Seul l'en-tête anti-CSRF est ajouté.
    Cookie,
    /// Jeton de préinscription (S2-3) : remis après vérification de l'e-mail, gardé en
    /// mémoire seulement, envoyé dans l'en-tête `X-Preinscription`.
    Preinscription(&'a str),
}

/// En-tête du jeton de préinscription (`ent-api/src/inscriptions.rs`).
#[cfg_attr(not(any(target_arch = "wasm32", feature = "natif")), allow(dead_code))]
pub(crate) const EN_TETE_PREINSCRIPTION: &str = "X-Preinscription";

/// En-tête anti-CSRF exigé par le relais `/web` (voir `ent-web-session`).
#[cfg_attr(not(any(target_arch = "wasm32", feature = "natif")), allow(dead_code))]
pub(crate) const EN_TETE_CSRF: &str = "X-ENT-CSRF";

#[cfg(target_arch = "wasm32")]
pub(crate) async fn envoyer(
    methode: Methode,
    url: &str,
    auth: Auth<'_>,
    corps: Option<serde_json::Value>,
) -> Result<(u16, String), ApiError> {
    use gloo_net::http::Request;

    let mut req = match methode {
        Methode::Get => Request::get(url),
        Methode::Post => Request::post(url),
        Methode::Put => Request::put(url),
        Methode::Patch => Request::patch(url),
        Methode::Delete => Request::delete(url),
    };
    req = req.header("Accept", "application/json");
    match auth {
        Auth::Bearer(j) => req = req.header("Authorization", &format!("Bearer {j}")),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    let reponse = match corps {
        Some(c) => {
            req.json(&c)
                .map_err(|e| ApiError::Reseau(e.to_string()))?
                .send()
                .await
        }
        None => req.send().await,
    }
    .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status();
    let texte = reponse.text().await.unwrap_or_default();
    Ok((statut, texte))
}

#[cfg(all(not(target_arch = "wasm32"), feature = "natif"))]
pub(crate) async fn envoyer(
    methode: Methode,
    url: &str,
    auth: Auth<'_>,
    corps: Option<serde_json::Value>,
) -> Result<(u16, String), ApiError> {
    let client = reqwest::Client::new();
    let mut req = match methode {
        Methode::Get => client.get(url),
        Methode::Post => client.post(url),
        Methode::Put => client.put(url),
        Methode::Patch => client.patch(url),
        Methode::Delete => client.delete(url),
    };
    req = req.header("Accept", "application/json");
    match auth {
        Auth::Bearer(j) => req = req.bearer_auth(j),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    if let Some(c) = corps {
        req = req.json(&c);
    }
    let reponse = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status().as_u16();
    let texte = reponse.text().await.unwrap_or_default();
    Ok((statut, texte))
}

/// Rendu serveur sans transport : les données métier sont chargées côté navigateur.
#[cfg(all(not(target_arch = "wasm32"), not(feature = "natif")))]
pub(crate) async fn envoyer(
    _methode: Methode,
    _url: &str,
    _auth: Auth<'_>,
    _corps: Option<serde_json::Value>,
) -> Result<(u16, String), ApiError> {
    Err(ApiError::Indisponible)
}

/// `GET` d'un contenu binaire (pièces jointes). Renvoie `(statut, octets)`.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn envoyer_octets(url: &str, auth: Auth<'_>) -> Result<(u16, Vec<u8>), ApiError> {
    use gloo_net::http::Request;

    let mut req = Request::get(url);
    match auth {
        Auth::Bearer(j) => req = req.header("Authorization", &format!("Bearer {j}")),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    let reponse = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status();
    let octets = reponse
        .binary()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok((statut, octets))
}

#[cfg(all(not(target_arch = "wasm32"), feature = "natif"))]
pub(crate) async fn envoyer_octets(url: &str, auth: Auth<'_>) -> Result<(u16, Vec<u8>), ApiError> {
    let mut req = reqwest::Client::new().get(url);
    match auth {
        Auth::Bearer(j) => req = req.bearer_auth(j),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    let reponse = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status().as_u16();
    let octets = reponse
        .bytes()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok((statut, octets.to_vec()))
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "natif")))]
pub(crate) async fn envoyer_octets(
    _url: &str,
    _auth: Auth<'_>,
) -> Result<(u16, Vec<u8>), ApiError> {
    Err(ApiError::Indisponible)
}

/// `POST` JSON dont la réponse est un contenu binaire (PDF rendu par la requête). `(statut, octets)`.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn envoyer_octets_post(
    url: &str,
    auth: Auth<'_>,
    corps: Option<serde_json::Value>,
) -> Result<(u16, Vec<u8>), ApiError> {
    use gloo_net::http::Request;

    let mut req = Request::post(url);
    match auth {
        Auth::Bearer(j) => req = req.header("Authorization", &format!("Bearer {j}")),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    let reponse = match corps {
        Some(c) => {
            req.json(&c)
                .map_err(|e| ApiError::Reseau(e.to_string()))?
                .send()
                .await
        }
        None => req.send().await,
    }
    .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status();
    let octets = reponse
        .binary()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok((statut, octets))
}

#[cfg(all(not(target_arch = "wasm32"), feature = "natif"))]
pub(crate) async fn envoyer_octets_post(
    url: &str,
    auth: Auth<'_>,
    corps: Option<serde_json::Value>,
) -> Result<(u16, Vec<u8>), ApiError> {
    let mut req = reqwest::Client::new().post(url);
    match auth {
        Auth::Bearer(j) => req = req.bearer_auth(j),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    if let Some(c) = corps {
        req = req.json(&c);
    }
    let reponse = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status().as_u16();
    let octets = reponse
        .bytes()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok((statut, octets.to_vec()))
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "natif")))]
pub(crate) async fn envoyer_octets_post(
    _url: &str,
    _auth: Auth<'_>,
    _corps: Option<serde_json::Value>,
) -> Result<(u16, Vec<u8>), ApiError> {
    Err(ApiError::Indisponible)
}

/// `PUT` d'un fichier vers une adresse d'envoi signée (stockage objet, ou relais local en labo). Les en-têtes signés sont
/// ceux remis avec l'adresse ; `Content-Length` est posé par le navigateur (il refuse qu'un script l'écrive).
#[cfg(target_arch = "wasm32")]
pub(crate) async fn envoyer_contenu(
    url: &str,
    auth: Auth<'_>,
    en_tetes: &[(String, String)],
    octets: &[u8],
) -> Result<u16, ApiError> {
    use gloo_net::http::Request;

    let mut req = Request::put(url);
    match auth {
        Auth::Bearer(j) => req = req.header("Authorization", &format!("Bearer {j}")),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    for (n, v) in en_tetes {
        if !n.eq_ignore_ascii_case("content-length") {
            req = req.header(n, v);
        }
    }
    let reponse = req
        .body(js_sys::Uint8Array::from(octets))
        .map_err(|e| ApiError::Reseau(e.to_string()))?
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok(reponse.status())
}

#[cfg(all(not(target_arch = "wasm32"), feature = "natif"))]
pub(crate) async fn envoyer_contenu(
    url: &str,
    auth: Auth<'_>,
    en_tetes: &[(String, String)],
    octets: &[u8],
) -> Result<u16, ApiError> {
    let mut req = reqwest::Client::new().put(url).body(octets.to_vec());
    match auth {
        Auth::Bearer(j) => req = req.bearer_auth(j),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    for (n, v) in en_tetes {
        if !n.eq_ignore_ascii_case("content-length") {
            req = req.header(n.as_str(), v.as_str());
        }
    }
    let r = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok(r.status().as_u16())
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "natif")))]
pub(crate) async fn envoyer_contenu(
    _url: &str,
    _auth: Auth<'_>,
    _en_tetes: &[(String, String)],
    _octets: &[u8],
) -> Result<u16, ApiError> {
    Err(ApiError::Indisponible)
}

/// `POST` d'un fichier brut (dépôt d'un PDF à vérifier) ; rend le statut et le corps de la réponse.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn envoyer_fichier(
    url: &str,
    auth: Auth<'_>,
    type_contenu: &str,
    octets: Vec<u8>,
) -> Result<(u16, Vec<u8>), ApiError> {
    use gloo_net::http::Request;

    let mut req = Request::post(url).header("Content-Type", type_contenu);
    if let Auth::Cookie = auth {
        req = req.header(EN_TETE_CSRF, "1");
    }
    let reponse = req
        .body(js_sys::Uint8Array::from(octets.as_slice()))
        .map_err(|e| ApiError::Reseau(e.to_string()))?
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status();
    let corps = reponse
        .binary()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok((statut, corps))
}

#[cfg(all(not(target_arch = "wasm32"), feature = "natif"))]
pub(crate) async fn envoyer_fichier(
    url: &str,
    auth: Auth<'_>,
    type_contenu: &str,
    octets: Vec<u8>,
) -> Result<(u16, Vec<u8>), ApiError> {
    let mut req = reqwest::Client::new()
        .post(url)
        .header("Content-Type", type_contenu)
        .body(octets);
    if let Auth::Cookie = auth {
        req = req.header(EN_TETE_CSRF, "1");
    }
    let reponse = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status().as_u16();
    let corps = reponse
        .bytes()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    Ok((statut, corps.to_vec()))
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "natif")))]
pub(crate) async fn envoyer_fichier(
    _url: &str,
    _auth: Auth<'_>,
    _type_contenu: &str,
    _octets: Vec<u8>,
) -> Result<(u16, Vec<u8>), ApiError> {
    Err(ApiError::Indisponible)
}

/// En-tête de pagination d'ent-api (`GET /messages/fils`).
#[cfg_attr(not(any(target_arch = "wasm32", feature = "natif")), allow(dead_code))]
const EN_TETE_CURSEUR: &str = "x-curseur-suivant";

/// `GET` d'une liste paginée : `(statut, corps, curseur de la page suivante)`.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn envoyer_page(
    url: &str,
    auth: Auth<'_>,
) -> Result<(u16, String, Option<String>), ApiError> {
    use gloo_net::http::Request;

    let mut req = Request::get(url).header("Accept", "application/json");
    match auth {
        Auth::Bearer(j) => req = req.header("Authorization", &format!("Bearer {j}")),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    let reponse = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status();
    let curseur = reponse.headers().get(EN_TETE_CURSEUR);
    let texte = reponse.text().await.unwrap_or_default();
    Ok((statut, texte, curseur))
}

#[cfg(all(not(target_arch = "wasm32"), feature = "natif"))]
pub(crate) async fn envoyer_page(
    url: &str,
    auth: Auth<'_>,
) -> Result<(u16, String, Option<String>), ApiError> {
    let mut req = reqwest::Client::new()
        .get(url)
        .header("Accept", "application/json");
    match auth {
        Auth::Bearer(j) => req = req.bearer_auth(j),
        Auth::Cookie => req = req.header(EN_TETE_CSRF, "1"),
        Auth::Preinscription(j) => req = req.header(EN_TETE_PREINSCRIPTION, j),
        Auth::Aucun => {}
    }
    let reponse = req
        .send()
        .await
        .map_err(|e| ApiError::Reseau(e.to_string()))?;
    let statut = reponse.status().as_u16();
    let curseur = reponse
        .headers()
        .get(EN_TETE_CURSEUR)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let texte = reponse.text().await.unwrap_or_default();
    Ok((statut, texte, curseur))
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "natif")))]
pub(crate) async fn envoyer_page(
    _url: &str,
    _auth: Auth<'_>,
) -> Result<(u16, String, Option<String>), ApiError> {
    Err(ApiError::Indisponible)
}
