//! Types JSON partagés entre `ent-api` (serveur) et le frontend Leptos (`ent-rust/web`).
//!
//! **Lot 1** (docs/ENT_TYPES_PROPOSITION.md) : appel, emploi du temps, session.
//!
//! Règles :
//! - aucune dépendance serveur (sqlx, ent-db, domain-eleve, axum) ; compile en WebAssembly ;
//! - le JSON est **identique** à celui produit aujourd'hui par `ent-api` : mêmes noms
//!   de champs, mêmes attributs serde. Vérifié par un test « aller-retour » contre le
//!   vrai backend (`ent-rust/web/crates/ent-web-server/tests/contre_backend.rs`) ;
//! - pas de logique métier ; les états restent des chaînes (`"present"`, `"clos"`…)
//!   tant que leur typage n'a pas été décidé ;
//! - `ent-api` **n'utilise pas encore** ces types : la bascule se fera lot par lot,
//!   avec réexport des noms dans `ent-api/src/dto.rs` et un trait de conversion local
//!   (`VersDto`), voir la proposition.

pub mod absences_personnels;
pub mod acces_traces;
pub mod accueil;
pub mod afaire;
pub mod agenda;
pub mod appel;
pub mod assiduite;
pub mod auth;
pub mod cahier;
pub mod cahier_c10;
pub mod cahier_c2;
pub mod cahier_c3;
pub mod cahier_c4;
pub mod cahier_c5;
pub mod cahier_c6;
pub mod cahier_c7;
pub mod cahier_c8;
pub mod cahier_c9;
pub mod cdi;
pub mod communication;
pub mod competences;
pub mod competences_suivi;
pub mod comptabilite;
pub mod comptabilite_achats;
pub mod comptabilite_notes_frais;
pub mod comptabilite_pieces;
pub mod comptabilite_recurrences;
pub mod comptabilite_regie;
pub mod comptabilite_reglementaire;
pub mod conseils;
pub mod demandes;
pub mod discipline;
pub mod discipline_d1;
pub mod discipline_d2;
pub mod discipline_d3;
pub mod documents_coffre;
pub mod documents_courrier;
pub mod dossier;
pub mod dossier_droits_parents;
pub mod dossier_foyers;
pub mod dossier_liens_juridiques;
pub mod edt;
pub mod edt_s2;
pub mod eleve_protection;
pub mod eleve_synthese;
pub mod erreurs;
pub mod evaluations;
pub mod evaluations_v10;
pub mod evaluations_v11;
pub mod evaluations_v14;
pub mod evaluations_v15;
pub mod evaluations_v16;
pub mod evaluations_v3;
pub mod evaluations_v3f;
pub mod evaluations_v4;
pub mod evaluations_v4b;
pub mod evaluations_v5;
pub mod evaluations_v6;
pub mod evaluations_v7;
pub mod evaluations_v8;
pub mod examens;
pub mod finances;
pub mod finances_comptes;
pub mod finances_grilles;
pub mod frm;
pub mod fusion;
pub mod identifiants;
pub mod identite;
pub mod imports_sts;
pub mod inclusion;
pub mod individu;
pub mod inscriptions;
pub mod inscriptions_decisions;
pub mod inscriptions_pieces;
pub mod internat;
pub mod internat_argent;
pub mod internat_bilan;
pub mod internat_nuit;
pub mod internat_rentree;
pub mod internat_securite;
pub mod internat_sorties;
pub mod internat_vie;
pub mod materiel;
pub mod paie_moi;
pub mod paie_rh;
pub mod paie_rh12c;
pub mod paie_rh13a;
pub mod paie_rh13b;
pub mod paie_rh13e;
pub mod paie_rh16;
pub mod paie_rh19b;
pub mod paie_rh19c;
pub mod paie_rh21;
pub mod paie_rh22;
pub mod paie_rh6;
pub mod paie_rh7;
pub mod paiements_mandats;
pub mod palette;
pub mod periscolaire;
pub mod personnels;
pub mod personnels_delegations;
pub mod personnels_depart;
pub mod personnels_equipes;
pub mod personnels_missions;
pub mod personnels_planning;
pub mod personnels_renouvellement;
pub mod personnels_repartition;
pub mod personnels_revue;
pub mod personnels_services;
pub mod pilotage;
pub mod portail;
pub mod propositions;
pub mod publications;
pub mod recherche;
pub mod referentiel;
pub mod remplacements_surveillants;
pub mod referentiel_admin;
pub mod rgpd_droits;
pub mod rgpd_extrait;
pub mod rgpd_violations;
pub mod sante;
pub mod scolarite;
pub mod stages;
pub mod structure_calendrier;
pub mod structure_cours;
pub mod structure_enseignements;
pub mod structure_groupes;
pub mod structure_offre;
pub mod structure_periodes;
pub mod vie_scolaire;
pub mod voyages;

#[cfg(test)]
mod tests;
