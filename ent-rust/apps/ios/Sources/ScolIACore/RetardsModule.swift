import Foundation

/// Retards et billets d'entrée (socle 12, AS7a) : proposé au personnel qui peut localiser un élève (vie scolaire, accueil).
/// Miroir de `RetardsModule.kt` (même identifiant d'ordre 125, même priorité).
public enum RetardsModule {
    public static let retards = Module(id: "retards", titre: "Retards", ordre: 125, symbole: "clock.badge.exclamationmark")

    public static let declaration = DeclarationModule(retards, priorite: 11) { c in
        c.profil == .personnel && c.a("localisation.poser")
    }
}
