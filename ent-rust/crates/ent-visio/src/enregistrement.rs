//! Port `enregistrement` (socle 33, §12, lot VI8) : la captation d'une session (LiveKit Egress plus tard) est derrière ce
//! trait. **Aucune implémentation réelle n'existe encore** ; la seule implémentation (simulée) vit dans `ent-db`, sous la
//! feature `labo`, absente des binaires de production.

use crate::port::ErreurMedia;
use uuid::Uuid;

/// Ce que l'ENT demande au service d'enregistrement après avoir vérifié les accords (R-VI23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandeEnregistrement {
    pub enregistrement_id: Uuid,
    /// Nom opaque de la salle (R-VI31).
    pub salle: String,
    /// `true` : seulement l'écran partagé et la voix de l'hôte (défaut, S-3306).
    pub ecran_et_voix_hote_seulement: bool,
    /// **Liste d'admission** : seules ces identités sont captées (l'hôte, puis les élèves avec accord). Une personne
    /// qui entre ensuite n'est jamais captée (refus par défaut).
    pub identites_captees: Vec<Uuid>,
}

/// Fichier produit à l'arrêt : clé opaque du stockage privé et taille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjetEnregistre {
    pub cle_objet: String,
    pub octets: i64,
}

pub trait ServiceEnregistrement {
    /// Démarre la captation ; rend la référence opaque à passer à `arreter`.
    fn demarrer(&self, d: &DemandeEnregistrement) -> Result<String, ErreurMedia>;
    fn arreter(&self, reference: &str) -> Result<ObjetEnregistre, ErreurMedia>;
    /// Efface définitivement l'objet (retrait, fin de période, R-VI24). Idempotent.
    fn effacer(&self, cle_objet: &str) -> Result<(), ErreurMedia>;
}
