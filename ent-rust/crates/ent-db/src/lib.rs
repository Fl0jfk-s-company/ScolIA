//! Persistance Postgres locale pour l'ENT Rust.
//!
//! **Sécurité :** `PgEnt::connect` refuse toute URL hors loopback.
//! **Anti-doublon :** pas de table miroir de `ent_eleve` (effectif = query datée).

// Raison (ménage des avertissements, règle 31) : les lignes lues par `sqlx::query_as` sont des tuples
// anonymes (`type_complexity`, 54 sites) et les services métier prennent leurs faits à plat
// (`too_many_arguments`, 29 sites). Un alias ou une struct de paramètres par site serait un grand
// refactoring sans gain de sécurité ; à reprendre module par module lors de leur prochaine refonte.
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

#[allow(unused_imports)]
pub(crate) use ent_db_noyau::absence_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::msg_xmin_gele;
mod individu;
mod automatismes_p32;
#[cfg(all(test, feature = "labo"))]
mod tests_automatismes_p32;
mod assiduite;
mod assiduite_as1;
mod assiduite_as2;
mod assiduite_as3;
mod assiduite_as4;
mod assiduite_as5;
mod assiduite_as5_courriers;
mod permanence_attendus;
pub mod eloignements;
mod sortie_autorisations;
// Socle 32 (espaces de travail), lots ET0 et ET1.
pub mod espaces;
mod espaces_branchements;
mod espaces_casier;
pub use espaces_casier::{EleveCasier, EnvoiCasier, NouvelleRemise, RemiseRecue, SuiviRemise};
mod espaces_contenu;
mod espaces_admin;
mod espaces_notes;
pub use espaces_notes::NoteVue;
pub use espaces_admin::{EspaceAdministre, LotEffacement, QuotaProfil, TableauEspaces, VolumeType};
mod espaces_portfolio;
pub use espaces_portfolio::{FichePortfolio, Portfolio, PortfolioElement, PropositionPortfolio};
mod espaces_echanges;
pub use espaces_echanges::{
    Commentaire, FilCommentaires, NouveauCommentaire, NouveauSignalement, ReglageModeration, ResultatRecherche, Signalement,
};
mod espaces_conversion;
pub use espaces_conversion::{ModeConversion, ReglageBureautique, ResultatConversion};
pub mod espaces_cours;
mod espaces_partages;
mod espaces_quota;
mod espaces_service;
pub mod espaces_taches;
mod assiduite_as14;
mod assiduite_as6;
pub mod accueil_public;
pub mod invitations;
pub mod evenements_invitations;
pub mod partenariats;
pub mod portes_ouvertes;
pub mod rdv_inscription;
pub mod assiduite_as7;
pub mod assiduite_as8;
pub mod assiduite_as9;
pub mod assiduite_as10;
pub mod assiduite_as11;
pub mod assiduite_as11b;
pub mod assiduite_as9b;
mod assiduite_attendus;
mod notification_reglages;
mod assiduite_tableau;
pub mod sante_acc;
pub mod accompagnement;
mod discipline_vs;
mod discipline_d0;
pub mod discipline_d1;
pub mod discipline_d2;
pub mod discipline_d3;
pub mod discipline_d4;
pub mod discipline_d7;
pub mod discipline_d5;
pub mod discipline_d6;
pub mod discipline_d8;
pub mod discipline_d9;
pub mod discipline_d10;
pub mod envoi_ddfip;
pub mod reversibilite;
pub mod registre_accessibilite;
pub mod pcs_responsables;
pub mod constat_effectifs;
pub mod honorabilite;
pub mod listes_mairie;
pub mod prevention;
pub mod discipline_d13;
mod vie_scolaire;
pub mod portail;
pub mod portail_alerte;
mod portail_direction;
pub mod portail_fictif;
pub mod portail_modes;
pub mod portail_perso;
pub mod activation;
pub mod activation_lettre;
pub mod mise_en_service_dossier;
pub mod aide;
pub mod contrat;
pub mod doublon;
pub mod etat_service;
pub mod portes;
pub mod support_editeur;
/// Socle 29, lots P2 et P3 : index des tâches (kit D-026), rapprochement, à-faire famille.
pub mod afaire;
pub mod afaire_files;
mod afaire_reglages;
pub mod recherche_globale;
mod afaire_service;
mod afaire_sources;
/// Socle 2, lot S2-7 : évaluations, conseils, bulletins, livrets.
pub mod evaluations;
/// Socle 21, lot V1 : tables `eva_*`, règles de calcul, résultats historisés, états de période, reprise M2.
pub mod evaluations_v1;
pub mod evaluations_v3;
pub mod evaluations_v3_eval;
pub mod evaluations_v3_import;
pub mod evaluations_v3f;
pub mod evaluations_v4;
pub mod evaluations_v14;
pub mod evaluations_v4b;
pub mod evaluations_v5;
pub mod evaluations_v6;
pub mod evaluations_v7;
pub mod evaluations_v8;
pub mod evaluations_v10;
pub mod evaluations_v11;
pub mod evaluations_v16;
pub mod examens_ex1;
pub mod examens_ex2;
pub mod examens_ex2b;
pub mod examens_ex2c;
pub mod examens_ex3;
pub mod examens_ex4;
pub mod examens_ex4b;
pub mod examens_ex5;
pub mod examens_ex5b;
pub mod examens_ex6;
pub mod examens_ex7;
pub mod examens_ex8;
pub mod examens_ex8b;
pub mod examens_ex12;
pub mod examens_ex11;
pub mod examens_ex10;
pub mod examens_ex9;
pub mod examens_ex14;
pub mod examens_ex15;
pub mod examens_ex15_liens;
pub mod examens_ex16;
mod examens_ex16_ia;
pub mod examens_ex13;
pub mod examens_errata;
pub mod orientation_or1;
pub mod orientation_or2;
pub mod orientation_or3;
pub mod orientation_or4;
pub mod orientation_or5;
pub mod orientation_or5_suite;
mod orientation_rappels;
pub mod orientation_or7;
pub mod orientation_or8;
pub mod orientation_or9;
pub mod orientation_or10;
pub mod examens_placement;
mod evaluations_bulletin;
mod bulletin_reglages;
pub mod evaluations_v15;
mod evaluations_v15_suivi;
mod enseignements;
pub mod cours;
/// Socle N1 (demandes et flux de travail), lot N1-0 : cœur et garde-fous.
pub mod demandes;
/// Socle N1, lot N1-1 : catalogue des natures, files, membres calculés, routage.
pub mod demandes_catalogue;
/// Lot N1-2 : échanges, pièces (références au socle 7), abonnés ; ports du socle 7 et du socle 16.
pub mod demandes_echanges;
pub mod demandes_files;
/// Lot N1-3 : HSE en heures, validées par la direction (D-061) ; port vers le socle 15, export de secours.
pub mod demandes_hse;
/// Lot N1-3 : reprographie, file d'impression par site, « prête » par geste authentifié.
pub mod demandes_repro;
pub mod demandes_repro_fichiers;
/// Socle N1, lot N1-5 : reprise des données du Next.js (R9), guichet en lecture seule.
pub mod demandes_reprise;
/// Lot N1-2 : prise en charge, délégation, réaffectation, consultation, désignation, requalification, preuves.
pub mod demandes_prise;
pub mod demandes_routage;
pub mod demandes_service;
/// Socle 7 (documents, pièces et signatures), lots D2 et D3 : types, natures et ports de la brique.
pub mod documents;
/// Socle 7 : service de la brique (émission, réémission, annulation, lecture, registre, paramétrage).
pub mod documents_natures;
/// Socle 7, lot D4 : coffre (responsable, élève, agent), accusés, export, bascule à la majorité, retrait sur suspension.
pub mod documents_coffre;
pub mod documents_acces;
pub mod documents_demarches;
pub mod documents_lots;
pub mod documents_elimination;
pub mod documents_habillage;
pub mod courriers;
pub mod courriers_imprimes;
pub mod courriers_serie;
pub mod parcours;
pub mod documents_courrier;
pub mod publications;
pub mod publications_an12;
pub mod publications_jour;
pub mod publications_an8;
pub mod publications_an2a;
pub mod publications_an3;
pub mod publications_an4;
pub mod publications_an2b;
pub mod publications_an6;
pub mod publications_an5;
pub mod publications_an7;
/// Archive ZIP « stored » écrite à la main (export du coffre).
pub mod competences_c5;
pub mod competences_c8a;
pub mod competences_classe;
pub mod documents_zip;
/// Socle 7, lot D5 : pièces justificatives (catalogue, demandes, dépôt en quarantaine, contrôle, réutilisation).
pub mod documents_bord;
pub mod documents_pieces;
pub mod documents_pieces_familles;
pub mod documents_pieces_taches;
/// Socle 7 : rendu PDF des attestations sur `ent-pdf`.
pub mod documents_pdf;
pub mod documents_repo;
/// Socle 7, lot D6 : brique de signature (modes, preuve chaînée, parapheur, horodatage RFC 3161).
pub mod documents_signature;
pub mod documents_signature_repo;
pub mod documents_signature_signer;
pub mod stages_convention;
mod stages_convention_pdf;
#[cfg(all(test, feature = "labo"))]
mod tests_mobile_mb0;
mod evaluations_bilan_cycle;
mod evaluations_conseil;
pub mod module_sante;
pub mod sante_accidents;
pub mod sante_s1;
pub mod sante_s2;
pub mod sante_urgence;
pub mod sante_s2b;
pub mod sante_s2c;
pub mod sante_s3;
pub mod sante_s7;
pub mod sante_s7_pays;
pub mod sante_s8;
pub mod sante_s6;
pub mod sante_s10;
pub mod sante_s9;
pub mod inclusion_delegation;
pub mod inclusion_in1;
pub mod inclusion_in2;
pub mod inclusion_in2b;
pub mod inclusion_in3b;
pub mod inclusion_in4a;
pub mod inclusion_in11a;
pub mod inclusion_in5a;
pub mod inclusion_in5b;
pub mod inclusion_in6;
pub mod inclusion_in7a;
pub mod inclusion_in7b;
pub mod lsl;
pub mod inclusion_in11b;
pub mod inclusion_in8a;
pub mod inclusion_in8d;
pub mod inclusion_in9;
pub mod inclusion_reprise;
pub mod cdi;
pub mod cdi_lieu;
pub mod cdi_portail;
pub mod cdi_projets;
mod cdi_avis_envois;
mod cdi_calendrier;
mod cdi_campagne;
mod cdi_demande;
mod cdi_fusion;
mod materiel_reactions;
mod materiel_retards;
mod materiel_suivi;
mod cdi_manuels;
mod cdi_manuels_suivi;
mod cdi_periodiques;
pub mod cdi_stock;
mod cdi_unimarc;
mod cdi_lot;
mod cdi_vie;
mod cdi_places;
mod cdi_frequentation;
pub mod cdi_pret;
pub mod cdi_reservation;
pub mod cdi_bib3_suite;
pub mod cdi_serie;
pub mod competences_c1;
pub mod competences_c1b;
pub mod competences_c2;
pub mod competences_c7;
pub mod competences_c7b;
pub mod bourses_b0;
pub mod bourses_b1;
pub mod bourses_b2;
pub mod bourses_b2b;
pub mod bourses_b5;
pub mod bourses_b6;
pub mod brouillons;
pub mod bourses_b4;
pub mod bourses_reliquat;
pub mod competences_c2b;
pub mod competences_c3;
pub mod competences_c3b;
pub mod competences_c3c;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v0;
#[cfg(all(test, feature = "labo"))]
mod tests_bulletins_demande;
#[cfg(all(test, feature = "labo"))]
mod tests_bulletins_reglages;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v1;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v1_revue;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v3;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v3c;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v4;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v5;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v14;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v6;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v7;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v8;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v10;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v11;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v3f;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v4b;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v16;
#[cfg(all(test, feature = "labo"))]
mod tests_evaluations_v15;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c0;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c1;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c1b;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c2;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c2b;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c7;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c7b;
#[cfg(all(test, feature = "labo"))]
mod tests_bourses_b0;
#[cfg(all(test, feature = "labo"))]
mod tests_bourses_b1;
#[cfg(all(test, feature = "labo"))]
mod tests_bourses_b2;
#[cfg(all(test, feature = "labo"))]
mod tests_bourses_b2b;
#[cfg(all(test, feature = "labo"))]
mod tests_bourses_b5;
#[cfg(all(test, feature = "labo"))]
mod tests_bourses_b6;
#[cfg(all(test, feature = "labo"))]
mod tests_brouillons;
#[cfg(all(test, feature = "labo"))]
mod tests_bourses_b4;
#[cfg(all(test, feature = "labo"))]
mod tests_annonces_an0;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_an1a;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_an2a;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_an3;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_an4;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_an8;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_an6;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_an5_an7;
#[cfg(all(test, feature = "labo"))]
mod tests_publications_jour;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c5;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c8a;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_classe;
#[cfg(all(test, feature = "labo"))]
mod tests_reglages_lot2;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_r0;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c3;
#[cfg(test)]
mod tests_competences_suivi_parite;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_r1;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_bib1;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_bib2;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_bib3;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_campagne;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_lieu;
#[cfg(all(test, feature = "labo"))]
mod tests_reglages_p28;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_portail;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_stock;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_manuels;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_avis;
#[cfg(all(test, feature = "labo"))]
mod tests_cdi_bib4;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_r2;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_r10;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_r4;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_suites;
#[cfg(all(test, feature = "labo"))]
mod tests_instances_dem0;
#[cfg(all(test, feature = "labo"))]
mod tests_elections_dem1;
#[cfg(all(test, feature = "labo"))]
mod tests_instances_l28;
#[cfg(all(test, feature = "labo"))]
mod tests_espace_elu;
#[cfg(all(test, feature = "labo"))]
mod tests_vie_eleves;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_r5;
#[cfg(all(test, feature = "labo"))]
mod tests_restauration_r5_menus;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c3b;
#[cfg(all(test, feature = "labo"))]
mod tests_competences_c3c;
#[cfg(all(test, feature = "labo"))]
mod tests_bulletins_b0;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_e0;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_e1;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_e2;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_e3;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_e4;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_e5;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_e6;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_l35;
#[cfg(all(test, feature = "labo"))]
mod tests_ecole_manques_c;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_d0;
pub mod campagnes;
pub mod formulaires;
pub mod accords;
mod accords_service;
pub mod accords_fo3;
pub mod accords_fo5;
pub mod accords_fo8;
pub mod accords_guichet;
pub mod accords_signature;
pub mod accords_traduction;
pub mod frm_moteur;
mod frm_service;
mod frm_relances;
pub mod frm_anonyme;
pub mod frm_resultats;
pub mod frm_reponse;
mod accords_verifier;
pub mod notifications;
mod notif_modules;
mod voyages_desaccord_avis;
pub mod voyages_cloture;
pub mod ntf;
pub mod agenda;
pub mod agenda_abonnements;
pub mod agenda_accueil;
mod agenda_occupe;
pub mod agenda_lieux;
pub mod agenda_programmes;
pub mod agenda_rdv;
pub mod agenda_reunion;
pub mod agenda_sessions;
pub mod rencontres;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::champs_chiffres;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::annonce_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::appel_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::auth_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::carnet_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::cahier_texte_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::continuum_repo;
mod copilote;
/// Socle 35, IN0 : la question porte-t-elle sur les besoins particuliers (jamais envoyée à un modèle) ?
pub fn question_besoins_particuliers(texte: &str) -> bool {
    matches!(
        copilote::analyser(texte),
        copilote::Intention::BesoinsParticuliers
    )
}
mod copilote_agregats;
mod copilote_garde;
mod copilote_quotidien;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::edt_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::document_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::eleve_compte_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::eleve_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::event_store;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::foyer_repo;
pub(crate) use ent_db_noyau::dossier_destinataires;
mod infirmerie_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::psy_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::matiere_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::migrate;
mod controle_demarrage;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::motif_repo;
mod fac_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::mail_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::sms_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::push_repo;
pub mod idempotence;
pub mod mobile_appareil;
pub mod mobile_bail;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::bank_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::msg_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::journal_limite;
#[cfg(test)]
mod garde_messagerie_lecture;
pub mod msg_matrice;
mod msg_m2;
pub use msg_m2::{ApercuDestinataires, ConversationApercu, DestinataireApercu};
mod msg_m3;
mod msg_prof;
pub use msg_m3::{
    cible_de_boite, urgence_deterministe, BoiteAccueil, BoiteVue, CanalEntrant, HoraireSaisie, HoraireVue, LigneFile,
    MembreVue, MessagerieResolue, NoteInterne, OuvertureBoite, ParamBoite, SaisieBoite, SaisieTelephone,
    TelephoneSaisi, Traitement, BANDEAU_URGENCE, CATALOGUE_BOITES, ETIQUETTES_MAX, TITRE_NEUTRE_C3,
};
mod msg_m4;
pub use msg_m4::{
    ApercuLot, BrouillonSaisie, BrouillonVu, ModeleVu, PorteeModele, BROUILLONS_MAX, CORRECTION_MINUTES,
    LOT_MAX_FILS, PROGRAMMATION_JOURS, RETRAIT_MINUTES,
};
mod msg_m5;
mod msg_cartes;
pub use msg_cartes::{AbsentDuFil, CarteAction, ContexteFil, NATURES_CARTE};
mod msg_col;
pub use msg_col::{
    abonnement_web_admis, Collaborateur, Collegue, Conversation, DetailConversation,
    FichierCollegue, MembreConversation, MessageCollegue, NouveauMessageCollegue, NouveauSalon,
    PieceCollegue, ReglageColleguesSaisie,
};
mod msg_m12;
mod msg_charte;
mod msg_conservation;
mod msg_m13;
pub use msg_charte::{Charte, BOITES_DISCRETES, CHARTE_PAR_DEFAUT, SUJET_DISCRET};
pub use msg_conservation::{BilanDestruction, CONTENU_DETRUIT};
pub use msg_m13::{analyser_texte, resumer_file, AnalyseFil, ResumeBoite};
pub use msg_m12::{FilActif, FluxMessagerie, ReglagesFlux, FLUX_ATTENTE_MAX_SECONDES};
pub use msg_repo::PositionFlux;
mod msg_m6;
mod msg_m7;
mod msg_m10;
pub use msg_m10::{signaux_du_couple, SignalVigilance, HORS_PLAGE_30J_SEUIL, MESSAGES_30J_SEUIL, SIGNAUX_MINIMUM};
mod msg_m8;
mod msg_m9;
mod msg_suite_a;
pub use msg_suite_a::{
    AttenteRetour, CollegueAjoutable, DelaisBoite, EchangeFamille, EnvoiDiffere, MaRedirection, ParticipantFil, PassageFil,
    RedirectionAbsence, SuiviFil,
};
mod msg_groupes;
pub use msg_groupes::{
    ActeurGroupe, ClasseOuvrable, DetailFilGroupe, FilGroupe, MessageGroupe, OuvrirFilGroupe, ParticipantGroupe, KIND_AVIS_GROUPE,
    MOTIFS_SIGNALEMENT,
};
pub use msg_m9::{BilanRedistribution, FilARedistribuer};
mod msg_m10b;
mod msg_m10c;
pub use msg_m10c::{SignalementOuvert, SignalementPose};
mod msg_m10d;
pub use msg_m10d::{
    DemandeReexamen, MaRestriction, RestrictionActive, INFORMATION_PAR_DEFAUT, MODES_RESTRICTION,
    MOTIFS_RESTRICTION, MOTIFS_RETRAIT_MODERATION,
};
mod msg_m10e;
pub use msg_m10e::{CharteSupervision, EntreeJournalSensible, FilSupervise, MessageSupervise, SupervisionOuverte};
mod msg_m10f;
pub use msg_m10f::{ComportementOuvert, GelActif, PersonneDuFil};
mod msg_m11;
mod msg_traductions;
pub use msg_traductions::TACHE_TRADUCTION;
pub use msg_m11::{ExportMessagerie, FilExporte, LotElimination, MessageExporte};
pub use msg_m8::{detecter_donnees_eleve, AlerteRedaction, Encadrement, MENTION_FIL_ENCADRE, NATURES_SORTIE_ELEVE};
pub use msg_m7::{valider_mot, EcrireMot, MotDeClasse, MotASigner, MotEcrit, MotVue, SignatureMot, SignatureVue, TYPES_MOT_PERSONNEL};
pub use msg_m6::{
    disponibilite_a, libelle_ouverture, Disponibilite, DisponibiliteVue, LectureMessage, LectureParticipant,
    PlageOuverture, PriseEnCharge, VueLecture, NON_LU_APRES_JOURS,
};
pub use msg_m5::{
    cle_servie_est_a_moi, png_nettoye, retention_pieces_msg_depuis_env, BilanAnalysePieces, BilanPurgeMsg, CarteDocument, CarteOuverte,
    IssueAnalyse, RapportRepriseM5, CARTES_MAX_PAR_MESSAGE, ESPACE_SERVI, RETENTION_MSG_INFECTEES_JOURS,
    RETENTION_MSG_REJETEES_JOURS,
};
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::note_repo;
pub mod cahier;
mod plan_classe;
pub mod cahier_c10;
pub mod cahier_c2;
mod cahier_c2_travaux;
mod cahier_c2_pieces;
pub mod cahier_c3;
pub mod cahier_c4;
pub mod cahier_c5;
mod cahier_c5_prof;
pub mod cahier_c6;
mod cahier_amenagements;
pub mod cahier_c7;
pub mod cahier_c8;
pub mod cahier_c8_acces;
pub mod cahier_c9;
mod charge_calcul;
mod evaluations_calendrier;
pub mod cahier_reactions;
pub use ent_db_noyau::outbox;
pub mod reactions;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::option_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::periode_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::pg_err;
#[cfg(test)]
mod tests_l6;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g0;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g1;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g2;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g3a;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g5;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g6a;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g6b;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g6c;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g7;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g10;
#[cfg(all(test, feature = "labo"))]
mod tests_l26_fin;
#[cfg(all(test, feature = "labo"))]
mod tests_l26_gardes;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g11;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g12;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g3a_correctifs;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g9;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g3b;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g3b2;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g3b3;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_g3b4;
#[cfg(all(test, feature = "labo"))]
mod tests_rgpd_ecrans;
#[cfg(all(test, feature = "labo"))]
mod tests_acces_g4;
#[cfg(all(test, feature = "labo"))]
mod tests_acces_massifs;
#[cfg(all(test, feature = "labo"))]
mod tests_acces_g4b;
#[cfg(all(test, feature = "labo"))]
mod tests_communication;
#[cfg(all(test, feature = "labo"))]
mod tests_formulaires_fo0;
#[cfg(all(test, feature = "labo"))]
mod tests_accords_fo1;
#[cfg(all(test, feature = "labo"))]
mod tests_accords_fo8;
#[cfg(all(test, feature = "labo"))]
mod tests_formulaires_fo2;
#[cfg(all(test, feature = "labo"))]
mod tests_formulaires_fo4;
#[cfg(all(test, feature = "labo"))]
mod tests_accords_fo3;
#[cfg(all(test, feature = "labo"))]
mod tests_accords_fo5;
#[cfg(all(test, feature = "labo"))]
mod tests_agenda_ag0;
#[cfg(all(test, feature = "labo"))]
mod tests_agenda_ag1;
#[cfg(all(test, feature = "labo"))]
mod tests_agenda_ag3;
#[cfg(all(test, feature = "labo"))]
mod tests_agenda_ag4;
#[cfg(all(test, feature = "labo"))]
mod tests_agenda_ag5;
#[cfg(all(test, feature = "labo"))]
mod tests_agenda_ag6;
#[cfg(all(test, feature = "labo"))]
mod tests_agenda_l12;
mod ecole_e0;
mod ecole_e1;
mod ecole_e1b;
mod ecole_famille;
mod ecole_e2;
mod ecole_e3;
mod ecole_e4;
mod ecole_e5;
mod ecole_e6;
mod ecole_livret_pdf;
mod ecole_l35;
mod ecole_tableau;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m0a;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m0b;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m1;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m2;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m3;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m4;
#[cfg(all(test, feature = "labo"))]
mod tests_msg_collegues;
#[cfg(all(test, feature = "labo"))]
mod tests_msg_groupes;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m5;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m6;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m7;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m8;
#[cfg(all(test, feature = "labo"))]
mod tests_msg_cartes;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m10;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m9;
#[cfg(all(test, feature = "labo"))]
mod tests_msg_suite_a;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m11;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m10b;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m10c;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m10d;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_corr;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_m12;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_complements;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_revue;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_p2;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_p3;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_p4;
#[cfg(all(test, feature = "labo"))]
mod tests_messagerie_p5;
#[cfg(test)]
mod tests_champs_chiffres;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::repas_repo;
mod restauration_r0;
mod restauration_r1;
mod restauration_r2;
mod restauration_r2_self;
mod restauration_r3;
pub mod restauration_commission;
mod restauration_r9;
mod restauration_r12;
mod restauration_r4;
mod restauration_r4_choix;
pub mod instances_dem0;
pub mod actes_appliques;
pub mod pilotage_resume;
pub mod elections_dem1;
pub mod elections_ca;
pub mod elections_listes;
pub mod delegues_libres;
pub mod campagne_espace;
pub mod vie_lyceenne_suivi;
pub mod elections_urne;
pub mod elections_materiel;
pub mod elections_suivi;
pub mod seances_dossier;
pub mod seances_instances;
pub mod seances_suite;
pub mod rep_boite;
pub mod vote_seance;
pub mod espace_elu;
pub mod vie_eleves;
mod restauration_r5;
mod restauration_r5_menus;
mod restauration_r1e;
mod restauration_r6;
mod restauration_r7;
mod restauration_r8;
mod restauration_r10;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::payeurs_tx;
pub(crate) use ent_db_noyau::tenant_tx;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::sortie_repo;
mod internat_cas;
pub mod internat_astreinte;
pub mod internat_encadrement;
mod internat_conservation;
mod periscolaire_conservation;
mod periscolaire_encadrement;
pub mod periscolaire_annonces;
mod internat_honorabilite;
mod internat_hebergement;
mod internat_nuit;
mod internat_permissions;
mod internat_reactions;
mod internat_bilan;
mod internat_argent;
mod internat_pilotage;
mod internat_rentree;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::internat_repo;
mod accueil_alertes;
pub mod sorties_anticipees;
mod accueil_ac0;
mod visio_classe;
mod visio_classe_acces;
mod visio_classe_invites;
mod visio_classe_outils;
mod visio_classe_presence;
mod visio_rdv;
mod visio_vi1;
pub use visio_classe::{
    AppelEntrant, EntreeClasse, EtatClasse, ModerationVisio, MessageVisio, ParticipantVisio,
    ReglagesVisio, SalleDuJour,
};
pub use visio_classe_invites::{EntreeInvite, InvitationVisio, NouvelleInvitation};
pub use visio_classe_outils::{
    AttenteRdv, PreferencesVisio, SondageVisio, SousGroupeVisio,
};
pub use visio_classe_presence::{DistanceVisio, EntreeHistorique, NouvelleDistance, PresenceVisio};
mod visio_continuite_activation;
mod visio_continuite_exploitation;
mod visio_continuite_plan;
mod visio_enregistrement;
// Service d'enregistrement SIMULÉ : jamais dans un binaire de production (feature `labo` ou tests).
#[cfg(any(test, feature = "labo"))]
mod visio_enregistrement_simule;
#[cfg(any(test, feature = "labo"))]
pub use visio_enregistrement_simule::{simulation_permise, EnregistrementSimule};
pub use visio_continuite_activation::{
    Activation, ApercuActivation, DemandeActivation, EleveNomme, JourContinuite, LigneTableau, Perimetre, PretOuvert,
    SeanceProposee,
};
pub use visio_continuite_exploitation::{BilanPurge, LigneJournalVisio, MaConnexion, UsageVisio};
pub use visio_continuite_plan::{ControlesPreparation, MembreCellule, PlanDetail, ScenarioContinuite};
pub use visio_enregistrement::{AccordPresent, Enregistrement};
pub use visio_rdv::EntreeVisio;
mod conseils_b1;
mod conseils_b2;
mod paie_rh1;
mod paie_rh1b;
mod paie_rh1c;
/// Socle 51, lot PBA5 : boursiers, dispenses, justificatifs et liste CROUS signée.
pub mod postbac_pba5;
/// Socle 51, lot PBA5 (suite) : seuil d'assiduité, alerte, information préalable, libre-service et désignations.
pub mod postbac_pba5_suite;
/// Socle 51, lots PBA0 et PBA1 : statut d'apprenant daté (périodes, journal, projection, reprise).
pub mod ia_conversations;
pub mod ia_commandes;
pub mod ia_declaration;
pub mod ia_documentation;
pub mod ia_incidents;
pub mod ia_exclusion;
pub mod ia_journal;
pub mod ia_metiers;
pub mod ia_observation;
pub mod ia_plans;
pub mod ia_repo;
pub mod ia_retours;
pub mod ia_taches;
pub mod pilotage_pi1;
pub mod pilotage_pi2;
pub mod pilotage_pi3;
pub mod pilotage_pi4;
pub mod pilotage_pi4b;
pub mod pilotage_pi5;
pub mod pilotage_audit;
pub mod pilotage_pi6;
pub mod pilotage_pi7;
pub mod pilotage_pi10;
pub mod pilotage_pi8;
pub mod pilotage_activite;
pub mod pilotage_pi9;
pub mod pilotage_reactions;
pub mod pilotage_periodes;
pub mod postbac_pba1;
/// Socle 51, lot PBA6 (calendrier) : alternance, exceptions, lieu attendu.
pub mod postbac_pba2;
pub mod postbac_pba4;
pub mod postbac_pba4_suite;
pub mod postbac_pba4_eval;
pub mod postbac_bts;
pub mod postbac_releve;
pub mod postbac_ref;
/// Socle 36, lot SO1 : niveaux d'activation, cercles, cellule protection, empêchements, journal des accès.
pub mod suivi_so1;
/// Socle 36, lot SO2 : information préoccupante et signalement au procureur.
pub mod suivi_so2;
/// Socle 36, lot SO3 : préoccupations entrantes, prise en charge, orientation, escalade.
pub mod suivi_so3;
/// Socle 36, lot SO4 : demandes « parler à quelqu'un » et rendez-vous.
pub mod suivi_so4;
pub mod suivi_so5;
pub mod suivi_so6;
pub mod suivi_so7;
pub mod suivi_so9;
pub mod suivi_compl;
pub mod suivi_social_compl;
/// Socle 36, lot SO11 : conservation, destruction à l'échéance, journal des destructions, rejeu.
pub mod suivi_so11;
pub mod suivi_so12;
pub mod postbac_pba6;
pub mod postbac_pba7;
pub mod postbac_pba8;
pub mod postbac_pba9;
pub mod postbac_pba10;
pub mod postbac_pba12;
pub mod postbac_pba13_14;
pub mod cfa_calcul;
pub mod cfa_employeur;
pub mod cfa_financement;
pub mod cfa_suivi;
pub mod postbac_pba7_suite;
pub mod postbac_pba12_suite;
pub mod prevention_faits_sources;
mod comptabilite_faits_cfa;
mod paie_rh2;
pub mod comptabilite;
mod comptabilite_analytique;
mod comptabilite_immo;
mod comptabilite_annexe;
mod comptabilite_inventaire;
mod comptabilite_receptions;
mod comptabilite_budget;
mod comptabilite_enveloppes;
mod comptabilite_public;
mod comptabilite_tresorerie;
mod tresorerie_formats;
mod comptabilite_controle;
mod comptabilite_faits;
mod comptabilite_reglementaire;
mod comptabilite_cg11;
mod comptabilite_cloture;
mod comptabilite_etats;
mod comptabilite_fec;
mod comptabilite_lettrage;
mod comptabilite_commandes;
mod comptabilite_factures;
mod comptabilite_paiements;
pub mod comptabilite_regie;
mod comptabilite_demandes;
mod comptabilite_partage;
mod comptabilite_controles_fournisseurs;
mod comptabilite_avis_revue;
mod comptabilite_dossier_analytique;
mod comptabilite_notes_frais;
mod comptabilite_justificatifs;
mod comptabilite_recurrences;
mod comptabilite_fournisseurs;
mod comptabilite_fusions;
mod comptabilite_courriel;
pub use comptabilite_courriel::message_simule as message_courriel_simule;
mod comptabilite_lecture;
pub mod comptabilite_ocr;
mod comptabilite_pieces;
mod comptabilite_plan;
mod comptabilite_reprise;
mod comptabilite_sceau;
mod paie_rh23;
mod paie_rh2c;
mod paie_rh24;
mod paie_rh25;
mod paie_rh9;
mod paie_rh8;
mod paie_rh8_obligations;
mod paie_rh_avis;
mod paie_rh26;
mod paie_rh_listes;
mod paie_rh3;
mod paie_rh3b;
mod paie_rh3c;
mod paie_rh2d;
mod paie_rh4;
mod paie_rh4b;
mod paie_rh22;
mod paie_rh6;
mod paie_moi;
mod paie_rh7;
mod paie_rh21;
mod paie_dsn;
mod paie_dsn_generation;
mod paie_rh11;
mod paie_rh12;
mod paie_rh12c;
mod paie_rh13a;
mod paie_rh13b;
mod paie_rh13e;
mod paie_rh_depart;
mod paie_rh19b;
mod paie_rh19c;
mod paie_taux;
mod paie_virements;
mod paie_organismes;
mod paie_rh_garanties;
mod paie_rh_suivis;
mod paie_rh16;
mod paie_rh12_liste;
mod paie_rh16_depot;
mod paie_rh16_pdf;
mod paie_bulletin_fige;
mod paie_bulletin_salarie;
mod paie_depart_documents;
mod paie_rh16c;
mod conseils_b3;
mod conseils_b4;
mod conseils_reouverture;
mod conseils_ecran;
mod orientation_avis;
pub mod orientation_externes;
pub mod orientation_fait_psy;
pub mod orientation_fiche_suite;
mod orientation_b8a;
/// Socle 23, lots B8b, B8c et B9 : fiches de dialogue (familles, conseil, décision, appel).
mod orientation_fiches;
mod orientation_preuve;
mod orientation_commission;
mod conseils_pv_document;
mod comptabilite_auto;
mod finances_comptes_proteges;
mod finances_alternance;
mod orientation_liens;
mod orientation_courriers;
mod orientation_modeles;
mod orientation_redoublement;
mod accueil_ac1;
mod accueil_ac2;
mod accueil_ac4;
mod accueil_as6;
mod accueil_as6_suite;
pub mod accueil_as10;
mod surete_exercices;
mod accueil_as9;
mod accueil_as9_suite;
mod sorties_suivi;
mod accueil_ac5;
mod remise_gestes;
mod fiche_rentree;
mod accueil_ac3;
mod accueil_ac6;
mod accueil_recherche;
mod sortie_famille;
mod internat_securite;
mod internat_sorties;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::dispense_vs_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::journal_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::doc_signer_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::conseil_classe_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::info_comp_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::vacances_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::menu_cantine_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::quotient_repo;
mod referentiel_repo;
mod ref_commun;
mod referentiel_structure;
pub mod structure_matiere_fusion;
pub mod structure_matieres_fichier;
pub mod structure_previsions;
pub mod structure_composition;
pub mod structure_cours;
pub mod structure_demandes;
pub mod structure_enseignements;
pub mod structure_groupes;
pub mod structure_calendrier;
pub mod calendrier_ics;
pub mod echanges_memoire;
pub mod echanges_moteur;
pub mod echanges_ecrans;
pub mod echanges_securite;
pub mod echanges_suivi;
mod finances_balance;
mod finances_courriers;
mod finances_cohabitation;
mod finances_documents;
mod finances_dossier;
mod finances_rapport;
mod finances_tiers;
mod finances_contestations;
mod finances_depots;
mod finances_engagements;
mod finances_avoirs_lot;
mod finances_explication;
mod finances_ia;
mod finances_famille_vue;
mod finances_remises;
pub mod finances_periodes;
pub mod referentiels_globaux;
pub mod maquette;
pub mod structure_etab;
pub mod structure_feries;
pub mod structure_grilles;
pub mod structure_lieux;
pub mod structure_offre;
pub mod structure_periodes;
mod referentiel_annee;
mod referentiel_annee_cycle;
pub mod structure_cours_generation;
pub mod structure_listes;
pub mod structure_reprise;
mod bascule_regime;
mod bascule_annee;
mod classes_rentree;
mod contacts_ouverts;
pub use contacts_ouverts::ContactOuvert;
mod departs;
mod departs_transmission;
mod referentiel_seances;
pub mod edt_admin;
pub mod edt_remplacement;
pub mod edt_modif;
pub mod edt_modif_ops;
pub mod edt_seances_liste;
pub mod edt_lots;
pub mod edt_notifications;
pub mod edt_demain;
pub mod edt_t4_complements;
pub mod edt_regeneration;
mod edt_masse;
mod edt_materialisation;
pub mod edt_publication;
pub mod edt_logiciels;
pub mod edt_contraintes_etab;
pub mod edt_voeux;
pub mod edt_abonnements;
pub mod edt_ateliers;
pub mod edt_demandes;
pub mod edt_diagnostic;
mod edt_heures;
pub mod edt_generation;
mod edt_publication_notifications;
pub mod edt_ports;
pub mod edt_besoins;
pub mod edt_signalements;
pub mod edt_versions;
pub mod delegation;
mod edt_reactions;
mod referentiel_classe_id;
mod referentiel_groupes;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::retard_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::competence_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::passkey_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::email_change_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::recuperation_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::comptes_securite_repo;
pub mod comptes_securite;
mod perimetre;
pub mod acces;
pub mod paiements_banque;
pub mod paiements_pilotage;
pub mod paiements_public;
pub mod paiements_recours;
pub mod paiements_surendettement;
pub mod bourses_versements;
pub mod paiements_mandats;
pub mod paiements_creancier;
pub mod paiements_lots;
pub mod paiements_pain008;
pub mod paiements_demandes;
pub mod paiements_pertes;
pub mod paiements_plans;
pub mod paiements_recouvrement;
pub mod paiements_virements;
mod paiements_signature;
pub mod paiements_rtransactions;
pub mod personnels;
pub mod personnels_acces;
mod personnels_fiche;
// Socle 6 : import de la liste du personnel.
pub mod personnels_import;
// Remplacements de surveillants.
pub mod remplacements_surveillants;
/// Annuaire téléphonique « Qui appeler ? » (numéros professionnels).
pub mod annuaire_telephones;
/// Anniversaires du personnel et des élèves (jour et mois seulement).
pub mod anniversaires;
/// Échéances réglementaires du bâtiment (I-026).
pub mod batiment;
/// Calendrier de l'année (I-029).
pub mod annee_jalons;
mod annee_jalons_modeles;
mod batiment_modeles;
/// Simulateur d'effectifs et de moyens à trois à cinq ans (I-024).
pub mod simulateur;
pub mod personnels_suivi;
pub mod personnels_delegations;
pub mod paiements_caisse;
pub mod paiements_enveloppe;
pub mod paiements_attestation;
pub mod paiements_porte_monnaie;
pub mod paiements_reglement;
pub mod paiements_remise;
pub mod personnels_depart;
pub mod auto_taches;
pub mod automatismes;
mod transversaux;
mod specialites;
mod repartition;
mod journal_scolarite;
mod repartition_calcul;
pub mod regles_auto;
pub mod regles_auto_db;
pub mod regles_controles;
pub mod regles_bilan;
pub(crate) mod regles_pilotage;
pub mod periscolaire;
pub mod periscolaire_soir;
mod periscolaire_depart;
pub mod restauration_suites;
pub use restauration_suites::{DemandeJoursVue, DuplicationMenus, JoursRepasEleve};
pub mod periscolaire_suites;
/// Socle 43, PS4 : association sportive.
pub mod association_sportive;
mod periscolaire_reconduction;
mod periscolaire_regles;
pub mod periscolaire_places;
mod periscolaire_tirage;
pub mod periscolaire_services;
mod transport_historique;
pub mod partenariats_convention;
pub mod personnels_planning;
pub mod personnels_renouvellement;
pub mod personnels_revue;
mod personnels_etat_service_pdf;
pub mod personnels_installation;
mod personnels_installation_pdf;
pub mod personnels_prevision;
pub mod personnels_prevision_service;
pub mod personnels_temporaires;
pub mod personnels_equipes;
pub mod personnels_missions;
mod pp_mission;
pub mod personnels_export;
pub mod personnels_repartition;
pub mod personnels_services;
pub use acces::{AccesEtat, EtatAcces};
pub use personnels_acces::{CtxSession, ErreurAcceptation, InvitationEmise};
pub use personnels::{
    agent_du_compte_tx, annuaire_tx, nom_pour_lecteur, AgentActif, FiltreAnnuaire, NiveauAnnuaire,
    ResultatCreationAgent,
};
mod droits_repo;
mod droits_ctx;
mod eleve_champs;
pub mod identifiants;
pub mod identite;
pub mod param_eleve;
pub mod propositions;
pub mod eleve_doublons;
pub mod eleve_fusion;
pub mod eleve_confidentialite;
pub mod eleve_exports;
pub mod organismes;
pub mod eleve_indicateurs;
pub mod eleve_photo;
pub mod passages_quotidiens;
pub mod photo_nettoyage;
pub mod eleve_coordonnee;
pub(crate) mod eleve_identite_scellee;
pub mod scolarite;
pub mod dossier_personnes;
pub mod eleve_ports;
pub mod inscriptions;
pub mod inscriptions_etats;
pub mod inscriptions_modele;
pub mod inscriptions_attente;
pub mod inscriptions_decisions;
pub mod inscriptions_pieces;
pub mod documents_pieces_dossier;
pub mod inscriptions_accords;
pub mod inscriptions_reactions;
mod inscriptions_effacement;
mod inscriptions_effectifs;
mod inscriptions_echeances;
mod inscriptions_avis_externe;
mod inscriptions_contrat;
mod inscriptions_contacts;
mod inscriptions_frais;
mod inscriptions_import;
mod inscriptions_recours;
mod inscriptions_justification;
mod inscriptions_reprise;
mod inscriptions_sessions_tests;
mod suivi_inscriptions;
mod options_reconduites;
pub mod imports;
pub mod imports_sts;
pub mod reprise_fichiers;
// Finances reliées (socle 2, lot S2-9).
pub mod facturation_comptes;
pub mod facturation_grilles;
mod facturation_consequences;
mod facturation_comptes_eleve;
mod facturation_partage;
pub mod facturation_payeurs;
pub mod facturation_service;
mod facturation_mandats;
pub mod finances;
pub mod finances_ajustements;
pub mod finances_auto;
pub mod finances_repas;
pub mod finances_calcul;
pub mod finances_reactions;
pub mod finances_regime;
pub mod finances_sepa;
pub mod paiement_en_ligne;
mod securite_repo;
mod etablissement_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::oidc_repo;
mod pra;
pub mod conservation;
pub mod conservation_nettoyages;
pub mod conservation_regles;
pub mod conservation_moteur;
pub mod conservation_sortie;
pub mod conservation_taches;
pub mod conservation_ports_ent;
pub mod conservation_effacement;
pub mod conservation_effacement_ent;
pub mod conservation_lots;
pub mod conservation_execution;
pub mod conservation_fin;
pub mod conservation_socles;
pub mod conservation_ecrans;
pub mod conservation_archives;
pub mod conservation_rejeu;
mod gardes_base;
pub mod journal_effacements;
pub mod conservation_fin_lecture;
pub mod conservation_suppression_ent;
pub mod comptes_inactifs;
pub mod droits_demandes;
pub mod conformite_aipd;
pub mod droits_extrait;
pub mod droits_extrait_masquage;
pub mod droits_remise;
pub mod acces_controle;
pub mod acces_massifs;
pub mod cdi_veille;
pub mod acces_traces;
pub mod violations;
pub mod violations_information;
pub mod violations_plateforme;
pub mod gouvernance_rgpd;
pub mod mentions_publiques;
pub mod comptes_invitations;
pub mod registre_rgpd;
pub mod reprise_rgpd;
pub mod extrait_personne;
pub use ent_db_noyau::registre_donnees;
pub mod reprise;
pub mod reprise_file;
pub mod reprise_rapprochement;
pub mod reprise_zone;
pub mod mise_en_service;
mod objets;
pub mod reprise_bytea;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::tva_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::param_etab_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::salle_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::filiere_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::inscription_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::iban_histo_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::tarif_conso_repo;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::absence_rh_repo;
pub mod absences_personnels;
pub mod absences_personnels_ports;
pub mod absences_rh;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::stage_repo;
pub mod stages_alertes;
pub mod stages_message;
mod stages_st1;
mod stages_st1b;
mod stages_abri;
mod stages_allocation;
mod stages_attestation;
mod stages_incidents;
mod stages_suivi;
pub mod stages_note;
mod stages_visites;
mod stages_college;
mod stages_conservation;
mod stages_mobilite;
mod stages_accueil;
mod stages_avenants;
mod stages_offres;
mod stages_reprise;
mod stages_pilotage;
mod stages_reglementaire;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::edt_contrainte_repo;
#[cfg(feature = "labo")]
mod seed;
mod service;
#[allow(unused_imports)]
pub(crate) use ent_db_noyau::signal_repo;
pub use ent_db_noyau::url_guard;
pub mod rate_limit;
pub use rate_limit::{Decision, Quota, RateLimiter};

pub use ent_events::EventBusError;
pub use ent_object::presign;
pub use ent_object::ObjectStoreError;
pub use assiduite::{
    bornes_mois, deriver_demi_journees, heure_paris, seance_couverte, Contribution, DemiJournee,
    Periode, RegleAssiduite,
};
pub use discipline_d0::{
    decision_possible_le, plus_jours_ouvrables, texte_information_prealable, EffacementInscrit,
    MENTION_DROIT_DE_SE_TAIRE,
};
pub use discipline_vs::SignalementAssiduite;
pub use vie_scolaire::{
    types_vs, AbsentDuJour, DeclarationAbsence, DeclarationDuJour, DeclarerAbsence, DecompteEleve,
    DecompteMois, DemiJourneeEleve, IncoherenceAppel, RelanceAppel, RetardDuJour, Seance,
    SeanceSansAppel, TableauJour, VerificationAppels,
};
pub use assiduite_as1::{
    types_asd, ActiviteAppelee, MotifAsd, NatureMotif, ProfilAcademique, ProfilNiveau, RegleAsd, SaisieMotif,
    SaisieRegle, VersionMotif, MOTIF_TECHNIQUE_APPEL, TYPES_ACTIVITE_APPELEE,
};
pub use assiduite_as2::{
    etat_propose, libelle_court, meilleure_situation, situation_couvre, types_appel, AnnoncerRetard, AppelV2,
    CorrectionLigne, HistoLigne, IncoherenceV2, LigneAppelV2, OuvrirActivite, PoserLocalisation, RecapAppel,
    SaisieLigne, SituationAsd, ValidationAppel, LIEUX_LOCALISATION,
};
pub use assiduite_as3::{
    libelle_famille_texte, types_as3, ApercuMasse, BilanMasse, DecisionDemande, DemandeAsd, DemandeAutorisation,
    DepotJustificatif, DetailEpisode, EpisodeAsd, EpisodeVueFamille, EpisodeVueProfesseur, EtatEpisode,
    FiltreEpisodes, JustificatifAsd, LienJustificatif, ProposerQualification, PropositionAsd, QualifierEpisode,
    RequalifierEpisode, SeanceEpisode, SelectionMasse, LIBELLES_FAMILLE, MOTIFS_REQUALIFICATION, QUALIFICATIONS,
};
pub use assiduite_as4::{
    deriver_jour, expliquer, ArretMois, DemiJourneeCalc, DemiJourneeCalculee, Definition, EleveMoisArrete, Ouverture,
    ParamsJour, Raison, Rectification, ResumeRecalcul, CAUSES_RECTIFICATION,
};
pub use assiduite_as5_courriers::{CourrierAFaire, NumeroFauxAFaire};
pub use assiduite_as5::{
    delais_rythme, periode_de, AvisDemiJourneeAsd, BilanRelance, CommunicationFamille, ConsommateurFamilles, ContactAsd,
    CourrierAsd, EpisodeSansReponse, ParamFamille, PauseRelance, PreparerCourrier, RelanceAsd, TracerContact, ABANDONS_COURRIER,
    CANAUX_CONTACT, CONSOMMATEUR_FAMILLES, ETAPES, ISSUES_CONTACT, NATURES_COURRIER, RYTHMES,
};
pub use assiduite_as14::{synthese_accueil, SituationAccueil, SITUATION_ACCUEIL_LUE};
pub use assiduite_as6::{
    niveau_de, types_as6, AlerteAsd, BilanVerification, ConsommateurVerification, EntreeFile, FileDuMatin,
    PrevenirMaintenant, ResultatALaPlace, ResultatPrevenir, VigilanceAsd, CLOTURES_ALERTE, CONSOMMATEUR_VERIFICATION,
    RAISONS_A_LA_PLACE, RAISONS_PREVENIR,
};
pub use assiduite_tableau::{
    heure_bascule_defaut, heure_bascule_valide, preference_valide, ConfigTableau, ExcluDuJour, ExclusDuJour,
    PreferencePanneau, HEURE_BASCULE_DEFAUT, PANNEAUX_TABLEAU,
};
pub use appel_repo::{Appel, AppelLigne, AppelStatut, LigneEtat};
pub use auth_repo::{
    client_effectif, AssuranceSession, AuthUser, ClientSession, LoginIdentity, OptionsSession, PorteeSession,
    SessionAppareil, SessionInfo, StaffMember,
};
pub use edt_repo::{jour_semaine_iso, EdtCreneau};
pub use domain_eleve::horloge::jour_paris;
pub use domain_eleve::{EdtException, EdtExceptionKind};
pub use domain_eleve::{Annonce, AudienceAnnonce, CreerAnnonce, StatutAnnonce};
pub mod famille_restreinte;
pub use famille_restreinte::ReglageResponsableInterdit;
pub mod messagerie_m0b;
pub mod voyages;
pub mod voyages_argent;
pub mod voyages_argent_flux;
pub mod voyages_argent_v3;
pub mod voyages_contournement;
pub mod voyages_argent_repo;
pub mod voyages_budget;
pub mod voyages_bon_pour_accord;
pub mod voyages_budget_repo;
pub mod voyages_pdf;
pub mod voyages_prestataires;
pub mod voyages_prestataires_repo;
mod voyages_chambres;
mod voyages_cours;
pub mod voyages_courrier_ports;
pub mod voyages_engagement;
pub mod voyages_equipe;
pub mod voyages_guichet_vue;
pub mod voyages_exigences;
pub mod voyages_familles;
pub mod voyages_exigences_repo;
pub mod voyages_missions_repo;
pub mod voyages_passage;
pub mod voyages_courrier_repo;
pub mod voyages_journal_repo;
pub mod voyages_appels_repo;
pub mod voyages_rappels;
pub mod voyages_reactions;
pub mod materiel_m1;
pub mod voyages_annulation;
pub mod voyages_appel;
pub mod voyages_appel_etape;
pub mod voyages_ariane;
pub mod voyages_v9;
pub mod voyages_fijais;
pub mod voyages_terrain;
pub mod voyages_bilan;
pub mod voyages_bilan_pieces;
pub mod voyages_factures;
pub mod voyages_natures;
pub mod voyages_dossier_comptable;
pub mod voyages_reclassement;
pub mod voyages_tiers;
pub mod voyages_conservation;
pub mod voyages_ia;
pub mod voyages_deliberation;
pub mod voyages_premier_degre;
pub mod voyages_premier_degre_repo;
pub mod voyages_programmation;
pub mod materiel_m3;
pub mod materiel_m4;
pub mod materiel_m5;
pub mod materiel_astreinte;
pub mod materiel_cles;
pub mod materiel_securite;
pub mod materiel_conventions;
pub mod materiel_pertes;
pub mod materiel_pilotage;
pub mod materiel_rentree;
pub mod materiel_resa;
pub mod materiel_salle;
pub mod materiel_classement;
pub mod materiel_sortie;
pub mod materiel_conventions_preventif;
pub mod voyages_repercussions;
pub mod voyages_recap;
pub mod voyages_reprise;
pub mod voyages_reprise_repo;
pub mod voyages_restauration;
pub mod voyages_restauration_repo;
pub mod voyages_repo;
pub use messagerie_m0b::{
    ApercuAnnonce, FilOuvert, LienAVerifier, MessageEnvoye, OptionsEnvoiMessage, PageFils,
    ParamsListeFils, ReglagePlageCalme, ReglagePlageCalmeSaisie,
};
pub use domain_eleve::{
    DeclarerRetard, GroupeChamps, GroupesAutorises, MasqueChamps, NiveauIdentite, ProfilChamps,
    Retard,
};
pub use domain_eleve::{
    CompetenceItem, CreerCompetenceItem, EvaluerCompetence, EvaluationCompetence, NiveauMaitrise,
};
pub use annonce_repo::PgAnnonceRepo;
pub use retard_repo::PgRetardRepo;
pub use competence_repo::{EvaluationLue, PgCompetenceRepo};
pub use passkey_repo::{ChallengeRow, PasskeyRow, PgPasskeyRepo};
pub use oidc_repo::{
    OidcProviderPublic, OidcProviderRow, OidcProviderUpsert, OidcStateInsert, OidcStateRow,
    PgOidcRepo,
};
pub use eleve_compte_repo::EleveCompte;
pub use copilote::{
    analyser, format_eur, Intention, ReponseCopilote, CAPACITES, COPILOTE_JOURS_DEFAUT,
};
pub use foyer_repo::{CreateLien, EleveLien, LienDossierFoyer, UpdateLien};
// S2-7 : commandes utiles aux tests contre le backend (frontend).
pub use domain_eleve::{CreateEleve, CreerNotePeriode};
pub use mail_repo::MailOutboxRow;
pub use iban_histo_repo::IbanHisto;
/// D2 : contrôle des fichiers déposés (réexport d'`ent-object`).
pub use ent_object::upload;
pub use champs_chiffres::{
    rechiffrer_champs_sensibles, ChampsSensibles, RapportRechiffrement, CHAMPS_CHIFFRES,
};
pub use sms_repo::SmsOutboxRow;
pub use push_repo::PushDevice;
pub use service::{EnfantFamille, UsageEnfants};
pub use service::CompteEleveProvisionne;
pub use service::ReglagePool;
pub use matiere_repo::{CreateMatiere, Matiere};
pub use securite_repo::PolitiqueSecurite;
pub use droits_ctx::DroitsActeur;
pub use droits_repo::{Droit, RoleEtab, RoleSaisie};
pub use eleve_champs::{EleveVue, FiltreListeEleves, ListeEleves, LISTE_PLAFOND};
pub use ref_commun::Acteur;
pub use referentiel_annee::{AnneeDetail, RapportLot, RapportOuverture, RapportReconduction};
pub use referentiel_classe_id::{ComparaisonClasse, TABLES_CLASSE};
pub use referentiel_groupes::{GroupeAdmin, ResponsableGroupe};
pub use referentiel_seances::{
    planifier_seances, CreneauSource, ExceptionSource, RapportSeances, Seance as SeanceRef, SeancePlan,
};
pub use referentiel_structure::{
    code_niveau_de_texte, grille_standard, verifier_couverture, CreneauGrille, CreneauGrilleSaisie,
    JourCalendrier, Mef, MefImport, Niveau, Periode as PeriodeRef, PeriodeSaisie, RapportImportMef, Site,
    NIVEAUX_NATIONAUX,
};
pub use edt_admin::{
    detecter_conflits, tous_les_conflits, CibleEdt, ConflitEdt, CreneauAdmin, CreneauConflit,
    CreneauSaisie, Indisponibilite, JourFerme, NatureConflit, ResultatCreneau, SeanceSemaine,
    SemaineEdt,
};
pub use edt_remplacement::{
    AbsenceSeances, AbsenceVue, Candidat, ChangementEdt, ClasseTouchee, CmdAnnulationMasse,
    CmdDeplacement, CmdRemplacement, RapportMasse, ResultatException, SeanceTouchee,
    DROITS_REMPLACEMENT,
};
pub use delegation::{
    droits_du_catalogue, Delegation, DelegationSaisie, DroitDelegue, DELEGATION_DUREE_MAX_JOURS,
};
pub use individu::{
    DeclarationRecue, LienIndividu, MonIndividu, MonLienIndividu, PropositionIndividu, MOTIFS_ECARTEE, MOTIFS_LEVEE,
    MOTIFS_LIEN,
};
pub use dossier_personnes::{
    PayeurSaisi,
    AjoutResponsable, LienEnAttente, LienResultat,
    ActionFiche, ContactSaisie, ContactUrgence, EntreeChronologie, FicheEleve, FusionPersonne,
    LienSaisie, Personne, PersonneSaisie, PersonneTrouvee, Responsable, ResumeSections,
    AdresseParquee, AlertesProtection, LienEnAttenteEleve, PieceIdentite, ProtectionADeclarer, ReserveDeclaree,
    ConflitInteretVu, InterdictionSaisie, InterdictionVue, LectureDossierAdmin, NatureConflit as NatureConflitInteret,
    AncienneIdentite, ChoixDivergence, Consentement, CoordonneeSaisie, Coordonnee, CoordonneesPersonne,
    DivergenceCompte, HistoriqueCoordonnee, IdentiteSaisie, NatureIdentite, NatureRemplacement,
    PreferencesPersonne, PropositionSeparation, RaisonCoordonnee, SeparationNom, VerificationEnvoyee,
    VersionIdentite, CONSENTEMENTS, classer_telephone, masque_courriel, masque_telephone,
    normaliser_telephone, valider_joignable,
};
pub use etablissement_repo::{normaliser_domaine, EtablissementInfo};
pub use referentiel_repo::{
    niveau_de_code, role_peut_gerer_referentiel, role_peut_lire_referentiel, AnneeScolaire,
    ROLE_AUTORISE_MOTEUR_GESTION, ROLE_AUTORISE_MOTEUR_LECTURE,
    Affectation, Classe, ClasseResume, CreerService, Groupe, RapportAmorcage,
    ServiceEnseignement,
};
pub use controle_demarrage::DroitAnnulation;
pub use ecole_e0::{ClasseNiveau, EcoleProfil, EcoleProfilSaisi};
pub use ecole_e6::{ConventionCommune, ConventionCommuneSaisie, ListeCommune};
pub use ecole_e5::{MembreEquipeClasse, MembreEquipeSaisi};
pub use ecole_e4::{AnomalieExportOnde, ExportOnde, ExportOndeTrace, NiveauEleve};
pub use ecole_e3::{LigneLivretFamille, LivretFamille, LivretPeriode, PositionLivret};
pub use ecole_e2::{EntreeCahierJournal, EntreeCahierSaisie, PageCahierJournal};
pub use ecole_e1::{AppelEcole, CompteAbsences, LigneAppelEcole, LigneAppelSaisie};
pub use ecole_e1b::{AppelFamille, DepartEcole, RythmeSaisi};
pub use ecole_tableau::TableauEcoles;
pub use ecole_l35::PhotoSaisie as PhotoClasseSaisie;
pub use restauration_r0::{ConsigneAlimentaire, ConsignesPassage};
pub use restauration_r2::{AppareilVue, BadgeEmis, BadgeVue};
pub use restauration_r2_self::{AttestationConsignes, CarteSelf, EcartSelf, ReglageRepas};
pub use restauration_r3::{
    AssiettesAdaptees, CommandeVue, EffectifJour, Etiquette, InstantaneVue, LigneSecours, PlatPrevu, Prestataire,
    PrevuServi,
};
pub use restauration_r9::{DonVue, EgalimVue, IndicateursRepas, PeseeVue};
pub use restauration_r12::{droits_constates_csv, DroitConstate, RapprochementVue, TemoinVue, TemperatureVue};
pub use restauration_r1e::{ElevePropose, InscriptionRepas, LotInscription, NonRepasVue};
pub use restauration_r6::{DemandeRemise, LigneMois, MoisRestauration, Quantites};
pub use restauration_r10::{
    CarteLot, ConsignesSecours, EleveSecours, ListeSecours, LotCartes, QrJour, ReglageSelfMobile, ResultatGeste,
    ServiceSecours,
};
pub use restauration_r7::{
    Commensal, CommensalSaisie, MonRepas, PreferenceEleveLigne, PreferencesEleve, PreferencesVue, RepasCommensal,
};
pub use restauration_r8::{
    CommandeGroupe, CommandeGroupeSaisie, CommandeSortieRecue, LigneSortie, PanierAttendu, PaniersDuJour,
};
pub use restauration_r4::{JourRepas, ResultatReservation};
pub use restauration_r4_choix::{ChoixJour, IncidentReservation, PlatChoix, PrevisionPlat};
pub use restauration_r5::{PlatSaisi, PlatVue};
pub use restauration_r5_menus::{
    JourSemaine, LigneMenuSaisie, LigneMenuVue, LigneSemaine, MenuVue, PublicationMenu, VersionMenuVue,
};
pub use restauration_r1::{jours_proposes, EcartRegimeRepas, FormuleRepas, FormuleSaisie, LigneDroit, NonRepasSaisi, PointService};
pub use migrate::{apply_socle_migrations, MigrateError, MIGRATION_TAG};
/// Corps de modification des paramètres financiers (réexporté pour le labo : F0, FD-11).
pub use ent_types::finances::ParametresFinancesBody;
pub use tenant_tx::{RlsMode, TenantTx};
pub use pra::{
    EcartInventaire, Inventaire, InventaireTable, RapportIntegrite, INVENTAIRE_VERSION,
    TABLES_VOLATILES,
};
pub use motif_repo::AbsenceMotif;
pub use note_repo::{Note, SaisirNote};
pub use option_repo::PgOptionRepo;
#[cfg(feature = "labo")]
pub use seed::{LaboCast, LaboEleve, LaboPersona, LABO_PASSWORD};
pub use service::nom_fichier_document;
pub use service::{
    BankRapprochementSummary, CauseRefusEcriture, EntDbError, LienFichier, LoginOutcome, OidcProviderParams, PgEnt, SsoReglage,
    PersonnelProvisionne, ProvisionnerPersonnel, ReinitialisationMdp, RefusMetier, SondeMetrique,
};
pub use ent_oidc::{OidcError, OidcTransport};
pub use domain_eleve::SignalAbsence;
pub use url_guard::{assert_local_postgres_url, UrlGuardError};

#[cfg(all(test, feature = "labo"))]
mod scenarios;

#[cfg(all(test, feature = "labo"))]
mod tests_referentiel;
#[cfg(all(test, feature = "labo"))]
mod tests_referentiel_s2;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s8;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_s2;
#[cfg(all(test, feature = "labo"))]
mod tests_absences_personnels;
#[cfg(all(test, feature = "labo"))]
mod tests_absences_personnels_pieces;
#[cfg(all(test, feature = "labo"))]
mod tests_absences_personnels_parametres;
#[cfg(all(test, feature = "labo"))]
mod tests_individu;
#[cfg(all(test, feature = "labo"))]
mod tests_individu_voyages;
#[cfg(all(test, feature = "labo"))]
mod tests_individu_socles;
#[cfg(all(test, feature = "labo"))]
mod tests_individu_avis;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t0;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t1_t2;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t3;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t4;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t5;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t6;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t8;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t13;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_t9;
#[cfg(all(test, feature = "labo"))]
mod tests_edt_ateliers;

#[cfg(all(test, feature = "labo"))]
mod tests_socle1;
#[cfg(all(test, feature = "labo"))]
mod tests_d036;
#[cfg(all(test, feature = "labo"))]
mod tests_rls;
#[cfg(all(test, feature = "labo"))]
mod tests_rls_lots;
#[cfg(test)]
mod garde_rls_stricte;
#[cfg(all(test, feature = "labo"))]
mod garde_search_path;
#[cfg(all(test, feature = "labo"))]
mod tests_search_path_t1;
#[cfg(all(test, feature = "labo"))]
mod tests_rls_stricte;
#[cfg(all(test, feature = "labo"))]
mod tests_objets;
#[cfg(all(test, feature = "labo"))]
mod tests_reprise_bytea;
// Socle 28, R2 : base de test migrée seulement (pas de jeu de labo).
#[cfg(test)]
mod tests_reprise_r2;
// Socle 28, R3 : rapprochement, file « à décider », décisions (PgEnt : droits côté serveur).
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_attendus;
#[cfg(test)]
mod tests_reprise_r3;

#[cfg(all(test, feature = "labo"))]
mod tests_roles;
#[cfg(all(test, feature = "labo"))]
mod tests_sso_securite;
#[cfg(all(test, feature = "labo"))]
mod tests_correctif_s01;
#[cfg(all(test, feature = "labo"))]
mod tests_comptes_securite;
#[cfg(all(test, feature = "labo"))]
mod tests_outbox;
#[cfg(all(test, feature = "labo"))]
mod tests_revue_finale;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_st0;
#[cfg(all(test, feature = "labo"))]
mod tests_imports_sts;
#[cfg(all(test, feature = "labo"))]
mod tests_rentree_complete;
#[cfg(all(test, feature = "labo"))]
mod tests_imports_epreuves_csv;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_st1a;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_st1b;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_offres;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_convention;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_suivi;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_abri;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_allocation;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_attestation;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_incidents;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_visites;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_college;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_mobilite;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_pilotage;
#[cfg(all(test, feature = "labo"))]
mod tests_stages_reglementaire;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d1;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d2;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d3;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d4;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d7;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d5;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d6;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d8;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d9;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d10;
#[cfg(all(test, feature = "labo"))]
mod tests_prevention;
#[cfg(all(test, feature = "labo"))]
mod tests_obligations;
#[cfg(all(test, feature = "labo"))]
mod tests_discipline_d13;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n0a;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n0b;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n1;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n2;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n11;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n3;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n8;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n4;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_n12;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_l6b;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_l6c1;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_l6c2;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_l6d;
#[cfg(all(test, feature = "labo"))]
mod tests_notifications_modules;
#[cfg(all(test, feature = "labo"))]
mod tests_d022;
#[cfg(all(test, feature = "labo"))]
mod tests_d022_bis;
#[cfg(all(test, feature = "labo"))]
mod tests_recette_personas;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s1;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s2;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s3;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_l4;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s4;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s6;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s5;
#[cfg(all(test, feature = "labo"))]
mod tests_structure_s7;
#[cfg(all(test, feature = "labo"))]
mod tests_dossier_personnes;
#[cfg(all(test, feature = "labo"))]
mod tests_separation;
#[cfg(all(test, feature = "labo"))]
mod tests_administratif_a0;
#[cfg(all(test, feature = "labo"))]
mod tests_administratif_a0bis;
#[cfg(all(test, feature = "labo"))]
mod tests_administratif_a11;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p0;
#[cfg(all(test, feature = "labo"))]
mod tests_courriers;
#[cfg(all(test, feature = "labo"))]
mod tests_courriers_imprimes;
#[cfg(test)]
mod tests_courriers_serie;
#[cfg(all(test, feature = "labo"))]
mod tests_parcours;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p1;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p2;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p3;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p4;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p5;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p6;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p10;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p7;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p1a;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p1b;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p1c;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p1d;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p9_p10;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p2;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p3;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p4;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p6a_p7;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p7b;
#[cfg(all(test, feature = "labo"))]
mod tests_facturation_annee;
#[cfg(all(test, feature = "labo"))]
mod tests_controle_remboursements;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p6bc;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p13_recours;
#[cfg(all(test, feature = "labo"))]
mod tests_periscolaire;
#[cfg(all(test, feature = "labo"))]
mod tests_periscolaire_suites;
#[cfg(all(test, feature = "labo"))]
mod tests_periscolaire_services;
#[cfg(all(test, feature = "labo"))]
mod tests_association_sportive;
#[cfg(all(test, feature = "labo"))]
mod tests_periscolaire_regles;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p15;
#[cfg(all(test, feature = "labo"))]
mod tests_lot_a;
#[cfg(all(test, feature = "labo"))]
mod tests_lot_b;
#[cfg(all(test, feature = "labo"))]
mod tests_lot_c;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p16;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p8;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_prevision;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_installation;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p9;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_p5;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_contre_revue;
#[cfg(all(test, feature = "labo"))]
mod tests_controle_credits;
#[cfg(all(test, feature = "labo"))]
mod tests_paiements_securite_643;
#[cfg(all(test, feature = "labo"))]
mod tests_verif_finances_a;
#[cfg(all(test, feature = "labo"))]
mod tests_personnels_p13;
#[cfg(all(test, feature = "labo"))]
mod tests_administratif_a1;
#[cfg(all(test, feature = "labo"))]
mod tests_administratif_a2;
#[cfg(all(test, feature = "labo"))]
mod tests_vie_scolaire;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as0;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as1;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as2;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as3;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as4;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as5;
#[cfg(all(test, feature = "labo"))]
mod tests_espaces_et0;
#[cfg(all(test, feature = "labo"))]
mod tests_espaces_et1;
#[cfg(all(test, feature = "labo"))]
mod tests_espaces_et2;
#[cfg(test)]
mod garde_espaces;
#[cfg(test)]
mod garde_paie_rh0;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as6;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as7;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as8;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as9;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as9b;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as11;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as11b;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_as10;
#[cfg(all(test, feature = "labo"))]
mod tests_assiduite_tableau;
#[cfg(all(test, feature = "labo"))]
mod tests_famille_restreinte;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_argent;
#[cfg(all(test, feature = "labo"))]
mod tests_f1834_securite;
#[cfg(all(test, feature = "labo"))]
mod tests_f1834_suite;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_courriers;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_ia;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_dossiers;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_inscriptions;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_paie;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_rgpd;
#[cfg(all(test, feature = "labo"))]
mod tests_passe_stages;
#[cfg(all(test, feature = "labo"))]
mod tests_securite_attributions;
#[cfg(all(test, feature = "labo"))]
mod tests_securite_lectures;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_public;
#[cfg(all(test, feature = "labo"))]
mod tests_invitations;
#[cfg(all(test, feature = "labo"))]
mod tests_evenements_invitations;
#[cfg(all(test, feature = "labo"))]
mod tests_partenariats;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions;
#[cfg(all(test, feature = "labo"))]
mod tests_echanges_ecrans;
#[cfg(all(test, feature = "labo"))]
mod tests_echanges_suivi;
#[cfg(all(test, feature = "labo"))]
mod tests_imports_epreuves_familles;
#[cfg(all(test, feature = "labo"))]
mod tests_imports_epreuves_reprise;
#[cfg(all(test, feature = "labo"))]
mod tests_imports_rentree;
#[cfg(all(test, feature = "labo"))]
mod tests_reprise_fichiers;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i2;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i3_i4;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i5;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i5_revue;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i5_passe3;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i5_passe4;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i5_suites;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i5_suites6;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_i5_suites7;
#[cfg(all(test, feature = "labo"))]
mod tests_cahier;
#[cfg(all(test, feature = "labo"))]
mod tests_bascule;
#[cfg(all(test, feature = "labo"))]
mod tests_finances;
#[cfg(all(test, feature = "labo"))]
mod tests_finances_f2;
#[cfg(all(test, feature = "labo"))]
mod tests_finances_f3;
#[cfg(all(test, feature = "labo"))]
mod tests_sante;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s0;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so0;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in0;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s1;
#[cfg(all(test, feature = "labo"))]
mod tests_pool_jit;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s2;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s2b;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s2c;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s3;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s7;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s8;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s6;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s10;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_s9;
#[cfg(all(test, feature = "labo"))]
mod tests_sante_accidents;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in1;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in2;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in2b;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in3b;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in4a;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in5a;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in5b;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in6;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex1;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex2;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex2c;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex3;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex4;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or0;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or1;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or2;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or3;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or4;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or5;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or7;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or8;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or9;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_or10;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_suite37;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex5;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex6;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_errata;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex7;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex8;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex12;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex11;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex10;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex9;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex14;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex15;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex16;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex18;
#[cfg(all(test, feature = "labo"))]
mod tests_examens_ex13;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in7a;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in7b;
#[cfg(all(test, feature = "labo"))]
mod tests_lsl;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in8a;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in12;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in8d;
#[cfg(test)]
mod tests_inclusion_w2_parite;
#[cfg(test)]
mod tests_examens_web_parite;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in11b;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in9;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_reprise;
#[cfg(all(test, feature = "labo"))]
mod tests_inclusion_in11a;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_socle;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_identite;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_identifiants;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_jour_etablissement;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_scolarite;
#[cfg(all(test, feature = "labo"))]
mod tests_demandes;
#[cfg(all(test, feature = "labo"))]
mod tests_demandes_service;
#[cfg(all(test, feature = "labo"))]
mod tests_demandes_n1_1;
#[cfg(all(test, feature = "labo"))]
mod tests_demandes_n1_2;
#[cfg(all(test, feature = "labo"))]
mod tests_demandes_n1_3;
#[cfg(all(test, feature = "labo"))]
mod tests_demandes_n1_5;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_d2;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_d3;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_d4;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_d5;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_d6;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_d10;
#[cfg(all(test, feature = "labo"))]
mod tests_documents_elimination;
#[cfg(all(test, feature = "labo"))]
mod tests_internat;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i2;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i6;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i3;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i4;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac0;
#[cfg(all(test, feature = "labo"))]
mod tests_conseils_b1;
#[cfg(all(test, feature = "labo"))]
mod tests_conseils_b2;
#[cfg(all(test, feature = "labo"))]
mod tests_conseils_b3;
#[cfg(all(test, feature = "labo"))]
mod tests_conseils_b4;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_b8a;
#[cfg(all(test, feature = "labo"))]
mod tests_orientation_fiches;
#[cfg(all(test, feature = "labo"))]
mod tests_visio_vi1;
#[cfg(all(test, feature = "labo"))]
mod tests_visio_classe;
#[cfg(all(test, feature = "labo"))]
mod tests_visio_continuite;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_ch1;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_conversations;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_plans;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_commandes;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_declaration;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_documentation;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_copilote;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_metiers;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_incidents;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_consommation;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_exclusion;
#[cfg(all(test, feature = "labo"))]
mod tests_ia_ch2_ch3b;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac1;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac2;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac3;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac4;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac5;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac8;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_ac6;
#[cfg(all(test, feature = "labo"))]
mod tests_accueil_recherche;
#[cfg(all(test, feature = "labo"))]
mod tests_remise_gestes;
#[cfg(all(test, feature = "labo"))]
mod tests_fiche_rentree;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh0;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh1;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh1b;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh1c;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi1;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi2;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi3;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi4;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi5;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi7;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi8;
#[cfg(all(test, feature = "labo"))]
mod tests_pilotage_pi9b;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba5;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba1;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba2;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba3;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba4;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba4_suite;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so1;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so2;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so3;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so12;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so4;
#[cfg(all(test, feature = "labo"))]
mod tests_reglages_figes;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so5;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so6;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so7;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so9;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_so11;
#[cfg(all(test, feature = "labo"))]
mod tests_suivi_compl;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba6;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba7;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba9_pba10;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba8;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba12;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_manques_c;
#[cfg(all(test, feature = "labo"))]
mod tests_cfa;
#[cfg(all(test, feature = "labo"))]
mod tests_postbac_pba13_14;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh2;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite;
#[cfg(all(test, feature = "labo"))]
mod tests_controle_compta;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite_reglementaire;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite_achats;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite_pieces;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite_regie;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite_notes_frais;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite_recurrences;
#[cfg(all(test, feature = "labo"))]
mod tests_comptabilite_complements;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh23;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh2c;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh8_obligations;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh8;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh9;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh26;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh_listes;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh24;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh25;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh3;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh3b;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh4;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh4b;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh22;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh6;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_moi;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh7;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh21;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_dsn;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh11;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh12;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_confidentialite;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh12c;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh13a;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_depart;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_dossier;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh13b;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh13e;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh16;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh16c;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh19b;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_rh19c;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_virements;
#[cfg(all(test, feature = "labo"))]
mod tests_paie_complements;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i5;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i7;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i9;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i8;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i4_correctifs;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i4_passe2;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i4_passe3;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i4_suites2;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i4_suites3;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_sorties_avis;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_i12_purges;
#[cfg(all(test, feature = "labo"))]
mod tests_internat_suites;
#[cfg(all(test, feature = "labo"))]
mod tests_horloge_fuseau;
#[cfg(all(test, feature = "labo"))]
mod tests_semis_relatif;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_propositions;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_recherche;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_doublons;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_fusion;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_protection;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_indicateurs;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_revue_securite;
#[cfg(all(test, feature = "labo"))]
mod tests_eleve_e9;
#[cfg(test)]
mod tests_voyages_v0a;
#[cfg(test)]
mod tests_automatismes;
#[cfg(all(test, feature = "labo"))]
mod tests_transversaux;
#[cfg(all(test, feature = "labo"))]
mod tests_specialites;
#[cfg(all(test, feature = "labo"))]
mod tests_repartition;
#[cfg(all(test, feature = "labo"))]
mod tests_portail_p1;
#[cfg(all(test, feature = "labo"))]
mod tests_mise_en_service_ms2;
#[cfg(all(test, feature = "labo"))]
mod tests_aide;
#[cfg(all(test, feature = "labo"))]
mod tests_activation_lettre;
#[cfg(all(test, feature = "labo"))]
mod tests_doublon;
#[cfg(all(test, feature = "labo"))]
mod tests_etat_service;
#[cfg(all(test, feature = "labo"))]
mod tests_support_editeur;
#[cfg(all(test, feature = "labo"))]
mod tests_portail_p7;
#[cfg(all(test, feature = "labo"))]
mod tests_portail_p8;
#[cfg(all(test, feature = "labo"))]
mod tests_afaire_p2;
#[cfg(all(test, feature = "labo"))]
mod tests_afaire_p3;
#[cfg(all(test, feature = "labo"))]
mod tests_afaire_p4;
#[cfg(all(test, feature = "labo"))]
mod tests_recherche_p5;
#[cfg(test)]
mod tests_voyages_v0b;
#[cfg(test)]
mod tests_voyages_v0d;
#[cfg(test)]
mod tests_voyages_annulation;
#[cfg(test)]
mod tests_voyages_v1;
#[cfg(test)]
mod tests_voyages_v2a;
#[cfg(test)]
mod tests_voyages_v3;
#[cfg(test)]
mod tests_materiel_m1;
#[cfg(test)]
mod tests_materiel_m3;
#[cfg(test)]
mod tests_materiel_m4;
#[cfg(test)]
mod tests_materiel_m5;
#[cfg(test)]
mod tests_materiel_cles;
#[cfg(test)]
mod tests_materiel_astreinte;
#[cfg(test)]
mod tests_materiel_securite;
#[cfg(all(test, feature = "labo"))]
mod tests_materiel_conventions;
#[cfg(test)]
mod tests_materiel_pertes;
#[cfg(test)]
mod tests_materiel_pilotage;
#[cfg(test)]
mod tests_materiel_rentree;
#[cfg(test)]
mod tests_materiel_resa;
#[cfg(all(test, feature = "labo"))]
mod tests_materiel_sortie;
#[cfg(test)]
mod tests_voyages_v7;
#[cfg(all(test, feature = "labo"))]
mod tests_voyages_appels;
#[cfg(test)]
mod tests_voyages_v10;
#[cfg(test)]
mod tests_voyages_v3a;
#[cfg(test)]
mod tests_voyages_v6a;
#[cfg(test)]
mod tests_voyages_v8;
#[cfg(test)]
mod tests_voyages_v8_premier_degre;
#[cfg(test)]
mod tests_voyages_v9;
#[cfg(test)]
mod tests_voyages_v9_etranger;
#[cfg(test)]
mod tests_voyages_v5;
#[cfg(test)]
mod tests_voyages_v11;
#[cfg(all(test, feature = "labo"))]
mod tests_voyages_factures;
#[cfg(test)]
mod tests_voyages_v15;
#[cfg(test)]
mod tests_voyages_v13;
#[cfg(test)]
mod tests_voyages_v8b;
#[cfg(test)]
mod tests_voyages_v12;
#[cfg(test)]
mod tests_voyages_v0c;
#[cfg(test)]
mod tests_voyages_equipe;
#[cfg(all(test, feature = "labo"))]
mod tests_perf_seances_comptes;

/// URL de la base des tests d'intégration (`ENT_DATABASE_URL`).
///
/// Sans base : `None` et le test s'ignore en local, mais **échoue explicitement** en CI
/// (`CI` défini) ou si `ENT_EXIGER_BASE=1` : un test d'intégration vert sans avoir rien
/// vérifié donne une fausse assurance (socle 3, I0 §2.2 pt 13).
pub fn url_base_de_test() -> Option<String> {
    let url = std::env::var("ENT_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty());
    if url.is_none() {
        let exige = std::env::var("ENT_EXIGER_BASE").is_ok_and(|v| matches!(v.trim(), "1" | "true"))
            || std::env::var("CI").is_ok_and(|v| !v.trim().is_empty() && v.trim() != "false");
        assert!(
            !exige,
            "ENT_DATABASE_URL absente : les tests d'intégration exigent une base en CI (ENT_EXIGER_BASE)"
        );
    }
    url
}

#[cfg(all(test, feature = "labo"))]
mod tests_dossier_majeur;
#[cfg(all(test, feature = "labo"))]
mod tests_dossier_deces;
#[cfg(all(test, feature = "labo"))]
mod tests_inscriptions_effectifs;

#[cfg(test)]
mod integration_tests {
    use super::*;
    use chrono::NaiveDate;
    use domain_eleve::{
        ChangeClasse, CreateEleve, DeclareAbsence, SortirEleve, today_utc, EleveStatus,
    };
    use uuid::Uuid;

    fn local_url() -> Option<String> {
        std::env::var("ENT_DATABASE_URL")
            .ok()
            .filter(|u| !u.trim().is_empty())
    }

    async fn connect_local() -> Option<PgEnt> {
        let url = local_url()?;
        if assert_local_postgres_url(&url).is_err() {
            panic!("ENT_DATABASE_URL must be local — refus de lancer L1 sur un hôte distant");
        }
        let ent = PgEnt::connect(&url).await.expect("connect local");
        ent.migrate().await.expect("migrate");
        Some(ent)
    }

    #[tokio::test]
    async fn connect_rejects_remote_even_if_env_points_away() {
        match PgEnt::connect("postgresql://u:p@51.158.57.80:20566/db").await {
            Err(EntDbError::Url(UrlGuardError::RemoteHost { host })) => {
                assert_eq!(host, "51.158.57.80");
            }
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("remote must fail before TCP"),
        }
    }

    #[tokio::test]
    async fn create_and_change_classe_persists_when_local_db_available() {
        let Some(ent) = connect_local().await else {
            eprintln!("skip: set ENT_DATABASE_URL to a 127.0.0.1 Postgres to run L1");
            return;
        };

        let etab = Uuid::new_v4();
        let eleve = ent
            .create_eleve(CreateEleve {
                etablissement_id: etab,
                nom: "Test".into(),
                prenom: "L1".into(),
                ine: None,
                sexe: None,
                date_naissance: None,
                numero_badge: None,
                redoublant: false,
                classe: Some("6A".into()),
                regime: None,
                mef: None,
                site: None,
                date_entree: Some(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()),
                date_sortie: None,
                motif_sortie: None,
                actor_user_id: Some("coder".into()),
            })
            .await
            .expect("create");

        let jour = today_utc();
        ent.change_classe(ChangeClasse {
            etablissement_id: etab,
            eleve_id: eleve.id,
            nouvelle_classe: "5B".into(),
            date_effet: jour,
            actor_user_id: None,
        })
        .await
        .expect("change");

        let loaded = ent
            .get_eleve(etab, eleve.id)
            .await
            .expect("get")
            .expect("exists");
        assert_eq!(loaded.classe.as_deref(), Some("5B"));

        let in_5b = ent
            .eleves_en_classe_au(etab, "5B", jour)
            .await
            .expect("effectif");
        assert!(in_5b.iter().any(|e| e.id == eleve.id));
        let in_6a = ent
            .eleves_en_classe_au(etab, "6A", jour)
            .await
            .expect("old");
        assert!(!in_6a.iter().any(|e| e.id == eleve.id));

        let evenements: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'scolarite.classe_changed'")
            .bind(etab).fetch_one(ent.pool_verif()).await.expect("outbox");
        assert!(evenements >= 1);

        let other = Uuid::new_v4();
        assert!(ent.get_eleve(other, eleve.id).await.expect("x").is_none());
        assert!(ent
            .eleves_en_classe_au(other, "5B", jour)
            .await
            .expect("iso")
            .is_empty());
    }

    #[tokio::test]
    async fn date_effet_jeudi_laisse_mardi_en_6a() {
        let Some(ent) = connect_local().await else {
            eprintln!("skip: set ENT_DATABASE_URL to a 127.0.0.1 Postgres to run L1");
            return;
        };

        let etab = Uuid::new_v4();
        let mardi = NaiveDate::from_ymd_opt(2026, 10, 6).unwrap();
        let jeudi = NaiveDate::from_ymd_opt(2026, 10, 8).unwrap();
        let eleve = ent
            .create_eleve(CreateEleve {
                etablissement_id: etab,
                nom: "Chrono".into(),
                prenom: "Daté".into(),
                ine: None,
                sexe: None,
                date_naissance: None,
                numero_badge: None,
                redoublant: false,
                classe: Some("6A".into()),
                regime: Some("DP".into()),
                mef: None,
                site: None,
                date_entree: Some(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()),
                date_sortie: None,
                motif_sortie: None,
                actor_user_id: None,
            })
            .await
            .expect("create");

        ent.change_classe(ChangeClasse {
            etablissement_id: etab,
            eleve_id: eleve.id,
            nouvelle_classe: "5B".into(),
            date_effet: jeudi,
            actor_user_id: None,
        })
        .await
        .expect("cutover");

        let mardi_6a = ent
            .eleves_en_classe_au(etab, "6A", mardi)
            .await
            .expect("mardi");
        assert!(mardi_6a.iter().any(|e| e.id == eleve.id));
        let jeudi_5b = ent
            .eleves_en_classe_au(etab, "5B", jeudi)
            .await
            .expect("jeudi");
        assert!(jeudi_5b.iter().any(|e| e.id == eleve.id));

        let periodes = ent.list_periodes(etab, eleve.id).await.expect("hist");
        assert!(periodes.iter().any(|p| p.valeur == "6A" && p.date_fin.is_some()));
        assert!(periodes
            .iter()
            .any(|p| p.valeur == "5B" && p.date_fin.is_none()));
    }

    #[tokio::test]
    async fn sortie_retire_de_leffectif_sans_effacer_historique() {
        let Some(ent) = connect_local().await else {
            eprintln!("skip: set ENT_DATABASE_URL to a 127.0.0.1 Postgres to run L1");
            return;
        };

        let etab = Uuid::new_v4();
        let entree = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        let sortie = today_utc();
        let eleve = ent
            .create_eleve(CreateEleve {
                etablissement_id: etab,
                nom: "Sortie".into(),
                prenom: "L1".into(),
                ine: None,
                sexe: None,
                date_naissance: None,
                numero_badge: None,
                redoublant: false,
                classe: Some("3C".into()),
                regime: None,
                mef: None,
                site: None,
                date_entree: Some(entree),
                date_sortie: None,
                motif_sortie: None,
                actor_user_id: None,
            })
            .await
            .expect("create");

        let avant = entree;
        assert!(ent
            .eleves_en_classe_au(etab, "3C", avant)
            .await
            .expect("avant")
            .iter()
            .any(|e| e.id == eleve.id));

        ent.sortir(SortirEleve {
            etablissement_id: etab,
            eleve_id: eleve.id,
            date_sortie: sortie,
            motif_sortie: Some("fin".into()),
            actor_user_id: None,
        })
        .await
        .expect("sortie");

        let in_3c = ent
            .eleves_en_classe_au(etab, "3C", sortie)
            .await
            .expect("effectif");
        assert!(!in_3c.iter().any(|e| e.id == eleve.id));
        let loaded = ent.get_eleve(etab, eleve.id).await.expect("get").expect("row");
        assert_eq!(loaded.status, EleveStatus::Sorti);
        assert_eq!(loaded.date_sortie, Some(sortie));
        // Historique encore lisible
        assert!(!ent
            .list_periodes(etab, eleve.id)
            .await
            .expect("hist")
            .is_empty());
    }

    #[tokio::test]
    async fn absence_motif_sejour_lue_partout_quand_local_db() {
        let Some(ent) = connect_local().await else {
            eprintln!("skip: set ENT_DATABASE_URL to a 127.0.0.1 Postgres to run L1");
            return;
        };

        let etab = Uuid::new_v4();
        let eleve = ent
            .create_eleve(CreateEleve {
                etablissement_id: etab,
                nom: "Sejour".into(),
                prenom: "JourJ".into(),
                ine: None,
                sexe: None,
                date_naissance: None,
                numero_badge: None,
                redoublant: false,
                classe: Some("4B".into()),
                regime: None,
                mef: None,
                site: None,
                date_entree: None,
                date_sortie: None,
                motif_sortie: None,
                actor_user_id: None,
            })
            .await
            .expect("create");

        let debut = today_utc();
        let fin = debut + chrono::Duration::days(1);
        ent.declare_absence(DeclareAbsence {
            etablissement_id: etab,
            eleve_id: eleve.id,
            debut,
            fin,
            motif: "sejour".into(),
            actor_user_id: None,
        })
        .await
        .expect("declare");

        assert!(ent
            .eleve_est_absent(etab, eleve.id, debut)
            .await
            .expect("read"));
        assert!(ent
            .eleve_est_absent(etab, eleve.id, fin)
            .await
            .expect("read fin"));
        let other = Uuid::new_v4();
        assert!(!ent
            .eleve_est_absent(other, eleve.id, debut)
            .await
            .expect("tenant"));
    }
}
