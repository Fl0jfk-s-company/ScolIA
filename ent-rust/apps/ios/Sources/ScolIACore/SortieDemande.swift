import Foundation

// MARK: Sortie exceptionnelle (socle 14, AS3) : la famille demande, la vie scolaire décide. Miroir de `SortieDemande.kt`.

public struct DemandeSortie: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let jour: String
    public let creneau: String
    public let motif: String
    public let statut: String
    public let decisionNote: String?
}

public struct DemandeSortieBody: Codable, Equatable, Sendable {
    public let jour: String
    public let creneau: String
    public let motif: String
}

public extension Module {
    static let sortieDemande = Module(id: "sortieDemande", titre: "Sortie exceptionnelle", ordre: 116, symbole: "figure.walk")
}

public enum SortieDemande {
    public static let declaration = DeclarationModule(.sortieDemande) { $0.profil == .famille }

    public static let creneaux = ["matin", "midi", "soir"]

    public static func libelleCreneau(_ c: String) -> String {
        c == "matin" ? "Matin" : (c == "midi" ? "Midi" : "Soir")
    }

    public static func libelleStatut(_ s: String) -> String {
        s == "acceptee" ? "Acceptée" : (s == "refusee" ? "Refusée" : "En attente de réponse")
    }

    public static func corps(jour: String, creneau: String, motif: String) -> DemandeSortieBody? {
        let j = jour.trimmingCharacters(in: .whitespaces)
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        guard j.range(of: "^\\d{4}-\\d{2}-\\d{2}$", options: .regularExpression) != nil,
              creneaux.contains(creneau), !m.isEmpty, m.count <= 500 else { return nil }
        return DemandeSortieBody(jour: j, creneau: creneau, motif: m)
    }

    public static func intention(_ eleveId: String, _ b: DemandeSortieBody) -> String { "sortie:\(eleveId):\(b.jour):\(b.creneau):\(b.motif)" }
}

public extension ApiClient {
    func demandesSortie(_ eleveId: String) async throws -> [DemandeSortie] {
        try await get("/eleves/\(seg(eleveId))/sorties/demandes")
    }

    func demanderSortie(_ eleveId: String, _ corps: DemandeSortieBody, cle: String? = nil) async throws -> DemandeSortie {
        try decoder(try await envoyer("POST", "/eleves/\(seg(eleveId))/sorties/demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
