package fr.scolia.mobile.core

/**
 * Registre des modules de l'appli. **Une ligne par déclaration, par ordre alphabétique** : ajouter un module = un fichier
 * neuf (sa `DeclarationModule`) + une ligne ici. Le test d'architecture `RegistreModulesTest` vérifie qu'aucune
 * déclaration n'est oubliée, que les identifiants sont uniques et que l'ordre d'affichage l'est aussi.
 */
object RegistreModules {
    val declarations: List<DeclarationModule> = ModulesHistoriques.declarations +
        declarationNotifications +
        declarationPorteMonnaie +
        declarationRecus +
        declarationRencontres

    fun priorite(m: Module): Int? = declarations.firstOrNull { it.module == m }?.priorite
}
