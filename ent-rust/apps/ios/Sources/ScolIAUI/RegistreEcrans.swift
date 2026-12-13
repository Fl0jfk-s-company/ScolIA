#if os(iOS)
import ScolIACore

/// Registre des écrans par module. **Une ligne par déclaration d'écran, par ordre alphabétique** : un module neuf
/// déclare son écran dans son fichier et ajoute une ligne ici. Un module d'identifiant inconnu n'affiche rien.
enum RegistreEcrans {
    private static let declares: [EcranDeclare] =
        ecransHistoriques + [
            ecranDocuments,
            ecranEcrireFamille,
            ecranFinSeance,
            ecranPersonnesAutorisees,
            ecranNotifications,
            ecranRencontres,
            ecranRetards,
            EcranDeclare(.apprentissage) { EcranApprentissage(modele: $0.modele, profil: $0.espace.profil) },
            EcranDeclare(.instances) { EcranInstances(modele: $0.modele) },
        ]

    static func pour(_ module: Module) -> EcranDeclare? {
        declares.first { $0.module == module }
    }
}
#endif
