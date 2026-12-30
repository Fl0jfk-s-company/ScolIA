//! Socle 40 (restauration), lot R10 : QR du jour de l'élève et règles du self sans réseau. Règles pures.
//!
//! * le QR montré par l'appli change chaque jour : `SR1.<élève>.<code>`, le code venant du secret de
//!   l'établissement, de l'élève et du jour ; une capture d'écran ne vaut que ce jour-là ;
//! * l'appareil du self ne reçoit jamais le secret : seulement l'empreinte attendue de chaque élève pour le jour ;
//! * un geste pris sans réseau garde son heure ; le serveur ne l'accepte que dans les 48 heures.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::code_badge_depuis_octets;

/// Préfixe (et version) du QR du jour.
pub const PREFIXE_QR_REPAS: &str = "SR1.";
/// Durée pendant laquelle un geste pris sans réseau est encore accepté.
pub const GESTE_SELF_VALIDITE_HEURES: i64 = 48;
/// Avance tolérée de l'horloge de l'appareil.
pub const GESTE_SELF_AVANCE_MINUTES: i64 = 5;

fn code_du_jour(secret: Uuid, eleve: Uuid, jour: NaiveDate) -> String {
    let mut h = Sha256::new();
    h.update(secret.as_bytes());
    h.update(eleve.as_bytes());
    h.update(jour.to_string().as_bytes());
    let out = h.finalize();
    let mut o = [0u8; 10];
    o.copy_from_slice(&out[..10]);
    code_badge_depuis_octets(o)
}

/// Contenu du QR d'un élève pour un jour.
pub fn charge_qr_repas(secret: Uuid, eleve: Uuid, jour: NaiveDate) -> String {
    format!(
        "{PREFIXE_QR_REPAS}{}.{}",
        eleve.simple(),
        code_du_jour(secret, eleve, jour)
    )
}

/// Ce qu'un lecteur a lu est-il un QR de repas (bon ou périmé) ?
pub fn est_qr_repas(saisi: &str) -> bool {
    saisi.trim().to_uppercase().starts_with(PREFIXE_QR_REPAS)
}

/// L'élève désigné par un QR **du jour** ; `None` si le QR est d'un autre jour, faux ou malformé.
pub fn verifier_qr_repas(saisi: &str, secret: Uuid, jour: NaiveDate) -> Option<Uuid> {
    let s = saisi.trim().to_uppercase();
    let reste = s.strip_prefix(PREFIXE_QR_REPAS)?;
    let (eleve, code) = reste.split_once('.')?;
    let eleve = Uuid::parse_str(eleve).ok()?;
    (code_du_jour(secret, eleve, jour) == code).then_some(eleve)
}

/// L'heure d'un geste pris sur l'appareil est-elle acceptable ?
pub fn geste_self_dans_les_temps(geste: DateTime<Utc>, maintenant: DateTime<Utc>) -> bool {
    geste <= maintenant + Duration::minutes(GESTE_SELF_AVANCE_MINUTES)
        && geste >= maintenant - Duration::hours(GESTE_SELF_VALIDITE_HEURES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, j).unwrap()
    }

    #[test]
    fn le_qr_vaut_pour_son_eleve_son_jour_et_son_etablissement() {
        let (secret, eleve) = (Uuid::from_u128(7), Uuid::from_u128(42));
        let qr = charge_qr_repas(secret, eleve, jour(14));
        assert!(est_qr_repas(&qr));
        assert_eq!(verifier_qr_repas(&qr, secret, jour(14)), Some(eleve));
        assert_eq!(
            verifier_qr_repas(&qr.to_lowercase(), secret, jour(14)),
            Some(eleve)
        );
        assert_eq!(
            verifier_qr_repas(&qr, secret, jour(15)),
            None,
            "périmé le lendemain"
        );
        assert_eq!(verifier_qr_repas(&qr, Uuid::from_u128(8), jour(14)), None);
        let autre = format!(
            "{PREFIXE_QR_REPAS}{}.{}",
            Uuid::from_u128(43).simple(),
            qr.rsplit('.').next().unwrap()
        );
        assert_eq!(
            verifier_qr_repas(&autre, secret, jour(14)),
            None,
            "le code d'un autre ne sert pas"
        );
        assert_eq!(
            verifier_qr_repas("SR1.n-importe-quoi", secret, jour(14)),
            None
        );
        assert!(!est_qr_repas("0123456789ABCDEF"));
    }

    #[test]
    fn un_geste_vaut_quarante_huit_heures_sans_venir_du_futur() {
        let m = DateTime::parse_from_rfc3339("2026-12-14T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert!(geste_self_dans_les_temps(m, m));
        assert!(geste_self_dans_les_temps(m + Duration::minutes(4), m));
        assert!(!geste_self_dans_les_temps(m + Duration::minutes(6), m));
        assert!(geste_self_dans_les_temps(m - Duration::hours(47), m));
        assert!(!geste_self_dans_les_temps(m - Duration::hours(49), m));
    }
}
