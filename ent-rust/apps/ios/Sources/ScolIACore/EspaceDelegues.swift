import Foundation

// Les délégués et leur classe, miroir d'`EspaceDelegues.kt`. L'élève écrit à sa classe ; le professeur principal ou
// l'organisateur des élections valide ou écarte. Le serveur décide des classes, de la modération et de ce qui est visible.

public struct MessageClasse: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let auteur: String
    public let texte: String
    public let creeLe: String
    public let enAttente: Bool
}

public struct EspaceClasse: Decodable, Equatable, Identifiable, Sendable {
    public let classeId: String
    public let classe: String
    public let peutModerer: Bool
    public let messages: [MessageClasse]
    public var id: String { classeId }
}

struct MessageClasseBody: Encodable { let texte: String }

struct DecisionMessageClasseBody: Encodable { let valider: Bool }

public extension Module {
    static let espaceDelegues = Module(id: "espace_delegues", titre: "Délégués et classe", ordre: 78, symbole: "person.3")
}

public enum EspaceDelegues {
    public static let declaration = DeclarationModule(.espaceDelegues) { c in
        c.profil == .eleve || (c.profil == .personnel && (c.enseigne || c.aEtablissement("elections.organiser")))
    }

    public static let longueurMax = 1000

    /// Le message prêt à envoyer, ou `nil` s'il est vide ou trop long.
    public static func message(_ texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty || t.utf16.count > longueurMax ? nil : t
    }

    public static func intentionEnvoi(_ classeId: String, _ texte: String) -> String { "espace-delegues:\(classeId):\(texte)" }

    public static func intentionDecision(_ id: String, _ valider: Bool) -> String { "espace-delegues-decision:\(id):\(valider)" }
}

public extension ApiClient {
    func espacesDelegues() async throws -> [EspaceClasse] { try await get("/espaces-delegues") }

    func ecrireClasse(_ classeId: String, _ texte: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/espaces-delegues/\(seg(classeId))", corps: try Self.encodeur.encode(MessageClasseBody(texte: texte)), cle: cle)
    }

    func deciderMessageClasse(_ id: String, valider: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/espaces-delegues/messages/\(seg(id))", corps: try Self.encodeur.encode(DecisionMessageClasseBody(valider: valider)), cle: cle)
    }
}
