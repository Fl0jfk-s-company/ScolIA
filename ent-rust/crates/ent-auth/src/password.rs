use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use password_hash::rand_core::OsRng;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PasswordError {
    #[error("échec hash mot de passe")]
    Hash,
    #[error("échec vérification mot de passe")]
    Verify,
}

pub fn hash_password(password: &str) -> Result<String, PasswordError> {
    let salt = SaltString::generate(&mut OsRng);
    let argon = Argon2::default();
    argon
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|_| PasswordError::Hash)
}

pub fn verify_password(password: &str, password_hash: &str) -> Result<bool, PasswordError> {
    let parsed = PasswordHash::new(password_hash).map_err(|_| PasswordError::Verify)?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

/// Lot A8 : l'empreinte a-t-elle été calculée avec d'autres paramètres que ceux d'aujourd'hui ? Elle est alors
/// recalculée à la prochaine connexion réussie, seul moment où le mot de passe est connu.
pub fn besoin_de_rehacher(password_hash: &str) -> bool {
    let Ok(p) = PasswordHash::new(password_hash) else {
        return true;
    };
    let actuel = Argon2::default();
    let voulu = actuel.params();
    let nombre = |nom: &str| p.params.get(nom).and_then(|v| v.decimal().ok());
    p.algorithm.as_str() != "argon2id"
        || nombre("m") != Some(voulu.m_cost())
        || nombre("t") != Some(voulu.t_cost())
        || nombre("p") != Some(voulu.p_cost())
}

#[cfg(test)]
mod tests_rehachage {
    use super::*;

    #[test]
    fn seule_une_empreinte_ancienne_est_a_refaire() {
        assert!(!besoin_de_rehacher(&hash_password("une phrase assez longue").unwrap()));
        assert!(besoin_de_rehacher("$argon2id$v=19$m=4096,t=1,p=1$c2FsdHNhbHRzYWx0$0000000000000000000000000000000000000000000"));
        assert!(besoin_de_rehacher("illisible"));
    }
}
