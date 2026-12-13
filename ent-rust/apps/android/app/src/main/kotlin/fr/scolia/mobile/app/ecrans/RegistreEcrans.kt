package fr.scolia.mobile.app.ecrans

import fr.scolia.mobile.core.Apprentissage
import fr.scolia.mobile.core.Instances
import fr.scolia.mobile.core.Module

/**
 * Registre des écrans par module. **Une ligne par déclaration d'écran, par ordre alphabétique** (`+ ecranXxx`) :
 * un module neuf ajoute son écran dans son fichier et une ligne ici. Le module d'identifiant inconnu n'affiche rien.
 */
object RegistreEcrans {
    private val declares: List<EcranDeclare> = ecransHistoriques + listOf(
        ecranDocuments,
        ecranEcrireFamille,
        ecranFinSeance,
        ecranPersonnesAutorisees,
        ecranNotifications,
        ecranRencontres,
        ecranRetards,
        EcranDeclare(Apprentissage.MODULE) { m, c, _ -> EcranApprentissage(m, c.espace.profil) },
        EcranDeclare(Instances.MODULE) { m, _, _ -> EcranInstances(m) },
    )

    fun pour(module: Module): EcranDeclare? = declares.firstOrNull { it.module == module }
}
