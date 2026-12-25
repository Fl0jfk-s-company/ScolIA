import Foundation

// MARK: Offres partenaires (famille)
// Miroir de `Partenariats.kt` : suivre ses inscriptions et les annuler. L'inscription et la gestion par l'équipe
// restent sur le web (D-003). Le serveur décide des droits.

public struct InscriptionPartenaire: Codable, Identifiable, Sendable {
    public let id: String
    public let offre: String
    public let eleve: String
    /// `soumise`, `validee`, `refusee` ou `annulee`.
    public let statut: String
    /// `attente`, `regle`, `exonere` ou `rembourse`.
    public let paiement: String
    public let note: String?
}

public struct OffrePartenaire: Codable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let resume: String?
    public let ouverte: Bool
}

public struct OffreFamille: Codable, Sendable {
    public let offre: OffrePartenaire
}

public struct PartenariatsFamille: Codable, Sendable {
    public let offres: [OffreFamille]
    public let inscriptions: [InscriptionPartenaire]
}

public extension Module {
    static let partenariats = Module(id: "partenariats", titre: "Offres partenaires", ordre: 169, symbole: "tag")
}

public enum Partenariats {
    public static let declaration = DeclarationModule(.partenariats, priorite: 16) { c in c.profil == .famille }

    public static func statut(_ s: String) -> String {
        switch s {
        case "soumise": return "À valider"
        case "validee": return "Validée"
        case "refusee": return "Refusée"
        case "annulee": return "Annulée"
        default: return "Autre"
        }
    }

    public static func paiement(_ s: String) -> String {
        switch s {
        case "attente": return "Paiement en attente"
        case "regle": return "Réglé"
        case "exonere": return "Exonéré"
        case "rembourse": return "Remboursé"
        default: return "Autre"
        }
    }

    public static func annulable(_ statut: String) -> Bool { statut == "soumise" || statut == "validee" }
}

public extension ApiClient {
    func partenariatsFamille() async throws -> PartenariatsFamille { try await get("/famille/partenariats") }

    func annulerPartenariat(_ id: String) async throws {
        _ = try await envoyer("POST", "/famille/partenariats/inscriptions/\(seg(id))/annuler", corps: Data("{}".utf8))
    }
}
