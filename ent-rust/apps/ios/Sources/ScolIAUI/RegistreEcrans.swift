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
            ecranInternatInstallation,
            ecranParler,
            ecranSuiviPersonnel,
            ecranPersonnesAutorisees,
            ecranSorties,
            ecranSurveillanceExamen,
            ecranColles,
            ecranMonColloscope,
            ecranVerificationAppels,
            ecranRelancesFamilles,
            ecranVisiteurs,
            ecranPeriscolaire,
            ecranTransport,
            ecranActivitesEnfant,
            ecranNotifications,
            ecranOrientation,
            ecranRencontres,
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
