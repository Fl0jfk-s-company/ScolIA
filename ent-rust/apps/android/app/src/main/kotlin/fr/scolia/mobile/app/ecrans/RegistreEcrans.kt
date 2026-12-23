package fr.scolia.mobile.app.ecrans

import fr.scolia.mobile.core.Apprentissage
import fr.scolia.mobile.core.Module

/**
 * Registre des écrans par module. **Une ligne par déclaration d'écran, par ordre alphabétique** (`+ ecranXxx`) :
 * un module neuf ajoute son écran dans son fichier et une ligne ici. Le module d'identifiant inconnu n'affiche rien.
 */
object RegistreEcrans {
    private val declares: List<EcranDeclare> = ecransHistoriques + listOf(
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
        ecranDemandes,
        ecranDemandesAValider,
        ecranStages,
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
        ecranReinscription,
        ecranRemiseCopie,
        ecranRencontres,
        ecranDossierAssiduite,
        ecranDispensesPresence,
        ecranRetards,
        ecranDemandesAchat,
        EcranDeclare(Apprentissage.MODULE) { m, c, _ -> EcranApprentissage(m, c.espace.profil) },
    )

    fun pour(module: Module): EcranDeclare? = declares.firstOrNull { it.module == module }
}
