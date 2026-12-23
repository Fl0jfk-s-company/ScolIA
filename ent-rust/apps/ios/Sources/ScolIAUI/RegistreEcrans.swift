#if os(iOS)
import ScolIACore

/// Registre des écrans par module. **Une ligne par déclaration d'écran, par ordre alphabétique** : un module neuf
/// déclare son écran dans son fichier et ajoute une ligne ici. Un module d'identifiant inconnu n'affiche rien.
enum RegistreEcrans {
    private static let declares: [EcranDeclare] =
        ecransHistoriques + [
            ecranRepas,
            ecranVoyages,
            ecranMaPartVoyage,
            ecranInfirmerie,
            ecranMonPai,
            ecranReleve,
            ecranCalendrier,
            ecranAbsencesEquipe,
            ecranMesAbsences,
            ecranAchats,
            ecranAlertesCours,
            ecranEvaluationsNonPubliees,
            ecranMesMissions,
            ecranFacturesAViser,
            ecranAnnuaire,
            ecranCdi,
            ecranExamensCentre,
            ecranPaieCompteurs,
            ecranArretPaie,
            ecranMonService,
            ecranCourrier,
            ecranAnnonces,
            ecranCantine,
            ecranCompetences,
            ecranDisciplineFamille,
            ecranBourses,
            ecranBulletins,
            ecranAFaire,
            ecranDocuments,
            ecranEcrireFamille,
            ecranExamens,
            ecranFactures,
            ecranFinSeance,
            ecranInternatFamille,
            ecranInternatNuit,
            ecranParler,
            ecranMiseEnSurete,
            ecranRemiseEleve,
            ecranEnvoiInfirmerie,
            ecranExclusionsCours,
            ecranFileDiscipline,
            ecranRetenuesAed,
            ecranSuiviPersonnel,
            ecranPersonnesAutorisees,
            ecranSorties,
            ecranSurveillanceExamen,
            ecranColles,
            ecranMonColloscope,
            ecranVerificationAppels,
            ecranRelancesFamilles,
            ecranVisiteurs,
            ecranNotifications,
            ecranOrientation,
            ecranDemandesAchat,
            ecranDemandes,
            ecranDemandesAValider,
            ecranStages,
            ecranRencontres,
            ecranReinscription,
            ecranRemiseCopie,
            ecranDossierAssiduite,
            ecranDispensesPresence,
            ecranRetards,
            EcranDeclare(.apprentissage) { EcranApprentissage(modele: $0.modele, profil: $0.espace.profil) },
        ]

    static func pour(_ module: Module) -> EcranDeclare? {
        declares.first { $0.module == module }
    }
}
#endif
