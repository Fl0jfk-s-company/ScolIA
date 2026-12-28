//! Noyau de l'application : session, droits, navigation, coquille, erreurs, dates.
//! Les modules métier en dépendent ; le noyau ne dépend d'aucun module, sauf de la
//! configuration publique de connexion.

pub mod acces_inclusion;
pub mod adresse;
pub mod cle_envoi;
pub mod confirmer_passkey;
pub mod coquille;
pub mod dialogue;
pub mod droits;
pub mod droits_moteur;
pub mod ecriture;
pub mod erreurs;
pub mod expiration;
pub mod navigation;
pub mod non_lus;
pub mod portail;
pub mod portee;
pub mod reconnexion;
pub mod session;
pub mod telechargement;
pub mod temps;
pub mod webauthn;
