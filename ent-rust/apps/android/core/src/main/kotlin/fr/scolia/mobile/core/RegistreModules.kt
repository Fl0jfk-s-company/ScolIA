package fr.scolia.mobile.core

/**
 * Registre des modules de l'appli. **Une ligne par déclaration, par ordre alphabétique** : ajouter un module = un fichier
 * neuf (sa `DeclarationModule`) + une ligne ici. Le test d'architecture `RegistreModulesTest` vérifie qu'aucune
 * déclaration n'est oubliée, que les identifiants sont uniques et que l'ordre d'affichage l'est aussi.
 */
object RegistreModules {
    val declarations: List<DeclarationModule> = ModulesHistoriques.declarations + listOf(
        Restauration.DECLARATION,
        Voyages.DECLARATION,
        Voyages.DECLARATION_MA_PART,
        Sante.DECLARATION_INFIRMERIE,
        Sante.DECLARATION_PAI,
        FamilleEvaluations.DECLARATION,
        AgendaMobile.DECLARATION,
        AbsencesPersonnel.DECLARATION_EQUIPE,
        AbsencesPersonnel.DECLARATION_MES_ABSENCES,
        Annuaire.DECLARATION,
        Achats.DECLARATION,
        SuiviEvaluations.DECLARATION_ALERTES,
        SuiviEvaluations.DECLARATION_NON_PUBLIEES,
        MesMissions.DECLARATION,
        FacturesAViser.DECLARATION,
        Annuaire.DECLARATION_SERVICE,
        Cdi.DECLARATION,
        ExamensCentre.DECLARATION,
        PaieCompteurs.DECLARATION,
        ArretPaie.DECLARATION,
        DECLARATION_ANNONCES,
        DECLARATION_CANTINE,
        DECLARATION_COMPETENCES,
        DECLARATION_DISCIPLINE_FAMILLE,
        DECLARATION_BOURSES,
        DECLARATION_BULLETINS,
        DECLARATION_A_FAIRE,
        DECLARATION_DOCUMENTS,
        DECLARATION_ECRIRE_FAMILLE,
        DECLARATION_EXAMENS,
        DECLARATION_FACTURES,
        DECLARATION_FIN_SEANCE,
        DECLARATION_INTERNAT_FAMILLE,
        DECLARATION_INTERNAT_NUIT,
        InternatInstallation.DECLARATION,
        DECLARATION_PARLER,
        DECLARATION_PERSONNES_AUTORISEES,
        DECLARATION_SORTIES,
        DECLARATION_SURVEILLANCE_EXAMEN,
        DECLARATION_COLLES,
        MonColloscope.DECLARATION,
        DECLARATION_VERIFICATION_APPELS,
        DECLARATION_RELANCES_FAMILLES,
        Visiteurs.DECLARATION,
        PeriscolaireModules.DECLARATION_ACTIVITES,
        PeriscolaireModules.DECLARATION_TRANSPORT,
        PeriscolaireModules.DECLARATION_ACTIVITES_ENFANT,
        DECLARATION_SUIVI_PERSONNEL,
        declarationNotifications,
        declarationRencontres,
        DossierAssiduiteModule.declaration,
        DispensesPresenceModule.declaration,
        RetardsModule.declaration,
        Apprentissage.DECLARATION,
        Orientation.DECLARATION,
    )

    fun priorite(m: Module): Int? = declarations.firstOrNull { it.module == m }?.priorite
}
