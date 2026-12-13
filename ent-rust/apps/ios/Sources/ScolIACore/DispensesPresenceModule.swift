import Foundation

/// Dispenses de présence (socle 12, AS8) : lecture par la famille des dispenses décidées pour ses enfants (jamais une inaptitude).
/// Miroir de `DispensesPresenceModule.kt` (même ordre 137, même priorité 12).
public enum DispensesPresenceModule {
    public static let dispensesPresence = Module(id: "dispenses_presence", titre: "Dispenses de présence", ordre: 137, symbole: "figure.walk")

    public static let declaration = DeclarationModule(dispensesPresence, priorite: 12) { c in
        c.profil == .famille
    }
}
