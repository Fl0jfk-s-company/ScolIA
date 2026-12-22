import Foundation

/// Registre des modules de l'appli. **Une ligne par déclaration, par ordre alphabétique** : ajouter un module = un fichier
/// neuf (sa `DeclarationModule`) + une ligne ici. `RegistreModulesTests` vérifie les identifiants et les ordres uniques.
public enum RegistreModules {
    public static let declarations: [DeclarationModule] =
        ModulesHistoriques.declarations + [
            Restauration.declaration,
            Voyages.declaration,
            Voyages.declarationMaPart,
            Sante.declarationInfirmerie,
            Sante.declarationPai,
            FamilleEvaluations.declaration,
            AgendaMobile.declaration,
            AbsencesPersonnel.declarationEquipe,
            AbsencesPersonnel.declarationMesAbsences,
            Annuaire.declaration,
            Achats.declaration,
            FacturesAViser.declaration,
            Annuaire.declarationService,
            CourrierPersonnel.declaration,
            Cdi.declaration,
            ExamensCentre.declaration,
            PaieCompteurs.declaration,
            ArretPaie.declaration,
            .annonces,
            .cantine,
            .competences,
            .disciplineFamille,
            .bourses,
            .bulletins,
            .aFaire,
            .documents,
            .ecrireFamille,
            .examens,
            .factures,
            .finSeance,
            .internatFamille,
            .internatNuit,
            .parler,
            MiseEnSurete.declaration,
            RemiseEleve.declaration,
            .personnesAutorisees,
            .sorties,
            .surveillanceExamen,
            .colles,
            MonColloscope.declaration,
            .verificationAppels,
            .relancesFamilles,
            .suiviPersonnel,
            Visiteurs.declaration,
            declarationNotifications,
            declarationRencontres,
            DossierAssiduiteModule.declaration,
            DispensesPresenceModule.declaration,
            RetardsModule.declaration,
            Apprentissage.declaration,
            Orientation.declaration,
            Reinscription.declaration,
            RemiseCopie.declaration,
            DemandesAchat.declaration,
        ]

    public static func priorite(_ m: Module) -> Int? {
        declarations.first { $0.module == m }?.priorite
    }
}
