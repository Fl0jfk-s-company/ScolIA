//! Fin de campagne, attestation papier en masse et désaccord déclaré (socle 42). **Aucune règle métier** : séjour
//! repris, qualité du signataire, refus en ligne, état de la campagne sont jugés par le serveur ; ce modèle ne fait que
//! composer ce qui part (après contrôle de saisie) et dire ce qui va se passer avant de confirmer.

use chrono::NaiveDate;
use uuid::Uuid;

use super::modele_guichet::lire_date;

/// Texte de la confirmation de clôture de campagne.
pub const CONFIRMATION_CLORE: &str = "Fermer la campagne : plus aucun coupon papier ni aucune décision en ligne ne seront acceptés pour cette sortie. Les autorisations déjà recueillies restent au dossier.";

/// Une ligne cochable de l'attestation : élève, coche, signataire choisi (identifiant, vide si aucun).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneAttestation {
    pub participant: Uuid,
    pub coche: bool,
    pub signataire: String,
}

/// Ce qui part vers le serveur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttestationPreparee {
    pub lignes: Vec<(Uuid, Uuid)>,
    pub signee_le: NaiveDate,
}

/// Contrôle de saisie : au moins une ligne cochée, chacune avec son signataire, et la date portée par les coupons.
pub fn composer_attestation(
    lignes: &[LigneAttestation],
    date: &str,
) -> Result<AttestationPreparee, String> {
    let cochees: Vec<&LigneAttestation> = lignes.iter().filter(|l| l.coche).collect();
    if cochees.is_empty() {
        return Err("Cochez au moins un élève dont vous avez reçu le coupon papier.".into());
    }
    let Some(signee_le) = lire_date(date) else {
        return Err("Saisissez la date portée par les coupons.".into());
    };
    let mut sortie = Vec::with_capacity(cochees.len());
    for l in cochees {
        let Ok(s) = Uuid::parse_str(&l.signataire) else {
            return Err("Choisissez le signataire de chaque élève coché.".into());
        };
        sortie.push((l.participant, s));
    }
    Ok(AttestationPreparee {
        lignes: sortie,
        signee_le,
    })
}

/// Phrase de confirmation : l'attestation n'est jamais présumée, on dit ce qu'on atteste.
pub fn phrase_attestation(a: &AttestationPreparee) -> String {
    format!(
        "Vous attestez avoir reçu {} coupon(s) papier signé(s) le {}. Cette attestation ne remplace pas un scan et ne s'applique qu'à un séjour repris de l'ancien ENT : le serveur refuse tout autre cas.",
        a.lignes.len(),
        a.signee_le.format("%d/%m/%Y")
    )
}

/// Nombre de lignes cochées (affiché à voix haute).
pub fn nombre_coches(lignes: &[LigneAttestation]) -> usize {
    lignes.iter().filter(|l| l.coche).count()
}

/// Désaccord déclaré : élève et titulaire choisis.
pub fn composer_desaccord(participant: &str, titulaire: &str) -> Result<(Uuid, Uuid), String> {
    match (Uuid::parse_str(participant), Uuid::parse_str(titulaire)) {
        (Ok(p), Ok(t)) => Ok((p, t)),
        _ => Err("Choisissez l'élève et le titulaire de l'autorité parentale en désaccord.".into()),
    }
}

pub const CONFIRMATION_DESACCORD: &str = "Déclarer le désaccord bloque l'élève : il reste en suspens jusqu'à la décision motivée de la direction. Aucun responsable n'est informé de la position de l'autre.";

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn ligne(n: u128, coche: bool, s: Option<u128>) -> LigneAttestation {
        LigneAttestation {
            participant: id(n),
            coche,
            signataire: s.map(|x| id(x).to_string()).unwrap_or_default(),
        }
    }

    #[test]
    fn attestation_exige_une_ligne_cochee() {
        let e = composer_attestation(&[ligne(1, false, Some(9))], "2026-03-01").unwrap_err();
        assert!(e.contains("Cochez"));
    }

    #[test]
    fn attestation_exige_la_date_du_coupon() {
        assert!(composer_attestation(&[ligne(1, true, Some(9))], "").is_err());
        assert!(composer_attestation(&[ligne(1, true, Some(9))], "01/03/2026").is_err());
    }

    #[test]
    fn attestation_exige_un_signataire_par_ligne_cochee_seulement() {
        assert!(composer_attestation(&[ligne(1, true, None)], "2026-03-01").is_err());
        // une ligne non cochée sans signataire ne gêne pas
        let a = composer_attestation(
            &[ligne(1, true, Some(9)), ligne(2, false, None)],
            "2026-03-01",
        )
        .unwrap();
        assert_eq!(a.lignes, vec![(id(1), id(9))]);
        assert_eq!(a.signee_le, NaiveDate::from_ymd_opt(2026, 3, 1).unwrap());
    }

    #[test]
    fn la_confirmation_dit_le_nombre_et_la_date() {
        let a = composer_attestation(&[ligne(1, true, Some(9))], "2026-03-01").unwrap();
        let p = phrase_attestation(&a);
        assert!(p.contains("1 coupon(s)") && p.contains("01/03/2026"));
    }

    #[test]
    fn nombre_de_coches() {
        assert_eq!(
            nombre_coches(&[
                ligne(1, true, None),
                ligne(2, false, None),
                ligne(3, true, None)
            ]),
            2
        );
    }

    #[test]
    fn desaccord_demande_les_deux_choix() {
        assert!(composer_desaccord("", &id(2).to_string()).is_err());
        assert!(composer_desaccord(&id(1).to_string(), "").is_err());
        assert_eq!(
            composer_desaccord(&id(1).to_string(), &id(2).to_string()),
            Ok((id(1), id(2)))
        );
    }
}
