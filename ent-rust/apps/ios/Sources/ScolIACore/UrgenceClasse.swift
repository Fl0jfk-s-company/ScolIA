import Foundation

// « Urgence en classe » (socle 34, SAN-308) depuis l'appel. Jamais mis en attente hors ligne : sans réseau, on appelle.

public struct UrgenceEnvoyee: Decodable, Sendable {
    public let prevenus: Int
    public let numeros: [[String]]
}

public enum UrgenceClasse {
    public static let secours = "En cas de danger, appelez d'abord le 15 ou le 112."

    public static func compteRendu(_ u: UrgenceEnvoyee) -> String {
        let numeros = u.numeros.filter { $0.count == 2 }.map { "\($0[0]) : \($0[1])" }.joined(separator: " · ")
        let tete = u.prevenus == 0 ? "Personne n'a pu être prévenu : appelez vous-même." : "\(u.prevenus) personne(s) prévenue(s)."
        return "\(tete) \(numeros)".trimmingCharacters(in: .whitespaces)
    }
}

private struct UrgenceClasseBody: Encodable {
    let lieu: String
}

extension ApiClient {
    public func urgenceClasse(lieu: String) async throws -> UrgenceEnvoyee {
        try decoder(try await envoyer("POST", "/sante/urgence-classe", corps: try Self.encodeur.encode(UrgenceClasseBody(lieu: lieu))))
    }
}
