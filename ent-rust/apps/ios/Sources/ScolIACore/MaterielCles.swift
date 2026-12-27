import Foundation

// MARK: Clés et casiers (socle 44, lot RM5), miroir de `MaterielCles.kt`
// Source : `ent-types/src/materiel_cles.rs` (`MesClesDto`). Lecture seule ; la gestion reste sur le web (D-003).

public struct MaCle: Codable, Identifiable, Sendable {
    public let pretId: String
    public let etiquette: String
    public let libelle: String
    public let ouvre: [String]?
    public let detenteurExterne: String?
    public let debut: String
    public let retourPrevu: String
    public let recue: Bool?
    public var id: String { pretId }
}

public struct MonCasier: Codable, Identifiable, Sendable {
    public let numero: String
    public let lieuLibelle: String?
    /// `cle`, `code` ou `cadenas`.
    public let fermeture: String
    public let du: String
    public var id: String { numero }
}

public struct MesCles: Codable, Sendable {
    public let cles: [MaCle]
    public let casiers: [MonCasier]
}

public extension Module {
    static let mesCles = Module(id: "mesCles", titre: "Mes clés et mon casier", ordre: 104, symbole: "key")
}

public enum MaterielCles {
    public static let declaration = DeclarationModule(.mesCles) { c in c.profil == .personnel || c.profil == .eleve }

    public static func libelleFermeture(_ f: String) -> String {
        switch f {
        case "cle": return "Fermeture à clé"
        case "code": return "Fermeture à code"
        case "cadenas": return "Cadenas personnel"
        default: return "Autre fermeture"
        }
    }

    public static func detailCle(_ c: MaCle) -> String {
        var t: [String] = []
        if let o = c.ouvre, !o.isEmpty { t.append("Ouvre : \(o.joined(separator: ", "))") }
        if let x = c.detenteurExterne { t.append("Confiée à \(x)") }
        if c.recue != true { t.append("Réception à confirmer sur le web") }
        return t.joined(separator: " · ")
    }
}

public extension ApiClient {
    func mesCles() async throws -> MesCles { try await get("/materiel/cles/moi") }
}
