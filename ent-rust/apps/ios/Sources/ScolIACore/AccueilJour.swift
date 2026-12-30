import Foundation

// Accueil : la liste du jour (socle 19, AG8 et AG9), miroir de `AccueilJour.kt`. Jamais de motif, jamais en cache.

public struct Attendu: Decodable, Equatable, Sendable {
    public let heureDebut: String?
    public let libelle: String
    public let lieu: String?
    public let hoteNom: String?
    public let attendus: [String]
    public let annule: Bool
    public let rdvId: String?
    public let arrivee: String?
}

public struct JourAccueil: Decodable, Equatable, Sendable {
    public let jour: String
    public let elements: [Attendu]
}

public enum AccueilMobile {
    public static let droit = "accueil.visiteurs"

    public static func titre(_ a: Attendu) -> String { a.attendus.isEmpty ? a.libelle : a.attendus.joined(separator: ", ") }

    public static func detail(_ a: Attendu) -> String {
        let heure = a.heureDebut.map { String($0.prefix(5)) } ?? "Journée"
        return [heure, a.attendus.isEmpty ? nil : a.libelle, a.hoteNom.map { "pour \($0)" }, a.lieu]
            .compactMap { $0 }.joined(separator: " · ")
    }

    public static func etat(_ a: Attendu) -> String? {
        if a.annule { return "Annulé" }
        return a.arrivee.map { "Arrivé à \($0.prefix(5))" }
    }

    public static func peutNoter(_ a: Attendu) -> Bool { a.rdvId != nil && a.arrivee == nil && !a.annule }
}

public extension ApiClient {
    func accueilJour() async throws -> JourAccueil { try await get("/agenda/accueil") }

    func noterArrivee(_ rdvId: String) async throws {
        _ = try await envoyer("POST", "/agenda/accueil/\(seg(rdvId))/arrivee", corps: nil)
    }
}
