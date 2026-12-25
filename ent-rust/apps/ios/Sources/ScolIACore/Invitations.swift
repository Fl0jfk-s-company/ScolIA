import Foundation

// MARK: Invitations à un événement
// Miroir de `Invitations.kt`. L'équipe suit les réponses et publie ou clôt la page ; les familles répondent sans compte
// sur la page publique ; création, liste d'invités et export restent sur le web (D-003). Le serveur décide des droits.

public struct ReglagesInvitation: Codable, Sendable {
    public let titre: String
    public let lieu: String?
    public let debut: String
}

public struct Invitation: Codable, Identifiable, Sendable {
    public let id: String
    public let slug: String
    /// `brouillon`, `publie` ou `clos`.
    public let statut: String
    public let reglages: ReglagesInvitation
    public let invites: Int
    public let oui: Int
    public let non: Int
    public let personnes: Int
}

public struct ReponseInvitation: Codable, Identifiable, Sendable {
    public let id: String
    public let prenom: String
    public let nom: String
    public let classe: String?
    public let presence: Bool
    public let personnes: Int
}

public struct InviteInvitation: Codable, Identifiable, Sendable {
    public let id: String
    public let prenom: String
    public let nom: String
    public let classe: String?
    public let presence: Bool?
}

public struct DetailInvitation: Codable, Sendable {
    public let evenement: Invitation
    public let invites: [InviteInvitation]
    public let reponses: [ReponseInvitation]
}

public extension Module {
    static let invitations = Module(id: "invitations", titre: "Invitations", ordre: 168, symbole: "envelope.open")
}

public enum Invitations {
    public static let declaration = DeclarationModule(.invitations, priorite: 16) { c in
        c.profil == .personnel && (c.a("agenda.evenements.publier") || c.a("inscriptions.gerer"))
    }

    public static func statut(_ s: String) -> String {
        switch s {
        case "brouillon": return "Brouillon"
        case "publie": return "Publié"
        case "clos": return "Réponses closes"
        default: return "Autre"
        }
    }

    public static func bilan(_ e: Invitation) -> String { "\(e.oui) oui, \(e.non) non, \(e.personnes) personne(s) attendue(s)" }

    /// Geste proposé selon l'état : (statut demandé, libellé).
    public static func geste(_ statut: String) -> (String, String) {
        statut == "publie" ? ("clos", "Clore les réponses") : ("publie", "Publier la page")
    }
}

public extension ApiClient {
    func invitations() async throws -> [Invitation] { try await get("/invitations-evenements") }

    func invitation(_ id: String) async throws -> DetailInvitation { try await get("/invitations-evenements/\(seg(id))") }

    func statutInvitation(_ id: String, _ statut: String) async throws {
        _ = try await envoyer("POST", "/invitations-evenements/\(seg(id))/statut", corps: try JSONEncoder().encode(["statut": statut]))
    }
}
