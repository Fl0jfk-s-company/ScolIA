import Foundation

// Orientation (socle 37) : lecture pour l'élève et la famille, réponse de la famille à la rencontre. Miroir de `Orientation.kt` : la rencontre obligatoire (3e, 2de)
// et les entretiens d'orientation. La famille ne lit jamais les points abordés, seulement les suites que l'équipe a partagées
// (R-OR20). Seule écriture : la réponse de la famille à la date proposée ; vœux et carnet restent sur le web (D-003). Décodé avec `.convertFromSnakeCase`.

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

struct ReponseRencontreBody: Encodable, Sendable {
    let accepte: Bool
    let motif: String?
}

public extension Module {
    static let orientation = Module(id: "orientation", titre: "Orientation", ordre: 197, symbole: "list.bullet")
}

public enum CheminsOrientation {
    public static func rencontres(_ eleve: String) -> String { "/orientation/eleves/\(seg(eleve))/rencontres" }
    public static func entretiens(_ eleve: String) -> String { "/orientation/eleves/\(seg(eleve))/entretiens" }
    public static func reponse(_ rencontre: String) -> String { "/orientation/rencontres/\(seg(rencontre))/reponse" }
}

public extension ApiClient {
    func rencontresOrientation(_ eleve: String) async throws -> [RencontreOrientation] { try await get(CheminsOrientation.rencontres(eleve)) }
    func entretiensOrientation(_ eleve: String) async throws -> [EntretienOrientation] { try await get(CheminsOrientation.entretiens(eleve)) }

    /// `POST /orientation/rencontres/{id}/reponse` (204) : la famille accepte la date proposée, ou la décline avec un motif.
    func repondreRencontreOrientation(_ id: String, accepte: Bool, motif: String? = nil, cle: String? = nil) async throws {
        let m = motif?.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = try Self.encodeur.encode(ReponseRencontreBody(accepte: accepte, motif: (m?.isEmpty ?? true) ? nil : m))
        _ = try await envoyer("POST", CheminsOrientation.reponse(id), corps: corps, cle: cle)
    }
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

    /// Seule une rencontre dont une date est proposée appelle une réponse, et seule la famille la donne.
    public static func repondable(_ r: RencontreOrientation, profil: Profil) -> Bool { profil == .famille && r.etat == "proposee" }

    /// Un refus porte un motif de 500 caractères au plus (le serveur juge aussi).
    public static func motifValide(_ motif: String) -> Bool {
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        return !m.isEmpty && m.count <= 500
    }

    /// Les suites ne s'affichent que si l'équipe les a partagées.
    public static func suitesVisibles(_ e: EntretienOrientation) -> String? {
        guard e.suitesPubliees, let s = e.suitesConvenues, !s.isEmpty else { return nil }
        return s
    }
}
