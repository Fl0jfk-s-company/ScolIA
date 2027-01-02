//! Client typé des routes JSON **existantes** d'`ent-api`.
//!
//! Le backend n'est pas modifié : ces types reproduisent le contrat JSON de
//! `ent-api/src/dto.rs` (privé et sérialisation seule côté serveur). À terme, une
//! crate de types partagée (`ent-types`) supprimerait cette copie — évolution
//! backend à valider séparément.
//!
//! Transport :
//! - navigateur (`wasm32`) : `gloo-net` (fetch), chemins relatifs (même origine) ;
//! - natif avec la feature `natif` : `reqwest` (tests d'intégration) ;
//! - natif sans feature (rendu serveur) : non disponible — les données métier sont
//!   chargées côté navigateur, car le jeton de session n'est pas visible du serveur.

use serde::{Deserialize, Serialize};

mod accords_coherence;
mod accords_famille;
mod accords_guichet;
mod accords_reglages;
mod stages;
pub use stages::NoteStageProposeeDto;
mod stages_allocation;
mod stages_attestation;
mod stages_college;
mod stages_incidents;
mod stages_mobilite;
mod stages_offres;
mod stages_pilotage;
mod stages_visites;
mod traductions;
mod transport;

// Services par domaine (méthodes de `ApiClient`).
mod absences_personnels;
mod absences_personnels_hrcd;
mod absences_personnels_rattrapages;
mod acces_traces;
mod accords_renouvellement;
mod accueil_public;
mod afaire;
mod affectations;
mod agenda;
mod agenda_reunion;
mod agenda_sessions;
mod agenda_suite;
mod appel;
mod apprentissage_calendrier;
mod apprentissage_financement;
mod apprentissage_imports;
mod apprentissage_maitre;
mod apprentissage_mineurs;
mod apprentissage_qualite;
mod apprentissage_suivi;
mod assiduite;
mod assiduite_gestes;
mod assiduite_tableau;
mod auth;
mod bourses;
mod cahier;
mod cahier_c10;
mod cahier_c2;
mod cahier_c3;
mod cahier_c4;
mod cahier_c5;
mod cahier_c6;
mod cahier_c7;
mod cahier_c8;
mod cahier_c9;
mod casier;
mod cdi;
mod cdi_lieu;
mod cdi_manuels;
mod cdi_periodiques;
mod cdi_portail;
mod cdi_stock;
mod collegues;
mod communication;
mod communication_s28;
mod communication_suivi;
pub mod competences;
mod competences_c2b;
pub mod competences_c3c;
pub mod competences_c5;
pub mod competences_c8a;
mod competences_classe;
mod competences_suivi;
mod comptabilite;
mod comptabilite_achats;
mod comptabilite_complements;
mod comptabilite_notes_frais;
mod comptabilite_pieces;
mod comptabilite_recurrences;
mod comptabilite_regie;
mod comptabilite_reglementaire;
mod comptabilite_tresorerie;
mod comptes_invitations;
mod comptes_securite;
mod conseils_s23;
mod conservation;
mod courriers;
mod demandes;
mod demandes_copies;
mod discipline_d1;
mod discipline_d10;
mod discipline_d2;
mod discipline_d3;
mod discipline_d4;
pub mod discipline_d5;
mod discipline_d7;
mod plan_classe;
pub use discipline_d7::effacement as discipline_effacement;
mod bilans_cycle;
mod discipline_d8;
mod discipline_d9;
mod discipline_vs;
mod documents_bord;
mod documents_coffre;
mod documents_courrier;
mod documents_identite;
mod documents_lots;
mod documents_pieces;
mod documents_signatures;
mod dossier;
mod dossier_appel;
mod dossier_famille;
mod dossier_moi;
mod dossier_personne;
mod dossier_suivi;
mod droits_moteur;
mod echanges;
mod ecole;
mod ecole_photos;
mod edt;
mod edt_ateliers;
mod edt_heures;
mod edt_publication;
mod edt_s2;
mod edt_t1;
mod edt_t13;
mod edt_t3;
mod edt_t4c;
mod edt_t6;
mod edt_t8;
mod edt_voeux;
mod eleves;
mod eleves_exports;
mod eleves_fusion;
mod eleves_gestion;
mod eleves_identite;
mod eleves_protection;
mod eleves_qualite;
mod espaces;
mod espaces_admin;
mod espaces_cours;
mod evaluations;
mod evaluations_v10;
mod evaluations_v11;
mod evaluations_v14;
mod evaluations_v15;
mod evaluations_v16;
mod evaluations_v3;
mod evaluations_v3f;
mod evaluations_v4;
mod evaluations_v4b;
mod evaluations_v5;
mod evaluations_v6;
mod evaluations_v7;
mod evaluations_v8;
mod evenements_invitations;
mod examens;
mod examens_campagnes;
mod examens_centre;
mod examens_certifs_ceremonie;
mod examens_conformite;
mod examens_gestes;
mod examens_inscriptions;
mod examens_resultats;
mod examens_speciales;
mod fiche_rentree;
mod fils_classe;
mod finances;
mod finances_auto;
mod finances_comptes;
pub mod finances_grilles;
mod frm;
mod ia;
mod imports_sts;
mod imprimes;
mod inclusion;
pub use inclusion::{
    AvisARendreInclusion, BesoinInclusion, DossierInclusion, MesureVersionInclusion,
    SignatureVersionInclusion, VersionInclusion, VersionResumeInclusion,
};
mod echanges_ecrans;
mod echanges_suivi;
pub use echanges_suivi::{lien_export_effectifs, lien_export_registre_eleves};
mod referentiels_globaux;
pub use referentiels_globaux::{AdresseRef, CommuneRef};
pub mod inclusion_confiance;
pub mod inclusion_dispositifs;
pub mod inclusion_pilotage;
pub mod inclusion_reprise;
pub mod inclusion_reunions;
pub mod inclusion_suivi;
mod individu;
mod inscriptions;
mod inscriptions_decisions;
mod inscriptions_pieces;
mod inscriptions_reglages;
mod instances;
mod instances_l28;
mod vie_eleves;
pub use vie_eleves::{
    AbsenceMandat, ChoixVieEleves, DelegueFormation, FormationDelegues, MesProjetsEleves,
    ProjetEleves, SuiviProjets,
};
mod espace_elu;
mod representants;
pub use espace_elu::{
    AccordAsso, AnnuaireElus, AssociationGeree, AssociationPublique, ConservationElections,
    DureeConservation, ElectionAPurger, EluAnnuaire, ExportAssociation, MesAccords, PurgeElection,
    RepresentantAsso,
};
pub use representants::{
    DesignationRep, DestinationRep, EspaceRepresentants, FilRep, MessageRep, PublicationRep,
    ScrutinSeance, VoteSeanceEtat,
};
mod invitations;
mod journee_vs;
mod lsl;
mod materiel;
mod materiel_astreinte;
mod materiel_cles;
mod materiel_conventions;
mod materiel_pertes;
mod materiel_pilotage;
mod materiel_rentree;
mod materiel_resa;
mod materiel_securite;
mod mentions;
mod remise_gestes;
pub use accords_famille::*;
pub use accords_guichet::*;
pub use accords_reglages::*;
mod activation_lettre;
mod messagerie_actions;
mod messagerie_boites;
mod messagerie_complements;
mod messagerie_suite_a;
pub use messagerie_suite_a::*;
mod messagerie_protection;
mod mobile_parc;
mod reglages_domaines;
mod support_aide;
mod surete;
mod surete_registre;
pub use mobile_parc::*;
mod visio;
mod visio_classe;
mod visio_continuite;
mod visio_exploitation;
pub use casier::*;
pub use echanges::*;
pub use espaces::*;
pub use espaces_admin::*;
pub use espaces_cours::*;
pub use visio::{
    AppelEntrantVisio, EntreeVisio, EtatSessionVisio, InvitationEnvoyeeVisio, MessageSalleVisio,
    ParticipantSalleVisio, SalleDuJourVisio,
};
pub use visio_classe::*;
pub use visio_continuite::*;
pub use visio_exploitation::*;
mod caisse_guichet;
mod ntf_avis;
mod ntf_envois;
mod ntf_natures;
mod orientation;
pub use ntf_avis::{AvisRecu, CanalAvis, PourquoiAvis};
pub use ntf_envois::*;
pub use ntf_natures::NatureAvis;
mod obligations;
mod orientation_affelnet;
mod orientation_devenir;
mod orientation_externes;
mod orientation_fiches;
mod orientation_param;
mod orientation_parcoursup;
mod orientation_suite;
mod orientation_suivi;
mod paiements_attestation;
mod paiements_banque;
mod paiements_demandes;
mod paiements_mandats;
mod paiements_pilotage;
mod paiements_plans;
mod paiements_porte_monnaie;
mod paiements_prelevements;
mod paiements_public;
mod paiements_recours;
mod paiements_recouvrement;
mod paiements_reglement;
mod paiements_rtransactions;
mod paiements_surendettement;
mod paiements_virements;
mod parcours;
mod partenariats;
mod personnels_annuaire;
mod personnels_arrivee;
mod personnels_delegations;
mod personnels_invitation;
mod postbac;
mod postbac_bts;
mod postbac_cpge;
mod postbac_crous;
mod prevention;
pub use prevention::{SourceFaitApi, TypeIncidentFaitApi};
mod reglages;
mod structure_l4;
mod structure_lieux;
pub use structure_l4::*;
mod suivi;
mod suivi_cercles;
pub use orientation_suite::*;
pub use suivi_cercles::{AdulteConfianceDto, EntreeAccesSuiviDto};
mod suivi_compl;
mod suivi_social;
pub use orientation::{
    ActiviteOri, CampagneOri, CommentaireCarnetOri, EntreeCarnetOri, EntretienOri, EvenementFilOri,
    FaitPsyOri, LigneNiveauOri, LigneSuiviOri, MonActiviteOri, ParticipantOri, PlanNiveauOri,
    RencontreOri, SaisieActiviteOri, TypeActiviteOri,
};
pub use orientation_affelnet::{
    BilanImportOri, CampagneAffOri, CorrespondanceAffOri, CorrespondancesAffOri, DestinationAffOri,
    FormationOri, LigneSaisieOri, NonInscritOri, PreparationAffOri, RejetImportOri, ResultatAffOri,
    VoeuAffOri,
};
pub use orientation_devenir::{
    AncienConsentantOri, DeductionDevenirOri, DevenirOri, IndicateurDevenirOri,
};
pub use orientation_externes::{
    EnvoiQuestionnaireOri, IntervenantOri, InvitationIntervenantOri, LienExterneOri,
};
pub use orientation_param::{
    ChampFicheOri, DateCalendrierOri, LigneAdmissionOri, ModeCampagneOri, ParametresOri,
};
pub use orientation_parcoursup::{
    AvancementFichesOri, AvisOri, AvisSuggereOri, DelegationFicheOri, DemandeCorrectionOri,
    FicheOri, FigeageOri, LectureFicheOri, LigneFicheOri, LotAvisOri, SourceFicheOri,
    ValeurAvisOri, ValeurFicheOri, VoeuPsupOri,
};
pub use orientation_suivi::{ActionSuiviOri, ReorientationOri, SuiviOri};
pub use personnels_invitation::SaisieAcceptation;
pub use suivi_compl::*;
pub use suivi_social::*;
mod absences_boursiers;
mod alertes_suivi;
mod annee_jalons;
mod anniversaires;
mod batiment;
pub use batiment::FichierBatiment;
mod annuaire_tel;
mod appel_hors_ligne;
mod association_sportive;
mod automatismes;
mod dispenses_presence;
mod dossier_annuel;
pub mod internat;
pub mod internat_exercices;
pub mod internat_famille;
pub mod internat_groupes;
mod internat_hebergement;
mod internat_organisation;
pub mod internat_personnes;
mod internat_pilotage;
pub mod internat_rentree;
pub mod internat_saisie;
mod internat_securite;
mod internat_sorties;
pub mod internat_temps;
mod internat_vie;
mod internat_vigilances;
pub mod menus_cantine;
mod mise_en_service;
mod mot_classe;
mod paie_complements;
mod paie_contrats;
mod paie_dossier;
mod paie_dsn;
mod paie_rh;
mod paie_rh12;
mod paie_rh12c;
mod paie_rh13;
mod paie_rh16;
mod paie_rh22;
mod paie_rh6;
mod paie_rh_compteurs;
mod paie_rh_statut;
mod paie_rh_suite;
mod paie_rh_suivi;
mod paie_rh_temps;
mod paie_virements;
mod periscolaire;
mod periscolaire_regles;
mod periscolaire_services;
mod personnels_depart;
mod personnels_equipes;
mod personnels_installation;
mod personnels_missions;
mod personnels_moi;
mod personnels_prevision;
mod personnels_repartition;
mod personnels_revue;
mod personnels_services;
mod personnels_suivi;
mod personnels_temporaires;
mod personnels_types_mission;
pub mod pilotage;
pub use pilotage::{FicheIndicateurApi, VersionFicheApi};
mod planning_service;
mod portail;
mod publications;
mod publications_an6;
mod publications_an8;
mod publications_attentes;
mod publications_jour;
mod publications_medias;
mod referentiel;
mod referentiel_admin;
mod registre_statistiques;
mod regles;
mod remplacements_surveillants;
mod repartition;
pub mod repas_exploitation;
pub mod repas_famille;
pub mod repas_gestion;
pub mod restauration;
mod retards;
mod rgpd_conformite;
mod rgpd_droits;
mod rgpd_effacement;
mod rgpd_extrait;
mod rgpd_violations;
mod roles;
mod sante;
mod sante_acces;
mod sante_accidents;
mod sante_conservation;
mod sante_consignes;
mod sante_crises;
mod sante_fiche;
mod sante_inaptitudes;
mod sante_messagerie;
mod sante_module;
mod sante_mouvements;
mod sante_pai;
mod sante_registre;
mod sante_remise;
mod sante_trousses;
mod securite;
mod simulateur;
mod specialites;
mod structure_calendrier;
mod structure_cours;
pub use structure_cours::NouveauCours;
mod structure_demandes;
mod structure_enseignements;
pub use structure_demandes::{
    CorrectionGroupeResultat, CorrectionGroupeSaisie, MembreCoursDto, MembreCoursSaisie,
};
mod structure_groupes;
mod structure_offre;
mod structure_periodes;
mod structure_previsions;
pub use structure_previsions::FichierPdf as PresentationStructure;
mod transversaux;
mod vie_scolaire;
mod voyages;
mod voyages_achats;
mod voyages_argent;
mod voyages_cuisine;
mod voyages_engagement;
mod voyages_equipe;
mod voyages_fil;
mod voyages_reprise;
pub use voyages_fil::{FilDto, FilFamilleDto, NouvellePublication, PhotoFilDto, PublicationFilDto};
pub use voyages_reprise::{
    ControleRepriseDto, EcartRepriseDto, LigneBasculeDto, ParticipantRepriseDto, RapportSejoursDto,
};
mod reprise_fichiers;
mod reprise_suivi;
pub mod sso;
mod voyages_documents;
mod voyages_familles;
mod voyages_guichet;
mod voyages_l22b;
mod voyages_series;
mod voyages_urgence;
pub use voyages_achats::{ImageSignatureDto, ImagesSignatureDto, ReglageSortiesDto};
pub use voyages_argent::{
    AcompteVoyage, AideVoyage, AvoirVoyage, AvoirsAjoutes, BordereauVoyage, ContournementVoyage,
    DecisionAideVoyage, DemandeArgentVoyage, EtatArgentVoyage, ExportArgentVoyage, FraisReelVoyage,
    LigneBordereauVoyage, LignePaiementVoyage, RemiseBordereauVoyage, ReportVoyage,
    VersementVoyage,
};
pub use voyages_cuisine::{
    AnnulationDto, ApercuRepasDto, AvisRepasDto, CommandeRepasDto, ExterneRepasDto, LigneRepasDto,
    PanierDto, RepasDto, SansPanierDto,
};
pub use voyages_documents::{DocumentAdulteDto, ReunionDto};
pub use voyages_equipe::{
    CarteAssistanceDto, CelluleSuiviDto, LigneSuiviSignaturesDto, MessageTransporteurDto,
    PieceJointeDto, PiecesJointesDto, RecapCommunesDto, SuiviRelanceDto, SuiviSignaturesDto,
    TransmissionDto,
};
pub use voyages_l22b::{
    AccompagnateurFijaisDto, BilanPieceDto, BilanPiecesDto, CandidatFournisseurDto,
    CommandePrestataireDto, DelaiDirecteurDto, DerogationFijaisDto, DossierPrefectureDto,
    EncadrementDto, EtatCivilFijaisSaisie, EvaluationIenDto, FijaisDto, IenLigneDto,
    LienFournisseurDto, LigneDsdenDto, LignePrefectureDto, ListeDsdenDto, OppositionDto,
    PieceVueDto, PiecesVuesDto, PremierDegreDto, ReglageFijaisDto, ReglagePremierDegreDto,
    TiersDto, TransmissionDsdenDto, TransmissionPrefectureDto,
};
pub use voyages_urgence::{ContactsEleveDto, ContactsSortieDto, JoignableDto};

pub use absences_boursiers::{JoursInjustifiesBourse, ADRESSE_EXPORT_BOURSES_CSV};
pub use absences_personnels::ActionDecision;
pub use absences_personnels_hrcd::SuiteRemontee;
pub use alertes_suivi::{
    adresse_export_signalement, AlerteSuivi, BilanRecalculAlertes, ISSUES_ALERTE_SUIVI,
};
pub use appel_hors_ligne::{ConflitHorsLigne, OperationRevoquee, RefusRepetes};
pub use assiduite::FiltreEpisodesApi;
pub use assiduite_gestes::{
    ArretDuMois, DemandeAbsence, RelanceEpisode, TraceExport, LIEUX_LOCALISATION, REFUS_DEMANDE,
};
pub use cahier::depot_fichier;
pub use collegues::{
    CollegueAnnuaire, ConversationCollegue, DetailCollegue, MembreCollegue, MessageCollegue,
    PieceCollegue, ReglageCollegues,
};
pub use communication::{
    base64_encoder, encoder_requete, Annonce, DetailFil, EleveTrouve, EnfantFamille, FilBoite,
    FilMessages, LibelleEleve, MessageFil, ModeleMessage, PieceMessage,
};
pub use communication_suivi::{FilNonTraite, LienAVerifier, NotificationRecue, ReglagePlageCalme};
pub use comptes_securite::{EtatCodesSecours, PasskeysRetirees};
pub use courriers::{
    ApercuCourrier, ApercuSerie, CasSerie, CertificatEmis, ChampCourrier, CibleCourrier,
    CourrierPrepare, DemandeCourrier, DepotSerie, DestinataireCourrier, EcarteSerie, FichierSerie,
    LigneSerie, LotSerie, ModeleCourrier, ProduitSerie, ReglageCourrier, SelectionSerie,
    TableCourrier,
};
pub use dispenses_presence::{
    CibleDispensePresence, DemandeDispensePresence, DispensePresence, ADRESSE_DISPENSES,
};
pub use documents_coffre::{lien_export_coffre, lien_fichier_coffre};
pub use documents_lots::{lien_document_acces, lien_impression_envoi};
pub use documents_pieces::lien_fichier_piece;
pub use documents_signatures::{
    lien_document_a_signer, lien_papier_signataire, lien_piece_circuit,
};
pub use dossier::ResultatLien;
pub use dossier_annuel::{
    DossierAnnuel, EvenementDossier, TransmissionSignalement, OUTILS_TRANSMISSION,
    TYPES_EVENEMENT_DOSSIER,
};
pub use droits_moteur::DroitEffectif;
pub use ecole::{lien_cahier_journal_pdf, lien_livret_ecole_pdf, lien_livret_famille_pdf};
pub use ecole_photos::lien_photo_classe;
pub use edt_publication::bloquants_de;
pub use edt_s2::RapportImportEdtApi;
pub use edt_s2::{
    chemin_semaine, conflits_de, AbsenceRhApi, CibleSemaine, DeclarationAbsenceRh, SalleApi,
};
pub use edt_t13::{
    AbonnementApi, AbonnementCreeApi, ConflitDemandeApi, DemandeApi, DepotDemandeApi,
    ResultatDemandeApi,
};
pub use eleves::{adresse_photo_eleve, EleveCree, FiltreListeEleves, NouvelEleve};
pub use eleves_exports::chemin_export;
pub use eleves_gestion::{AffectationDuJour, CompositionRecue, GrilleRepasEleve, JoursGrille};
pub use eleves_identite::{NouvellePieceEleve, PieceEleve};
pub use eleves_protection::adresse_contenu_photo;
pub use eleves_qualite::chemin_propositions;
pub use ent_types::assiduite as assiduite_types;
pub use ent_types::eleve_protection::ConsultationDto;
pub use ent_types::eleve_synthese as eleve_synthese_types;
pub use ent_types::identifiants::IdentifiantDto;
pub use ent_types::identite::IdentiteVersionDto;
pub use ent_types::sante::{
    AeshDto, AffecterAeshBody, AmenagementDto, AmenagementsEleveDto, CatalogueSanteDto,
    CloturePassageBody, ContraintePublieeDto, ContraintesEleveDto, DefinirAmenagementBody,
    DispositifARevoirDto, DispositifDto, DossierAccompagnementDto, EnregistrerPaiBody,
    EnregistrerProtocoleBody, EntreeCatalogueDto, FicheUrgenceDto, NouveauPassageBody,
    OuvrirDispositifBody, PaiARevoirDto, PaiBaseDto, PaiCompletDto, PassageSanteDto,
    PersonneUrgenceDto, PlanifierReunionBody, ProtocoleSanteDto, PublierContrainteBody,
    ReunionEquipeDto, ReviserDispositifBody, SignaturePaiDto, SignerPaiBody,
};
pub use evaluations_v4::MatiereCatalogue;
pub use examens_campagnes::{CampagneDto, EleveViseDto, MaDemandeExamenDto, MesureServieDto};
pub use examens_centre::{
    ChaineEpreuveDto, IndicateursExamensDto, LigneTableauBordDto, OuvertureEnveloppesDto, PurgeDto,
    ReceptionSujetsDto, RemiseCopiesDto, ReussiteExamenDto, SessionExamenDto, SuiviCentreDto,
    TableauBordExamensDto,
};
pub use examens_certifs_ceremonie::{
    CeremonieDto, CertificationRefDto, InvitationParLienDto, LienCeremonieDto, LigneListeDto,
    ListeImprimableDto, MonInvitationDto, MonPassageDto, NouveauPassageDto, NouvelleCeremonieDto,
    PassageDto,
};
pub use examens_conformite::{
    CandidatExterne, LectureAmenagement, LigneRegistreExamens, RapportPurge,
    RubriqueDonneesExamens, SurveillantCentre,
};
pub use examens_gestes::{
    AccesSujet, ComptageCopies, CopieExamen, CoursADeplacer, DecisionAmenagement, IncidentExamen,
    LotImpression, MesCopiesEpreuve, MesureDecision, MesureLue, MesuresCandidat, NouvelleDecision,
    OuvertureSujet, PaireASeparer, ReponsesCeremonie, SeanceTouchee, SujetBanque, SujetExamen,
    SujetPublie,
};
pub use examens_inscriptions::{
    AnomalieInscription, ConfirmationNonSignee, CorrectionInscription, InscriptionExamen,
    MonInscription, NouvelleInscription, OptionInscription, SignatureConfirmation,
};
pub use examens_resultats::{
    BilanLotDto, DiplomeDto, LigneResultatDto, LotResultatsDto, MonResultatDto, RejetDto,
    ResultatOfficielDto,
};
pub use examens_speciales::{
    ChefOeuvreDto, CritereDto, CritereGrilleDto, DemandePlanningDto, FraudeDetailDto, FraudeDto,
    HabilitationDto, JuryDto, MonPassageOralDto, NoteOralDto, NouveauPassageOralDto,
    NouvelleFraudeDto, NouvelleNoteOralDto, NouvelleSituationDto, PassageOralDto,
    PropositionPlanningDto, SignatureFraudeDto, SituationDto, SujetOralDto,
};
pub use fils_classe::{
    ClasseOuvrableFil, DetailFilClasse, FilClasse, MessageFilClasse, ParticipantFilClasse,
};
pub use imprimes::Imprime;
pub use messagerie_actions::{AbsentDuFil, CarteAction, ContexteFil};
pub use messagerie_actions::{
    ApercuDestinataires, ApercuLotMessages, BilanRedistribution, Brouillon, ConversationApercu,
    DestinataireApercu, FilARedistribuer, FluxMessages, LotElimination, MatriceMessagerie,
    MotASigner, MotCarnet, SignalVigilance, SignalementOuvert, SignalementPose,
};
pub use messagerie_complements::{
    AnalyseFilVue, BilanDestructionVue, BoiteDiscrete, CarteDocumentVue, Charte, FilOuvertDiscret,
    ResumeBoiteVue,
};
pub use messagerie_protection::{
    CharteSupervision, ComportementOuvert, DemandeReexamen, EntreeJournalSensible, FilSupervise,
    GelActif, MaRestriction, MessageSupervise, PersonneDuFil, RestrictionActive,
    SupervisionOuverte,
};
pub use mot_classe::{BilanMotDeClasse, MotDeClasseBody};
pub use paie_dsn::lien_fichier_dsn;
pub use paie_rh16::{
    lien_archive_du_salarie, lien_archive_mes_bulletins, lien_certificat_travail,
    lien_pdf_mon_bulletin, lien_recu_solde,
};
pub use paie_rh_suivi::lien_fichier_duerp;
pub use parcours::{
    BilanParcours, CertificatParcours, LigneParcours, LigneSaisie, ListeParcours, Parcours,
    SignataireParcours,
};
pub use personnels_arrivee::{lire_correspondances, ResultatCreationAgent};
pub use publications::lien_preuve_diffusion;
pub use publications_attentes::{
    lien_export_attentes, AttenteDto, ChoixAttentesDto, ChoixDto, ClasseAttenteDto,
    CouponAttenteDto, CouponDto, LigneAttenteDto, MonAttenteDto, SuiviAttentesDto,
};
pub use publications_jour::{
    adresse_affiche_publication, ApparitionDto, AuteurBudgetDto, CiblePersonnelsDto,
    InformationsDuJourDto, NiveauBudgetDto, TableauBudgetDto,
};
pub use publications_medias::{
    adresse_image_publication, lien_courriers_publication, ImagePublicationDto,
    SignalementImageDto, TraductionDto,
};
pub use registre_statistiques::{
    adresse_export_employeur, adresse_registre_csv, LigneRegistreAppel, StatClasseAssiduite,
    StatJourAssiduite, StatNiveauAssiduite, StatistiquesAssiduite,
};
pub use retards::{EleveRetardsRepetes, LotRetards, RetardVue, MOTIFS_RETARD};
pub use roles::{
    ActionCatalogue, CatalogueRoles, ConfirmationRecuperation, DroitApi, PersonnelApi,
    PorteeCatalogue, RoleApi, SaisieRole,
};
pub use sante_acces::{AccesMajeur, AccesSante, CompteLie};
pub use sante_accidents::{AccidentEleve, SaisieAccidentEleve};
pub use sante_conservation::{
    AccordsLiaison, DemandeLiaison, Destruction, DonneesEchues, DossierLiaison,
    DureeConservation as DureeConservationSante, GelDossier, LiaisonConsigne, LiaisonFaite,
    LiaisonInaptitude, LiaisonPai, LiaisonVaccination, LigneADetruire, LigneEchue,
    ResultatDestruction, TitulaireAccord,
};
pub use sante_consignes::{
    ConsigneSante, ConsignesDuJour, ConsignesEleveSante, EntreeConsigne, LigneConsignesDuJour,
    SaisieConsigne, TrousseConsigne,
};
pub use sante_crises::{
    AdmissionVaccin, CasCrise, ContactArs, ContactsArs, CriseSanitaire, DecompteCrise,
    EcheanceVaccin, EleveARisque, Eviction, EvictionSaisie, StatutVaccin,
};
pub use sante_fiche::{FicheUrgenceSante, NumeroUrgence};
pub use sante_inaptitudes::{InaptitudeEps, ResultatInaptitudeEps, SaisieInaptitude};
pub use sante_messagerie::{
    AvertissementInfirmerie, EtatBoiteInfirmerie, PersonneBoiteInfirmerie, VerificationTexte,
};
pub use sante_module::{
    AttestationSante, DossierAvisDpoSante, DroitSanteParRole, EtatModuleSante, LigneJournalSante,
    MembreCercleSante,
};
pub use sante_mouvements::{
    EleveSignale, EnvoiSuivi, EtatInfirmerie, FileInfirmerie, MouvementSante, VueVieScolaireSante,
};
pub use sante_pai::{
    ConsignePai, ConsigneSaisie, LignePai, LigneReleve, LigneRentree, OppositionPai,
    OppositionSaisie, PaiAChef, PaiDetail, ReconductionPai, ResultatSerieChef, SerieChef,
    SignaturePaiV2, SignatureSaisie, VersionPai, VersionSaisie,
};
pub use sante_registre::{
    DeclarationInfirmerie, EtatFermetures, FermetureInfirmerie, InfoFamille, LigneRegistre,
};
pub use sante_remise::{
    AppelFamilleVu, FamilleRemise, Joignable, PersonneInterditeSante, RemiseEleveVue, RemiseSaisie,
};
pub use sante_trousses::{
    InventaireTrousse, ProtocoleSoins, TrousseSaisie, TrousseUrgence, VersionProtocoleSoins,
};
pub use securite::EtatSession;
pub use securite::{
    AppareilSession, ChallengeEnrolement, MoiSecurite, PasskeyCompte, PolitiqueSecurite,
    ENROLEMENT_REQUIS,
};
pub use vie_scolaire::DecisionApi;

// ---------------------------------------------------------------------------
// Types (contrat JSON d'ent-api)
// ---------------------------------------------------------------------------

// Types partagés avec ent-api : crate `ent-types` (lot 1). Les noms historiques
// du prototype sont conservés comme alias.
pub use accueil_public::{
    adresse_export_portes_ouvertes, adresse_planning_portes_ouvertes, ClientAccueilPublic,
};
pub use affectations::{AAffecterApi, LotAffectationApi, LotAffectationBody};
pub use apprentissage_calendrier::{CalendrierAlternanceApi, JourAlternanceApi};
pub use apprentissage_financement::{
    AFacturerApi, BaremeNpecApi, CertificatRealisationApi, DossierFinancementApi, EcheanceCfaApi,
    FacturationGroupeeApi, FactureCfaApi, LigneRecapApi, MaintienCfaApi, RecapEmployeurApi,
    ReclamationCfaApi, ReglageEmployeurApi, ReglageFinancementApi, RetenueApi, SansEmployeurApi,
    SuiviEmployeurApi,
};
pub use apprentissage_imports::{EcartImportApi, LigneImportApi, LigneImportEnvoi};
pub use apprentissage_maitre::{
    AccueilMaitreApi, EntretienMaitreApi, InfoEmployeurApi, LigneLivretMaitreApi, LigneSemaineApi,
    SaisieLivretMaitre, SemaineMaitreApi, VisiteMaitreApi,
};
pub use apprentissage_mineurs::{
    AptitudeJeune, AtelierReglementeApi, CibleAtelierApi, ConformiteAtelier, InscritAtelierApi,
    PersonneInterneApi,
};
pub use apprentissage_qualite::{
    lien_campagne_entreprises, lien_remerciement_taxe, BilanTaxeApi, ConvocationInstanceApi,
    HabilitationTaxeApi, ParticipantPerfectionnementApi, ReunionPerfectionnementApi,
    VersementTaxeApi,
};
pub use apprentissage_suivi::{
    AccompagnementApi, AlerteApprentissage, AnneeOptionApi, CalendrierOptionApi,
    ContactEmployeurApi, ContratASignerApi, ContratSuiviApi, DerogationTravaux, DesignationMaitre,
    EchangeCfa, EcheanceDerogation, EmployeurApprentissageApi, EssaiApprentissage, ExportCfa,
    GroupeOptionApi, IndicateurPublieApi, IndicateursCalcules, LienOuvert, MaitreApprentissageApi,
    NouveauContratApi, OptionsAlternanceApi, ReferentApprentissage, SignatureTitulaireApi,
    StatutEffectif, TauxCentreApi,
};
pub use bourses::{
    lien_piece_bourse, AideFamille, AidesFamille, AttributionAide, BilanRelances, CampagneBourse,
    CompteCandidat, ConsultationCommission, DeliberationFonds, DemandeFonds,
    DemandeFondsCommission, DemandeFondsFamille, DispositifAide, DossierBourse,
    DossierBourseFamille, DossierIncomplet, EcheanceBourse, EcheanceBourseFamille, EchelonPilotage,
    FondsBourse, FondsCommission, LigneBaremeBourse, MembreCommission, PieceBourse,
    PilotageBourses, PrimeBourse, PrimeFamille, QuotientBourse, RecoursBourse,
    ReglageMontantsBourse, StageAideDto,
};
pub use discipline_d2::quotidien as discipline_quotidien;
pub use discipline_d2::TypePunitionSaisie;
pub use echanges_ecrans::{
    lien_export_apple, lien_export_onde, lien_export_oneroster, lien_export_parcoursup,
    lien_export_periode, lien_export_sds,
};
pub use ent_types::acces_traces as acces_traces_types;
pub use ent_types::accueil_public as types_accueil_public;
pub use ent_types::appel::{AppelDto as AppelApi, AppelLigneDto as LigneAppelApi};
pub use ent_types::auth::{
    AuthSessionDto as Session, LoginResponseDto, MeDto as Moi, PasskeyChallengeDto,
};
pub use ent_types::cahier as cahier_types;
pub use ent_types::cahier_c10 as cahier_c10_types;
pub use ent_types::cahier_c2 as cahier_c2_types;
pub use ent_types::cahier_c3 as cahier_c3_types;
pub use ent_types::cahier_c4 as cahier_c4_types;
pub use ent_types::cahier_c5 as cahier_c5_types;
pub use ent_types::cahier_c6 as cahier_c6_types;
pub use ent_types::cahier_c7 as cahier_c7_types;
pub use ent_types::cahier_c8 as cahier_c8_types;
pub use ent_types::cahier_c9 as cahier_c9_types;
pub use ent_types::conservation as conservation_types;
pub use ent_types::departs_transmission::{
    DocumentTransmissibleDto, TransmissionBody, TransmissionDto as TransmissionDepartDto,
};
pub use ent_types::discipline_d1 as discipline_types;
pub use ent_types::dossier::{
    ActionFicheDto, AdresseParqueeDto, AdresseProtegeeDto, AjoutResponsableBody,
    AlertesProtectionDto, ConfirmationGuichetDto, ContactBody, ContactUrgenceDto,
    EntreeChronologieDto, FicheEleveDto, InterdictionBody, InterdictionDto, LienBody,
    LienEnAttenteDto, LienEnAttenteEleveDto, MasquageDto, MonLienEnAttenteDto, PayeurPartDto,
    PayeursBody, PersonneBody, PersonneDto, ProtectionADeclarerDto, ProtectionFicheDto,
    ReglageResponsableInterditBody, ReglageResponsableInterditDto, ReponseLienBody, ResponsableDto,
    ResumeSectionsDto, SectionsDto,
};
pub use ent_types::dossier_deces::{DecesPersonneBody, DecesPersonneDto};
pub use ent_types::dossier_droits_parents::{
    MaRubriqueDto, MonParentDto, ReglageRubrique, ReglerMonParentBody, ReglerRubriquesBody,
    RubriqueLienDto, RubriquesLienDto,
};
pub use ent_types::echanges_ecrans as types_echanges;
pub use ent_types::ecole::{
    AppelEcoleDto as AppelEcoleApi, AppelFamilleDto as AppelFamilleApi,
    ClasseNiveauDto as ClasseNiveauApi, ConventionCommuneDto as ConventionCommuneApi,
    DepartEcoleDto as DepartEcoleApi, EcoleProfilDto as EcoleProfilApi,
    EcoleProfilSaisiDto as EcoleProfilSaisiApi, EntreeCahierJournalDto as EntreeCahierJournalApi,
    EntreeCahierJournalSaisieDto as EntreeCahierJournalSaisieApi, ExportOndeDto as ExportOndeApi,
    JoursEcoleDto as JoursEcoleApi, LigneAppelEcoleDto as LigneAppelEcoleApi,
    LigneAppelEcoleSaisieDto as LigneAppelEcoleSaisieApi, ListeCommuneDto as ListeCommuneApi,
    LivretFamilleDto as LivretFamilleApi, LivretPeriodeDto as LivretPeriodeApi,
    MembreEquipeClasseDto as MembreEquipeClasseApi, MembreEquipeSaisiDto as MembreEquipeSaisiApi,
    NiveauEleveDto as NiveauEleveApi, PageCahierJournalDto as PageCahierJournalApi,
    PositionLivretDto as PositionLivretApi, TableauEcolesDto as TableauEcolesApi,
};
pub use ent_types::edt::EdtCreneauDto as Creneau;
pub use ent_types::evenements_invitations as types_evenements_invitations;
/// Types des finances (S2-9), partagés avec `ent-api`.
pub use ent_types::finances as types_finances;
pub use ent_types::finances_auto as types_finances_auto;
/// Types des comptes payeurs (socle 24, F1 et F2), partagés avec `ent-api`.
pub use ent_types::finances_comptes as finances_comptes_types;
pub use ent_types::ia as ia_types;
/// Types des inscriptions (S2-3), partagés avec `ent-api`.
pub use ent_types::inscriptions as types_inscriptions;
pub use ent_types::inscriptions_avis_externe::{
    AvisExterneDto, AvisExternePublicDto, DemandeAvisExterneBody, JetonAvisExterneBody,
    ReponseAvisExterneBody,
};
pub use ent_types::inscriptions_contacts::{
    CampagnePubliqueDto, ContactInscriptionBody, ContactInscriptionDto, DemandeInformationBody,
    ETAPES_CONTACT, ORIGINES_CONTACT,
};
pub use ent_types::inscriptions_contrat::{
    ContratDto, PropositionContratBody, SignatureContratBody,
};
pub use ent_types::inscriptions_decisions as types_inscriptions_decisions;
pub use ent_types::inscriptions_effectifs::{EffectifsDemande, EffectifsDto, LigneEffectifs};
pub use ent_types::inscriptions_frais::{FraisInscriptionBody, FraisInscriptionDto};
pub use ent_types::inscriptions_import::{
    ImportAffectesBody, ImportAffectesDto, LigneImportAffectesDto, COLONNES_AFFECTES,
};
pub use ent_types::inscriptions_justification::{JustificationDto, SectionJustification};
pub use ent_types::inscriptions_pieces as types_inscriptions_pieces;
pub use ent_types::inscriptions_recours::{RecoursBody, RecoursDto, ReponseRecoursBody};
pub use ent_types::inscriptions_tests::{CandidatTestDto, SessionTestBody, SessionTestDto};
pub use ent_types::invitations as types_invitations;
pub use ent_types::partenariats as types_partenariats;
pub use ent_types::plan_classe as plan_classe_types;
pub use ent_types::portail as types_portail;
pub use ent_types::referentiel::{
    ClasseDetailDto as ClasseDetailApi, ClasseDto as ClasseApi, EleveClasseDto as EleveClasseApi,
    EnseignementDto as EnseignementApi, RapportAmorcageDto as RapportAmorcageApi,
    ServiceDto as ServiceApi,
};
pub use ent_types::rgpd_conformite as rgpd_conformite_types;
pub use ent_types::rgpd_droits as rgpd_droits_types;
pub use ent_types::rgpd_effacement as rgpd_effacement_types;
pub use ent_types::rgpd_extrait as rgpd_extrait_types;
pub use ent_types::rgpd_violations as rgpd_violations_types;
pub use ent_types::sortie_acces as sortie_acces_types;
pub use ent_types::vie_scolaire::{
    AbsenceDto as Absence, AbsenceMotifDto as MotifAbsence, EleveFicheDto as FicheEleve,
    EnfantFamilleDto as Enfant, FamilleResumeDto as ResumeFamille, RetardDto as Retard,
    SignalAbsenceDto as SignalAbsence,
};
pub use ent_types::vie_scolaire::{
    AbsentDuJourDto as AbsentDuJour, DeclarationAbsenceDto as DeclarationAbsence,
    DeclarationDuJourDto as DeclarationDuJour, DeclarerAbsenceBody as DeclarerAbsence,
    IncoherenceAppelDto as IncoherenceAppel, RetardDuJourDto as RetardDuJour,
    SeanceSansAppelDto as SeanceSansAppel, TableauJourDto as TableauJour,
    VerificationAppelsDto as VerificationAppels,
};
pub use evenements_invitations::adresse_export_invites;
pub use finances_comptes::{
    SaisieDemandeRepartition, SaisieDesignation, SaisieOrganisme, SaisiePart, SaisiePayeurMajeur,
    SaisiePiece, SaisiePriseEnCharge,
};
pub use inscriptions::ClientPreinscription;
pub use instances::{
    libelle_etat_scrutin, libelle_fondement, libelle_qualite, AnneeCouranteApi, CandidatApi,
    CollegeInstance, CompositionApi, DelegationsApi, DelegueApi, EtatCollege, InstanceApi,
    LigneCampagne, LigneComposition, LigneTableauInstanceApi, MandatApi, MonScrutinApi,
    PersonneChoixApi, PvScrutinApi, RegleInstance, ResultatApi, SaisieApi, ScrutinApi,
    ScrutinDetailApi, SiegeInstance, TypeInstance,
};
pub use instances_l28::{
    ActeApplique, ActesAppliques, Bulletin, Canal, CandidatListe, DelaiActe, Deliberation,
    DeliberationCandidate, Depouillement, Electeur, ElectionCa, ElectionDetail, Elu,
    EngagementPropose, EspaceClasse, EtapeElection, EvenementScrutin, LienSeance, ListeElection,
    MaterielVote, MembreSeance, MessageClasse, MessageListe, MonElection, PieceSeance, PointSeance,
    ProcesVerbal, Reclamation, Recours, Referent, Referents, ReglageInstances, Seance,
    SeanceDetail, Surveillance, VoteSeance,
};
pub use invitations::adresse_export_invitation;
pub use partenariats::adresse_export_partenariat;
pub use periscolaire_services::adresse_export_autorite;
pub use postbac::{
    AnneeCrousApi, BeneficeBts, CandidatBts, CandidatProposeBts, CfaPartenaire, Choix, ClasseBts,
    Colle, Colloscope, ConventionCpge, DemandeJustificatifApi, DemandeSuivieApi,
    DetailReferentielBts, EffectifStatut, EpreuveBts, EtudiantNonInscrit, HabilitationBts,
    HeuresColleur, LigneCrousApi, ListeCrousApi, MembreTrinome, ModeApercuBts, NoteColle,
    OffreRotation, PeriodeStatutApi, PropositionRepriseApi, PublicationBts, ReferencesPostbac,
    ReferentielBts, SousPublic, Trinome, UnitePostbac,
};
pub use postbac_bts::{
    AttestationBts, CreditBts, ExigenceStageBts, ModeBts, MonBts, MonCcfBts, MonCreditBts,
    MonModeBts, MonStageBts, PonderationBts, PonderationLigneBts, SessionPrepareeBts,
    StageControleBts, SynchroCcfBts, TableauBts,
};
pub use postbac_cpge::{
    adresse_attestation_cpge, adresse_liste_universite, adresse_mon_planning_colleur,
    adresse_mon_planning_cpge, adresse_planning_colloscope, ApercuMasseApi, AttestationCpgeApi,
    ConcoursApi, EvaluationLiableApi, LigneMasseApi, LigneUniversiteApi, ListeUniversiteApi,
    MaColleApi, MatiereCollesApi, MonColloscopeApi, SaisieMasse, TransmissionApi,
};
pub use postbac_crous::{
    lien_justificatif_crous, BoursierSuiviApi, MaDemandeBourseApi, MonDossierBourseApi,
    MonInformationBourseApi, PersonneBourseApi, ReglageBourseApi, ResumeListeCrousApi,
};
pub use reglages_domaines::{ParametreSuiviDto, ReglagesVisioDto};
pub use suivi::{
    AAppliquerDto, AccesMajeurDto, AdulteProposableDto, BudgetFondsDto, CommunicationRecueDto,
    DestructionDto, DetailDemandeDto, DetailPreoccupationDto, DossierDetailDto,
    DossierProtectionDto, DureeConservationDto, EcheanceDto, EntretienDto, LigneDemandeDto,
    LignePreoccupationDto, MaDemandeDto, MembreCercleDto, MonAideDto, NiveauSuiviDto, RdvAgendaDto,
    RdvEleveDto, ReponseDemandeDto, RetourIpDto, RetourSaisieDto, SituationVeilleDto,
    StatutPreoccupationDto, SuitesIpDto, SuiviPsyDto, TransmissionIpDto, VersionIpDto,
};
pub use surete::{RegleSortieNiveau, RegleSortieRegime};

/// Issue d'une connexion par mot de passe.
#[derive(Clone, Debug, PartialEq)]
pub enum Connexion {
    Ouverte(Session),
    /// Le compte a une passkey : second facteur exigé (défi WebAuthn à signer).
    PasskeyRequise(Box<PasskeyChallengeDto>),
}

/// État d'une ligne tel que l'API le connaît (`present|absent|retard`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EtatApi {
    Present,
    Absent,
    Retard,
}

impl EtatApi {
    pub fn as_str(self) -> &'static str {
        match self {
            EtatApi::Present => "present",
            EtatApi::Absent => "absent",
            EtatApi::Retard => "retard",
        }
    }
}

static DERNIERE_ACTIVITE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Instant (secondes Unix) du dernier échange avec le serveur où la session a été
/// reconnue (toute réponse autre que 401/5xx : le serveur a alors compté une activité).
/// 0 si aucun. Sert à l'alerte avant expiration (inactivité de 2 h, D-011).
pub fn derniere_activite() -> i64 {
    DERNIERE_ACTIVITE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Enregistre une activité (ici, ou signalée par un autre onglet) ; ne recule jamais.
pub fn noter_activite(instant: i64) {
    DERNIERE_ACTIVITE.fetch_max(instant, std::sync::atomic::Ordering::Relaxed);
}

/// Préfixe du relais de session web (`ent-web-session`) : cookie → Bearer côté serveur.
pub const PREFIXE_RELAIS: &str = "/web/api";

/// Ce que l'API sait enregistrer. L'écran s'adapte à ces capacités au lieu de
/// promettre un enregistrement qui n'existe pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacites {
    /// État « dispensé » sur une ligne d'appel.
    pub dispense: bool,
    /// Commentaire libre par ligne.
    pub commentaire: bool,
}

/// Capacités de l'`ent-api` actuel : ni « dispensé » ni commentaire
/// (`ent_appel_ligne.etat IN ('present','absent','retard')`, pas de colonne commentaire).
pub const CAPACITES_API_ACTUELLE: Capacites = Capacites {
    dispense: false,
    commentaire: false,
};

// ---------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    #[error("session expirée ou absente")]
    NonConnecte,
    #[error("accès refusé : {0}")]
    Interdit(String),
    #[error("introuvable : {0}")]
    Introuvable(String),
    #[error("requête refusée : {0}")]
    Invalide(String),
    #[error("conflit : {0}")]
    Conflit(String),
    #[error("trop de tentatives, réessayez plus tard")]
    TropDeRequetes,
    #[error("erreur serveur ({0}) : {1}")]
    Serveur(u16, String),
    #[error("serveur injoignable : {0}")]
    Reseau(String),
    #[error("réponse illisible : {0}")]
    Decodage(String),
    #[error("appel réseau indisponible dans ce contexte")]
    Indisponible,
}

/// Longueur maximale (en caractères) d'un message serveur repris à l'écran.
const LONGUEUR_MAX_MESSAGE: usize = 160;

/// Message serveur ramené à une seule ligne de longueur bornée (le serveur reste
/// responsable de son contenu ; le client n'affiche jamais un corps brut sans limite).
fn ligne_bornee(texte: &str) -> String {
    let une_ligne = texte.split_whitespace().collect::<Vec<_>>().join(" ");
    let une_ligne = une_ligne.trim_end_matches(['.', ' ']);
    if une_ligne.chars().count() > LONGUEUR_MAX_MESSAGE {
        let coupe: String = une_ligne.chars().take(LONGUEUR_MAX_MESSAGE).collect();
        format!("{}…", coupe.trim_end())
    } else {
        une_ligne.to_string()
    }
}

impl ApiError {
    /// Le serveur exige d'abord l'enrôlement d'une passkey (session « enrôlement ») :
    /// 403 avec le corps texte `passkey_enrolement_requis`.
    pub fn est_enrolement_requis(&self) -> bool {
        matches!(self, ApiError::Interdit(corps) if corps.trim() == ENROLEMENT_REQUIS)
    }

    /// Message destiné à l'utilisateur (français, sans détail technique inutile).
    pub fn message_utilisateur(&self) -> String {
        match self {
            ApiError::NonConnecte => "Votre session a expiré. Reconnectez-vous.".into(),
            ApiError::Interdit(_) if self.est_enrolement_requis() => {
                "Vous devez d'abord enregistrer une passkey pour utiliser votre compte.".into()
            }
            ApiError::Interdit(corps) if corps.to_lowercase().contains("mot de passe") => {
                "Mot de passe incorrect : l'action n'a pas été enregistrée.".into()
            }
            ApiError::Interdit(_) => {
                "Vous n'avez pas les droits nécessaires pour cette action.".into()
            }
            ApiError::Introuvable(_) => "Élément introuvable.".into(),
            ApiError::Invalide(m) | ApiError::Conflit(m) => {
                format!("Action refusée : {}.", ligne_bornee(m))
            }
            ApiError::TropDeRequetes => "Trop de tentatives. Patientez avant de réessayer.".into(),
            ApiError::Serveur(..) => "Le serveur a rencontré une erreur. Réessayez.".into(),
            ApiError::Reseau(_) => {
                "Connexion au serveur impossible. Vérifiez le réseau puis réessayez.".into()
            }
            ApiError::Decodage(_) => "Réponse inattendue du serveur.".into(),
            ApiError::Indisponible => "Fonction indisponible ici.".into(),
        }
    }

    /// Traduit un statut HTTP + corps texte (convention d'ent-api : `(StatusCode, String)`).
    pub fn depuis_statut(statut: u16, corps: String) -> ApiError {
        match statut {
            401 => ApiError::NonConnecte,
            403 => ApiError::Interdit(corps),
            404 => ApiError::Introuvable(corps),
            400 | 422 => ApiError::Invalide(corps),
            409 => ApiError::Conflit(corps),
            429 => ApiError::TropDeRequetes,
            s => ApiError::Serveur(s, corps),
        }
    }
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

/// Client HTTP. `base` vide = même origine (navigateur).
#[derive(Clone, Default)]
pub struct ApiClient {
    base: String,
    jeton: Option<String>,
    /// Session web par cookie `HttpOnly` : appels via le relais `/web/api`, aucun jeton.
    relais: bool,
}

// `Debug` manuel : le jeton de session ne doit jamais apparaître dans un journal ou une panique.
impl std::fmt::Debug for ApiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApiClient")
            .field("base", &self.base)
            .field("jeton", &self.jeton.as_ref().map(|_| "<masqué>"))
            .field("relais", &self.relais)
            .finish()
    }
}

pub(crate) enum Methode {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl ApiClient {
    /// Client à jeton Bearer (applis mobiles, tests contre le backend). Le navigateur
    /// n'utilise **pas** ce mode : voir [`ApiClient::relais`].
    pub fn new(base: impl Into<String>, jeton: Option<String>) -> Self {
        Self {
            base: base.into(),
            jeton,
            relais: false,
        }
    }

    /// Client du navigateur (A6) : même origine, appels via `/web/api/…` avec le cookie de
    /// session `HttpOnly` que le navigateur joint seul. Aucun jeton n'existe côté client.
    pub fn relais() -> Self {
        Self {
            base: String::new(),
            jeton: None,
            relais: true,
        }
    }

    /// Vrai pour le client du navigateur (cookie), faux pour un client à jeton Bearer.
    pub fn est_relais(&self) -> bool {
        self.relais
    }

    pub fn avec_jeton(&self, jeton: Option<String>) -> Self {
        Self {
            base: self.base.clone(),
            jeton,
            relais: false,
        }
    }

    pub(crate) fn auth(&self) -> transport::Auth<'_> {
        if self.relais {
            transport::Auth::Cookie
        } else if let Some(j) = self.jeton.as_deref() {
            transport::Auth::Bearer(j)
        } else {
            transport::Auth::Aucun
        }
    }

    pub fn a_un_jeton(&self) -> bool {
        self.jeton.is_some()
    }

    /// Adresse d'une route d'ent-api (via le relais `/web/api` en mode cookie).
    fn url(&self, chemin: &str) -> String {
        if self.relais {
            format!("{PREFIXE_RELAIS}{chemin}")
        } else {
            format!("{}{}", self.base, chemin)
        }
    }

    async fn appel<T: serde::de::DeserializeOwned>(
        &self,
        methode: Methode,
        chemin: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        self.appel_adresse(methode, &self.url(chemin), corps).await
    }

    /// `GET` d'une liste paginée : la valeur et le curseur `x-curseur-suivant`.
    pub(crate) async fn appel_page<T: serde::de::DeserializeOwned>(
        &self,
        chemin: &str,
    ) -> Result<(T, Option<String>), ApiError> {
        let (statut, texte, curseur) =
            transport::envoyer_page(&self.url(chemin), self.auth()).await?;
        if statut != 401 && statut < 500 {
            noter_activite(chrono::Utc::now().timestamp());
        }
        if (200..300).contains(&statut) {
            let valeur =
                serde_json::from_str(&texte).map_err(|e| ApiError::Decodage(e.to_string()))?;
            Ok((valeur, curseur))
        } else {
            Err(ApiError::depuis_statut(statut, texte))
        }
    }

    /// Comme [`Self::appel`], avec l'adresse complète (routes `/web/session/…` du relais).
    async fn appel_adresse<T: serde::de::DeserializeOwned>(
        &self,
        methode: Methode,
        adresse: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        let (statut, texte) = transport::envoyer(methode, adresse, self.auth(), corps).await?;
        if statut != 401 && statut < 500 {
            noter_activite(chrono::Utc::now().timestamp());
        }
        if (200..300).contains(&statut) {
            let texte = if texte.trim().is_empty() {
                "null".to_string()
            } else {
                texte
            };
            serde_json::from_str(&texte).map_err(|e| ApiError::Decodage(e.to_string()))
        } else {
            Err(ApiError::depuis_statut(statut, texte))
        }
    }

    /// Accès générique (tests et futurs modules) : `GET` d'un chemin JSON.
    pub async fn get_json(&self, chemin: &str) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Get, chemin, None).await
    }

    /// Accès générique : `POST` JSON.
    pub async fn post_json(
        &self,
        chemin: &str,
        corps: serde_json::Value,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Post, chemin, Some(corps)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_jeton_n_apparait_pas_dans_debug() {
        let c = ApiClient::new("http://x", Some("SECRET-TOKEN-123".into()));
        let d = format!("{c:?}");
        assert!(!d.contains("SECRET-TOKEN-123"), "{d}");
        assert!(d.contains("masqué") && d.contains("http://x"));
        assert!(!format!("{:?}", ApiClient::default()).contains("masqué"));
        assert!(!format!("{:?}", ApiClient::relais()).contains("masqué"));
        let s = Session {
            token: "SECRET-TOKEN-456".into(),
            user_id: uuid::Uuid::nil(),
            email: "a@b".into(),
            etablissement_id: uuid::Uuid::nil(),
            role: "prof".into(),
            expires_at: chrono::Utc::now(),
        };
        assert!(!format!("{s:?}").contains("SECRET-TOKEN-456"));
    }

    #[test]
    fn l_activite_ne_recule_jamais() {
        noter_activite(1_000);
        noter_activite(500);
        assert!(derniere_activite() >= 1_000);
    }

    #[test]
    fn le_client_du_navigateur_passe_par_le_relais_sans_jeton() {
        let c = ApiClient::relais();
        assert!(c.est_relais() && !c.a_un_jeton());
        assert_eq!(c.url("/auth/me"), "/web/api/auth/me");
        assert_eq!(c.url("/vs/absences?x=1"), "/web/api/vs/absences?x=1");
        // Client à jeton (mobile, tests) : adresses inchangées.
        let b = ApiClient::new("http://h", Some("t".into()));
        assert!(!b.est_relais() && b.a_un_jeton());
        assert_eq!(b.url("/auth/me"), "http://h/auth/me");
        // Un jeton fourni à un client relais est impossible : `avec_jeton` repasse en Bearer.
        assert!(!c.avec_jeton(Some("t".into())).est_relais());
    }

    #[test]
    fn message_serveur_borne_et_sur_une_ligne() {
        let long = format!("ligne un\n<script>alert(1)</script>\n{}", "x".repeat(1000));
        let m = ApiError::Invalide(long).message_utilisateur();
        assert!(!m.contains('\n'));
        assert!(m.chars().count() < 200, "{}", m.chars().count());
        assert!(m.ends_with("…."));
        assert_eq!(
            ApiError::Conflit("déjà clos.".into()).message_utilisateur(),
            "Action refusée : déjà clos."
        );
    }

    #[test]
    fn statuts_http_vers_erreurs() {
        assert_eq!(
            ApiError::depuis_statut(401, "x".into()),
            ApiError::NonConnecte
        );
        assert!(matches!(
            ApiError::depuis_statut(403, "x".into()),
            ApiError::Interdit(_)
        ));
        assert!(matches!(
            ApiError::depuis_statut(400, "x".into()),
            ApiError::Invalide(_)
        ));
        assert!(matches!(
            ApiError::depuis_statut(503, "x".into()),
            ApiError::Serveur(503, _)
        ));
    }

    #[test]
    fn enrolement_requis_reconnu_dans_un_403() {
        let e = ApiError::depuis_statut(403, "passkey_enrolement_requis".into());
        assert!(e.est_enrolement_requis());
        assert!(
            ApiError::depuis_statut(403, " passkey_enrolement_requis\n".into())
                .est_enrolement_requis()
        );
        assert!(
            !ApiError::depuis_statut(403, "réservé à la direction".into()).est_enrolement_requis()
        );
        assert!(
            !ApiError::depuis_statut(401, "passkey_enrolement_requis".into())
                .est_enrolement_requis()
        );
        assert!(e.message_utilisateur().contains("passkey"));
    }

    #[test]
    fn un_mot_de_passe_faux_est_dit_comme_tel() {
        let e = ApiError::depuis_statut(403, "mot de passe actuel requis ou incorrect".into());
        assert!(e
            .message_utilisateur()
            .starts_with("Mot de passe incorrect"));
        let autre = ApiError::depuis_statut(403, "droit manquant".into());
        assert!(autre.message_utilisateur().contains("droits nécessaires"));
    }

    #[test]
    fn decode_appel_du_contrat_ent_api() {
        let json = r#"{"id":"6f1c3c80-0000-4000-8000-000000000001","classe":"4B",
            "jour":"2026-11-02","statut":"ouvert","creneau_id":null,
            "matiere_libelle":"Potions","lignes":[{"eleve_id":"6f1c3c80-0000-4000-8000-000000000002",
            "eleve_label":"POTTER Harry","etat":"present"}]}"#;
        let a: AppelApi = serde_json::from_str(json).unwrap();
        assert_eq!(a.lignes.len(), 1);
        assert!(!a.est_clos());
    }

    #[test]
    fn decode_connexion_aplatie() {
        let json = r#"{"mfa_required":false,"token":"t","user_id":"6f1c3c80-0000-4000-8000-000000000001",
            "email":"a@b","etablissement_id":"6f1c3c80-0000-4000-8000-000000000002","role":"prof",
            "expires_at":"2026-11-03T00:00:00Z"}"#;
        let r: LoginResponseDto = serde_json::from_str(json).unwrap();
        assert!(r.session.is_some());
        let json2 = r#"{"mfa_required":true,"passkey":{"token":"x","options":{},"expires_at":"2026-11-03T00:00:00Z"}}"#;
        let r2: LoginResponseDto = serde_json::from_str(json2).unwrap();
        assert!(r2.mfa_required);
    }
}
