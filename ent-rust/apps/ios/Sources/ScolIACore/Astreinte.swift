import Foundation

// MARK: Astreinte technique (socle 44), miroir de `Astreinte.kt`.
// L'agent d'astreinte voit ses alertes et accuse réception. Le reste est sur le web.

public struct AppelAstreinte: Codable, Identifiable, Sendable {
    public let interventionId: String
    public let lieu: String?
    public let accuseLe: String?
    public let pourMoi: Bool
    public var id: String { interventionId }
}

public extension Module {
    static let astreinte = Module(id: "astreinte", titre: "Astreinte", ordre: 119, symbole: "bell.badge")
}

public enum Astreinte {
    public static let declaration = DeclarationModule(.astreinte) { c in
        c.profil == .personnel && c.aEtablissement("agenda.lieux.lire")
    }
}

public extension ApiClient {
    func appelsAstreinte() async throws -> [AppelAstreinte] { try await get("/materiel/astreintes/appels") }
    func accuserAstreinte(_ intervention: String) async throws {
        _ = try await envoyer("POST", "/materiel/interventions/\(seg(intervention))/accuser", corps: Data("{}".utf8))
    }
}
