//! DSN mensuelle de l'ENT (socle 49, lot RH17a ; `docs/socles/49_PAIE.md` §34.6) : génération du fichier de la norme NEODeS et brique de
//! contrôle locale. Fonctions pures : aucune horloge, aucun flottant, aucune écriture, aucun accès réseau, aucune dépendance autre que
//! `ent-paie` (empreinte SHA-256).
//!
//! * `generer` écrit le fichier d'une déclaration et rend ses anomalies ; `Fichier::deposable` applique R-RH55 (aucun dépôt avec une
//!   anomalie bloquante ; les non bloquantes se motivent).
//! * `controle` : formats, structure, cohérence des données (SIRET, NIR, agrégés). **Ne remplace pas DSN-Val.**
//! * `echeance` : le 5 ou le 15 du mois suivant, reporté au jour ouvrable (RR-34).
//! * `dictionnaire` : seul endroit où vivent numéros de rubrique et formats ; marqué [NV] (voir son en-tête).
//!
//! Signalements d'événements (arrêt, reprise, fin de contrat) : module `signalement` (RH18a). Hors de ce lot : retours et CRM (RH18b), persistance et droits (migration 2997), adaptateur depuis les bulletins
//! validés (RH17b), dépôt machine à machine.

pub mod adaptateur;
pub mod assemblage;
pub mod codes;
pub mod controle;
pub mod date;
pub mod dictionnaire;
pub mod echeance;
pub mod generation;
pub mod retour;
pub mod signalement;
pub mod types;

pub use controle::{controler_declaration, controler_texte, nir_valide, siret_valide};
pub use date::Date;
pub use echeance::{echeance_depot, jour_echeance, JourEcheance};
pub use generation::{decimal, generer};
pub use signalement::{delai_signalement, generer_signalement, Evenement, Signalement};
pub use types::*;
