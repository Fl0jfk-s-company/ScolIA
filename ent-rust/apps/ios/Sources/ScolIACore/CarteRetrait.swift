import Foundation

// MARK: Accueil : vérifier une carte de retrait (socle 4, lot A5). Miroir de `CarteRetrait.kt`.
// `POST` pour que le code ne paraisse jamais dans une adresse ; code et réponse en mémoire seulement.

struct CodeCarteBody: Encodable, Sendable {
    let code: String
}

public struct CarteVerifiee: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let eleveNom: String
    public let elevePrenom: String
    public let classe: String?
    public let personneId: String
    public let personneNom: String
    public let personnePrenom: String
    public let relation: String?
    /// `autorisee`, `interdite`, `sans_cible`, `non_autorisee` (jugé aujourd'hui).
    public let verdict: String
    public let absentCeMatin: Bool
    public let enSortie: Bool
    public let prevenu: Bool
    public let accesInterdit: Bool
}

public enum CarteRetrait {
    private static let alphabet = Set("ABCDEFGHJKLMNPQRSTUVWXYZ23456789")
    private static let longueur = 20

    /// Même normalisation que le serveur (espaces et tirets ignorés, majuscules) ; `nil` si ce n'est pas un code de carte.
    public static func normaliser(_ saisie: String) -> String? {
        let c = String(saisie.filter { !$0.isWhitespace && $0 != "-" }).uppercased()
        return c.count == longueur && c.allSatisfy({ alphabet.contains($0) }) ? c : nil
    }

    /// Même règle que le web : une exclusion en cours fait passer par la vie scolaire, jamais de feu vert.
    public static func autorisee(_ c: CarteVerifiee) -> Bool { c.verdict == "autorisee" && !c.accesInterdit }

    public static func libelleVerdict(_ v: String) -> String {
        switch v {
        case "autorisee": return "Personne autorisée aujourd'hui"
        case "interdite": return "Ne pas remettre l'élève : prévenir la direction"
        case "sans_cible": return "Ne pas remettre : une interdiction est en vigueur, prévenir la direction"
        default: return "Cette personne n'est plus autorisée à prendre l'élève"
        }
    }

    public static func alertes(_ c: CarteVerifiee) -> [String] {
        let a = [
            c.accesInterdit ? "Accès à l'établissement suspendu aujourd'hui." : nil,
            c.absentCeMatin ? "Noté absent ce matin." : nil,
            c.enSortie ? "Déjà en sortie." : nil,
            c.prevenu ? "La famille a prévenu pour aujourd'hui." : nil,
        ].compactMap { $0 }
        return a.isEmpty ? ["Aucun événement particulier aujourd'hui."] : a
    }

    public static let messageFormat = "Ce code n'est pas celui d'une carte de retrait (20 caractères)."
    public static let messagePiece = "Vérifiez aussi la pièce d'identité de la personne avant toute remise."
}

public extension ApiClient {
    func verifierCarteRetrait(_ code: String) async throws -> CarteVerifiee {
        try decoder(try await envoyer("POST", "/accueil/cartes-retrait/verifier", corps: try Self.encodeur.encode(CodeCarteBody(code: code))))
    }
}
