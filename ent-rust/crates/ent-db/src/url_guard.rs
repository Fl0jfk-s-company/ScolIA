//! Garde-fou : aucune connexion Postgres hors localhost pour le chantier ENT Rust.

use thiserror::Error;
use url::Url;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlGuardError {
    #[error("DATABASE_URL / ENT_DATABASE_URL manquant ou vide")]
    Missing,
    #[error("URL invalide: {0}")]
    Invalid(String),
    #[error("hôte non local refusé ({host}) — uniquement 127.0.0.1 / localhost")]
    RemoteHost { host: String },
}

/// Accepte uniquement des URL Postgres dont l'hôte est loopback.
pub fn assert_local_postgres_url(raw: &str) -> Result<Url, UrlGuardError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(UrlGuardError::Missing);
    }
    let parsed = Url::parse(trimmed).map_err(|e| UrlGuardError::Invalid(e.to_string()))?;
    // `?host=` et `?hostaddr=` remplacent l'hôte de l'adresse au moment de la connexion (sqlx) : refusés.
    if let Some((_, h)) = parsed
        .query_pairs()
        .find(|(k, _)| k == "host" || k == "hostaddr")
    {
        return Err(UrlGuardError::RemoteHost {
            host: h.into_owned(),
        });
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let ok = matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1");
    if !ok {
        return Err(UrlGuardError::RemoteHost { host });
    }
    Ok(parsed)
}

/// La base est exigée : `CI` ou `ENT_EXIGER_BASE` est défini (RG-D03, socle 27).
#[cfg(any(test, feature = "test-support"))]
pub fn base_exigee() -> bool {
    std::env::var_os("CI").is_some() || std::env::var_os("ENT_EXIGER_BASE").is_some()
}

/// URL de la base de test (feature `labo`). Absente : le test est ignoré en local, mais
/// **échoue** quand `CI` ou `ENT_EXIGER_BASE` est défini — un test qui ne vérifie rien ne doit
/// pas passer au vert (socle 5, S0, défaut n° 19 ; socle 27, RG-D03).
#[cfg(any(test, feature = "test-support"))]
pub fn url_labo_ou_echec() -> Option<String> {
    match std::env::var("ENT_DATABASE_URL") {
        Ok(u) if !u.trim().is_empty() => Some(u),
        _ if base_exigee() => {
            panic!("ENT_DATABASE_URL absente alors que CI ou ENT_EXIGER_BASE est défini : les tests sur base ne peuvent pas être ignorés (RG-D03)")
        }
        _ => {
            eprintln!("ENT_DATABASE_URL absente : test sur base ignoré en local (posez ENT_EXIGER_BASE=1 pour l'exiger)");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_loopback() {
        assert!(assert_local_postgres_url(
            "postgres://scola:pwd@127.0.0.1:5432/scola"
        )
        .is_ok());
        assert!(assert_local_postgres_url(
            "postgresql://scola:pwd@localhost:5432/scola"
        )
        .is_ok());
    }

    #[test]
    fn rejects_host_parameter() {
        for url in [
            "postgres://u:p@localhost/ent?host=db.exemple.invalid",
            "postgres://u:p@127.0.0.1/ent?sslmode=require&hostaddr=192.0.2.1",
        ] {
            assert!(assert_local_postgres_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn rejects_remote_scaleway_style() {
        let err = assert_local_postgres_url(
            "postgresql://u:p@51.158.57.80:20566/rdb",
        )
        .expect_err("must reject remote");
        match err {
            UrlGuardError::RemoteHost { host } => assert_eq!(host, "51.158.57.80"),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(
            assert_local_postgres_url("  ").unwrap_err(),
            UrlGuardError::Missing
        );
    }
}
