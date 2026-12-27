import Foundation

// Restauration (socle 40, R6 et R7) pour les familles et l'élève majeur, miroir de `RestaurationPlus.kt` : choix
// alimentaires non médicaux et demandes de remise. Le serveur décide de tout. Une allergie ne se déclare jamais ici.

public struct PreferencesRepas: Decodable, Equatable, Sendable {
    public let actives: Bool
    public let codes: [String]
}

public struct PreferencesRepasBody: Encodable, Equatable, Sendable {
    public let codes: [String]
    public init(codes: [String]) { self.codes = codes }
}

public struct RemiseRepas: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let du: String
    public let au: String
    public let motif: String
    public let statut: String
}

public struct DemandeRemiseBody: Encodable, Equatable, Sendable {
    public let du: String
    public let au: String
    public let motif: String
    public init(du: String, au: String, motif: String) { self.du = du; self.au = au; self.motif = motif }
}

public enum RestaurationPlus {
    public static let preferences = ["vegetarien", "sans_viande", "sans_porc", "sans_poisson"]
    public static let motifsRemise = ["absence_justifiee", "stage", "depart", "autre"]

    public static func libelle(_ c: String) -> String {
        switch c {
        case "vegetarien": return "Végétarien"
        case "sans_viande": return "Sans viande"
        case "sans_porc": return "Sans porc"
        case "sans_poisson": return "Sans poisson"
        case "absence_justifiee": return "Absence justifiée"
        case "stage": return "Stage"
        case "depart": return "Départ"
        case "autre": return "Autre"
        case "deposee": return "À décider"
        case "accordee": return "Accordée"
        case "refusee": return "Refusée"
        default: return c
        }
    }

    /// Ajoute ou retire un choix, dans l'ordre du catalogue ; un code inconnu est écarté.
    public static func basculer(_ codes: [String], _ code: String) -> [String] {
        var choisis = Set(codes)
        if choisis.contains(code) { choisis.remove(code) } else { choisis.insert(code) }
        return preferences.filter { choisis.contains($0) }
    }
}

public extension ApiClient {
    func preferencesRepas(_ eleveId: String) async throws -> PreferencesRepas { try await get("/eleves/\(seg(eleveId))/repas/preferences") }

    func poserPreferencesRepas(_ eleveId: String, _ codes: [String], cle: String? = nil) async throws {
        _ = try await envoyer("PUT", "/eleves/\(seg(eleveId))/repas/preferences", corps: try Self.encodeur.encode(PreferencesRepasBody(codes: codes)), cle: cle)
    }

    func remisesRepas(_ eleveId: String) async throws -> [RemiseRepas] { try await get("/eleves/\(seg(eleveId))/repas/remises") }

    func demanderRemiseRepas(_ eleveId: String, _ corps: DemandeRemiseBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/eleves/\(seg(eleveId))/repas/remises", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}
