//! Droits effectifs du moteur D-017 (`GET /roles/mes-droits`) : **affichage seulement**.
//!
//! Le profil de base (`droits.rs`) ne connaît pas les rôles paramétrés par l'établissement
//! (un professeur à qui l'on a ajouté `absences.declarer`, un secrétaire `referentiel.gerer`…).
//! Le moteur, lui, renvoie l'union du modèle du profil et des rôles attribués : la navigation
//! s'en sert pour proposer les écrans auxquels la personne a réellement droit. Le serveur reste
//! l'autorité : chaque route revérifie, et un refus (403) est traité comme tel.

use ent_web_api::DroitEffectif;

/// Portée « établissement entier » (code du catalogue `/roles/catalogue`).
const ETABLISSEMENT: &str = "etablissement";

/// Droits effectifs de la personne connectée (vide tant que la réponse n'est pas arrivée).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DroitsMoteur {
    droits: Vec<DroitEffectif>,
}

impl DroitsMoteur {
    pub fn new(droits: Vec<DroitEffectif>) -> Self {
        Self { droits }
    }

    /// La liste des droits est arrivée (vide tant que le serveur n'a pas répondu).
    pub fn charge(&self) -> bool {
        !self.droits.is_empty()
    }

    /// Possède l'action, quelle que soit la portée (classes, groupes, élèves désignés…).
    pub fn a(&self, action: &str) -> bool {
        self.droits.iter().any(|d| d.action == action)
    }

    /// Possède l'action sur tout l'établissement.
    pub fn a_etablissement(&self, action: &str) -> bool {
        self.droits
            .iter()
            .any(|d| d.action == action && d.portee == ETABLISSEMENT)
    }

    /// Possède l'action sur son périmètre (droit donné par une mission : professeur principal…).
    pub fn a_sur_perimetre(&self, action: &str) -> bool {
        self.droits
            .iter()
            .any(|d| d.action == action && d.portee == "mon_perimetre")
    }

    /// Consulter le référentiel (la gestion implique la lecture, comme côté serveur).
    pub fn peut_lire_referentiel(&self) -> bool {
        self.a_etablissement("referentiel.lire") || self.a_etablissement("referentiel.gerer")
    }

    pub fn peut_gerer_referentiel(&self) -> bool {
        self.a_etablissement("referentiel.gerer")
    }

    /// Vérifier les appels non faits ou incohérents, relancer l'enseignant.
    pub fn peut_verifier_appels(&self) -> bool {
        self.a("appel.verifier")
    }

    /// Enregistrer une absence annoncée à l'accueil.
    pub fn peut_declarer_absence(&self) -> bool {
        self.a("absences.declarer")
    }

    /// Donner une punition (professeur sur ses élèves, vie scolaire sur l'établissement).
    pub fn peut_donner_punition(&self) -> bool {
        self.a("punitions.donner")
    }

    /// Procédure disciplinaire, effacement des sanctions.
    pub fn peut_gerer_discipline(&self) -> bool {
        self.a("discipline.gerer")
    }

    /// Proposer ou décider les signalements d'assiduité.
    pub fn peut_signaler_assiduite(&self) -> bool {
        self.a("assiduite.signaler")
    }

    /// Créneaux, remplacements, annulations et déplacements de séances (`edt.gerer`).
    pub fn peut_gerer_edt(&self) -> bool {
        self.a("edt.gerer")
    }

    /// Consulter l'historique, les contrôles et l'aperçu des publications d'emploi du temps
    /// (`edt.publication_lire`, socle 10 T5).
    pub fn peut_lire_publications_edt(&self) -> bool {
        self.a("edt.publication_lire")
    }

    /// Publier ou diffuser une version d'emploi du temps (`edt.publier`).
    pub fn peut_publier_edt(&self) -> bool {
        self.a("edt.publier")
    }

    /// Revenir à la version précédente d'un emploi du temps (`edt.revenir_version`).
    pub fn peut_revenir_version_edt(&self) -> bool {
        self.a("edt.revenir_version")
    }

    /// Valider, refuser ou annuler une absence de personnel (`personnels.absences.valider`, socle 15) :
    /// droit distinct de `edt.gerer` (AR-07, AR-21). Un CPE qui organise les remplacements peut
    /// ne pas avoir ce droit : le bouton n'est alors pas proposé.
    pub fn peut_valider_absence_personnel(&self) -> bool {
        self.a("personnels.absences.valider")
    }

    /// Annuler en masse les cours d'une période (grève, fermeture) : `edt.annuler_masse`.
    pub fn peut_annuler_masse(&self) -> bool {
        self.a("edt.annuler_masse")
    }

    /// Accorder et révoquer des délégations de droits (`delegations.gerer`).
    pub fn peut_gerer_delegations(&self) -> bool {
        self.a("delegations.gerer")
    }

    /// Habiliter à signer et organiser l'intérim de direction (`signature.habiliter`, chef d'établissement).
    pub fn peut_habiliter_signature(&self) -> bool {
        self.a("signature.habiliter")
    }

    /// Fiche d'organisation d'un agent (`personnels.lire`, direction et secrétariat).
    pub fn peut_lire_personnels(&self) -> bool {
        self.a("personnels.lire")
    }

    /// Préparer et ouvrir la répartition des services (`services.gerer`, direction et secrétariat).
    pub fn peut_gerer_services(&self) -> bool {
        self.a("services.gerer")
    }

    /// Lire le tableau des échéances RH (`rh.echeances.lire`, socle 49).
    pub fn peut_lire_echeances_rh(&self) -> bool {
        self.a("rh.echeances.lire")
    }

    /// Tenir les dossiers RH : marquer une échéance faite, recalculer (`rh.dossier.gerer`, socle 49).
    pub fn peut_gerer_dossiers_rh(&self) -> bool {
        self.a("rh.dossier.gerer")
    }

    /// Lire les salariés et leurs contrats, sans la rémunération (`rh.dossier.lire`, socle 49).
    pub fn peut_lire_salaries_rh(&self) -> bool {
        self.a("rh.dossier.lire")
    }

    /// Préparer un contrat, sans le signer (`rh.contrat.preparer`, socle 49).
    pub fn peut_preparer_contrats(&self) -> bool {
        self.a("rh.contrat.preparer")
    }

    /// Attester la signature d'un contrat, au nom de la direction (`rh.contrat.signer`, socle 49).
    pub fn peut_signer_contrats(&self) -> bool {
        self.a("rh.contrat.signer")
    }

    /// Lire la rémunération de référence, avec journalisation (`paie.lire_remunerations`, socle 49).
    pub fn peut_lire_remunerations(&self) -> bool {
        self.a("paie.lire_remunerations")
    }

    /// Fixer la rémunération de référence (`paie.remunerations.gerer`, socle 49).
    pub fn peut_fixer_remunerations(&self) -> bool {
        self.a("paie.remunerations.gerer")
    }

    /// Gérer les postes à pourvoir, les candidatures et le registre unique (`rh.recruter`, socle 49, RH2c).
    pub fn peut_recruter_rh(&self) -> bool {
        self.a("rh.recruter")
    }

    /// Conduire les entretiens professionnels (`rh.entretiens.gerer`, socle 49, RH8).
    pub fn peut_gerer_entretiens_rh(&self) -> bool {
        self.a("rh.entretiens.gerer")
    }

    /// Décider les demandes et tenir le plan de formation (`rh.formation.gerer`, socle 49, RH8).
    pub fn peut_gerer_formation_rh(&self) -> bool {
        self.a("rh.formation.gerer")
    }

    /// Générer et déposer les déclarations sociales nominatives (`paie.dsn.generer`, socle 49, RH17).
    pub fn peut_generer_dsn(&self) -> bool {
        self.a("paie.dsn.generer")
    }

    /// Déposer une DSN (dépôt manuel) (`paie.dsn.deposer`, socle 49, RH17).
    pub fn peut_deposer_dsn(&self) -> bool {
        self.a("paie.dsn.deposer")
    }

    /// Paramétrer la paie : campagne de fin d'année, notes de version (`rh.parametrer`, socle 49).
    pub fn peut_parametrer_paie(&self) -> bool {
        self.a("rh.parametrer")
    }

    /// Voir les calculs de paie, avec nets et impôt de tous (`paie.calculer` ou `paie.valider`, R-RH58).
    pub fn peut_voir_montants_paie(&self) -> bool {
        self.a("paie.calculer") || self.a("paie.valider")
    }

    /// Consulter un bulletin sur motif, sans rien sur l'impôt (`paie.bulletins.lire`, socle 49).
    pub fn peut_lire_calculs_paie(&self) -> bool {
        self.a("paie.bulletins.lire")
    }

    /// Lancer et annuler un calcul de paie (`paie.calculer`, socle 49).
    pub fn peut_calculer_paie(&self) -> bool {
        self.a("paie.calculer")
    }

    /// Valider un calcul de paie, par un autre compte que celui qui l'a lancé (`paie.valider`, socle 49).
    pub fn peut_valider_paie(&self) -> bool {
        self.a("paie.valider")
    }

    /// Collecter, poser et valider les variables de paie du mois (`paie.variables.gerer`, socle 49).
    pub fn peut_gerer_variables_paie(&self) -> bool {
        self.a("paie.variables.gerer")
    }

    /// Décider une prime ou une indemnité (`paie.variables.decider`, direction ; jamais pour soi, socle 49).
    pub fn peut_decider_variables_paie(&self) -> bool {
        self.a("paie.variables.decider")
    }

    /// Arrêter ou rouvrir les variables du mois (`paie.arreter`, socle 49).
    pub fn peut_arreter_paie(&self) -> bool {
        self.a("paie.arreter")
    }

    /// Déclarer, annuler les heures complémentaires et supplémentaires (`rh.temps.gerer`, socle 49).
    pub fn peut_gerer_temps_rh(&self) -> bool {
        self.a("rh.temps.gerer")
    }

    /// Valider ou refuser une heure déclarée (`rh.temps.valider`, socle 49).
    pub fn peut_valider_temps_rh(&self) -> bool {
        self.a("rh.temps.valider")
    }

    /// Santé et sécurité au travail (`rh.sst.gerer`, socle 49).
    pub fn peut_gerer_sst(&self) -> bool {
        self.a("rh.sst.gerer")
    }

    /// Terminer ou annuler une mission du personnel (`missions.gerer`, direction et secrétariat).
    pub fn peut_gerer_missions(&self) -> bool {
        self.a("missions.gerer")
    }

    /// Créer un type de mission propre à l'établissement (`missions.types.gerer`).
    pub fn peut_gerer_types_mission(&self) -> bool {
        self.a("missions.types.gerer")
    }

    /// Constituer, modifier et clore les équipes du personnel (`equipes.gerer`).
    pub fn peut_gerer_equipes(&self) -> bool {
        self.a("equipes.gerer")
    }

    /// Certificats de parcours : tout membre du personnel qui trouve un élève (`eleves.annuaire`).
    pub fn peut_tenir_parcours(&self) -> bool {
        self.a("eleves.annuaire") || self.a("documents.emettre")
    }

    /// Trombinoscope et fiches d'urgence imprimés (le serveur revérifie élève par élève).
    pub fn peut_imprimer_trombinoscope(&self) -> bool {
        ["eleves.annuaire", "sante.urgence_lire"]
            .iter()
            .any(|a| self.a(a))
    }

    /// Cartes d'élève : réservées à qui gère la scolarité.
    pub fn peut_imprimer_cartes(&self) -> bool {
        self.a("eleves.scolarite.gerer")
    }

    /// Au moins un des courriers ou listes à produire (le serveur décide document par document).
    pub fn peut_produire_courriers(&self) -> bool {
        [
            "absences.justifier",
            "discipline.incidents.traiter",
            "conseils.planifier",
            "eleves.scolarite.gerer",
            "sorties.gerer",
            "documents.personnels.lire",
            "documents.emettre",
            "facturation.lire",
            "inscriptions.gerer",
        ]
        .iter()
        .any(|a| self.a(a))
    }

    /// Tenir le registre du courrier : enregistrer, affecter, classer, rechercher (`documents.courrier.gerer`).
    pub fn peut_gerer_courrier(&self) -> bool {
        self.a("documents.courrier.gerer")
    }

    /// Régler l'allure des documents : style, couleur, logo (`documents.modeles.parametrer`).
    pub fn peut_parametrer_documents(&self) -> bool {
        self.a("documents.modeles.parametrer")
    }

    /// Mettre un document émis à disposition d'une famille ou d'un élève (`documents.emettre`).
    pub fn peut_emettre_documents(&self) -> bool {
        self.a("documents.emettre")
    }

    /// Créer et modifier les agents et leurs engagements, dont le départ guidé (`personnels.gerer`).
    pub fn peut_gerer_personnels(&self) -> bool {
        self.a("personnels.gerer")
    }

    /// Restreindre l'affichage du nom d'un agent menacé (PRS-11).
    pub fn peut_proteger_identite(&self) -> bool {
        self.a("personnels.confidentiel.gerer")
    }

    /// Voir qui est de service (`planning.lire`) ou tenir le planning (`planning.gerer`).
    pub fn peut_lire_planning(&self) -> bool {
        self.a("planning.lire") || self.peut_gerer_planning()
    }

    pub fn peut_gerer_planning(&self) -> bool {
        self.a("planning.gerer")
    }

    /// Revue des accès du personnel et tableau de qualité (`acces.revue`, administration et direction).
    pub fn peut_revoir_acces(&self) -> bool {
        self.a("acces.revue")
    }

    /// Recueillir les vœux, arbitrer et publier la répartition à venir (`services.voeux`, direction).
    pub fn peut_recueillir_voeux(&self) -> bool {
        self.a("services.voeux")
    }

    /// Service dû, états de service, rémunération indicative des missions (`personnels.service_du.gerer`).
    pub fn peut_gerer_service_du(&self) -> bool {
        self.a("personnels.service_du.gerer")
    }

    /// Ouvrir une visite d'une journée ou un accès de secours (`acces.temporaire`, administration et direction).
    pub fn peut_ouvrir_acces_temporaire(&self) -> bool {
        self.a("acces.temporaire")
    }

    /// Gérer les activités périscolaires : inscriptions, séances, appel (`periscolaire.gerer`).
    pub fn peut_gerer_periscolaire(&self) -> bool {
        self.a("periscolaire.gerer")
    }

    /// Consulter les activités périscolaires (la gestion implique la lecture, comme côté serveur).
    pub fn peut_lire_periscolaire(&self) -> bool {
        self.a("periscolaire.lire") || self.a("periscolaire.gerer")
    }

    /// Gérer lignes, arrêts et abonnements de transport scolaire (`transport.gerer`).
    pub fn peut_gerer_transports(&self) -> bool {
        self.a("transport.gerer")
    }

    /// Voir qui monte à quel arrêt (la gestion implique la lecture).
    pub fn peut_lire_transports(&self) -> bool {
        self.a("transport.lire") || self.a("transport.gerer")
    }

    /// Préparer et lancer des campagnes (quelle que soit la portée : le serveur borne le ciblage).
    pub fn peut_lancer_campagne(&self) -> bool {
        self.a("campagnes.lancer")
    }

    /// Publier des informations de l'établissement (socle 17, quelle que soit la portée : le serveur borne le ciblage).
    pub fn peut_publier(&self) -> bool {
        self.a("annonces.publier")
    }

    /// Organiser les rencontres parents-professeurs (portée établissement).
    pub fn peut_gerer_rencontres(&self) -> bool {
        self.a_etablissement("rencontres.gerer")
    }

    /// Créer des formulaires ou lire les consentements d'un objet.
    pub fn peut_gerer_formulaires(&self) -> bool {
        self.a_etablissement("formulaires.gerer") || self.a_etablissement("consentements.lire")
    }

    /// Consulter la comptabilité (la gestion implique la lecture, comme côté serveur).
    /// Cohabitation avec la comptabilité externe et reprise (F14).
    pub fn peut_reprendre_facturation(&self) -> bool {
        self.a_etablissement("facturation.reprise")
    }

    /// Signataires des contrats et comptes payeurs (F4).
    pub fn peut_gerer_engagements(&self) -> bool {
        self.a_etablissement("facturation.engagements")
    }

    pub fn peut_lire_facturation(&self) -> bool {
        self.a_etablissement("facturation.lire") || self.a_etablissement("facturation.gerer")
    }

    /// Scanner les passages au self (socle 40, R0).
    pub fn peut_scanner_repas(&self) -> bool {
        self.a_etablissement("repas.scanner") || self.a_etablissement("repas.gerer")
    }

    /// Gérer la restauration : annuler un passage, saisir après coup, volumes (socle 40).
    pub fn peut_gerer_repas(&self) -> bool {
        self.a_etablissement("repas.gerer")
    }

    /// Exports comptables : produire, télécharger de nouveau, annuler (`facturation.exporter`, distinct de la gestion).
    pub fn peut_exporter_facturation(&self) -> bool {
        self.a_etablissement("facturation.exporter")
    }

    /// Générer, émettre, prélever, relancer, exporter (S2-9).
    pub fn peut_gerer_facturation(&self) -> bool {
        self.a_etablissement("facturation.gerer")
    }

    /// Infirmerie : lire les passages, le PAI et la fiche d'urgence complète (S2-11).
    pub fn peut_lire_sante(&self) -> bool {
        self.a("sante.lire")
    }

    /// Envoyer un élève à l'infirmerie et suivre son billet de retour (`sante.envoyer`, socle 34).
    pub fn peut_envoyer_sante(&self) -> bool {
        self.a("sante.envoyer")
    }

    /// Tenir le registre des mouvements : arrivée, repos, issue (`sante.registre.saisir`, cercle de soins).
    pub fn peut_saisir_registre_sante(&self) -> bool {
        self.a("sante.registre.saisir")
    }

    /// Voir qui est à l'infirmerie, en route ou à rechercher (`sante.mouvements.lire`, vie scolaire).
    pub fn peut_lire_mouvements_sante(&self) -> bool {
        self.a("sante.mouvements.lire")
    }

    /// Lire le registre des mouvements de l'infirmerie (`sante.registre.lire`, cercle de soins).
    pub fn peut_lire_registre_sante(&self) -> bool {
        self.a("sante.registre.lire")
    }

    /// Déclarer ou rouvrir une fermeture de l'infirmerie (cercle de soins ou direction).
    pub fn peut_fermer_infirmerie(&self) -> bool {
        self.a("sante.registre.saisir") || self.a("sante.cercle.gerer")
    }

    /// Infirmerie : saisir passages, PAI, contraintes publiées, protocoles.
    pub fn peut_saisir_sante(&self) -> bool {
        self.a("sante.saisir")
    }

    /// Internat : ouvrir un appel, pointer, clôturer, agir sur un cas.
    pub fn peut_pointer_internat(&self) -> bool {
        self.a("internat.appel")
    }

    /// Internat : hébergement, gestes sur la liaison, transmission à la discipline, vigilances (`internat.gerer`,
    /// exigé sur tout l'établissement par le serveur).
    pub fn peut_gerer_internat(&self) -> bool {
        self.a_etablissement("internat.gerer")
    }

    /// Internat : déclarer un événement de nuit, ouvrir une préoccupation.
    pub fn peut_declarer_evenement_internat(&self) -> bool {
        self.a("internat.evenement.declarer")
    }

    /// Ouvrir et suivre les dispositifs d'accompagnement (PAP, PPS…), définir les aménagements.
    pub fn peut_gerer_accompagnement(&self) -> bool {
        self.a("accompagnement.gerer")
    }

    /// Lire les aménagements des élèves dont on a la charge (sans diagnostic).
    pub fn peut_lire_amenagements(&self) -> bool {
        self.a("amenagements.lire")
    }

    /// Socle 27, lot G3a : enregistrer une demande de droit et vérifier l'identité du demandeur.
    pub fn peut_recevoir_demandes_droits(&self) -> bool {
        self.a_etablissement("droits.recevoir")
    }

    /// Socle 27, lot G3a : instruire une demande (qualifier, décider, clore).
    pub fn peut_traiter_demandes_droits(&self) -> bool {
        self.a_etablissement("droits.traiter")
    }

    /// Socle 27, lot G3a : arbitrages de la direction (prolonger, refuser, rouvrir).
    pub fn peut_arbitrer_demandes_droits(&self) -> bool {
        self.a_etablissement("droits.arbitrer")
    }

    /// Socle 11, lot MB7 : parc des téléphones.
    pub fn peut_gerer_parc_mobile(&self) -> bool {
        self.a_etablissement("mobile.parc.gerer")
    }

    /// Socle 27, lot G4 : traces d'accès d'un sujet ou d'un agent (demande ou contrôle ouverts), alertes d'accès.
    pub fn peut_consulter_traces_acces(&self) -> bool {
        self.a_etablissement("acces.consulter_traces")
    }

    /// Socle 27, palier G12 : suivre la fermeture des accès après la sortie d'un élève.
    pub fn peut_voir_sorties_acces(&self) -> bool {
        self.a_etablissement("eleves.sortie") || self.a_etablissement("conformite.lire")
    }

    /// Socle 27, lot G4 : ouvrir un contrôle interne sur un agent (passkey récente).
    pub fn peut_ouvrir_controle_acces(&self) -> bool {
        self.a_etablissement("acces.controle_ouvrir")
    }

    /// Socle 27, palier G5 : déclarer un incident de données (tout personnel).
    pub fn peut_declarer_violations(&self) -> bool {
        self.a_etablissement("violations.declarer")
    }

    /// Socle 27, palier G5 : tenir le registre des violations (qualifier, mesures, notification, clôture).
    pub fn peut_gerer_violations(&self) -> bool {
        self.a_etablissement("violations.gerer")
    }

    /// Socle 27, palier G5 : décisions de la direction (risque, non-notification, information des personnes).
    pub fn peut_decider_violations(&self) -> bool {
        self.a_etablissement("violations.decider")
    }

    /// Lire les contraintes publiées destinées aux enseignants, à la restauration ou aux sorties.
    pub fn peut_lire_contraintes(&self) -> bool {
        self.a("contraintes.lire")
            || self.a_etablissement("repas.gerer")
            || self.a_etablissement("repas.scanner")
            || self.a_etablissement("sorties.gerer")
            || self.a_etablissement("sorties.controler")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn droit(action: &str, portee: &str) -> DroitEffectif {
        DroitEffectif {
            action: action.into(),
            portee: portee.into(),
            cibles: Vec::new(),
        }
    }

    #[test]
    fn sans_reponse_rien_n_est_propose() {
        let d = DroitsMoteur::default();
        assert!(!d.peut_lire_referentiel() && !d.peut_gerer_referentiel());
        assert!(!d.peut_verifier_appels() && !d.peut_declarer_absence());
        assert!(!d.peut_donner_punition() && !d.peut_gerer_discipline());
        assert!(!d.peut_signaler_assiduite());
        assert!(!d.peut_gerer_edt() && !d.peut_annuler_masse() && !d.peut_gerer_delegations());
        assert!(!d.peut_lire_sante() && !d.peut_saisir_sante());
        assert!(!d.peut_gerer_accompagnement() && !d.peut_lire_amenagements());
        assert!(!d.peut_lire_contraintes());
    }

    #[test]
    fn droits_de_l_emploi_du_temps_et_des_delegations() {
        // Un secrétariat gère l'emploi du temps sans pouvoir annuler en masse ni déléguer.
        let d = DroitsMoteur::new(vec![droit("edt.gerer", "etablissement")]);
        assert!(d.peut_gerer_edt() && !d.peut_annuler_masse() && !d.peut_gerer_delegations());
        let direction = DroitsMoteur::new(vec![
            droit("edt.gerer", "etablissement"),
            droit("edt.annuler_masse", "etablissement"),
            droit("delegations.gerer", "etablissement"),
        ]);
        assert!(
            direction.peut_gerer_edt()
                && direction.peut_annuler_masse()
                && direction.peut_gerer_delegations()
        );
    }

    #[test]
    fn sante_et_accompagnement_selon_les_actions() {
        let infirmiere = DroitsMoteur::new(vec![
            droit("sante.lire", "etablissement"),
            droit("sante.saisir", "etablissement"),
        ]);
        assert!(infirmiere.peut_lire_sante() && infirmiere.peut_saisir_sante());
        assert!(!infirmiere.peut_gerer_accompagnement());
        // Un professeur : aménagements et contraintes de ses élèves seulement.
        let prof = DroitsMoteur::new(vec![
            droit("amenagements.lire", "mes_classes"),
            droit("contraintes.lire", "mes_classes"),
        ]);
        assert!(prof.peut_lire_amenagements() && prof.peut_lire_contraintes());
        assert!(!prof.peut_lire_sante());
        // La restauration lit les contraintes sans voir la santé.
        let cantine = DroitsMoteur::new(vec![droit("repas.gerer", "etablissement")]);
        assert!(cantine.peut_lire_contraintes() && !cantine.peut_lire_sante());
        // « repas.gerer » limité à des classes ne suffit pas (le catalogue n'admet que l'établissement).
        let limite = DroitsMoteur::new(vec![droit("repas.gerer", "mes_classes")]);
        assert!(!limite.peut_lire_contraintes());
    }

    #[test]
    fn la_gestion_du_referentiel_implique_la_lecture() {
        let d = DroitsMoteur::new(vec![droit("referentiel.gerer", "etablissement")]);
        assert!(d.peut_lire_referentiel() && d.peut_gerer_referentiel());
        let l = DroitsMoteur::new(vec![droit("referentiel.lire", "etablissement")]);
        assert!(l.peut_lire_referentiel() && !l.peut_gerer_referentiel());
    }

    #[test]
    fn valider_un_appel_ne_donne_pas_la_gestion_de_l_internat() {
        let d = DroitsMoteur::new(vec![
            droit("internat.appel", "etablissement"),
            droit("internat.appel.valider", "etablissement"),
        ]);
        assert!(d.peut_pointer_internat());
        assert!(!d.peut_gerer_internat() && !d.peut_declarer_evenement_internat());
        let d = DroitsMoteur::new(vec![droit("internat.gerer", "etablissement")]);
        assert!(d.peut_gerer_internat());
    }

    #[test]
    fn le_referentiel_exige_la_portee_etablissement() {
        let d = DroitsMoteur::new(vec![droit("referentiel.gerer", "mes_classes")]);
        assert!(!d.peut_lire_referentiel() && !d.peut_gerer_referentiel());
        // Les actions de vie scolaire sont proposées quelle que soit la portée.
        let p = DroitsMoteur::new(vec![droit("punitions.donner", "mes_classes")]);
        assert!(p.peut_donner_punition() && !p.peut_gerer_discipline());
    }

    /// Le guichet des droits exige la portée établissement : une portée réduite n'ouvre rien (§12.1).
    #[test]
    fn guichet_des_droits_exige_la_portee_etablissement() {
        let d = DroitsMoteur::new(vec![
            droit("droits.recevoir", "etablissement"),
            droit("droits.traiter", "etablissement"),
        ]);
        assert!(d.peut_recevoir_demandes_droits() && d.peut_traiter_demandes_droits());
        assert!(
            !d.peut_arbitrer_demandes_droits(),
            "le secrétariat n'arbitre pas"
        );
        let reduit = DroitsMoteur::new(vec![droit("droits.traiter", "mes_classes")]);
        assert!(!reduit.peut_traiter_demandes_droits());
        let vide = DroitsMoteur::default();
        assert!(!vide.peut_recevoir_demandes_droits());
        assert!(!vide.peut_traiter_demandes_droits());
        assert!(!vide.peut_arbitrer_demandes_droits());
    }

    #[test]
    fn role_parametre_sans_profil_habilite() {
        // Un professeur à qui l'établissement a ajouté « absences.declarer ».
        let d = DroitsMoteur::new(vec![
            droit("notes.saisir", "mes_classes"),
            droit("absences.declarer", "etablissement"),
        ]);
        assert!(d.peut_declarer_absence() && !d.peut_verifier_appels());
    }
}
