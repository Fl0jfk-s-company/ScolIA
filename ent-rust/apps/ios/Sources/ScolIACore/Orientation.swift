import Foundation

// Orientation (socle 37), lecture seule pour l'élève et la famille. Miroir de `Orientation.kt` : la rencontre obligatoire (3e, 2de)
// et les entretiens d'orientation. La famille ne lit jamais les points abordés, seulement les suites que l'équipe a partagées
// (R-OR20). Réponses, vœux et carnet restent sur le web (D-003). Décodé avec `.convertFromSnakeCase`.

public struct RencontreOrientation: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    /// `attendue`, `proposee`, `confirmee`, `faite`, `refusee` ou `impossible`.
    public let etat: String
    public let prevueLe: String?
    public let faiteLe: String?
    public let motif: String?
    public init(id: String, etat: String, prevueLe: String? = nil, faiteLe: String? = nil, motif: String? = nil) {
        self.id = id; self.etat = etat; self.prevueLe = prevueLe; self.faiteLe = faiteLe; self.motif = motif
    }
}

public struct EntretienOrientation: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let motif: String
    /// `demande`, `planifie`, `tenu` ou `annule`.
    public let etat: String
    public let prevuLe: String?
    public let lieu: String?
    public let suitesConvenues: String?
    public let suitesPubliees: Bool
    public let tenuLe: String?

    enum CodingKeys: String, CodingKey { case id, motif, etat, prevuLe, lieu, suitesConvenues, suitesPubliees, tenuLe }

    public init(id: String, motif: String, etat: String, prevuLe: String? = nil, lieu: String? = nil,
                suitesConvenues: String? = nil, suitesPubliees: Bool = false, tenuLe: String? = nil) {
        self.id = id; self.motif = motif; self.etat = etat; self.prevuLe = prevuLe; self.lieu = lieu
        self.suitesConvenues = suitesConvenues; self.suitesPubliees = suitesPubliees; self.tenuLe = tenuLe
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        motif = try c.decode(String.self, forKey: .motif)
        etat = try c.decode(String.self, forKey: .etat)
        prevuLe = try c.decodeIfPresent(String.self, forKey: .prevuLe)
        lieu = try c.decodeIfPresent(String.self, forKey: .lieu)
        suitesConvenues = try c.decodeIfPresent(String.self, forKey: .suitesConvenues)
        suitesPubliees = try c.decodeIfPresent(Bool.self, forKey: .suitesPubliees) ?? false
        tenuLe = try c.decodeIfPresent(String.self, forKey: .tenuLe)
    }
}

public extension Module {
    static let orientation = Module(id: "orientation", titre: "Orientation", ordre: 197, symbole: "list.bullet")
}

public enum CheminsOrientation {
    public static func rencontres(_ eleve: String) -> String { "/orientation/eleves/\(seg(eleve))/rencontres" }
    public static func entretiens(_ eleve: String) -> String { "/orientation/eleves/\(seg(eleve))/entretiens" }
}

public extension ApiClient {
    func rencontresOrientation(_ eleve: String) async throws -> [RencontreOrientation] { try await get(CheminsOrientation.rencontres(eleve)) }
    func entretiensOrientation(_ eleve: String) async throws -> [EntretienOrientation] { try await get(CheminsOrientation.entretiens(eleve)) }
}

public enum Orientation {
    /// Visible de l'élève et de la famille ; le serveur reste seul juge de chaque appel.
    public static let declaration = DeclarationModule(.orientation) { c in
        c.profil == .eleve || c.profil == .famille
    }

    public static func libelleRencontre(_ etat: String) -> String {
        switch etat {
        case "attendue": return "À proposer"
        case "proposee": return "Proposée : à confirmer"
        case "confirmee": return "Confirmée"
        case "faite": return "Faite"
        case "refusee": return "Refusée"
        case "impossible": return "Impossible"
        default: return etat
        }
    }

    public static func libelleEntretien(_ etat: String) -> String {
        switch etat {
        case "demande": return "Demandé"
        case "planifie": return "Planifié"
        case "tenu": return "Tenu"
        case "annule": return "Annulé"
        default: return etat
        }
    }

    /// Les suites ne s'affichent que si l'équipe les a partagées.
    public static func suitesVisibles(_ e: EntretienOrientation) -> String? {
        guard e.suitesPubliees, let s = e.suitesConvenues, !s.isEmpty else { return nil }
        return s
    }
}
