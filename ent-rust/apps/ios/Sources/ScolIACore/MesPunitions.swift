import Foundation

// « Mes punitions » (socle 13, D2). Miroir de `MesPunitions.kt`. Le serveur juge qui peut marquer « faite ».
// Replanifier, lever et annuler restent sur le web.

public extension Module {
    static let mesPunitions = Module(id: "mes_punitions", titre: "Mes punitions", ordre: 235, symbole: "checkmark.circle")
}

public struct PunitionMienne: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveNom: String
    public let typeLibelle: String
    public let etat: String
    public let motifFamille: String?
    public let travail: String?
    public let echeance: String?
    public let donneeLe: String
    public let seanceDebut: String?
    public let seanceLieu: String?
}

public struct PunitionASuivre: Decodable, Equatable, Identifiable, Sendable {
    public let punitionId: String
    public let eleveNom: String
    public let nature: String
    public let etat: String
    public let donneeLe: String
    public let dernierePresence: String?
    public var id: String { punitionId }
}

public extension ApiClient {
    func mesPunitions() async throws -> [PunitionMienne] { try await get("/discipline/punitions/miennes") }

    func punitionsASuivre() async throws -> [PunitionASuivre] { try await get("/discipline/punitions/a-suivre") }

    func marquerPunitionFaite(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/discipline/punitions/\(seg(id))/effectuee", corps: nil, cle: cle)
    }
}

public enum MesPunitions {
    public static let declaration = DeclarationModule(.mesPunitions) { c in
        c.profil == .personnel && (c.a("punitions.donner") || voitASuivre(c.droits))
    }

    public static func voitASuivre(_ droits: [Droit]) -> Bool {
        droits.contains { $0.action == "discipline.retenues.gerer" && $0.portee == "etablissement" }
    }

    /// États depuis lesquels le serveur accepte « faite » (`EtatPunition`).
    public static func peutMarquerFaite(_ etat: String) -> Bool { ["donnee", "planifiee", "non_effectuee"].contains(etat) }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "donnee": return "À faire"
        case "planifiee": return "Retenue prévue"
        case "effectuee": return "Faite"
        case "non_effectuee": return "Non faite"
        case "annulee": return "Annulée"
        case "levee": return "Levée"
        default: return etat
        }
    }

    /// À faire d'abord (les non faites en tête), puis le reste dans l'ordre du serveur.
    public static func trier(_ liste: [PunitionMienne]) -> [PunitionMienne] {
        let rang: (PunitionMienne) -> Int = { $0.etat == "non_effectuee" ? 0 : (peutMarquerFaite($0.etat) ? 1 : 2) }
        return liste.enumerated().sorted { (rang($0.element), $0.offset) < (rang($1.element), $1.offset) }.map(\.element)
    }

    public static let messageCoupure = "Pas de réseau : rien n'a été changé."
}
