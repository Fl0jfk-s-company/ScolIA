//! Moteur de calcul de la paie de l'ENT (socle 49, lot RH12 ; `docs/socles/49_PAIE.md` §34.3, §35.4, §36).
//!
//! * **Fonction pure et rejouable** (R-RH51) : `calculer(entrées, référentiel à date, cumuls)` → bulletin. Entiers seulement (centimes,
//!   millionièmes, centièmes d'heure), aucune horloge, aucun flottant, aucune dépendance. Chaque bulletin garde la version de chaque
//!   valeur lue et une empreinte SHA-256 : `rejouer` redonne le même bulletin au centime.
//! * **Aucune valeur réglementaire dans le code** (R-RH53) : les taux, plafonds, seuils et grilles sont lus dans le référentiel de RH11
//!   (`codes` liste ce qui est lu). Ce crate ne contient que des règles de calcul.
//! * **Catalogue fermé** de rubriques (D-048) et **profils limités** à un établissement scolaire : non-cadre, cadre, apprenti,
//!   stagiaire gratifié (CDD en indicateur, temps partiel par les heures du contrat).
//! * **Contrôles** avant validation (RHP-286).
//!
//! Hors de ce lot : absences, maintien et IJSS (RH13), bulletins en PDF (RH16), DSN (RH17), paiements et comptabilité (RH19).
//! Les règles marquées [NV] dans `calcul` attendent la validation de l'expert paie (K-RH10, Q-RH5).

pub mod absences;
pub mod annualisation;
pub mod calcul;
pub mod catalogue;
pub mod conges;
pub mod ecritures;
pub mod taxes;
pub mod codes;
pub mod controles;
pub mod empreinte;
pub mod majorations;
pub mod montant;
pub mod referentiel;
pub mod types;

pub use calcul::{
    calculer, empreinte_de, prorata_plafond, reconstituer, rejouer, valider,
};
pub use controles::{bloque, controler, parametres_manquants, ContexteControle};
pub use referentiel::{ReferenceUtilisee, Referentiel};
pub use types::*;
