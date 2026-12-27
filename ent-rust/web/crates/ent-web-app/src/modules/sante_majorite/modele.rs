//! Logique d'écran des accès rouverts par l'élève majeur : qui est ouvert, qui peut l'être.

use ent_web_api::{AccesMajeur, CompteLie};
use uuid::Uuid;

pub fn nom_compte(comptes: &[CompteLie], user_id: Uuid) -> String {
    comptes
        .iter()
        .find(|c| c.user_id == user_id)
        .and_then(|c| c.nom.clone())
        .unwrap_or_else(|| "Compte sans nom".to_string())
}

/// L'accès en cours d'un compte, s'il en a un.
pub fn acces_ouvert(acces: &[AccesMajeur], user_id: Uuid) -> Option<Uuid> {
    acces
        .iter()
        .find(|a| a.user_id == user_id && a.revoque_le.is_none())
        .map(|a| a.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_acces_revoque_ne_compte_pas() {
        let parent = Uuid::from_u128(1);
        let t = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let mut a = AccesMajeur {
            id: Uuid::from_u128(2),
            user_id: parent,
            ouvert_le: t,
            revoque_le: None,
        };
        assert_eq!(acces_ouvert(std::slice::from_ref(&a), parent), Some(a.id));
        a.revoque_le = Some(t);
        assert_eq!(acces_ouvert(&[a], parent), None);
        assert_eq!(nom_compte(&[], parent), "Compte sans nom");
    }
}
