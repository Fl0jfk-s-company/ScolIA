import Foundation

// Changer d'espace : un professeur qui est aussi parent (personnels, socle 6, lots P2 et P12 ; PRS-29), miroir de `Casquettes.kt`.
// Le serveur garde la casquette dans la session : après la bascule, l'appli relit qui elle est et ses droits.

public struct Casquette: Codable, Equatable, Identifiable, Sendable {
    public let code: String
    public let libelle: String
    public let active: Bool
    public var id: String { code }
    public init(code: String, libelle: String, active: Bool = false) { self.code = code; self.libelle = libelle; self.active = active }
}

public struct CasquettesSession: Codable, Equatable, Sendable {
    public let casquettes: [Casquette]
    public init(casquettes: [Casquette] = []) { self.casquettes = casquettes }
}

public enum Casquettes {
    /// Espaces vers lesquels basculer ; vide si le compte n'a qu'un espace (rien à montrer).
    public static func autres(_ s: CasquettesSession) -> [Casquette] { s.casquettes.count < 2 ? [] : s.casquettes.filter { !$0.active } }

    public static func action(_ c: Casquette) -> String { "Passer dans : \(c.libelle)" }
}

public extension ApiClient {
    func casquettes() async throws -> CasquettesSession { try await get("/auth/casquettes") }

    func basculerCasquette(_ code: String) async throws -> CasquettesSession { try await post("/auth/casquette", ["casquette": code]) }
}
