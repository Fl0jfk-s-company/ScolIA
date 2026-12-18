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

    /// Gérer les postes à pourvoir, les candidatures et le registre unique (`rh.recruter`, socle 49, RH2c).
    pub fn peut_recruter_rh(&self) -> bool {
        self.a("rh.recruter")
    }

    /// Conduire les entretiens professionnels (`rh.entretiens.gerer`, socle 49, RH8).
    pub fn peut_gerer_entretiens_rh(&self) -> bool {
        self.a("rh.entretiens.gerer")
    }

    /// Générer et déposer les déclarations sociales nominatives (`paie.dsn.generer`, socle 49, RH17).
    pub fn peut_generer_dsn(&self) -> bool {
        self.a("paie.dsn.generer")
    }

    /// Déposer une DSN (dépôt manuel) (`paie.dsn.deposer`, socle 49, RH17).
    pub fn peut_deposer_dsn(&self) -> bool {
        self.a("paie.dsn.deposer")
    }

    /// Lire les rapports collectifs sous secret statistique (`rh.rapports`, socle 49, RH9).
    pub fn peut_lire_rapports_rh(&self) -> bool {
        self.a("rh.rapports")
    }

    /// Lire les régimes d'engagement (`rh.regime.lire`) ; confirmer implique lire (socle 49, RH23).
    pub fn peut_lire_regimes_rh(&self) -> bool {
        self.a("rh.regime.lire") || self.a("rh.regime.confirmer")
    }

    /// Proposer et confirmer le régime d'un engagement (`rh.regime.confirmer`, socle 49, RH23).
    pub fn peut_confirmer_regimes_rh(&self) -> bool {
        self.a("rh.regime.confirmer")
    }

    /// Préparer, remettre et suivre les états vers les payeurs externes (`rh.etats.exporter`, socle 49, RH24).
    pub fn peut_exporter_etats_rh(&self) -> bool {
        self.a("rh.etats.exporter")
    }

    /// Arrêter un état payeur (`rh.etat.arreter`, socle 49, RH24).
    pub fn peut_arreter_etats_rh(&self) -> bool {
        self.a("rh.etat.arreter")
    }

    /// Déclarer les payeurs externes (`rh.payeur.parametrer`, socle 49, RH24).
    pub fn peut_parametrer_payeurs_rh(&self) -> bool {
        self.a("rh.payeur.parametrer")
    }

    /// Suivre les contrats de l'EPLE : AED, AESH, PEC (`rh.public.gerer`, socle 49, RH25).
    pub fn peut_gerer_contrats_publics_rh(&self) -> bool {
        self.a("rh.public.gerer")
    }

    /// Gérer le plan de formation : demandes, décisions, inscriptions (`rh.formation.gerer`, socle 49, RH8).
    pub fn peut_gerer_formations_rh(&self) -> bool {
        self.a("rh.formation.gerer")
    }

    /// Gérer les agents de la collectivité : habilitations, EPI, accidents de service (`rh.collectivite.gerer`, RH26).
    pub fn peut_gerer_collectivite_rh(&self) -> bool {
        self.a("rh.collectivite.gerer")
    }

    /// Paramétrer la paie : campagne de fin d'année, notes de version (`rh.parametrer`, socle 49).
    pub fn peut_parametrer_paie(&self) -> bool {
        self.a("rh.parametrer")
    }

    /// Lire les calculs de paie et leurs bulletins (`paie.bulletins.lire`, socle 49).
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

    /// Tenir le registre du courrier : enregistrer, affecter, classer, rechercher (`documents.courrier.gerer`).
    pub fn peut_gerer_courrier(&self) -> bool {
        self.a("documents.courrier.gerer")
    }

    /// Mettre un document émis à disposition d'une famille ou d'un élève (`documents.emettre`).
    pub fn peut_emettre_documents(&self) -> bool {
        self.a("documents.emettre")
    }

    /// Créer et modifier les agents et leurs engagements, dont le départ guidé (`personnels.gerer`).
    pub fn peut_gerer_personnels(&self) -> bool {
        self.a("personnels.gerer")
    }

    /// Revue des accès du personnel et tableau de qualité (`acces.revue`, administration et direction).
    pub fn peut_revoir_acces(&self) -> bool {
        self.a("acces.revue")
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

    /// Générer, émettre, prélever, relancer, exporter (S2-9).
    pub fn peut_gerer_facturation(&self) -> bool {
        self.a_etablissement("facturation.gerer")
    }

    /// Infirmerie : lire les passages, le PAI et la fiche d'urgence complète (S2-11).
    pub fn peut_lire_sante(&self) -> bool {
        self.a("sante.lire")
    }

    /// Infirmerie : saisir passages, PAI, contraintes publiées, protocoles.
    pub fn peut_saisir_sante(&self) -> bool {
        self.a("sante.saisir")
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

    /// Socle 27, lot G4 : traces d'accès d'un sujet ou d'un agent (demande ou contrôle ouverts), alertes d'accès.
    pub fn peut_consulter_traces_acces(&self) -> bool {
        self.a_etablissement("acces.consulter_traces")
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
    fn droits_des_lots_rh9_et_rh23_a_rh26() {
        let droit = |a: &str| droit(a, "etablissement");
        let rien = DroitsMoteur::default();
        assert!(
            !rien.peut_lire_rapports_rh()
                && !rien.peut_lire_regimes_rh()
                && !rien.peut_exporter_etats_rh()
        );
        let d = DroitsMoteur::new(vec![
            droit("rh.rapports"),
            droit("rh.regime.confirmer"),
            droit("rh.public.gerer"),
        ]);
        assert!(d.peut_lire_rapports_rh() && d.peut_gerer_contrats_publics_rh());
        // Confirmer implique lire, mais pas l'inverse.
        assert!(d.peut_lire_regimes_rh() && d.peut_confirmer_regimes_rh());
        let l = DroitsMoteur::new(vec![droit("rh.regime.lire")]);
        assert!(l.peut_lire_regimes_rh() && !l.peut_confirmer_regimes_rh());
        // Arrêter, déclarer un payeur et exporter sont trois droits distincts.
        let e = DroitsMoteur::new(vec![droit("rh.etats.exporter")]);
        assert!(
            e.peut_exporter_etats_rh()
                && !e.peut_arreter_etats_rh()
                && !e.peut_parametrer_payeurs_rh()
        );
        assert!(!e.peut_gerer_collectivite_rh());
    }

    #[test]
    fn la_gestion_du_referentiel_implique_la_lecture() {
        let d = DroitsMoteur::new(vec![droit("referentiel.gerer", "etablissement")]);
        assert!(d.peut_lire_referentiel() && d.peut_gerer_referentiel());
        let l = DroitsMoteur::new(vec![droit("referentiel.lire", "etablissement")]);
        assert!(l.peut_lire_referentiel() && !l.peut_gerer_referentiel());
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
