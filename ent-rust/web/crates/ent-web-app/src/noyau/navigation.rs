//! Registre de navigation : les modules déclarent leurs entrées, filtrées par les droits.
//! La même liste sert à la barre latérale, au rail et à la barre d'onglets.

use ent_web_ui::{EntreeNav, NomIcone};

use super::acces_inclusion::AccesInclusion;
use super::droits::Droits;
use super::droits_moteur::DroitsMoteur;

pub const ACCUEIL: &str = "/web";
pub const EMPLOI_DU_TEMPS: &str = "/web/emploi-du-temps";
/// EDT de la semaine (personnel, classe, salle, élève) : S2-5.
pub const EDT_SEMAINE: &str = "/web/edt/semaine";
/// Tableau « demain » (socle 10, T4) : `edt.demain_lire` (vie scolaire comprise).
pub const EDT_DEMAIN: &str = "/web/edt/demain";
/// Création, modification et import des cours de l'emploi du temps (`edt.gerer`).
pub const EDT_COURS: &str = "/web/edt/cours";
/// Absences de personnel et remplacements (`edt.gerer`) : S2-5.
pub const REMPLACEMENTS: &str = "/web/edt/remplacements";
/// Publication des versions d'emploi du temps (socle 10, T5) : réservée à `edt.publication_lire`.
pub const PUBLICATION_EDT: &str = "/web/edt/publications";
/// « Où est… ? » : élève, personnel, permanence et écran du hall (`edt.maintenant_lire`).
pub const OU_EST: &str = "/web/edt/localiser";
/// Changements d'emploi du temps vus par l'élève et sa famille : S2-5.
pub const CHANGEMENTS_EDT: &str = "/web/changements-edt";
/// Demandes d'emploi du temps des professeurs (T13) : les miennes (`edt.demande_faire`) et la file de l'adjoint (`edt.demande_traiter`).
pub const EDT_DEMANDES: &str = "/web/edt/demandes";
pub const EDT_DEMANDES_FILE: &str = "/web/edt/demandes/file";
/// Abonnement de l'emploi du temps à un agenda (T9, `edt.abonner` ; les familles y accèdent depuis « Changements d'EDT »).
pub const EDT_ABONNEMENTS: &str = "/web/edt/abonnements";
/// Ateliers à inscription (T14) : gestion (`edt.choix_eleves`) ; élèves et familles depuis « Changements d'EDT ».
pub const EDT_ATELIERS: &str = "/web/edt/ateliers-inscription";
/// Campagne de vœux des professeurs (T6) : saisie (`edt.voeux_saisir`) ou pilotage (`edt.voeux_gerer`).
pub const EDT_VOEUX: &str = "/web/edt/voeux";
/// Délégations de droits (« mes délégations » pour le personnel, gestion avec `delegations.gerer`).
pub const DELEGATIONS: &str = "/web/delegations";
/// Annuaire du personnel (socle 6, P11a) : ouvert à tout le personnel.
pub const ANNUAIRE_PERSONNEL: &str = "/web/personnels/annuaire";
/// Anniversaires de la semaine, ouverts à tout le personnel (le serveur filtre les élèves).
pub const ANNIVERSAIRES: &str = "/web/anniversaires";
/// Échéances réglementaires du bâtiment (`batiment.lire`).
pub const BATIMENT: &str = "/web/batiment";
/// Calendrier de l'année, pour tout le personnel.
pub const CALENDRIER_ANNEE: &str = "/web/calendrier-annee";
/// « Qui appeler ? » : numéros de l'établissement, ouverts à tout le personnel.
pub const QUI_APPELER: &str = "/web/personnels/telephones";
/// Planning de service des personnels et échanges.
pub const PLANNING_SERVICE: &str = "/web/personnels/planning";
/// Habilitations et arrivées, pour qui gère les personnels.
pub const SUIVI_AGENTS: &str = "/web/personnels/suivi";
/// Organigramme calculé à partir de l'annuaire.
pub const ORGANIGRAMME: &str = "/web/personnels/organigramme";
/// Mon espace du personnel (socle 6, P11f) : notifications, photo, contacts d'urgence.
pub const MON_ESPACE_PERSONNEL: &str = "/web/personnels/mon-espace";
/// Mon espace salarié (socle 49, RH-W1) : dossier, contrats et compteurs de l'agent ; lecture seule.
pub const MON_ESPACE_SALARIE: &str = "/web/rh/mon-espace";
/// Missions du personnel (socle 6, P11e) : lecture pour tout le personnel, écriture selon `missions.gerer`.
/// Échéances RH (socle 49, RH-W3) : réservées à `rh.echeances.lire`.
/// Pouvoirs de signature et délégations par objet (socle 6, P6) : tout le personnel (ses pouvoirs, déléguer).
pub const POUVOIRS_SIGNATURE: &str = "/web/personnels/signature";
pub const CAMPAGNE_PAIE: &str = "/web/paie/campagne";
/// Calculs de paie (socle 49, RH12b) : `paie.calculer` ou `paie.valider`.
pub const CALCULS_PAIE: &str = "/web/paie/calculs";
/// IBAN à valider et virement des nets (RH19d) : `paie.payer` ou `paie.iban.valider`.
pub const VIREMENTS_PAIE: &str = "/web/paie/virements";
/// Taux et paramètres nationaux (RH11) : `rh.parametrer`.
pub const TAUX_PAIE: &str = "/web/paie/taux";
/// Socle 4 : espace du premier degré.
pub const ECOLES: &str = "/web/ecoles";
pub const APPEL_ECOLE: &str = "/web/appel-ecole";
pub const ECOLE_TABLEAU: &str = "/web/ecole-tableau";
pub const MOT_CLASSE: &str = "/web/messages/mot-classe";
pub const PHOTOS_CLASSE: &str = "/web/ecole-photos";
/// Liste de classe de l'ATSEM (profil de base du personnel).
pub const ECOLE_ATSEM: &str = "/web/ecole-atsem";
pub const CAHIER_JOURNAL: &str = "/web/cahier-journal";
pub const LIVRET_ECOLE: &str = "/web/livret-ecole";
pub const EQUIPE_ECOLE: &str = "/web/equipe-ecole";
pub const ECOLE_COMMUNE: &str = "/web/ecole-commune";
/// Recette parallèle de la paie (socle 49, RH22) : `paie.calculer` ou `paie.valider`.
pub const RECETTE_PAIE: &str = "/web/paie/recette";
pub const CONGES_ARRETS_PAIE: &str = "/web/paie/conges-arrets";
/// Mes bulletins de paie (socle 49, RH-W4) : le salarié lit les siens, expliqués ligne par ligne.
pub const MES_BULLETINS_PAIE: &str = "/web/rh/mes-bulletins";
/// Consulter un bulletin individuel sur motif (socle 49, RH16c) : `paie.bulletins.lire`.
pub const BULLETINS_DIRECTION_PAIE: &str = "/web/paie/bulletins";
/// Variables de paie du mois (socle 49, RH4) : `paie.variables.gerer` ou `paie.arreter`.
pub const VARIABLES_PAIE: &str = "/web/paie/variables";
/// Mes variables de paie (socle 49, RH4b) : le salarié voit les siennes et les conteste.
pub const MES_VARIABLES_PAIE: &str = "/web/rh/mes-variables";
/// Temps de travail du personnel (socle 49, RH3b) : heures complémentaires et supplémentaires.
pub const TEMPS_RH: &str = "/web/rh/temps";
pub const COMPTEURS_RH: &str = "/web/rh/compteurs";
pub const ECHEANCES_RH: &str = "/web/rh/echeances";
pub const SALARIES_RH: &str = "/web/rh/salaries";
/// Recrutement, DPAE et registre unique du personnel (socle 49, RH2c) : `rh.recruter`.
pub const RECRUTEMENT_RH: &str = "/web/rh/recrutement";
/// Entretiens professionnels (socle 49, RH8) : `rh.entretiens.gerer`.
pub const ENTRETIENS_RH: &str = "/web/rh/entretiens";
/// Déclarations sociales nominatives (socle 49, RH17) : `paie.dsn.generer` ou `paie.dsn.deposer`.
pub const DSN_PAIE: &str = "/web/paie/dsn";
pub const ORGANISMES_PAIE: &str = "/web/paie/organismes";
pub const GARANTIES_PAIE: &str = "/web/paie/garanties";
/// Santé et sécurité au travail (socle 49, RH-W6) : réservées à `rh.sst.gerer`.
pub const SANTE_SECURITE_RH: &str = "/web/rh/sante-securite";
pub const MISSIONS_PERSONNEL: &str = "/web/personnels/missions";
/// Rapports RH agrégés (socle 49, RH9).
pub const RAPPORTS_RH: &str = "/web/rh/rapports";
/// Régimes des engagements (RH23) : `rh.regime.lire` ou `rh.regime.confirmer`.
pub const REGIMES_RH: &str = "/web/rh/regimes";
/// Payeurs externes et états mensuels (RH24).
pub const ETATS_PAYEURS_RH: &str = "/web/rh/etats";
/// Contrats publics de l'EPLE (RH25) : `rh.public.gerer`.
pub const SUIVIS_PUBLICS_RH: &str = "/web/rh/suivis-publics";
/// Agents de la collectivité (RH26) : `rh.collectivite.gerer`.
pub const COLLECTIVITE_RH: &str = "/web/rh/collectivite";
/// Types de mission (socle 6, P11h) : réservés à `missions.types.gerer`.
pub const TYPES_MISSION_PERSONNEL: &str = "/web/personnels/missions/types";
/// Équipes du personnel (socle 6, P11e) : proposées à qui a `equipes.gerer` ; le serveur filtre la lecture.
pub const EQUIPES_PERSONNEL: &str = "/web/personnels/equipes";
/// Préparation de la répartition N+1 (socle 6, P11d) : réservée à `services.gerer`.
pub const REPARTITION_PERSONNEL: &str = "/web/personnels/repartition";
/// Services d'enseignement de l'établissement (socle 6, P3) et services de l'agent connecté.
pub const SERVICES_PERSONNEL: &str = "/web/personnels/services";
pub const MES_SERVICES: &str = "/web/mes-services";
/// Revue des accès du personnel et qualité (socle 6, P11g) : réservée à `acces.revue`.
pub const REVUE_ACCES_PERSONNEL: &str = "/web/personnels/revue-acces";
/// Visites d'une journée (socle 6, P10) : au menu de qui les ouvre ; l'enseignant visité et le visiteur y viennent depuis
/// « Mon espace » et leurs notifications.
pub const VISITES: &str = "/web/personnels/visites";
pub const PREPARATION_ANNEE: &str = "/web/personnels/prevision";
pub const SERVICES_DUS: &str = "/web/personnels/service-du";
/// Mon dossier d'arrivée : pièces demandées et procès-verbal d'installation.
pub const MON_DOSSIER_ARRIVEE: &str = "/web/personnels/dossier-arrivee";
pub const MON_SERVICE: &str = "/web/personnels/mon-service";
/// Registre du courrier (socle 7, D12) : « Mon courrier » pour tout le personnel, registre selon `documents.courrier.gerer`.
pub const REGISTRE_COURRIER: &str = "/web/documents/courrier";
/// Courriers, convocations et listes à produire.
pub const COURRIERS: &str = "/web/documents/courriers";
/// Trombinoscope, cartes d'élève et fiches d'urgence à imprimer.
pub const IMPRIMES: &str = "/web/documents/imprimes";
/// Certificats de parcours.
pub const PARCOURS: &str = "/web/documents/parcours";
/// Coffre de documents (socle 7, D12c) : famille, élève et agent ; chemin disjoint du registre du courrier.
/// Mouvements de l'infirmerie (socle 34, SW1) : envois, file, présents ; selon `sante.envoyer`, `sante.registre.saisir`, `sante.mouvements.lire`.
pub const MOUVEMENTS_SANTE: &str = "/web/sante/mouvements";
/// Registre des accidents d'élèves (socle 34) : infirmerie, vie scolaire, direction.
pub const ACCIDENTS_ELEVES: &str = "/web/sante/accidents";
/// Ouverture du module santé (socle 34, S1) : avis du DPO, activation, cercle de soins (`sante.module.lire`).
pub const MODULE_SANTE: &str = "/web/sante/module";
/// Registre des mouvements et fermetures de l'infirmerie (socle 34, SW2) : cercle de soins et direction.
pub const REGISTRE_SANTE: &str = "/web/sante/registre";
/// Journal des accès santé (socle 34, S1) : cercle de soins et DPO (`sante.journal.lire`).
pub const JOURNAL_SANTE: &str = "/web/sante/journal";
/// Fiche minimale ouverte en urgence par la vie scolaire (`sante.urgence.ouvrir`).
pub const URGENCE_SANTE: &str = "/web/sante/urgence";
/// Élève majeur : rouvrir ou retirer l'accès de ses proches à sa santé.
pub const MAJORITE_SANTE: &str = "/web/sante/majorite";
/// Boîte de l'infirmerie (socle 34, S10) : avertissement, contrôle d'un texte, alignement sur le cercle.
pub const MESSAGERIE_SANTE: &str = "/web/sante/messagerie";
pub const MES_DOCUMENTS: &str = "/web/mes-documents";
/// Documents à signer, parapheur et suivi des signatures (socle 7, D6).
pub const SIGNATURES: &str = "/web/signatures";
/// Style, couleur et logo des documents (socle 7) : `documents.modeles.parametrer`.
/// Pièces demandées aux familles (socle 7, D5) : demander à une classe, contrôler.
pub const PIECES_DEMANDEES: &str = "/web/documents/pieces";
pub const IDENTITE_DOCUMENTS: &str = "/web/documents/identite";
/// Ce qui attend et ce qui bloque dans les documents (socle 7, DCT-126).
pub const SUIVI_DOCUMENTS: &str = "/web/documents/suivi";
/// Classement de scans dans les dossiers d'élèves (socle 7, D11) : `documents.deposer`.
pub const CLASSEMENT_SCANS: &str = "/web/documents/classement";
pub const AUTOMATISMES: &str = "/web/automatismes";
pub const TRANSVERSAUX: &str = "/web/transversaux";
pub const SPECIALITES: &str = "/web/specialites";
pub const REPARTITION: &str = "/web/repartition";
/// Activités périscolaires et transports (socle 43, lots P0 et T0).
pub const PERISCOLAIRE: &str = "/web/periscolaire";
pub const ACTIVITES_ENFANT: &str = "/web/activites-enfant";
/// Socle 43 (PS4) : association sportive (personnel) et espace famille / élève. Chemins disjoints.
pub const ASSOCIATION_SPORTIVE: &str = "/web/association-sportive";
pub const MON_ASSOCIATION_SPORTIVE: &str = "/web/mon-as";
pub const TRANSPORTS: &str = "/web/transports";
/// Socle 43 (PS6) : mise en facturation des activités et attestations de présence.
pub const FACTURATION_PERISCOLAIRE: &str = "/web/periscolaire/facturation";
/// Tableau « hors cours ce soir » (socle 43).
pub const HORS_COURS: &str = "/web/periscolaire/ce-soir";
/// Inclusion (socle 35) : accueil du module, selon `GET /inclusion/mes-acces` (entrée proposée à qui a une capacité).
pub const INCLUSION: &str = "/web/inclusion";
/// Examens (socle 38, EX-W1) : tableau des sessions (`examens.session_gerer` ou `examens.parametrer`) ; calendrier
/// national et règles s'atteignent depuis le tableau. Chemins disjoints : `lien_actif` compare par préfixe.
pub const EXAMENS: &str = "/web/examens";
pub const EXAMENS_CALENDRIER: &str = "/web/examens/calendrier";
pub const EXAMENS_REGLAGES: &str = "/web/examens/reglages";
/// Convocations aux examens (élève, responsables) et surveillances du personnel : `/web/examens/mes-…`.
pub const EXAMENS_MES_CONVOCATIONS: &str = "/web/examens/mes-convocations";
pub const EXAMENS_MES_SURVEILLANCES: &str = "/web/examens/mes-surveillances";
pub const APPEL: &str = "/web/appel";
pub const CLASSES: &str = "/web/classes";
/// Socle 51 : suivi des apprentis et dérogations de travaux réglementés (droits `apprentissage.livret` ou `apprentissage.derogations`).
pub const APPRENTISSAGE: &str = "/web/apprentissage";
/// Socle 9 : import des exports SIECLE (droit `imports.appliquer`).
pub const IMPORT_SIECLE: &str = "/web/imports/siecle";
/// Socle 9 : élèves depuis un tableur (`imports.appliquer`) et exports officiels (`exports.officiels`).
pub const IMPORT_ELEVES: &str = "/web/imports/eleves";
/// Reprise d'un ancien logiciel par fichier tableur : `imports.appliquer`.
pub const REPRISE_FICHIERS: &str = "/web/imports/reprise";
pub const EXPORTS_OFFICIELS: &str = "/web/exports/officiels";
/// Socle 9 : reprise d'un fichier .ics dans l'agenda (`agenda.evenements.creer`).
pub const IMPORT_AGENDA: &str = "/web/imports/agenda";
/// Socle 9 : import de la structure STS-web (droit `imports.appliquer`).
pub const IMPORT_STS: &str = "/web/imports/sts";
/// Socle 9 : import de l'export STS-web (droit `personnels.gerer`).
pub const IMPORT_STS_AGENTS: &str = "/web/imports/sts-agents";
/// Socle 51 (post-bac) : statut d'apprenant daté (droit `eleves.scolarite.gerer`) et étudiants boursiers (droit `postbac.crous`).
pub const POSTBAC_STATUT: &str = "/web/postbac/statut";
pub const POSTBAC_CROUS: &str = "/web/postbac/crous";
/// Socle 46 : instances, mandats et élection des délégués (droit `instances.lire`, accordé au personnel qui lit les notes).
pub const INSTANCES: &str = "/web/instances";
/// Électeurs et élus : élections, séances et actes publiés.
pub const MES_INSTANCES: &str = "/web/mes-instances";
pub const MES_CLASSES: &str = "/web/mes-classes";
pub const VIE_SCOLAIRE: &str = "/web/vie-scolaire";
pub const JOURNEE: &str = "/web/journee";
/// Assiduité de la vie scolaire (socle 12, AS14b) : absences à qualifier, justificatifs, relances, avis aux familles.
pub const ASSIDUITE: &str = "/web/assiduite";
/// Accueil : situation d'un élève avant de déclarer (AS-216).
pub const ACCUEIL_ELEVE: &str = "/web/assiduite/accueil";
pub const REFERENTIEL: &str = "/web/referentiel";
/// Sites, bâtiments et salles (socle 5, S2) : proposés à qui gère le référentiel.
pub const SITES_SALLES: &str = "/web/structure/salles";
/// Réservation de salles (socle 19, lot AG3).
pub const SALLES: &str = "/web/salles";
/// Page centrale des réglages de l'établissement (`referentiel.gerer`).
pub const REGLAGES_ETABLISSEMENT: &str = "/web/parametres/etablissement";
/// Règles de calcul et coefficients (`periodes.verrouiller`, `matieres.gerer`).
pub const REGLAGES_NOTES: &str = "/web/parametres/notes";
/// Direction : quel circuit prévient, avis par avis (`notifications.parametrer`).
pub const REGLAGES_AVIS: &str = "/web/parametres/avis";
/// Socle 8 : suivi des envois (`notifications.gerer`), familles à prévenir (`notifications.avis_voir`), messages à tous
/// (`notifications.diffuser`) et alertes d'urgence.
pub const SUIVI_ENVOIS: &str = "/web/notifications/suivi";
pub const FAMILLES_A_PREVENIR: &str = "/web/notifications/familles";
pub const MESSAGES_A_TOUS: &str = "/web/messages-a-tous";
pub const ALERTES_URGENCE: &str = "/web/alertes";
pub const SIGNALEMENTS: &str = "/web/signalements";
/// Discipline (socle 13, D1) : file de traitement (`discipline.incidents.traiter`) et déclaration (`incidents.declarer`).
pub const DISCIPLINE: &str = "/web/discipline";
pub const DECLARER_INCIDENT: &str = "/web/discipline/declarer";
/// Discipline (D2) : punitions et retenues.
pub const DONNER_PUNITION: &str = "/web/discipline/punitions/donner";
pub const MES_PUNITIONS: &str = "/web/discipline/punitions";
pub const PUNITIONS_A_SUIVRE: &str = "/web/discipline/punitions/a-suivre";
pub const PLANNING_RETENUES: &str = "/web/discipline/retenues";
/// Discipline (D1, D2) : gestes du quotidien.
pub const OBSERVATIONS_DISCIPLINE: &str = "/web/discipline/observations";
pub const EXCLUSIONS_DISCIPLINE: &str = "/web/discipline/exclusions";
pub const CONFISCATIONS: &str = "/web/discipline/confiscations";
/// Listes de discipline de l'établissement (`discipline.parametrer`).
pub const CATALOGUE_DISCIPLINE: &str = "/web/discipline/catalogue";
pub const CONTESTATIONS: &str = "/web/discipline/contestations";
/// Discipline (D5, D7, D13) : conseil de discipline, effacement et gels, droit d'accès, sanction hors ScolIA.
pub const CONSEIL_DISCIPLINE: &str = "/web/discipline/conseil";
pub const EFFACEMENT_DISCIPLINE: &str = "/web/discipline/effacement";
pub const ACCES_DISCIPLINE: &str = "/web/discipline/droits-acces";
pub const SANCTION_EXTERNE: &str = "/web/discipline/sanctions-enregistrees";
pub const EFFACEMENT_FAMILLE: &str = "/web/discipline/mon-effacement";
/// Discipline (D3) : procédures.
/// Discipline (D10) : vigilance (tableau de bord, alertes, élèves suivis, règles).
pub const VIGILANCE_DISCIPLINE: &str = "/web/discipline/vigilance";
/// Discipline (D10) : pilotage sans nom (`discipline.pilotage.lire`).
/// Stages (socle 39, ST1a) : périodes, carnet d'organismes, réglages.
pub const STAGES: &str = "/web/stages";
pub const MES_CONVENTIONS_STAGE: &str = "/web/stages/mes-conventions";
pub const SUIVI_STAGES: &str = "/web/stages/suivis";
pub const ALLOCATION_STAGES: &str = "/web/stages/allocation";
pub const PILOTAGE_DISCIPLINE: &str = "/web/discipline/pilotage";
pub const PROCEDURES_DISCIPLINE: &str = "/web/discipline/procedures";
pub const REMISES_DISCIPLINE: &str = "/web/discipline/remises";
pub const EXECUTION_DISCIPLINE: &str = "/web/discipline/execution";
pub const ACCUEIL_DISCIPLINE: &str = "/web/discipline/accueil";
pub const SUIVIS_DISCIPLINE: &str = "/web/discipline/suivis";
pub const COMMISSION_DISCIPLINE: &str = "/web/discipline/commission";
pub const HARCELEMENT_DISCIPLINE: &str = "/web/discipline/harcelement";
/// Prévention (migration 7010) : campagnes annuelles (personnel) et information des familles.
pub use crate::modules::obligations::{
    ADRESSE_ACCESSIBILITE, ADRESSE_CONSTAT_EFFECTIFS, ADRESSE_HONORABILITE, ADRESSE_LISTES_MAIRIE,
    ADRESSE_PROFESSIONS,
};
pub use crate::modules::prevention::{ADRESSE_MA_PREVENTION, ADRESSE_PREVENTION};
pub const SIGNALER_HARCELEMENT: &str = "/web/discipline/signaler";
pub const PROCEDURE_FAMILLE: &str = "/web/discipline/famille";
/// Infirmerie (S2-11) : tableau du jour ; fiche d'un élève : `/web/infirmerie/eleves/{id}`.
pub const INFIRMERIE: &str = "/web/infirmerie";
/// PAI (socle 34, S3) : registre du cercle de soins, signature du chef d'établissement.
pub const PAI: &str = "/web/sante/pai";
/// Situations sanitaires, évictions et vaccinations d'admission (socle 34, S6 et S8).
pub const CRISES_SANTE: &str = "/web/sante/crises";
/// Durées de conservation, destruction, gels et dossier de liaison (socle 34, S9).
pub const CONSERVATION_SANTE: &str = "/web/sante/conservation";
/// Trousses d'urgence et protocoles de soins (socle 34, S2c).
pub const TROUSSES_SANTE: &str = "/web/sante/trousses";
/// Consignes de santé (socle 34, S2c) : liste du jour par audience, publication par le cercle de soins.
pub const CONSIGNES_SANTE: &str = "/web/sante/consignes";
/// Inaptitudes à l'EPS (socle 34, S4) : cercle de soins, direction, professeurs d'EPS.
pub const INAPTITUDES_EPS: &str = "/web/sante/inaptitudes";
/// Accompagnement (S2-11), hors menu depuis le socle 34 S12 (lien depuis l'inclusion) ; élève : `/web/accompagnement/eleves/{id}`.
pub const ACCOMPAGNEMENT: &str = "/web/accompagnement";
/// Aménagements des élèves d'un professeur et contraintes publiées (S2-11).
pub const AMENAGEMENTS: &str = "/web/amenagements";
/// Santé de l'enfant côté famille : PAI à signer, passages visibles, aménagements (S2-11).
pub const SANTE_ENFANT: &str = "/web/sante-enfant";
pub const ABSENCES: &str = "/web/absences";
/// Absences des personnels (socle 15, A11) : mes absences, déclarer, files, fiche, « ce matin », mes remplacements.
pub const MES_ABSENCES_PERSONNEL: &str = "/web/personnel/absences";
pub const DECLARER_ABSENCE_PERSONNEL: &str = "/web/personnel/absences/declarer";
pub const FILES_ABSENCES_PERSONNEL: &str = "/web/personnel/instruction-absences";
pub const CE_MATIN: &str = "/web/personnel/ce-matin";
pub const CONSERVATION_ABSENCES: &str = "/web/personnel/conservation-absences";
pub const SIGNALER_ABSENCE: &str = "/web/personnel/signaler-absence";
pub const MES_REMPLACEMENTS: &str = "/web/personnel/remplacements";
/// Heures, remplacement de courte durée et paramétrage (socle 15, A11d à A11f). « Mes heures » et le volontariat
/// se rejoignent par « Mes remplacements » ; seuls les écrans de gestion ont une entrée de menu, selon le moteur.
pub const MES_HEURES: &str = "/web/personnel/mes-heures";
pub const ETATS_HEURES: &str = "/web/personnel/etats-heures";
pub const RCD: &str = "/web/personnel/rcd";
pub const PARAMETRAGE_ABSENCES: &str = "/web/personnel/parametrage-absences";
/// Rattrapages dus (A8) et grève avec tableau de crise (A9). « Mes rattrapages » et « Je me déclare gréviste » se
/// rejoignent par « Mes remplacements » ; seuls les écrans de gestion ont une entrée de menu, selon le moteur.
pub const RATTRAPAGES: &str = "/web/personnel/rattrapages";
pub const GREVES: &str = "/web/personnel/greves";
pub const CAHIER: &str = "/web/cahier";
/// Lot C6 : reports proposés, élèves en continuité.
pub const CAHIER_AESH: &str = "/web/cahier/aesh";
pub const CONTINUITE: &str = "/web/cahier/continuite";
/// Lot C9 : progressions (plan privé de l'année, partage, planification, reconduction).
pub const PROGRESSIONS: &str = "/web/cahier/progressions";
/// Lot C8 : tenue des cahiers et visa de la direction (`cahier.viser`).
pub const TENUE_VISA: &str = "/web/cahier/visa";
/// Lot C8 : accès d'inspection (`cahier.acces_inspection`).
pub const ACCES_INSPECTION: &str = "/web/cahier/inspection";
/// Lot C8 : clôture du cahier (`cahier.cloturer`), archives, exports figés (`cahier.exporter`).
pub const ARCHIVES_CAHIER: &str = "/web/cahier/archives";
pub const AGENDA: &str = "/web/agenda";
/// Cahier de l'élève et de la famille (socle 20, lot C3) : agenda, ce que j'ai manqué, la semaine, calendrier.
pub const MON_CAHIER: &str = "/web/cahier/agenda";
/// Mon agenda (socle 19, lot AG1) : événements, rendez-vous, cours et fermetures de la semaine.
/// (`/web/agenda` reste « Travail à faire », cahier de textes.)
pub const MON_AGENDA: &str = "/web/mon-agenda";
/// Réunions (socle 19, lot AG7) : ordre du jour, convocation, présence, compte rendu.
pub const REUNIONS: &str = "/web/reunions";
/// Sessions à places (socle 19, AG6) : familles, élèves, et `agenda.sessions.gerer`.
pub const SESSIONS: &str = "/web/sessions";
/// Programmes d'interventions (AG6b) : `agenda.programmes.lire`.
pub const PROGRAMMES_INTERVENTIONS: &str = "/web/programmes-interventions";
/// Abonnement iCal de l'agenda personnel (AG10).
pub const ABONNEMENT_AGENDA: &str = "/web/abonnement-agenda";
/// Attendus du jour à l'accueil (AG9) : `accueil.visiteurs`.
pub const ACCUEIL_AGENDA: &str = "/web/accueil-agenda";
/// Créneau commun (AG2) : `agenda.lire_structure` et `edt.gerer` (lire l'occupation d'un collègue).
pub const CRENEAU_COMMUN: &str = "/web/creneau-commun";
/// Sorties et voyages (socle 42, lot V0a) : personnel selon le moteur de droits, familles et élèves.
pub const VOYAGES: &str = "/web/voyages";
/// Lot V0d : reprise des séjours de l'application actuelle (`voyages.reprise`).
pub const VOYAGES_REPRISE: &str = "/web/voyages/reprise";
/// Socle 44 : matériel (inventaire, prêts, demandes d'intervention).
pub const MATERIEL: &str = "/web/materiel";
/// Socle 44 : ce qui m'est prêté, à moi ou à mes enfants.
pub const MON_MATERIEL: &str = "/web/materiel/mon-materiel";
/// Enseignants et responsables de mon enfant ou de ma classe (socle 6, PRS-70).
pub const LES_ENSEIGNANTS: &str = "/web/les-enseignants";
/// Socle 44 : clés et casiers.
pub const CLES_CASIERS: &str = "/web/materiel/cles";
/// Socle 44 (RM7) : sécurité des locaux.
pub const SECURITE_LOCAUX: &str = "/web/materiel/securite";
/// Socle 44 (RM3, RM6, RM8 à RM10).
pub const MATERIEL_RESERVE: &str = "/web/materiel/reservations";
pub const PERTES: &str = "/web/materiel/pertes";
pub const PREPARATION_RENTREE: &str = "/web/materiel/rentree";
pub const LOCAUX_ENTRETIEN: &str = "/web/materiel/conventions";
pub const PILOTAGE_MATERIEL: &str = "/web/materiel/pilotage";
/// Socle 44 : astreinte technique.
pub const ASTREINTE: &str = "/web/materiel/astreinte";
/// Socle 45 : CDI du personnel (catalogue, comptoir, séries, réglages) selon le moteur de droits.
pub const CDI: &str = "/web/cdi";
/// Socle 36 : l'élève demande à parler à un adulte.
pub const PARLER: &str = "/web/suivi/parler";
/// La file des demandes d'élèves, pour ceux à qui elles sont adressées (`suivi.demande.traiter`).
pub const DEMANDES_ELEVES: &str = "/web/suivi/demandes";
/// Socle 36 : les autres écrans du suivi, chacun proposé selon le droit que le serveur revérifie.
pub const SUIVI_PREOCCUPATION: &str = "/web/suivi/preoccupations";
pub const SUIVI_FILE: &str = "/web/suivi/file";
pub const SUIVI_PROTECTION: &str = "/web/suivi/protection";
pub const SUIVI_PSY: &str = "/web/suivi/psy";
pub const SUIVI_REPRISE: &str = "/web/suivi/reprise";
pub const SUIVI_COMMUNICATIONS: &str = "/web/suivi/communications";
pub const SUIVI_VEILLE: &str = "/web/suivi/veille";
pub const SUIVI_FONDS_SOCIAL: &str = "/web/suivi/fonds-social";
pub const SUIVI_MES_AIDES: &str = "/web/suivi/aides";
pub const SUIVI_SOCIAL: &str = "/web/suivi/social";
pub const SUIVI_CONSERVATION: &str = "/web/suivi/conservation";
pub const SUIVI_CONFIGURATION: &str = "/web/suivi/configuration";
/// Socle 45 : mes prêts du CDI (élève) et le CDI de mon enfant (famille).
pub const CDI_MES_PRETS: &str = "/web/cdi/mes-prets";
pub const CDI_FAMILLE: &str = "/web/famille/cdi";
/// Internat (socle 41, lot I2) : appels de la nuit et cas ; le serveur juge le périmètre.
pub const INTERNAT: &str = "/web/internat";
/// Socle 41 : l'internat de mon enfant (absences, sorties, correspondants).
pub const INTERNAT_FAMILLE: &str = "/web/famille/internat";
/// Évaluations, conseils, bulletins (S2-7).
pub const EVALUATIONS: &str = "/web/evaluations";
/// Conseils de classe (socle 23) : qui planifie, prépare ou tient un conseil.
pub const CONSEILS_CLASSE: &str = "/web/conseils-classe";
/// Pilotage des évaluations (socle 21, V10) : direction ; évaluations communes : personnel qui lit ou saisit des notes.
pub const PILOTAGE_EVALUATIONS: &str = "/web/evaluations/pilotage";
pub const EVALUATIONS_COMMUNES: &str = "/web/evaluations/communes";
/// Fin de période (socle 21, V8) : direction (`periodes.verrouiller`).
pub const FIN_DE_PERIODE: &str = "/web/evaluations/fin-de-periode";
/// Appréciations (socle 21, V6) : saisie en série, relecture, remarques, banque de phrases.
pub const APPRECIATIONS: &str = "/web/evaluations/appreciations";
/// Bulletins du logiciel tiers (socle 21, V14) : `livrets.exporter` ou `periodes.verrouiller`.
pub const BULLETINS_TIERS: &str = "/web/evaluations/bulletins-tiers";
/// Barème détaillé (socle 21, V3f) : professeur.
pub const BAREME_DETAILLE: &str = "/web/evaluations/bareme-detaille";
/// Enseignements externes (socle 21, V16) : `periodes.verrouiller` ou `livrets.exporter` ; contrôle du bac : `periodes.verrouiller`.
pub const ENSEIGNEMENTS_EXTERNES: &str = "/web/evaluations/externes";
pub const CONTROLE_BAC: &str = "/web/evaluations/controle-bac";
/// Secrétariat des bulletins (socle 21, V15) : `bulletins.publier` ou `livrets.exporter` ; guichet et archives.
pub const SECRETARIAT_BULLETINS: &str = "/web/evaluations/secretariat";
pub const GUICHET_BULLETINS: &str = "/web/evaluations/guichet-bulletins";
pub const CORRECTIONS_NOTES: &str = "/web/evaluations/corrections";
/// Demandes de révision de note des familles (socle 21, V7) : professeur du cours, direction.
pub const REVISIONS_NOTES: &str = "/web/evaluations/revisions";
/// Référentiels de compétences et paramètres de l'année (socle 22, C1) : direction et administrateur ; le serveur reste juge.
pub const COMPETENCES: &str = "/web/competences/referentiels";
pub const COMPETENCES_ELEVES: &str = "/web/competences/eleves";
pub const SAISIE_COMPETENCES: &str = "/web/competences/saisie";
pub const PROJETS_ANNEE: &str = "/web/competences/projets";
pub const PRE_CONTROLE_LSU: &str = "/web/competences/pre-controle";
pub const ATTESTATIONS_ELEVES: &str = "/web/competences/attestations";
pub const MESSAGES: &str = "/web/messages";
/// Messagerie entre collègues : tout le personnel.
pub const MESSAGES_COLLEGUES: &str = "/web/collegues";
/// Fils de classe et de délégués : élèves et personnel.
pub const FILS_CLASSE: &str = "/web/fils-classe";
pub const SECURITE: &str = "/web/securite";
/// Socle 11, lot MB7 : parc des téléphones (`mobile.parc.gerer`).
pub const PARC_TELEPHONES: &str = "/web/securite/telephones";
/// Personnel et parent à la fois : choisir son espace.
pub const ESPACES: &str = "/web/changer-espace";
pub const POLITIQUE_SECURITE: &str = "/web/direction/securite";
/// Socle 9, X8 : connexion avec un compte externe (direction).
pub const CONNEXION_EXTERNE: &str = "/web/direction/connexion-externe";
/// Mentions légales et page sur les données (pages publiques), réglées par la direction (`referentiel.gerer`).
pub const MENTIONS_REGLAGE: &str = "/web/direction/mentions-legales";
/// Espaces de travail des personnels (`espaces.utiliser`).
pub const DOCUMENTS: &str = "/web/documents";
/// Invitation en une fois des comptes en attente (`referentiel.gerer`, serveur : gestion des élèves).
pub const COMPTES_A_INVITER: &str = "/web/direction/invitations";
/// Confirmation des liens de responsabilité déclarés par l'établissement (tous les profils connectés).
pub const MES_LIENS: &str = "/web/mes-liens";
/// À-faire unifié (socle 29, lot P3) : familles et élèves majeurs.
pub const A_FAIRE: &str = "/web/a-faire";
/// Fiche de rentrée (socle 4, lot A8) : la famille y arrive par sa tâche de l'à-faire ; le secrétariat par le menu.
pub const FICHE_RENTREE: &str = "/web/fiche-rentree";
pub const FICHE_RENTREE_SECRETARIAT: &str = "/web/fiche-rentree/secretariat";
/// Demandes de changement (socle 4, A7) : la famille les dépose, le secrétariat décide.
pub const SIGNALER_CHANGEMENT: &str = "/web/signaler-changement";
pub const DEMANDES_FAMILLES: &str = "/web/demandes-familles";
/// Assurance, identifiants, décès, désaccord (socle 4, A9 et A10).
pub const SITUATIONS_ELEVE: &str = "/web/situations-eleve";
/// Files des personnels (socle 29, lot P4) : « Mes files » et supervision par nombres.
/// Socle 28 : mise en service, modules, activation des comptes, contrat avec la plateforme.
pub const MISE_EN_SERVICE: &str = "/web/direction/mise-en-service";
pub const MODULES: &str = "/web/direction/modules";
pub const ACTIVATION: &str = "/web/direction/activation";
/// Séance d'activation du professeur principal, et comparaison de ses propres notes pendant l'année de doublon.
pub const ACTIVATION_CLASSE: &str = "/web/activation-classe";
pub const COMPARER_MES_NOTES: &str = "/web/comparer-mes-notes";
pub const MON_CONTRAT: &str = "/web/direction/contrat";
pub const DOUBLON: &str = "/web/direction/doublon";
pub const SUPPORT: &str = "/web/support";
pub const ETAT_SERVICE: &str = "/web/etat-service";
pub const AIDE: &str = "/web/aide";
/// Socle 29 : régler son accueil, ses rappels, signaler un problème ; l'accueil proposé à chaque profil.
pub const MON_ACCUEIL: &str = "/web/mon-accueil";
pub const MES_RAPPELS: &str = "/web/mes-rappels";
pub const SIGNALER: &str = "/web/signaler";
pub const ACCUEILS: &str = "/web/direction/accueils";
pub const RETOURS: &str = "/web/direction/retours";
pub const MES_FILES: &str = "/web/mes-files";
pub const SUPERVISION_FILES: &str = "/web/supervision-files";
/// Recherche globale (socle 29, lot P5) et blocages anti-énumération (administrateur).
pub const RECHERCHE: &str = "/web/recherche";
pub const BLOCAGES_RECHERCHE: &str = "/web/blocages-recherche";
/// Demandes (socle N1, lot N1-4) : « Faire une demande » (porte unique), « Mes demandes », « Ma file », HSE, copies.
pub const DEMANDES: &str = "/web/demandes";
pub const MES_DEMANDES: &str = "/web/demandes/mes";
pub const MA_FILE: &str = "/web/demandes/file";
pub const DEMANDES_HSE: &str = "/web/demandes/hse";
pub const DEMANDES_COPIES: &str = "/web/demandes/copies";
pub const REMPLACEMENTS_SURVEILLANTS: &str = "/web/personnels/remplacements-surveillants";
/// Registre de santé et de sécurité au travail (personnel) et réglage des demandes (`demandes.parametrer`).
pub const REGISTRE_SST: &str = "/web/demandes/registre-sst";
pub const REGLAGES_DEMANDES: &str = "/web/demandes/reglages";
/// Protections (adresses à protéger, « ne pas solliciter ») : direction, le serveur reste juge.
pub const PROTECTIONS: &str = "/web/direction/protections";
/// Socle 27 : la rubrique mène au registre, aux durées, à l'analyse d'impact, aux demandes, aux violations et aux accès.
pub const PROTECTION_DONNEES: &str = "/web/rgpd";
pub const SIGNALER_INCIDENT_DONNEES: &str = "/web/incident";
pub const MES_DONNEES: &str = "/web/mes-donnees";
/// Fiches reliées (transverse « individu ») : `personnes.individu.relier` ; « Mes autres comptes » sous le compte.
pub const FICHES_RELIEES: &str = "/web/direction/fiches-reliees";
/// Fiches des personnes (socle 4, A2) : `personnes.gerer`.
pub const PERSONNES: &str = "/web/personnes";
/// Remettre un élève à l'accueil (socle 4, A5) : `accueil.remise`.
pub const REMISE_ELEVE: &str = "/web/accueil-remise";
/// Procurations temporaires (secrétariat : `remise.gerer` ; famille : la sienne) et cartes de retrait.
pub const PROCURATIONS: &str = "/web/procurations";
pub const CARTES_RETRAIT: &str = "/web/cartes-retrait";
pub const MES_PROCURATIONS: &str = "/web/famille/procurations";
pub const MES_COMPTES: &str = "/web/securite/mes-comptes";
pub const ROLES: &str = "/web/direction/roles";
pub const ROLES_NOUVEAU: &str = "/web/direction/roles/nouveau";
pub const ROLES_GROUPES: &str = "/web/direction/roles/groupes";
/// Inscriptions (S2-3) : personnel, réinscription famille, préinscription publique.
pub const INSCRIPTIONS: &str = "/web/inscriptions";
pub const REINSCRIPTION: &str = "/web/reinscription";
pub const PREINSCRIPTION: &str = "/web/preinscription";
/// Rendez-vous d'inscription et portes ouvertes, côté équipe.
pub const RENDEZ_VOUS_INSCRIPTION: &str = "/web/inscriptions/rendez-vous";
pub const PORTES_OUVERTES: &str = "/web/portes-ouvertes-equipe";
pub const INVITATIONS_EVENEMENTS: &str = "/web/invitations-evenements";
pub const PARTENARIATS: &str = "/web/partenariats";
pub const MES_PARTENARIATS: &str = "/web/mes-partenariats";
pub const NOTIFICATIONS: &str = "/web/notifications";
pub const CAMPAGNES: &str = "/web/campagnes";
/// Publications de l'établissement (socle 17, AN1b) : l'auteur compose, le destinataire lit le fil.
pub const PUBLICATIONS: &str = "/web/publications";
pub const INFORMATIONS: &str = "/web/informations";
pub const RENCONTRES: &str = "/web/rencontres";
pub const RENDEZ_VOUS: &str = "/web/rendez-vous";
/// Rendez-vous individuels (socle 19, AG4) : proposer, demander, choisir un créneau.
pub const MES_RENDEZ_VOUS: &str = "/web/mes-rendez-vous";
/// Campagnes de rendez-vous (AG5) : `agenda.campagnes.gerer`.
pub const CAMPAGNES_RDV: &str = "/web/campagnes-rendez-vous";
/// Socle 33 : « Aujourd'hui en visio » (rendez-vous à distance).
pub const VISIO: &str = "/web/visio";
/// Socle 30 : assistant IA (personnel) et ses réglages (`ia.parametrer`).
pub const ASSISTANT: &str = "/web/assistant";
pub const ASSISTANT_REGLAGES: &str = "/web/assistant/reglages";
pub const ASSISTANT_CONVERSATIONS: &str = "/web/assistant/conversations";
pub const ASSISTANT_DOCUMENTS: &str = "/web/assistant/documents";
pub const ASSISTANT_INCIDENTS: &str = "/web/assistant/incidents";
pub const ASSISTANT_JOURNAL: &str = "/web/assistant/journal";
pub const FORMULAIRES: &str = "/web/formulaires";
/// Socle 18 : moteur de formulaires (création par les personnels, réponse des familles et des élèves).
pub const FORMULAIRES_FRM: &str = "/web/frm";
pub const FORMULAIRES_A_REPONDRE: &str = "/web/frm/a-repondre";
/// Finances (S2-9) : comptabilité (personnel) et factures des payeurs (familles).
pub const COMPTABILITE: &str = "/web/comptabilite";
pub const GRILLES_TARIFAIRES: &str = "/web/comptabilite/grilles";
/// Socle 24 (F8) : réductions de fratrie, de personnel et autres.
pub const REDUCTIONS: &str = "/web/comptabilite/reductions";
pub const RESTAURATION: &str = "/web/restauration";
/// Socle 40 : self (R2), prévision (R3), gaspillage (R9), hygiène et comptes (R12).
pub const REPAS_SELF: &str = "/web/repas/self";
pub const REPAS_BADGES: &str = "/web/repas/badges";
pub const REPAS_PREVISION: &str = "/web/repas/prevision";
pub const REPAS_GASPILLAGE: &str = "/web/repas/gaspillage";
pub const REPAS_HYGIENE: &str = "/web/repas/hygiene";
pub const REPAS_COMPTES: &str = "/web/repas/comptes";
pub const MENUS_CUISINE: &str = "/web/repas/menus";
pub const MENUS_CANTINE: &str = "/web/menus-cantine";
/// Socle 40 (R4) : repas de son enfant (ou les siens) : compté, réservations, absences au self.
pub const REPAS_FAMILLE: &str = "/web/repas/famille";
/// Socle 5 (STR-100) : demande de changement d'enseignement ou de classe (famille, élève majeur).
pub const CHANGEMENT_ENSEIGNEMENT: &str = "/web/changement-enseignement";
/// Socle 5 (STR-100) : avis et décision sur les demandes de changement.
pub const DEMANDES_CHANGEMENT: &str = "/web/referentiel/demandes-changement";
pub const REGLAGES_RESTAURATION: &str = "/web/repas/reglages";
/// Socle 40 : inscriptions (R1), mois (R6), commensaux (R7), paniers (R8), repas du personnel.
pub const REPAS_INSCRIPTIONS: &str = "/web/repas/inscriptions";
pub const REPAS_MOIS: &str = "/web/repas/mois";
pub const REPAS_COMMENSAUX: &str = "/web/repas/commensaux";
pub const REPAS_PANIERS: &str = "/web/repas/paniers";
pub const REPAS_MON_REPAS: &str = "/web/repas/mon-repas";
/// Socle 48 : écritures comptables (droit `comptabilite.lire`, sans rôle par défaut).
pub const ECRITURES_COMPTABLES: &str = "/web/comptabilite/ecritures";
/// Socle 48 (CG-W1, CG-W2) : fournisseurs et achats (droits `fournisseurs.gerer`, `achats.*`).
pub const FOURNISSEURS: &str = "/web/comptabilite/fournisseurs";
pub const ACHATS: &str = "/web/comptabilite/achats";
pub const CONTRATS: &str = "/web/comptabilite/contrats";
pub const CATALOGUE_ACHATS: &str = "/web/comptabilite/catalogue-achats";
/// Socle 48 (CG-W3, CG-W4) : factures et paiements fournisseurs.
pub const FACTURES_FOURNISSEURS: &str = "/web/comptabilite/factures";
/// Socle 48 (CG20, CG21) : pièces entrantes (dépôt, lecture, validation).
pub const PIECES_ENTRANTES: &str = "/web/comptabilite/pieces";
pub const PAIEMENTS_FOURNISSEURS: &str = "/web/comptabilite/paiements";
/// Socle 48 (CG4b) : régie d'avances (droits `regie.gerer`, `regie.depenser`).
pub const REGIE_AVANCES: &str = "/web/comptabilite/regie";
/// Socle 48 (CG6b) : notes de frais des agents (droits `achats.demander`, `achats.valider`, `comptabilite.saisir`…).
pub const NOTES_FRAIS: &str = "/web/comptabilite/notes-frais";
pub const ACHATS_RECURRENTS: &str = "/web/comptabilite/recurrences";
/// Socle 48 (compléments) : contrôles, devises, analytique, dossier des procédures.
pub const COMPTA_COMPLEMENTS: &str = "/web/comptabilite/complements";
/// Socle 48 (CG7b) : trésorerie (droits `tresorerie.*`).
pub const TRESORERIE: &str = "/web/comptabilite/tresorerie";
/// Socle 25 (P1a à P1c) : caisse de guichet, enveloppes de l'accueil et remises de chèques (droits `facturation.*`).
pub const CAISSE_GUICHET: &str = "/web/comptabilite/caisse-guichet";
/// Socle 25 (P2 à P7) : prélèvements, mandats, incidents, plans d'apurement, recouvrement, remboursements (droit `facturation.lire`).
pub const PRELEVEMENTS: &str = "/web/prelevements";
pub const MANDATS: &str = "/web/mandats";
pub const INCIDENTS_PRELEVEMENT: &str = "/web/incidents-prelevement";
pub const PLANS_APUREMENT: &str = "/web/plans-apurement";
pub const RECOUVREMENT: &str = "/web/recouvrement";
pub const LOTS_REMBOURSEMENT: &str = "/web/lots-remboursement";
pub const MES_FACTURES: &str = "/web/mes-factures";
/// Socle 37 : orientation (droit `orientation.gerer`).
pub const ORIENTATION: &str = "/web/orientation";
/// Socle 37 : l'orientation vue par l'élève et par la famille.
pub const MON_ORIENTATION: &str = "/web/mon-orientation";
/// Socle 35 : avis du médecin sur un PAP (le serveur ne l'accepte que d'un médecin du cercle de soins).
pub const AVIS_PAP: &str = "/web/inclusion/avis";
/// Socle 23 : fiches de dialogue d'orientation (famille, élève, professeur principal, établissement).
pub const FICHES_DIALOGUE: &str = "/web/fiches-dialogue";
/// Socle 23, lot B11 : livret scolaire du lycée.
pub const LIVRET: &str = "/web/livret";
/// Socle 47 : pilotage (droit `pilotage.lire`).
pub const PILOTAGE: &str = "/web/pilotage";
pub const SIMULATEUR: &str = "/web/pilotage/simulateur";
/// Socle 47, §13.4 : chiffres figés publiés par la direction, lisibles par tous.
pub const ETABLISSEMENT_EN_CHIFFRES: &str = "/web/etablissement-en-chiffres";
/// Socle 47, §16 : sa propre activité, et elle seule.
pub const MON_ACTIVITE: &str = "/web/moi/activite";

/// Socle 26 : gestion des bourses (droit `bourses.gerer`).
pub const BOURSES: &str = "/web/bourses";
pub const MES_BOURSES: &str = "/web/mes-bourses";
pub const MA_COMMISSION: &str = "/web/ma-commission";
/// Socle 51 : unités post-bac et CPGE (droits `postbac.unites` ou `postbac.cpge`).
pub const POSTBAC: &str = "/web/postbac";
/// Socle 51 : colles du colleur (droit `cpge.colles`).
pub const MES_COLLES: &str = "/web/postbac/colles";
/// « Mon BTS » de l'étudiant (et des titulaires d'un étudiant mineur).
pub const MON_BTS: &str = "/web/postbac/mon-bts";
/// « Mon colloscope » de l'étudiant de CPGE.
pub const MON_COLLOSCOPE: &str = "/web/postbac/mon-colloscope";
pub const GUICHET_FINANCIER: &str = "/web/guichet";
pub const PAYEURS_ELEVE: &str = "/web/payeurs";
pub const COMPTES_DEBITEURS: &str = "/web/comptes-debiteurs";
pub const JOURNAL_FINANCIER: &str = "/web/journal-financier";
/// Socle 25 (P1d) : règlements, reçus et quittances (droit `paiements.lire`) ; l'espace famille est `/web/mes-recus`.
pub const REGLEMENTS: &str = "/web/reglements";
pub const PORTE_MONNAIE: &str = "/web/porte-monnaie";
pub const ATTESTATIONS: &str = "/web/attestations";
pub const REPARTITION_PAYEURS: &str = "/web/repartition-payeurs";
/// Élèves : liste `/web/eleves` (E9a), fiche hub `/web/eleves/{id}` (E9b), dossier 360° `/web/eleves/{id}/dossier` (S2-1).
pub const ELEVES: &str = "/web/eleves";
/// Qualité des fiches (E9d, E9e) : propositions de modification et doublons. Chemins disjoints de `/web/eleves`
/// (`lien_actif` fonctionne par préfixe) ; atteints depuis la liste des élèves, sans entrée de menu propre.
pub const FICHES_PROPOSITIONS: &str = "/web/fiches/propositions";
pub const MES_COORDONNEES: &str = "/web/mes-coordonnees";
/// Autorisations et consentements à signer (socle 18) : familles.
pub const AUTORISATIONS: &str = "/web/autorisations";
/// Autorisations demandées aux familles : direction (`autorisations.parametrer`).
pub const REGLAGES_AUTORISATIONS: &str = "/web/autorisations/reglages";
/// « Qui a consenti » et saisie papier ou guichet : secrétariat et direction (`autorisations.gerer`).
pub const SUIVI_AUTORISATIONS: &str = "/web/autorisations/suivi";
/// Cohérence accord ↔ usage (socle 18, FO5) : usages déclarés et écarts (`autorisations.gerer`).
pub const COHERENCE_ACCORDS: &str = "/web/autorisations/coherence";
pub const NOTIFICATIONS_RECUES: &str = "/web/mes-notifications";
pub const MES_INFORMATIONS: &str = "/web/mes-informations";
pub const FICHES_DOUBLONS: &str = "/web/fiches/doublons";
/// Fusion de fiches et réglages des champs (socle 2, E6 et E5) : mêmes écrans « Qualité des fiches ».
pub const FICHES_FUSIONS: &str = "/web/fiches/fusions";
pub const FICHES_REGLAGES: &str = "/web/fiches/reglages";
/// Suivi de la messagerie (socle 16) : atteints depuis la boîte de messages, sans entrée de menu propre.
pub const VISITEURS: &str = "/web/visiteurs";
pub const MAIN_COURANTE: &str = "/web/main-courante";
pub const SURETE: &str = "/web/surete";
pub const SIGNALER_DANGER: &str = "/web/signaler-danger";
pub const PORTAIL_SORTIES: &str = "/web/portail";
/// Règles de sortie par niveau et par régime (`sorties.gerer`).
pub const REGLES_SORTIE: &str = "/web/portail/regles";
/// Réglages de visio, suivi des élèves et internat (chaque bloc selon le droit).
pub const REGLAGES_DOMAINES: &str = "/web/parametres/domaines";
pub const ELEVE_INTROUVABLE: &str = "/web/eleve-introuvable";
pub const SORTIES_EXCEPTIONNELLES: &str = "/web/sorties-exceptionnelles";
pub const MESSAGES_BOITES: &str = "/web/messages/boites";
pub const MESSAGES_MODERATION: &str = "/web/messages/moderation";
pub const MESSAGES_NON_TRAITES: &str = "/web/messages/non-traites";
pub const MESSAGES_LIENS: &str = "/web/messages/liens-a-verifier";
pub const MESSAGERIE_PLAGE_CALME: &str = "/web/parametres/messagerie";
/// Ce que lit un responsable visé par une interdiction : atteint depuis l'alerte « Interdictions en cours » d'une fiche.
pub const RESPONSABLES_INTERDITS: &str = "/web/parametres/responsables-interdits";

fn entree(libelle: &str, href: &str, icone: NomIcone) -> EntreeNav {
    EntreeNav {
        libelle: libelle.into(),
        href: href.into(),
        icone,
        badge: None,
    }
}

/// FAC-253 : « Factures » n'est proposé à un élève que s'il a un compte à payer, ce que le serveur n'accorde qu'à un
/// élève majeur dont la désignation a pris effet.
pub fn avec_factures_majeur(mut entrees: Vec<EntreeNav>, a_un_compte: bool) -> Vec<EntreeNav> {
    if a_un_compte && !entrees.iter().any(|e| e.href == MES_FACTURES) {
        entrees.push(entree(
            "Factures (élève majeur)",
            MES_FACTURES,
            NomIcone::Annonce,
        ));
    }
    entrees
}

/// « Bourses » pour l'élève : seulement quand le serveur lui montre des dossiers (élève majeur), qu'il ait ou non un
/// compte de facturation.
pub fn avec_bourses_majeur(mut entrees: Vec<EntreeNav>, a_des_dossiers: bool) -> Vec<EntreeNav> {
    if a_des_dossiers && !entrees.iter().any(|e| e.href == MES_BOURSES) {
        entrees.push(entree(
            "Bourses (élève majeur)",
            MES_BOURSES,
            NomIcone::Salle,
        ));
    }
    entrees
}

/// « Mes informations » pour l'élève majeur : signaler une correction de sa propre fiche.
pub fn avec_informations_majeur(mut entrees: Vec<EntreeNav>, est_majeur: bool) -> Vec<EntreeNav> {
    if est_majeur && !entrees.iter().any(|e| e.href == MES_INFORMATIONS) {
        entrees.push(entree(
            "Mes informations (élève majeur)",
            MES_INFORMATIONS,
            NomIcone::Personne,
        ));
    }
    entrees
}

/// « Ma commission » : proposé au membre d'une commission de fonds (le serveur dit lesquels).
pub fn avec_ma_commission(mut entrees: Vec<EntreeNav>, est_membre: bool) -> Vec<EntreeNav> {
    if est_membre {
        entrees.push(entree("Ma commission", MA_COMMISSION, NomIcone::Personne));
    }
    entrees
}

/// « Mon BTS » : proposé à l'étudiant (et aux titulaires d'un étudiant mineur) qui a un dossier de BTS. Le serveur dit s'il
/// y en a un ; la page reste contrôlée par lui.
pub fn avec_mon_bts(mut entrees: Vec<EntreeNav>, a_un_dossier: bool) -> Vec<EntreeNav> {
    if a_un_dossier {
        entrees.push(entree("Mon BTS", MON_BTS, NomIcone::Ecole));
    }
    entrees
}

/// « Mon colloscope » : proposé seulement à l'étudiant qui a des colles ou un trinôme publiés.
pub fn avec_mon_colloscope(mut entrees: Vec<EntreeNav>, a_des_colles: bool) -> Vec<EntreeNav> {
    if a_des_colles {
        entrees.push(entree("Mon colloscope", MON_COLLOSCOPE, NomIcone::Ecole));
    }
    entrees
}

/// Entrées visibles pour le profil de base seul (avant la réponse du moteur de droits).
/// Ajoute « Inclusion » à la fin de la liste quand la sonde du serveur donne au moins une capacité (aucune entrée
/// tant qu'elle n'a pas répondu ou si elle échoue : rien n'est deviné).
pub fn avec_inclusion(mut entrees: Vec<EntreeNav>, acces: &AccesInclusion) -> Vec<EntreeNav> {
    if acces.a_une_entree() {
        entrees.push(entree("Inclusion", INCLUSION, NomIcone::Personne));
    }
    entrees
}

pub fn entrees(droits: Droits) -> Vec<EntreeNav> {
    entrees_avec_moteur(droits, &DroitsMoteur::default())
}

/// Entrées visibles pour le profil de base **et** les droits effectifs du moteur (rôles
/// paramétrés compris), dans l'ordre d'affichage. Le serveur revérifie chaque route.
pub fn entrees_avec_moteur(droits: Droits, moteur: &DroitsMoteur) -> Vec<EntreeNav> {
    let mut v = vec![entree("Aujourd'hui", ACCUEIL, NomIcone::Accueil)];
    // Socle 29 (P3) : la seule liste transverse de ce que la famille (ou l'élève) doit faire.
    if droits.portail_famille || droits.mes_absences {
        v.push(entree("À faire", A_FAIRE, NomIcone::Annonce));
    }
    // Socle 29 (P4) : les files dont on est membre (membres calculés côté serveur, qui reste juge). Proposées
    // à qui a un droit de file ; rien tant que le moteur de droits n'a pas répondu.
    if moteur.a("afaire.file.prendre")
        && (droits.trancher_justificatif
            || moteur.a("absences.justifier")
            || moteur.a("liens.suspendre")
            || moteur.a("responsables.protege.gerer"))
    {
        v.push(entree("Mes files", MES_FILES, NomIcone::Personne));
    }
    if droits.personnel && moteur.a("recherche.globale") {
        v.push(entree("Recherche", RECHERCHE, NomIcone::Personne));
    }
    // Socle 2 (E9a) : la liste des élèves, pour qui a l'annuaire. Le serveur reste juge du périmètre
    // (un professeur n'y voit que ses classes) et de chaque fiche.
    if droits.personnel && moteur.a("eleves.annuaire") {
        v.push(entree("Élèves", ELEVES, NomIcone::Personne));
    }
    if moteur.a("recherche.debloquer") {
        v.push(entree(
            "Recherches bloquées",
            BLOCAGES_RECHERCHE,
            NomIcone::Passkey,
        ));
    }
    // Socle 4 (A8) : ouvrir la campagne de fiche de rentrée et traiter les fiches reçues (le serveur revérifie).
    if droits.personnel && moteur.a("fiche_rentree.gerer") {
        v.push(entree(
            "Fiche de rentrée",
            FICHE_RENTREE_SECRETARIAT,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("dossier_admin.propositions.traiter") {
        v.push(entree(
            "Demandes des familles",
            DEMANDES_FAMILLES,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("personnes.gerer") {
        v.push(entree(
            "Situations et assurance",
            SITUATIONS_ELEVE,
            NomIcone::Personne,
        ));
    }
    if moteur.a("afaire.superviser") {
        v.push(entree(
            "Supervision des files",
            SUPERVISION_FILES,
            NomIcone::Salle,
        ));
    }
    // Demandes (N1-4) : la porte unique et « Mes demandes » sont ouvertes à tous les profils connectés ; « Ma file »,
    // HSE et copies au personnel (le serveur répond 403 à qui n'a ni file ni droit).
    v.push(entree("Faire une demande", DEMANDES, NomIcone::Messages));
    v.push(entree("Mes demandes", MES_DEMANDES, NomIcone::Annonce));
    if droits.personnel {
        v.push(entree("Ma file", MA_FILE, NomIcone::Personne));
        v.push(entree(
            "Heures supplémentaires",
            DEMANDES_HSE,
            NomIcone::Agenda,
        ));
        v.push(entree("Copies", DEMANDES_COPIES, NomIcone::Ecole));
        v.push(entree(
            "Remplacements de surveillants",
            REMPLACEMENTS_SURVEILLANTS,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Santé et sécurité au travail",
            REGISTRE_SST,
            NomIcone::Personne,
        ));
    }
    if moteur.a("demandes.parametrer") {
        v.push(entree(
            "Réglage des demandes",
            REGLAGES_DEMANDES,
            NomIcone::Messages,
        ));
    }
    if droits.personnel || droits.portail_famille || droits.mes_absences {
        v.push(entree("Mon agenda", MON_AGENDA, NomIcone::Agenda));
        v.push(entree("Réunions", REUNIONS, NomIcone::Agenda));
        v.push(entree(
            "Agenda dans mon calendrier",
            ABONNEMENT_AGENDA,
            NomIcone::Agenda,
        ));
    }
    if droits.portail_famille || droits.mes_absences || moteur.a("agenda.sessions.gerer") {
        v.push(entree(
            "Inscriptions aux séances",
            SESSIONS,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.a("agenda.programmes.lire") {
        v.push(entree(
            "Programmes d'interventions",
            PROGRAMMES_INTERVENTIONS,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.a("agenda.lire_structure") && moteur.a("edt.gerer") {
        v.push(entree("Créneau commun", CRENEAU_COMMUN, NomIcone::Agenda));
    }
    if droits.emploi_du_temps {
        v.push(entree("Emploi du temps", EMPLOI_DU_TEMPS, NomIcone::Agenda));
    }
    if droits.personnel {
        v.push(entree("EDT de la semaine", EDT_SEMAINE, NomIcone::Agenda));
    }
    if droits.personnel && moteur.a("edt.maintenant_lire") {
        v.push(entree("Où est… ?", OU_EST, NomIcone::Personne));
    }
    if droits.personnel && moteur.a("edt.demain_lire") {
        v.push(entree("Demain", EDT_DEMAIN, NomIcone::Agenda));
    }
    // Socle 10 : demandes des professeurs, file de l'adjoint, abonnement à un agenda (le serveur revérifie chaque route).
    if moteur.a("edt.demande_faire") {
        v.push(entree("Mes demandes d'EDT", EDT_DEMANDES, NomIcone::Agenda));
    }
    if moteur.a("edt.demande_traiter") {
        v.push(entree(
            "Demandes des professeurs",
            EDT_DEMANDES_FILE,
            NomIcone::Agenda,
        ));
    }
    if moteur.a("edt.voeux_saisir") {
        v.push(entree("Mes vœux d'EDT", EDT_VOEUX, NomIcone::Agenda));
    } else if moteur.a("edt.voeux_gerer") {
        v.push(entree("Vœux des professeurs", EDT_VOEUX, NomIcone::Agenda));
    }
    if moteur.a("edt.abonner") {
        v.push(entree(
            "EDT dans mon agenda",
            EDT_ABONNEMENTS,
            NomIcone::Agenda,
        ));
    }
    // Les élèves et les familles y arrivent depuis « Changements d'EDT ».
    if moteur.a("edt.choix_eleves") {
        v.push(entree(
            "Ateliers à inscription",
            EDT_ATELIERS,
            NomIcone::Agenda,
        ));
    }
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Changements d'EDT",
            CHANGEMENTS_EDT,
            NomIcone::Agenda,
        ));
    }
    if droits.faire_appel {
        v.push(entree("Appel", APPEL, NomIcone::Appel));
    }
    if droits.cahier_ecrire {
        v.push(entree("Cahier de textes", CAHIER, NomIcone::Annonce));
        v.push(entree("Continuité", CONTINUITE, NomIcone::Annonce));
        v.push(entree("Progressions", PROGRESSIONS, NomIcone::Annonce));
    }
    // Lot C8 : la direction lit la tenue des cahiers, vise, accorde les accès d'inspection, clôture et archive. Le serveur
    // revérifie chaque route ; l'inspecteur n'a pas d'entrée de menu (il arrive par le lien de son accès).
    if moteur.a("cahier.viser") {
        v.push(entree("Tenue et visa", TENUE_VISA, NomIcone::Annonce));
    }
    if moteur.a("cahier.acces_inspection") {
        v.push(entree(
            "Accès d'inspection",
            ACCES_INSPECTION,
            NomIcone::Annonce,
        ));
    }
    if moteur.a("cahier.exporter") || moteur.a("cahier.cloturer") {
        v.push(entree(
            "Archives du cahier",
            ARCHIVES_CAHIER,
            NomIcone::Annonce,
        ));
    }
    if droits.agenda {
        v.push(entree("Travail à faire", AGENDA, NomIcone::Agenda));
        v.push(entree("Mon cahier", MON_CAHIER, NomIcone::Annonce));
    }
    if droits.mes_classes {
        v.push(entree("Mes classes", MES_CLASSES, NomIcone::Ecole));
        v.push(entree("Tableau de l'école", ECOLE_TABLEAU, NomIcone::Ecole));
        v.push(entree("Appel de l'école", APPEL_ECOLE, NomIcone::Ecole));
        v.push(entree("Cahier journal", CAHIER_JOURNAL, NomIcone::Ecole));
        v.push(entree("Livret scolaire", LIVRET_ECOLE, NomIcone::Ecole));
        v.push(entree("Équipe de classe", EQUIPE_ECOLE, NomIcone::Ecole));
        v.push(entree("Photos de classe", PHOTOS_CLASSE, NomIcone::Ecole));
    }
    // La direction vise le cahier journal et le livret, et corrige l'appel : elle ouvre les mêmes écrans que le
    // professeur, sur toutes les classes.
    if !droits.mes_classes && droits.personnel && moteur.a("cahier.viser") {
        v.push(entree("Tableau de l'école", ECOLE_TABLEAU, NomIcone::Ecole));
        v.push(entree("Appel de l'école", APPEL_ECOLE, NomIcone::Ecole));
        v.push(entree("Cahier journal", CAHIER_JOURNAL, NomIcone::Ecole));
        v.push(entree("Livret scolaire", LIVRET_ECOLE, NomIcone::Ecole));
        v.push(entree("Photos de classe", PHOTOS_CLASSE, NomIcone::Ecole));
    }
    if droits.voir_classes {
        v.push(entree("Classes", CLASSES, NomIcone::Ecole));
    }
    // Écrans d'administration : proposés à qui gère le référentiel. La lecture (classes, effectifs)
    // reste accessible à tout le personnel par « Classes » ; l'adresse directe consulte sans écrire.
    if moteur.peut_gerer_referentiel() {
        v.push(entree("Référentiel", REFERENTIEL, NomIcone::Salle));
        v.push(entree(
            "Mentions légales",
            MENTIONS_REGLAGE,
            NomIcone::Ecole,
        ));
        v.push(entree(
            "Comptes à inviter",
            COMPTES_A_INVITER,
            NomIcone::Personne,
        ));
        v.push(entree("Réglages", REGLAGES_ETABLISSEMENT, NomIcone::Ecole));
        v.push(entree("Écoles", ECOLES, NomIcone::Ecole));
        if !droits.mes_classes {
            v.push(entree("Équipe de classe", EQUIPE_ECOLE, NomIcone::Ecole));
        }
        v.push(entree("ONDE et commune", ECOLE_COMMUNE, NomIcone::Ecole));
    }
    // Socle 28 : une seule entrée ; modules, comptes et contrat s'ouvrent depuis cet écran.
    if moteur.a_etablissement("mise_en_service.lire") {
        v.push(entree("Mise en service", MISE_EN_SERVICE, NomIcone::Ecole));
    }
    if moteur.a_etablissement("support.demander") {
        v.push(entree("Support ScolIA", SUPPORT, NomIcone::Messages));
    }
    // Socle 29 : accueil proposé à chaque profil, liens, postes partagés ; messages des utilisateurs.
    if moteur.a_etablissement("portail.modeles.gerer")
        || moteur.a_etablissement("portail.liens.gerer")
    {
        v.push(entree(
            "Accueils des utilisateurs",
            ACCUEILS,
            NomIcone::Accueil,
        ));
    }
    if moteur.a_etablissement("retours.traiter") {
        v.push(entree(
            "Messages des utilisateurs",
            RETOURS,
            NomIcone::Messages,
        ));
    }
    if droits.personnel && moteur.peut_gerer_referentiel() {
        v.push(entree("Sites et salles", SITES_SALLES, NomIcone::Salle));
    }
    if droits.trancher_justificatif {
        v.push(entree("Vie scolaire", VIE_SCOLAIRE, NomIcone::Personne));
    }
    if droits.trancher_justificatif
        || moteur.peut_verifier_appels()
        || moteur.peut_declarer_absence()
    {
        v.push(entree("Journée", JOURNEE, NomIcone::Agenda));
    }
    // Socle 12 (AS14b) : le serveur reste juge (`absences.lire_motif`, `absences.declarer`).
    if moteur.a("absences.lire_motif") {
        v.push(entree("Assiduité", ASSIDUITE, NomIcone::Personne));
    }
    if moteur.peut_declarer_absence() {
        v.push(entree("Accueil : élève", ACCUEIL_ELEVE, NomIcone::Personne));
    }
    // Socle 12 (AS7a) : billets d'entrée et retards.
    if moteur.a("localisation.poser") || moteur.a("appel.verifier") {
        v.push(entree(
            "Retards et billets",
            "/web/assiduite/retards",
            NomIcone::Agenda,
        ));
    }
    if moteur.a("notifications.parametrer") {
        v.push(entree(
            "Avis aux familles",
            REGLAGES_AVIS,
            NomIcone::Annonce,
        ));
    }
    for (droit, libelle, adresse) in [
        ("notifications.gerer", "Suivi des envois", SUIVI_ENVOIS),
        (
            "notifications.avis_voir",
            "Familles à prévenir",
            FAMILLES_A_PREVENIR,
        ),
        ("notifications.diffuser", "Messages à tous", MESSAGES_A_TOUS),
        (
            "notifications.urgence.declencher",
            "Alertes d'urgence",
            ALERTES_URGENCE,
        ),
    ] {
        if moteur.a(droit) {
            v.push(entree(libelle, adresse, NomIcone::Annonce));
        }
    }
    if moteur.peut_signaler_assiduite() {
        v.push(entree("Signalements", SIGNALEMENTS, NomIcone::Annonce));
    }
    // Socle 13 (D1) : le serveur reste juge ; la file suit le droit de traitement, la déclaration celui de déclarer.
    if droits.personnel && moteur.a("discipline.incidents.traiter") {
        v.push(entree("Discipline", DISCIPLINE, NomIcone::Personne));
    }
    if droits.personnel && moteur.a("incidents.declarer") {
        v.push(entree(
            "Déclarer un incident",
            DECLARER_INCIDENT,
            NomIcone::Annonce,
        ));
    }
    if droits.personnel && moteur.a("punitions.donner") {
        v.push(entree(
            "Donner une punition",
            DONNER_PUNITION,
            NomIcone::Annonce,
        ));
        v.push(entree("Mes punitions", MES_PUNITIONS, NomIcone::Personne));
    }
    if droits.personnel && moteur.a("discipline.observer") {
        v.push(entree(
            "Observations",
            OBSERVATIONS_DISCIPLINE,
            NomIcone::Personne,
        ));
    }
    let punitions = moteur.a("punitions.donner") || moteur.a("discipline.retenues.gerer");
    if droits.personnel && (punitions || moteur.a_etablissement("localisation.poser")) {
        v.push(entree(
            "Exclusions de cours",
            EXCLUSIONS_DISCIPLINE,
            NomIcone::Annonce,
        ));
    }
    if droits.personnel && punitions {
        v.push(entree(
            "Objets confisqués",
            CONFISCATIONS,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("discipline.gerer") {
        v.push(entree("Contestations", CONTESTATIONS, NomIcone::Annonce));
    }
    if droits.personnel && moteur.a("discipline.conseil.gerer") {
        v.push(entree(
            "Conseil de discipline",
            CONSEIL_DISCIPLINE,
            NomIcone::Ecole,
        ));
    }
    if droits.personnel && moteur.a("discipline.effacement.gerer") {
        v.push(entree(
            "Effacement et gels",
            EFFACEMENT_DISCIPLINE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel
        && (moteur.a("discipline.dossier.extraire") || moteur.a("discipline.archives.consulter"))
    {
        v.push(entree(
            "Droit d'accès et archives",
            ACCES_DISCIPLINE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("sanctions.prononcer") {
        v.push(entree(
            "Sanction hors ScolIA",
            SANCTION_EXTERNE,
            NomIcone::Annonce,
        ));
    }
    if droits.personnel && moteur.a("discipline.retenues.gerer") {
        v.push(entree(
            "Punitions à suivre",
            PUNITIONS_A_SUIVRE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel
        && (moteur.a("discipline.alertes.lire")
            || moteur.a("discipline.incidents.traiter")
            || moteur.a("discipline.observer")
            || moteur.a("discipline.parametrer"))
    {
        v.push(entree("Vigilance", VIGILANCE_DISCIPLINE, NomIcone::Annonce));
    }
    if droits.personnel
        && (moteur.a_etablissement("stages.lire")
            || moteur.a_etablissement("stages.periodes.gerer")
            || moteur.a_etablissement("stages.organismes.gerer")
            || moteur.a_etablissement("stages.parametrer"))
    {
        v.push(entree("Stages", STAGES, NomIcone::Ecole));
    }
    // Allocation de PFMP (socle 39, ST6) : gestionnaire, chef d'établissement, et responsable des stages (échéances).
    if droits.personnel
        && (moteur.a_etablissement("stages.allocation.gerer")
            || moteur.a_etablissement("stages.allocation.valider")
            || moteur.a_etablissement("stages.periodes.gerer"))
    {
        v.push(entree(
            "Allocation de PFMP",
            ALLOCATION_STAGES,
            NomIcone::Ecole,
        ));
    }
    // Le référent est un professeur : il ne tient souvent aucun droit d'établissement sur les stages.
    if droits.personnel && (moteur.a("appel.faire") || moteur.a_etablissement("stages.preparer")) {
        v.push(entree("Suivi des stages", SUIVI_STAGES, NomIcone::Ecole));
    }
    if droits.personnel && moteur.a("discipline.pilotage.lire") {
        v.push(entree(
            "Pilotage discipline",
            PILOTAGE_DISCIPLINE,
            NomIcone::Ecole,
        ));
    }
    if droits.personnel
        && (moteur.a("discipline.procedures.lire") || moteur.a("discipline.procedures.engager"))
    {
        v.push(entree("Procédures", PROCEDURES_DISCIPLINE, NomIcone::Ecole));
    }
    if droits.personnel && moteur.a("discipline.pieces.remettre") {
        v.push(entree(
            "Remises à suivre",
            REMISES_DISCIPLINE,
            NomIcone::Annonce,
        ));
    }
    if droits.personnel && moteur.a("discipline.retenues.gerer") {
        v.push(entree("Retenues", PLANNING_RETENUES, NomIcone::Agenda));
    }
    if droits.personnel && moteur.a("discipline.execution.suivre") {
        v.push(entree(
            "Exécution des sanctions",
            EXECUTION_DISCIPLINE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("discipline.eleves.remettre") {
        v.push(entree(
            "Accueil et accès",
            ACCUEIL_DISCIPLINE,
            NomIcone::Ecole,
        ));
    }
    if droits.personnel && moteur.a("discipline.suivi.gerer") {
        v.push(entree(
            "Suivi éducatif",
            SUIVIS_DISCIPLINE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("discipline.commission.gerer") {
        v.push(entree(
            "Commission éducative",
            COMMISSION_DISCIPLINE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("discipline.harcelement.gerer") {
        v.push(entree(
            "Harcèlement",
            HARCELEMENT_DISCIPLINE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a_etablissement("personnels.confidentiel.gerer") {
        v.push(entree(
            "Honorabilité",
            ADRESSE_HONORABILITE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a_etablissement("eleves.exporter") {
        v.push(entree(
            "Listes aux mairies",
            ADRESSE_LISTES_MAIRIE,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Constat d'effectifs",
            ADRESSE_CONSTAT_EFFECTIFS,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a_etablissement("personnes.gerer") {
        v.push(entree(
            "Professions des responsables",
            ADRESSE_PROFESSIONS,
            NomIcone::Personne,
        ));
    }
    if droits.personnel
        && (moteur.a_etablissement("batiment.lire") || moteur.a_etablissement("batiment.gerer"))
    {
        v.push(entree(
            "Registre d'accessibilité",
            ADRESSE_ACCESSIBILITE,
            NomIcone::Personne,
        ));
    }
    // Prévention : la désignation sur une campagne ouvre la page sans droit particulier, le serveur filtre.
    if droits.personnel {
        v.push(entree("Prévention", ADRESSE_PREVENTION, NomIcone::Personne));
    }
    if droits.portail_famille {
        v.push(entree(
            "Prévention",
            ADRESSE_MA_PREVENTION,
            NomIcone::Personne,
        ));
    }
    // Inclusion (C7) : l'AESH n'a aucun droit propre, ses élèves viennent de son affectation.
    if droits.profil_de_base {
        v.push(entree(
            "Élèves accompagnés",
            CAHIER_AESH,
            NomIcone::Personne,
        ));
    }
    // Évaluations : personnel qui lit ou saisit des notes (moteur), familles, élèves.
    if (droits.personnel && (moteur.a("notes.saisir") || moteur.a("notes.lire")))
        || droits.portail_famille
        || droits.mes_absences
    {
        v.push(entree("Évaluations", EVALUATIONS, NomIcone::Ecole));
    }
    if droits.personnel
        && (moteur.a("conseils.planifier")
            || moteur.a("conseils.preparer")
            || moteur.a("conseils.tenir"))
    {
        v.push(entree(
            "Conseils de classe",
            CONSEILS_CLASSE,
            NomIcone::Agenda,
        ));
    }
    // Socle 21 (V10) : le serveur reste juge (direction reconnue à `periodes.verrouiller`, professeur limité à ses groupes).
    if droits.personnel && moteur.a("periodes.verrouiller") {
        v.push(entree(
            "Pilotage des notes",
            PILOTAGE_EVALUATIONS,
            NomIcone::Ecole,
        ));
        v.push(entree("Fin de période", FIN_DE_PERIODE, NomIcone::Agenda));
        v.push(entree(
            "Corrections après l'arrêt",
            CORRECTIONS_NOTES,
            NomIcone::Annonce,
        ));
        v.push(entree(
            "Contrôle du baccalauréat",
            CONTROLE_BAC,
            NomIcone::Ecole,
        ));
    }
    // Socle 21 (V16) : moyennes attendues des enseignements externes, direction et secrétariat (le serveur juge).
    if droits.personnel && (moteur.a("periodes.verrouiller") || moteur.a("livrets.exporter")) {
        v.push(entree(
            "Enseignements externes",
            ENSEIGNEMENTS_EXTERNES,
            NomIcone::Ecole,
        ));
        v.push(entree(
            "Bulletins du logiciel tiers",
            BULLETINS_TIERS,
            NomIcone::Ecole,
        ));
    }
    // Socle 21 (V15) : le serveur reste juge ; la programmation est réservée à `bulletins.publier`.
    if droits.personnel && (moteur.a("bulletins.publier") || moteur.a("livrets.exporter")) {
        v.push(entree(
            "Secrétariat des bulletins",
            SECRETARIAT_BULLETINS,
            NomIcone::Ecole,
        ));
        // Le guichet lit les personnes liées à l'élève : il exige aussi `responsables.lire` (le serveur reste juge).
        if moteur.a("responsables.lire") {
            v.push(entree(
                "Guichet des bulletins",
                GUICHET_BULLETINS,
                NomIcone::Ecole,
            ));
        }
    }
    if droits.personnel && (moteur.a("notes.saisir") || moteur.a("notes.lire")) {
        v.push(entree("Appréciations", APPRECIATIONS, NomIcone::Ecole));
        v.push(entree(
            "Demandes de révision",
            REVISIONS_NOTES,
            NomIcone::Annonce,
        ));
        v.push(entree("Barème détaillé", BAREME_DETAILLE, NomIcone::Ecole));
        v.push(entree(
            "Évaluations communes",
            EVALUATIONS_COMMUNES,
            NomIcone::Ecole,
        ));
    }
    // Socle 22 (C1) : seules les entrées de gestion ont un lien de menu ; la lecture s'atteint depuis l'écran.
    if droits.personnel
        && (moteur.a("competences.referentiels_gerer") || moteur.a("competences.parametrer"))
    {
        v.push(entree(
            "Référentiels de compétences",
            COMPETENCES,
            NomIcone::Ecole,
        ));
    }
    // Socle 22 (C2, C3a) : positionner les élèves et poser les synthèses, pour qui peut évaluer.
    if droits.personnel && moteur.a("competences.evaluer") {
        v.push(entree(
            "Compétences des élèves",
            COMPETENCES_ELEVES,
            NomIcone::Ecole,
        ));
    }
    if droits.personnel && moteur.a("exports.officiels") {
        v.push(entree(
            "Pré-contrôle LSU",
            PRE_CONTROLE_LSU,
            NomIcone::Ecole,
        ));
    }
    if droits.personnel && moteur.a("competences.evaluer") {
        v.push(entree(
            "Saisie des compétences",
            SAISIE_COMPETENCES,
            NomIcone::Ecole,
        ));
        v.push(entree("Projets de l'année", PROJETS_ANNEE, NomIcone::Ecole));
    }
    if droits.personnel
        && (moteur.a("competences.attestations_saisir")
            || moteur.a("competences.attestations_corriger"))
    {
        v.push(entree(
            "Attestations des élèves",
            ATTESTATIONS_ELEVES,
            NomIcone::Ecole,
        ));
    }
    if moteur.peut_lire_sante() {
        v.push(entree("Infirmerie", INFIRMERIE, NomIcone::Personne));
    }
    if moteur.peut_lire_sante() || moteur.a("sante.module.lire") {
        v.push(entree("PAI", PAI, NomIcone::Personne));
        v.push(entree(
            "Trousses et protocoles",
            TROUSSES_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.peut_lire_sante() || moteur.a("sante.module.lire") || moteur.a("inscriptions.gerer") {
        v.push(entree(
            "Situations sanitaires",
            CRISES_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.peut_lire_sante()
        || moteur.a("sante.module.gerer")
        || moteur.a("sante.module.attester")
    {
        v.push(entree(
            "Conservation santé",
            CONSERVATION_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.peut_lire_sante()
        || moteur.peut_saisir_sante()
        || moteur.peut_gerer_accompagnement()
        || moteur.peut_lire_amenagements()
    {
        v.push(entree(
            "Consignes de santé",
            CONSIGNES_SANTE,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Inaptitudes à l'EPS",
            INAPTITUDES_EPS,
            NomIcone::Personne,
        ));
    }
    if moteur.peut_envoyer_sante()
        || moteur.a("sante.premiers_secours")
        || moteur.peut_saisir_registre_sante()
        || moteur.peut_lire_mouvements_sante()
    {
        v.push(entree(
            "Envois à l'infirmerie",
            MOUVEMENTS_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.a("sante.registre.lire") || moteur.a("sante.mouvements.lire") {
        v.push(entree(
            "Accidents d'élèves",
            ACCIDENTS_ELEVES,
            NomIcone::Personne,
        ));
    }
    if moteur.a("sante.urgence.ouvrir") {
        v.push(entree(
            "Fiche d'urgence d'un élève",
            URGENCE_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.a("sante.journal.lire") {
        v.push(entree(
            "Journal des accès santé",
            JOURNAL_SANTE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && (moteur.a("sante.cercle.gerer") || moteur.peut_lire_sante()) {
        v.push(entree(
            "Messagerie de l'infirmerie",
            MESSAGERIE_SANTE,
            NomIcone::Personne,
        ));
    }
    if droits.mes_absences {
        v.push(entree(
            "Qui voit ma santé",
            MAJORITE_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.a("sante.module.lire") {
        v.push(entree(
            "Ouverture du module santé",
            MODULE_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.peut_lire_registre_sante() || moteur.peut_fermer_infirmerie() {
        v.push(entree(
            "Registre de l'infirmerie",
            REGISTRE_SANTE,
            NomIcone::Personne,
        ));
    }
    if moteur.peut_lire_amenagements() || moteur.peut_lire_contraintes() {
        v.push(entree("Aménagements", AMENAGEMENTS, NomIcone::Ecole));
    }
    if droits.portail_famille || droits.mes_absences {
        v.push(entree("Absences", ABSENCES, NomIcone::Personne));
        v.push(entree("Discipline", PROCEDURE_FAMILLE, NomIcone::Ecole));
    }
    if moteur.peut_gerer_edt() {
        v.push(entree("Cours (EDT)", EDT_COURS, NomIcone::Agenda));
        v.push(entree("Remplacements", REMPLACEMENTS, NomIcone::Personne));
    }
    if droits.personnel && moteur.peut_lire_publications_edt() {
        v.push(entree("Publication EDT", PUBLICATION_EDT, NomIcone::Agenda));
    }
    if droits.personnel {
        v.push(entree("Délégations", DELEGATIONS, NomIcone::Passkey));
        v.push(entree(
            "Signaler un harcèlement",
            SIGNALER_HARCELEMENT,
            NomIcone::Personne,
        ));
    }
    if droits.personnel {
        v.push(entree(
            "Annuaire du personnel",
            ANNUAIRE_PERSONNEL,
            NomIcone::Personne,
        ));
        v.push(entree("Qui appeler ?", QUI_APPELER, NomIcone::Personne));
        v.push(entree("Anniversaires", ANNIVERSAIRES, NomIcone::Personne));
        v.push(entree(
            "Calendrier de l'année",
            CALENDRIER_ANNEE,
            NomIcone::Salle,
        ));
        v.push(entree("Organigramme", ORGANIGRAMME, NomIcone::Personne));
        v.push(entree(
            "Planning de service",
            PLANNING_SERVICE,
            NomIcone::Agenda,
        ));
        if moteur.peut_gerer_personnels() {
            v.push(entree("Suivi des agents", SUIVI_AGENTS, NomIcone::Personne));
        }
        v.push(entree("Missions", MISSIONS_PERSONNEL, NomIcone::Personne));
        v.push(entree(
            "Mon espace",
            MON_ESPACE_PERSONNEL,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Mon espace salarié",
            MON_ESPACE_SALARIE,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Mes variables de paie",
            MES_VARIABLES_PAIE,
            NomIcone::Agenda,
        ));
        v.push(entree(
            "Mes bulletins de paie",
            MES_BULLETINS_PAIE,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.peut_voir_montants_paie() {
        v.push(entree("Recette de la paie", RECETTE_PAIE, NomIcone::Agenda));
    }
    if droits.personnel && (moteur.peut_recruter_rh() || moteur.peut_gerer_dossiers_rh()) {
        v.push(entree("Recrutement RH", RECRUTEMENT_RH, NomIcone::Personne));
    }
    if droits.personnel && (moteur.peut_gerer_entretiens_rh() || moteur.peut_gerer_formation_rh()) {
        v.push(entree("Entretiens RH", ENTRETIENS_RH, NomIcone::Personne));
    }
    if droits.personnel && (moteur.peut_generer_dsn() || moteur.peut_deposer_dsn()) {
        v.push(entree("DSN", DSN_PAIE, NomIcone::Agenda));
    }
    if droits.personnel && moteur.a("paie.payer") {
        v.push(entree(
            "Paiement des organismes",
            ORGANISMES_PAIE,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel
        && [
            "rh.parametrer",
            "rh.dossier.lire",
            "rh.dossier.gerer",
            "rh.rapports",
            "rh.sst.gerer",
            "paie.variables.gerer",
            "paie.iban.valider",
        ]
        .iter()
        .any(|a| moteur.a(a))
    {
        v.push(entree(
            "Garanties du personnel",
            GARANTIES_PAIE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && (moteur.peut_lire_calculs_paie() || moteur.peut_calculer_paie()) {
        v.push(entree(
            "Arrêts et congés payés (paie)",
            CONGES_ARRETS_PAIE,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.peut_lire_calculs_paie() {
        v.push(entree(
            "Consulter un bulletin (paie)",
            BULLETINS_DIRECTION_PAIE,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && (moteur.peut_gerer_variables_paie() || moteur.peut_arreter_paie()) {
        v.push(entree(
            "Variables de paie",
            VARIABLES_PAIE,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && (moteur.peut_gerer_temps_rh() || moteur.peut_valider_temps_rh()) {
        v.push(entree("Temps de travail RH", TEMPS_RH, NomIcone::Agenda));
    }
    if droits.personnel && moteur.peut_gerer_temps_rh() {
        v.push(entree(
            "Congés et compteurs RH",
            COMPTEURS_RH,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.peut_lire_salaries_rh() {
        v.push(entree(
            "Salariés et contrats",
            SALARIES_RH,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.peut_lire_echeances_rh() {
        v.push(entree("Échéances RH", ECHEANCES_RH, NomIcone::Agenda));
    }
    if droits.personnel && moteur.peut_voir_montants_paie() {
        v.push(entree("Calculs de paie", CALCULS_PAIE, NomIcone::Agenda));
    }
    if droits.personnel && (moteur.a("paie.payer") || moteur.a("paie.iban.valider")) {
        v.push(entree(
            "Virement des salaires",
            VIREMENTS_PAIE,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.peut_parametrer_paie() {
        v.push(entree("Taux de paie", TAUX_PAIE, NomIcone::Agenda));
    }
    if droits.personnel && moteur.peut_parametrer_paie() {
        v.push(entree("Campagne de paie", CAMPAGNE_PAIE, NomIcone::Agenda));
    }
    if droits.personnel && moteur.peut_gerer_sst() {
        v.push(entree(
            "Santé et sécurité",
            SANTE_SECURITE_RH,
            NomIcone::Personne,
        ));
    }
    if droits.personnel
        && [
            "rh.rapports",
            "paie.lire_agrege",
            "paie.lire_remunerations",
            "paie.remunerations.gerer",
        ]
        .iter()
        .any(|a| moteur.a(a))
    {
        v.push(entree("Rapports RH", RAPPORTS_RH, NomIcone::Personne));
    }
    if droits.personnel && (moteur.a("rh.regime.lire") || moteur.a("rh.regime.confirmer")) {
        v.push(entree(
            "Régimes des engagements",
            REGIMES_RH,
            NomIcone::Personne,
        ));
    }
    if droits.personnel
        && [
            "rh.payeur.parametrer",
            "rh.etats.exporter",
            "rh.etat.arreter",
        ]
        .iter()
        .any(|a| moteur.a(a))
    {
        v.push(entree(
            "États aux payeurs",
            ETATS_PAYEURS_RH,
            NomIcone::Agenda,
        ));
    }
    // Menu : le seul gestionnaire ; la lecture par `rh.dossier.lire` reste possible par l'adresse.
    if droits.personnel && moteur.a("rh.public.gerer") {
        v.push(entree(
            "Contrats publics",
            SUIVIS_PUBLICS_RH,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("rh.collectivite.gerer") {
        v.push(entree(
            "Agents de la collectivité",
            COLLECTIVITE_RH,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.peut_gerer_types_mission() {
        v.push(entree(
            "Types de mission",
            TYPES_MISSION_PERSONNEL,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.peut_gerer_equipes() {
        v.push(entree("Équipes", EQUIPES_PERSONNEL, NomIcone::Personne));
    }
    if droits.personnel {
        v.push(entree("Mes services", MES_SERVICES, NomIcone::Agenda));
        v.push(entree(
            "Services d'enseignement",
            SERVICES_PERSONNEL,
            NomIcone::Ecole,
        ));
    }
    if droits.personnel && moteur.peut_gerer_services() {
        v.push(entree(
            "Répartition N+1",
            REPARTITION_PERSONNEL,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && (moteur.peut_habiliter_signature() || moteur.peut_gerer_delegations()) {
        v.push(entree(
            "Pouvoirs de signature",
            POUVOIRS_SIGNATURE,
            NomIcone::Passkey,
        ));
    }
    if droits.personnel && moteur.peut_revoir_acces() {
        v.push(entree(
            "Revue des accès",
            REVUE_ACCES_PERSONNEL,
            NomIcone::Passkey,
        ));
    }
    if droits.personnel && moteur.peut_ouvrir_acces_temporaire() {
        v.push(entree("Visites", VISITES, NomIcone::Personne));
    }
    if droits.personnel && moteur.peut_recueillir_voeux() {
        v.push(entree(
            "Préparer l'année suivante",
            PREPARATION_ANNEE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.peut_gerer_service_du() {
        v.push(entree(
            "Service des enseignants",
            SERVICES_DUS,
            NomIcone::Personne,
        ));
    }
    // Coffre de documents (socle 7, D12c) : chacun y retrouve ce qui lui est mis à disposition.
    if droits.personnel || droits.portail_famille || droits.mes_absences {
        v.push(entree("Mes documents", MES_DOCUMENTS, NomIcone::Messages));
        v.push(entree("Signatures", SIGNATURES, NomIcone::Messages));
    }
    // Espaces de travail des personnels (socle 32) : fichiers personnels et partagés.
    if droits.personnel && moteur.a("espaces.utiliser") {
        v.push(entree("Documents", DOCUMENTS, NomIcone::Messages));
    }
    if droits.personnel && moteur.a("documents.deposer") {
        v.push(entree(
            "Classer des scans",
            CLASSEMENT_SCANS,
            NomIcone::Messages,
        ));
    }
    // Registre du courrier (socle 7, D12) : visible de qui tient le registre ; « Mon courrier » s'ouvre par le lien.
    if droits.personnel && moteur.peut_gerer_courrier() {
        v.push(entree("Courrier", REGISTRE_COURRIER, NomIcone::Messages));
    }
    if droits.personnel && moteur.peut_parametrer_documents() {
        v.push(entree(
            "Style des documents",
            IDENTITE_DOCUMENTS,
            NomIcone::Messages,
        ));
    }
    if droits.personnel
        && (moteur.a("documents.pieces.demander") || moteur.a("documents.pieces.controler"))
    {
        v.push(entree(
            "Pièces demandées",
            PIECES_DEMANDEES,
            NomIcone::Messages,
        ));
    }
    if droits.personnel
        && crate::modules::documents_suivi::DROITS
            .iter()
            .any(|d| moteur.a(d))
    {
        v.push(entree(
            "Suivi des documents",
            SUIVI_DOCUMENTS,
            NomIcone::Messages,
        ));
    }
    // Courriers et listes : le serveur ne propose à chacun que ce qu'il peut produire.
    if droits.personnel && moteur.peut_produire_courriers() {
        v.push(entree("Courriers et listes", COURRIERS, NomIcone::Messages));
    }
    if droits.personnel && moteur.peut_tenir_parcours() {
        v.push(entree(
            "Certificats de parcours",
            PARCOURS,
            NomIcone::Messages,
        ));
    }
    if droits.personnel && moteur.peut_imprimer_trombinoscope() {
        v.push(entree(
            "Trombinoscope, cartes et fiches",
            IMPRIMES,
            NomIcone::Messages,
        ));
    }
    if droits.personnel || droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Découverte des spécialités",
            SPECIALITES,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel || droits.portail_famille {
        v.push(entree(
            "Répartition des classes",
            REPARTITION,
            NomIcone::Personne,
        ));
    }
    if droits.personnel {
        v.push(entree(
            "Enseignements transversaux",
            TRANSVERSAUX,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.a("automatismes.lire") {
        v.push(entree("Automatismes", AUTOMATISMES, NomIcone::Agenda));
    }
    if droits.personnel && moteur.peut_lire_periscolaire() {
        v.push(entree("Périscolaire", PERISCOLAIRE, NomIcone::Agenda));
        v.push(entree("Hors cours ce soir", HORS_COURS, NomIcone::Agenda));
    }
    if droits.personnel && moteur.peut_gerer_periscolaire() && moteur.peut_gerer_facturation() {
        v.push(entree(
            "Facturation périscolaire",
            FACTURATION_PERISCOLAIRE,
            NomIcone::Agenda,
        ));
    }
    // PS4 : direction, vie scolaire et professeurs (le serveur limite un encadrant à ses équipes).
    if droits.personnel && (moteur.peut_lire_periscolaire() || moteur.a("notes.saisir")) {
        v.push(entree(
            "Association sportive",
            ASSOCIATION_SPORTIVE,
            NomIcone::Agenda,
        ));
    }
    if droits.personnel && moteur.peut_lire_transports() {
        v.push(entree("Transports", TRANSPORTS, NomIcone::Agenda));
    }
    // Absences des personnels (socle 15, A11) : le serveur reste juge de chaque route.
    if droits.personnel {
        v.push(entree(
            "Mes absences",
            MES_ABSENCES_PERSONNEL,
            NomIcone::Agenda,
        ));
        v.push(entree(
            "Mes remplacements",
            MES_REMPLACEMENTS,
            NomIcone::Personne,
        ));
    }
    if moteur.a("personnels.absences.valider") || moteur.a("personnels.absences.instruire") {
        v.push(entree(
            "Absences à instruire",
            FILES_ABSENCES_PERSONNEL,
            NomIcone::Annonce,
        ));
    }
    if moteur.a("personnels.absences.conserver") {
        v.push(entree(
            "Conservation des absences",
            CONSERVATION_ABSENCES,
            NomIcone::Horloge,
        ));
    }
    if moteur.a("personnels.absences.signaler") {
        v.push(entree(
            "Signaler une absence",
            SIGNALER_ABSENCE,
            NomIcone::Annonce,
        ));
    }
    if moteur.a("personnels.absences.lire_organisation")
        || moteur.a("personnels.absences.lire_nature")
    {
        v.push(entree("Remplacements du jour", CE_MATIN, NomIcone::Horloge));
    }
    // Heures, états, remplacement de courte durée, paramétrage (A11d à A11f) : selon le moteur de droits.
    if ["valider", "lire", "exporter", "signer"]
        .iter()
        .any(|a| moteur.a(&format!("personnels.heures.{a}")))
        || moteur.a("personnels.paie.absences")
    {
        v.push(entree("Heures et états", ETATS_HEURES, NomIcone::Horloge));
    }
    if moteur.a("personnels.rcd.gerer") || moteur.a("personnels.rcd.remontee") {
        v.push(entree("Plan de remplacement", RCD, NomIcone::Ecole));
    }
    if moteur.a("personnels.absences.valider") || moteur.a("personnels.absences.lire_nature") {
        v.push(entree("Rattrapages", RATTRAPAGES, NomIcone::Horloge));
    }
    if moteur.a("personnels.greve.gerer") || moteur.a("personnels.absences.lire_nature") {
        v.push(entree("Grève et crise", GREVES, NomIcone::Annonce));
    }
    if moteur.a("examens.session_gerer") || moteur.a("examens.parametrer") {
        v.push(entree("Examens", EXAMENS, NomIcone::Ecole));
    }
    if droits.personnel {
        v.push(entree(
            "Mes surveillances d'examen",
            EXAMENS_MES_SURVEILLANCES,
            NomIcone::Horloge,
        ));
    }
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Convocations aux examens",
            EXAMENS_MES_CONVOCATIONS,
            NomIcone::Ecole,
        ));
    }
    if moteur.a("personnels.absences.parametrer") {
        v.push(entree(
            "Réglages des absences",
            PARAMETRAGE_ABSENCES,
            NomIcone::Passkey,
        ));
    }
    // Communication (S2-8) : la famille réserve ses rendez-vous et signe ses formulaires (un
    // élève majeur signe lui-même) ; l'enseignant voit ses rendez-vous ; le personnel gère
    // campagnes, rencontres et formulaires selon les droits effectifs du moteur.
    if droits.portail_famille || droits.mes_classes {
        v.push(entree("Rendez-vous", RENDEZ_VOUS, NomIcone::Agenda));
    }
    if droits.portail_famille || droits.personnel {
        v.push(entree("Mes rendez-vous", MES_RENDEZ_VOUS, NomIcone::Agenda));
    }
    if droits.personnel && moteur.a("agenda.campagnes.gerer") {
        v.push(entree(
            "Campagnes de rendez-vous",
            CAMPAGNES_RDV,
            NomIcone::Agenda,
        ));
    }
    // Visio (socle 33) : cours, rendez-vous et appels, pour les personnels, les familles et les élèves.
    if droits.personnel || droits.portail_famille || droits.mes_absences {
        v.push(entree("Visio", VISIO, NomIcone::Agenda));
    }
    if droits.portail_famille || droits.mes_absences || moteur.peut_gerer_formulaires() {
        v.push(entree(
            "Autorisations et consentements",
            FORMULAIRES,
            NomIcone::Annonce,
        ));
    }
    // Socle 18 : créer et suivre des formulaires (le serveur borne l'audience selon la portée) ; la famille et l'élève
    // répondent depuis « Formulaires à remplir ».
    if moteur.a("formulaires.creer")
        || moteur.a("formulaires.valider")
        || moteur.a_etablissement("formulaires.gerer")
    {
        v.push(entree(
            "Créer un formulaire",
            FORMULAIRES_FRM,
            NomIcone::Annonce,
        ));
    }
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Formulaires à remplir",
            FORMULAIRES_A_REPONDRE,
            NomIcone::Annonce,
        ));
    }
    if moteur.peut_lancer_campagne() {
        v.push(entree("Campagnes", CAMPAGNES, NomIcone::Annonce));
    }
    if moteur.peut_publier() {
        v.push(entree("Publications", PUBLICATIONS, NomIcone::Annonce));
    }
    // Les personnels y lisent leurs notes de service.
    if droits.portail_famille || droits.mes_absences || droits.personnel {
        v.push(entree("Informations", INFORMATIONS, NomIcone::Annonce));
    }
    if moteur.peut_gerer_rencontres() {
        v.push(entree("Rencontres", RENCONTRES, NomIcone::Agenda));
    }
    if droits.portail_famille {
        v.push(entree("Santé", SANTE_ENFANT, NomIcone::Personne));
        v.push(entree("Activités", ACTIVITES_ENFANT, NomIcone::Agenda));
        v.push(entree(
            "Signaler un changement",
            SIGNALER_CHANGEMENT,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Procuration temporaire",
            MES_PROCURATIONS,
            NomIcone::Personne,
        ));
    }
    // Socle 42 : la liste minimale des sorties est ouverte au personnel (`voyages.annuaire`) ; les
    // familles et les élèves voient les sorties où l'enfant est inscrit.
    if moteur.a("voyages.annuaire") || droits.portail_famille || droits.mes_absences {
        v.push(entree("Sorties", VOYAGES, NomIcone::Agenda));
    }
    if droits.personnel && moteur.a("voyages.reprise") {
        v.push(entree(
            "Reprise des séjours",
            VOYAGES_REPRISE,
            NomIcone::Agenda,
        ));
    }
    // Socle 18 : autorisations que la famille (ou le majeur) signe, dont la sortie d'internat.
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Autorisations à signer",
            AUTORISATIONS,
            NomIcone::Messages,
        ));
    }
    if droits.personnel && moteur.a("autorisations.gerer") {
        v.push(entree(
            "Suivi des autorisations",
            SUIVI_AUTORISATIONS,
            NomIcone::Messages,
        ));
        v.push(entree(
            "Cohérence des accords",
            COHERENCE_ACCORDS,
            NomIcone::Messages,
        ));
    }
    if droits.personnel && moteur.a("autorisations.parametrer") {
        v.push(entree(
            "Autorisations des familles",
            REGLAGES_AUTORISATIONS,
            NomIcone::Messages,
        ));
    }
    // Socle 41 : appels de la nuit à l'internat.
    if moteur.a("internat.lire") || moteur.a("internat.appel") {
        v.push(entree("Internat", INTERNAT, NomIcone::Ecole));
    }
    if droits.portail_famille {
        v.push(entree(
            "Internat de mon enfant",
            INTERNAT_FAMILLE,
            NomIcone::Ecole,
        ));
    }
    // Socle 44 : tout le personnel signale un problème ; le gestionnaire voit l'inventaire (le serveur reste juge).
    if moteur.a("agenda.lieux.lire") {
        v.push(entree("Salles", SALLES, NomIcone::Salle));
        v.push(entree("Matériel", MATERIEL, NomIcone::Ecole));
        v.push(entree("Clés et casiers", CLES_CASIERS, NomIcone::Ecole));
        v.push(entree(
            "Sécurité des locaux",
            SECURITE_LOCAUX,
            NomIcone::Ecole,
        ));
        v.push(entree(
            "Matériel réservé",
            MATERIEL_RESERVE,
            NomIcone::Ecole,
        ));
        v.push(entree("Pertes et dégradations", PERTES, NomIcone::Ecole));
        v.push(entree(
            "Pilotage du matériel",
            PILOTAGE_MATERIEL,
            NomIcone::Ecole,
        ));
        if moteur.a("agenda.lieux.gerer") {
            v.push(entree("Astreinte", ASTREINTE, NomIcone::Ecole));
            v.push(entree(
                "Préparation de rentrée",
                PREPARATION_RENTREE,
                NomIcone::Ecole,
            ));
            v.push(entree(
                "Locaux prêtés et entretien",
                LOCAUX_ENTRETIEN,
                NomIcone::Ecole,
            ));
        }
    }
    if moteur.a("ia.utiliser") {
        v.push(entree("Assistant", ASSISTANT, NomIcone::Messages));
        v.push(entree(
            "Mes conversations (assistant)",
            ASSISTANT_CONVERSATIONS,
            NomIcone::Messages,
        ));
        v.push(entree(
            "Documents de l'établissement (assistant)",
            ASSISTANT_DOCUMENTS,
            NomIcone::Messages,
        ));
    }
    if moteur.a("ia.parametrer") {
        v.push(entree(
            "Réglages de l'assistant",
            ASSISTANT_REGLAGES,
            NomIcone::Passkey,
        ));
    }
    if moteur.a("ia.journal.lire") {
        v.push(entree(
            "Journal de l'assistant",
            ASSISTANT_JOURNAL,
            NomIcone::Passkey,
        ));
        v.push(entree(
            "Incidents de l'assistant",
            ASSISTANT_INCIDENTS,
            NomIcone::Passkey,
        ));
    }
    // Socle 45 : le CDI (catalogue, prêts) pour le personnel qui le lit ; l'élève voit ses prêts, la famille ceux de
    // son enfant en nombres (le serveur reste juge).
    if moteur.a("cdi.lire") || moteur.a("assiduite.suivre") {
        v.push(entree("CDI", CDI, NomIcone::Ecole));
    }
    if droits.mes_absences {
        v.push(entree("Mes prêts du CDI", CDI_MES_PRETS, NomIcone::Ecole));
        // Élève : demander de l'aide, toujours proposé (le compte élève est le seul à avoir `mes_absences`).
        v.push(entree("Parler à quelqu'un", PARLER, NomIcone::Personne));
    }
    if moteur.a("suivi.demande.traiter") {
        v.push(entree(
            "Demandes d'élèves",
            DEMANDES_ELEVES,
            NomIcone::Personne,
        ));
    }
    // Socle 36 : chaque écran du suivi a son entrée, selon le droit (quelle que soit la portée).
    let suivi: [(&str, &str, &[&str]); 11] = [
        (
            "Signaler une préoccupation",
            SUIVI_PREOCCUPATION,
            &["suivi.preoccupation.signaler"],
        ),
        (
            "Préoccupations reçues",
            SUIVI_FILE,
            &["suivi.preoccupation.traiter"],
        ),
        (
            "Protection de l'enfance",
            SUIVI_PROTECTION,
            &[
                "suivi.ip.lire",
                "suivi.ip.rediger",
                "suivi.signalement.rediger",
            ],
        ),
        ("Suivi psychologique", SUIVI_PSY, &["suivi.psy.saisir"]),
        (
            "Reprendre les anciens signalements",
            SUIVI_REPRISE,
            &["suivi.psy.saisir"],
        ),
        (
            "Communications reçues",
            SUIVI_COMMUNICATIONS,
            &["suivi.communication.lire"],
        ),
        ("Cellule de veille", SUIVI_VEILLE, &["suivi.veille.lire"]),
        (
            "Service social",
            SUIVI_SOCIAL,
            &["suivi.fonds_social.instruire"],
        ),
        (
            "Fonds social",
            SUIVI_FONDS_SOCIAL,
            &[
                "suivi.fonds_social.instruire",
                "suivi.fonds_social.gerer",
                "suivi.fonds_social.decider",
                "suivi.fonds_social.appliquer",
            ],
        ),
        (
            "Conservation du suivi",
            SUIVI_CONSERVATION,
            &["suivi.conservation.gerer"],
        ),
        (
            "Réglages du suivi",
            SUIVI_CONFIGURATION,
            &[
                "suivi.niveau.gerer",
                "suivi.parametrer",
                "suivi.cercles.gerer",
                "suivi.cellule_protection.gerer",
            ],
        ),
    ];
    for (libelle, adresse, actions) in suivi {
        if droits.personnel && actions.iter().any(|a| moteur.a(a)) {
            v.push(entree(libelle, adresse, NomIcone::Personne));
        }
    }
    if droits.portail_famille && moteur.a("suivi.aide.demander") {
        v.push(entree(
            "Aides du fonds social",
            SUIVI_MES_AIDES,
            NomIcone::Personne,
        ));
    }
    if droits.portail_famille {
        v.push(entree("CDI de mon enfant", CDI_FAMILLE, NomIcone::Ecole));
    }
    if droits.portail_famille
        || droits.mes_absences
        || droits.mes_classes
        || moteur.a_etablissement("orientation.campagnes_gerer")
        || moteur.a_etablissement("orientation.suivre")
    {
        v.push(entree(
            "Fiches de dialogue",
            FICHES_DIALOGUE,
            NomIcone::Ecole,
        ));
    }
    // Familles, élèves et professeurs : ajouté par `avec_livret` s'il y a un livret à voir.
    if moteur.a_etablissement("lsl.viser")
        || moteur.a_etablissement("lsl.engagements")
        || moteur.a_etablissement("exports.officiels")
    {
        v.push(entree("Livret du lycée", LIVRET, NomIcone::Ecole));
    }
    if droits.personnel {
        v.push(entree("Collègues", MESSAGES_COLLEGUES, NomIcone::Messages));
    }
    if droits.messagerie && !droits.portail_famille {
        v.push(entree("Fils de classe", FILS_CLASSE, NomIcone::Messages));
    }
    if droits.personnel {
        v.push(entree(
            "Signaler un danger",
            SIGNALER_DANGER,
            NomIcone::Annonce,
        ));
    }
    if droits.messagerie {
        v.push(entree("Messages", MESSAGES, NomIcone::Messages));
    }
    if droits.direction && droits.messagerie {
        v.push(entree(
            "Modération",
            MESSAGES_MODERATION,
            NomIcone::Messages,
        ));
    }
    // S2-3 : mêmes profils que la gestion du référentiel (modèle par défaut
    // d'`inscriptions.gerer`), ou rôle paramétré qui l'accorde ; le serveur reste juge.
    if droits.gerer_classes || moteur.a_etablissement("inscriptions.gerer") {
        v.push(entree("Inscriptions", INSCRIPTIONS, NomIcone::Ecole));
        v.push(entree(
            "Rendez-vous d'inscription",
            RENDEZ_VOUS_INSCRIPTION,
            NomIcone::Ecole,
        ));
    }
    if droits.gerer_classes
        || moteur.a_etablissement("inscriptions.gerer")
        || moteur.a_etablissement("accueil.visiteurs")
    {
        v.push(entree("Portes ouvertes", PORTES_OUVERTES, NomIcone::Ecole));
    }
    if moteur.a_etablissement("agenda.evenements.publier")
        || moteur.a_etablissement("inscriptions.gerer")
    {
        v.push(entree(
            "Invitations",
            INVITATIONS_EVENEMENTS,
            NomIcone::Annonce,
        ));
    }
    if droits.personnel && moteur.a_etablissement("accueil.visiteurs") {
        v.push(entree("Visiteurs", VISITEURS, NomIcone::Personne));
        v.push(entree("Attendus du jour", ACCUEIL_AGENDA, NomIcone::Agenda));
    }
    if droits.personnel && moteur.a_etablissement("accueil.main_courante") {
        v.push(entree("Main courante", MAIN_COURANTE, NomIcone::Annonce));
    }
    if droits.personnel && moteur.a_etablissement("accueil.alerte") {
        v.push(entree("Mise en sûreté", SURETE, NomIcone::Annonce));
    }
    if droits.personnel
        && (moteur.a_etablissement("sorties.controler")
            || moteur.a_etablissement("sorties.gerer")
            || moteur.a_etablissement("accueil.remise"))
    {
        v.push(entree(
            "Sorties au portail",
            PORTAIL_SORTIES,
            NomIcone::Ecole,
        ));
    }
    if droits.personnel
        && (moteur.a_etablissement("accueil.alerte") || moteur.a_etablissement("sorties.controler"))
    {
        v.push(entree(
            "Élève introuvable",
            ELEVE_INTROUVABLE,
            NomIcone::Annonce,
        ));
    }
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Sortie exceptionnelle",
            SORTIES_EXCEPTIONNELLES,
            NomIcone::Ecole,
        ));
    }
    if moteur.a_etablissement("periscolaire.gerer") {
        v.push(entree("Partenariats", PARTENARIATS, NomIcone::Annonce));
    }
    // Socle 44 (RM6) : famille et élève déclarent une perte ou contestent une facturation.
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Les enseignants",
            LES_ENSEIGNANTS,
            NomIcone::Personne,
        ));
        v.push(entree("Mon matériel", MON_MATERIEL, NomIcone::Ecole));
        v.push(entree("Pertes et dégradations", PERTES, NomIcone::Ecole));
    }
    // Élève et responsables : leurs conventions de stage.
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Mon association sportive",
            MON_ASSOCIATION_SPORTIVE,
            NomIcone::Agenda,
        ));
    }
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "Conventions de stage",
            MES_CONVENTIONS_STAGE,
            NomIcone::Ecole,
        ));
    }
    if droits.portail_famille {
        v.push(entree(
            "Offres partenaires",
            MES_PARTENARIATS,
            NomIcone::Annonce,
        ));
        v.push(entree("Réinscription", REINSCRIPTION, NomIcone::Ecole));
        v.push(entree("Factures", MES_FACTURES, NomIcone::Annonce));
        v.push(entree(
            "Répartition de la facture",
            REPARTITION_PAYEURS,
            NomIcone::Annonce,
        ));
        v.push(entree(
            "Mes informations",
            MES_INFORMATIONS,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Mes coordonnées",
            MES_COORDONNEES,
            NomIcone::Personne,
        ));
    }
    // S2-9 : comptabilité selon le moteur de droits (rôles paramétrés compris).
    if moteur.peut_lire_facturation() {
        v.push(entree("Comptabilité", COMPTABILITE, NomIcone::Salle));
        v.push(entree(
            "Grilles tarifaires",
            GRILLES_TARIFAIRES,
            NomIcone::Salle,
        ));
        v.push(entree("Réductions", REDUCTIONS, NomIcone::Salle));
    }
    // Socle 40 : restauration (self, consignes, volumes) selon le moteur de droits.
    if moteur.peut_scanner_repas() {
        v.push(entree("Restauration", RESTAURATION, NomIcone::Salle));
        v.push(entree("Self", REPAS_SELF, NomIcone::Salle));
        v.push(entree(
            "Prévision des repas",
            REPAS_PREVISION,
            NomIcone::Salle,
        ));
        v.push(entree(
            "Gaspillage et EGalim",
            REPAS_GASPILLAGE,
            NomIcone::Salle,
        ));
        v.push(entree(
            "Hygiène de la cuisine",
            REPAS_HYGIENE,
            NomIcone::Salle,
        ));
    }
    if moteur.peut_gerer_repas() {
        v.push(entree("Badges du self", REPAS_BADGES, NomIcone::Salle));
    }
    // RES-170 : le surveillant du self pointe les commensaux, sans la gestion.
    if moteur.peut_scanner_repas() && !moteur.peut_gerer_repas() {
        v.push(entree(
            "Repas des commensaux",
            REPAS_COMMENSAUX,
            NomIcone::Salle,
        ));
        v.push(entree(
            "Paniers des familles",
            REPAS_PANIERS,
            NomIcone::Salle,
        ));
    }
    if moteur.peut_gerer_repas() || (droits.personnel && moteur.peut_lire_facturation()) {
        v.push(entree(
            "Comptes de la cantine",
            REPAS_COMPTES,
            NomIcone::Salle,
        ));
    }
    if moteur.peut_gerer_repas() {
        v.push(entree("Menus et plats", MENUS_CUISINE, NomIcone::Salle));
        v.push(entree(
            "Inscriptions au repas",
            REPAS_INSCRIPTIONS,
            NomIcone::Salle,
        ));
        v.push(entree(
            "Commensaux et préférences",
            REPAS_COMMENSAUX,
            NomIcone::Salle,
        ));
        v.push(entree(
            "Paniers et commandes",
            REPAS_PANIERS,
            NomIcone::Salle,
        ));
    }
    if moteur.peut_gerer_repas() || (droits.personnel && moteur.peut_lire_facturation()) {
        v.push(entree("Mois de restauration", REPAS_MOIS, NomIcone::Salle));
    }
    if droits.personnel && *moteur != DroitsMoteur::default() {
        v.push(entree(
            "Mon repas au self",
            REPAS_MON_REPAS,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("pilotage.lire") {
        v.push(entree("Pilotage", PILOTAGE, NomIcone::Salle));
        v.push(entree("Simulateur de moyens", SIMULATEUR, NomIcone::Salle));
    }
    if moteur.a_etablissement("batiment.lire") {
        v.push(entree("Bâtiment : échéances", BATIMENT, NomIcone::Salle));
    }
    if moteur.a_etablissement("pilotage.mon_activite") {
        v.push(entree("Mon activité", MON_ACTIVITE, NomIcone::Personne));
    }
    if droits.portail_famille || droits.mes_absences {
        v.push(entree(
            "L'établissement en chiffres",
            ETABLISSEMENT_EN_CHIFFRES,
            NomIcone::Salle,
        ));
    }
    if droits.personnel && moteur.a("sante.saisir") {
        v.push(entree("Avis sur les PAP", AVIS_PAP, NomIcone::Personne));
    }
    if droits.mes_absences || droits.portail_famille {
        v.push(entree("Mon orientation", MON_ORIENTATION, NomIcone::Salle));
        v.push(entree("Repas à la cantine", REPAS_FAMILLE, NomIcone::Salle));
        v.push(entree(
            "Changer d'enseignement",
            CHANGEMENT_ENSEIGNEMENT,
            NomIcone::Salle,
        ));
        v.push(entree(
            "Menus de la cantine",
            MENUS_CANTINE,
            NomIcone::Salle,
        ));
    }
    // Le professeur principal (droits de mission sur son périmètre) suit les élèves de sa classe.
    if moteur.a_etablissement("orientation.gerer")
        || moteur.a_etablissement("suivi.psy.saisir")
        || (droits.personnel && moteur.a_sur_perimetre("conseils.gerer"))
    {
        v.push(entree("Orientation", ORIENTATION, NomIcone::Salle));
    }
    // Professeur principal : activer les comptes de sa classe, lettres en main (MSE-291).
    if droits.mes_classes && moteur.a_sur_perimetre("conseils.gerer") {
        v.push(entree(
            "Demandes de changement",
            DEMANDES_CHANGEMENT,
            NomIcone::Personne,
        ));
        v.push(entree(
            "Activer ma classe",
            ACTIVATION_CLASSE,
            NomIcone::Personne,
        ));
    }
    if moteur.a_etablissement("bourses.gerer") {
        v.push(entree("Bourses", BOURSES, NomIcone::Salle));
    }
    if moteur.a_etablissement("postbac.unites")
        || moteur.a_etablissement("postbac.bts")
        || moteur.a_etablissement("postbac.credits")
        || moteur.a_etablissement("postbac.cpge")
    {
        v.push(entree("Post-bac", POSTBAC, NomIcone::Ecole));
    }
    if moteur.a_etablissement("cpge.colles") {
        v.push(entree("Mes colles", MES_COLLES, NomIcone::Ecole));
    }
    if moteur.a_etablissement("comptabilite.lire") {
        v.push(entree("Écritures", ECRITURES_COMPTABLES, NomIcone::Salle));
    }
    if moteur.a_etablissement("fournisseurs.gerer") {
        v.push(entree("Fournisseurs", FOURNISSEURS, NomIcone::Salle));
    }
    if moteur.a_etablissement("achats.demander")
        || moteur.a_etablissement("achats.valider")
        || moteur.a_etablissement("achats.commander")
        || moteur.a_etablissement("achats.receptionner")
    {
        v.push(entree("Achats", ACHATS, NomIcone::Salle));
    }
    if moteur.a_etablissement("achats.commander")
        || moteur.a_etablissement("achats.valider")
        || moteur.a_etablissement("budget.voter")
    {
        v.push(entree("Contrats et abonnements", CONTRATS, NomIcone::Salle));
    }
    if moteur.a_etablissement("achats.demander")
        || moteur.a_etablissement("achats.valider")
        || moteur.a_etablissement("achats.commander")
    {
        v.push(entree(
            "Catalogue d'achat",
            CATALOGUE_ACHATS,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("achats.demander")
        || moteur.a_etablissement("achats.valider")
        || moteur.a_etablissement("comptabilite.saisir")
        || moteur.a_etablissement("paiements_fournisseurs.valider")
    {
        v.push(entree("Notes de frais", NOTES_FRAIS, NomIcone::Salle));
    }
    if moteur.a_etablissement("achats.demander")
        || moteur.a_etablissement("achats.valider")
        || moteur.a_etablissement("achats.commander")
    {
        v.push(entree(
            "Achats récurrents",
            ACHATS_RECURRENTS,
            NomIcone::Salle,
        ));
    }
    if [
        "achats.demander",
        "comptabilite.lire",
        "comptabilite.parametrer",
        "budget.voter",
        "fournisseurs.gerer",
        "fournisseurs.iban.valider",
        "paiements_fournisseurs.preparer",
    ]
    .iter()
    .any(|c| moteur.a_etablissement(c))
    {
        v.push(entree(
            "Contrôles comptables",
            COMPTA_COMPLEMENTS,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("factures_fournisseurs.deposer")
        || moteur.a_etablissement("factures_fournisseurs.gerer")
        || moteur.a_etablissement("factures_fournisseurs.valider")
    {
        v.push(entree(
            "Factures fournisseurs",
            FACTURES_FOURNISSEURS,
            NomIcone::Salle,
        ));
        v.push(entree(
            "Pièces entrantes",
            PIECES_ENTRANTES,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("paiements_fournisseurs.preparer")
        || moteur.a_etablissement("paiements_fournisseurs.valider")
    {
        v.push(entree(
            "Paiements fournisseurs",
            PAIEMENTS_FOURNISSEURS,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("regie.gerer") || moteur.a_etablissement("regie.depenser") {
        v.push(entree("Régie d'avances", REGIE_AVANCES, NomIcone::Salle));
    }
    if ["tresorerie.lire", "tresorerie.gerer", "tresorerie.signer"]
        .iter()
        .any(|a| moteur.a(a))
    {
        v.push(entree("Trésorerie", TRESORERIE, NomIcone::Salle));
    }
    // Socle 25 : caisse de guichet, enveloppes et remises de chèques ; le serveur reste juge.
    if moteur.peut_lire_facturation() || moteur.a_etablissement("facturation.guichet") {
        v.push(entree("Caisse de guichet", CAISSE_GUICHET, NomIcone::Salle));
    }
    // Socle 25 : le circuit comptable du prélèvement (mandats, lots SEPA, rejets, plans, relances, remboursements) n'avait
    // aucune entrée de menu ; le serveur reste juge (`facturation.lire`).
    if moteur.peut_lire_facturation() {
        for (titre, href) in [
            ("Prélèvements et lots SEPA", PRELEVEMENTS),
            ("Mandats de prélèvement", MANDATS),
            ("Rejets de prélèvement", INCIDENTS_PRELEVEMENT),
            ("Plans d'apurement", PLANS_APUREMENT),
            ("Relances et recouvrement", RECOUVREMENT),
            ("Remboursements", LOTS_REMBOURSEMENT),
        ] {
            v.push(entree(titre, href, NomIcone::Salle));
        }
    }
    // Socle 24 : journal des gestes financiers (tout avec `facturation.journal`, sinon les siens avec `facturation.lire`).
    if moteur.peut_lire_facturation() || moteur.a_etablissement("facturation.journal") {
        v.push(entree(
            "Journal financier",
            JOURNAL_FINANCIER,
            NomIcone::Salle,
        ));
    }
    // Socle 24 : guichet (payeur présent) et payeurs d'un élève ; le serveur reste juge.
    if moteur.a_etablissement("facturation.guichet") || moteur.peut_lire_facturation() {
        v.push(entree(
            "Guichet financier",
            GUICHET_FINANCIER,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("paiements.lire") || moteur.a_etablissement("paiements.encaisser") {
        v.push(entree("Règlements et reçus", REGLEMENTS, NomIcone::Salle));
        v.push(entree(
            "Porte-monnaie de cantine",
            PORTE_MONNAIE,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("paiements.lire") || moteur.a_etablissement("paiements.attestation") {
        v.push(entree(
            "Attestations de paiement",
            ATTESTATIONS,
            NomIcone::Salle,
        ));
    }
    if moteur.peut_lire_facturation() || moteur.a_etablissement("facturation.engagements") {
        v.push(entree("Payeurs d'un élève", PAYEURS_ELEVE, NomIcone::Salle));
        v.push(entree(
            "Comptes débiteurs",
            COMPTES_DEBITEURS,
            NomIcone::Salle,
        ));
    }
    if moteur.a_etablissement("personnes.gerer")
        || moteur.a_etablissement("facturation.engagements")
    {
        v.push(entree("Organismes", "/web/organismes", NomIcone::Salle));
    }
    if moteur.peut_gerer_repas() {
        v.push(entree(
            "Réglages de la restauration",
            REGLAGES_RESTAURATION,
            NomIcone::Salle,
        ));
    }
    if droits.personnel && moteur.a("personnes.gerer") {
        v.push(entree(
            "Fiches des personnes",
            PERSONNES,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("accueil.remise") {
        v.push(entree(
            "Remettre un élève",
            REMISE_ELEVE,
            NomIcone::Personne,
        ));
    }
    if droits.personnel && moteur.a("remise.gerer") {
        v.push(entree("Procurations", PROCURATIONS, NomIcone::Personne));
    }
    // La carte se vérifie à l'accueil (`accueil.remise`) et s'émet au secrétariat (`remise.gerer`).
    if droits.personnel && (moteur.a("remise.gerer") || moteur.a("accueil.remise")) {
        v.push(entree(
            "Cartes de retrait",
            CARTES_RETRAIT,
            NomIcone::Passkey,
        ));
    }
    // Transverse « individu » : relier les fiches d'une même personne (direction, secrétariat ; le serveur reste juge).
    if moteur.a_etablissement("personnes.individu.relier") {
        v.push(entree("Fiches reliées", FICHES_RELIEES, NomIcone::Personne));
    }
    if moteur.a_etablissement("apprentissage.livret")
        || moteur.a_etablissement("apprentissage.derogations")
    {
        v.push(entree("Apprentis", APPRENTISSAGE, NomIcone::Ecole));
    }
    if moteur.a_etablissement("imports.appliquer") {
        v.push(entree(
            "Importer des élèves (CSV)",
            IMPORT_ELEVES,
            NomIcone::Ecole,
        ));
        v.push(entree("Importer SIECLE", IMPORT_SIECLE, NomIcone::Ecole));
        v.push(entree("Importer STS-web", IMPORT_STS, NomIcone::Ecole));
        v.push(entree(
            "Reprendre un ancien logiciel",
            REPRISE_FICHIERS,
            NomIcone::Ecole,
        ));
    }
    if moteur.a_etablissement("agenda.evenements.creer") {
        v.push(entree(
            "Importer un agenda (.ics)",
            IMPORT_AGENDA,
            NomIcone::Ecole,
        ));
    }
    if moteur.a_etablissement("exports.officiels") {
        v.push(entree(
            "Exports officiels",
            EXPORTS_OFFICIELS,
            NomIcone::Ecole,
        ));
    }
    if moteur.a_etablissement("personnels.gerer") {
        v.push(entree(
            "Importer les agents (STS-web)",
            IMPORT_STS_AGENTS,
            NomIcone::Personne,
        ));
    }
    if moteur.a_etablissement("eleves.scolarite.gerer") {
        v.push(entree(
            "Statut d'apprenant",
            POSTBAC_STATUT,
            NomIcone::Ecole,
        ));
    }
    if moteur.a_etablissement("postbac.crous") {
        v.push(entree(
            "Étudiants boursiers",
            POSTBAC_CROUS,
            NomIcone::Ecole,
        ));
    }
    if moteur.a_etablissement("instances.lire") {
        v.push(entree("Instances", INSTANCES, NomIcone::Personne));
    }
    if droits.personnel && moteur.peut_declarer_violations() {
        v.push(entree(
            "Incident de données",
            SIGNALER_INCIDENT_DONNEES,
            NomIcone::Annonce,
        ));
    }
    if moteur.a_etablissement("conformite.lire")
        || moteur.peut_recevoir_demandes_droits()
        || moteur.peut_gerer_violations()
        || moteur.peut_consulter_traces_acces()
        || [
            "conservation.geler",
            "conservation.requisition.gerer",
            "conservation.fin_contrat.preparer",
            "conservation.fin_contrat.approuver",
        ]
        .iter()
        .any(|a| moteur.a_etablissement(a))
    {
        v.push(entree(
            "Protection des données",
            PROTECTION_DONNEES,
            NomIcone::Passkey,
        ));
    }
    // Administration des rôles : toujours en dernier.
    if droits.gerer_roles {
        v.push(entree("Rôles et droits", ROLES, NomIcone::Passkey));
    }
    v
}

/// Entrées qui restent dans la barre du téléphone quand le profil les a ; les autres s'ouvrent par « Plus ».
pub fn entrees_epinglees() -> Vec<String> {
    [ACCUEIL, A_FAIRE, EMPLOI_DU_TEMPS, APPEL, MESSAGES]
        .map(String::from)
        .to_vec()
}

/// Liens du pied de navigation, communs à tous les profils : le compte de la personne.
pub fn liens_compte() -> Vec<EntreeNav> {
    vec![
        entree("Compte", SECURITE, NomIcone::Passkey),
        entree("Mon accueil", MON_ACCUEIL, NomIcone::Accueil),
        entree("Notifications", NOTIFICATIONS, NomIcone::Annonce),
        entree("Mes données", MES_DONNEES, NomIcone::Personne),
        entree("Aide", AIDE, NomIcone::Aide),
    ]
}

/// Ajoute « Changer d'espace » pour un compte qui en ouvre plusieurs.
pub fn avec_espaces(mut liens: Vec<EntreeNav>, plusieurs: bool) -> Vec<EntreeNav> {
    if plusieurs {
        liens.insert(0, entree("Changer d'espace", ESPACES, NomIcone::Personne));
    }
    liens
}

/// Niveau du premier degré (maternelle, élémentaire) ; un niveau absent reste admis (classe multiniveaux).
pub fn niveau_premier_degre(niveau: Option<&str>) -> bool {
    niveau.is_none_or(|n| {
        let c: String = n
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_uppercase();
        matches!(
            c.as_str(),
            "" | "TPS" | "PS" | "MS" | "GS" | "CP" | "CE1" | "CE2" | "CM1" | "CM2"
        )
    })
}

/// Retire les écrans de l'école à l'enseignant dont aucune classe n'est du premier degré : le serveur les
/// refuserait (site sans profil d'école).
pub fn sans_premier_degre(mut entrees: Vec<EntreeNav>) -> Vec<EntreeNav> {
    entrees.retain(|e| {
        ![
            ECOLE_TABLEAU,
            APPEL_ECOLE,
            CAHIER_JOURNAL,
            LIVRET_ECOLE,
            EQUIPE_ECOLE,
            PHOTOS_CLASSE,
        ]
        .contains(&e.href.as_str())
    });
    entrees
}

/// « Mes instances » pour qui est électeur ou membre d'une instance (familles, élèves, personnels).
pub fn avec_mes_instances(mut entrees: Vec<EntreeNav>, concerne: bool) -> Vec<EntreeNav> {
    if concerne && !entrees.iter().any(|e| e.href == MES_INSTANCES) {
        entrees.push(entree("Mes instances", MES_INSTANCES, NomIcone::Personne));
    }
    entrees
}

/// « Livret scolaire » pour les familles, les élèves et les professeurs concernés par une première ou une terminale.
pub fn avec_livret(mut entrees: Vec<EntreeNav>, concerne: bool) -> Vec<EntreeNav> {
    if concerne && !entrees.iter().any(|e| e.href == LIVRET) {
        let i = entrees
            .iter()
            .position(|e| e.href == FICHES_DIALOGUE)
            .map_or(entrees.len(), |i| i + 1);
        entrees.insert(i, entree("Livret du lycée", LIVRET, NomIcone::Ecole));
    }
    entrees
}

/// « Ma classe » n'est proposée qu'à la personne affectée aujourd'hui comme ATSEM : les autres personnels n'y
/// trouveraient rien.
pub fn avec_classe_atsem(mut entrees: Vec<EntreeNav>, atsem: bool) -> Vec<EntreeNav> {
    if atsem {
        entrees.push(entree("Ma classe (ATSEM)", ECOLE_ATSEM, NomIcone::Ecole));
    }
    entrees
}

/// Retire l'appel par séance et le cahier de textes au professeur des écoles (toutes ses classes sont du premier
/// degré) : il a « Appel de l'école » et « Cahier journal », les deux paires se confondent.
pub fn sans_second_degre(mut entrees: Vec<EntreeNav>) -> Vec<EntreeNav> {
    entrees.retain(|e| ![APPEL, CAHIER].contains(&e.href.as_str()));
    entrees
}

/// Texte du compteur de messages non lus (rien à zéro, « 99+ » au-delà de 99).
pub fn libelle_compteur(n: i64) -> Option<String> {
    match n {
        n if n <= 0 => None,
        n if n > 99 => Some("99+".into()),
        n => Some(n.to_string()),
    }
}

/// Retire les écrans des modules fermés par l'établissement (socle 28) : ils restent lisibles par leur adresse.
pub fn sans_modules_fermes(entrees: Vec<EntreeNav>, fermes: &[String]) -> Vec<EntreeNav> {
    entrees
        .into_iter()
        .filter(|e| {
            ent_types::mise_en_service::module_d_ecran(&e.href)
                .is_none_or(|m| !fermes.iter().any(|f| f == m.code))
        })
        .collect()
}

/// Pose le compteur de messages non lus sur l'entrée « Messages ».
pub fn avec_compteur_messages(mut entrees: Vec<EntreeNav>, non_lus: i64) -> Vec<EntreeNav> {
    if let Some(e) = entrees.iter_mut().find(|e| e.href == MESSAGES) {
        e.badge = libelle_compteur(non_lus);
    }
    entrees
}

/// « Liens à confirmer » : proposé en tête de menu à toute personne que l'établissement a déclarée responsable et
/// qui n'a pas encore répondu (quel que soit son profil : le compte existait peut-être pour un autre usage).
pub fn avec_liens_a_confirmer(mut entrees: Vec<EntreeNav>, en_attente: usize) -> Vec<EntreeNav> {
    if en_attente > 0 {
        let mut e = entree("Liens à confirmer", MES_LIENS, NomIcone::Personne);
        e.badge = libelle_compteur(i64::try_from(en_attente).unwrap_or(i64::MAX));
        entrees.insert(entrees.len().min(1), e);
    }
    entrees
}

/// Écrans de saisie : navigation réduite au rail d'icônes pour laisser la place au tableau.
pub fn ecran_de_saisie(chemin: &str) -> bool {
    chemin == APPEL || chemin.starts_with(&format!("{APPEL}/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::noyau::droits::droits_du_role;

    #[test]
    fn un_lien_a_confirmer_se_voit_au_menu_quel_que_soit_le_profil() {
        for role in ["prof", "parent"] {
            let base = entrees(droits_du_role(role));
            assert!(base.iter().all(|e| e.href != MES_LIENS));
            assert_eq!(avec_liens_a_confirmer(base.clone(), 0), base);
            let v = avec_liens_a_confirmer(base, 2);
            assert_eq!(
                (v[1].href.as_str(), v[1].badge.as_deref()),
                (MES_LIENS, Some("2"))
            );
        }
    }

    #[test]
    fn circuit_du_prelevement_au_menu_de_la_comptabilite() {
        let comptable = DroitsMoteur::new(vec![droit("facturation.lire", "etablissement")]);
        let compta = adresses(droits_du_role("compta"), &comptable);
        for h in [
            PRELEVEMENTS,
            MANDATS,
            INCIDENTS_PRELEVEMENT,
            PLANS_APUREMENT,
            RECOUVREMENT,
            LOTS_REMBOURSEMENT,
        ] {
            assert!(compta.iter().any(|x| x == h), "{h} absent du menu compta");
        }
        let prof = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!prof.iter().any(|x| x == PRELEVEMENTS));
    }

    #[test]
    fn mon_colloscope_seulement_avec_des_colles() {
        let a_la_page = |v: Vec<EntreeNav>| v.iter().any(|e| e.href == MON_COLLOSCOPE);
        assert!(a_la_page(avec_mon_colloscope(Vec::new(), true)));
        assert!(!a_la_page(avec_mon_colloscope(Vec::new(), false)));
    }

    #[test]
    fn mon_bts_seulement_avec_un_dossier() {
        let a_la_page = |v: Vec<EntreeNav>| v.iter().any(|e| e.href == MON_BTS);
        assert!(a_la_page(avec_mon_bts(Vec::new(), true)));
        assert!(!a_la_page(avec_mon_bts(Vec::new(), false)));
    }

    #[test]
    fn ma_classe_atsem_seulement_a_l_atsem() {
        let present = |l: Vec<EntreeNav>| l.iter().any(|e| e.href == ECOLE_ATSEM);
        let base = entrees(droits_du_role("personnel"));
        assert!(!present(base.clone()));
        assert!(!present(avec_classe_atsem(base.clone(), false)));
        assert!(present(avec_classe_atsem(base, true)));
    }

    #[test]
    fn les_eleves_accompagnes_sont_proposes_au_profil_de_base() {
        let a_la_page = |role: &str| {
            entrees(droits_du_role(role))
                .iter()
                .any(|e| e.href == CAHIER_AESH)
        };
        assert!(a_la_page("personnel"));
        assert!(!a_la_page("prof") && !a_la_page("parent"));
    }

    #[test]
    fn entrees_selon_le_profil() {
        let prof: Vec<String> = entrees(droits_du_role("prof"))
            .into_iter()
            .map(|e| e.href)
            .collect();
        assert_eq!(
            prof,
            [
                ACCUEIL,
                DEMANDES,
                MES_DEMANDES,
                MA_FILE,
                DEMANDES_HSE,
                DEMANDES_COPIES,
                REMPLACEMENTS_SURVEILLANTS,
                REGISTRE_SST,
                MON_AGENDA,
                REUNIONS,
                ABONNEMENT_AGENDA,
                EMPLOI_DU_TEMPS,
                EDT_SEMAINE,
                APPEL,
                CAHIER,
                CONTINUITE,
                PROGRESSIONS,
                MES_CLASSES,
                ECOLE_TABLEAU,
                APPEL_ECOLE,
                CAHIER_JOURNAL,
                LIVRET_ECOLE,
                EQUIPE_ECOLE,
                PHOTOS_CLASSE,
                ADRESSE_PREVENTION,
                DELEGATIONS,
                SIGNALER_HARCELEMENT,
                ANNUAIRE_PERSONNEL,
                QUI_APPELER,
                ANNIVERSAIRES,
                CALENDRIER_ANNEE,
                ORGANIGRAMME,
                PLANNING_SERVICE,
                MISSIONS_PERSONNEL,
                MON_ESPACE_PERSONNEL,
                MON_ESPACE_SALARIE,
                MES_VARIABLES_PAIE,
                MES_BULLETINS_PAIE,
                MES_SERVICES,
                SERVICES_PERSONNEL,
                MES_DOCUMENTS,
                SIGNATURES,
                SPECIALITES,
                REPARTITION,
                TRANSVERSAUX,
                MES_ABSENCES_PERSONNEL,
                MES_REMPLACEMENTS,
                EXAMENS_MES_SURVEILLANCES,
                RENDEZ_VOUS,
                MES_RENDEZ_VOUS,
                VISIO,
                INFORMATIONS,
                FICHES_DIALOGUE,
                MESSAGES_COLLEGUES,
                FILS_CLASSE,
                SIGNALER_DANGER,
                MESSAGES,
            ]
        );
        let secretariat: Vec<String> = entrees(droits_du_role("administratif"))
            .into_iter()
            .map(|e| e.href)
            .collect();
        assert_eq!(
            secretariat,
            [
                ACCUEIL,
                DEMANDES,
                MES_DEMANDES,
                MA_FILE,
                DEMANDES_HSE,
                DEMANDES_COPIES,
                REMPLACEMENTS_SURVEILLANTS,
                REGISTRE_SST,
                MON_AGENDA,
                REUNIONS,
                ABONNEMENT_AGENDA,
                EMPLOI_DU_TEMPS,
                EDT_SEMAINE,
                APPEL,
                CLASSES,
                VIE_SCOLAIRE,
                JOURNEE,
                ADRESSE_PREVENTION,
                DELEGATIONS,
                SIGNALER_HARCELEMENT,
                ANNUAIRE_PERSONNEL,
                QUI_APPELER,
                ANNIVERSAIRES,
                CALENDRIER_ANNEE,
                ORGANIGRAMME,
                PLANNING_SERVICE,
                MISSIONS_PERSONNEL,
                MON_ESPACE_PERSONNEL,
                MON_ESPACE_SALARIE,
                MES_VARIABLES_PAIE,
                MES_BULLETINS_PAIE,
                MES_SERVICES,
                SERVICES_PERSONNEL,
                MES_DOCUMENTS,
                SIGNATURES,
                SPECIALITES,
                REPARTITION,
                TRANSVERSAUX,
                MES_ABSENCES_PERSONNEL,
                MES_REMPLACEMENTS,
                EXAMENS_MES_SURVEILLANCES,
                MES_RENDEZ_VOUS,
                VISIO,
                INFORMATIONS,
                MESSAGES_COLLEGUES,
                FILS_CLASSE,
                SIGNALER_DANGER,
                MESSAGES,
                INSCRIPTIONS,
                RENDEZ_VOUS_INSCRIPTION,
                PORTES_OUVERTES
            ]
        );
        let compta: Vec<String> = entrees(droits_du_role("compta"))
            .into_iter()
            .map(|e| e.href)
            .collect();
        assert_eq!(
            compta,
            [
                ACCUEIL,
                DEMANDES,
                MES_DEMANDES,
                MA_FILE,
                DEMANDES_HSE,
                DEMANDES_COPIES,
                REMPLACEMENTS_SURVEILLANTS,
                REGISTRE_SST,
                MON_AGENDA,
                REUNIONS,
                ABONNEMENT_AGENDA,
                EDT_SEMAINE,
                CLASSES,
                ADRESSE_PREVENTION,
                DELEGATIONS,
                SIGNALER_HARCELEMENT,
                ANNUAIRE_PERSONNEL,
                QUI_APPELER,
                ANNIVERSAIRES,
                CALENDRIER_ANNEE,
                ORGANIGRAMME,
                PLANNING_SERVICE,
                MISSIONS_PERSONNEL,
                MON_ESPACE_PERSONNEL,
                MON_ESPACE_SALARIE,
                MES_VARIABLES_PAIE,
                MES_BULLETINS_PAIE,
                MES_SERVICES,
                SERVICES_PERSONNEL,
                MES_DOCUMENTS,
                SIGNATURES,
                SPECIALITES,
                REPARTITION,
                TRANSVERSAUX,
                MES_ABSENCES_PERSONNEL,
                MES_REMPLACEMENTS,
                EXAMENS_MES_SURVEILLANCES,
                MES_RENDEZ_VOUS,
                VISIO,
                INFORMATIONS,
                MESSAGES_COLLEGUES,
                SIGNALER_DANGER
            ],
            "ni vie scolaire, ni absences, pas de messagerie"
        );
        let parent: Vec<String> = entrees(droits_du_role("parent"))
            .into_iter()
            .map(|e| e.href)
            .collect();
        assert_eq!(
            parent,
            [
                ACCUEIL,
                A_FAIRE,
                DEMANDES,
                MES_DEMANDES,
                MON_AGENDA,
                REUNIONS,
                ABONNEMENT_AGENDA,
                SESSIONS,
                CHANGEMENTS_EDT,
                AGENDA,
                MON_CAHIER,
                ADRESSE_MA_PREVENTION,
                EVALUATIONS,
                ABSENCES,
                PROCEDURE_FAMILLE,
                MES_DOCUMENTS,
                SIGNATURES,
                SPECIALITES,
                REPARTITION,
                EXAMENS_MES_CONVOCATIONS,
                RENDEZ_VOUS,
                MES_RENDEZ_VOUS,
                VISIO,
                FORMULAIRES,
                FORMULAIRES_A_REPONDRE,
                INFORMATIONS,
                SANTE_ENFANT,
                ACTIVITES_ENFANT,
                SIGNALER_CHANGEMENT,
                MES_PROCURATIONS,
                VOYAGES,
                AUTORISATIONS,
                INTERNAT_FAMILLE,
                CDI_FAMILLE,
                FICHES_DIALOGUE,
                MESSAGES,
                SORTIES_EXCEPTIONNELLES,
                LES_ENSEIGNANTS,
                MON_MATERIEL,
                PERTES,
                MON_ASSOCIATION_SPORTIVE,
                MES_CONVENTIONS_STAGE,
                MES_PARTENARIATS,
                REINSCRIPTION,
                MES_FACTURES,
                REPARTITION_PAYEURS,
                MES_INFORMATIONS,
                MES_COORDONNEES,
                ETABLISSEMENT_EN_CHIFFRES,
                MON_ORIENTATION,
                REPAS_FAMILLE,
                CHANGEMENT_ENSEIGNEMENT,
                MENUS_CANTINE
            ],
            "une famille ne voit pas l'appel"
        );
        let cpe: Vec<String> = entrees(droits_du_role("cpe"))
            .into_iter()
            .map(|e| e.href)
            .collect();
        assert_eq!(
            cpe,
            [
                ACCUEIL,
                DEMANDES,
                MES_DEMANDES,
                MA_FILE,
                DEMANDES_HSE,
                DEMANDES_COPIES,
                REMPLACEMENTS_SURVEILLANTS,
                REGISTRE_SST,
                MON_AGENDA,
                REUNIONS,
                ABONNEMENT_AGENDA,
                EMPLOI_DU_TEMPS,
                EDT_SEMAINE,
                APPEL,
                CLASSES,
                VIE_SCOLAIRE,
                JOURNEE,
                ADRESSE_PREVENTION,
                DELEGATIONS,
                SIGNALER_HARCELEMENT,
                ANNUAIRE_PERSONNEL,
                QUI_APPELER,
                ANNIVERSAIRES,
                CALENDRIER_ANNEE,
                ORGANIGRAMME,
                PLANNING_SERVICE,
                MISSIONS_PERSONNEL,
                MON_ESPACE_PERSONNEL,
                MON_ESPACE_SALARIE,
                MES_VARIABLES_PAIE,
                MES_BULLETINS_PAIE,
                MES_SERVICES,
                SERVICES_PERSONNEL,
                MES_DOCUMENTS,
                SIGNATURES,
                SPECIALITES,
                REPARTITION,
                TRANSVERSAUX,
                MES_ABSENCES_PERSONNEL,
                MES_REMPLACEMENTS,
                EXAMENS_MES_SURVEILLANCES,
                MES_RENDEZ_VOUS,
                VISIO,
                INFORMATIONS,
                MESSAGES_COLLEGUES,
                FILS_CLASSE,
                SIGNALER_DANGER,
                MESSAGES,
            ]
        );
        // Un enseignant lit les absences mais ne tranche pas : pas d'entrée « Vie scolaire ».
        assert!(!prof.contains(&VIE_SCOLAIRE.to_string()));
        let eleve: Vec<String> = entrees(droits_du_role("eleve"))
            .into_iter()
            .map(|e| e.href)
            .collect();
        assert_eq!(
            eleve,
            [
                ACCUEIL,
                A_FAIRE,
                DEMANDES,
                MES_DEMANDES,
                MON_AGENDA,
                REUNIONS,
                ABONNEMENT_AGENDA,
                SESSIONS,
                EMPLOI_DU_TEMPS,
                CHANGEMENTS_EDT,
                AGENDA,
                MON_CAHIER,
                EVALUATIONS,
                MAJORITE_SANTE,
                ABSENCES,
                PROCEDURE_FAMILLE,
                MES_DOCUMENTS,
                SIGNATURES,
                SPECIALITES,
                EXAMENS_MES_CONVOCATIONS,
                VISIO,
                FORMULAIRES,
                FORMULAIRES_A_REPONDRE,
                INFORMATIONS,
                VOYAGES,
                AUTORISATIONS,
                CDI_MES_PRETS,
                PARLER,
                FICHES_DIALOGUE,
                FILS_CLASSE,
                MESSAGES,
                SORTIES_EXCEPTIONNELLES,
                LES_ENSEIGNANTS,
                MON_MATERIEL,
                PERTES,
                MON_ASSOCIATION_SPORTIVE,
                MES_CONVENTIONS_STAGE,
                ETABLISSEMENT_EN_CHIFFRES,
                MON_ORIENTATION,
                REPAS_FAMILLE,
                CHANGEMENT_ENSEIGNEMENT,
                MENUS_CANTINE
            ]
        );
    }

    fn droit(action: &str, portee: &str) -> ent_web_api::DroitEffectif {
        ent_web_api::DroitEffectif {
            action: action.into(),
            portee: portee.into(),
            cibles: Vec::new(),
        }
    }

    fn adresses(droits: Droits, moteur: &DroitsMoteur) -> Vec<String> {
        entrees_avec_moteur(droits, moteur)
            .into_iter()
            .map(|e| e.href)
            .collect()
    }

    /// Le secrétariat encaisse sans lire la facturation : pas d'entrée vers une page qui lui serait refusée.
    #[test]
    fn prelevements_et_mandats_suivent_la_lecture_de_la_facturation() {
        let secretariat = DroitsMoteur::new(vec![droit("paiements.encaisser", "etablissement")]);
        let v = adresses(droits_du_role("administratif"), &secretariat);
        assert!(v.contains(&REGLEMENTS.to_string()));
        assert!(!v.contains(&PRELEVEMENTS.to_string()));
        assert!(!v.contains(&MANDATS.to_string()));
        let compta = DroitsMoteur::new(vec![droit("facturation.lire", "etablissement")]);
        let v = adresses(droits_du_role("compta"), &compta);
        assert!(v.contains(&PRELEVEMENTS.to_string()));
        assert!(v.contains(&MANDATS.to_string()));
    }

    #[test]
    fn le_moteur_ajoute_les_ecrans_selon_les_droits_effectifs() {
        // Secrétariat : référentiel, journée et signalements selon ce que le moteur accorde.
        let moteur = DroitsMoteur::new(vec![
            droit("referentiel.gerer", "etablissement"),
            droit("appel.verifier", "etablissement"),
            droit("assiduite.signaler", "etablissement"),
        ]);
        let v = adresses(droits_du_role("administratif"), &moteur);
        for attendu in [REFERENTIEL, JOURNEE, SIGNALEMENTS] {
            assert!(
                v.contains(&attendu.to_string()),
                "{attendu} manquant : {v:?}"
            );
        }
        // Lecture seule du référentiel (tout le personnel) : pas d'entrée d'administration.
        let lecture = DroitsMoteur::new(vec![droit("referentiel.lire", "etablissement")]);
        assert!(!adresses(droits_du_role("cpe"), &lecture).contains(&REFERENTIEL.to_string()));
        // Sans réponse du moteur, aucune entrée d'administration n'apparaît.
        let seul = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        for absent in [REFERENTIEL, SIGNALEMENTS] {
            assert!(!seul.contains(&absent.to_string()));
        }
    }

    #[test]
    fn les_ecrans_de_l_agenda_suivent_leurs_droits() {
        let moteur =
            |a: &[&str]| DroitsMoteur::new(a.iter().map(|x| droit(x, "etablissement")).collect());
        let v = adresses(
            droits_du_role("administratif"),
            &moteur(&["accueil.visiteurs"]),
        );
        assert!(
            v.contains(&ACCUEIL_AGENDA.to_string()) && v.contains(&ABONNEMENT_AGENDA.to_string())
        );
        assert!(!v.contains(&CRENEAU_COMMUN.to_string()));
        let v = adresses(
            droits_du_role("direction"),
            &moteur(&["agenda.lire_structure", "edt.gerer"]),
        );
        assert!(v.contains(&CRENEAU_COMMUN.to_string()));
        let v = adresses(droits_du_role("prof"), &moteur(&["agenda.lire_structure"]));
        assert!(
            !v.contains(&CRENEAU_COMMUN.to_string()) && !v.contains(&ACCUEIL_AGENDA.to_string())
        );
    }

    #[test]
    fn la_protection_des_donnees_suit_les_droits_du_moteur() {
        for action in [
            "conformite.lire",
            "droits.recevoir",
            "violations.gerer",
            "acces.consulter_traces",
            "conservation.geler",
            "conservation.requisition.gerer",
            "conservation.fin_contrat.preparer",
            "conservation.fin_contrat.approuver",
        ] {
            let m = DroitsMoteur::new(vec![droit(action, "etablissement")]);
            let v = adresses(droits_du_role("direction"), &m);
            assert!(v.contains(&PROTECTION_DONNEES.to_string()), "{action}");
        }
        let declarer = DroitsMoteur::new(vec![droit("violations.declarer", "etablissement")]);
        let prof = adresses(droits_du_role("prof"), &declarer);
        assert!(prof.contains(&SIGNALER_INCIDENT_DONNEES.to_string()));
        assert!(!prof.contains(&PROTECTION_DONNEES.to_string()));
        let parent = adresses(droits_du_role("parent"), &declarer);
        assert!(!parent.contains(&SIGNALER_INCIDENT_DONNEES.to_string()));
        assert!(ent_web_ui::lien_actif(
            PROTECTION_DONNEES,
            "/web/rgpd/registre"
        ));
    }

    #[test]
    fn les_seances_et_programmes_suivent_leurs_droits() {
        let moteur =
            |a: &[&str]| DroitsMoteur::new(a.iter().map(|x| droit(x, "etablissement")).collect());
        let v = adresses(
            droits_du_role("direction"),
            &moteur(&["agenda.sessions.gerer", "agenda.programmes.lire"]),
        );
        assert!(
            v.contains(&SESSIONS.to_string()) && v.contains(&PROGRAMMES_INTERVENTIONS.to_string())
        );
        let v = adresses(droits_du_role("prof"), &moteur(&["agenda.programmes.lire"]));
        assert!(
            v.contains(&PROGRAMMES_INTERVENTIONS.to_string()) && !v.contains(&SESSIONS.to_string())
        );
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(
            v.contains(&SESSIONS.to_string()) && !v.contains(&PROGRAMMES_INTERVENTIONS.to_string())
        );
    }

    #[test]
    fn les_ecrans_de_remise_suivent_leurs_droits() {
        let moteur = |action: &str| DroitsMoteur::new(vec![droit(action, "etablissement")]);
        let v = adresses(droits_du_role("administratif"), &moteur("remise.gerer"));
        assert!(v.contains(&PROCURATIONS.to_string()) && v.contains(&CARTES_RETRAIT.to_string()));
        let v = adresses(droits_du_role("administratif"), &moteur("accueil.remise"));
        assert!(!v.contains(&PROCURATIONS.to_string()));
        assert!(v.contains(&REMISE_ELEVE.to_string()) && v.contains(&CARTES_RETRAIT.to_string()));
        let v = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!v.contains(&CARTES_RETRAIT.to_string()));
    }

    #[test]
    fn le_depart_guide_suit_le_droit_de_gestion_des_personnels() {
        let m = DroitsMoteur::new(vec![droit("personnels.gerer", "etablissement")]);
        assert!(m.peut_gerer_personnels());
        assert!(!DroitsMoteur::default().peut_gerer_personnels());
        assert!(
            !DroitsMoteur::new(vec![droit("personnels.lire", "etablissement")])
                .peut_gerer_personnels()
        );
    }

    #[test]
    fn l_annuaire_est_ouvert_a_tout_le_personnel_et_a_lui_seul() {
        for role in ["admin", "direction", "prof", "administratif"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(v.contains(&ANNUAIRE_PERSONNEL.to_string()), "{role}");
            assert!(v.contains(&MISSIONS_PERSONNEL.to_string()), "{role}");
            assert!(v.contains(&MON_ESPACE_PERSONNEL.to_string()), "{role}");
            assert!(v.contains(&MON_ESPACE_SALARIE.to_string()), "{role}");
            assert!(v.contains(&MES_BULLETINS_PAIE.to_string()), "{role}");
            assert!(!v.contains(&BULLETINS_DIRECTION_PAIE.to_string()), "{role}");
        }
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(!v.contains(&ANNUAIRE_PERSONNEL.to_string()), "{role}");
            assert!(!v.contains(&MISSIONS_PERSONNEL.to_string()), "{role}");
            assert!(!v.contains(&MON_ESPACE_PERSONNEL.to_string()), "{role}");
            assert!(!v.contains(&MON_ESPACE_SALARIE.to_string()), "{role}");
            assert!(!v.contains(&MES_BULLETINS_PAIE.to_string()), "{role}");
        }
    }

    #[test]
    fn la_consultation_d_un_bulletin_suit_le_droit_de_lecture_de_la_paie() {
        let avec = DroitsMoteur::new(vec![droit("paie.bulletins.lire", "etablissement")]);
        let v = adresses(droits_du_role("administratif"), &avec);
        assert!(v.contains(&BULLETINS_DIRECTION_PAIE.to_string()));
        assert!(
            !v.contains(&CALCULS_PAIE.to_string()),
            "la lecture seule n'ouvre pas les calculs de tous"
        );
        assert!(!v.contains(&RECETTE_PAIE.to_string()));
        let v = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!v.contains(&BULLETINS_DIRECTION_PAIE.to_string()));
    }

    #[test]
    fn la_repartition_suit_le_droit_de_gestion_des_services() {
        let m = DroitsMoteur::new(vec![droit("services.gerer", "etablissement")]);
        for role in ["admin", "direction"] {
            let v = adresses(droits_du_role(role), &m);
            assert!(v.contains(&REPARTITION_PERSONNEL.to_string()), "{role}");
        }
        let sans = adresses(droits_du_role("admin"), &DroitsMoteur::default());
        assert!(!sans.contains(&REPARTITION_PERSONNEL.to_string()));
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &m);
            assert!(!v.contains(&REPARTITION_PERSONNEL.to_string()), "{role}");
        }
    }

    #[test]
    fn la_revue_des_acces_suit_le_droit_du_moteur() {
        let revue = DroitsMoteur::new(vec![droit("acces.revue", "etablissement")]);
        for role in ["admin", "direction"] {
            let v = adresses(droits_du_role(role), &revue);
            assert!(v.contains(&REVUE_ACCES_PERSONNEL.to_string()), "{role}");
        }
        // Sans le droit, ou sans réponse du moteur : aucune entrée ; famille et élève : jamais.
        let sans = adresses(droits_du_role("admin"), &DroitsMoteur::default());
        assert!(!sans.contains(&REVUE_ACCES_PERSONNEL.to_string()));
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &revue);
            assert!(!v.contains(&REVUE_ACCES_PERSONNEL.to_string()), "{role}");
        }
        // Chemins disjoints : « Délégations » ne s'allume pas sur la revue.
        assert!(!ent_web_ui::lien_actif(DELEGATIONS, REVUE_ACCES_PERSONNEL));
    }

    #[test]
    fn les_visites_sont_au_menu_de_qui_les_ouvre() {
        let m = DroitsMoteur::new(vec![droit("acces.temporaire", "etablissement")]);
        for role in ["admin", "direction"] {
            assert!(
                adresses(droits_du_role(role), &m).contains(&VISITES.to_string()),
                "{role}"
            );
        }
        let sans = adresses(droits_du_role("admin"), &DroitsMoteur::default());
        assert!(!sans.contains(&VISITES.to_string()));
        for role in ["parent", "eleve"] {
            assert!(
                !adresses(droits_du_role(role), &m).contains(&VISITES.to_string()),
                "{role}"
            );
        }
    }

    #[test]
    fn la_preparation_de_l_annee_et_le_service_du_suivent_le_moteur() {
        for (action, page) in [
            ("services.voeux", PREPARATION_ANNEE),
            ("personnels.service_du.gerer", SERVICES_DUS),
        ] {
            let m = DroitsMoteur::new(vec![droit(action, "etablissement")]);
            assert!(adresses(droits_du_role("direction"), &m).contains(&page.to_string()));
            assert!(
                !adresses(droits_du_role("direction"), &DroitsMoteur::default())
                    .contains(&page.to_string())
            );
            for role in ["parent", "eleve"] {
                assert!(
                    !adresses(droits_du_role(role), &m).contains(&page.to_string()),
                    "{role}"
                );
            }
        }
    }

    #[test]
    fn les_pouvoirs_de_signature_suivent_le_moteur() {
        let chef = DroitsMoteur::new(vec![droit("signature.habiliter", "etablissement")]);
        let gestion = DroitsMoteur::new(vec![droit("delegations.gerer", "etablissement")]);
        for moteur in [&chef, &gestion] {
            for role in ["admin", "direction"] {
                let v = adresses(droits_du_role(role), moteur);
                assert!(v.contains(&POUVOIRS_SIGNATURE.to_string()), "{role}");
            }
        }
        // Sans le droit, ou sans réponse du moteur : aucune entrée (l'adresse reste ouverte au personnel) ;
        // famille et élève : jamais.
        let sans = adresses(droits_du_role("admin"), &DroitsMoteur::default());
        assert!(!sans.contains(&POUVOIRS_SIGNATURE.to_string()));
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &chef);
            assert!(!v.contains(&POUVOIRS_SIGNATURE.to_string()), "{role}");
        }
        // Chemins disjoints : « Revue des accès » et « Délégations » ne s'allument pas sur les pouvoirs.
        assert!(!ent_web_ui::lien_actif(
            REVUE_ACCES_PERSONNEL,
            POUVOIRS_SIGNATURE
        ));
        assert!(!ent_web_ui::lien_actif(DELEGATIONS, POUVOIRS_SIGNATURE));
        assert!(!ent_web_ui::lien_actif(POUVOIRS_SIGNATURE, DELEGATIONS));
    }

    #[test]
    fn les_sites_et_salles_suivent_la_gestion_du_referentiel() {
        let gestion = DroitsMoteur::new(vec![droit("referentiel.gerer", "etablissement")]);
        let v = adresses(droits_du_role("admin"), &gestion);
        assert!(v.contains(&SITES_SALLES.to_string()));
        // Lecture seule ou sans réponse du moteur : aucune entrée ; famille et élève : jamais.
        let lecture = DroitsMoteur::new(vec![droit("referentiel.lire", "etablissement")]);
        assert!(!adresses(droits_du_role("admin"), &lecture).contains(&SITES_SALLES.to_string()));
        assert!(!adresses(droits_du_role("admin"), &DroitsMoteur::default())
            .contains(&SITES_SALLES.to_string()));
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &gestion);
            assert!(!v.contains(&SITES_SALLES.to_string()), "{role}");
        }
        // Chemins disjoints : « Référentiel » ne s'allume pas sur les sites et salles.
        assert!(!ent_web_ui::lien_actif(REFERENTIEL, SITES_SALLES));
        assert!(!ent_web_ui::lien_actif(SITES_SALLES, REFERENTIEL));
    }

    #[test]
    fn la_publication_de_l_edt_suit_le_droit_du_moteur() {
        let publication = DroitsMoteur::new(vec![droit("edt.publication_lire", "etablissement")]);
        for role in ["admin", "direction", "administratif"] {
            let v = adresses(droits_du_role(role), &publication);
            assert!(v.contains(&PUBLICATION_EDT.to_string()), "{role}");
        }
        // Sans le droit, ou sans réponse du moteur : aucune entrée ; famille et élève : jamais.
        let sans = adresses(droits_du_role("admin"), &DroitsMoteur::default());
        assert!(!sans.contains(&PUBLICATION_EDT.to_string()));
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &publication);
            assert!(!v.contains(&PUBLICATION_EDT.to_string()), "{role}");
        }
        // Chemins disjoints : ni la semaine ni les remplacements ne s'allument sur la publication.
        assert!(!ent_web_ui::lien_actif(EDT_SEMAINE, PUBLICATION_EDT));
        assert!(!ent_web_ui::lien_actif(REMPLACEMENTS, PUBLICATION_EDT));
        assert!(!ent_web_ui::lien_actif(PUBLICATION_EDT, REMPLACEMENTS));
    }

    #[test]
    fn le_moteur_ouvre_les_remplacements_et_la_semaine_reste_au_personnel() {
        let edt = DroitsMoteur::new(vec![droit("edt.gerer", "etablissement")]);
        let v = adresses(droits_du_role("cpe"), &edt);
        assert!(v.contains(&REMPLACEMENTS.to_string()));
        // Sans le droit, pas d'entrée (le serveur refuserait de toute façon).
        let sans = adresses(droits_du_role("cpe"), &DroitsMoteur::default());
        assert!(!sans.contains(&REMPLACEMENTS.to_string()));
        // La semaine et les délégations reçues sont ouvertes à tout le personnel.
        for role in ["prof", "cpe", "administratif", "compta"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(v.contains(&EDT_SEMAINE.to_string()), "{role}");
            assert!(v.contains(&DELEGATIONS.to_string()), "{role}");
        }
        // Famille et élève : changements d'emploi du temps, jamais l'administration.
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &edt);
            assert!(v.contains(&CHANGEMENTS_EDT.to_string()), "{role}");
            assert!(!v.contains(&DELEGATIONS.to_string()), "{role}");
            assert!(!v.contains(&EDT_SEMAINE.to_string()), "{role}");
        }
        // Les pages restent distinctes pour l'élément de menu actif.
        assert!(!ent_web_ui::lien_actif(EDT_SEMAINE, REMPLACEMENTS));
        assert!(!ent_web_ui::lien_actif(EMPLOI_DU_TEMPS, EDT_SEMAINE));
    }

    #[test]
    fn assiduite_et_accueil_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!sans.contains(&ASSIDUITE.to_string()));
        assert!(!sans.contains(&ACCUEIL_ELEVE.to_string()));
        let vs = DroitsMoteur::new(vec![droit("absences.lire_motif", "etablissement")]);
        let a = adresses(droits_du_role("cpe"), &vs);
        assert!(a.contains(&ASSIDUITE.to_string()));
        assert!(!a.contains(&ACCUEIL_ELEVE.to_string()));
        let accueil = DroitsMoteur::new(vec![droit("absences.declarer", "etablissement")]);
        let a = adresses(droits_du_role("accueil"), &accueil);
        assert!(a.contains(&ACCUEIL_ELEVE.to_string()));
        assert!(!a.contains(&ASSIDUITE.to_string()));
    }

    #[test]
    fn les_absences_des_personnels_suivent_les_droits_du_moteur() {
        // « Mes absences » et « Mes remplacements » : tout le personnel ; jamais les familles ni les élèves.
        for role in ["prof", "cpe", "administratif", "compta", "accueil"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(v.contains(&MES_ABSENCES_PERSONNEL.to_string()), "{role}");
            assert!(v.contains(&MES_REMPLACEMENTS.to_string()), "{role}");
        }
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(!v.contains(&MES_ABSENCES_PERSONNEL.to_string()), "{role}");
            assert!(!v.contains(&CE_MATIN.to_string()), "{role}");
        }
        // Files et « ce matin » : seulement avec les droits correspondants du moteur.
        let sans = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!sans.contains(&FILES_ABSENCES_PERSONNEL.to_string()));
        assert!(!sans.contains(&CE_MATIN.to_string()));
        let valideur =
            DroitsMoteur::new(vec![droit("personnels.absences.valider", "etablissement")]);
        assert!(adresses(droits_du_role("prof"), &valideur)
            .contains(&FILES_ABSENCES_PERSONNEL.to_string()));
        let instructeur = DroitsMoteur::new(vec![droit(
            "personnels.absences.instruire",
            "etablissement",
        )]);
        assert!(adresses(droits_du_role("compta"), &instructeur)
            .contains(&FILES_ABSENCES_PERSONNEL.to_string()));
        let organisation = DroitsMoteur::new(vec![droit(
            "personnels.absences.lire_organisation",
            "etablissement",
        )]);
        let v = adresses(droits_du_role("cpe"), &organisation);
        assert!(v.contains(&CE_MATIN.to_string()));
        assert!(
            !v.contains(&FILES_ABSENCES_PERSONNEL.to_string()),
            "lire l'organisation n'ouvre pas les files"
        );
        // Signaler (accueil, vie scolaire) : droit `signaler` seulement.
        let signaler =
            DroitsMoteur::new(vec![droit("personnels.absences.signaler", "etablissement")]);
        assert!(
            adresses(droits_du_role("accueil"), &signaler).contains(&SIGNALER_ABSENCE.to_string())
        );
        assert!(
            !adresses(droits_du_role("accueil"), &DroitsMoteur::default())
                .contains(&SIGNALER_ABSENCE.to_string())
        );
        // Les pages restent distinctes pour l'élément de menu actif.
        assert!(!ent_web_ui::lien_actif(
            MES_ABSENCES_PERSONNEL,
            FILES_ABSENCES_PERSONNEL
        ));
        assert!(!ent_web_ui::lien_actif(
            MES_ABSENCES_PERSONNEL,
            SIGNALER_ABSENCE
        ));
    }

    #[test]
    fn examens_suivent_les_droits_du_moteur() {
        for role in ["prof", "cpe", "administratif", "accueil", "direction"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(!v.contains(&EXAMENS.to_string()), "{role}");
        }
        for action in ["examens.session_gerer", "examens.parametrer"] {
            let v = adresses(
                droits_du_role("administratif"),
                &DroitsMoteur::new(vec![droit(action, "etablissement")]),
            );
            assert!(v.contains(&EXAMENS.to_string()), "{action}");
        }
        // Chemins disjoints : « lien_actif » compare par préfixe, les sous-écrans n'ont pas d'entrée de menu.
        assert!(ent_web_ui::lien_actif(EXAMENS, EXAMENS_CALENDRIER));
    }

    #[test]
    fn heures_rcd_et_reglages_suivent_les_droits_du_moteur() {
        // Aucune entrée sans droit du moteur (les rôles de base n'en voient aucune).
        for role in [
            "prof",
            "cpe",
            "administratif",
            "compta",
            "accueil",
            "direction",
        ] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            for a in [ETATS_HEURES, RCD, PARAMETRAGE_ABSENCES] {
                assert!(!v.contains(&a.to_string()), "{role} {a}");
            }
        }
        let a = |action: &str| {
            adresses(
                droits_du_role("administratif"),
                &DroitsMoteur::new(vec![droit(action, "etablissement")]),
            )
        };
        for action in [
            "personnels.heures.valider",
            "personnels.heures.lire",
            "personnels.heures.exporter",
            "personnels.heures.signer",
            "personnels.paie.absences",
        ] {
            assert!(a(action).contains(&ETATS_HEURES.to_string()), "{action}");
        }
        assert!(a("personnels.rcd.gerer").contains(&RCD.to_string()));
        assert!(a("personnels.rcd.remontee").contains(&RCD.to_string()));
        assert!(a("personnels.absences.parametrer").contains(&PARAMETRAGE_ABSENCES.to_string()));
        assert!(!a("personnels.rcd.gerer").contains(&ETATS_HEURES.to_string()));
        // Chemins disjoints : « lien_actif » compare par préfixe.
        for (x, y) in [
            (ETATS_HEURES, MES_HEURES),
            (RCD, MES_HEURES),
            (MES_REMPLACEMENTS, MES_HEURES),
            (PARAMETRAGE_ABSENCES, RCD),
        ] {
            assert!(!ent_web_ui::lien_actif(x, y), "{x} / {y}");
            assert!(!ent_web_ui::lien_actif(y, x), "{y} / {x}");
        }
    }

    #[test]
    fn un_role_parametre_ouvre_la_journee_sans_le_profil() {
        // Un professeur qui reçoit « absences.declarer » voit « Journée » (l'accueil), pas « Vie scolaire ».
        let moteur = DroitsMoteur::new(vec![droit("absences.declarer", "etablissement")]);
        let v = adresses(droits_du_role("prof"), &moteur);
        assert!(v.contains(&JOURNEE.to_string()));
        assert!(!v.contains(&VIE_SCOLAIRE.to_string()));
    }

    #[test]
    fn sante_et_accompagnement_selon_les_droits_du_moteur() {
        let sante = DroitsMoteur::new(vec![droit("sante.lire", "etablissement")]);
        let v = adresses(droits_du_role("infirmerie"), &sante);
        assert!(v.contains(&INFIRMERIE.to_string()));
        assert!(!v.contains(&ACCOMPAGNEMENT.to_string()));
        let acc = DroitsMoteur::new(vec![droit("accompagnement.gerer", "etablissement")]);
        // Socle 34 S12 : plus d'entrée « Accompagnement » ; l'ancien écran se rejoint depuis l'inclusion.
        assert!(!adresses(droits_du_role("direction"), &acc).contains(&ACCOMPAGNEMENT.to_string()));
        // Professeur : « Aménagements » (ses élèves), ni infirmerie ni accompagnement.
        let prof = DroitsMoteur::new(vec![
            droit("amenagements.lire", "mes_classes"),
            droit("contraintes.lire", "mes_classes"),
        ]);
        let v = adresses(droits_du_role("prof"), &prof);
        assert!(v.contains(&AMENAGEMENTS.to_string()));
        assert!(!v.contains(&INFIRMERIE.to_string()) && !v.contains(&ACCOMPAGNEMENT.to_string()));
        // Sans réponse du moteur, aucune de ces entrées n'apparaît.
        let seul = adresses(droits_du_role("infirmerie"), &DroitsMoteur::default());
        for absent in [INFIRMERIE, ACCOMPAGNEMENT, AMENAGEMENTS] {
            assert!(!seul.contains(&absent.to_string()));
        }
    }

    #[test]
    fn les_demandes_d_eleves_ont_leur_entree_pour_qui_les_traite() {
        let droit_traiter =
            DroitsMoteur::new(vec![droit("suivi.demande.traiter", "etablissement")]);
        assert!(
            adresses(droits_du_role("psy"), &droit_traiter).contains(&DEMANDES_ELEVES.to_string())
        );
        let sans = adresses(droits_du_role("psy"), &DroitsMoteur::default());
        assert!(!sans.contains(&DEMANDES_ELEVES.to_string()));
    }

    #[test]
    fn chaque_ecran_du_suivi_a_son_entree_selon_le_droit() {
        for (action, attendue) in [
            ("suivi.preoccupation.signaler", SUIVI_PREOCCUPATION),
            ("suivi.preoccupation.traiter", SUIVI_FILE),
            ("suivi.ip.lire", SUIVI_PROTECTION),
            ("suivi.psy.saisir", SUIVI_PSY),
            ("suivi.psy.saisir", SUIVI_REPRISE),
            ("suivi.communication.lire", SUIVI_COMMUNICATIONS),
            ("suivi.veille.lire", SUIVI_VEILLE),
            ("suivi.fonds_social.decider", SUIVI_FONDS_SOCIAL),
            ("suivi.conservation.gerer", SUIVI_CONSERVATION),
            ("suivi.niveau.gerer", SUIVI_CONFIGURATION),
        ] {
            let moteur = DroitsMoteur::new(vec![droit(action, "etablissement")]);
            let v = adresses(droits_du_role("direction"), &moteur);
            assert!(v.contains(&attendue.to_string()), "{action}");
            let sans = adresses(droits_du_role("direction"), &DroitsMoteur::default());
            assert!(!sans.contains(&attendue.to_string()), "{action}");
        }
    }

    #[test]
    fn l_orientation_est_ouverte_au_professeur_principal_et_aux_familles() {
        let pp = DroitsMoteur::new(vec![droit("conseils.gerer", "mon_perimetre")]);
        assert!(adresses(droits_du_role("prof"), &pp).contains(&ORIENTATION.to_string()));
        let prof = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!prof.contains(&ORIENTATION.to_string()));
        assert!(!prof.contains(&MON_ORIENTATION.to_string()));
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(v.contains(&MON_ORIENTATION.to_string()), "{role}");
        }
    }

    #[test]
    fn le_cdi_suit_le_moteur_et_le_profil() {
        // Personnel : l'entrée « CDI » n'existe que si le moteur accorde la lecture du catalogue.
        let lecture = DroitsMoteur::new(vec![droit("cdi.lire", "etablissement")]);
        assert!(adresses(droits_du_role("prof"), &lecture).contains(&CDI.to_string()));
        assert!(
            !adresses(droits_du_role("prof"), &DroitsMoteur::default()).contains(&CDI.to_string())
        );
        // Élève : ses prêts, jamais le catalogue du personnel ; famille : l'enfant, en nombres.
        let eleve = adresses(droits_du_role("eleve"), &DroitsMoteur::default());
        assert!(eleve.contains(&CDI_MES_PRETS.to_string()) && !eleve.contains(&CDI.to_string()));
        let parent = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(
            parent.contains(&CDI_FAMILLE.to_string())
                && !parent.contains(&CDI_MES_PRETS.to_string())
        );
    }

    #[test]
    fn famille_et_eleve_ne_voient_aucun_ecran_d_administration() {
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert_eq!(
            v,
            [
                ACCUEIL,
                A_FAIRE,
                DEMANDES,
                MES_DEMANDES,
                MON_AGENDA,
                REUNIONS,
                ABONNEMENT_AGENDA,
                SESSIONS,
                CHANGEMENTS_EDT,
                AGENDA,
                MON_CAHIER,
                ADRESSE_MA_PREVENTION,
                EVALUATIONS,
                ABSENCES,
                PROCEDURE_FAMILLE,
                MES_DOCUMENTS,
                SIGNATURES,
                SPECIALITES,
                REPARTITION,
                EXAMENS_MES_CONVOCATIONS,
                RENDEZ_VOUS,
                MES_RENDEZ_VOUS,
                VISIO,
                FORMULAIRES,
                FORMULAIRES_A_REPONDRE,
                INFORMATIONS,
                SANTE_ENFANT,
                ACTIVITES_ENFANT,
                SIGNALER_CHANGEMENT,
                MES_PROCURATIONS,
                VOYAGES,
                AUTORISATIONS,
                INTERNAT_FAMILLE,
                CDI_FAMILLE,
                FICHES_DIALOGUE,
                MESSAGES,
                SORTIES_EXCEPTIONNELLES,
                LES_ENSEIGNANTS,
                MON_MATERIEL,
                PERTES,
                MON_ASSOCIATION_SPORTIVE,
                MES_CONVENTIONS_STAGE,
                MES_PARTENARIATS,
                REINSCRIPTION,
                MES_FACTURES,
                REPARTITION_PAYEURS,
                MES_INFORMATIONS,
                MES_COORDONNEES,
                ETABLISSEMENT_EN_CHIFFRES,
                MON_ORIENTATION,
                REPAS_FAMILLE,
                CHANGEMENT_ENSEIGNEMENT,
                MENUS_CANTINE
            ]
        );
        // Un parent ne voit jamais la comptabilité, même si le moteur répondait par erreur.
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(!v.contains(&COMPTABILITE.to_string()));
    }

    #[test]
    fn sorties_selon_le_moteur_pour_le_personnel_et_pour_les_familles() {
        // Personnel : l'entrée vient du droit `voyages.annuaire` du moteur (jamais du profil seul).
        let sans = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!sans.contains(&VOYAGES.to_string()));
        let avec = DroitsMoteur::new(vec![droit("voyages.annuaire", "etablissement")]);
        assert!(adresses(droits_du_role("prof"), &avec).contains(&VOYAGES.to_string()));
        // Familles et élèves : l'écran montre les sorties de leur enfant.
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(v.contains(&VOYAGES.to_string()), "{role}");
        }
    }

    #[test]
    fn evaluations_selon_les_droits_sur_les_notes() {
        // Personnel : seulement avec « notes.lire » ou « notes.saisir » (quelle que soit la portée).
        let sans = adresses(droits_du_role("compta"), &DroitsMoteur::default());
        assert!(!sans.contains(&EVALUATIONS.to_string()));
        let prof = DroitsMoteur::new(vec![droit("notes.saisir", "mes_classes")]);
        assert!(adresses(droits_du_role("prof"), &prof).contains(&EVALUATIONS.to_string()));
        let eleve = adresses(droits_du_role("eleve"), &DroitsMoteur::default());
        assert!(eleve.contains(&EVALUATIONS.to_string()));
    }

    #[test]
    fn communication_selon_les_droits_effectifs() {
        let moteur = DroitsMoteur::new(vec![
            droit("campagnes.lancer", "etablissement"),
            droit("rencontres.gerer", "etablissement"),
            droit("formulaires.gerer", "etablissement"),
        ]);
        let v = adresses(droits_du_role("direction"), &moteur);
        for attendu in [CAMPAGNES, RENCONTRES, FORMULAIRES] {
            assert!(
                v.contains(&attendu.to_string()),
                "{attendu} manquant : {v:?}"
            );
        }
        // Sans réponse du moteur, aucune entrée de gestion ; la famille garde les siennes.
        let seul = adresses(droits_du_role("direction"), &DroitsMoteur::default());
        for absent in [CAMPAGNES, RENCONTRES, FORMULAIRES] {
            assert!(!seul.contains(&absent.to_string()));
        }
        // Un professeur avec « campagnes.lancer » sur ses classes voit « Campagnes ».
        let p = DroitsMoteur::new(vec![droit("campagnes.lancer", "designes")]);
        assert!(adresses(droits_du_role("prof"), &p).contains(&CAMPAGNES.to_string()));
        // La gestion des rencontres exige la portée établissement.
        let r = DroitsMoteur::new(vec![droit("rencontres.gerer", "mes_classes")]);
        assert!(!adresses(droits_du_role("prof"), &r).contains(&RENCONTRES.to_string()));
    }

    #[test]
    fn les_deux_entrees_de_formulaires_ont_des_libelles_distincts() {
        for role in ["parent", "eleve"] {
            let v = entrees(droits_du_role(role));
            let libelle = |h: &str| v.iter().find(|e| e.href == h).map(|e| e.libelle.clone());
            assert_eq!(
                libelle(FORMULAIRES).as_deref(),
                Some("Autorisations et consentements"),
                "{role}"
            );
            assert_eq!(
                libelle(FORMULAIRES_A_REPONDRE).as_deref(),
                Some("Formulaires à remplir"),
                "{role}"
            );
        }
    }

    #[test]
    fn accueil_et_messages_restent_dans_la_barre_du_telephone() {
        let epingles = entrees_epinglees();
        for role in ["parent", "eleve"] {
            let barre: Vec<String> = entrees(droits_du_role(role))
                .into_iter()
                .map(|e| e.href)
                .filter(|h| epingles.contains(h))
                .collect();
            assert!(barre.contains(&ACCUEIL.to_string()), "{role}");
            assert!(barre.contains(&MESSAGES.to_string()), "{role}");
            // Quatre onglets au plus, à côté de « Plus », sur 390 px.
            assert!(barre.len() <= 4, "{role} : {barre:?}");
        }
    }

    #[test]
    fn roles_et_droits_pour_l_administration_seulement() {
        for role in ["admin", "direction"] {
            let v: Vec<String> = entrees(droits_du_role(role))
                .into_iter()
                .map(|e| e.href)
                .collect();
            assert_eq!(v.last().map(String::as_str), Some(ROLES), "{role}");
        }
        for role in ["prof", "cpe", "administratif", "compta", "parent", "eleve"] {
            assert!(
                entrees(droits_du_role(role))
                    .iter()
                    .all(|e| e.href != ROLES),
                "{role}"
            );
        }
        // « Rôles et droits » est actif sur ses sous-pages (édition, responsables des groupes).
        assert!(ent_web_ui::lien_actif(ROLES, ROLES_GROUPES));
        assert!(ent_web_ui::lien_actif(
            ROLES,
            "/web/direction/roles/6f1c3c80"
        ));
        assert!(!ent_web_ui::lien_actif(ROLES, POLITIQUE_SECURITE));
    }

    #[test]
    fn suivi_des_autorisations_reserve_a_qui_les_gere() {
        let gerer = DroitsMoteur::new(vec![droit("autorisations.gerer", "etablissement")]);
        assert!(adresses(droits_du_role("administratif"), &gerer)
            .contains(&SUIVI_AUTORISATIONS.to_string()));
        assert!(adresses(droits_du_role("administratif"), &gerer)
            .contains(&COHERENCE_ACCORDS.to_string()));
        assert!(
            !adresses(droits_du_role("parent"), &gerer).contains(&COHERENCE_ACCORDS.to_string())
        );
        assert!(
            !adresses(droits_du_role("parent"), &gerer).contains(&SUIVI_AUTORISATIONS.to_string())
        );
        assert!(
            !adresses(droits_du_role("administratif"), &DroitsMoteur::default())
                .contains(&SUIVI_AUTORISATIONS.to_string())
        );
    }

    #[test]
    fn comptabilite_selon_le_moteur_de_droits() {
        let lire = DroitsMoteur::new(vec![droit("facturation.lire", "etablissement")]);
        let v = adresses(droits_du_role("administratif"), &lire);
        assert!(v.contains(&COMPTABILITE.to_string()));
        assert!(lire.peut_lire_facturation() && !lire.peut_gerer_facturation());
        let gerer = DroitsMoteur::new(vec![droit("facturation.gerer", "etablissement")]);
        assert!(gerer.peut_lire_facturation() && gerer.peut_gerer_facturation());
        let v = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!v.contains(&COMPTABILITE.to_string()));
    }

    /// Socle 18 : « Créer un formulaire » selon le moteur de droits ; « Formulaires à remplir » pour les familles et élèves.
    #[test]
    fn formulaires_du_moteur_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!sans.contains(&FORMULAIRES_FRM.to_string()));
        for action in ["formulaires.creer", "formulaires.valider"] {
            let moteur = DroitsMoteur::new(vec![droit(action, "mes_classes")]);
            assert!(
                adresses(droits_du_role("prof"), &moteur).contains(&FORMULAIRES_FRM.to_string()),
                "{action}"
            );
        }
        let gerer = DroitsMoteur::new(vec![droit("formulaires.gerer", "etablissement")]);
        assert!(adresses(droits_du_role("administratif"), &gerer)
            .contains(&FORMULAIRES_FRM.to_string()));
        for role in ["parent", "eleve"] {
            let v = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(v.contains(&FORMULAIRES_A_REPONDRE.to_string()), "{role}");
            assert!(!v.contains(&FORMULAIRES_FRM.to_string()), "{role}");
        }
        let prof = adresses(droits_du_role("prof"), &DroitsMoteur::default());
        assert!(!prof.contains(&FORMULAIRES_A_REPONDRE.to_string()));
    }

    /// Socle 48 : les écritures n'apparaissent qu'avec `comptabilite.lire` (aucun rôle par défaut).
    #[test]
    fn ecritures_comptables_selon_le_moteur_de_droits() {
        let lire = DroitsMoteur::new(vec![droit("comptabilite.lire", "etablissement")]);
        let v = adresses(droits_du_role("administratif"), &lire);
        assert!(v.contains(&ECRITURES_COMPTABLES.to_string()));
        let v = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!v.contains(&ECRITURES_COMPTABLES.to_string()));
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(!v.contains(&ECRITURES_COMPTABLES.to_string()));
    }

    /// Socle 48 (CG-W1, CG-W2) : fournisseurs et achats selon les droits du moteur, jamais pour un parent.
    #[test]
    fn fournisseurs_et_achats_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!sans.contains(&FOURNISSEURS.to_string()));
        assert!(!sans.contains(&ACHATS.to_string()));
        let gerer = DroitsMoteur::new(vec![droit("fournisseurs.gerer", "etablissement")]);
        let v = adresses(droits_du_role("administratif"), &gerer);
        assert!(v.contains(&FOURNISSEURS.to_string()));
        assert!(!v.contains(&ACHATS.to_string()));
        let demander = DroitsMoteur::new(vec![droit("achats.demander", "etablissement")]);
        let v = adresses(droits_du_role("prof"), &demander);
        assert!(v.contains(&ACHATS.to_string()));
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(!v.contains(&ACHATS.to_string()));
    }

    /// Socle 48 (CG4a) : contrats et abonnements pour les achats et le budget, jamais pour un parent ni sans droit.
    #[test]
    fn contrats_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!sans.contains(&CONTRATS.to_string()));
        for d in ["achats.commander", "achats.valider", "budget.voter"] {
            let m = DroitsMoteur::new(vec![droit(d, "etablissement")]);
            assert!(
                adresses(droits_du_role("administratif"), &m).contains(&CONTRATS.to_string()),
                "{d}"
            );
        }
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(!v.contains(&CONTRATS.to_string()));
        assert!(!v.contains(&CATALOGUE_ACHATS.to_string()));
        let demander = DroitsMoteur::new(vec![droit("achats.demander", "etablissement")]);
        let v = adresses(droits_du_role("prof"), &demander);
        assert!(v.contains(&CATALOGUE_ACHATS.to_string()) && !v.contains(&CONTRATS.to_string()));
    }

    /// Socle 48 (CG6b) : notes de frais pour qui dépose, valide, comptabilise ou rembourse ; jamais pour un parent.
    #[test]
    fn notes_de_frais_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!sans.contains(&NOTES_FRAIS.to_string()));
        for code in [
            "achats.demander",
            "achats.valider",
            "comptabilite.saisir",
            "paiements_fournisseurs.valider",
        ] {
            let m = DroitsMoteur::new(vec![droit(code, "etablissement")]);
            let v = adresses(droits_du_role("prof"), &m);
            assert!(v.contains(&NOTES_FRAIS.to_string()), "{code}");
        }
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(!v.contains(&NOTES_FRAIS.to_string()));
    }

    /// Socle 48 (CG3b) : achats récurrents pour qui demande, valide ou commande ; jamais pour un parent.
    #[test]
    fn achats_recurrents_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!sans.contains(&ACHATS_RECURRENTS.to_string()));
        for code in ["achats.demander", "achats.valider", "achats.commander"] {
            let m = DroitsMoteur::new(vec![droit(code, "etablissement")]);
            let v = adresses(droits_du_role("prof"), &m);
            assert!(v.contains(&ACHATS_RECURRENTS.to_string()), "{code}");
        }
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(!v.contains(&ACHATS_RECURRENTS.to_string()));
    }

    /// Socle 48 (CG-W3, CG-W4) : factures et paiements fournisseurs selon les droits du moteur.
    #[test]
    fn factures_et_paiements_fournisseurs_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!sans.contains(&FACTURES_FOURNISSEURS.to_string()));
        assert!(!sans.contains(&PAIEMENTS_FOURNISSEURS.to_string()));
        let d = DroitsMoteur::new(vec![droit(
            "factures_fournisseurs.deposer",
            "etablissement",
        )]);
        let v = adresses(droits_du_role("administratif"), &d);
        assert!(v.contains(&FACTURES_FOURNISSEURS.to_string()));
        assert!(!v.contains(&PAIEMENTS_FOURNISSEURS.to_string()));
        let p = DroitsMoteur::new(vec![droit(
            "paiements_fournisseurs.valider",
            "etablissement",
        )]);
        let v = adresses(droits_du_role("administratif"), &p);
        assert!(v.contains(&PAIEMENTS_FOURNISSEURS.to_string()));
        let v = adresses(droits_du_role("parent"), &DroitsMoteur::default());
        assert!(!v.contains(&PAIEMENTS_FOURNISSEURS.to_string()));
    }

    /// Socle 48 (CG20) : chacun des trois droits des factures fournisseurs ouvre l'écran des pièces entrantes.
    #[test]
    fn pieces_entrantes_selon_le_moteur_de_droits() {
        for code in [
            "factures_fournisseurs.deposer",
            "factures_fournisseurs.gerer",
            "factures_fournisseurs.valider",
        ] {
            let d = DroitsMoteur::new(vec![droit(code, "etablissement")]);
            let v = adresses(droits_du_role("administratif"), &d);
            assert!(v.contains(&PIECES_ENTRANTES.to_string()), "{code}");
        }
        let sans = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!sans.contains(&PIECES_ENTRANTES.to_string()));
    }

    /// Socle 48, trésorerie : l'entrée n'apparaît qu'avec un droit `tresorerie.*` (aucun rôle par défaut).
    #[test]
    fn tresorerie_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("administratif"), &DroitsMoteur::default());
        assert!(!sans.contains(&TRESORERIE.to_string()));
        for action in ["tresorerie.lire", "tresorerie.gerer", "tresorerie.signer"] {
            let moteur = DroitsMoteur::new(vec![droit(action, "etablissement")]);
            assert!(
                adresses(droits_du_role("administratif"), &moteur)
                    .contains(&TRESORERIE.to_string()),
                "{action}"
            );
        }
    }

    /// Socle 29 (P4) : « Mes files » pour qui a un droit de file ET le droit de prendre ; la supervision
    /// pour `afaire.superviser` seulement. Un professeur sans droit de file n'a rien (le serveur reste juge).
    #[test]
    fn les_files_selon_le_moteur_de_droits() {
        let sans = adresses(droits_du_role("cpe"), &DroitsMoteur::default());
        assert!(
            !sans.contains(&MES_FILES.to_string()),
            "rien avant la réponse du moteur"
        );
        let cpe = DroitsMoteur::new(vec![droit("afaire.file.prendre", "etablissement")]);
        let v = adresses(droits_du_role("cpe"), &cpe);
        assert!(v.contains(&MES_FILES.to_string()) && !v.contains(&SUPERVISION_FILES.to_string()));
        let prof = adresses(droits_du_role("prof"), &cpe);
        assert!(
            !prof.contains(&MES_FILES.to_string()),
            "un professeur n'est membre d'aucune file"
        );
        // Un droit délégué de justifier rejoint la file le temps de la délégation.
        let delegue = DroitsMoteur::new(vec![
            droit("afaire.file.prendre", "etablissement"),
            droit("absences.justifier", "etablissement"),
        ]);
        assert!(adresses(droits_du_role("prof"), &delegue).contains(&MES_FILES.to_string()));
        let direction = DroitsMoteur::new(vec![
            droit("afaire.file.prendre", "etablissement"),
            droit("afaire.superviser", "etablissement"),
            droit("liens.suspendre", "etablissement"),
        ]);
        let v = adresses(droits_du_role("direction"), &direction);
        assert!(v.contains(&MES_FILES.to_string()) && v.contains(&SUPERVISION_FILES.to_string()));
        assert!(
            !adresses(droits_du_role("parent"), &DroitsMoteur::default())
                .contains(&MES_FILES.to_string())
        );
    }

    /// Socle 29 (P5) : la recherche pour le personnel qui a `recherche.globale` ; les blocages pour l'administrateur.
    #[test]
    fn la_recherche_selon_le_moteur_de_droits() {
        assert!(!adresses(droits_du_role("prof"), &DroitsMoteur::default())
            .contains(&RECHERCHE.to_string()));
        let m = DroitsMoteur::new(vec![droit("recherche.globale", "etablissement")]);
        let v = adresses(droits_du_role("prof"), &m);
        assert!(v.contains(&RECHERCHE.to_string()) && !v.contains(&BLOCAGES_RECHERCHE.to_string()));
        assert!(
            !adresses(droits_du_role("parent"), &m).contains(&RECHERCHE.to_string()),
            "pas pour les familles"
        );
        let admin = DroitsMoteur::new(vec![droit("recherche.debloquer", "etablissement")]);
        assert!(adresses(droits_du_role("admin"), &admin).contains(&BLOCAGES_RECHERCHE.to_string()));
    }

    /// Socle 2 (E9a) : « Élèves » pour le personnel qui a l'annuaire, jamais pour les familles.
    #[test]
    fn la_liste_des_eleves_selon_le_moteur_de_droits() {
        assert!(!adresses(droits_du_role("prof"), &DroitsMoteur::default())
            .contains(&ELEVES.to_string()));
        let m = DroitsMoteur::new(vec![droit("eleves.annuaire", "mes_classes")]);
        assert!(
            adresses(droits_du_role("prof"), &m).contains(&ELEVES.to_string()),
            "le professeur : son périmètre"
        );
        let tout = DroitsMoteur::new(vec![droit("eleves.annuaire", "etablissement")]);
        assert!(adresses(droits_du_role("administratif"), &tout).contains(&ELEVES.to_string()));
        assert!(
            !adresses(droits_du_role("parent"), &tout).contains(&ELEVES.to_string()),
            "pas pour les familles"
        );
        assert!(!adresses(droits_du_role("eleve"), &tout).contains(&ELEVES.to_string()));
    }

    /// Socle 28, MS8 : le support est proposé à qui peut lui écrire, jamais aux familles ni aux professeurs.
    #[test]
    fn le_support_selon_le_moteur_de_droits() {
        let m = DroitsMoteur::new(vec![droit("support.demander", "etablissement")]);
        let support = SUPPORT.to_string();
        assert!(adresses(droits_du_role("direction"), &m).contains(&support));
        assert!(adresses(droits_du_role("administratif"), &m).contains(&support));
        for role in ["prof", "parent", "eleve"] {
            let l = adresses(droits_du_role(role), &DroitsMoteur::default());
            assert!(!l.contains(&support), "{role}");
        }
    }

    #[test]
    fn module_ferme_quitte_le_menu_et_chaque_module_a_ses_ecrans() {
        use ent_types::mise_en_service::MODULES as CATALOGUE;
        let l = vec![
            entree("CDI", "/web/cdi/mes-prets", NomIcone::Personne),
            entree("Accueil", "/web", NomIcone::Accueil),
        ];
        let v = sans_modules_fermes(l.clone(), &["cdi".to_string()]);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].href, "/web");
        assert_eq!(sans_modules_fermes(l, &[]).len(), 2);
        let routes = include_str!("../lib.rs");
        for m in CATALOGUE {
            for w in m.web {
                let s = w.trim_start_matches("/web/");
                let connu = [format!("path!(\"{s}\")"), format!("path!(\"{s}/")]
                    .iter()
                    .any(|r| routes.contains(r.as_str()));
                assert!(connu, "{} : aucun écran sous {w}", m.code);
            }
        }
    }

    #[test]
    fn compteur_de_messages_non_lus() {
        assert_eq!(libelle_compteur(0), None);
        assert_eq!(libelle_compteur(-3), None);
        assert_eq!(libelle_compteur(7).as_deref(), Some("7"));
        assert_eq!(libelle_compteur(250).as_deref(), Some("99+"));
        let e = avec_compteur_messages(entrees(droits_du_role("prof")), 3);
        let badges: Vec<_> = e.iter().map(|x| x.badge.clone()).collect();
        assert_eq!(badges.last().unwrap().as_deref(), Some("3"));
        assert!(badges[..badges.len() - 1].iter().all(Option::is_none));
        let sans = avec_compteur_messages(entrees(droits_du_role("compta")), 3);
        assert!(sans.iter().all(|x| x.badge.is_none()));
    }

    #[test]
    fn le_compte_est_accessible_a_tous_les_profils() {
        let liens = liens_compte();
        assert_eq!(liens.len(), 5);
        assert_eq!(liens[3].href, MES_DONNEES);
        assert_eq!(liens[4].href, AIDE, "l'aide est ouverte à tous");
        assert_eq!(liens[0].href, SECURITE);
        assert_eq!(liens[1].href, MON_ACCUEIL, "chacun règle son accueil");
        assert_eq!(
            liens[2].href, NOTIFICATIONS,
            "préférences de notification pour tous"
        );
        assert_eq!(avec_espaces(liens_compte(), false).len(), 5);
        assert_eq!(avec_espaces(liens_compte(), true)[0].href, ESPACES);
        // Le lien « Compte » est actif sur ses sous-pages, pas sur la politique de l'établissement.
        assert!(ent_web_ui::lien_actif(SECURITE, "/web/securite"));
        assert!(!ent_web_ui::lien_actif(SECURITE, POLITIQUE_SECURITE));
    }

    #[test]
    fn rail_sur_les_ecrans_de_saisie() {
        assert!(ecran_de_saisie("/web/appel"));
        assert!(!ecran_de_saisie("/web"));
        assert!(!ecran_de_saisie("/web/emploi-du-temps"));
    }
}

#[cfg(test)]
mod tests_inclusion {
    use super::*;
    use ent_types::inclusion::MesAccesInclusionDto;

    #[test]
    fn l_entree_inclusion_suit_la_sonde_du_serveur() {
        let base = vec![entree("Aujourd'hui", ACCUEIL, NomIcone::Accueil)];
        let sans = avec_inclusion(base.clone(), &AccesInclusion::default());
        assert_eq!(sans.len(), 1, "rien tant que la sonde n'a pas répondu");
        let avec = avec_inclusion(
            base,
            &AccesInclusion::new(MesAccesInclusionDto {
                eleve: true,
                ..Default::default()
            }),
        );
        assert!(avec.iter().any(|e| e.href == INCLUSION));
        // Chemins disjoints : l'inclusion ne s'allume pas sur l'accompagnement ni l'inverse.
        assert!(!ent_web_ui::lien_actif(ACCOMPAGNEMENT, INCLUSION));
        assert!(!ent_web_ui::lien_actif(INCLUSION, ACCOMPAGNEMENT));
    }

    #[test]
    fn les_factures_d_un_eleve_seulement_s_il_a_un_compte() {
        use crate::noyau::droits::droits_du_role;
        let a = |v: &[EntreeNav]| v.iter().any(|e| e.href == MES_FACTURES);
        let eleve = entrees(droits_du_role("eleve"));
        assert!(!a(&eleve));
        assert!(!a(&avec_factures_majeur(eleve.clone(), false)));
        assert!(a(&avec_factures_majeur(eleve.clone(), true)));
        let bourses = |v: &[EntreeNav]| v.iter().any(|e| e.href == MES_BOURSES);
        assert!(!bourses(&avec_bourses_majeur(eleve.clone(), false)));
        assert!(bourses(&avec_bourses_majeur(eleve.clone(), true)));
        assert!(avec_ma_commission(eleve, true)
            .iter()
            .any(|e| e.href == MA_COMMISSION));
    }

    #[test]
    fn le_professeur_des_ecoles_garde_les_seuls_ecrans_de_l_ecole() {
        let e = |h: &str| entree("x", h, NomIcone::Ecole);
        let reste: Vec<String> =
            sans_second_degre(vec![e(APPEL), e(APPEL_ECOLE), e(CAHIER), e(CAHIER_JOURNAL)])
                .into_iter()
                .map(|e| e.href)
                .collect();
        assert_eq!(reste, [APPEL_ECOLE, CAHIER_JOURNAL]);
    }
}

/// Un droit mal orthographié n'échoue nulle part : l'écran reste simplement caché, pour tout le monde.
#[cfg(test)]
mod tests_cles_de_droit {
    use std::collections::BTreeSet;
    use std::path::Path;

    fn sources(dossier: &Path, sortie: &mut String) {
        for e in std::fs::read_dir(dossier).unwrap() {
            let chemin = e.unwrap().path();
            if chemin.is_dir() {
                sources(&chemin, sortie);
            } else if chemin.extension().is_some_and(|x| x == "rs") {
                sortie.push_str(&std::fs::read_to_string(chemin).unwrap());
            }
        }
    }

    #[test]
    fn chaque_droit_teste_par_le_web_existe_sur_le_serveur() {
        let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let actions =
            std::fs::read_to_string(racine.join("../../../crates/ent-auth/src/actions.rs"))
                .unwrap();
        let mut web = String::new();
        sources(&racine.join("src"), &mut web);
        let cles: BTreeSet<&str> = web
            .split(".a(\"")
            .skip(1)
            .filter_map(|reste| reste.split_once('"').map(|(cle, _)| cle))
            .filter(|cle| {
                cle.contains('.')
                    && cle.chars().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'
                    })
            })
            .collect();
        assert!(cles.len() > 100, "le relevé des clés a changé de forme");
        let inconnues: Vec<_> = cles
            .into_iter()
            .filter(|cle| !actions.contains(&format!("\"{cle}\"")))
            .collect();
        assert!(
            inconnues.is_empty(),
            "droits inconnus du serveur : {inconnues:?}"
        );
    }
}
