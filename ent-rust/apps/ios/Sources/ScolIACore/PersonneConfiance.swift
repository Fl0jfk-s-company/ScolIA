import Foundation

// Inclusion : la personne de confiance (socle 35, IN9, INC-304), miroir de `PersonneConfiance.kt`. Un titulaire ouvre
// une lecture seule à un proche déjà rattaché à l'enfant ; le serveur juge. Rien n'est gardé hors ligne.

public struct ProcheConfiance: Decodable, Equatable, Identifiable, Sendable {
    public let userId: String
    public let nom: String
    public var id: String { userId }
}

public struct AccesConfiance: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    /// Dernier jour d'accès, `AAAA-MM-JJ`.
    public let fin: String
    public let natureVisible: Bool
}

/// `GET /inclusion/delegations?eleve=`
public struct PersonnesConfiance: Decodable, Equatable, Sendable {
    public let active: Bool
    public let candidats: [ProcheConfiance]
    public let delegations: [AccesConfiance]
    public let finProposee: String
}

struct DeleguerConfianceBody: Encodable {
    let eleveId: String
    let userId: String
    let fin: String
    let natureVisible: Bool
}

public enum Confiance {
    public static let explication =
        "Elle lit les convocations et les mesures de votre enfant jusqu'à la date choisie. Elle ne signe rien et vous pouvez retirer cet accès à tout moment."
    public static let nature =
        "Lui montrer aussi le type exact des réunions (il peut révéler un accompagnement lié au handicap)"

    /// Rien à montrer : ni proche rattaché, ni accès déjà donné.
    public static func vide(_ p: PersonnesConfiance) -> Bool { p.delegations.isEmpty && (p.candidats.isEmpty || !p.active) }

    public static func libelleAcces(_ a: AccesConfiance) -> String { "\(a.nom) a accès jusqu'au \(Cdi.jour(a.fin))" }

    public static func intentionOuvrir(_ eleveId: String, _ userId: String, _ fin: String, _ nature: Bool) -> String {
        "confiance:\(eleveId):\(userId):\(fin):\(nature)"
    }

    public static func intentionRetirer(_ id: String) -> String { "confiance-retrait:\(id)" }
}

public extension ApiClient {
    func personnesConfiance(_ eleveId: String) async throws -> PersonnesConfiance {
        try await get("/inclusion/delegations?eleve=\(q(eleveId))")
    }

    func ouvrirConfiance(_ eleveId: String, userId: String, fin: String, natureVisible: Bool, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(DeleguerConfianceBody(eleveId: eleveId, userId: userId, fin: fin, natureVisible: natureVisible))
        _ = try await envoyer("POST", "/inclusion/delegations", corps: corps, cle: cle)
    }

    func retirerConfiance(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inclusion/delegations/\(seg(id))/revoquer", corps: nil, cle: cle)
    }
}
