//! Port `visio` (§6.3, §11.3) : le serveur média (LiveKit recommandé, Q-VI1) est derrière ce trait ; la crate n'en
//! dépend pas. Aucun STUN ni TURN tiers (R-VI30) : les identifiants TURN sont éphémères et émis par le serveur média.

use crate::vocab::RoleSalle;
use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Ce que l'ENT demande au serveur média après contrôle du contexte (R-VI2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandeJeton {
    /// Nom opaque de la salle (`regles::nom_media`), sans donnée personnelle (R-VI31).
    pub salle: String,
    /// Identifiant opaque de la personne (jamais son nom).
    pub identite: Uuid,
    /// Nom d'usage affiché (R-VI9).
    pub nom_affiche: String,
    pub role: RoleSalle,
    pub peut_publier: bool,
    pub peut_partager_ecran: bool,
    pub peut_moderer: bool,
    /// Micro et caméra permis (verrous de l'hôte) ; sans effet si `peut_publier` est faux.
    pub micro: bool,
    pub camera: bool,
    /// Envoi de données par le canal média. Faux pour un élève mineur : son chat passe par l'ENT (R-VI14).
    pub donnees: bool,
    pub valide_jusqu_a: DateTime<Utc>,
}

/// Droits de publication d'une personne déjà connectée (R-VI16 : on retire, puis on rend le droit ; on n'allume jamais).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DroitsMedia {
    pub micro: bool,
    pub camera: bool,
    pub ecran: bool,
    pub donnees: bool,
}

/// Jeton rendu : valable pour se connecter, jamais réutilisable comme lien (R-VI1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JetonMedia {
    pub jeton: String,
    pub expire_le: DateTime<Utc>,
}

/// Erreur du serveur média, sans détail interne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErreurMedia {
    Indisponible,
    SalleInconnue,
    Refuse,
}

/// Le serveur média (adaptateur : `livekit-api` au lot VI0 après la décision Q-VI1).
pub trait ServeurMedia {
    fn emettre_jeton(&self, d: &DemandeJeton) -> Result<JetonMedia, ErreurMedia>;
    /// Coupe une personne côté serveur média (R-VI3 : exclusion, fin de contexte, sortie du public).
    fn retirer(&self, salle: &str, identite: Uuid) -> Result<(), ErreurMedia>;
    /// Change les droits de publication d'une personne connectée (couper un micro, verrouiller, rendre la parole).
    fn appliquer_droits(
        &self,
        salle: &str,
        identite: Uuid,
        droits: DroitsMedia,
    ) -> Result<(), ErreurMedia>;
    /// Ferme la salle pour tous.
    fn fermer(&self, salle: &str) -> Result<(), ErreurMedia>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Double de test : conserve les demandes, ne touche à aucun réseau.
    struct Faux {
        vus: RefCell<Vec<DemandeJeton>>,
    }
    impl ServeurMedia for Faux {
        fn emettre_jeton(&self, d: &DemandeJeton) -> Result<JetonMedia, ErreurMedia> {
            self.vus.borrow_mut().push(d.clone());
            Ok(JetonMedia {
                jeton: "x".into(),
                expire_le: d.valide_jusqu_a,
            })
        }
        fn retirer(&self, _: &str, _: Uuid) -> Result<(), ErreurMedia> {
            Ok(())
        }
        fn appliquer_droits(&self, _: &str, _: Uuid, _: DroitsMedia) -> Result<(), ErreurMedia> {
            Ok(())
        }
        fn fermer(&self, _: &str) -> Result<(), ErreurMedia> {
            Ok(())
        }
    }

    #[test]
    fn le_port_est_utilisable_sans_reseau() {
        let f = Faux {
            vus: RefCell::new(vec![]),
        };
        let fin = chrono::Utc::now();
        let j = f
            .emettre_jeton(&DemandeJeton {
                salle: "s-1".into(),
                identite: Uuid::nil(),
                nom_affiche: "A".into(),
                role: RoleSalle::Participant,
                peut_publier: true,
                peut_partager_ecran: false,
                peut_moderer: false,
                micro: true,
                camera: true,
                donnees: true,
                valide_jusqu_a: fin,
            })
            .unwrap();
        assert_eq!(j.expire_le, fin);
        assert_eq!(f.vus.borrow().len(), 1);
    }
}
