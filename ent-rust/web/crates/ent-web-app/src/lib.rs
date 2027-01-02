//! Application Leptos de l'ENT — tranche 1 : parcours enseignant (connexion, accueil,
//! emploi du temps, appel). Architecture : `docs/FRONTEND_CIBLE.md` §3.
//!
//! Rendu : le serveur produit le HTML (coquille, en-têtes, états de chargement), puis
//! le navigateur l'**hydrate** avec le WebAssembly. Les données métier sont chargées
//! côté navigateur avec la session (voir `noyau/session.rs`).

// Les vues Leptos produisent des types très imbriqués : sans effacement des
// composants (`erase_components`), la limite par défaut (128) est dépassée.
#![recursion_limit = "512"]

mod composants;
pub mod composants_metier;
pub mod modules;
pub mod noyau;

// Chemins historiques (tests contre le backend, serveur).
pub use modules::appel;
pub use modules::connexion::{config_connexion, ParametresConnexion};
pub use noyau::session;

use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::{
    components::{ParentRoute, Route, Router, Routes},
    path,
};

/// Groupe de routes sans mise en page propre : il laisse passer la page de la route enfant.
#[component]
fn GroupeRoutes() -> impl IntoView {
    view! { <leptos_router::components::Outlet/> }
}

/// Document HTML complet rendu par le serveur.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="fr">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover"/>
                <meta name="color-scheme" content="light"/>
                <meta name="theme-color" content="#f5f5f7"/>
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                // Îlot média de la visio (D-343) : quelques Ko ; le client LiveKit n'est chargé qu'à l'entrée en salle.
                <script src="/web/visio-lib/ilot.js" defer=true></script>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    ent_web_ui::fournir_notifications();
    // À la racine : uniquement les balises leptos_meta et <Router> (voir FRONTEND_LEPTOS.md §8).
    view! {
        <Stylesheet id="ent-web" href="/pkg/ent-web.css"/>
        <Title formatter=|titre: String| format!("{titre} · ScolIA")/>
        <Router>
            <Routes fallback=PageIntrouvable>
                <Route path=path!("/web/connexion") view=modules::connexion::PageConnexion/>
                <Route path=path!("/web/connexion/externe") view=modules::connexion_externe::PageRetourExterne/>
                <Route path=path!("/web/securite/enrolement") view=modules::securite::PageEnrolement/>
                <Route path=path!("/web/recuperation-passkey") view=modules::recuperation::PageDemandeRecuperation/>
                // Liens des e-mails de récupération (D-018) : adresses telles que les envoie `ent-api`.
                <Route path=path!("/recuperation-passkey/confirmer") view=modules::recuperation::PageConfirmerRecuperation/>
                <Route path=path!("/recuperation-passkey/annuler") view=modules::recuperation::PageAnnulerRecuperation/>
                <Route path=path!("/recuperation-passkey/finaliser") view=modules::recuperation::PageFinaliserRecuperation/>
                // Lien d'invitation d'un agent (socle 6 P2, socle 11 MB3a) : adresse telle que l'envoie `ent-api`.
                <Route path=path!("/invitation-personnel") view=modules::invitation_personnel::PageInvitationPersonnel/>
                // Mot de passe oublié et choix du mot de passe : adresses des e-mails d'`ent-api`, sans session.
                <Route path=path!("/mot-de-passe-oublie") view=modules::mot_de_passe::PageMotDePasseOublie/>
                <Route path=path!("/reset-mot-de-passe") view=modules::mot_de_passe::PageNouveauMotDePasse/>
                // Lettre d'activation imprimée (socle 28, MSE-286) : le code suit un « # ».
                <Route path=path!("/web/activer") view=modules::mot_de_passe::PageActiver/>
                // Obligation légale : pages publiques, sans compte.
                <Route path=path!("/mentions-legales") view=modules::mentions::PageMentionsLegales/>
                <Route path=path!("/confidentialite") view=modules::mentions::PageConfidentialite/>
                <Route path=path!("/accessibilite") view=modules::mentions::PageAccessibilite/>
                <Route path=path!("/web/_composants") view=composants::PageComposants/>
                // Parcours famille sans compte (S2-3) : publics, hors coquille.
                // Stages, lot ST1 (c) : signature d'une convention par lien personnel, sans compte.
                <Route path=path!("/web/signature-stage/:jeton") view=modules::stages::PageSignatureLien/>
                <Route path=path!("/web/suivi-stage/:jeton") view=modules::stages::PageLienTuteur/>
                // Socle 51, PBA9 et PBA11 : lien personnel du maître d'apprentissage, sans compte.
                <Route path=path!("/web/maitre-apprentissage/:jeton") view=modules::apprentissage_maitre::PageMaitreApprentissage/>
                <Route path=path!("/web/embauche") view=modules::rh_embauche::PageEmbauche/>
                <Route path=path!("/web/seance-publique") view=modules::agenda::seance_publique::PageSeancePublique/>
                // Socle 7, lot D3 : vérification publique d'un document (QR code), sans compte.
                <Route path=path!("/web/verifier") view=modules::verification_documents::PageVerifierDocument/>
                <Route path=path!("/web/verifier/:code") view=modules::verification_documents::PageVerifierDocument/>
                <Route path=path!("/web/dossier-transmis") view=modules::inscriptions::PageDossierTransmis/>
                <Route path=path!("/web/avis-externe") view=modules::inscriptions::PageAvisExterne/>
                <Route path=path!("/web/inscription") view=modules::inscriptions::PageSiteInscription/>
                <Route path=path!("/web/preinscription") view=modules::inscriptions::PagePreinscription/>
                <Route path=path!("/web/invitation") view=modules::inscriptions::PageInvitation/>
                <Route path=path!("/web/accord") view=modules::inscriptions::PageAccord/>
                // Socle 33, lot VI1 : invité sans compte à une visio (lien nominatif et code).
                <Route path=path!("/web/visio-invitation") view=modules::visio::PageInvitationVisio/>
                <Route path=path!("/web/rendez-vous-inscription") view=modules::accueil_public::PageRendezVousInscription/>
                <Route path=path!("/web/portes-ouvertes") view=modules::accueil_public::PagePortesOuvertes/>
                // Socle 10, EDT-217 : écran du hall, sans compte (jeton révocable).
                <Route path=path!("/web/affichage-hall") view=modules::edt_localiser::PageEcranHall/>
                <Route path=path!("/web/evenement/:slug") view=modules::invitations::PageInvitationPublique/>
                <Route path=path!("/web/offres-partenaires") view=modules::partenariats::PageOffresPubliques/>
                <Route path=path!("/web/offres-partenaires/:slug") view=modules::partenariats::PageOffrePublique/>
                <Route path=path!("/web/partenaire-suivi") view=modules::partenariats::PageSuiviPartenaire/>
                // Socle 27, lot G3a (F7) : dépôt d'une demande de droits sans compte, public, hors coquille.
                // Fiche de dialogue d'orientation : lecture par lien personnel d'un responsable sans compte.
                <Route path=path!("/web/fiche-orientation") view=modules::fiches_dialogue::PageFicheLien/>
                // Membre de la commission d'appel sans compte : dossier borné à la séance + 7 jours.
                <Route path=path!("/web/commission-appel") view=modules::fiches_dialogue::PageCommissionAppel/>
                // Orientation : lien nominatif d'un intervenant ou d'un ancien élève, sans compte.
                <Route path=path!("/web/orientation-lien") view=modules::orientation::PageOrientationLien/>
                // Examens : réponse à une cérémonie par lien nominatif, sans compte.
                <Route path=path!("/web/ceremonie-lien") view=modules::examens_certifs::PageCeremonieLien/>
                <Route path=path!("/web/demande-droits") view=modules::rgpd_droits::PageDemandeDroitsPublique/>
                // Socle 28, MS6 (MSE-247, MSE-249) : aide à l'activation, lisible sans compte.
                <Route path=path!("/web/aide-activation") view=modules::aide::PageAideActivation/>
                // Socle 17, AN12 : écran du hall, sans session (jeton d'appareil dans le fragment).
                <Route path=path!("/web/ecran") view=modules::publications::ecran::PageEcranHall/>
                <ParentRoute path=path!("/web") view=noyau::coquille::AppCoquille>
                    <Route path=path!("") view=modules::accueil::PageAccueil/>
                    // Le macro `view!` plafonne à 256 enfants directs par groupe : les routes les plus anciennes vivent
                    // dans ce premier groupe (même principe que le dernier), ce qui laisse de la marge aux ajouts.
                    <ParentRoute path=path!("") view=GroupeRoutes>
                        <Route path=path!("a-faire") view=modules::afaire::PageAFaire/>
                        <Route path=path!("mon-accueil") view=modules::mon_accueil::PageMonAccueil/>
                        <Route path=path!("mes-rappels") view=modules::mon_accueil::PageMesRappels/>
                        <Route path=path!("aide") view=modules::aide::PageAide/>
                        <Route path=path!("support") view=modules::support::PageSupport/>
                        <Route path=path!("etat-service") view=modules::etat_service::PageEtatService/>
                        <Route path=path!("signaler") view=modules::mon_accueil::PageSignaler/>
                        <Route path=path!("direction/mise-en-service") view=modules::mise_en_service::PageMiseEnService/>
                        <Route path=path!("direction/modules") view=modules::mise_en_service::PageModules/>
                        <Route path=path!("direction/doublon") view=modules::mise_en_service::PageDoublon/>
                        <Route path=path!("activation-classe") view=modules::mise_en_service::PageSeanceActivation/>
                        <Route path=path!("comparer-mes-notes") view=modules::mise_en_service::PageMesNotes/>
                        <Route path=path!("direction/activation") view=modules::mise_en_service::PageActivation/>
                        <Route path=path!("direction/contrat") view=modules::mise_en_service::PageMonContrat/>
                        <Route path=path!("direction/accueils") view=modules::mon_accueil::PageGestionAccueils/>
                        <Route path=path!("direction/retours") view=modules::mon_accueil::PageRetoursATraiter/>
                        <Route path=path!("mes-files") view=modules::mes_files::PageMesFiles/>
                        <Route path=path!("mes-files/:code") view=modules::mes_files::PageFile/>
                        <Route path=path!("supervision-files") view=modules::mes_files::PageSupervisionFiles/>
                        <Route path=path!("recherche") view=modules::recherche::PageRecherche/>
                        <Route path=path!("blocages-recherche") view=modules::recherche::PageBlocagesRecherche/>
                        <Route path=path!("demandes") view=modules::demandes::PageDemandes/>
                        <Route path=path!("demandes/mes") view=modules::demandes::PageMesDemandes/>
                        <Route path=path!("demandes/file") view=modules::demandes::PageMaFile/>
                        <Route path=path!("demandes/hse") view=modules::demandes::PageHse/>
                        <Route path=path!("demandes/copies") view=modules::copies::PageCopies/>
                        <Route path=path!("demandes/reglages") view=modules::demandes::PageReglagesDemandes/>
                        <Route path=path!("demandes/registre-sst") view=modules::demandes::PageRegistreSst/>
                        <Route path=path!("demandes/:id") view=modules::demandes::PageDossier/>
                        <Route path=path!("mes-liens") view=modules::liens_en_attente::PageMesLiens/>
                        <Route path=path!("emploi-du-temps") view=modules::edt::PageEmploiDuTemps/>
                        <Route path=path!("edt/semaine") view=modules::edt_semaine::PageSemaineEdt/>
                        <Route path=path!("edt/remplacements") view=modules::remplacements::PageRemplacements/>
                        <Route path=path!("edt/cours") view=modules::edt_admin::PageCoursEdt/>
                        <Route path=path!("changements-edt") view=modules::changements_edt::PageChangementsEdt/>
                        <Route path=path!("examens/centre") view=modules::examens_centre::PageCentreExamen/>
                        <Route path=path!("examens/tableau-de-bord") view=modules::examens_centre::PageTableauBordExamens/>
                        <Route path=path!("examens/certifications-passages") view=modules::examens_certifs::PageCertificationsGestion/>
                        <Route path=path!("examens/mes-certifications") view=modules::examens_certifs::PageMesCertifications/>
                        <Route path=path!("examens/demandes-amenagement") view=modules::examens_certifs::PageCampagnes/>
                        <Route path=path!("examens/mes-demandes-amenagement") view=modules::examens_certifs::PageMesDemandes/>
                        <Route path=path!("examens/ceremonies") view=modules::examens_certifs::PageCeremonies/>
                        <Route path=path!("examens/mes-invitations") view=modules::examens_certifs::PageMesInvitations/>
                        <Route path=path!("delegations") view=modules::delegations::PageDelegations/>
                        <Route path=path!("personnels/agents/:id/dossier-arrivee") view=modules::dossier_arrivee::PageDossierArriveeAgent/>
                        <Route path=path!("personnels/agents/:id/depart") view=modules::personnels_depart::PageDepartAgent/>
                        <Route path=path!("personnels/annuaire") view=modules::personnels_annuaire::PageAnnuaire/>
                        <Route path=path!("personnels/agents/:id") view=modules::personnels_annuaire::PageFicheAgent/>
                        <Route path=path!("personnels/mon-espace") view=modules::personnels_moi::PageMonEspace/>
                        <Route path=path!("paie/calculs") view=modules::paie_calculs::PageCalculsPaie/>
                        <Route path=path!("paie/virements") view=modules::paie_virements::PageVirementsPaie/>
                        <Route path=path!("paie/taux") view=modules::paie_virements::PageTauxPaie/>
                        <Route path=path!("paie/campagne") view=modules::paie_campagne::PageCampagnePaie/>
                        <Route path=path!("suivi/protection") view=modules::suivi_protection::PageProtection/>
                        <Route path=path!("suivi/configuration") view=modules::suivi_protection::PageSuiviConfiguration/>
                        <Route path=path!("suivi/preoccupations") view=modules::suivi_protection::PagePreoccupations/>
                        <Route path=path!("suivi/file") view=modules::suivi_protection::PageFilePreoccupations/>
                        <Route path=path!("suivi/reprise") view=modules::suivi_protection::PageReprisePsy/>
                        <Route path=path!("suivi/parler") view=modules::suivi_protection::PageParler/>
                        <Route path=path!("suivi/demandes") view=modules::suivi_protection::PageDemandes/>
                        <Route path=path!("suivi/conservation") view=modules::suivi_protection::PageConservation/>
                        <Route path=path!("suivi/fonds-social") view=modules::suivi_protection::PageFondsSocial/>
                        <Route path=path!("suivi/aides") view=modules::suivi_protection::PageMesAides/>
                        <Route path=path!("suivi/veille") view=modules::suivi_protection::PageVeille/>
                        <Route path=path!("suivi/social") view=modules::suivi_protection::PageSocial/>
                        <Route path=path!("suivi/psy") view=modules::suivi_protection::PagePsychologue/>
                        <Route path=path!("suivi/communications") view=modules::suivi_protection::PageCommunications/>
                        <Route path=path!("rh/salaries") view=modules::paie_contrats::PageSalaries/>
                        <Route path=path!("rh/echeances") view=modules::paie_echeances::PageEcheances/>
                        <Route path=path!("rh/sante-securite") view=modules::paie_sante_securite::PageSanteSecurite/>
                        <Route path=path!("rh/rapports") view=modules::rh_statut::rapports::PageRapportsRh/>
                        <Route path=path!("rh/regimes") view=modules::rh_statut::regimes::PageRegimesRh/>
                        <Route path=path!("rh/mes-engagements") view=modules::rh_statut::engagements::PageMesEngagements/>
                        <Route path=path!("rh/etats") view=modules::rh_statut::etats::PageEtatsPayeurs/>
                        <Route path=path!("rh/suivis-publics") view=modules::rh_statut::publics::PageSuivisPublics/>
                        <Route path=path!("rh/collectivite") view=modules::rh_statut::collectivite::PageCollectivite/>
                        <Route path=path!("rh/mon-espace") view=modules::paie_mon_espace::PageMonEspaceSalarie/>
                        <Route path=path!("paie/recette") view=modules::paie_recette::PageRecettePaie/>
                        <Route path=path!("paie/conges-arrets") view=modules::paie_conges::PageCongesArrets/>
                        <Route path=path!("paie/variables") view=modules::paie_variables::PageVariablesPaie/>
                        <Route path=path!("rh/mes-variables") view=modules::paie_variables::PageMesVariables/>
                        <Route path=path!("rh/temps") view=modules::paie_variables::PageTempsRh/>
                        <Route path=path!("rh/compteurs") view=modules::rh_compteurs::PageCompteursRh/>
                        <Route path=path!("personnels/missions") view=modules::personnels_missions::PageMissions/>
                        <Route path=path!("personnels/repartition") view=modules::personnels_repartition::PageRepartition/>
                        <Route path=path!("personnels/revue-acces") view=modules::personnels_revue::PageRevueAcces/>
                        <Route path=path!("mes-documents") view=modules::coffre_documents::PageMesDocuments/>
                        <Route path=path!("signatures") view=modules::signatures::PageSignatures/>
                        <Route path=path!("documents/courrier") view=modules::registre_courrier::PageRegistreCourrier/>
                        <Route path=path!("documents/classement") view=modules::classement_scans::PageClassementScans/>
                        <Route path=path!("documents/identite") view=modules::identite_documents::PageIdentiteDocuments/>
                        <Route path=path!("documents/courriers") view=modules::courriers::PageCourriers/>
                        <Route path=path!("documents/imprimes") view=modules::imprimes::PageImprimes/>
                        <Route path=path!("documents/pieces") view=modules::pieces_demandees::PagePieces/>
                        <Route path=path!("documents/suivi") view=modules::documents_suivi::PageSuiviDocuments/>
                        <Route path=path!("les-enseignants") view=modules::equipe_enfant::PageLesEnseignants/>
                        <Route path=path!("anniversaires") view=modules::anniversaires::PageAnniversaires/>
                        <Route path=path!("batiment") view=modules::batiment::PageBatiment/>
                        <Route path=path!("calendrier-annee") view=modules::calendrier_annee::PageCalendrierAnnee/>
                        <Route path=path!("documents/parcours") view=modules::parcours::PageParcours/>
                        <Route path=path!("periscolaire") view=modules::periscolaire::PageActivites/>
                        <Route path=path!("periscolaire/ce-soir") view=modules::periscolaire::soir::PageHorsCours/>
                        <Route path=path!("periscolaire/facturation") view=modules::periscolaire::facturation::PageFacturationPeriscolaire/>
                        <Route path=path!("association-sportive") view=modules::association_sportive::PageAssociationSportive/>
                        <Route path=path!("mon-as") view=modules::association_sportive::famille::PageMonAssociationSportive/>
                        <Route path=path!("transports") view=modules::periscolaire::transports::PageTransports/>
                        <Route path=path!("activites-enfant") view=modules::periscolaire::famille::PageActivitesEnfant/>
                        <Route path=path!("covoiturage") view=modules::periscolaire::covoiturage::PageCovoiturage/>
                        <Route path=path!("appel") view=modules::appel::PageAppel/>
                        <Route path=path!("classes") view=modules::classes::PageClasses/>
                        <Route path=path!("classes/:id") view=modules::classes::PageClasse/>
                        <Route path=path!("mes-classes") view=modules::classes::PageMesClasses/>
                        <Route path=path!("vie-scolaire") view=modules::vie_scolaire::PageVieScolaire/>
                        <Route path=path!("journee") view=modules::journee_vs::PageJourneeVs/>
                        <Route path=path!("assiduite") view=modules::assiduite_vs::PageAssiduite/>
                        <Route path=path!("assiduite/eleves/:id") view=modules::assiduite_vs::dossier::PageDossierAssiduite/>
                        <Route path=path!("assiduite/alertes") view=modules::assiduite_vs::alertes::PageAlertesSuivi/>
                        <Route path=path!("assiduite/conflits") view=modules::assiduite_vs::conflits::PageConflitsHorsLigne/>
                        <Route path=path!("assiduite/registre") view=modules::assiduite_vs::registre::PageRegistreAppel/>
                        <Route path=path!("assiduite/statistiques") view=modules::assiduite_vs::statistiques::PageStatistiquesAssiduite/>
                        <Route path=path!("assiduite/dispenses") view=modules::assiduite_vs::dispenses::PageDispensesPresence/>
                        <Route path=path!("assiduite/permanence") view=modules::assiduite_vs::permanence::PagePermanence/>
                        <Route path=path!("assiduite/motifs") view=modules::assiduite_vs::motifs::PageMotifsAbsence/>
                        <Route path=path!("assiduite/regle") view=modules::assiduite_vs::regle::PageRegleAssiduite/>
                        <Route path=path!("assiduite/sorties") view=modules::assiduite_vs::accords_sortie::PageAccordsSortie/>
                        <Route path=path!("assiduite/boursiers") view=modules::assiduite_vs::boursiers::PageAbsencesBoursiers/>
                        <Route path=path!("assiduite/demandes") view=modules::assiduite_vs::demandes::PageDemandesAbsence/>
                        <Route path=path!("assiduite/retards") view=modules::assiduite_vs::retards::PageRetards/>
                        <Route path=path!("assiduite/accueil") view=modules::assiduite_vs::accueil::PageAccueilEleve/>
                        <Route path=path!("absences") view=modules::absences::PageAbsences/>
                        <Route path=path!("personnel/absences") view=modules::absences_personnels::PageMesAbsences/>
                        <Route path=path!("personnel/absences/declarer") view=modules::absences_personnels::PageDeclarerAbsence/>
                        <Route path=path!("personnel/instruction-absences") view=modules::absences_personnels::PageFilesAbsences/>
                        <Route path=path!("personnel/absences/:id") view=modules::absences_personnels::PageFicheAbsence/>
                        <Route path=path!("personnel/signaler-absence") view=modules::absences_personnels::PageSignalerAbsence/>
                        <Route path=path!("personnel/ce-matin") view=modules::absences_personnels::PageCeMatin/>
                        <Route path=path!("personnel/presences") view=modules::absences_personnels::PagePresences/>
                        <Route path=path!("personnel/conservation-absences") view=modules::absences_personnels::PagePurgesAVenir/>
                        <Route path=path!("personnel/remplacements") view=modules::absences_personnels::PageMesRemplacements/>
                        <Route path=path!("personnel/mes-heures") view=modules::absences_personnels::PageMesHeures/>
                        <Route path=path!("personnel/etats-heures") view=modules::absences_personnels::PageEtatsHeures/>
                        <Route path=path!("personnel/rcd") view=modules::absences_personnels::PageRcd/>
                        <Route path=path!("personnel/parametrage-absences") view=modules::absences_personnels::PageParametrageAbsences/>
                        <Route path=path!("accompagnement") view=modules::accompagnement::PageAccompagnement/>
                        <Route path=path!("accompagnement/eleves/:id") view=modules::accompagnement::PageAccompagnementEleve/>
                        // Socle 38, EX-W1 : examens (tableau, session, calendrier national, règles et référentiels).
                        <Route path=path!("examens") view=modules::examens::PageExamens/>
                        <Route path=path!("examens/calendrier") view=modules::examens::PageCalendrierExamens/>
                        <Route path=path!("examens/amenagements") view=modules::examens::PageAmenagementsExamens/>
                        <Route path=path!("examens/reglages") view=modules::examens::PageReglagesExamens/>
                        <Route path=path!("examens/sessions/:id") view=modules::examens::PageSessionExamen/>
                        <Route path=path!("examens/epreuves/:id") view=modules::examens::PageEpreuveExamen/>
                        <Route path=path!("examens/epreuves/:id/suivi") view=modules::examens_speciales::PageSuiviEpreuve/>
                        <Route path=path!("examens/mes-convocations") view=modules::examens::PageMesConvocationsExamens/>
                        <Route path=path!("examens/mes-surveillances") view=modules::examens::PageMesSurveillances/>
                        <Route path=path!("examens/donnees") view=modules::examens::PageDonneesExamens/>
                        <Route path=path!("examens/mes-copies") view=modules::examens::PageMesCopies/>
                        <Route path=path!("examens/inscriptions") view=modules::examens::PageInscriptionsExamens/>
                        <Route path=path!("examens/mes-inscriptions") view=modules::examens::PageMesInscriptions/>
                        <Route path=path!("inclusion") view=modules::inclusion::PageInclusion/>
                        <Route path=path!("inclusion/dossiers") view=modules::inclusion::PageDossiersInclusion/>
                        <Route path=path!("inclusion/a-signer") view=modules::inclusion::PageASigner/>
                        <Route path=path!("inclusion/avis") view=modules::inclusion::PageAvisInclusion/>
                        <Route path=path!("inclusion/signaler") view=modules::inclusion::PageSignalerBesoin/>
                        <Route path=path!("inclusion/suivi-mesures") view=modules::inclusion::PageSuiviMesures/>
                        <Route path=path!("inclusion/accompagnants") view=modules::inclusion::PageAccompagnants/>
                        <Route path=path!("inclusion/reunions") view=modules::inclusion::PageReunions/>
                        <Route path=path!("inclusion/reprise") view=modules::inclusion::PageRepriseInclusion/>
                        <Route path=path!("inclusion/ppre") view=modules::inclusion::PagePpreTutorat/>
                        <Route path=path!("inclusion/mes-tutores") view=modules::inclusion::PageMesTutores/>
                        <Route path=path!("inclusion/dispositifs") view=modules::inclusion::PageDispositifs/>
                        <Route path=path!("inclusion/acces") view=modules::inclusion::PageAccesInclusion/>
                        <Route path=path!("inclusion/eleves-confies") view=modules::inclusion::PageElevesConfies/>
                        <Route path=path!("inclusion/examens") view=modules::inclusion::PageExamensInclusion/>
                        <Route path=path!("inclusion/liaisons") view=modules::inclusion::PageLiaisons/>
                        <Route path=path!("inclusion/pilotage") view=modules::inclusion::PagePilotageInclusion/>
                        <Route path=path!("inclusion/mes-bilans") view=modules::inclusion::PageMesBilans/>
                        <Route path=path!("inclusion/modeles-traduits") view=modules::inclusion::PageModelesTraduits/>
                        <Route path=path!("inclusion/mes-eleves") view=modules::inclusion::PageElevesAmenages/>
                        <Route path=path!("inclusion/mes-accompagnes") view=modules::inclusion::PageMesAccompagnes/>
                        <Route path=path!("inclusion/mes-amenagements") view=modules::inclusion::PageMesAmenagements/>
                        <Route path=path!("inclusion/mes-convocations") view=modules::inclusion::PageMesConvocations/>
                        // Socle 22, lot C1 : référentiels de compétences et paramètres de l'année.
                        <Route path=path!("competences/referentiels") view=modules::competences::PageReferentiels/>
                        <Route path=path!("competences/referentiels/:id") view=modules::competences::PageReferentiel/>
                        <Route path=path!("competences/versions/:id") view=modules::competences::PageVersion/>
                        <Route path=path!("competences/parametres") view=modules::competences::PageParametres/>
                        // Socle 22, lots C2 et C3a : positionnements et synthèses de période d'un élève.
                        <Route path=path!("competences/attestations") view=modules::competences_attestations::PageAttestations/>
                        <Route path=path!("competences/saisie") view=modules::competences_cours::PageSaisieCours/>
                        <Route path=path!("competences/projets") view=modules::competences_projets::PageProjets/>
                        <Route path=path!("competences/evaluations/:id") view=modules::competences_evaluation::PageEvaluation/>
                        <Route path=path!("competences/pre-controle") view=modules::competences_pre_controle::PagePreControle/>
                        <Route path=path!("competences/eleves") view=modules::competences_suivi::PageChoixEleve/>
                        <Route path=path!("competences/eleves/:id") view=modules::competences_suivi::PageSuiviEleve/>
                        // Socle 31 (AU2) : ce que ScolIA fait automatiquement.
                        <Route path=path!("automatismes") view=modules::automatismes::PageAutomatismes/>
                        <Route path=path!("automatismes/regles") view=modules::automatismes::PageRegles/>
                        <Route path=path!("automatismes/controles") view=modules::automatismes::PageControles/>
                        <Route path=path!("repartition") view=modules::repartition::PageRepartition/>
                        <Route path=path!("specialites") view=modules::specialites::PageSpecialites/>
                        <Route path=path!("transversaux") view=modules::transversaux::PageTransversaux/>
                    </ParentRoute>
                    <Route path=path!("amenagements") view=modules::amenagements::PageAmenagements/>
                    <Route path=path!("sante-enfant") view=modules::sante_famille::PageSanteEnfant/>
                    <Route path=path!("sante/pai") view=modules::sante_pai::PagePai/>
                    <Route path=path!("sante/crises") view=modules::sante_crises::PageCrisesSante/>
                    <ParentRoute path=path!("") view=GroupeRoutes>
                        <Route path=path!("sante/conservation") view=modules::sante_conservation::PageConservationSante/>
                        <Route path=path!("sante/trousses") view=modules::sante_trousses::PageTrousses/>
                        <Route path=path!("sante/consignes") view=modules::sante_consignes::PageConsignesSante/>
                        <Route path=path!("sante/inaptitudes") view=modules::sante_inaptitudes::PageInaptitudes/>
                        <Route path=path!("infirmerie") view=modules::infirmerie::PageInfirmerie/>
                        <Route path=path!("infirmerie/eleves/:id") view=modules::infirmerie::PageInfirmerieEleve/>
                        <Route path=path!("infirmerie/eleves/:id/urgence") view=modules::sante_fiche::PageFicheUrgence/>
                        <Route path=path!("eleves") view=modules::eleves::PageListeEleves/>
                        <Route path=path!("eleves/:id") view=PageEleve/>
                        <Route path=path!("eleves/:id/gerer") view=modules::eleves_gestion::PageGererEleve/>
                        <Route path=path!("eleves/:id/enseignements") view=modules::enseignements_eleve::PageEnseignementsEleve/>
                        <Route path=path!("eleves/:id/documents") view=modules::documents_eleve::PageDocumentsEleve/>
                        <Route path=path!("eleves/:id/dossier") view=modules::dossier::PageFicheEleve/>
                        <Route path=path!("eleves/:id/protection") view=modules::eleves_protection::PageProtectionEleve/>
                        <Route path=path!("fiches/protection") view=modules::eleves_protection::PageSuiviProtection/>
                        <Route path=path!("fiches/exports") view=modules::eleves_protection::PageExportsEleves/>
                        <Route path=path!("organismes") view=modules::organismes::PageOrganismes/>
                        <Route path=path!("fiches/propositions") view=modules::eleves_qualite::PagePropositionsEleves/>
                        <Route path=path!("fiches/doublons") view=modules::eleves_qualite::PageDoublonsEleves/>
                        <Route path=path!("fiches/fusions") view=modules::eleves_qualite::PageFusionsEleves/>
                        <Route path=path!("fiches/reglages") view=modules::eleves_qualite::PageReglagesFiches/>
                        <Route path=path!("inscriptions") view=modules::inscriptions::PageInscriptions/>
                        <Route path=path!("reinscription") view=modules::inscriptions::PageReinscription/>
                        <Route path=path!("inscriptions/rendez-vous") view=modules::accueil_public::PageEquipeRendezVous/>
                        <Route path=path!("partenariats") view=modules::partenariats::PageEquipePartenariats/>
                        <Route path=path!("mes-partenariats") view=modules::partenariats::PageMesPartenariats/>
                        <Route path=path!("invitations-evenements") view=modules::invitations::PageEquipeInvitations/>
                        <Route path=path!("evenements-invitations") view=modules::evenements_invitations::PageEvenementsInvitations/>
                        <Route path=path!("mes-invitations-evenements") view=modules::evenements_invitations::PageMesInvitationsEvenements/>
                        <Route path=path!("portes-ouvertes-equipe") view=modules::accueil_public::PageEquipePortesOuvertes/>
                        <Route path=path!("cahier") view=modules::cahier::PageCahier/>
                        <Route path=path!("cahier/travaux/:id") view=modules::cahier::PageCopies/>
                        <Route path=path!("cahier/cours") view=modules::cahier::PageCahierCours/>
                        <Route path=path!("cahier/travail") view=modules::cahier::PageDonnerTravail/>
                        <Route path=path!("cahier/agenda") view=modules::cahier::PageMonCahier/>
                        <Route path=path!("cahier/charge") view=modules::cahier::PageChargeClasses/>
                        <Route path=path!("cahier/continuite") view=modules::cahier::PageContinuite/>
                        <Route path=path!("cahier/adaptations/:id") view=modules::cahier::PageAdaptations/>
                        <Route path=path!("cahier/aesh") view=modules::cahier::PageAesh/>
                        <Route path=path!("cahier/visa") view=modules::cahier::PageTenueVisa/>
                    </ParentRoute>
                    <Route path=path!("cahier/banque") view=modules::cahier::PageBanque/>
                    <Route path=path!("cahier/chronologie") view=modules::cahier::PageChronologie/>
                    <Route path=path!("cahier/inspection") view=modules::cahier::PageInspection/>
                    <Route path=path!("cahier/inspection/lecture") view=modules::cahier::PageLectureInspection/>
                    <Route path=path!("cahier/archives") view=modules::cahier::PageArchives/>
                    <Route path=path!("cahier/progressions") view=modules::cahier::PageProgressions/>
                        <Route path=path!("cahier/plan-de-classe") view=modules::cahier::PagePlanClasse/>
                    <Route path=path!("cahier/exercices/:travail") view=modules::cahier::PageExercices/>
                    <Route path=path!("cahier/rendu/:id") view=modules::cahier::PageRendu/>
                    <Route path=path!("cahier/suivi/:id") view=modules::cahier::PageSuiviRendus/>
                    <Route path=path!("agenda") view=modules::cahier::PageAgenda/>
                    <Route path=path!("mon-agenda") view=modules::agenda::PageMonAgenda/>
                    <Route path=path!("mes-rendez-vous") view=modules::agenda::rdv::PageMesRendezVous/>
                    <Route path=path!("campagnes-rendez-vous") view=modules::agenda::campagnes::PageCampagnes/>
                    <Route path=path!("salles") view=modules::agenda::salles::PageSalles/>
                    <Route path=path!("reunions") view=modules::agenda::reunions::PageReunions/>
                    <Route path=path!("sessions") view=modules::agenda::sessions::PageSessions/>
                    <Route path=path!("programmes-interventions") view=modules::agenda::programmes::PageProgrammes/>
                    <Route path=path!("abonnement-agenda") view=modules::agenda::abonnement::PageAbonnementAgenda/>
                    <Route path=path!("accueil-agenda") view=modules::agenda::accueil_jour::PageAccueilJour/>
                    <Route path=path!("creneau-commun") view=modules::agenda::creneau::PageCreneauCommun/>
                    <Route path=path!("voyages") view=modules::voyages::PageVoyages/>
                    <Route path=path!("materiel") view=modules::materiel::PageMateriel/>
                    <Route path=path!("materiel/mon-materiel") view=modules::materiel::PageMonMateriel/>
                    <Route path=path!("materiel/astreinte") view=modules::materiel::PageAstreinte/>
                    <Route path=path!("materiel/cles") view=modules::materiel_cles::PageCles/>
                    <Route path=path!("materiel/securite") view=modules::materiel_securite::PageSecuriteLocaux/>
                    <Route path=path!("materiel/reservations") view=modules::materiel_resa::PageResaMateriel/>
                    <Route path=path!("materiel/pertes") view=modules::materiel_pertes::PagePertes/>
                    <Route path=path!("materiel/rentree") view=modules::materiel_rentree::PageRentree/>
                    <Route path=path!("materiel/conventions") view=modules::materiel_conventions::PageConventions/>
                    <Route path=path!("materiel/pilotage") view=modules::materiel_pilotage::PagePilotage/>
                    <Route path=path!("cdi") view=modules::cdi::PageCdi/>
                    <Route path=path!("cdi/mes-prets") view=modules::cdi::PageMesPretsCdi/>
                    <Route path=path!("cdi/portail") view=modules::cdi::PagePortailCdi/>
                    <Route path=path!("famille/cdi") view=modules::cdi::PageCdiFamille/>
                    <Route path=path!("voyages/nouveau") view=modules::voyages::PageNouveauVoyage/>
                    <Route path=path!("voyages/reglages-argent") view=modules::voyages::reglages_argent::PageReglagesArgent/>
                    <Route path=path!("voyages/serie") view=modules::voyages::PageNouvelleSerie/>
                    <Route path=path!("voyages/programmation") view=modules::voyages::PageProgrammation/>
                    <Route path=path!("voyages/conservation") view=modules::voyages::PageConservation/>
                    <Route path=path!("voyages/reprise") view=modules::voyages::PageRepriseSejours/>
                    <Route path=path!("voyages/prestataires") view=modules::voyages::PagePrestataires/>
                    <Route path=path!("voyages/reglages") view=modules::voyages::PageReglagesSorties/>
                    <Route path=path!("voyages/courrier") view=modules::voyages::PageTriCourrier/>
                    <Route path=path!("voyages/:id") view=modules::voyages::PageVoyage/>
                    <Route path=path!("voyages/:id/famille") view=modules::voyages::PageSortieFamille/>
                    <Route path=path!("comptabilite") view=modules::finances::PageComptabilite/>
                    <Route path=path!("comptabilite/reductions") view=modules::finances::reductions::PageReductions/>
                    <Route path=path!("comptabilite/suivi") view=modules::finances_suivi::PageSuiviFacturation/>
                    <Route path=path!("comptabilite/cohabitation") view=modules::finances_cohabitation::PageCohabitation/>
                    <Route path=path!("comptabilite/engagements") view=modules::finances_engagements::PageEngagements/>
                    <Route path=path!("comptabilite/cabinet") view=modules::finances_cloture::PageCabinet/>
                    <Route path=path!("comptabilite/balance") view=modules::finances_balance::PageBalance/>
                    <Route path=path!("comptabilite/pertes") view=modules::finances_pertes::PagePertes/>
                    <Route path=path!("comptabilite/avoirs-en-lot") view=modules::finances_avoirs_lot::PageAvoirsLot/>
                    <Route path=path!("comptabilite/lignes-en-attente") view=modules::finances_attente::PageLignesEnAttente/>
                    <Route path=path!("comptabilite/organismes") view=modules::finances_depots::PageDepots/>
                    <Route path=path!("comptabilite/contestations") view=modules::finances_contestations::PageContestations/>
                    <Route path=path!("comptabilite/remises") view=modules::finances_remises::PageRemises/>
                    <Route path=path!("comptabilite/consommations") view=modules::finances_consommations::PageConsommations/>
                    <Route path=path!("comptabilite/solde-sortie") view=modules::finances_sortie::PageSoldeSortie/>
                    <Route path=path!("comptabilite/grilles") view=modules::finances_grilles::PageGrilles/>
                    <Route path=path!("comptabilite/simulateur") view=modules::finances_simulateur::PageSimulateur/>
                    <Route path=path!("comptabilite/articles") view=modules::finances_catalogue::PageCatalogue/>
                    <Route path=path!("comptabilite/grilles/:id") view=modules::finances_grilles::PageGrille/>
                    <Route path=path!("restauration") view=modules::restauration::PageRestauration/>
                    <Route path=path!("repas/menus") view=modules::restauration::PageMenusCuisine/>
                    <Route path=path!("menus-cantine") view=modules::restauration::PageMenusFamille/>
                    <Route path=path!("repas/famille") view=modules::restauration::PageRepasFamille/>
                    <Route path=path!("repas/self") view=modules::restauration::PageSelf/>
                    <Route path=path!("repas/badges") view=modules::restauration::PageBadges/>
                    <Route path=path!("repas/prevision") view=modules::restauration::PagePrevisionRepas/>
                    <Route path=path!("repas/gaspillage") view=modules::restauration::PageGaspillage/>
                    <Route path=path!("repas/hygiene") view=modules::restauration::PageHygiene/>
                    <Route path=path!("repas/comptes") view=modules::restauration::PageComptesRepas/>
                    <Route path=path!("repas/inscriptions") view=modules::restauration_gestion::PageInscriptionsRepas/>
                    <Route path=path!("repas/mois") view=modules::restauration_gestion::PageMoisRepas/>
                    <Route path=path!("repas/commensaux") view=modules::restauration_gestion::PageCommensauxRepas/>
                    <Route path=path!("repas/paniers") view=modules::restauration_gestion::PagePaniersRepas/>
                    <Route path=path!("repas/mon-repas") view=modules::restauration_gestion::PageMonRepas/>
                    <ParentRoute path=path!("") view=GroupeRoutes>
                        // Internat et comptabilité : groupe à part, le groupe parent atteignait la limite de routes.
                        <Route path=path!("internat") view=modules::internat::PageInternat/>
                        <Route path=path!("internat/appels/:id") view=modules::internat::PageAppelInternat/>
                        <Route path=path!("internat/demandes") view=modules::internat::demandes::PageDemandesInternat/>
                        <Route path=path!("internat/presents") view=modules::internat::presents::PagePresentsInternat/>
                        <Route path=path!("internat/nuit") view=modules::internat::nuit::PageNuitInternat/>
                        <Route path=path!("internat/organisation") view=modules::internat::organisation::PageOrganisationNuit/>
                        <Route path=path!("internat/cas/:id") view=modules::internat::organisation::PageCasInternat/>
                        <Route path=path!("internat/rentree") view=modules::internat::rentree::PageRentreeInternat/>
                        <Route path=path!("internat/rentree/gestes") view=modules::internat::rentree_gestes::PageGestesRentree/>
                        <Route path=path!("internat/saisie") view=modules::internat::saisie::PageSaisieNuit/>
                        <Route path=path!("internat/groupes") view=modules::internat::groupes::PageGroupesInternat/>
                        <Route path=path!("internat/exercices") view=modules::internat::exercices::PageExercicesInternat/>
                        <Route path=path!("internat/personnes") view=modules::internat::personnes::PagePersonnesInternat/>
                        <Route path=path!("internat/temps") view=modules::internat::temps::PageTempsInternat/>
                        <Route path=path!("internat/plan") view=modules::internat::plan::PagePlanInternat/>
                        <Route path=path!("internat/encadrement") view=modules::internat::encadrement::PageEncadrementInternat/>
                        <Route path=path!("internat/bilans") view=modules::internat::bilans::PageBilansInternat/>
                        <Route path=path!("internat/installation") view=modules::internat::installation::PageInstallationInternat/>
                        <Route path=path!("internat/nuits-mois") view=modules::internat::nuits_mois::PageNuitsMoisInternat/>
                        <Route path=path!("internat/registre") view=modules::internat::registre::PageRegistreInternat/>
                        <Route path=path!("famille/internat") view=modules::internat::famille::PageInternatFamille/>
                        <Route path=path!("internat/groupes/:id") view=modules::internat::groupes::PageGroupeInternat/>
                        <Route path=path!("comptabilite/ecritures") view=modules::comptabilite::PageEcritures/>
                        <Route path=path!("comptabilite/fournisseurs") view=modules::comptabilite_achats::PageFournisseurs/>
                        <Route path=path!("comptabilite/achats") view=modules::comptabilite_achats::PageAchats/>
                        <Route path=path!("comptabilite/catalogue-achats") view=modules::comptabilite_achats::PageCatalogueAchats/>
                        <Route path=path!("comptabilite/contrats") view=modules::comptabilite_achats::PageContrats/>
                        <Route path=path!("comptabilite/factures") view=modules::comptabilite_factures::PageFactures/>
                        <Route path=path!("comptabilite/notes-frais") view=modules::comptabilite_notes_frais::PageNotesFrais/>
                        <Route path=path!("comptabilite/complements") view=modules::comptabilite_complements::PageComplementsCompta/>
                        <Route path=path!("comptabilite/recurrences") view=modules::comptabilite_recurrences::PageRecurrences/>
                        <Route path=path!("comptabilite/paiements") view=modules::comptabilite_factures::PagePaiements/>
                        <Route path=path!("comptabilite/pieces") view=modules::comptabilite_pieces::PagePieces/>
                        <Route path=path!("comptabilite/regie") view=modules::comptabilite_regie::PageRegie/>
                        <Route path=path!("comptabilite/caisse-guichet") view=modules::caisse_guichet::PageCaisseGuichet/>
                        <Route path=path!("comptabilite/tresorerie") view=modules::comptabilite_tresorerie::PageTresorerie/>
                        <Route path=path!("guichet") view=modules::finances_comptes::PageGuichet/>
                        <Route path=path!("comptes-debiteurs") view=modules::finances_comptes::PageComptesDebiteurs/>
                        <Route path=path!("repartition-payeurs") view=modules::finances_comptes::PageRepartitionFamille/>
                        <Route path=path!("journal-financier") view=modules::finances_comptes::PageJournalFinancier/>
                    </ParentRoute>
                    <Route path=path!("payeurs") view=modules::finances_comptes::PagePayeurs/>
                    <Route path=path!("mes-factures") view=modules::finances::PageFinancesFamille/>
                    <Route path=path!("mes-bourses") view=modules::bourses::PageBoursesFamille/>
                    <Route path=path!("bourses") view=modules::bourses::PageBoursesPersonnel/>
                    <Route path=path!("postbac") view=modules::postbac::PagePostbac/>
                    <Route path=path!("postbac/colles") view=modules::postbac::PageMesColles/>
                    <Route path=path!("postbac/mon-bts") view=modules::postbac::PageMonBts/>
                    <Route path=path!("bourses/versements") view=modules::bourses::PageVersementsBourses/>
                    <Route path=path!("postbac/mon-colloscope") view=modules::postbac::PageMonColloscope/>
                    <Route path=path!("postbac/mon-dossier-bourse") view=modules::postbac_crous_suivi::PageMaBourse/>
                    <Route path=path!("bourses/fonds") view=modules::bourses::PageFondsSocial/>
                    <Route path=path!("ma-commission") view=modules::bourses::PageMaCommission/>
                    <Route path=path!("orientation") view=modules::orientation::PageOrientation/>
                        <Route path=path!("mon-orientation") view=modules::orientation::PageMonOrientation/>
                    <Route path=path!("fiches-dialogue") view=modules::fiches_dialogue::PageFichesDialogue/>
                    <Route path=path!("livret") view=modules::livret::PageLivret/>
                    <Route path=path!("pilotage") view=modules::pilotage::PagePilotage/>
                        <Route path=path!("pilotage/simulateur") view=modules::simulateur::PageSimulateur/>
                    <Route path=path!("etablissement-en-chiffres") view=modules::pilotage::PageEtablissementEnChiffres/>
                    <Route path=path!("moi/activite") view=modules::pilotage::PageMonActivite/>
                    <Route path=path!("moi/parents") view=modules::mes_parents::PageMesParents/>
                    <Route path=path!("mes-mandats") view=modules::mandats::PageMandatsFamille/>
                    <Route path=path!("autorisations") view=modules::accords_famille::PageAutorisationsFamille/>
                    <Route path=path!("autorisations/reglages") view=modules::accords_famille::reglages::PageReglagesAutorisations/>
                    <Route path=path!("autorisations/suivi") view=modules::accords_famille::suivi::PageSuiviAutorisations/>
                    <Route path=path!("autorisations/coherence") view=modules::accords_famille::coherence::PageCoherenceAccords/>
                    <Route path=path!("mandats") view=modules::mandats::PageMandatsPersonnel/>
                    <Route path=path!("apprentissage") view=modules::apprentissage_suivi::PageApprentissageSuivi/>
                    <Route path=path!("apprentissage/cfa") view=modules::apprentissage_cfa::PageApprentissageCfa/>
                    <Route path=path!("apprentissage/imports") view=modules::apprentissage_imports::PageApprentissageImports/>
                    <Route path=path!("imports/siecle") view=modules::import_siecle::PageImportSiecle/>
                    <Route path=path!("imports/eleves") view=modules::echanges_ecrans::PageImportEleves/>
                    <Route path=path!("imports/reprise") view=modules::reprise_fichiers::PageReprise/>
                    <Route path=path!("imports/agenda") view=modules::echanges_ecrans::PageImportAgenda/>
                    <Route path=path!("exports/officiels") view=modules::echanges_ecrans::PageExportsOfficiels/>
                    <Route path=path!("imports/suivi") view=modules::echanges_suivi::PageSuiviEchanges/>
                    <Route path=path!("imports/sts") view=modules::import_sts::PageImportSts/>
                    <Route path=path!("imports/sts-agents") view=modules::import_sts_agents::PageImportStsAgents/>
                    <Route path=path!("apprentissage/contrats") view=modules::apprentissage_contrats::PageApprentissageContrats/>
                    <Route path=path!("apprentissage/financement") view=modules::apprentissage_financement::PageApprentissageFinancement/>
                    <Route path=path!("bourses/aides") view=modules::bourses::PageAidesLocales/>
                    <Route path=path!("messages") view=modules::messagerie::PageMessages/>
                    <Route path=path!("collegues") view=modules::collegues::PageCollegues/>
                    <Route path=path!("fils-classe") view=modules::fils_classe::PageFilsClasse/>
                    <Route path=path!("fils-classe/:id") view=modules::fils_classe::PageFilClasse/>
                    <Route path=path!("collegues/:id") view=modules::collegues::PageConversationCollegue/>
                    <Route path=path!("messages/nouveau") view=modules::messagerie::PageNouveauMessage/>
                    <Route path=path!("messages/mot-classe") view=modules::messagerie::PageMotDeClasse/>
                    <Route path=path!("visiteurs") view=modules::surete::PageVisiteurs/>
                    <Route path=path!("main-courante") view=modules::surete::PageMainCourante/>
                    <Route path=path!("surete") view=modules::surete::PageSurete/>
                    <Route path=path!("signaler-danger") view=modules::surete::PageSignalerDanger/>
                    <Route path=path!("ppms") view=modules::surete::PagePpms/>
                    <Route path=path!("surete/registre") view=modules::surete::PageRegistreSecurite/>
                    <Route path=path!("surete/exercices") view=modules::surete::PageExercicesSurete/>
                    <Route path=path!("portail") view=modules::surete::PagePortail/>
                    <Route path=path!("portail/regles") view=modules::regles_sortie::PageReglesSortie/>
                    <Route path=path!("eleve-introuvable") view=modules::surete::PageRecherche/>
                    <Route path=path!("sorties-exceptionnelles") view=modules::sorties_exceptionnelles::PageSortiesExceptionnelles/>
                    <Route path=path!("messages/boites") view=modules::messagerie::PageBoitesService/>
                    <Route path=path!("messages/outils") view=modules::messagerie::PageOutilsMessages/>
                    <Route path=path!("messages/telephone") view=modules::messagerie::PageMessageTelephonique/>
                    <Route path=path!("messages/brouillons") view=modules::messagerie::PageBrouillons/>
                    <Route path=path!("messages/me-confier") view=modules::messagerie::PageMeConfier/>
                    <Route path=path!("messages/groupe") view=modules::messagerie::PageEnvoiGroupe/>
                    <Route path=path!("messages/protection") view=modules::messagerie::PageProtection/>
                    <Route path=path!("messages/a-signer") view=modules::messagerie::PageMotsASigner/>
                    <Route path=path!("messages/signalements") view=modules::messagerie::PageSignalements/>
                    <Route path=path!("messages/moderation") view=modules::messagerie::PageModeration/>
                    <Route path=path!("messages/supervision") view=modules::messagerie::PageSupervision/>
                    <Route path=path!("messages/non-traites") view=modules::messagerie_suivi::PageNonTraites/>
                    <Route path=path!("messages/liens-a-verifier") view=modules::messagerie_suivi::PageLiensAVerifier/>
                    <Route path=path!("parametres/messagerie") view=modules::messagerie_suivi::PagePlageCalme/>
                    <Route path=path!("parametres/etablissement") view=modules::reglages_etablissement::PageReglagesEtablissement/>
                    <Route path=path!("parametres/domaines") view=modules::reglages_domaines::PageReglagesDomaines/>
                    <Route path=path!("parametres/notes") view=modules::reglages_notes::PageReglagesNotes/>
                    <Route path=path!("parametres/avis") view=modules::notifications::natures::PageReglagesAvis/>
                    <Route path=path!("parametres/responsables-interdits") view=modules::dossier::PageResponsablesInterdits/>
                    <Route path=path!("messages/:id") view=modules::messagerie::PageConversation/>
                    <Route path=path!("securite") view=modules::securite::PageSecurite/>
                    // Transverse « individu » : mes autres comptes (tout compte), fiches reliées (direction, secrétariat).
                    <Route path=path!("securite/mes-comptes") view=modules::individu::PageMesComptes/>
                    <Route path=path!("securite/telephones") view=modules::telephones::PageParcTelephones/>
                    <Route path=path!("notifications") view=modules::notifications::PagePreferencesNotification/>
                    <Route path=path!("campagnes") view=modules::campagnes::PageCampagnes/>
                    <Route path=path!("publications") view=modules::publications::PagePublications/>
                    <Route path=path!("informations") view=modules::publications::PageInformations/>
                    <Route path=path!("publications/representants") view=modules::publications::representants::PageRepresentants/>
                    <Route path=path!("publications/ecrans") view=modules::publications::ecran::PageEcrans/>
                    <Route path=path!("rencontres") view=modules::rendez_vous::PageRencontres/>
                    <Route path=path!("rendez-vous") view=modules::rendez_vous::PageRendezVous/>
                    // Socle 33 (visio), lot VI1 : rendez-vous à distance.
                    <ParentRoute path=path!("visio") view=GroupeRoutes>
                        <Route path=path!("") view=modules::visio::PageVisio/>
                        <Route path=path!("rdv/:id") view=modules::visio::PageSalleRdv/>
                        <Route path=path!("salle/:contexte/:id") view=modules::visio::PageSalleContexte/>
                        <Route path=path!("conversation/:id") view=modules::visio::PageAppelConversation/>
                        <Route path=path!("appel/:id") view=modules::visio::PageDecrocher/>
                        <Route path=path!("continuite") view=modules::visio::PageContinuite/>
                        <Route path=path!("exploitation") view=modules::visio::PageExploitationVisio/>
                    </ParentRoute>
                    <Route path=path!("formulaires") view=modules::formulaires::PageFormulaires/>
                    // Socle 18 (FO2, FO3) : moteur de formulaires.
                    <Route path=path!("frm") view=modules::frm::PageFrm/>
                    <Route path=path!("frm/a-repondre") view=modules::frm::PageFrmARepondre/>
                    <Route path=path!("frm/resultats") view=modules::frm::PageFrmResultatsPublies/>
                    <Route path=path!("frm/renouvellement") view=modules::frm::PageRenouvellement/>
                    <Route path=path!("frm/campagne") view=modules::frm::PageCampagne/>
                    <Route path=path!("frm/desaccords/:eleve") view=modules::frm::PageDesaccords/>
                    <Route path=path!("frm/:id") view=modules::frm::PageFrmFormulaire/>
                    <Route path=path!("frm/:id/eleves/:eleve") view=modules::frm::PageFrmRepondre/>
                    <Route path=path!("frm/:id/anonyme") view=modules::frm::PageFrmRepondreAnonyme/>
                    <Route path=path!("frm/:id/resultats") view=modules::frm::PageFrmResultats/>
                    <Route path=path!("frm/:id/publies") view=modules::frm::PageFrmResultatsPublie/>
                    // Socle 27, lot G3a : guichet des demandes de droits et page « Mes données ».
                    <Route path=path!("rgpd/demandes") view=modules::rgpd_droits::PageGuichetDroits/>
                    <Route path=path!("rgpd/demandes/saisir") view=modules::rgpd_droits::PageSaisirDemandeDroit/>
                    <Route path=path!("conservation/sorties") view=modules::sorties_acces::PageSortiesAcces/>
                    <Route path=path!("rgpd/demandes/:id") view=modules::rgpd_droits::PageDemandeDroit/>
                    <Route path=path!("mes-donnees") view=modules::rgpd_droits::PageMesDonnees/>
                    <Route path=path!("mes-donnees/demande") view=modules::rgpd_droits::PageDeposerDemandeDroit/>
                    // Socle 27, lot G4-1 : consultations du dossier (traces d'accès).
                    <Route path=path!("mes-donnees/consultations") view=modules::consultations_dossier::PageConsultationsDossier/>
                    // Socle 27, palier G5 : signaler un incident (tout personnel) et registre des violations.
                    <Route path=path!("incident") view=modules::rgpd_violations::PageDeclarerIncident/>
                    <Route path=path!("rgpd/violations") view=modules::rgpd_violations::PageRegistreViolations/>
                    <Route path=path!("rgpd/violations/saisir") view=modules::rgpd_violations::PageSaisirViolation/>
                    <Route path=path!("rgpd/violations/:id") view=modules::rgpd_violations::PageViolation/>
                    // Socle 13, lot D1 : discipline (déclarer, file de traitement, fiche d'un incident).
                    <Route path=path!("discipline") view=modules::discipline::PageFileDiscipline/>
                    <Route path=path!("discipline/declarer") view=modules::discipline::PageDeclarerIncident/>
                    <Route path=path!("discipline/incidents/:id") view=modules::discipline::PageIncident/>
                    <Route path=path!("discipline/punitions/donner") view=modules::discipline::PageDonnerPunition/>
                    <Route path=path!("discipline/punitions") view=modules::discipline::PageMesPunitions/>
                    <Route path=path!("discipline/punitions/a-suivre") view=modules::discipline::PageASuivre/>
                    <Route path=path!("discipline/retenues") view=modules::discipline::PagePlanningRetenues/>
                    <Route path=path!("discipline/observations") view=modules::discipline::PageObservations/>
                    <Route path=path!("discipline/exclusions") view=modules::discipline::PageExclusions/>
                    <Route path=path!("discipline/confiscations") view=modules::discipline::PageConfiscations/>
                    <Route path=path!("discipline/catalogue") view=modules::discipline::PageCatalogueDiscipline/>
                    <Route path=path!("discipline/contestations") view=modules::discipline::PageContestations/>
                    // Le macro `view!` regroupe les enfants par 16 : au-delà de 256 enfants directs, le tuple de tête dépasse 16 et ne compile plus.
                    // Les dernières routes vivent donc dans un groupe sans mise en page propre (chemin vide, simple `Outlet`).
                    <ParentRoute path=path!("") view=GroupeRoutes>
                        <Route path=path!("rh/recrutement") view=modules::rh_recrutement::PageRecrutement/>
                        <Route path=path!("rh/entretiens") view=modules::rh_entretiens::PageEntretiens/>
                        <Route path=path!("paie/dsn") view=modules::paie_dsn::PageDsn/>
                        <Route path=path!("paie/organismes") view=modules::paie_complements::PageOrganismesPaie/>
                        <Route path=path!("paie/garanties") view=modules::paie_complements::PageGarantiesPaie/>
                        <Route path=path!("sante/accidents") view=modules::sante_accidents::PageAccidents/>
                        <Route path=path!("sante/module") view=modules::sante_module::PageModuleSante/>
                        <Route path=path!("sante/journal") view=modules::sante_journal::PageJournalSante/>
                        <Route path=path!("sante/urgence") view=modules::sante_urgence::PageUrgenceSante/>
                        <Route path=path!("sante/majorite") view=modules::sante_majorite::PageAccesMajorite/>
                        <Route path=path!("sante/messagerie") view=modules::sante_messagerie::PageMessagerieSante/>
                        <Route path=path!("sante/mouvements") view=modules::sante_mouvements::PageMouvementsSante/>
                        <Route path=path!("sante/registre") view=modules::sante_registre::PageRegistreSante/>
                        <Route path=path!("ecoles") view=modules::ecole::PageEcoles/>
                        <Route path=path!("instances") view=modules::instances::PageInstances/>
                        <Route path=path!("instances/elections") view=modules::instances_l28::PageElectionsCa/>
                        <Route path=path!("instances/elections/:id") view=modules::instances_l28::PageElectionCa/>
                        <Route path=path!("instances/seances") view=modules::instances_l28::PageSeances/>
                        <Route path=path!("instances/seances/:id") view=modules::instances_l28::PageSeance/>
                        <Route path=path!("instances/actes") view=modules::instances_l28::PageActes/>
                        <Route path=path!("mes-instances") view=modules::instances_l28::PageMesInstances/>
                        <Route path=path!("instances/vie-eleves") view=modules::vie_eleves::PageVieEleves/>
                        <Route path=path!("mes-projets") view=modules::vie_eleves::PageMesProjets/>
                        <Route path=path!("mes-instances/annuaire") view=modules::espace_elu::PageAnnuaireElus/>
                        <Route path=path!("representants") view=modules::representants::PageRepresentants/>
                        <Route path=path!("instances/representants") view=modules::representants::PageDesignations/>
                        <Route path=path!("instances/associations") view=modules::espace_elu::PageAssociationsParents/>
                        <Route path=path!("instances/conservation") view=modules::espace_elu::PageConservationElections/>
                        <Route path=path!("instances/:id") view=modules::instances::PageInstance/>
                        <Route path=path!("elections/delegues") view=modules::instances::PageCampagneDelegues/>
                        <Route path=path!("elections/delegues/:id") view=modules::instances::PageScrutin/>
                        <Route path=path!("appel-ecole") view=modules::ecole::appel::PageAppelEcole/>
                        <Route path=path!("ecole-tableau") view=modules::ecole::tableau::PageTableauEcole/>
                        <Route path=path!("ecole-photos") view=modules::ecole::photos::PagePhotosClasse/>
                        <Route path=path!("ecole-atsem") view=modules::ecole::photos::PageAtsem/>
                        <Route path=path!("cahier-journal") view=modules::ecole::suivi::PageCahierJournalEcole/>
                        <Route path=path!("livret-ecole") view=modules::ecole::suivi::PageLivretEcole/>
                        <Route path=path!("equipe-ecole") view=modules::ecole::equipe::PageEquipeEcole/>
                        <Route path=path!("ecole-commune") view=modules::ecole::suivi::PageCommuneOnde/>
                        <Route path=path!("regie-publique") view=modules::regie_publique::PageRegiePublique/>
                        <Route path=path!("apprentissage/calendrier") view=modules::apprentissage_calendrier::PageApprentissageCalendrier/>
                        <Route path=path!("apprentissage/qualite") view=modules::apprentissage_qualite::PageApprentissageQualite/>
                        <Route path=path!("discipline/execution") view=modules::discipline::PageExecution/>
                        <Route path=path!("discipline/execution/:id") view=modules::discipline::PageExecutionSanction/>
                        <Route path=path!("discipline/accueil") view=modules::discipline::PageAccueil/>
                        <Route path=path!("discipline/suivis") view=modules::discipline::PageSuivis/>
                        <Route path=path!("discipline/suivis/:id") view=modules::discipline::PageSuivi/>
                        <Route path=path!("discipline/commission") view=modules::discipline::PageCommission/>
                        <Route path=path!("discipline/commission/:id") view=modules::discipline::PageSeanceCommission/>
                        <Route path=path!("discipline/harcelement") view=modules::discipline::PageHarcelement/>
                        <Route path=path!("discipline/harcelement/:id") view=modules::discipline::PageSituation/>
                        <Route path=path!("discipline/signaler") view=modules::discipline::PageSignaler/>
                        <Route path=path!("evaluations/rattrapages/:id") view=modules::evaluations_rattrapages::PageRattrapages/>
                        <Route path=path!("evaluations/dispenses") view=modules::evaluations_rattrapages::PageDispenses/>
                        <Route path=path!("evaluations/alertes") view=modules::evaluations_alertes::PageAlertes/>
                        <Route path=path!("evaluations/seances") view=modules::evaluations_seances::PageSeances/>
                        <Route path=path!("evaluations/bilans-cycle") view=modules::evaluations::bilans_cycle::PageBilansCycle/>
                        <Route path=path!("evaluations/bilans-cycle/:id") view=modules::evaluations::bilans_cycle::PageBilanEleve/>
                        <Route path=path!("fiche-rentree") view=modules::fiche_rentree::PageFicheRentree/>
                        <Route path=path!("signaler-changement") view=modules::demandes_famille::PageMesChangements/>
                        <Route path=path!("demandes-familles") view=modules::demandes_famille::PageFileDemandes/>
                        <Route path=path!("situations-eleve") view=modules::situations_eleve::PageSituations/>
                        <Route path=path!("fiche-rentree/secretariat") view=modules::fiche_rentree::PageFichesRentreeSecretariat/>
                        <Route path=path!("personnels/services") view=modules::personnels_services::PageServices/>
                        <Route path=path!("mes-services") view=modules::personnels_services::PageMesServices/>
                        <Route path=path!("examens/resultats") view=modules::examens_resultats::PageResultatsGestion/>
                        <Route path=path!("examens/mes-resultats") view=modules::examens_resultats::PageMesResultats/>
                        <Route path=path!("postbac/statut") view=modules::postbac_statut::PagePostbacStatut/>
                        <Route path=path!("postbac/crous") view=modules::postbac_crous::PagePostbacCrous/>
                        <Route path=path!("edt/publications") view=modules::edt_publication::PageEdtPublication/>
                        <Route path=path!("edt/demain") view=modules::edt_demain::PageDemainEdt/>
                        <Route path=path!("edt/localiser") view=modules::edt_localiser::PageLocaliser/>
                        <Route path=path!("edt/perturbations") view=modules::edt_perturbations::PagePerturbationsEdt/>
                        <Route path=path!("edt/seances") view=modules::edt_seances::PageSeancesEdt/>
                        <Route path=path!("edt/contraintes") view=modules::edt_contraintes::PageContraintesEdt/>
                        <Route path=path!("edt/atelier") view=modules::edt_atelier::PageAtelierEdt/>
                        <Route path=path!("edt/import") view=modules::edt_import::PageImportEdt/>
                        <Route path=path!("personnels/signature") view=modules::personnels_signature::PagePouvoirsSignature/>
                        <Route path=path!("structure/salles") view=modules::structure_lieux::PageStructureLieux/>
                        <Route path=path!("discipline/retenues/:id") view=modules::discipline::PageSeanceRetenue/>
                        <Route path=path!("discipline/procedures") view=modules::discipline::PageProcedures/>
                        <Route path=path!("discipline/procedures/:id") view=modules::discipline::PageProcedure/>
                        <Route path=path!("discipline/conseil") view=modules::discipline::PageConseil/>
                        <Route path=path!("discipline/conseil/membres") view=modules::discipline::PageMembresConseil/>
                        <Route path=path!("discipline/conseil/nouvelle") view=modules::discipline::PagePlanifierSeance/>
                        <Route path=path!("discipline/conseil/seances/:id") view=modules::discipline::PageSeanceConseil/>
                        <Route path=path!("discipline/conseil/seances/:id/dossier/:pid") view=modules::discipline::PageDossierMembre/>
                        <Route path=path!("discipline/conseil/recours/:id") view=modules::discipline::PageRecoursSanction/>
                        <Route path=path!("discipline/procedures/:id/conseil") view=modules::discipline::PageProcedureConseil/>
                        <Route path=path!("discipline/procedures/:id/contestations") view=modules::discipline::PageContestationsFaits/>
                        <Route path=path!("discipline/effacement") view=modules::discipline::PageEffacement/>
                        <Route path=path!("discipline/droits-acces") view=modules::discipline::PageDossierDroits/>
                        <Route path=path!("discipline/sanctions-enregistrees") view=modules::discipline::PageSanctionExterne/>
                        <Route path=path!("discipline/mon-effacement") view=modules::discipline::PageEffacementFamille/>
                        <Route path=path!("discipline/remises") view=modules::discipline::PageRemises/>
                        <Route path=path!("discipline/famille") view=modules::discipline::PageProcedureFamille/>
                        <Route path=path!("discipline/saisines") view=modules::discipline::PageSaisines/>
                        <Route path=path!("signalements") view=modules::assiduite_vs::signalements::PageSignalements/>
                        <Route path=path!("evaluations") view=modules::evaluations::PageEvaluations/>
                        <Route path=path!("evaluations/grille") view=modules::evaluations::PageGrilleV3/>
                        <Route path=path!("evaluations/grille-historique") view=modules::evaluations::PageGrille/>
                        <Route path=path!("evaluations/classes/:id") view=modules::evaluations::PageVueClasse/>
                        <Route path=path!("evaluations/conseils/:id") view=modules::evaluations::PageConseil/>
                        <Route path=path!("conseils-classe") view=modules::conseils_classe::PageConseilsClasse/>
                        <Route path=path!("conseils-classe/:id") view=modules::conseils_classe::PageConseilClasse/>
                        <Route path=path!("evaluations/bulletins") view=modules::evaluations::PageBulletins/>
                        <Route path=path!("evaluations/bulletins/reglages") view=modules::evaluations::PageReglagesBulletin/>
                        <Route path=path!("evaluations/demandes") view=modules::evaluations::PageDemandesBulletins/>
                        // Socle 21, lot V10 : pilotage, évaluations communes, charge d'évaluations.
                        <Route path=path!("evaluations/pilotage") view=modules::evaluations_pilotage::PagePilotage/>
                        <Route path=path!("evaluations/communes") view=modules::evaluations_pilotage::PageCommunes/>
                        <Route path=path!("evaluations/communes/:id") view=modules::evaluations_pilotage::PageCommune/>
                        <Route path=path!("evaluations/charge") view=modules::evaluations_pilotage::PageCharge/>
                    </ParentRoute>
                    <ParentRoute path=path!("") view=GroupeRoutes>
                        // Socle 21, lot V15 : secrétariat des bulletins (contrôle, programmation, lots, registre, guichet).
                        <Route path=path!("evaluations/secretariat") view=modules::evaluations_secretariat::PageSecretariat/>
                        <Route path=path!("evaluations/guichet-bulletins") view=modules::evaluations_secretariat::PageGuichet/>
                        <Route path=path!("evaluations/eleves/:id") view=modules::evaluations::PageEvaluationsEleve/>
                        <Route path=path!("evaluations/eleves/:id/detail") view=modules::evaluations_famille::PageReleveExplique/>
                        <Route path=path!("evaluations/fin-de-periode") view=modules::evaluations_periode::PageFinDePeriode/>
                        <Route path=path!("evaluations/corrections") view=modules::evaluations_periode::PageCorrections/>
                        <Route path=path!("evaluations/revisions") view=modules::evaluations::PageRevisions/>
                        // Socle 21, lot V6 : appréciations (saisie en série, relecture, remarques, banque de phrases).
                        <Route path=path!("evaluations/appreciations") view=modules::evaluations_appreciations::PageAppreciations/>
                        <Route path=path!("evaluations/relecture-appreciations") view=modules::evaluations_appreciations::PageRelecture/>
                        <Route path=path!("evaluations/remarques-appreciations") view=modules::evaluations_appreciations::PageRemarques/>
                        <Route path=path!("evaluations/banque-phrases") view=modules::evaluations_appreciations::PageBanque/>
                        // Socle 21, lot V14 : cohabitation de l'an 1 (bulletins du logiciel tiers).
                        <Route path=path!("evaluations/bulletins-tiers") view=modules::evaluations_cohabitation::PageBulletinsTiers/>
                        // Socle 21, lot V3f : barème détaillé, détail des points, conversion.
                        <Route path=path!("evaluations/bareme-detaille") view=modules::evaluations_bareme::PageBaremeDetaille/>
                        // Socle 21, lot V16 : enseignements externes et contrôle du baccalauréat.
                        <Route path=path!("evaluations/externes") view=modules::evaluations_externes::PageExternes/>
                        <Route path=path!("evaluations/externes/eleve") view=modules::evaluations_externes::PageExternesEleve/>
                        <Route path=path!("evaluations/controle-bac") view=modules::evaluations_externes::PageControleBac/>
                        <Route path=path!("referentiel") view=modules::referentiel_admin::PageReferentiel/>
                        <Route path=path!("referentiel/annees") view=modules::referentiel_admin::PageAnnees/>
                        <Route path=path!("referentiel/structure") view=modules::referentiel_admin::PageStructure/>
                        <Route path=path!("referentiel/classes") view=modules::referentiel_admin::PageClassesAdmin/>
                        <Route path=path!("referentiel/calendrier") view=modules::referentiel_admin::PageCalendrier/>
                        <Route path=path!("referentiel/grille") view=modules::referentiel_admin::PageGrille/>
                        <Route path=path!("referentiel/offre") view=modules::matieres_offre::PageMatieresOffre/>
                        <Route path=path!("referentiel/cours") view=modules::cours_enseignement::PageCours/>
                        <Route path=path!("referentiel/groupes") view=modules::groupes_structure::PageGroupes/>
                        <Route path=path!("referentiel/demandes-changement") view=modules::demandes_structure::PageDemandesStructure/>
                        <Route path=path!("changement-enseignement") view=modules::demandes_structure::PageChangementEnseignement/>
                        <Route path=path!("referentiel/a-affecter") view=modules::affectations::PageAAffecter/>
                        <Route path=path!("referentiel/heures") view=modules::heures_structure::PageHeuresStructure/>
                        <Route path=path!("referentiel/calendrier-annee") view=modules::calendrier_structure::PageCalendrierAnnee/>
                        <Route path=path!("referentiel/enseignements-controle") view=modules::enseignements_eleve::PageControleEnseignements/>
                        <Route path=path!("referentiel/offre-gestion") view=modules::offre_gestion::PageOffreGestion/>
                        <Route path=path!("referentiel/regles-choix") view=modules::offre_gestion::PageReglesChoix/>
                        <Route path=path!("referentiel/semaines") view=modules::semaines_structure::PageSemaines/>
                        <Route path=path!("referentiel/grilles") view=modules::grilles_structure::PageGrilles/>
                        <Route path=path!("referentiel/periodisations") view=modules::periodisations_structure::PagePeriodisations/>
                        <Route path=path!("changer-espace") view=modules::securite::PageEspaces/>
                        <Route path=path!("direction/securite") view=modules::securite::PagePolitiqueSecurite/>
                        <Route path=path!("direction/connexion-externe") view=modules::connexion_externe::PageReglageExterne/>
                        <Route path=path!("direction/mentions-legales") view=modules::mentions::PageReglageMentions/>
                        <Route path=path!("documents") view=modules::documents::PageDocuments/>
                        <Route path=path!("documents/:id") view=modules::documents::PageEspace/>
                        <Route path=path!("direction/invitations") view=modules::comptes_invitations::PageComptesAInviter/>
                        <Route path=path!("direction/protections") view=modules::protections::PageProtections/>
                        <Route path=path!("direction/fiches-reliees") view=modules::individu::PageFichesReliees/>
                        <Route path=path!("direction/roles") view=modules::roles::PageRoles/>
                        <Route path=path!("direction/roles/nouveau") view=modules::roles::PageNouveauRole/>
                        <Route path=path!("direction/roles/groupes") view=modules::roles::PageResponsables/>
                        <Route path=path!("direction/roles/:id") view=modules::roles::PageRole/>
                        <Route path=path!("rapprochement") view=modules::rapprochement::PageRapprochement/>
                        <Route path=path!("reglements") view=modules::reglements::PageReglements/>
                        <Route path=path!("mes-recus") view=modules::reglements::PageMesRecus/>
                        <Route path=path!("porte-monnaie") view=modules::porte_monnaie::PagePorteMonnaie/>
                        <Route path=path!("mon-porte-monnaie") view=modules::porte_monnaie::PageMonPorteMonnaie/>
                        <Route path=path!("attestations") view=modules::attestations::PageAttestations/>
                        <Route path=path!("honorabilite") view=modules::obligations::PageHonorabilite/>
                        <Route path=path!("listes-mairie") view=modules::obligations::PageListesMairie/>
                        <Route path=path!("registre-accessibilite") view=modules::obligations::PageAccessibilite/>
                        <Route path=path!("professions-responsables") view=modules::obligations::PageProfessions/>
                        <Route path=path!("constat-effectifs") view=modules::obligations::PageConstatEffectifs/>
                        <Route path=path!("prevention") view=modules::prevention::PagePrevention/>
                        <Route path=path!("prevention/:id") view=modules::prevention::PageCampagne/>
                        <Route path=path!("ma-prevention") view=modules::prevention::PageMaPrevention/>
                        <Route path=path!("mes-attestations") view=modules::attestations::PageMesAttestations/>
                        <Route path=path!("mes-prelevements") view=modules::prelevements::PagePrelevementsFamille/>
                        <Route path=path!("prelevements") view=modules::prelevements::PagePrelevementsPersonnel/>
                        <Route path=path!("incidents-prelevement") view=modules::incidents_prelevement::PageIncidentsPrelevement/>
                        <Route path=path!("recouvrement") view=modules::recouvrement::PageRecouvrement/>
                        <Route path=path!("mes-ibans") view=modules::virements::PageMesIbans/>
                        <Route path=path!("lots-remboursement") view=modules::virements::PageLotsRemboursement/>
                        <Route path=path!("plans-apurement") view=modules::plans_apurement::PagePlansApurement/>
                        <Route path=path!("pilotage-paiements") view=modules::pilotage_paiements::PagePilotagePaiements/>
                        <Route path=path!("surendettement") view=modules::surendettement::PageSurendettement/>
                        <Route path=path!("recours-cosignataires") view=modules::recours_cosignataires::PageRecoursCosignataires/>
                        // Socle 30 : assistant IA (reformuler un texte) et réglages de l'établissement.
                        <Route path=path!("assistant") view=modules::ia::PageAssistant/>
                        <Route path=path!("assistant/absence") view=modules::ia::PageAbsenceIa/>
                        <Route path=path!("assistant/metiers") view=modules::ia::PageMetiersIa/>
                        <Route path=path!("assistant/enchainements") view=modules::ia::PageEnchainementsIa/>
                        <Route path=path!("assistant/enchainements/:id") view=modules::ia::PageEnchainementIa/>
                        <Route path=path!("assistant/reglages") view=modules::ia::PageReglagesIa/>
                        <Route path=path!("assistant/conversations") view=modules::ia::PageConversationsIa/>
                        <Route path=path!("assistant/brouillons/:id") view=modules::ia::PageBrouillonIa/>
                        <Route path=path!("assistant/message") view=modules::ia::PageMessageIa/>
                        <Route path=path!("assistant/incidents") view=modules::ia::PageIncidentsIa/>
                        <Route path=path!("assistant/documents") view=modules::ia::PageDocumentsIa/>
                        <Route path=path!("assistant/journal") view=modules::ia::PageJournalIa/>
                        <Route path=path!("rh/mes-bulletins") view=modules::paie_bulletins::PageMesBulletins/>
                        <Route path=path!("paie/bulletins") view=modules::paie_bulletins::PageBulletinsDirection/>
                        <Route path=path!("repas/reglages") view=modules::restauration_reglages::PageReglagesRestauration/>
                        <Route path=path!("internat/sorties") view=modules::internat::sorties::PageInternatSorties/>
                        <Route path=path!("internat/securite") view=modules::internat::securite::PageInternatSecurite/>
                        <Route path=path!("internat/vie") view=modules::internat::vie::PageInternatVie/>
                        <Route path=path!("internat/hebergement") view=modules::internat::hebergement::PageInternatHebergement/>
                        <Route path=path!("internat/vigilances") view=modules::internat::vigilances::PageInternatVigilances/>
                        <Route path=path!("edt/demandes") view=modules::edt_demandes::PageMesDemandesEdt/>
                        <Route path=path!("edt/demandes/file") view=modules::edt_demandes::PageFileDemandesEdt/>
                        <Route path=path!("edt/abonnements") view=modules::edt_abonnements::PageAbonnementsEdt/>
                        <Route path=path!("edt/ateliers-inscription") view=modules::edt_ateliers::PageAteliersInscription/>
                        <Route path=path!("edt/voeux") view=modules::edt_voeux::PageVoeuxEdt/>
                        <Route path=path!("inclusion/parametres") view=modules::inclusion::PageParametresInclusion/>
                        <Route path=path!("personnels/missions/types") view=modules::personnels_types_mission::PageTypesMission/>
                        <Route path=path!("personnels/visites") view=modules::visites::PageVisites/>
                        <Route path=path!("personnels/prevision") view=modules::preparation_annee::PagePreparationAnnee/>
                        <Route path=path!("personnels/service-du") view=modules::service_enseignant::gestion::PageServicesDus/>
                        <Route path=path!("personnels/mon-service") view=modules::service_enseignant::PageMonService/>
                        <Route path=path!("personnels/equipes") view=modules::personnels_equipes::PageEquipes/>
                        <Route path=path!("inscriptions/propositions") view=modules::inscriptions::PagePropositions/>
                        <Route path=path!("inscriptions/commissions") view=modules::inscriptions::PageCommissions/>
                        <Route path=path!("inscriptions/reglages") view=modules::inscriptions::PageReglagesInscriptions/>
                        <Route path=path!("inscriptions/contacts") view=modules::inscriptions::PageContacts/>
                        <Route path=path!("inscriptions/effectifs") view=modules::inscriptions::PageEffectifsPrevisionnels/>
                        <Route path=path!("personnel/rattrapages") view=modules::absences_personnels::PageRattrapages/>
                        <Route path=path!("personnel/greves") view=modules::absences_personnels::PageGreves/>
                        <Route path=path!("personnels/dossier-arrivee") view=modules::dossier_arrivee::PageMonDossierArrivee/>
                        <Route path=path!("personnels/arrivee") view=modules::personnels_arrivee::PageArriveeAgent/>
                        <Route path=path!("personnels/import") view=modules::personnels_import::PageImportPersonnel/>
                        <Route path=path!("personnels/telephones") view=modules::qui_appeler::PageQuiAppeler/>
                        <Route path=path!("personnels/planning") view=modules::planning_service::PagePlanningService/>
                        <Route path=path!("personnels/suivi") view=modules::personnels_suivi::PageSuiviPersonnels/>
                        <Route path=path!("personnels/organigramme") view=modules::organigramme::PageOrganigramme/>
                        <Route path=path!("personnels/remplacements-surveillants") view=modules::remplacements_surveillants::PageRemplacementsSurveillants/>
                        <Route path=path!("mes-notifications") view=modules::centre_notifications::PageCentreNotifications/>
                        <Route path=path!("notifications/suivi") view=modules::notifications::suivi::PageSuiviEnvois/>
                        <Route path=path!("notifications/familles") view=modules::notifications::vie_scolaire::PageFamillesAPrevenir/>
                        <Route path=path!("messages-a-tous") view=modules::notifications::diffusions::PageDiffusions/>
                        <Route path=path!("alertes") view=modules::notifications::urgence::PageUrgence/>
                        <Route path=path!("mes-coordonnees") view=modules::mes_coordonnees::PageMesCoordonnees/>
                        <Route path=path!("personnes") view=modules::personnes::PagePersonnes/>
                        <Route path=path!("personnes/:id") view=modules::personnes::PageFichePersonne/>
                        <Route path=path!("eleves/:id/famille") view=modules::situation_familiale::PageSituationFamiliale/>
                        <Route path=path!("eleves/:id/famille/separation") view=modules::separation_foyer::PageSeparationFoyer/>
                        <Route path=path!("accueil-remise") view=modules::remise_eleve::PageRemiseEleve/>
                        <Route path=path!("cartes-retrait") view=modules::remise_gestes::PageCartesRetrait/>
                        <Route path=path!("procurations") view=modules::remise_gestes::PageProcurations/>
                        <Route path=path!("famille/procurations") view=modules::remise_gestes::PageProcurationsFamille/>
                        <Route path=path!("mes-informations") view=modules::eleves_famille::PageInformationsEnfant/>
                    </ParentRoute>
                    <ParentRoute path=path!("") view=GroupeRoutes>
                        // Socle 27 : protection des données (vue d'ensemble, registre, durées, analyse d'impact, accès aux dossiers).
                        <Route path=path!("rgpd") view=modules::rgpd_conformite::PageConformite/>
                        <Route path=path!("rgpd/registre") view=modules::rgpd_conformite::PageRegistreTraitements/>
                        <Route path=path!("rgpd/durees") view=modules::rgpd_conformite::PageDureesConservation/>
                        <Route path=path!("rgpd/analyse-impact") view=modules::rgpd_conformite::PageAnalyseImpact/>
                        <Route path=path!("rgpd/revue-annuelle") view=modules::rgpd_conformite::PageRevueAnnuelle/>
                        <Route path=path!("rgpd/acces") view=modules::acces_controle::PageAccesDossiers/>
                        <Route path=path!("rgpd/conservation") view=modules::rgpd_conservation::PageConservation/>
                        <Route path=path!("rgpd/conservation/lots/:id") view=modules::rgpd_conservation::PageLotConservation/>
                        <Route path=path!("rgpd/gels") view=modules::rgpd_conservation::PageGels/>
                        <Route path=path!("rgpd/requisitions") view=modules::rgpd_conservation::PageRequisitions/>
                        <Route path=path!("rgpd/archives") view=modules::rgpd_conservation::PageArchives/>
                        <Route path=path!("rgpd/fin-contrat") view=modules::rgpd_conservation::PageFinContrat/>
                        <Route path=path!("stages") view=modules::stages::PageStages/>
                        <Route path=path!("stages/mes-conventions") view=modules::stages::PageMesConventions/>
                        <Route path=path!("stages/suivis") view=modules::stages::PageSuivis/>
                        <Route path=path!("stages/suivis/:id") view=modules::stages::PageSuivi/>
                        <Route path=path!("stages/visites") view=modules::stages::PageVisites/>
                        <Route path=path!("stages/semaines") view=modules::stages::PageSemaines/>
                        <Route path=path!("stages/allocation") view=modules::stages::PageAllocation/>
                        <Route path=path!("stages/offres") view=modules::stages::PageOffres/>
                        <Route path=path!("stages/avenants") view=modules::stages::PageAvenants/>
                        <Route path=path!("stages/accueil") view=modules::stages::PageAccueil/>
                        <Route path=path!("stages/reprise") view=modules::stages::PageReprise/>
                        <Route path=path!("stages/college") view=modules::stages::PageCollege/>
                        <Route path=path!("stages/pilotage") view=modules::stages::PagePilotage/>
                        <Route path=path!("stages/recherche") view=modules::stages::PageRecherche/>
                        <Route path=path!("stages/recherche/:eleve") view=modules::stages::PageJournalRecherche/>
                        <Route path=path!("stages/organismes/:id") view=modules::stages::PageOrganisme/>
                        <Route path=path!("stages/dossiers/:id") view=modules::stages::PageDossier/>
                        <Route path=path!("discipline/vigilance") view=modules::discipline::PageVigilance/>
                        <Route path=path!("discipline/pilotage") view=modules::discipline::PagePilotage/>
                        <Route path=path!("discipline/eleves/:id/synthese") view=modules::discipline::PageSyntheseConseil/>
                    </ParentRoute>
                </ParentRoute>
            </Routes>
            <ent_web_ui::ZoneNotifications/>
        </Router>
    }
}

/// `/web/eleves/:id` : le personnel ouvre la fiche hub (E9b) ; les familles et les élèves gardent le
/// dossier (leur lien, leurs droits), que le serveur seul décide.
#[component]
fn PageEleve() -> impl IntoView {
    let droits = noyau::coquille::use_droits();
    let session = noyau::session::use_session();
    move || {
        // Tant que la session n'a pas répondu, on ne sait pas qui regarde : aucune page ni requête.
        if session.moi.get().is_none() {
            return view! { <ent_web_ui::Squelette lignes=6 libelle="Chargement…"/> }.into_any();
        }
        if droits.get().personnel {
            modules::eleves::PageFicheHub().into_any()
        } else {
            modules::dossier::PageFicheEleve().into_any()
        }
    }
}

#[component]
fn PageIntrouvable() -> impl IntoView {
    view! {
        <Title text="Page introuvable"/>
        <main id="contenu" class="page page--etroite">
            <h1>"Page introuvable"</h1>
            <p><a href="/web">"Revenir à l'accueil"</a></p>
        </main>
    }
}

/// Point d'entrée WebAssembly : hydrate la page rendue par le serveur.
#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}

#[cfg(all(test, feature = "ssr"))]
mod tests_droits;

#[cfg(test)]
mod tests {
    /// Le macro `view!` regroupe les enfants par 16 : au-delà de 256 enfants directs d'un même
    /// groupe de routes, le tuple de tête dépasse 16 et l'application ne compile plus (erreur
    /// `MatchNestedRoutes`). Ce test échoue **avant** cette limite, pour qu'on ajoute un groupe
    /// (`GroupeRoutes`) à temps plutôt que de casser la file de versement.
    const MARGE_MAX: usize = 230;

    #[test]
    fn aucun_groupe_de_routes_ne_frole_la_limite_de_256_enfants() {
        let source = include_str!("lib.rs");
        let fin = source.find("#[cfg(test)]").expect("module de tests");
        let mut pile: Vec<usize> = vec![0];
        let mut pire = 0usize;
        for ligne in source[..fin].lines() {
            let t = ligne.trim_start();
            if t.starts_with("//") {
                continue;
            }
            if t.starts_with("<Route ") {
                *pile.last_mut().unwrap() += 1;
            } else if t.starts_with("<ParentRoute ") {
                *pile.last_mut().unwrap() += 1;
                pile.push(0);
            } else if t.starts_with("</ParentRoute>") {
                pire = pire.max(pile.pop().unwrap());
            }
        }
        pire = pire.max(pile.iter().copied().max().unwrap_or(0));
        assert!(
            pire <= MARGE_MAX,
            "un groupe de routes compte {pire} enfants directs (limite de compilation : 256, marge d'alerte : {MARGE_MAX}) : \
             déplacez des routes dans un nouveau <ParentRoute path=path!(\"\") view=GroupeRoutes>"
        );
    }
}
