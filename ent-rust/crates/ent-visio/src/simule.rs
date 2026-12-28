//! Service média **simulé** (lot VI0) : démonstration locale et tests, sans serveur LiveKit. Aucune image ni son ne
//! circule ; le jeton rendu n'ouvre rien. Les gestes d'administration sont gardés en mémoire pour les tests.
//! Compilé seulement avec la feature `simule` ; son activation est soumise au garde-fou [`crate::service::choisir`].

use std::sync::Mutex;

use uuid::Uuid;

use crate::port::{DemandeJeton, DroitsMedia, ErreurMedia, JetonMedia, ServeurMedia};

/// Adresse rendue aux clients : domaine réservé `.invalid`, qui ne se résout jamais.
pub const URL_SIMULEE: &str = "wss://visio-simulee.invalid";

/// Un geste reçu par le service simulé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Geste {
    Jeton(DemandeJeton),
    Retrait(String, Uuid),
    Droits(String, Uuid, DroitsMedia),
    Fermeture(String),
}

#[derive(Debug, Default)]
pub struct ServeurSimule {
    gestes: Mutex<Vec<Geste>>,
}

impl ServeurSimule {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn gestes(&self) -> Vec<Geste> {
        self.gestes.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn noter(&self, g: Geste) {
        if let Ok(mut v) = self.gestes.lock() {
            // Démonstration : on ne garde que les derniers gestes.
            if v.len() >= 1000 {
                v.remove(0);
            }
            v.push(g);
        }
    }
}

impl ServeurMedia for ServeurSimule {
    fn emettre_jeton(&self, d: &DemandeJeton) -> Result<JetonMedia, ErreurMedia> {
        self.noter(Geste::Jeton(d.clone()));
        Ok(JetonMedia {
            jeton: format!("simule.{}.{}", d.salle, d.identite),
            expire_le: d.valide_jusqu_a,
        })
    }
    fn retirer(&self, salle: &str, identite: Uuid) -> Result<(), ErreurMedia> {
        self.noter(Geste::Retrait(salle.to_string(), identite));
        Ok(())
    }
    fn appliquer_droits(
        &self,
        salle: &str,
        identite: Uuid,
        droits: DroitsMedia,
    ) -> Result<(), ErreurMedia> {
        self.noter(Geste::Droits(salle.to_string(), identite, droits));
        Ok(())
    }
    fn fermer(&self, salle: &str) -> Result<(), ErreurMedia> {
        self.noter(Geste::Fermeture(salle.to_string()));
        Ok(())
    }
}
