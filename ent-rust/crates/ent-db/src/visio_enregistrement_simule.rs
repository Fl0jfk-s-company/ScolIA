//! **Service d'enregistrement SIMULÉ** (socle 33, lot VI8) : aucune captation, aucun fichier. Compilé seulement pour les
//! tests et le labo (`#[cfg(any(test, feature = "labo"))]` sur la déclaration du module), donc **absent du binaire de
//! production** ; le `Dockerfile` refuse en plus une image contenant sa marque. Il refuse aussi de s'activer hors d'un
//! environnement explicitement non productif (deuxième barrière).

use ent_visio::enregistrement::{DemandeEnregistrement, ObjetEnregistre, ServiceEnregistrement};
use ent_visio::port::ErreurMedia;
use std::sync::Mutex;

/// Marque cherchée dans le binaire de production par le `Dockerfile`.
pub const MARQUE: &str = "SERVICE_ENREGISTREMENT_SIMULE";

/// Porte pure : `ENT_ENV` doit désigner explicitement un environnement non productif ET la variable
/// `ENT_VISIO_ENREGISTREMENT` doit valoir `simule`. Toute autre valeur (dont l'absence) : fermé.
pub fn simulation_permise(ent_env: Option<&str>, reglage: Option<&str>) -> bool {
    let non_prod = ent_env
        .map(|v| v.trim().to_ascii_lowercase())
        .is_some_and(|v| {
            matches!(
                v.as_str(),
                "lab" | "labo" | "dev" | "local" | "test" | "demo" | "démo"
            )
        });
    non_prod && reglage.is_some_and(|v| v.trim() == "simule")
}

/// Double en mémoire : retient les demandes et les effacements (lisibles par les tests).
#[derive(Default)]
pub struct EnregistrementSimule {
    pub demandes: Mutex<Vec<DemandeEnregistrement>>,
    pub effaces: Mutex<Vec<String>>,
}

impl EnregistrementSimule {
    pub fn marque(&self) -> &'static str {
        MARQUE
    }
}

impl ServiceEnregistrement for EnregistrementSimule {
    fn demarrer(&self, d: &DemandeEnregistrement) -> Result<String, ErreurMedia> {
        self.demandes
            .lock()
            .map_err(|_| ErreurMedia::Indisponible)?
            .push(d.clone());
        Ok(format!("{MARQUE}-{}", d.enregistrement_id))
    }
    fn arreter(&self, reference: &str) -> Result<ObjetEnregistre, ErreurMedia> {
        Ok(ObjetEnregistre {
            cle_objet: format!("simule/{reference}"),
            octets: 0,
        })
    }
    fn effacer(&self, cle_objet: &str) -> Result<(), ErreurMedia> {
        self.effaces
            .lock()
            .map_err(|_| ErreurMedia::Indisponible)?
            .push(cle_objet.to_string());
        Ok(())
    }
}
