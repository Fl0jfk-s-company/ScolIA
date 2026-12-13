import Foundation

/// Dossier d'assiduité (socle 12, AS9b) : lecture par la famille du suivi ouvert par la vie scolaire (entretiens, engagements).
/// Miroir de `DossierAssiduiteModule.kt` (même ordre 135, même priorité 12).
public enum DossierAssiduiteModule {
    public static let dossierAssiduite = Module(id: "dossier_assiduite", titre: "Dossier d'assiduité", ordre: 135, symbole: "checkmark.seal")

    public static let declaration = DeclarationModule(dossierAssiduite, priorite: 12) { c in
        c.profil == .famille
    }
}
