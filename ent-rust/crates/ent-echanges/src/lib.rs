//! Brique `echanges` du socle 9 (interopérabilité), lot X1 — **logique pure**.
//!
//! Ce crate ne touche ni la base, ni le réseau, ni l'horloge (`docs/socles/09_INTEROP.md`
//! §6.1-6.3) : il porte le **contrat de connecteur** (déclaration, catalogue, statut `Bloque`)
//! et les **garde-fous d'identité du fichier** (empreinte, version, UAI, année, ancienneté).
//! La persistance (migrations 3900-3902), les droits et les écrans viennent ensuite.
//!
//! Principe : on ne devine jamais un format (D-019, R-X5) ; un fichier qui ne passe pas les
//! garde-fous n'est ni lu ni conservé au-delà de la quarantaine (R-X6).

pub mod catalogue;
pub mod differences;
pub mod edt_logiciels;
pub mod facture_xml;
pub mod garde_fous;
pub mod memoire_source;
pub mod rapprochement;
pub mod siecle;
pub mod sts;
mod sts_entete;
pub mod sts_structure;
pub mod xml_sur;

pub use catalogue::{
    Canal, Catalogue, ConnecteurDecl, ErreurCatalogue, Famille, ProfilEtab, Sens, StatutConnecteur,
};
pub use differences::{
    application_automatique, b_devient_e, classer, Action, Classe, ConditionsAuto, Decision,
    Entrant as ValeurEntrante, Val,
};
pub use garde_fous::{
    empreinte_sha256, evaluer_fichier, ContexteEtablissement, Identification, Motif, Verdict,
};
pub use memoire_source::{
    empreinte_champ, normaliser, ChampSource, FonctionHmac, Normalisation, VERSION_CLE,
    VERSION_NORMALISATION,
};
pub use rapprochement::{
    dedoublonner_lot, rapprocher, viser_la_meme_entite, Candidat, CleCorrespondance, Domaine,
    Entrant, Identite, Memoire, Nature, Rapprochement, TypeEntite,
};
