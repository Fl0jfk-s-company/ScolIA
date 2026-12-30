import Foundation

// MARK: « Mon matériel » (socle 44, RSM-136), miroir de `MonMateriel.kt`

public struct MonPret: Codable, Identifiable, Sendable {
    public let id: String
    public let etiquette: String
    public let libelle: String
    public let retourPrevu: String
    public let enRetard: Bool
    public let enfant: String?
}

public extension Module {
    static let monMateriel = Module(id: "monMateriel", titre: "Mon matériel", ordre: 76, symbole: "laptopcomputer")
}

public enum MonMateriel {
    public static let declaration = DeclarationModule(.monMateriel) { c in c.profil == .eleve || c.profil == .famille }

    public static func titre(_ p: MonPret) -> String {
        [p.enfant, p.libelle].compactMap { $0 }.joined(separator: " : ")
    }
}

public extension ApiClient {
    func monMateriel() async throws -> [MonPret] { try await get("/materiel/mon-materiel") }
}
